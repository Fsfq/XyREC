use std::fs::File;
use std::io::{BufWriter, Seek, SeekFrom, Write};
use std::path::Path;
use std::sync::OnceLock;

use windows::core::{Interface, GUID, HSTRING};
use windows::Win32::Graphics::Direct3D11::ID3D11Texture2D;
use windows::Win32::Media::MediaFoundation::{
    eAVEncCommonRateControlMode_CBR, eAVEncCommonRateControlMode_Quality,
    eAVEncCommonRateControlMode_UnconstrainedVBR, eAVEncH264VProfile_High,
    eAVEncH265VProfile_Main_420_8, ICodecAPI, IMF2DBuffer,
    IMFAttributes, IMFDXGIDeviceManager, IMFMediaBuffer, IMFMediaType, IMFSample, IMFSinkWriter,
    MFAudioFormat_AAC, MFAudioFormat_PCM, MFCreateAttributes, MFCreateDXGIDeviceManager,
    MFCreateDXGISurfaceBuffer, MFCreateMediaType, MFCreateMemoryBuffer, MFCreateSample,
    MFCreateSinkWriterFromURL, MFMediaType_Audio, MFMediaType_Video, MFNominalRange_0_255,
    MFNominalRange_16_235, MFStartup, MFVideoFormat_H264,
    MFVideoFormat_HEVC, MFVideoFormat_NV12, MFVideoFormat_RGB32, MFVideoChromaSubsampling_MPEG2,
    MFVideoInterlace_Progressive,
    MFVideoPrimaries_BT709, MFVideoTransFunc_709, MFVideoTransferMatrix_BT709,
    CODECAPI_AVEncCommonMaxBitRate, CODECAPI_AVEncCommonQuality,
    CODECAPI_AVEncCommonQualityVsSpeed, CODECAPI_AVEncCommonRateControlMode,
    CODECAPI_AVEncH264CABACEnable, CODECAPI_AVEncMPVDefaultBPictureCount,
    CODECAPI_AVEncMPVGOPSize, MFSTARTUP_NOSOCKET,
    MF_MT_ALL_SAMPLES_INDEPENDENT, MF_MT_AUDIO_AVG_BYTES_PER_SECOND,
    MF_MT_AUDIO_BITS_PER_SAMPLE, MF_MT_AUDIO_BLOCK_ALIGNMENT, MF_MT_AUDIO_NUM_CHANNELS,
    MF_MT_AUDIO_SAMPLES_PER_SECOND, MF_MT_AVG_BITRATE, MF_MT_DEFAULT_STRIDE, MF_MT_FRAME_RATE,
    MF_MT_FRAME_SIZE, MF_MT_INTERLACE_MODE, MF_MT_MAJOR_TYPE, MF_MT_MPEG2_PROFILE,
    MF_MT_PIXEL_ASPECT_RATIO, MF_MT_SUBTYPE, MF_MT_TRANSFER_FUNCTION,
    MF_MT_VIDEO_CHROMA_SITING, MF_MT_VIDEO_NOMINAL_RANGE,
    MF_MT_VIDEO_PRIMARIES, MF_MT_YUV_MATRIX, MF_READWRITE_ENABLE_HARDWARE_TRANSFORMS,
    MF_SINK_WRITER_D3D_MANAGER, MF_SINK_WRITER_DISABLE_THROTTLING, MF_TRANSCODE_CONTAINERTYPE,
    MFTranscodeContainerType_FMPEG4,
    MF_LOW_LATENCY, MFVideoFormat_AV1, MFTranscodeContainerType_MPEG4,
    MF_VERSION,
};
use windows::Win32::Foundation::{VARIANT_FALSE, VARIANT_TRUE};
use windows::Win32::System::Variant::{
    VARIANT, VARIANT_0, VARIANT_0_0, VARIANT_0_0_0, VT_BOOL, VT_UI4,
};

fn variant_u32(val: u32) -> VARIANT {
    VARIANT {
        Anonymous: VARIANT_0 {
            Anonymous: std::mem::ManuallyDrop::new(VARIANT_0_0 {
                vt: VT_UI4,
                wReserved1: 0,
                wReserved2: 0,
                wReserved3: 0,
                Anonymous: VARIANT_0_0_0 { lVal: val as i32 },
            }),
        },
    }
}

fn variant_bool(val: bool) -> VARIANT {
    VARIANT {
        Anonymous: VARIANT_0 {
            Anonymous: std::mem::ManuallyDrop::new(VARIANT_0_0 {
                vt: VT_BOOL,
                wReserved1: 0,
                wReserved2: 0,
                wReserved3: 0,
                Anonymous: VARIANT_0_0_0 {
                    boolVal: if val { VARIANT_TRUE } else { VARIANT_FALSE },
                },
            }),
        },
    }
}

use crate::audio::{AUDIO_BITS, AUDIO_CHANNELS, AUDIO_SAMPLE_RATE};
use crate::d3d::D3dContext;
use crate::types::{ColorRange, EncoderPreset, RateControlMode, VideoCodec};

static MF_INIT: OnceLock<bool> = OnceLock::new();

pub fn ensure_mf_started() -> windows::core::Result<()> {
    let ok = *MF_INIT.get_or_init(|| unsafe { MFStartup(MF_VERSION, MFSTARTUP_NOSOCKET).is_ok() });
    if ok {
        Ok(())
    } else {
        unsafe { MFStartup(MF_VERSION, MFSTARTUP_NOSOCKET) }
    }
}

#[inline]
fn pack_u32_pair(hi: u32, lo: u32) -> u64 {
    ((hi as u64) << 32) | (lo as u64)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum VideoInputPath {
    GpuNv12,
    CpuRgb32,
}

pub struct Mp4Encoder {
    writer: IMFSinkWriter,
    video_stream: Option<u32>,
    audio_stream: Option<u32>,
    pub input_path: VideoInputPath,
    pub encoder_label: String,
    pub width: u32,
    pub height: u32,
    finalized: bool,
    _dxgi_manager: Option<IMFDXGIDeviceManager>,
    audio_sample_pool: Vec<(IMFSample, IMFMediaBuffer, u32)>,
    cpu_sample_pool: Vec<(IMFSample, IMFMediaBuffer, u32)>,
    nv12_sample_pool: Vec<(ID3D11Texture2D, IMFSample, IMFMediaBuffer, u32)>,
}

#[inline]
unsafe fn is_sample_exclusively_owned(sample: &IMFSample, buffer: &IMFMediaBuffer) -> bool {
    let s_raw = sample.as_raw();
    let s_vtbl = *(s_raw as *const *const windows_core::IUnknown_Vtbl);
    let s_refs = ((*s_vtbl).AddRef)(s_raw as *mut _);
    ((*s_vtbl).Release)(s_raw as *mut _);
    if s_refs != 2 {
        return false;
    }
    let b_raw = buffer.as_raw();
    let b_vtbl = *(b_raw as *const *const windows_core::IUnknown_Vtbl);
    let b_refs = ((*b_vtbl).AddRef)(b_raw as *mut _);
    ((*b_vtbl).Release)(b_raw as *mut _);
    b_refs == 3
}

unsafe fn acquire_pooled_sample(
    pool: &mut Vec<(IMFSample, IMFMediaBuffer, u32)>,
    max_pool: usize,
    needed_len: u32,
) -> windows::core::Result<(IMFSample, IMFMediaBuffer)> {
    for entry in pool.iter() {
        if entry.2 >= needed_len && is_sample_exclusively_owned(&entry.0, &entry.1) {
            return Ok((entry.0.clone(), entry.1.clone()));
        }
    }
    let buffer = MFCreateMemoryBuffer(needed_len)?;
    let sample = MFCreateSample()?;
    sample.AddBuffer(&buffer)?;
    if pool.len() < max_pool {
        pool.push((sample.clone(), buffer.clone(), needed_len));
    }
    Ok((sample, buffer))
}

unsafe impl Send for Mp4Encoder {}

impl Mp4Encoder {
    #[allow(clippy::too_many_arguments)]
    pub fn create_video_mp4(
        output_path: &Path,
        d3d: &D3dContext,
        width: u32,
        height: u32,
        fps: u32,
        bitrate_kbps: u32,
        codec: VideoCodec,
        prefer_hardware: bool,
        color_range: ColorRange,
        rate_control: RateControlMode,
        quality: u32,
        keyframe_interval_sec: u32,
        encoder_preset: EncoderPreset,
        with_audio: bool,
        audio_bitrate_kbps: u32,
    ) -> windows::core::Result<Self> {
        ensure_mf_started()?;

        let mut attempts: Vec<(VideoCodec, bool, VideoInputPath, &str)> = Vec::new();
        if prefer_hardware {
            if codec == VideoCodec::Av1 {
                attempts.push((VideoCodec::Av1, true, VideoInputPath::GpuNv12, "AV1 GPU HW"));
                attempts.push((VideoCodec::Av1, true, VideoInputPath::CpuRgb32, "AV1 HW Hybrid"));
                attempts.push((VideoCodec::Hevc, true, VideoInputPath::GpuNv12, "HEVC GPU HW"));
            } else if codec == VideoCodec::Hevc {
                attempts.push((VideoCodec::Hevc, true, VideoInputPath::GpuNv12, "HEVC GPU HW"));
                attempts.push((VideoCodec::Hevc, true, VideoInputPath::CpuRgb32, "HEVC HW Hybrid"));
            }
            attempts.push((VideoCodec::H264, true, VideoInputPath::GpuNv12, "H.264 GPU HW"));
            attempts.push((VideoCodec::H264, true, VideoInputPath::CpuRgb32, "H.264 HW Hybrid"));
        }
        attempts.push((VideoCodec::H264, false, VideoInputPath::CpuRgb32, "H.264 CPU"));

        let mut last_err = None;
        for (try_codec, try_hw, try_path, label) in attempts {
            let _ = std::fs::remove_file(output_path);
            match Self::try_init_video(
                output_path,
                d3d,
                width,
                height,
                fps,
                bitrate_kbps,
                try_codec,
                try_hw,
                try_path,
                label,
                color_range,
                rate_control,
                quality,
                keyframe_interval_sec,
                encoder_preset,
                with_audio,
                audio_bitrate_kbps,
            ) {
                Ok(enc) => return Ok(enc),
                Err(e) => {
                    last_err = Some(e);
                }
            }
        }

        Err(last_err.unwrap_or_else(windows::core::Error::from_thread))
    }

    #[allow(clippy::too_many_arguments)]
    fn try_init_video(
        output_path: &Path,
        d3d: &D3dContext,
        width: u32,
        height: u32,
        fps: u32,
        bitrate_kbps: u32,
        codec: VideoCodec,
        use_hw: bool,
        input_path: VideoInputPath,
        label: &str,
        color_range: ColorRange,
        rate_control: RateControlMode,
        quality: u32,
        keyframe_interval_sec: u32,
        encoder_preset: EncoderPreset,
        with_audio: bool,
        audio_bitrate_kbps: u32,
    ) -> windows::core::Result<Self> {
        unsafe {
            let mut attrs: Option<IMFAttributes> = None;
            MFCreateAttributes(&mut attrs, 6)?;
            let attrs = attrs.ok_or_else(windows::core::Error::from_thread)?;

            let container = match codec {
                VideoCodec::H264 => MFTranscodeContainerType_FMPEG4,
                VideoCodec::Hevc | VideoCodec::Av1 => MFTranscodeContainerType_MPEG4,
            };
            attrs.SetGUID(&MF_TRANSCODE_CONTAINERTYPE, &container)?;
            attrs.SetUINT32(&MF_READWRITE_ENABLE_HARDWARE_TRANSFORMS, if use_hw { 1 } else { 0 })?;
            attrs.SetUINT32(&MF_SINK_WRITER_DISABLE_THROTTLING, 1)?;
            if fps >= 120 || encoder_preset == EncoderPreset::Speed {
                let _ = attrs.SetUINT32(&MF_LOW_LATENCY, 1);
            }

            let mut dxgi_manager_keep: Option<IMFDXGIDeviceManager> = None;
            if input_path == VideoInputPath::GpuNv12 {
                let mut reset_token: u32 = 0;
                let mut mgr: Option<IMFDXGIDeviceManager> = None;
                MFCreateDXGIDeviceManager(&mut reset_token, &mut mgr)?;
                let mgr = mgr.ok_or_else(windows::core::Error::from_thread)?;
                mgr.ResetDevice(&d3d.device, reset_token)?;
                attrs.SetUnknown(&MF_SINK_WRITER_D3D_MANAGER, &mgr)?;
                dxgi_manager_keep = Some(mgr);
            }

            let url = HSTRING::from(output_path.as_os_str());
            let writer = MFCreateSinkWriterFromURL(&url, None, &attrs)?;

            let nominal_range = match color_range {
                ColorRange::Full => MFNominalRange_0_255.0 as u32,
                ColorRange::Limited => MFNominalRange_16_235.0 as u32,
            };

            let out_video: IMFMediaType = MFCreateMediaType()?;
            out_video.SetGUID(&MF_MT_MAJOR_TYPE, &MFMediaType_Video)?;
            let subtype = match codec {
                VideoCodec::H264 => MFVideoFormat_H264,
                VideoCodec::Hevc => MFVideoFormat_HEVC,
                VideoCodec::Av1 => MFVideoFormat_AV1,
            };
            out_video.SetGUID(&MF_MT_SUBTYPE, &subtype)?;
            out_video.SetUINT32(&MF_MT_AVG_BITRATE, bitrate_kbps.clamp(1000, 120_000) * 1000)?;
            out_video.SetUINT32(&MF_MT_INTERLACE_MODE, MFVideoInterlace_Progressive.0 as u32)?;
            out_video.SetUINT64(&MF_MT_FRAME_SIZE, pack_u32_pair(width, height))?;
            out_video.SetUINT64(&MF_MT_FRAME_RATE, pack_u32_pair(fps, 1))?;
            out_video.SetUINT64(&MF_MT_PIXEL_ASPECT_RATIO, pack_u32_pair(1, 1))?;
            out_video.SetUINT32(&MF_MT_YUV_MATRIX, MFVideoTransferMatrix_BT709.0 as u32)?;
            out_video.SetUINT32(&MF_MT_VIDEO_PRIMARIES, MFVideoPrimaries_BT709.0 as u32)?;
            out_video.SetUINT32(&MF_MT_TRANSFER_FUNCTION, MFVideoTransFunc_709.0 as u32)?;
            out_video.SetUINT32(&MF_MT_VIDEO_NOMINAL_RANGE, nominal_range)?;
            let _ = out_video.SetUINT32(
                &MF_MT_VIDEO_CHROMA_SITING,
                MFVideoChromaSubsampling_MPEG2.0 as u32,
            );
            if codec == VideoCodec::H264 {
                let _ = out_video.SetUINT32(&MF_MT_MPEG2_PROFILE, eAVEncH264VProfile_High.0 as u32);
            } else if codec == VideoCodec::Hevc {
                let _ = out_video
                    .SetUINT32(&MF_MT_MPEG2_PROFILE, eAVEncH265VProfile_Main_420_8.0 as u32);
            }

            let video_stream = writer.AddStream(&out_video)?;

            let in_video: IMFMediaType = MFCreateMediaType()?;
            in_video.SetGUID(&MF_MT_MAJOR_TYPE, &MFMediaType_Video)?;
            match input_path {
                VideoInputPath::GpuNv12 => {
                    in_video.SetGUID(&MF_MT_SUBTYPE, &MFVideoFormat_NV12)?;
                    in_video.SetUINT32(&MF_MT_YUV_MATRIX, MFVideoTransferMatrix_BT709.0 as u32)?;
                    in_video.SetUINT32(&MF_MT_VIDEO_NOMINAL_RANGE, nominal_range)?;
                    let _ = in_video.SetUINT32(
                        &MF_MT_VIDEO_CHROMA_SITING,
                        MFVideoChromaSubsampling_MPEG2.0 as u32,
                    );
                }
                VideoInputPath::CpuRgb32 => {
                    in_video.SetGUID(&MF_MT_SUBTYPE, &MFVideoFormat_RGB32)?;
                    in_video.SetUINT32(&MF_MT_DEFAULT_STRIDE, width * 4)?;
                    in_video.SetUINT32(&MF_MT_VIDEO_NOMINAL_RANGE, MFNominalRange_0_255.0 as u32)?;
                }
            }
            in_video.SetUINT32(&MF_MT_VIDEO_PRIMARIES, MFVideoPrimaries_BT709.0 as u32)?;
            in_video.SetUINT32(&MF_MT_TRANSFER_FUNCTION, MFVideoTransFunc_709.0 as u32)?;
            in_video.SetUINT32(&MF_MT_INTERLACE_MODE, MFVideoInterlace_Progressive.0 as u32)?;
            in_video.SetUINT64(&MF_MT_FRAME_SIZE, pack_u32_pair(width, height))?;
            in_video.SetUINT64(&MF_MT_FRAME_RATE, pack_u32_pair(fps, 1))?;
            in_video.SetUINT64(&MF_MT_PIXEL_ASPECT_RATIO, pack_u32_pair(1, 1))?;
            in_video.SetUINT32(&MF_MT_ALL_SAMPLES_INDEPENDENT, 1)?;

            writer.SetInputMediaType(video_stream, &in_video, None)?;

            let mut codec_raw: *mut std::ffi::c_void = std::ptr::null_mut();
            if writer
                .GetServiceForStream(video_stream, &GUID::zeroed(), &ICodecAPI::IID, &mut codec_raw)
                .is_ok()
                && !codec_raw.is_null()
            {
                let codec_api = ICodecAPI::from_raw(codec_raw);
                let rc_val = match rate_control {
                    RateControlMode::Cbr => eAVEncCommonRateControlMode_CBR.0 as u32,
                    RateControlMode::Vbr => eAVEncCommonRateControlMode_UnconstrainedVBR.0 as u32,
                    RateControlMode::Quality => eAVEncCommonRateControlMode_Quality.0 as u32,
                };
                let v_rc = variant_u32(rc_val);
                let _ = codec_api.SetValue(&CODECAPI_AVEncCommonRateControlMode, &v_rc);

                if rate_control == RateControlMode::Vbr {
                    let max_bps = bitrate_kbps.clamp(1000, 120_000).saturating_mul(1750);
                    let _ = codec_api.SetValue(&CODECAPI_AVEncCommonMaxBitRate, &variant_u32(max_bps));
                }

                if rate_control == RateControlMode::Quality {
                    let v_q = variant_u32(quality.clamp(45, 95));
                    let _ = codec_api.SetValue(&CODECAPI_AVEncCommonQuality, &v_q);
                }

                let qvs = if fps >= 120 && encoder_preset == EncoderPreset::Balanced {
                    20u32
                } else {
                    match encoder_preset {
                        EncoderPreset::Speed => 20u32,
                        EncoderPreset::Balanced => 55u32,
                        EncoderPreset::Quality => 75u32,
                    }
                };
                let v_qvs = variant_u32(qvs);
                let _ = codec_api.SetValue(&CODECAPI_AVEncCommonQualityVsSpeed, &v_qvs);

                if codec == VideoCodec::H264 {
                    let v_cabac = variant_bool(true);
                    let _ = codec_api.SetValue(&CODECAPI_AVEncH264CABACEnable, &v_cabac);
                }

                if fps >= 120 || encoder_preset == EncoderPreset::Speed {
                    let _ = codec_api.SetValue(&CODECAPI_AVEncMPVDefaultBPictureCount, &variant_u32(0));
                }

                let gop = fps.saturating_mul(keyframe_interval_sec.clamp(1, 10)).max(1);
                let v_gop = variant_u32(gop);
                let _ = codec_api.SetValue(&CODECAPI_AVEncMPVGOPSize, &v_gop);
            }

            let audio_stream = if with_audio {
                Some(Self::configure_aac_stream(&writer, audio_bitrate_kbps)?)
            } else {
                None
            };

            writer.BeginWriting()?;

            Ok(Self {
                writer,
                video_stream: Some(video_stream),
                audio_stream,
                input_path,
                encoder_label: label.to_string(),
                width,
                height,
                finalized: false,
                _dxgi_manager: dxgi_manager_keep,
                audio_sample_pool: Vec::new(),
                cpu_sample_pool: Vec::new(),
                nv12_sample_pool: Vec::new(),
            })
        }
    }

    pub fn create_audio_only_m4a(
        output_path: &Path,
        audio_bitrate_kbps: u32,
    ) -> windows::core::Result<Self> {
        ensure_mf_started()?;
        unsafe {
            let mut attrs: Option<IMFAttributes> = None;
            MFCreateAttributes(&mut attrs, 3)?;
            let attrs = attrs.ok_or_else(windows::core::Error::from_thread)?;
            attrs.SetGUID(&MF_TRANSCODE_CONTAINERTYPE, &MFTranscodeContainerType_FMPEG4)?;
            attrs.SetUINT32(&MF_SINK_WRITER_DISABLE_THROTTLING, 1)?;

            let url = HSTRING::from(output_path.as_os_str());
            let writer = MFCreateSinkWriterFromURL(&url, None, &attrs)?;
            let audio_stream = Self::configure_aac_stream(&writer, audio_bitrate_kbps)?;
            writer.BeginWriting()?;

            Ok(Self {
                writer,
                video_stream: None,
                audio_stream: Some(audio_stream),
                input_path: VideoInputPath::CpuRgb32,
                encoder_label: format!("AAC {} kbps", normalize_aac_bitrate(audio_bitrate_kbps)),
                width: 0,
                height: 0,
                finalized: false,
                _dxgi_manager: None,
                audio_sample_pool: Vec::new(),
                cpu_sample_pool: Vec::new(),
                nv12_sample_pool: Vec::new(),
            })
        }
    }

    unsafe fn configure_aac_stream(
        writer: &IMFSinkWriter,
        bitrate_kbps: u32,
    ) -> windows::core::Result<u32> {
        let valid_kbps = normalize_aac_bitrate(bitrate_kbps);
        let out_audio: IMFMediaType = MFCreateMediaType()?;
        out_audio.SetGUID(&MF_MT_MAJOR_TYPE, &MFMediaType_Audio)?;
        out_audio.SetGUID(&MF_MT_SUBTYPE, &MFAudioFormat_AAC)?;
        out_audio.SetUINT32(&MF_MT_AUDIO_BITS_PER_SAMPLE, AUDIO_BITS as u32)?;
        out_audio.SetUINT32(&MF_MT_AUDIO_SAMPLES_PER_SECOND, AUDIO_SAMPLE_RATE)?;
        out_audio.SetUINT32(&MF_MT_AUDIO_NUM_CHANNELS, AUDIO_CHANNELS as u32)?;
        out_audio.SetUINT32(&MF_MT_AUDIO_AVG_BYTES_PER_SECOND, valid_kbps * 1000 / 8)?;

        let stream_index = writer.AddStream(&out_audio)?;

        let in_audio: IMFMediaType = MFCreateMediaType()?;
        in_audio.SetGUID(&MF_MT_MAJOR_TYPE, &MFMediaType_Audio)?;
        in_audio.SetGUID(&MF_MT_SUBTYPE, &MFAudioFormat_PCM)?;
        in_audio.SetUINT32(&MF_MT_AUDIO_BITS_PER_SAMPLE, AUDIO_BITS as u32)?;
        in_audio.SetUINT32(&MF_MT_AUDIO_SAMPLES_PER_SECOND, AUDIO_SAMPLE_RATE)?;
        in_audio.SetUINT32(&MF_MT_AUDIO_NUM_CHANNELS, AUDIO_CHANNELS as u32)?;
        let block_align = (AUDIO_CHANNELS as u32) * (AUDIO_BITS as u32 / 8);
        in_audio.SetUINT32(&MF_MT_AUDIO_BLOCK_ALIGNMENT, block_align)?;
        in_audio.SetUINT32(&MF_MT_AUDIO_AVG_BYTES_PER_SECOND, AUDIO_SAMPLE_RATE * block_align)?;

        writer.SetInputMediaType(stream_index, &in_audio, None)?;
        Ok(stream_index)
    }

    pub fn acquire_nv12_slot(
        &mut self,
        d3d: &D3dContext,
    ) -> Option<(usize, ID3D11Texture2D)> {
        unsafe {
            for (idx, entry) in self.nv12_sample_pool.iter().enumerate() {
                if is_sample_exclusively_owned(&entry.1, &entry.2) {
                    return Some((idx, entry.0.clone()));
                }
            }
            if self.nv12_sample_pool.len() < 40 {
                // запас под батчи AMD VCN (до 40 слотов)
                let tex = d3d.create_nv12_texture(self.width, self.height).ok()?;
                let buffer: IMFMediaBuffer =
                    MFCreateDXGISurfaceBuffer(&ID3D11Texture2D::IID, &tex, 0, false).ok()?;
                let len = if let Ok(buf2d) = buffer.cast::<IMF2DBuffer>() {
                    buf2d
                        .GetContiguousLength()
                        .unwrap_or(self.width * self.height * 3 / 2)
                } else {
                    self.width * self.height * 3 / 2
                };
                let sample = MFCreateSample().ok()?;
                sample.AddBuffer(&buffer).ok()?;
                let idx = self.nv12_sample_pool.len();
                let tex_clone = tex.clone();
                self.nv12_sample_pool.push((tex, sample, buffer, len));
                return Some((idx, tex_clone));
            }
        }
        None
    }

    pub fn write_gpu_nv12_slot(
        &mut self,
        slot: usize,
        pts_hns: i64,
        duration_hns: i64,
    ) -> windows::core::Result<()> {
        let Some(stream_idx) = self.video_stream else {
            return Ok(());
        };
        let Some((_, ref sample, ref buffer, len)) = self.nv12_sample_pool.get(slot) else {
            return Err(windows::core::Error::from(windows::Win32::Foundation::E_INVALIDARG));
        };
        unsafe {
            buffer.SetCurrentLength(*len)?;
            sample.SetSampleTime(pts_hns)?;
            sample.SetSampleDuration(duration_hns)?;
            self.writer.WriteSample(stream_idx, sample)?;
            Ok(())
        }
    }

    pub fn repeat_gpu_nv12_slot(
        &mut self,
        prev_slot: usize,
        d3d: &D3dContext,
        pts_hns: i64,
        duration_hns: i64,
    ) -> Option<usize> {
        let is_free = self
            .nv12_sample_pool
            .get(prev_slot)
            .map(|e| unsafe { is_sample_exclusively_owned(&e.1, &e.2) })
            .unwrap_or(false);
        if is_free {
            return self
                .write_gpu_nv12_slot(prev_slot, pts_hns, duration_hns)
                .ok()
                .map(|_| prev_slot);
        }
        let prev_tex = self.nv12_sample_pool.get(prev_slot)?.0.clone();
        let (new_slot, new_tex) = self.acquire_nv12_slot(d3d)?;
        unsafe {
            d3d.context.CopyResource(&new_tex, &prev_tex);
        }
        self.write_gpu_nv12_slot(new_slot, pts_hns, duration_hns)
            .ok()
            .map(|_| new_slot)
    }

    pub fn write_cpu_rgb32_frame(
        &mut self,
        bgra_bytes: &[u8],
        pts_hns: i64,
        duration_hns: i64,
    ) -> windows::core::Result<()> {
        let Some(stream_idx) = self.video_stream else {
            return Ok(());
        };
        let byte_len = bgra_bytes.len() as u32;
        unsafe {
            let (sample, buffer) =
                acquire_pooled_sample(&mut self.cpu_sample_pool, 2, byte_len)?;
            let mut dst_ptr = std::ptr::null_mut();
            buffer.Lock(&mut dst_ptr, None, None)?;
            std::ptr::copy_nonoverlapping(bgra_bytes.as_ptr(), dst_ptr, bgra_bytes.len());
            buffer.Unlock()?;
            buffer.SetCurrentLength(byte_len)?;

            sample.SetSampleTime(pts_hns)?;
            sample.SetSampleDuration(duration_hns)?;
            self.writer.WriteSample(stream_idx, &sample)?;
            Ok(())
        }
    }

    pub fn write_pcm_audio(
        &mut self,
        pcm_i16: &[i16],
        pts_hns: i64,
        duration_hns: i64,
    ) -> windows::core::Result<()> {
        let Some(stream_idx) = self.audio_stream else {
            return Ok(());
        };
        let byte_len = pcm_i16.len() * 2;
        unsafe {
            let (sample, buffer) =
                acquire_pooled_sample(&mut self.audio_sample_pool, 4, byte_len as u32)?;
            let mut dst_ptr = std::ptr::null_mut();
            buffer.Lock(&mut dst_ptr, None, None)?;
            std::ptr::copy_nonoverlapping(pcm_i16.as_ptr() as *const u8, dst_ptr, byte_len);
            buffer.Unlock()?;
            buffer.SetCurrentLength(byte_len as u32)?;

            sample.SetSampleTime(pts_hns)?;
            sample.SetSampleDuration(duration_hns)?;
            self.writer.WriteSample(stream_idx, &sample)?;
            Ok(())
        }
    }

    pub fn finalize(&mut self) -> windows::core::Result<()> {
        if !self.finalized {
            self.finalized = true;
            self.audio_sample_pool.clear();
            self.audio_sample_pool.shrink_to_fit();
            self.cpu_sample_pool.clear();
            self.cpu_sample_pool.shrink_to_fit();
            self.nv12_sample_pool.clear();
            self.nv12_sample_pool.shrink_to_fit();
            unsafe { self.writer.Finalize()? };
        }
        Ok(())
    }
}

impl Drop for Mp4Encoder {
    fn drop(&mut self) {
        let _ = self.finalize();
    }
}

pub(crate) fn normalize_aac_bitrate(kbps: u32) -> u32 {
    // Лимит AAC
    match kbps {
        0..=112 => 96,
        113..=144 => 128,
        145..=176 => 160,
        _ => 192,
    }
}

pub struct WavWriter {
    writer: BufWriter<File>,
    data_bytes: u32,
    finalized: bool,
}

impl WavWriter {
    pub fn create(path: &Path) -> std::io::Result<Self> {
        let file = File::create(path)?;
        let mut writer = BufWriter::new(file);
        writer.write_all(&[0u8; 44])?;
        Ok(Self {
            writer,
            data_bytes: 0,
            finalized: false,
        })
    }

    pub fn write_samples(&mut self, samples: &[i16]) -> std::io::Result<()> {
        let bytes = unsafe {
            std::slice::from_raw_parts(samples.as_ptr() as *const u8, samples.len() * 2)
        };
        self.writer.write_all(bytes)?;
        self.data_bytes = self.data_bytes.saturating_add(bytes.len() as u32);
        Ok(())
    }

    pub fn finalize(&mut self) -> std::io::Result<()> {
        if self.finalized {
            return Ok(());
        }
        self.finalized = true;
        self.writer.flush()?;
        let file = self.writer.get_mut();
        file.seek(SeekFrom::Start(0))?;
        let byte_rate = AUDIO_SAMPLE_RATE * (AUDIO_CHANNELS as u32) * (AUDIO_BITS as u32 / 8);
        let block_align = AUDIO_CHANNELS * (AUDIO_BITS / 8);
        let riff_size = 36u32.saturating_add(self.data_bytes);

        let mut header = [0u8; 44];
        header[0..4].copy_from_slice(b"RIFF");
        header[4..8].copy_from_slice(&riff_size.to_le_bytes());
        header[8..12].copy_from_slice(b"WAVE");
        header[12..16].copy_from_slice(b"fmt ");
        header[16..20].copy_from_slice(&16u32.to_le_bytes());
        header[20..22].copy_from_slice(&1u16.to_le_bytes());
        header[22..24].copy_from_slice(&AUDIO_CHANNELS.to_le_bytes());
        header[24..28].copy_from_slice(&AUDIO_SAMPLE_RATE.to_le_bytes());
        header[28..32].copy_from_slice(&byte_rate.to_le_bytes());
        header[32..34].copy_from_slice(&block_align.to_le_bytes());
        header[34..36].copy_from_slice(&AUDIO_BITS.to_le_bytes());
        header[36..40].copy_from_slice(b"data");
        header[40..44].copy_from_slice(&self.data_bytes.to_le_bytes());
        file.write_all(&header)?;
        file.flush()?;
        Ok(())
    }
}

impl Drop for WavWriter {
    fn drop(&mut self) {
        let _ = self.finalize();
    }
}
