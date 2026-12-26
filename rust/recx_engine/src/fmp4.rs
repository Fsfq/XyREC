use std::collections::VecDeque;
use std::fs::File;
use std::io::{BufReader, BufWriter, Read, Seek, SeekFrom, Write};
use std::path::Path;
use std::sync::mpsc::{sync_channel, SyncSender};
use std::thread::{self, JoinHandle};

use crate::types::VideoCodec;

pub const VIDEO_TIMESCALE: u32 = 90_000;
pub const AUDIO_TIMESCALE: u32 = 48_000;

struct VideoSample {
    data: Vec<u8>,
    duration_ts: u32,
    is_keyframe: bool,
}

struct AudioSample {
    data: Vec<u8>,
    duration_ts: u32,
}

enum IoCmd {
    Write(Vec<u8>),
    Flush,
    Finish {
        mvhd_pos: u64,
        vid_tkhd_pos: u64,
        vid_mdhd_pos: u64,
        aud_tkhd_pos: u64,
        aud_mdhd_pos: u64,
        mic_tkhd_pos: u64,
        mic_mdhd_pos: u64,
        mehd_pos: u64,
        dur_ms: u64,
        vid_dur_ts: u64,
        aud_dur_ts: u64,
        mic_dur_ts: u64,
    },
}

struct ReplayFragment {
    vid_base_dt: u64,
    aud_base_dt: u64,
    mic_base_dt: u64,
    vid_dur_ts: u64,
    aud_dur_ts: u64,
    mic_dur_ts: u64,
    mfhd_seq_pos: usize,
    vid_tfdt_pos: Option<usize>,
    aud_tfdt_pos: Option<usize>,
    mic_tfdt_pos: Option<usize>,
    bytes: Vec<u8>,
}

struct MoofBuild {
    bytes: Vec<u8>,
    vid_off_pos: Option<usize>,
    aud_off_pos: Option<usize>,
    mic_off_pos: Option<usize>,
    vid_tfdt_pos: Option<usize>,
    aud_tfdt_pos: Option<usize>,
    mic_tfdt_pos: Option<usize>,
    mfhd_seq_pos: usize,
}

pub struct MicroFmp4Muxer {
    io_tx: Option<SyncSender<IoCmd>>,
    io_thread: Option<JoinHandle<std::io::Result<()>>>,
    init_segment: Vec<u8>,
    replay_ring: Option<VecDeque<ReplayFragment>>,
    replay_max_dur_ts: u64,
    replay_cur_dur_ts: u64,
    codec: VideoCodec,
    with_audio: bool,
    separate_mic: bool,
    width: u16,
    height: u16,
    header_written: bool,
    vps: Vec<u8>,
    sps: Vec<u8>,
    pps: Vec<u8>,
    seq_num: u32,
    vid_base_dt: u64,
    vid_total_dur: u64,
    aud_base_dt: u64,
    aud_total_dur: u64,
    mic_base_dt: u64,
    mic_total_dur: u64,
    pending_video: Vec<VideoSample>,
    pending_vid_dur: u64,
    pending_static_dur: u64,
    pending_audio: Vec<AudioSample>,
    pending_aud_dur: u64,
    pending_mic: Vec<AudioSample>,
    pending_mic_dur: u64,
    fragment_target_dur: u64,
    mvhd_dur_pos: u64,
    vid_tkhd_dur_pos: u64,
    vid_mdhd_dur_pos: u64,
    aud_tkhd_dur_pos: u64,
    aud_mdhd_dur_pos: u64,
    mic_tkhd_dur_pos: u64,
    mic_mdhd_dur_pos: u64,
    mehd_dur_pos: u64,
}

impl MicroFmp4Muxer {
    pub fn create(
        path: &Path,
        codec: VideoCodec,
        width: u32,
        height: u32,
        with_audio: bool,
        separate_mic: bool,
        fragment_ms: u32,
    ) -> std::io::Result<Self> {
        let file = File::create(path)?;
        let (tx, rx) = sync_channel::<IoCmd>(6);
        let io_thread = thread::spawn(move || -> std::io::Result<()> {
            let mut writer = BufWriter::with_capacity(1024 * 1024, file);
            let mut first_err: Option<std::io::Error> = None;
            fn record_err(slot: &mut Option<std::io::Error>, res: std::io::Result<()>) {
                if slot.is_none() {
                    if let Err(e) = res {
                        *slot = Some(e);
                    }
                }
            }
            while let Ok(cmd) = rx.recv() {
                match cmd {
                    IoCmd::Write(bytes) => {
                        if first_err.is_none() {
                            record_err(&mut first_err, writer.write_all(&bytes));
                        }
                    }
                    IoCmd::Flush => {
                        if first_err.is_none() {
                            record_err(&mut first_err, writer.flush());
                        }
                    }
                    IoCmd::Finish {
                        mvhd_pos,
                        vid_tkhd_pos,
                        vid_mdhd_pos,
                        aud_tkhd_pos,
                        aud_mdhd_pos,
                        mic_tkhd_pos,
                        mic_mdhd_pos,
                        mehd_pos,
                        dur_ms,
                        vid_dur_ts,
                        aud_dur_ts,
                        mic_dur_ts,
                    } => {
                        if first_err.is_none() {
                            record_err(&mut first_err, writer.flush());
                        }
                        match writer.into_inner() {
                            Ok(mut f) => {
                                if first_err.is_none() {
                                    record_err(&mut first_err, patch_u64_be(&mut f, mvhd_pos, dur_ms));
                                    record_err(&mut first_err, patch_u64_be(&mut f, vid_tkhd_pos, dur_ms));
                                    record_err(&mut first_err, patch_u64_be(&mut f, vid_mdhd_pos, vid_dur_ts));
                                    if aud_tkhd_pos > 0 && aud_mdhd_pos > 0 {
                                        record_err(&mut first_err, patch_u64_be(&mut f, aud_tkhd_pos, dur_ms));
                                        record_err(&mut first_err, patch_u64_be(&mut f, aud_mdhd_pos, aud_dur_ts));
                                    }
                                    if mic_tkhd_pos > 0 && mic_mdhd_pos > 0 {
                                        record_err(&mut first_err, patch_u64_be(&mut f, mic_tkhd_pos, dur_ms));
                                        record_err(&mut first_err, patch_u64_be(&mut f, mic_mdhd_pos, mic_dur_ts));
                                    }
                                    record_err(&mut first_err, patch_u64_be(&mut f, mehd_pos, dur_ms));
                                    record_err(&mut first_err, f.flush());
                                }
                            }
                            Err(e) => {
                                if first_err.is_none() {
                                    first_err = Some(e.into_error());
                                }
                            }
                        }
                        return match first_err {
                            Some(e) => Err(e),
                            None => Ok(()),
                        };
                    }
                }
            }
            if first_err.is_none() {
                record_err(&mut first_err, writer.flush());
            }
            match first_err {
                Some(e) => Err(e),
                None => Ok(()),
            }
        });

        Ok(Self {
            io_tx: Some(tx),
            io_thread: Some(io_thread),
            init_segment: Vec::new(),
            replay_ring: None,
            replay_max_dur_ts: 0,
            replay_cur_dur_ts: 0,
            codec,
            with_audio,
            separate_mic: with_audio && separate_mic,
            width: width as u16,
            height: height as u16,
            header_written: false,
            vps: Vec::new(),
            sps: Vec::new(),
            pps: Vec::new(),
            seq_num: 1,
            vid_base_dt: 0,
            vid_total_dur: 0,
            aud_base_dt: 0,
            aud_total_dur: 0,
            mic_base_dt: 0,
            mic_total_dur: 0,
            pending_video: Vec::new(),
            pending_vid_dur: 0,
            pending_static_dur: 0,
            pending_audio: Vec::new(),
            pending_aud_dur: 0,
            pending_mic: Vec::new(),
            pending_mic_dur: 0,
            fragment_target_dur: (VIDEO_TIMESCALE as u64) * (fragment_ms as u64) / 1000,
            mvhd_dur_pos: 0,
            vid_tkhd_dur_pos: 0,
            vid_mdhd_dur_pos: 0,
            aud_tkhd_dur_pos: 0,
            aud_mdhd_dur_pos: 0,
            mic_tkhd_dur_pos: 0,
            mic_mdhd_dur_pos: 0,
            mehd_dur_pos: 0,
        })
    }

    pub fn create_replay(
        codec: VideoCodec,
        width: u32,
        height: u32,
        with_audio: bool,
        separate_mic: bool,
        fragment_ms: u32,
        max_seconds: u32,
    ) -> Self {
        Self {
            io_tx: None,
            io_thread: None,
            init_segment: Vec::new(),
            replay_ring: Some(VecDeque::new()),
            replay_max_dur_ts: (VIDEO_TIMESCALE as u64) * (max_seconds.clamp(15, 300) as u64),
            replay_cur_dur_ts: 0,
            codec,
            with_audio,
            separate_mic: with_audio && separate_mic,
            width: width as u16,
            height: height as u16,
            header_written: false,
            vps: Vec::new(),
            sps: Vec::new(),
            pps: Vec::new(),
            seq_num: 1,
            vid_base_dt: 0,
            vid_total_dur: 0,
            aud_base_dt: 0,
            aud_total_dur: 0,
            mic_base_dt: 0,
            mic_total_dur: 0,
            pending_video: Vec::new(),
            pending_vid_dur: 0,
            pending_static_dur: 0,
            pending_audio: Vec::new(),
            pending_aud_dur: 0,
            pending_mic: Vec::new(),
            pending_mic_dur: 0,
            fragment_target_dur: (VIDEO_TIMESCALE as u64) * (fragment_ms as u64) / 1000,
            mvhd_dur_pos: 0,
            vid_tkhd_dur_pos: 0,
            vid_mdhd_dur_pos: 0,
            aud_tkhd_dur_pos: 0,
            aud_mdhd_dur_pos: 0,
            mic_tkhd_dur_pos: 0,
            mic_mdhd_dur_pos: 0,
            mehd_dur_pos: 0,
        }
    }

    pub fn save_replay_to(&mut self, path: &Path) -> std::io::Result<u64> {
        if !self.pending_video.is_empty() {
            self.flush_fragment();
        }
        let Some(ref ring) = self.replay_ring else {
            return Err(std::io::Error::new(
                std::io::ErrorKind::InvalidInput,
                "не режим повтора",
            ));
        };
        if self.init_segment.is_empty() || ring.is_empty() {
            return Err(std::io::Error::new(
                std::io::ErrorKind::Other,
                "буфер повтора пока пуст",
            ));
        }

        let first_vid_dt = ring[0].vid_base_dt;
        let first_aud_origin = ((first_vid_dt as u128) * (AUDIO_TIMESCALE as u128)
            / (VIDEO_TIMESCALE as u128)) as u64;
        let total_vid_dur: u64 = ring.iter().map(|f| f.vid_dur_ts).sum();
        let total_aud_dur: u64 = ring.iter().map(|f| f.aud_dur_ts).sum();
        let total_mic_dur: u64 = ring.iter().map(|f| f.mic_dur_ts).sum();
        let dur_ms = total_vid_dur * 1000 / (VIDEO_TIMESCALE as u64);

        let mut init = self.init_segment.clone();
        write_u64_be_slice(&mut init, self.mvhd_dur_pos as usize, dur_ms);
        write_u64_be_slice(&mut init, self.vid_tkhd_dur_pos as usize, dur_ms);
        write_u64_be_slice(&mut init, self.vid_mdhd_dur_pos as usize, total_vid_dur);
        if self.aud_tkhd_dur_pos > 0 && self.aud_mdhd_dur_pos > 0 {
            write_u64_be_slice(&mut init, self.aud_tkhd_dur_pos as usize, dur_ms);
            write_u64_be_slice(&mut init, self.aud_mdhd_dur_pos as usize, total_aud_dur);
        }
        if self.mic_tkhd_dur_pos > 0 && self.mic_mdhd_dur_pos > 0 {
            write_u64_be_slice(&mut init, self.mic_tkhd_dur_pos as usize, dur_ms);
            write_u64_be_slice(&mut init, self.mic_mdhd_dur_pos as usize, total_mic_dur);
        }
        write_u64_be_slice(&mut init, self.mehd_dur_pos as usize, dur_ms);

        let file = File::create(path)?;
        let mut writer = BufWriter::with_capacity(1024 * 1024, file);
        writer.write_all(&init)?;
        let mut total_bytes = init.len() as u64;

        for (i, frag) in ring.iter().enumerate() {
            let mut b = frag.bytes.clone();
            let seq = (i as u32) + 1;
            if frag.mfhd_seq_pos + 4 <= b.len() {
                b[frag.mfhd_seq_pos..frag.mfhd_seq_pos + 4].copy_from_slice(&seq.to_be_bytes());
            }
            if let Some(vp) = frag.vid_tfdt_pos {
                let rebased = frag.vid_base_dt.saturating_sub(first_vid_dt);
                write_u64_be_slice(&mut b, vp, rebased);
            }
            if let Some(ap) = frag.aud_tfdt_pos {
                let rebased = frag.aud_base_dt.saturating_sub(first_aud_origin);
                write_u64_be_slice(&mut b, ap, rebased);
            }
            if let Some(mp) = frag.mic_tfdt_pos {
                let rebased = frag.mic_base_dt.saturating_sub(first_aud_origin);
                write_u64_be_slice(&mut b, mp, rebased);
            }
            writer.write_all(&b)?;
            total_bytes += b.len() as u64;
        }
        writer.flush()?;
        Ok(total_bytes)
    }

    pub fn push_annexb(&mut self, annexb: &[u8], duration_ts: u32) -> std::io::Result<()> {
        let nals = split_annexb_nals(annexb);
        if nals.is_empty() {
            return Ok(());
        }
        let mut is_keyframe = false;
        let mut payload = Vec::with_capacity(annexb.len() + 16);

        for nal in nals {
            if nal.is_empty() {
                continue;
            }
            match self.codec {
                VideoCodec::Hevc => {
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
                        16..=21 => is_keyframe = true,
                        _ => {}
                    }
                }
                _ => {
                    let nal_type = nal[0] & 0x1F;
                    match nal_type {
                        7 => {
                            if self.sps.is_empty() {
                                self.sps = nal.to_vec();
                            }
                        }
                        8 => {
                            if self.pps.is_empty() {
                                self.pps = nal.to_vec();
                            }
                        }
                        5 => is_keyframe = true,
                        _ => {}
                    }
                }
            }
            let len = nal.len() as u32;
            payload.extend_from_slice(&len.to_be_bytes());
            payload.extend_from_slice(nal);
        }

        if !self.header_written {
            let ready = match self.codec {
                VideoCodec::Hevc => {
                    !self.vps.is_empty() && !self.sps.is_empty() && !self.pps.is_empty()
                }
                _ => !self.sps.is_empty() && !self.pps.is_empty(),
            };
            if !ready {
                return Ok(());
            }
            self.write_init_segment();
            self.header_written = true;
        }

        if is_keyframe
            && !self.pending_video.is_empty()
            && self.pending_vid_dur >= self.fragment_target_dur
        {
            self.flush_fragment();
        }

        let carry = self.pending_static_dur;
        self.pending_static_dur = 0;
        let sample_dur = duration_ts.saturating_add(carry.min(u32::MAX as u64) as u32);
        self.pending_vid_dur += sample_dur as u64;
        self.pending_video.push(VideoSample {
            data: payload,
            duration_ts: sample_dur,
            is_keyframe,
        });
        Ok(())
    }

    pub fn extend_last_video_duration(&mut self, extra_ts: u32) {
        if let Some(last) = self.pending_video.last_mut() {
            let old = last.duration_ts;
            let new = old.saturating_add(extra_ts);
            last.duration_ts = new;
            self.pending_vid_dur += (new - old) as u64;
        } else {
            self.pending_static_dur = self.pending_static_dur.saturating_add(extra_ts as u64);
        }
    }

    pub fn push_aac(&mut self, aac_bytes: &[u8], samples_48k: u32) {
        if !self.with_audio || !self.header_written || aac_bytes.is_empty() {
            return;
        }
        let raw = strip_adts_header(aac_bytes);
        if raw.is_empty() {
            return;
        }
        self.pending_aud_dur += samples_48k as u64;
        self.pending_audio.push(AudioSample {
            data: raw.to_vec(),
            duration_ts: samples_48k,
        });
    }

    pub fn push_mic_aac(&mut self, aac_bytes: &[u8], samples_48k: u32) {
        if !self.separate_mic || !self.header_written || aac_bytes.is_empty() {
            return;
        }
        let raw = strip_adts_header(aac_bytes);
        if raw.is_empty() {
            return;
        }
        self.pending_mic_dur += samples_48k as u64;
        self.pending_mic.push(AudioSample {
            data: raw.to_vec(),
            duration_ts: samples_48k,
        });
    }

    pub fn flush_fragment(&mut self) {
        if !self.header_written
            || (self.pending_video.is_empty()
                && self.pending_audio.is_empty()
                && self.pending_mic.is_empty())
        {
            return;
        }
        let has_vid = !self.pending_video.is_empty();
        let has_aud = self.with_audio && !self.pending_audio.is_empty();
        let has_mic = self.separate_mic && !self.pending_mic.is_empty();
        let vid_bytes: usize = self.pending_video.iter().map(|s| s.data.len()).sum();
        let aud_bytes: usize = if has_aud {
            self.pending_audio.iter().map(|s| s.data.len()).sum()
        } else {
            0
        };
        let mic_bytes: usize = if has_mic {
            self.pending_mic.iter().map(|s| s.data.len()).sum()
        } else {
            0
        };

        let mut moof = self.build_moof(
            self.seq_num,
            has_vid,
            has_aud,
            has_mic,
            self.vid_base_dt,
            self.aud_base_dt,
            self.mic_base_dt,
        );
        let moof_len = moof.bytes.len() as u32;
        let vid_offset = moof_len + 8;
        let aud_offset = vid_offset + vid_bytes as u32;
        let mic_offset = aud_offset + aud_bytes as u32;
        if let Some(pos) = moof.vid_off_pos {
            moof.bytes[pos..pos + 4].copy_from_slice(&(vid_offset as i32).to_be_bytes());
        }
        if let Some(pos) = moof.aud_off_pos {
            moof.bytes[pos..pos + 4].copy_from_slice(&(aud_offset as i32).to_be_bytes());
        }
        if let Some(pos) = moof.mic_off_pos {
            moof.bytes[pos..pos + 4].copy_from_slice(&(mic_offset as i32).to_be_bytes());
        }

        let mut chunk = Vec::with_capacity(moof.bytes.len() + 8 + vid_bytes + aud_bytes + mic_bytes);
        chunk.extend_from_slice(&moof.bytes);
        let mdat_size = 8u32 + (vid_bytes + aud_bytes + mic_bytes) as u32;
        chunk.extend_from_slice(&mdat_size.to_be_bytes());
        chunk.extend_from_slice(b"mdat");
        for s in &self.pending_video {
            chunk.extend_from_slice(&s.data);
        }
        if has_aud {
            for s in &self.pending_audio {
                chunk.extend_from_slice(&s.data);
            }
        }
        if has_mic {
            for s in &self.pending_mic {
                chunk.extend_from_slice(&s.data);
            }
        }

        if let Some(ref mut ring) = self.replay_ring {
            let frag = ReplayFragment {
                vid_base_dt: self.vid_base_dt,
                aud_base_dt: self.aud_base_dt,
                mic_base_dt: self.mic_base_dt,
                vid_dur_ts: self.pending_vid_dur,
                aud_dur_ts: if has_aud { self.pending_aud_dur } else { 0 },
                mic_dur_ts: if has_mic { self.pending_mic_dur } else { 0 },
                mfhd_seq_pos: moof.mfhd_seq_pos,
                vid_tfdt_pos: moof.vid_tfdt_pos,
                aud_tfdt_pos: moof.aud_tfdt_pos,
                mic_tfdt_pos: moof.mic_tfdt_pos,
                bytes: chunk,
            };
            self.replay_cur_dur_ts += frag.vid_dur_ts;
            ring.push_back(frag);
            while ring.len() > 1 && self.replay_cur_dur_ts > self.replay_max_dur_ts {
                if let Some(old) = ring.pop_front() {
                    self.replay_cur_dur_ts = self.replay_cur_dur_ts.saturating_sub(old.vid_dur_ts);
                }
            }
        } else if let Some(ref tx) = self.io_tx {
            let _ = tx.send(IoCmd::Write(chunk));
            let _ = tx.send(IoCmd::Flush);
        }

        self.vid_base_dt += self.pending_vid_dur;
        self.vid_total_dur += self.pending_vid_dur;
        self.pending_video.clear();
        self.pending_vid_dur = 0;

        if has_aud {
            self.aud_base_dt += self.pending_aud_dur;
            self.aud_total_dur += self.pending_aud_dur;
            self.pending_audio.clear();
            self.pending_aud_dur = 0;
        }
        if has_mic {
            self.mic_base_dt += self.pending_mic_dur;
            self.mic_total_dur += self.pending_mic_dur;
            self.pending_mic.clear();
            self.pending_mic_dur = 0;
        }
        self.seq_num += 1;
    }

    pub fn finalize(mut self) -> std::io::Result<()> {
        self.flush_fragment();
        if let Some(tx) = self.io_tx.take() {
            if self.header_written && self.vid_total_dur > 0 {
                let dur_ms = self.vid_total_dur * 1000 / (VIDEO_TIMESCALE as u64);
                let _ = tx.send(IoCmd::Finish {
                    mvhd_pos: self.mvhd_dur_pos,
                    vid_tkhd_pos: self.vid_tkhd_dur_pos,
                    vid_mdhd_pos: self.vid_mdhd_dur_pos,
                    aud_tkhd_pos: self.aud_tkhd_dur_pos,
                    aud_mdhd_pos: self.aud_mdhd_dur_pos,
                    mic_tkhd_pos: self.mic_tkhd_dur_pos,
                    mic_mdhd_pos: self.mic_mdhd_dur_pos,
                    mehd_pos: self.mehd_dur_pos,
                    dur_ms,
                    vid_dur_ts: self.vid_total_dur,
                    aud_dur_ts: self.aud_total_dur,
                    mic_dur_ts: self.mic_total_dur,
                });
            }
            drop(tx);
        }
        if let Some(j) = self.io_thread.take() {
            match j.join() {
                Ok(res) => res?,
                Err(_) => {
                    return Err(std::io::Error::new(
                        std::io::ErrorKind::Other,
                        "поток записи fMP4 завершился с паникой",
                    ));
                }
            }
        }
        Ok(())
    }

    fn write_init_segment(&mut self) {
        let ftyp = make_box(b"ftyp", |b| {
            b.extend_from_slice(b"isom");
            b.extend_from_slice(&0x0000_0200u32.to_be_bytes());
            b.extend_from_slice(b"isom");
            b.extend_from_slice(b"iso5");
            b.extend_from_slice(b"cmfc");
            b.extend_from_slice(b"mp41");
        });

        let mut mvhd_rel = 0usize;
        let mut vid_tkhd_rel = 0usize;
        let mut vid_mdhd_rel = 0usize;
        let mut aud_tkhd_rel = 0usize;
        let mut aud_mdhd_rel = 0usize;
        let mut mic_tkhd_rel = 0usize;
        let mut mic_mdhd_rel = 0usize;
        let mut mehd_rel = 0usize;

        let (sample_tag, config_box) = match self.codec {
            VideoCodec::Hevc => (b"hvc1", build_hvcc(&self.vps, &self.sps, &self.pps)),
            _ => (b"avc1", build_avcc(&self.sps, &self.pps)),
        };
        let width = self.width;
        let height = self.height;
        let with_audio = self.with_audio;
        let separate_mic = self.separate_mic;
        let next_track_id: u32 = if separate_mic {
            4
        } else if with_audio {
            3
        } else {
            2
        };

        let moov = make_box(b"moov", |m| {
            let mvhd_start = m.len();
            m.extend_from_slice(&make_full_box(b"mvhd", 1, 0, |b| {
                b.extend_from_slice(&0u64.to_be_bytes());
                b.extend_from_slice(&0u64.to_be_bytes());
                b.extend_from_slice(&1000u32.to_be_bytes());
                mvhd_rel = mvhd_start + b.len();
                b.extend_from_slice(&0u64.to_be_bytes());
                b.extend_from_slice(&0x0001_0000u32.to_be_bytes());
                b.extend_from_slice(&0x0100u16.to_be_bytes());
                b.extend_from_slice(&[0u8; 10]);
                write_unity_matrix(b);
                b.extend_from_slice(&[0u8; 24]);
                b.extend_from_slice(&next_track_id.to_be_bytes());
            }));

            let vtrak_start = m.len();
            m.extend_from_slice(&make_box(b"trak", |t| {
                let tkhd_start = t.len();
                t.extend_from_slice(&make_full_box(b"tkhd", 1, 3, |b| {
                    b.extend_from_slice(&0u64.to_be_bytes());
                    b.extend_from_slice(&0u64.to_be_bytes());
                    b.extend_from_slice(&1u32.to_be_bytes());
                    b.extend_from_slice(&0u32.to_be_bytes());
                    vid_tkhd_rel = vtrak_start + tkhd_start + b.len();
                    b.extend_from_slice(&0u64.to_be_bytes());
                    b.extend_from_slice(&[0u8; 8]);
                    b.extend_from_slice(&0u16.to_be_bytes());
                    b.extend_from_slice(&0u16.to_be_bytes());
                    b.extend_from_slice(&0u16.to_be_bytes());
                    b.extend_from_slice(&0u16.to_be_bytes());
                    write_unity_matrix(b);
                    b.extend_from_slice(&((width as u32) << 16).to_be_bytes());
                    b.extend_from_slice(&((height as u32) << 16).to_be_bytes());
                }));
                let mdia_start = t.len();
                t.extend_from_slice(&make_box(b"mdia", |md| {
                    let mdhd_start = md.len();
                    md.extend_from_slice(&make_full_box(b"mdhd", 1, 0, |b| {
                        b.extend_from_slice(&0u64.to_be_bytes());
                        b.extend_from_slice(&0u64.to_be_bytes());
                        b.extend_from_slice(&VIDEO_TIMESCALE.to_be_bytes());
                        vid_mdhd_rel = vtrak_start + mdia_start + mdhd_start + b.len();
                        b.extend_from_slice(&0u64.to_be_bytes());
                        b.extend_from_slice(&0x55C4u16.to_be_bytes());
                        b.extend_from_slice(&0u16.to_be_bytes());
                    }));
                    md.extend_from_slice(&make_full_box(b"hdlr", 0, 0, |b| {
                        b.extend_from_slice(&0u32.to_be_bytes());
                        b.extend_from_slice(b"vide");
                        b.extend_from_slice(&[0u8; 12]);
                        b.extend_from_slice(b"VideoHandler\0");
                    }));
                    md.extend_from_slice(&make_box(b"minf", |mi| {
                        mi.extend_from_slice(&make_full_box(b"vmhd", 0, 1, |b| {
                            b.extend_from_slice(&[0u8; 8]);
                        }));
                        mi.extend_from_slice(&make_box(b"dinf", |di| {
                            di.extend_from_slice(&make_full_box(b"dref", 0, 0, |b| {
                                b.extend_from_slice(&1u32.to_be_bytes());
                                b.extend_from_slice(&make_full_box(b"url ", 0, 1, |_| {}));
                            }));
                        }));
                        mi.extend_from_slice(&make_box(b"stbl", |st| {
                            st.extend_from_slice(&make_full_box(b"stsd", 0, 0, |b| {
                                b.extend_from_slice(&1u32.to_be_bytes());
                                b.extend_from_slice(&make_box(sample_tag, |v| {
                                    v.extend_from_slice(&[0u8; 6]);
                                    v.extend_from_slice(&1u16.to_be_bytes());
                                    v.extend_from_slice(&[0u8; 16]);
                                    v.extend_from_slice(&width.to_be_bytes());
                                    v.extend_from_slice(&height.to_be_bytes());
                                    v.extend_from_slice(&0x0048_0000u32.to_be_bytes());
                                    v.extend_from_slice(&0x0048_0000u32.to_be_bytes());
                                    v.extend_from_slice(&0u32.to_be_bytes());
                                    v.extend_from_slice(&1u16.to_be_bytes());
                                    v.extend_from_slice(&[0u8; 32]);
                                    v.extend_from_slice(&0x0018u16.to_be_bytes());
                                    v.extend_from_slice(&0xFFFFu16.to_be_bytes());
                                    v.extend_from_slice(&config_box);
                                }));
                            }));
                            write_empty_stbl_tables(st);
                        }));
                    }));
                }));
            }));

            if with_audio {
                let (tk, md) = write_audio_trak(m, 2, b"SoundHandler\0");
                aud_tkhd_rel = tk;
                aud_mdhd_rel = md;
            }
            if separate_mic {
                let (tk, md) = write_audio_trak(m, 3, b"MicHandler\0");
                mic_tkhd_rel = tk;
                mic_mdhd_rel = md;
            }

            let mvex_start = m.len();
            m.extend_from_slice(&make_box(b"mvex", |mv| {
                let mehd_start = mv.len();
                mv.extend_from_slice(&make_full_box(b"mehd", 1, 0, |b| {
                    mehd_rel = mvex_start + mehd_start + b.len();
                    b.extend_from_slice(&0u64.to_be_bytes());
                }));
                mv.extend_from_slice(&make_full_box(b"trex", 0, 0, |b| {
                    b.extend_from_slice(&1u32.to_be_bytes());
                    b.extend_from_slice(&1u32.to_be_bytes());
                    b.extend_from_slice(&0u32.to_be_bytes());
                    b.extend_from_slice(&0u32.to_be_bytes());
                    b.extend_from_slice(&0u32.to_be_bytes());
                }));
                if with_audio {
                    mv.extend_from_slice(&make_full_box(b"trex", 0, 0, |b| {
                        b.extend_from_slice(&2u32.to_be_bytes());
                        b.extend_from_slice(&1u32.to_be_bytes());
                        b.extend_from_slice(&0u32.to_be_bytes());
                        b.extend_from_slice(&0u32.to_be_bytes());
                        b.extend_from_slice(&0u32.to_be_bytes());
                    }));
                }
                if separate_mic {
                    mv.extend_from_slice(&make_full_box(b"trex", 0, 0, |b| {
                        b.extend_from_slice(&3u32.to_be_bytes());
                        b.extend_from_slice(&1u32.to_be_bytes());
                        b.extend_from_slice(&0u32.to_be_bytes());
                        b.extend_from_slice(&0u32.to_be_bytes());
                        b.extend_from_slice(&0u32.to_be_bytes());
                    }));
                }
            }));
        });

        let moov_off = ftyp.len() as u64;
        self.mvhd_dur_pos = moov_off + mvhd_rel as u64;
        self.vid_tkhd_dur_pos = moov_off + vid_tkhd_rel as u64;
        self.vid_mdhd_dur_pos = moov_off + vid_mdhd_rel as u64;
        if with_audio {
            self.aud_tkhd_dur_pos = moov_off + aud_tkhd_rel as u64;
            self.aud_mdhd_dur_pos = moov_off + aud_mdhd_rel as u64;
        }
        if separate_mic {
            self.mic_tkhd_dur_pos = moov_off + mic_tkhd_rel as u64;
            self.mic_mdhd_dur_pos = moov_off + mic_mdhd_rel as u64;
        }
        self.mehd_dur_pos = moov_off + mehd_rel as u64;

        let mut init = Vec::with_capacity(ftyp.len() + moov.len());
        init.extend_from_slice(&ftyp);
        init.extend_from_slice(&moov);
        if self.replay_ring.is_some() {
            self.init_segment = init;
        } else if let Some(ref tx) = self.io_tx {
            let _ = tx.send(IoCmd::Write(init));
            let _ = tx.send(IoCmd::Flush);
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn build_moof(
        &self,
        seq_num: u32,
        has_vid: bool,
        has_aud: bool,
        has_mic: bool,
        vid_dt: u64,
        aud_dt: u64,
        mic_dt: u64,
    ) -> MoofBuild {
        let mut vid_off_pos = None;
        let mut aud_off_pos = None;
        let mut mic_off_pos = None;
        let mut vid_tfdt_pos = None;
        let mut aud_tfdt_pos = None;
        let mut mic_tfdt_pos = None;
        let mut mfhd_seq_pos = 0usize;
        let bytes = make_box(b"moof", |m| {
            let mfhd_start = m.len();
            m.extend_from_slice(&make_full_box(b"mfhd", 0, 0, |b| {
                mfhd_seq_pos = mfhd_start + b.len();
                b.extend_from_slice(&seq_num.to_be_bytes());
            }));
            if has_vid {
                let traf_start = m.len();
                m.extend_from_slice(&make_box(b"traf", |tr| {
                    tr.extend_from_slice(&make_full_box(b"tfhd", 0, 0x020000, |b| {
                        b.extend_from_slice(&1u32.to_be_bytes());
                    }));
                    let tfdt_start = tr.len();
                    tr.extend_from_slice(&make_full_box(b"tfdt", 1, 0, |b| {
                        vid_tfdt_pos = Some(traf_start + tfdt_start + b.len());
                        b.extend_from_slice(&vid_dt.to_be_bytes());
                    }));
                    let trun_start = tr.len();
                    let trun_flags = 0x0001u32 | 0x0100 | 0x0200 | 0x0400;
                    tr.extend_from_slice(&make_full_box(b"trun", 0, trun_flags, |b| {
                        b.extend_from_slice(&(self.pending_video.len() as u32).to_be_bytes());
                        vid_off_pos = Some(traf_start + trun_start + b.len());
                        b.extend_from_slice(&0i32.to_be_bytes());
                        for s in &self.pending_video {
                            b.extend_from_slice(&s.duration_ts.to_be_bytes());
                            b.extend_from_slice(&(s.data.len() as u32).to_be_bytes());
                            let flags: u32 = if s.is_keyframe { 0x0200_0000 } else { 0x0101_0000 };
                            b.extend_from_slice(&flags.to_be_bytes());
                        }
                    }));
                }));
            }
            if has_aud {
                let (tfdt, off) = write_audio_traf(m, 2, aud_dt, &self.pending_audio);
                aud_tfdt_pos = Some(tfdt);
                aud_off_pos = Some(off);
            }
            if has_mic {
                let (tfdt, off) = write_audio_traf(m, 3, mic_dt, &self.pending_mic);
                mic_tfdt_pos = Some(tfdt);
                mic_off_pos = Some(off);
            }
        });
        MoofBuild {
            bytes,
            vid_off_pos,
            aud_off_pos,
            mic_off_pos,
            vid_tfdt_pos,
            aud_tfdt_pos,
            mic_tfdt_pos,
            mfhd_seq_pos,
        }
    }
}

impl Drop for MicroFmp4Muxer {
    fn drop(&mut self) {
        if self.io_tx.is_some() {
            self.flush_fragment();
            if let Some(tx) = self.io_tx.take() {
                if self.header_written && self.vid_total_dur > 0 {
                    let dur_ms = self.vid_total_dur * 1000 / (VIDEO_TIMESCALE as u64);
                    let _ = tx.send(IoCmd::Finish {
                        mvhd_pos: self.mvhd_dur_pos,
                        vid_tkhd_pos: self.vid_tkhd_dur_pos,
                        vid_mdhd_pos: self.vid_mdhd_dur_pos,
                        aud_tkhd_pos: self.aud_tkhd_dur_pos,
                        aud_mdhd_pos: self.aud_mdhd_dur_pos,
                        mic_tkhd_pos: self.mic_tkhd_dur_pos,
                        mic_mdhd_pos: self.mic_mdhd_dur_pos,
                        mehd_pos: self.mehd_dur_pos,
                        dur_ms,
                        vid_dur_ts: self.vid_total_dur,
                        aud_dur_ts: self.aud_total_dur,
                        mic_dur_ts: self.mic_total_dur,
                    });
                }
                drop(tx);
            }
        }
        if let Some(j) = self.io_thread.take() {
            let _ = j.join();
        }
    }
}

fn write_empty_stbl_tables(st: &mut Vec<u8>) {
    st.extend_from_slice(&make_full_box(b"stts", 0, 0, |b| b.extend_from_slice(&0u32.to_be_bytes())));
    st.extend_from_slice(&make_full_box(b"stsc", 0, 0, |b| b.extend_from_slice(&0u32.to_be_bytes())));
    st.extend_from_slice(&make_full_box(b"stsz", 0, 0, |b| {
        b.extend_from_slice(&0u32.to_be_bytes());
        b.extend_from_slice(&0u32.to_be_bytes());
    }));
    st.extend_from_slice(&make_full_box(b"stco", 0, 0, |b| b.extend_from_slice(&0u32.to_be_bytes())));
}

fn write_u64_be_slice(buf: &mut [u8], pos: usize, val: u64) {
    if pos + 8 <= buf.len() {
        buf[pos..pos + 8].copy_from_slice(&val.to_be_bytes());
    }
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

fn strip_adts_header(aac_bytes: &[u8]) -> &[u8] {
    if aac_bytes.len() > 7 && aac_bytes[0] == 0xFF && (aac_bytes[1] & 0xF0) == 0xF0 {
        let hdr_len = if (aac_bytes[1] & 1) == 0 { 9 } else { 7 };
        if aac_bytes.len() > hdr_len {
            &aac_bytes[hdr_len..]
        } else {
            &[]
        }
    } else {
        aac_bytes
    }
}

fn write_audio_trak(m: &mut Vec<u8>, track_id: u32, handler_name: &[u8]) -> (usize, usize) {
    let mut tkhd_rel = 0usize;
    let mut mdhd_rel = 0usize;
    let atrak_start = m.len();
    m.extend_from_slice(&make_box(b"trak", |t| {
        let tkhd_start = t.len();
        t.extend_from_slice(&make_full_box(b"tkhd", 1, 3, |b| {
            b.extend_from_slice(&0u64.to_be_bytes());
            b.extend_from_slice(&0u64.to_be_bytes());
            b.extend_from_slice(&track_id.to_be_bytes());
            b.extend_from_slice(&0u32.to_be_bytes());
            tkhd_rel = atrak_start + tkhd_start + b.len();
            b.extend_from_slice(&0u64.to_be_bytes());
            b.extend_from_slice(&[0u8; 8]);
            b.extend_from_slice(&0u16.to_be_bytes());
            b.extend_from_slice(&0u16.to_be_bytes());
            b.extend_from_slice(&0x0100u16.to_be_bytes());
            b.extend_from_slice(&0u16.to_be_bytes());
            write_unity_matrix(b);
            b.extend_from_slice(&0u32.to_be_bytes());
            b.extend_from_slice(&0u32.to_be_bytes());
        }));
        let mdia_start = t.len();
        t.extend_from_slice(&make_box(b"mdia", |md| {
            let mdhd_start = md.len();
            md.extend_from_slice(&make_full_box(b"mdhd", 1, 0, |b| {
                b.extend_from_slice(&0u64.to_be_bytes());
                b.extend_from_slice(&0u64.to_be_bytes());
                b.extend_from_slice(&AUDIO_TIMESCALE.to_be_bytes());
                mdhd_rel = atrak_start + mdia_start + mdhd_start + b.len();
                b.extend_from_slice(&0u64.to_be_bytes());
                b.extend_from_slice(&0x55C4u16.to_be_bytes());
                b.extend_from_slice(&0u16.to_be_bytes());
            }));
            md.extend_from_slice(&make_full_box(b"hdlr", 0, 0, |b| {
                b.extend_from_slice(&0u32.to_be_bytes());
                b.extend_from_slice(b"soun");
                b.extend_from_slice(&[0u8; 12]);
                b.extend_from_slice(handler_name);
            }));
            md.extend_from_slice(&make_box(b"minf", |mi| {
                mi.extend_from_slice(&make_full_box(b"smhd", 0, 0, |b| {
                    b.extend_from_slice(&[0u8; 4]);
                }));
                mi.extend_from_slice(&make_box(b"dinf", |di| {
                    di.extend_from_slice(&make_full_box(b"dref", 0, 0, |b| {
                        b.extend_from_slice(&1u32.to_be_bytes());
                        b.extend_from_slice(&make_full_box(b"url ", 0, 1, |_| {}));
                    }));
                }));
                mi.extend_from_slice(&make_box(b"stbl", |st| {
                    st.extend_from_slice(&make_full_box(b"stsd", 0, 0, |b| {
                        b.extend_from_slice(&1u32.to_be_bytes());
                        b.extend_from_slice(&make_box(b"mp4a", |a| {
                            a.extend_from_slice(&[0u8; 6]);
                            a.extend_from_slice(&1u16.to_be_bytes());
                            a.extend_from_slice(&[0u8; 8]);
                            a.extend_from_slice(&2u16.to_be_bytes());
                            a.extend_from_slice(&16u16.to_be_bytes());
                            a.extend_from_slice(&[0u8; 4]);
                            a.extend_from_slice(&(AUDIO_TIMESCALE << 16).to_be_bytes());
                            a.extend_from_slice(&build_esds_aac_48k_stereo(track_id as u16));
                        }));
                    }));
                    write_empty_stbl_tables(st);
                }));
            }));
        }));
    }));
    (tkhd_rel, mdhd_rel)
}

fn write_audio_traf(
    m: &mut Vec<u8>,
    track_id: u32,
    base_dt: u64,
    samples: &[AudioSample],
) -> (usize, usize) {
    let mut tfdt_pos = 0usize;
    let mut off_pos = 0usize;
    let traf_start = m.len();
    m.extend_from_slice(&make_box(b"traf", |tr| {
        tr.extend_from_slice(&make_full_box(b"tfhd", 0, 0x020000, |b| {
            b.extend_from_slice(&track_id.to_be_bytes());
        }));
        let tfdt_start = tr.len();
        tr.extend_from_slice(&make_full_box(b"tfdt", 1, 0, |b| {
            tfdt_pos = traf_start + tfdt_start + b.len();
            b.extend_from_slice(&base_dt.to_be_bytes());
        }));
        let trun_start = tr.len();
        let trun_flags = 0x0001u32 | 0x0100 | 0x0200;
        tr.extend_from_slice(&make_full_box(b"trun", 0, trun_flags, |b| {
            b.extend_from_slice(&(samples.len() as u32).to_be_bytes());
            off_pos = traf_start + trun_start + b.len();
            b.extend_from_slice(&0i32.to_be_bytes());
            for s in samples {
                b.extend_from_slice(&s.duration_ts.to_be_bytes());
                b.extend_from_slice(&(s.data.len() as u32).to_be_bytes());
            }
        }));
    }));
    (tfdt_pos, off_pos)
}

fn build_esds_aac_48k_stereo(es_id: u16) -> Vec<u8> {
    // AAC-LC 48 kHz stereo AudioSpecificConfig = [0x11, 0x90]
    let id = es_id.to_be_bytes();
    make_full_box(b"esds", 0, 0, |b| {
        b.extend_from_slice(&[
            0x03, 0x19, id[0], id[1], 0x00,
            0x04, 0x11, 0x40, 0x15, 0x00, 0x00, 0x00,
            0x00, 0x02, 0xEE, 0x00,
            0x00, 0x02, 0xEE, 0x00,
            0x05, 0x02, 0x11, 0x90,
            0x06, 0x01, 0x02,
        ]);
    })
}

fn build_avcc(sps: &[u8], pps: &[u8]) -> Vec<u8> {
    make_box(b"avcC", |b| {
        b.push(1);
        b.push(sps.get(1).copied().unwrap_or(100));
        b.push(sps.get(2).copied().unwrap_or(0));
        b.push(sps.get(3).copied().unwrap_or(42));
        b.push(0xFF);
        b.push(0xE1);
        b.extend_from_slice(&(sps.len() as u16).to_be_bytes());
        b.extend_from_slice(sps);
        b.push(1);
        b.extend_from_slice(&(pps.len() as u16).to_be_bytes());
        b.extend_from_slice(pps);
    })
}

fn strip_emulation_prevention(nal: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(nal.len());
    let mut zeros = 0usize;
    for &byte in nal {
        if zeros >= 2 && byte == 0x03 {
            zeros = 0;
            continue;
        }
        out.push(byte);
        if byte == 0x00 {
            zeros += 1;
        } else {
            zeros = 0;
        }
    }
    out
}

fn build_hvcc(vps: &[u8], sps: &[u8], pps: &[u8]) -> Vec<u8> {
    let sps_rbsp = strip_emulation_prevention(sps);
    make_box(b"hvcC", |b| {
        b.push(1);
        let (profile_byte, compat, tier_ind, level_idc) = if sps_rbsp.len() >= 15 {
            (
                sps_rbsp[3],
                [sps_rbsp[4], sps_rbsp[5], sps_rbsp[6], sps_rbsp[7]],
                [
                    sps_rbsp[8],
                    sps_rbsp[9],
                    sps_rbsp[10],
                    sps_rbsp[11],
                    sps_rbsp[12],
                    sps_rbsp[13],
                ],
                sps_rbsp[14],
            )
        } else {
            (1u8, [0x60, 0, 0, 0], [0x90, 0, 0, 0, 0, 0], 150u8)
        };
        b.push(profile_byte);
        b.extend_from_slice(&compat);
        b.extend_from_slice(&tier_ind);
        b.push(level_idc);
        b.extend_from_slice(&0xF000u16.to_be_bytes());
        b.push(0xFC);
        b.push(0xFD);
        b.push(0xF8);
        b.push(0xF8);
        b.extend_from_slice(&0u16.to_be_bytes());
        b.push(0x0F);
        b.push(3);
        for (nal_type, data) in [(32u8, vps), (33u8, sps), (34u8, pps)] {
            b.push(0x80 | nal_type);
            b.extend_from_slice(&1u16.to_be_bytes());
            b.extend_from_slice(&(data.len() as u16).to_be_bytes());
            b.extend_from_slice(data);
        }
    })
}

fn split_annexb_nals(data: &[u8]) -> Vec<&[u8]> {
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

fn read_u32_be(b: &[u8], off: usize) -> Option<u32> {
    Some(u32::from_be_bytes(b.get(off..off + 4)?.try_into().ok()?))
}

fn read_u64_be(b: &[u8], off: usize) -> Option<u64> {
    Some(u64::from_be_bytes(b.get(off..off + 8)?.try_into().ok()?))
}

fn iter_boxes(data: &[u8], mut start: usize, end: usize) -> Vec<(usize, usize, [u8; 4], usize)> {
    let mut out = Vec::new();
    while start + 8 <= end {
        let Some(sz32) = read_u32_be(data, start) else { break };
        let typ: [u8; 4] = match data.get(start + 4..start + 8).and_then(|s| s.try_into().ok()) {
            Some(t) => t,
            None => break,
        };
        let (sz, hdr) = if sz32 == 1 {
            let Some(sz64) = read_u64_be(data, start + 8) else { break };
            (sz64 as usize, 16usize)
        } else if sz32 == 0 {
            (end - start, 8usize)
        } else {
            (sz32 as usize, 8usize)
        };
        if sz < hdr || start.saturating_add(sz) > end {
            break;
        }
        out.push((start, sz, typ, hdr));
        start += sz;
    }
    out
}

fn read_box_range<R: Read + Seek>(
    reader: &mut R,
    start: u64,
    end: u64,
) -> Result<Vec<u8>, String> {
    let len = end.saturating_sub(start);
    let len_usize = usize::try_from(len).map_err(|_| "Слишком большой размер бокса".to_string())?;
    let mut buf = vec![0u8; len_usize];
    reader.seek(SeekFrom::Start(start)).map_err(|e| e.to_string())?;
    reader.read_exact(&mut buf).map_err(|e| e.to_string())?;
    Ok(buf)
}

fn copy_range_chunked<R: Read + Seek, W: Write>(
    reader: &mut R,
    writer: &mut W,
    start: u64,
    end: u64,
    buf: &mut [u8],
) -> Result<u64, String> {
    reader.seek(SeekFrom::Start(start)).map_err(|e| e.to_string())?;
    let mut remaining = end.saturating_sub(start);
    let mut total = 0u64;
    while remaining > 0 {
        let to_read = (remaining as usize).min(buf.len());
        let n = reader.read(&mut buf[..to_read]).map_err(|e| e.to_string())?;
        if n == 0 {
            return Err("Неожиданный конец файла при копировании mdat".to_string());
        }
        writer.write_all(&buf[..n]).map_err(|e| e.to_string())?;
        remaining -= n as u64;
        total += n as u64;
    }
    Ok(total)
}

/// Обрезка fMP4 без перекодирования по границам фрагментов moof+mdat.
pub fn trim_fmp4(
    input_path: &Path,
    output_path: &Path,
    start_ms: u64,
    end_ms: u64,
) -> Result<u64, String> {
    if end_ms <= start_ms {
        return Err("Некорректный диапазон обрезки".to_string());
    }
    let in_file = File::open(input_path).map_err(|e| format!("Ошибка чтения файла: {}", e))?;
    let file_len = in_file
        .metadata()
        .map_err(|e| format!("Ошибка чтения размера файла: {}", e))?
        .len();
    let mut reader = BufReader::with_capacity(1024 * 1024, in_file);

    let mut top: Vec<(u64, u64, [u8; 4], usize)> = Vec::new();
    let mut pos = 0u64;
    let mut hdr_buf = [0u8; 8];
    let mut ext_buf = [0u8; 8];
    while pos + 8 <= file_len {
        reader.seek(SeekFrom::Start(pos)).map_err(|e| e.to_string())?;
        reader.read_exact(&mut hdr_buf).map_err(|e| e.to_string())?;
        let sz32 = u32::from_be_bytes([hdr_buf[0], hdr_buf[1], hdr_buf[2], hdr_buf[3]]);
        let typ = [hdr_buf[4], hdr_buf[5], hdr_buf[6], hdr_buf[7]];
        let (sz, hdr) = if sz32 == 1 {
            if pos + 16 > file_len {
                break;
            }
            reader.read_exact(&mut ext_buf).map_err(|e| e.to_string())?;
            (u64::from_be_bytes(ext_buf), 16usize)
        } else if sz32 == 0 {
            (file_len - pos, 8usize)
        } else {
            (sz32 as u64, 8usize)
        };
        if sz < hdr as u64 || pos.saturating_add(sz) > file_len {
            break;
        }
        top.push((pos, sz, typ, hdr));
        pos += sz;
    }

    let mut ftyp_range: Option<(u64, u64)> = None;
    let mut moov_range: Option<(u64, u64, usize)> = None;
    let mut frags: Vec<(u64, u64, usize, u64, u64)> = Vec::new();

    let mut i = 0;
    while i < top.len() {
        let (off, sz, typ, hdr) = top[i];
        if &typ == b"ftyp" {
            ftyp_range = Some((off, off + sz));
        } else if &typ == b"moov" {
            moov_range = Some((off, off + sz, hdr));
        } else if &typ == b"moof" && i + 1 < top.len() && &top[i + 1].2 == b"mdat" {
            let (mo, ms, _, _) = top[i + 1];
            frags.push((off, off + sz, hdr, mo, mo + ms));
            i += 1;
        }
        i += 1;
    }

    let (ft_s, ft_e) = ftyp_range.ok_or_else(|| "В файле не найден ftyp".to_string())?;
    let (mv_s, mv_e, mv_hdr) = moov_range.ok_or_else(|| "В файле не найден moov".to_string())?;
    if frags.is_empty() {
        return Err("Файл не фрагментирован (нужен режим micro-fMP4 или H.264 fMP4)".to_string());
    }

    let ftyp = read_box_range(&mut reader, ft_s, ft_e)?;
    let mut moov = read_box_range(&mut reader, mv_s, mv_e)?;

    // узнаём таймскейлы треков и позиции duration в moov
    let mut track_timescale = std::collections::HashMap::<u32, u32>::new();
    let mut mvhd_patch: Option<(usize, u8, u32)> = None;
    let mut mehd_patch: Option<(usize, u8)> = None;
    let mut tkhd_patches: Vec<(u32, usize, u8)> = Vec::new();
    let mut mdhd_patches: Vec<(u32, usize, u8, u32)> = Vec::new();

    for (co, cs, ct, ch) in iter_boxes(&moov, mv_hdr, moov.len()) {
        if &ct == b"mvhd" && co + ch + 20 <= co + cs {
            let ver = moov[co + ch];
            if ver == 1 && co + ch + 32 <= co + cs {
                let ts = read_u32_be(&moov, co + ch + 20).unwrap_or(1000);
                mvhd_patch = Some((co + ch + 24, 1, ts));
            } else if ver == 0 {
                let ts = read_u32_be(&moov, co + ch + 12).unwrap_or(1000);
                mvhd_patch = Some((co + ch + 16, 0, ts));
            }
        } else if &ct == b"mvex" {
            for (mo, ms, mt, mh) in iter_boxes(&moov, co + ch, co + cs) {
                if &mt == b"mehd" && mo + mh + 8 <= mo + ms {
                    let ver = moov[mo + mh];
                    mehd_patch = Some((mo + mh + 4, ver));
                }
            }
        } else if &ct == b"trak" {
            let mut tid = 0u32;
            let mut tk_p = None;
            let mut md_p = None;
            for (to, ts, tt, th) in iter_boxes(&moov, co + ch, co + cs) {
                if &tt == b"tkhd" && to + th + 24 <= to + ts {
                    let ver = moov[to + th];
                    if ver == 1 && to + th + 36 <= to + ts {
                        tid = read_u32_be(&moov, to + th + 20).unwrap_or(0);
                        tk_p = Some((to + th + 28, 1));
                    } else if ver == 0 {
                        tid = read_u32_be(&moov, to + th + 12).unwrap_or(0);
                        tk_p = Some((to + th + 20, 0));
                    }
                } else if &tt == b"mdia" {
                    for (mdo, mds, mdt, mdh) in iter_boxes(&moov, to + th, to + ts) {
                        if &mdt == b"mdhd" && mdo + mdh + 24 <= mdo + mds {
                            let ver = moov[mdo + mdh];
                            if ver == 1 && mdo + mdh + 32 <= mdo + mds {
                                let tsc = read_u32_be(&moov, mdo + mdh + 20).unwrap_or(90_000);
                                md_p = Some((mdo + mdh + 24, 1, tsc));
                            } else if ver == 0 {
                                let tsc = read_u32_be(&moov, mdo + mdh + 12).unwrap_or(90_000);
                                md_p = Some((mdo + mdh + 16, 0, tsc));
                            }
                        }
                    }
                }
            }
            if tid != 0 {
                if let Some((pos, ver)) = tk_p {
                    tkhd_patches.push((tid, pos, ver));
                }
                if let Some((pos, ver, tsc)) = md_p {
                    track_timescale.insert(tid, tsc);
                    mdhd_patches.push((tid, pos, ver, tsc));
                }
            }
        }
    }

    // парсим тайминги каждого фрагмента (video track = 1 или первый)
    struct FragInfo {
        moof_s: u64,
        moof_e: u64,
        mdat_s: u64,
        mdat_e: u64,
        mfhd_seq_pos: Option<usize>,
        tfdts: Vec<(u32, usize, u8, u64)>,
        track_durs: Vec<(u32, u64)>,
        vid_start_ms: u64,
        vid_end_ms: u64,
        vid_dur_ts: u64,
    }

    let mut parsed: Vec<FragInfo> = Vec::with_capacity(frags.len());
    for (ms, me, m_hdr, ds, de) in frags {
        let moof_bytes = read_box_range(&mut reader, ms, me)?;
        let mut mfhd_seq_pos = None;
        let mut tfdts = Vec::new();
        let mut track_durs = Vec::new();
        let mut vid_dt = 0u64;
        let mut vid_dur = 0u64;
        let mut vid_ts = VIDEO_TIMESCALE;

        for (co, cs, ct, ch) in iter_boxes(&moof_bytes, m_hdr, moof_bytes.len()) {
            if &ct == b"mfhd" && co + ch + 8 <= co + cs {
                mfhd_seq_pos = Some(co + ch + 4);
            } else if &ct == b"traf" {
                let mut tid = 0u32;
                let mut default_dur = 0u32;
                let mut dt = 0u64;
                let mut tr_dur = 0u64;
                for (to, ts, tt, th) in iter_boxes(&moof_bytes, co + ch, co + cs) {
                    if &tt == b"tfhd" && to + th + 8 <= to + ts {
                        let flags = read_u32_be(&moof_bytes, to + th).unwrap_or(0) & 0x00FF_FFFF;
                        tid = read_u32_be(&moof_bytes, to + th + 4).unwrap_or(0);
                        let mut cur = to + th + 8;
                        if (flags & 0x01) != 0 { cur += 8; }
                        if (flags & 0x02) != 0 { cur += 4; }
                        if (flags & 0x08) != 0 {
                            default_dur = read_u32_be(&moof_bytes, cur).unwrap_or(0);
                        }
                    } else if &tt == b"tfdt" && to + th + 8 <= to + ts {
                        let ver = moof_bytes[to + th];
                        if ver == 1 && to + th + 12 <= to + ts {
                            dt = read_u64_be(&moof_bytes, to + th + 4).unwrap_or(0);
                            tfdts.push((tid, to + th + 4, 1, dt));
                        } else if ver == 0 {
                            dt = read_u32_be(&moof_bytes, to + th + 4).unwrap_or(0) as u64;
                            tfdts.push((tid, to + th + 4, 0, dt));
                        }
                    } else if &tt == b"trun" && to + th + 8 <= to + ts {
                        let flags = read_u32_be(&moof_bytes, to + th).unwrap_or(0) & 0x00FF_FFFF;
                        let count = read_u32_be(&moof_bytes, to + th + 4).unwrap_or(0) as usize;
                        let mut cur = to + th + 8;
                        if (flags & 0x01) != 0 { cur += 4; }
                        if (flags & 0x04) != 0 { cur += 4; }
                        let has_dur = (flags & 0x100) != 0;
                        let has_sz = (flags & 0x200) != 0;
                        let has_fl = (flags & 0x400) != 0;
                        let has_cto = (flags & 0x800) != 0;
                        let stride = (has_dur as usize + has_sz as usize + has_fl as usize + has_cto as usize) * 4;
                        if has_dur {
                            for s_i in 0..count {
                                let p = cur + s_i * stride;
                                if let Some(d) = read_u32_be(&moof_bytes, p) {
                                    tr_dur += d as u64;
                                }
                            }
                        } else {
                            tr_dur = (count as u64) * (default_dur as u64);
                        }
                    }
                }
                if tid != 0 {
                    track_durs.push((tid, tr_dur));
                }
                if tid == 1 || (vid_dur == 0 && tid != 0) {
                    vid_dt = dt;
                    vid_dur = tr_dur;
                    vid_ts = *track_timescale.get(&tid).unwrap_or(&VIDEO_TIMESCALE);
                }
            }
        }
        let s_ms = vid_dt * 1000 / (vid_ts.max(1) as u64);
        let e_ms = (vid_dt + vid_dur) * 1000 / (vid_ts.max(1) as u64);
        parsed.push(FragInfo {
            moof_s: ms,
            moof_e: me,
            mdat_s: ds,
            mdat_e: de,
            mfhd_seq_pos,
            tfdts,
            track_durs,
            vid_start_ms: s_ms,
            vid_end_ms: e_ms,
            vid_dur_ts: vid_dur,
        });
    }

    let selected: Vec<&FragInfo> = parsed
        .iter()
        .filter(|f| f.vid_end_ms > start_ms && f.vid_start_ms < end_ms)
        .collect();
    if selected.is_empty() {
        return Err("В выбранном диапазоне нет видеофрагментов".to_string());
    }

    // базовый tfdt первого появления каждого трека среди всех выбранных фрагментов
    let mut base_dt = std::collections::HashMap::<u32, u64>::new();
    let mut track_total_dur = std::collections::HashMap::<u32, u64>::new();
    for f in &selected {
        for &(tid, _, _, dt) in &f.tfdts {
            base_dt.entry(tid).or_insert(dt);
        }
        for &(tid, dur) in &f.track_durs {
            *track_total_dur.entry(tid).or_insert(0) += dur;
        }
    }
    let total_vid_dur_ts: u64 = track_total_dur
        .get(&1)
        .copied()
        .unwrap_or_else(|| selected.iter().map(|f| f.vid_dur_ts).sum());
    let vid_tsc = *track_timescale.get(&1).unwrap_or(&VIDEO_TIMESCALE) as u64;
    let total_dur_ms = total_vid_dur_ts * 1000 / vid_tsc.max(1);

    let write_dur = |buf: &mut [u8], pos: usize, ver: u8, val: u64| {
        if ver == 1 {
            write_u64_be_slice(buf, pos, val);
        } else if pos + 4 <= buf.len() {
            buf[pos..pos + 4].copy_from_slice(&(val.min(u32::MAX as u64) as u32).to_be_bytes());
        }
    };
    if let Some((pos, ver, ts)) = mvhd_patch {
        write_dur(&mut moov, pos, ver, total_dur_ms * (ts as u64) / 1000);
    }
    if let Some((pos, ver)) = mehd_patch {
        let mvhd_ts = mvhd_patch.map(|x| x.2).unwrap_or(1000) as u64;
        write_dur(&mut moov, pos, ver, total_dur_ms * mvhd_ts / 1000);
    }
    for &(_, pos, ver) in &tkhd_patches {
        let mvhd_ts = mvhd_patch.map(|x| x.2).unwrap_or(1000) as u64;
        write_dur(&mut moov, pos, ver, total_dur_ms * mvhd_ts / 1000);
    }
    for &(tid, pos, ver, tsc) in &mdhd_patches {
        let dur_ts = track_total_dur
            .get(&tid)
            .copied()
            .unwrap_or_else(|| total_dur_ms * (tsc as u64) / 1000);
        write_dur(&mut moov, pos, ver, dur_ts);
    }

    let out_file = File::create(output_path).map_err(|e| format!("Ошибка создания файла: {}", e))?;
    let mut writer = BufWriter::with_capacity(1024 * 1024, out_file);
    writer.write_all(&ftyp).map_err(|e| e.to_string())?;
    writer.write_all(&moov).map_err(|e| e.to_string())?;
    let mut written = (ftyp.len() + moov.len()) as u64;
    let mut copy_buf = vec![0u8; 1024 * 1024];

    for (idx, f) in selected.iter().enumerate() {
        let mut moof = read_box_range(&mut reader, f.moof_s, f.moof_e)?;
        if let Some(pos) = f.mfhd_seq_pos {
            if pos + 4 <= moof.len() {
                moof[pos..pos + 4].copy_from_slice(&((idx as u32) + 1).to_be_bytes());
            }
        }
        for &(tid, pos, ver, dt) in &f.tfdts {
            let rebased = dt.saturating_sub(*base_dt.get(&tid).unwrap_or(&0));
            if ver == 1 {
                write_u64_be_slice(&mut moof, pos, rebased);
            } else if pos + 4 <= moof.len() {
                moof[pos..pos + 4].copy_from_slice(&(rebased.min(u32::MAX as u64) as u32).to_be_bytes());
            }
        }
        writer.write_all(&moof).map_err(|e| e.to_string())?;
        written += moof.len() as u64;
        written += copy_range_chunked(&mut reader, &mut writer, f.mdat_s, f.mdat_e, &mut copy_buf)?;
    }
    writer.flush().map_err(|e| e.to_string())?;
    Ok(written)
}
