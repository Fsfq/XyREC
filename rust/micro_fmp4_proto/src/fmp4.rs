use std::fs::File;
use std::io::{BufWriter, Seek, SeekFrom, Write};
use std::path::Path;

pub const TIMESCALE: u32 = 90_000;

pub struct Fmp4Sample {
    pub data: Vec<u8>,
    pub duration_ts: u32,
    pub is_keyframe: bool,
}

pub struct HevcFmp4Muxer {
    writer: BufWriter<File>,
    width: u16,
    height: u16,
    header_written: bool,
    vps: Vec<u8>,
    sps: Vec<u8>,
    pps: Vec<u8>,
    seq_num: u32,
    base_decode_time: u64,
    total_duration: u64,
    pending: Vec<Fmp4Sample>,
    pending_dur: u64,
    fragment_target_dur: u64,
    mvhd_dur_pos: u64,
    tkhd_dur_pos: u64,
    mdhd_dur_pos: u64,
    mehd_dur_pos: u64,
    fragments_written: u32,
}

impl HevcFmp4Muxer {
    pub fn create(path: &Path, width: u32, height: u32, fragment_ms: u32) -> std::io::Result<Self> {
        let file = File::create(path)?;
        Ok(Self {
            writer: BufWriter::with_capacity(1024 * 1024, file),
            width: width as u16,
            height: height as u16,
            header_written: false,
            vps: Vec::new(),
            sps: Vec::new(),
            pps: Vec::new(),
            seq_num: 1,
            base_decode_time: 0,
            total_duration: 0,
            pending: Vec::new(),
            pending_dur: 0,
            fragment_target_dur: (TIMESCALE as u64) * (fragment_ms as u64) / 1000,
            mvhd_dur_pos: 0,
            tkhd_dur_pos: 0,
            mdhd_dur_pos: 0,
            mehd_dur_pos: 0,
            fragments_written: 0,
        })
    }

    pub fn push_annexb(&mut self, annexb: &[u8], duration_ts: u32) -> std::io::Result<()> {
        let nals = split_annexb_nals(annexb);
        if nals.is_empty() {
            return Ok(());
        }
        let mut is_keyframe = false;
        let mut avcc_payload = Vec::with_capacity(annexb.len() + 16);

        for nal in nals {
            if nal.is_empty() {
                continue;
            }
            let nal_type = (nal[0] >> 1) & 0x3F;
            match nal_type {
                32 => {
                    if self.vps.is_empty() {
                        self.vps = nal.to_vec();
                    }
                }
                33 => {
                    if self.sps.is_empty() {
                        self.sps = nal.to_vec();
                    }
                }
                34 => {
                    if self.pps.is_empty() {
                        self.pps = nal.to_vec();
                    }
                }
                16..=21 => {
                    is_keyframe = true;
                }
                _ => {}
            }
            // Всегда пишем NAL с 4-байтным big-endian префиксом длины (требование hvc1)
            let len = nal.len() as u32;
            avcc_payload.extend_from_slice(&len.to_be_bytes());
            avcc_payload.extend_from_slice(nal);
        }

        if !self.header_written {
            if self.vps.is_empty() || self.sps.is_empty() || self.pps.is_empty() {
                return Ok(());
            }
            self.write_init_segment()?;
            self.header_written = true;
        }

        if is_keyframe && !self.pending.is_empty() && self.pending_dur >= self.fragment_target_dur {
            self.flush_fragment()?;
        }

        self.pending_dur += duration_ts as u64;
        self.pending.push(Fmp4Sample {
            data: avcc_payload,
            duration_ts,
            is_keyframe,
        });

        Ok(())
    }

    pub fn extend_last_duration(&mut self, extra_ts: u32) {
        if let Some(last) = self.pending.last_mut() {
            last.duration_ts = last.duration_ts.saturating_add(extra_ts);
            self.pending_dur += extra_ts as u64;
        }
    }

    pub fn flush_fragment(&mut self) -> std::io::Result<()> {
        if !self.header_written || self.pending.is_empty() {
            return Ok(());
        }

        let mdat_payload_len: usize = self.pending.iter().map(|s| s.data.len()).sum();
        let moof = self.build_moof(self.seq_num, self.base_decode_time, &self.pending);
        let moof_len = moof.len() as u32;
        let data_offset = moof_len + 8;

        // пропатчим data_offset внутри trun
        let mut moof_patched = moof;
        if let Some(pos) = find_trun_data_offset_pos(&moof_patched) {
            moof_patched[pos..pos + 4].copy_from_slice(&(data_offset as i32).to_be_bytes());
        }

        self.writer.write_all(&moof_patched)?;

        let mdat_size = 8u32 + mdat_payload_len as u32;
        self.writer.write_all(&mdat_size.to_be_bytes())?;
        self.writer.write_all(b"mdat")?;
        for s in &self.pending {
            self.writer.write_all(&s.data)?;
        }
        self.writer.flush()?;

        self.base_decode_time += self.pending_dur;
        self.total_duration += self.pending_dur;
        self.pending.clear();
        self.pending_dur = 0;
        self.seq_num += 1;
        self.fragments_written += 1;
        Ok(())
    }

    pub fn finalize(mut self) -> std::io::Result<(u32, u64)> {
        self.flush_fragment()?;
        self.writer.flush()?;

        if self.header_written && self.total_duration > 0 {
            let dur_ms = self.total_duration * 1000 / (TIMESCALE as u64);
            let mut file = self.writer.into_inner().map_err(|e| e.into_error())?;
            patch_u64_be(&mut file, self.mvhd_dur_pos, dur_ms)?;
            patch_u64_be(&mut file, self.tkhd_dur_pos, dur_ms)?;
            patch_u64_be(&mut file, self.mdhd_dur_pos, self.total_duration)?;
            patch_u64_be(&mut file, self.mehd_dur_pos, self.total_duration)?;
            file.flush()?;
        }
        Ok((self.fragments_written, self.total_duration))
    }

    pub fn fragments_written(&self) -> u32 {
        self.fragments_written
    }

    fn write_init_segment(&mut self) -> std::io::Result<()> {
        let ftyp = make_box(b"ftyp", |b| {
            b.extend_from_slice(b"isom");
            b.extend_from_slice(&0x0000_0200u32.to_be_bytes());
            b.extend_from_slice(b"isom");
            b.extend_from_slice(b"iso5");
            b.extend_from_slice(b"cmfc");
            b.extend_from_slice(b"mp41");
        });
        self.writer.write_all(&ftyp)?;

        let mut mvhd_rel = 0usize;
        let mut tkhd_rel = 0usize;
        let mut mdhd_rel = 0usize;
        let mut mehd_rel = 0usize;

        let hvcc = build_hvcc(&self.vps, &self.sps, &self.pps);
        let width = self.width;
        let height = self.height;

        let moov = make_box(b"moov", |m| {
            let mvhd_start = m.len();
            let mvhd = make_full_box(b"mvhd", 1, 0, |b| {
                b.extend_from_slice(&0u64.to_be_bytes()); // creation_time
                b.extend_from_slice(&0u64.to_be_bytes()); // modification_time
                b.extend_from_slice(&1000u32.to_be_bytes()); // timescale ms
                mvhd_rel = mvhd_start + 12 + b.len();
                b.extend_from_slice(&0u64.to_be_bytes()); // duration (patched on finalize)
                b.extend_from_slice(&0x0001_0000u32.to_be_bytes()); // rate 1.0
                b.extend_from_slice(&0x0100u16.to_be_bytes()); // volume 1.0
                b.extend_from_slice(&[0u8; 10]); // reserved
                write_unity_matrix(b);
                b.extend_from_slice(&[0u8; 24]); // pre_defined
                b.extend_from_slice(&2u32.to_be_bytes()); // next_track_ID
            });
            m.extend_from_slice(&mvhd);

            let trak_start = m.len();
            let trak = make_box(b"trak", |t| {
                let tkhd_start = t.len();
                let tkhd = make_full_box(b"tkhd", 1, 3, |b| {
                    b.extend_from_slice(&0u64.to_be_bytes());
                    b.extend_from_slice(&0u64.to_be_bytes());
                    b.extend_from_slice(&1u32.to_be_bytes()); // track_ID
                    b.extend_from_slice(&0u32.to_be_bytes()); // reserved
                    tkhd_rel = trak_start + 8 + tkhd_start + 12 + b.len();
                    b.extend_from_slice(&0u64.to_be_bytes()); // duration
                    b.extend_from_slice(&[0u8; 8]);
                    b.extend_from_slice(&0u16.to_be_bytes()); // layer
                    b.extend_from_slice(&0u16.to_be_bytes()); // alternate_group
                    b.extend_from_slice(&0u16.to_be_bytes()); // volume
                    b.extend_from_slice(&0u16.to_be_bytes()); // reserved
                    write_unity_matrix(b);
                    b.extend_from_slice(&((width as u32) << 16).to_be_bytes());
                    b.extend_from_slice(&((height as u32) << 16).to_be_bytes());
                });
                t.extend_from_slice(&tkhd);

                let mdia_start = t.len();
                let mdia = make_box(b"mdia", |md| {
                    let mdhd_start = md.len();
                    let mdhd = make_full_box(b"mdhd", 1, 0, |b| {
                        b.extend_from_slice(&0u64.to_be_bytes());
                        b.extend_from_slice(&0u64.to_be_bytes());
                        b.extend_from_slice(&TIMESCALE.to_be_bytes());
                        mdhd_rel = trak_start + 8 + mdia_start + 8 + mdhd_start + 12 + b.len();
                        b.extend_from_slice(&0u64.to_be_bytes());
                        b.extend_from_slice(&0x55C4u16.to_be_bytes()); // und
                        b.extend_from_slice(&0u16.to_be_bytes());
                    });
                    md.extend_from_slice(&mdhd);

                    let hdlr = make_full_box(b"hdlr", 0, 0, |b| {
                        b.extend_from_slice(&0u32.to_be_bytes());
                        b.extend_from_slice(b"vide");
                        b.extend_from_slice(&[0u8; 12]);
                        b.extend_from_slice(b"VideoHandler\0");
                    });
                    md.extend_from_slice(&hdlr);

                    let minf = make_box(b"minf", |mi| {
                        let vmhd = make_full_box(b"vmhd", 0, 1, |b| {
                            b.extend_from_slice(&[0u8; 8]);
                        });
                        mi.extend_from_slice(&vmhd);

                        let dinf = make_box(b"dinf", |di| {
                            let dref = make_full_box(b"dref", 0, 0, |b| {
                                b.extend_from_slice(&1u32.to_be_bytes());
                                let url = make_full_box(b"url ", 0, 1, |_| {});
                                b.extend_from_slice(&url);
                            });
                            di.extend_from_slice(&dref);
                        });
                        mi.extend_from_slice(&dinf);

                        let stbl = make_box(b"stbl", |st| {
                            let stsd = make_full_box(b"stsd", 0, 0, |b| {
                                b.extend_from_slice(&1u32.to_be_bytes());
                                let hvc1 = make_box(b"hvc1", |v| {
                                    v.extend_from_slice(&[0u8; 6]); // reserved
                                    v.extend_from_slice(&1u16.to_be_bytes()); // data_ref_idx
                                    v.extend_from_slice(&[0u8; 16]); // pre_defined + reserved
                                    v.extend_from_slice(&width.to_be_bytes());
                                    v.extend_from_slice(&height.to_be_bytes());
                                    v.extend_from_slice(&0x0048_0000u32.to_be_bytes()); // horiz res 72dpi
                                    v.extend_from_slice(&0x0048_0000u32.to_be_bytes()); // vert res 72dpi
                                    v.extend_from_slice(&0u32.to_be_bytes()); // reserved
                                    v.extend_from_slice(&1u16.to_be_bytes()); // frame_count
                                    v.extend_from_slice(&[0u8; 32]); // compressorname
                                    v.extend_from_slice(&0x0018u16.to_be_bytes()); // depth 24
                                    v.extend_from_slice(&0xFFFFu16.to_be_bytes()); // pre_defined -1
                                    v.extend_from_slice(&hvcc);
                                });
                                b.extend_from_slice(&hvc1);
                            });
                            st.extend_from_slice(&stsd);
                            st.extend_from_slice(&make_full_box(b"stts", 0, 0, |b| {
                                b.extend_from_slice(&0u32.to_be_bytes());
                            }));
                            st.extend_from_slice(&make_full_box(b"stsc", 0, 0, |b| {
                                b.extend_from_slice(&0u32.to_be_bytes());
                            }));
                            st.extend_from_slice(&make_full_box(b"stsz", 0, 0, |b| {
                                b.extend_from_slice(&0u32.to_be_bytes());
                                b.extend_from_slice(&0u32.to_be_bytes());
                            }));
                            st.extend_from_slice(&make_full_box(b"stco", 0, 0, |b| {
                                b.extend_from_slice(&0u32.to_be_bytes());
                            }));
                        });
                        mi.extend_from_slice(&stbl);
                    });
                    md.extend_from_slice(&minf);
                });
                t.extend_from_slice(&mdia);
            });
            m.extend_from_slice(&trak);

            let mvex_start = m.len();
            let mvex = make_box(b"mvex", |mv| {
                let mehd_start = mv.len();
                let mehd = make_full_box(b"mehd", 1, 0, |b| {
                    mehd_rel = mvex_start + 8 + mehd_start + 12 + b.len();
                    b.extend_from_slice(&0u64.to_be_bytes());
                });
                mv.extend_from_slice(&mehd);
                let trex = make_full_box(b"trex", 0, 0, |b| {
                    b.extend_from_slice(&1u32.to_be_bytes()); // track_ID
                    b.extend_from_slice(&1u32.to_be_bytes()); // default_sample_description_index
                    b.extend_from_slice(&0u32.to_be_bytes());
                    b.extend_from_slice(&0u32.to_be_bytes());
                    b.extend_from_slice(&0u32.to_be_bytes());
                });
                mv.extend_from_slice(&trex);
            });
            m.extend_from_slice(&mvex);
        });

        let moov_file_off = ftyp.len() as u64 + 8;
        self.mvhd_dur_pos = moov_file_off + mvhd_rel as u64;
        self.tkhd_dur_pos = moov_file_off + tkhd_rel as u64;
        self.mdhd_dur_pos = moov_file_off + mdhd_rel as u64;
        self.mehd_dur_pos = moov_file_off + mehd_rel as u64;

        self.writer.write_all(&moov)?;
        self.writer.flush()?;
        Ok(())
    }

    fn build_moof(&self, seq_num: u32, base_decode_time: u64, samples: &[Fmp4Sample]) -> Vec<u8> {
        make_box(b"moof", |m| {
            let mfhd = make_full_box(b"mfhd", 0, 0, |b| {
                b.extend_from_slice(&seq_num.to_be_bytes());
            });
            m.extend_from_slice(&mfhd);

            let traf = make_box(b"traf", |tr| {
                // default-base-is-moof (0x020000)
                let tfhd = make_full_box(b"tfhd", 0, 0x020000, |b| {
                    b.extend_from_slice(&1u32.to_be_bytes()); // track_ID
                });
                tr.extend_from_slice(&tfhd);

                // tfdt v1 (u64 baseMediaDecodeTime)
                let tfdt = make_full_box(b"tfdt", 1, 0, |b| {
                    b.extend_from_slice(&base_decode_time.to_be_bytes());
                });
                tr.extend_from_slice(&tfdt);

                // trun flags: data_offset(0x1) | first_sample_flags(0x4) | sample_duration(0x100) | sample_size(0x200) | sample_flags(0x400)
                let trun_flags = 0x0001u32 | 0x0100 | 0x0200 | 0x0400;
                let trun = make_full_box(b"trun", 0, trun_flags, |b| {
                    b.extend_from_slice(&(samples.len() as u32).to_be_bytes());
                    b.extend_from_slice(&0i32.to_be_bytes()); // data_offset (patched)
                    for s in samples {
                        b.extend_from_slice(&s.duration_ts.to_be_bytes());
                        b.extend_from_slice(&(s.data.len() as u32).to_be_bytes());
                        let flags: u32 = if s.is_keyframe { 0x0200_0000 } else { 0x0101_0000 };
                        b.extend_from_slice(&flags.to_be_bytes());
                    }
                });
                tr.extend_from_slice(&trun);
            });
            m.extend_from_slice(&traf);
        })
    }
}

fn find_trun_data_offset_pos(moof: &[u8]) -> Option<usize> {
    let mut i = 0;
    while i + 20 <= moof.len() {
        if &moof[i + 4..i + 8] == b"trun" {
            // 4(size) + 4(type) + 4(ver/flags) + 4(sample_count) = 16
            return Some(i + 16);
        }
        i += 1;
    }
    None
}

fn patch_u64_be(file: &mut File, pos: u64, val: u64) -> std::io::Result<()> {
    file.seek(SeekFrom::Start(pos))?;
    file.write_all(&val.to_be_bytes())
}

fn make_box<F: FnOnce(&mut Vec<u8>)>(fourcc: &[u8; 4], fill: F) -> Vec<u8> {
    let mut buf = Vec::with_capacity(64);
    buf.extend_from_slice(&0u32.to_be_bytes());
    buf.extend_from_slice(fourcc);
    fill(&mut buf);
    let len = buf.len() as u32;
    buf[0..4].copy_from_slice(&len.to_be_bytes());
    buf
}

fn make_full_box<F: FnOnce(&mut Vec<u8>)>(fourcc: &[u8; 4], version: u8, flags: u32, fill: F) -> Vec<u8> {
    make_box(fourcc, |b| {
        let vf = ((version as u32) << 24) | (flags & 0x00FF_FFFF);
        b.extend_from_slice(&vf.to_be_bytes());
        fill(b);
    })
}

fn write_unity_matrix(b: &mut Vec<u8>) {
    let mat: [u32; 9] = [0x0001_0000, 0, 0, 0, 0x0001_0000, 0, 0, 0, 0x4000_0000];
    for v in mat {
        b.extend_from_slice(&v.to_be_bytes());
    }
}

fn build_hvcc(vps: &[u8], sps: &[u8], pps: &[u8]) -> Vec<u8> {
    // Минимально валидный HEVCDecoderConfigurationRecord для hvc1
    make_box(b"hvcC", |b| {
        b.push(1); // configurationVersion
        let (profile_byte, compat, tier_ind, level_idc) = if sps.len() >= 15 {
            let p = sps[3];
            let c = [sps[4], sps[5], sps[6], sps[7]];
            let t = [sps[8], sps[9], sps[10], sps[11], sps[12], sps[13]];
            let l = sps[14];
            (p, c, t, l)
        } else {
            (1u8, [0x60, 0, 0, 0], [0x90, 0, 0, 0, 0, 0], 150u8)
        };
        b.push(profile_byte);
        b.extend_from_slice(&compat);
        b.extend_from_slice(&tier_ind);
        b.push(level_idc);
        b.extend_from_slice(&0xF000u16.to_be_bytes()); // min_spatial_segmentation_idc
        b.push(0xFC); // parallelismType
        b.push(0xFD); // chromaFormat = 1 (4:2:0)
        b.push(0xF8); // bitDepthLumaMinus8 = 0
        b.push(0xF8); // bitDepthChromaMinus8 = 0
        b.extend_from_slice(&0u16.to_be_bytes()); // avgFrameRate
        b.push(0x0F); // constantFrameRate=0, numTemporalLayers=1, temporalIdNested=1, lengthSizeMinusOne=3 (4B)
        b.push(3); // numOfArrays (VPS, SPS, PPS)

        for (nal_type, data) in [(32u8, vps), (33u8, sps), (34u8, pps)] {
            b.push(0x80 | nal_type); // array_completeness=1
            b.extend_from_slice(&1u16.to_be_bytes());
            b.extend_from_slice(&(data.len() as u16).to_be_bytes());
            b.extend_from_slice(data);
        }
    })
}

pub fn split_annexb_nals(data: &[u8]) -> Vec<&[u8]> {
    let mut starts: Vec<(usize, usize)> = Vec::new();
    let mut i = 0;
    while i + 3 <= data.len() {
        if i + 4 <= data.len() && data[i] == 0 && data[i + 1] == 0 && data[i + 2] == 0 && data[i + 3] == 1 {
            starts.push((i, i + 4));
            i += 4;
        } else if data[i] == 0 && data[i + 1] == 0 && data[i + 2] == 1 {
            starts.push((i, i + 3));
            i += 3;
        } else {
            i += 1;
        }
    }
    let mut nals = Vec::with_capacity(starts.len());
    for (idx, &(_, payload_start)) in starts.iter().enumerate() {
        let end = if idx + 1 < starts.len() {
            starts[idx + 1].0
        } else {
            data.len()
        };
        if payload_start < end {
            nals.push(&data[payload_start..end]);
        }
    }
    nals
}
