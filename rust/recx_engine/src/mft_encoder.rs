use std::path::Path;
use std::time::{Duration, Instant};

use windows::core::Interface;
use windows::Win32::Foundation::{VARIANT_FALSE, VARIANT_TRUE};
use windows::Win32::Graphics::Direct3D11::ID3D11Texture2D;
use windows::Win32::Graphics::Dxgi::IDXGIDevice;
use windows::Win32::Media::MediaFoundation::{
    eAVEncCommonRateControlMode_CBR, eAVEncCommonRateControlMode_Quality,
    eAVEncCommonRateControlMode_UnconstrainedVBR, ICodecAPI, IMFActivate, IMFDXGIDeviceManager,
    IMFMediaBuffer, IMFMediaEventGenerator, IMFMediaType, IMFSample, IMFShutdown, IMFTransform,
    MEDIA_EVENT_GENERATOR_GET_EVENT_FLAGS, METransformDrainComplete, METransformHaveOutput,
    METransformNeedInput,
    MFAudioFormat_AAC, MFAudioFormat_PCM, MFCreateDXGIDeviceManager, MFCreateDXGISurfaceBuffer,
    MFCreateMediaType, MFCreateMemoryBuffer, MFCreateSample, MFMediaType_Audio, MFMediaType_Video,
    MFNominalRange_0_255, MFNominalRange_16_235, MFTEnumEx, MFVideoFormat_H264,
    MFVideoFormat_HEVC, MFVideoFormat_NV12, MFVideoInterlace_Progressive, MFVideoPrimaries_BT709,
    MFVideoTransFunc_709, MFVideoTransferMatrix_BT709, CODECAPI_AVEncCommonLowLatency,
    CODECAPI_AVEncCommonMaxBitRate, CODECAPI_AVEncCommonQuality,
    CODECAPI_AVEncCommonQualityVsSpeed, CODECAPI_AVEncCommonRateControlMode,
    CODECAPI_AVEncMPVDefaultBPictureCount, CODECAPI_AVEncMPVGOPSize, MFT_CATEGORY_AUDIO_ENCODER,
    MFT_CATEGORY_VIDEO_ENCODER, MFT_ENUM_FLAG_ASYNCMFT, MFT_ENUM_FLAG_HARDWARE,
    MFT_ENUM_FLAG_SORTANDFILTER, MFT_ENUM_FLAG_SYNCMFT, MFT_ENUM_HARDWARE_VENDOR_ID_Attribute,
    MFT_MESSAGE_COMMAND_DRAIN, MFT_MESSAGE_NOTIFY_BEGIN_STREAMING, MFT_MESSAGE_NOTIFY_END_OF_STREAM,
    MFT_MESSAGE_NOTIFY_START_OF_STREAM, MFT_MESSAGE_SET_D3D_MANAGER, MFT_OUTPUT_DATA_BUFFER,
    MFT_OUTPUT_STREAM_PROVIDES_SAMPLES, MFT_REGISTER_TYPE_INFO, MF_LOW_LATENCY, MF_MT_ALL_SAMPLES_INDEPENDENT,
    MF_MT_AUDIO_AVG_BYTES_PER_SECOND, MF_MT_AUDIO_BITS_PER_SAMPLE, MF_MT_AUDIO_BLOCK_ALIGNMENT,
    MF_MT_AUDIO_NUM_CHANNELS, MF_MT_AUDIO_SAMPLES_PER_SECOND, MF_MT_AVG_BITRATE, MF_MT_FRAME_RATE,
    MF_MT_FRAME_SIZE, MF_MT_INTERLACE_MODE, MF_MT_MAJOR_TYPE, MF_MT_PIXEL_ASPECT_RATIO,
    MF_MT_SUBTYPE, MF_MT_TRANSFER_FUNCTION, MF_MT_VIDEO_NOMINAL_RANGE, MF_MT_VIDEO_PRIMARIES,
    MF_MT_YUV_MATRIX, MF_TRANSFORM_ASYNC_UNLOCK,
};
use windows::Win32::System::Com::CoTaskMemFree;
use windows::Win32::System::Variant::{
    VARIANT, VARIANT_0, VARIANT_0_0, VARIANT_0_0_0, VT_BOOL, VT_UI4,
};

use crate::audio::{AUDIO_BITS, AUDIO_CHANNELS, AUDIO_SAMPLE_RATE};
use crate::d3d::D3dContext;
use crate::encoder::normalize_aac_bitrate;
use crate::fmp4::{MicroFmp4Muxer, VIDEO_TIMESCALE};
use crate::types::{ColorRange, EncoderPreset, RateControlMode, VideoCodec};

const MF_E_NOTACCEPTING: i32 = -1072861852;
const MF_E_TRANSFORM_NEED_MORE_INPUT: i32 = -1072861838;

fn variant_u32(val: u32) -> VARIANT {
    VARIANT {
        Anonymous: VARIANT_0 {
            Anonymous: std::mem::ManuallyDrop::new(VARIANT_0_0 {
                vt: VT_UI4,
                wReserved1: 0,
                wReserved2: 0,
                wReserved3: 0,
                Anonymous: VARIANT_0_0_0 { ulVal: val },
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

fn pack_u32(hi: u32, lo: u32) -> u64 {
    ((hi as u64) << 32) | (lo as u64)
}

unsafe fn take_matching_activate_and_free(
    ptr: *mut Option<IMFActivate>,
    count: u32,
    preferred_vendor_id: Option<u32>,
) -> windows::core::Result<IMFActivate> {
    if count == 0 || ptr.is_null() {
        if !ptr.is_null() {
            CoTaskMemFree(Some(ptr as *const _));
        }
        return Err(windows::core::Error::from(windows::Win32::Foundation::E_FAIL));
    }
    let slice = std::slice::from_raw_parts_mut(ptr, count as usize);
    let mut pick = 0usize;
    if let Some(vid) = preferred_vendor_id {
        let needle = format!("VEN_{vid:04X}");
        let mut buf = [0u16; 32];
        for (i, item) in slice.iter().enumerate() {
            let Some(act) = item.as_ref() else { continue };
            let mut len = 0u32;
            if act
                .GetString(
                    &MFT_ENUM_HARDWARE_VENDOR_ID_Attribute,
                    &mut buf,
                    Some(&mut len),
                )
                .is_ok()
            {
                let s = String::from_utf16_lossy(&buf[..len.min(buf.len() as u32) as usize]);
                if s.eq_ignore_ascii_case(&needle) {
                    pick = i;
                    break;
                }
            }
        }
    }
    let chosen = slice[pick].take();
    for item in slice.iter_mut() {
        std::ptr::drop_in_place(item);
    }
    CoTaskMemFree(Some(ptr as *const _));
    chosen.ok_or_else(windows::core::Error::from_thread)
}

unsafe fn is_sample_free(sample: &IMFSample, buffer: &IMFMediaBuffer) -> bool {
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

struct AacMft {
    mft: IMFTransform,
    provides_samples: bool,
    out_buf_bytes: u32,
    is_mic: bool,
}

impl AacMft {
    fn create(bitrate_kbps: u32, is_mic: bool) -> windows::core::Result<Self> {
        let valid_kbps = normalize_aac_bitrate(bitrate_kbps);
        unsafe {
            let out_info = MFT_REGISTER_TYPE_INFO {
                guidMajorType: MFMediaType_Audio,
                guidSubtype: MFAudioFormat_AAC,
            };
            let mut activates_ptr: *mut Option<IMFActivate> = std::ptr::null_mut();
            let mut count: u32 = 0;
            MFTEnumEx(
                MFT_CATEGORY_AUDIO_ENCODER,
                MFT_ENUM_FLAG_SYNCMFT | MFT_ENUM_FLAG_SORTANDFILTER,
                None,
                Some(&out_info),
                &mut activates_ptr,
                &mut count,
            )?;
            let activate = take_matching_activate_and_free(activates_ptr, count, None)?;
            let mft: IMFTransform = activate.ActivateObject()?;

            let in_type: IMFMediaType = MFCreateMediaType()?;
            in_type.SetGUID(&MF_MT_MAJOR_TYPE, &MFMediaType_Audio)?;
            in_type.SetGUID(&MF_MT_SUBTYPE, &MFAudioFormat_PCM)?;
            in_type.SetUINT32(&MF_MT_AUDIO_BITS_PER_SAMPLE, AUDIO_BITS as u32)?;
            in_type.SetUINT32(&MF_MT_AUDIO_SAMPLES_PER_SECOND, AUDIO_SAMPLE_RATE)?;
            in_type.SetUINT32(&MF_MT_AUDIO_NUM_CHANNELS, AUDIO_CHANNELS as u32)?;
            let block_align = (AUDIO_CHANNELS as u32) * (AUDIO_BITS as u32 / 8);
            in_type.SetUINT32(&MF_MT_AUDIO_BLOCK_ALIGNMENT, block_align)?;
            in_type.SetUINT32(&MF_MT_AUDIO_AVG_BYTES_PER_SECOND, AUDIO_SAMPLE_RATE * block_align)?;
            mft.SetInputType(0, &in_type, 0)?;

            let out_type: IMFMediaType = MFCreateMediaType()?;
            out_type.SetGUID(&MF_MT_MAJOR_TYPE, &MFMediaType_Audio)?;
            out_type.SetGUID(&MF_MT_SUBTYPE, &MFAudioFormat_AAC)?;
            out_type.SetUINT32(&MF_MT_AUDIO_BITS_PER_SAMPLE, AUDIO_BITS as u32)?;
            out_type.SetUINT32(&MF_MT_AUDIO_SAMPLES_PER_SECOND, AUDIO_SAMPLE_RATE)?;
            out_type.SetUINT32(&MF_MT_AUDIO_NUM_CHANNELS, AUDIO_CHANNELS as u32)?;
            out_type.SetUINT32(&MF_MT_AUDIO_AVG_BYTES_PER_SECOND, valid_kbps * 1000 / 8)?;
            mft.SetOutputType(0, &out_type, 0)?;

            let sinfo = mft.GetOutputStreamInfo(0)?;
            let provides = (sinfo.dwFlags & MFT_OUTPUT_STREAM_PROVIDES_SAMPLES.0 as u32) != 0;
            let out_buf_bytes = sinfo.cbSize.max(4096);

            mft.ProcessMessage(MFT_MESSAGE_NOTIFY_BEGIN_STREAMING, 0)?;
            mft.ProcessMessage(MFT_MESSAGE_NOTIFY_START_OF_STREAM, 0)?;
            Ok(Self {
                mft,
                provides_samples: provides,
                out_buf_bytes,
                is_mic,
            })
        }
    }

    fn encode_pcm(&mut self, pcm: &[i16], pts_hns: i64, muxer: &mut MicroFmp4Muxer) {
        let byte_len = std::mem::size_of_val(pcm) as u32;
        unsafe {
            let Ok(buf) = MFCreateMemoryBuffer(byte_len) else { return };
            let mut ptr = std::ptr::null_mut();
            if buf.Lock(&mut ptr, None, None).is_ok() {
                std::ptr::copy_nonoverlapping(pcm.as_ptr() as *const u8, ptr, byte_len as usize);
                let _ = buf.Unlock();
            }
            let _ = buf.SetCurrentLength(byte_len);
            let Ok(sample) = MFCreateSample() else { return };
            if sample.AddBuffer(&buf).is_err() {
                return;
            }
            let _ = sample.SetSampleTime(pts_hns);
            if self.mft.ProcessInput(0, &sample, 0).is_ok() {
                self.drain(muxer);
            }
        }
    }

    fn drain(&mut self, muxer: &mut MicroFmp4Muxer) {
        loop {
            let mut out_buf = [MFT_OUTPUT_DATA_BUFFER::default()];
            let allocated = if !self.provides_samples {
                unsafe {
                    let Ok(s) = MFCreateSample() else { break };
                    let Ok(b) = MFCreateMemoryBuffer(self.out_buf_bytes) else { break };
                    if s.AddBuffer(&b).is_err() {
                        break;
                    }
                    out_buf[0].pSample = std::mem::ManuallyDrop::new(Some(s.clone()));
                    Some(s)
                }
            } else {
                None
            };
            let mut status: u32 = 0;
            let hr = unsafe { self.mft.ProcessOutput(0, &mut out_buf, &mut status) };
            let returned_sample = unsafe { std::mem::ManuallyDrop::take(&mut out_buf[0].pSample) };
            if hr.is_err() {
                break;
            }
            let sample_opt = returned_sample.or(allocated);
            if let Some(sample) = sample_opt {
                unsafe {
                    if let Ok(buf) = sample.ConvertToContiguousBuffer() {
                        let mut ptr = std::ptr::null_mut();
                        let mut cur_len: u32 = 0;
                        if buf.Lock(&mut ptr, None, Some(&mut cur_len)).is_ok() {
                            if !ptr.is_null() && cur_len > 0 {
                                let bytes = std::slice::from_raw_parts(ptr, cur_len as usize);
                                if self.is_mic {
                                    muxer.push_mic_aac(bytes, 1024);
                                } else {
                                    muxer.push_aac(bytes, 1024);
                                }
                            }
                            let _ = buf.Unlock();
                        }
                    }
                }
            }
        }
    }

    fn finish(&mut self, muxer: &mut MicroFmp4Muxer) {
        unsafe {
            let _ = self.mft.ProcessMessage(MFT_MESSAGE_NOTIFY_END_OF_STREAM, 0);
            let _ = self.mft.ProcessMessage(MFT_MESSAGE_COMMAND_DRAIN, 0);
        }
        self.drain(muxer);
    }
}

impl Drop for AacMft {
    fn drop(&mut self) {
        if let Ok(sh) = self.mft.cast::<IMFShutdown>() {
            unsafe {
                let _ = sh.Shutdown();
            }
        }
    }
}

pub struct MftMicroFmp4Encoder {
    mft: IMFTransform,
    event_gen: IMFMediaEventGenerator,
    _dxgi_mgr: IMFDXGIDeviceManager,
    aac: Option<AacMft>,
    mic_aac: Option<AacMft>,
    muxer: Option<MicroFmp4Muxer>,
    pool: Vec<(ID3D11Texture2D, IMFSample, IMFMediaBuffer, u32)>,
    provides_samples: bool,
    out_buf_bytes: u32,
    need_input: i32,
    fps: u32,
    out_frame_idx: u64,
    last_sample_time_hns: Option<i64>,
    pub encoder_label: String,
    finalized: bool,
}

unsafe impl Send for MftMicroFmp4Encoder {}

impl MftMicroFmp4Encoder {
    #[allow(clippy::too_many_arguments)]
    pub fn create(
        output_path: &Path,
        d3d: &D3dContext,
        width: u32,
        height: u32,
        fps: u32,
        bitrate_kbps: u32,
        codec: VideoCodec,
        color_range: ColorRange,
        rate_control: RateControlMode,
        quality: u32,
        keyframe_interval_sec: u32,
        encoder_preset: EncoderPreset,
        audio_bitrate_kbps: u32,
        separate_tracks: bool,
    ) -> windows::core::Result<Self> {
        Self::create_inner(
            Some(output_path),
            0,
            d3d,
            width,
            height,
            fps,
            bitrate_kbps,
            codec,
            color_range,
            rate_control,
            quality,
            keyframe_interval_sec,
            encoder_preset,
            audio_bitrate_kbps,
            separate_tracks,
        )
    }

    #[allow(clippy::too_many_arguments)]
    pub fn create_replay(
        replay_sec: u32,
        d3d: &D3dContext,
        width: u32,
        height: u32,
        fps: u32,
        bitrate_kbps: u32,
        codec: VideoCodec,
        color_range: ColorRange,
        rate_control: RateControlMode,
        quality: u32,
        keyframe_interval_sec: u32,
        encoder_preset: EncoderPreset,
        audio_bitrate_kbps: u32,
        separate_tracks: bool,
    ) -> windows::core::Result<Self> {
        Self::create_inner(
            None,
            replay_sec,
            d3d,
            width,
            height,
            fps,
            bitrate_kbps,
            codec,
            color_range,
            rate_control,
            quality,
            keyframe_interval_sec,
            encoder_preset,
            audio_bitrate_kbps,
            separate_tracks,
        )
    }

    #[allow(clippy::too_many_arguments)]
    fn create_inner(
        output_path: Option<&Path>,
        replay_sec: u32,
        d3d: &D3dContext,
        width: u32,
        height: u32,
        fps: u32,
        bitrate_kbps: u32,
        codec: VideoCodec,
        color_range: ColorRange,
        rate_control: RateControlMode,
        quality: u32,
        keyframe_interval_sec: u32,
        encoder_preset: EncoderPreset,
        audio_bitrate_kbps: u32,
        separate_tracks: bool,
    ) -> windows::core::Result<Self> {
        let subtype = match codec {
            VideoCodec::Hevc => MFVideoFormat_HEVC,
            VideoCodec::H264 => MFVideoFormat_H264,
            VideoCodec::Av1 => {
                return Err(windows::core::Error::from(windows::Win32::Foundation::E_NOTIMPL));
            }
        };
        let label = match (codec, output_path.is_none()) {
            (VideoCodec::Hevc, true) => "HEVC Повтор",
            (VideoCodec::H264, true) => "H.264 Повтор",
            (VideoCodec::Hevc, false) => "HEVC MFT fMP4",
            (VideoCodec::H264, false) => "H.264 MFT fMP4",
            _ => "AV1 MFT fMP4",
        };

        let aac = AacMft::create(audio_bitrate_kbps, false).ok();
        let with_audio = aac.is_some();
        let mic_aac = if with_audio && separate_tracks {
            AacMft::create(audio_bitrate_kbps, true).ok()
        } else {
            None
        };
        let has_separate_mic = mic_aac.is_some();
        let muxer = if let Some(path) = output_path {
            MicroFmp4Muxer::create(path, codec, width, height, with_audio, has_separate_mic, 1000)
                .map_err(|_| windows::core::Error::from(windows::Win32::Foundation::E_FAIL))?
        } else {
            MicroFmp4Muxer::create_replay(codec, width, height, with_audio, has_separate_mic, 1000, replay_sec)
        };

        unsafe {
            let out_info = MFT_REGISTER_TYPE_INFO {
                guidMajorType: MFMediaType_Video,
                guidSubtype: subtype,
            };
            let mut activates_ptr: *mut Option<IMFActivate> = std::ptr::null_mut();
            let mut count: u32 = 0;
            MFTEnumEx(
                MFT_CATEGORY_VIDEO_ENCODER,
                MFT_ENUM_FLAG_HARDWARE | MFT_ENUM_FLAG_ASYNCMFT | MFT_ENUM_FLAG_SORTANDFILTER,
                None,
                Some(&out_info),
                &mut activates_ptr,
                &mut count,
            )?;
            let preferred_vendor_id = d3d
                .device
                .cast::<IDXGIDevice>()
                .ok()
                .and_then(|dev| dev.GetAdapter().ok())
                .and_then(|ad| ad.GetDesc().ok())
                .map(|desc| desc.VendorId);
            let activate = take_matching_activate_and_free(activates_ptr, count, preferred_vendor_id)?;
            let mft: IMFTransform = activate.ActivateObject()?;

            let use_low_latency = fps >= 120 || encoder_preset == EncoderPreset::Speed;
            if let Ok(attrs) = mft.GetAttributes() {
                let _ = attrs.SetUINT32(&MF_TRANSFORM_ASYNC_UNLOCK, 1);
                let _ = attrs.SetUINT32(&MF_LOW_LATENCY, if use_low_latency { 1 } else { 0 });
            }

            let mut reset_token: u32 = 0;
            let mut mgr = None;
            MFCreateDXGIDeviceManager(&mut reset_token, &mut mgr)?;
            let mgr = mgr.ok_or_else(windows::core::Error::from_thread)?;
            mgr.ResetDevice(&d3d.device, reset_token)?;
            mft.ProcessMessage(MFT_MESSAGE_SET_D3D_MANAGER, mgr.as_raw() as usize)?;

            if let Ok(codec_api) = mft.cast::<ICodecAPI>() {
                let _ = codec_api.SetValue(&CODECAPI_AVEncCommonLowLatency, &variant_bool(use_low_latency));
                let _ = codec_api.SetValue(&CODECAPI_AVEncMPVDefaultBPictureCount, &variant_u32(0));
                let rc_val = match rate_control {
                    RateControlMode::Cbr => eAVEncCommonRateControlMode_CBR.0 as u32,
                    RateControlMode::Vbr => eAVEncCommonRateControlMode_UnconstrainedVBR.0 as u32,
                    RateControlMode::Quality => eAVEncCommonRateControlMode_Quality.0 as u32,
                };
                let _ = codec_api.SetValue(&CODECAPI_AVEncCommonRateControlMode, &variant_u32(rc_val));
                if rate_control == RateControlMode::Vbr {
                    let max_bps = bitrate_kbps.clamp(1000, 120_000).saturating_mul(1750);
                    let _ = codec_api.SetValue(&CODECAPI_AVEncCommonMaxBitRate, &variant_u32(max_bps));
                }
                if rate_control == RateControlMode::Quality {
                    let _ = codec_api.SetValue(&CODECAPI_AVEncCommonQuality, &variant_u32(quality.clamp(45, 95)));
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
                let _ = codec_api.SetValue(&CODECAPI_AVEncCommonQualityVsSpeed, &variant_u32(qvs));
                let gop = fps.saturating_mul(keyframe_interval_sec.clamp(1, 10)).max(1);
                let _ = codec_api.SetValue(&CODECAPI_AVEncMPVGOPSize, &variant_u32(gop));
            }

            let nominal_range = match color_range {
                ColorRange::Full => MFNominalRange_0_255.0 as u32,
                ColorRange::Limited => MFNominalRange_16_235.0 as u32,
            };

            let out_type: IMFMediaType = MFCreateMediaType()?;
            out_type.SetGUID(&MF_MT_MAJOR_TYPE, &MFMediaType_Video)?;
            out_type.SetGUID(&MF_MT_SUBTYPE, &subtype)?;
            out_type.SetUINT32(&MF_MT_AVG_BITRATE, bitrate_kbps.clamp(1000, 120_000) * 1000)?;
            out_type.SetUINT32(&MF_MT_INTERLACE_MODE, MFVideoInterlace_Progressive.0 as u32)?;
            out_type.SetUINT64(&MF_MT_FRAME_SIZE, pack_u32(width, height))?;
            out_type.SetUINT64(&MF_MT_FRAME_RATE, pack_u32(fps, 1))?;
            out_type.SetUINT64(&MF_MT_PIXEL_ASPECT_RATIO, pack_u32(1, 1))?;
            out_type.SetUINT32(&MF_MT_YUV_MATRIX, MFVideoTransferMatrix_BT709.0 as u32)?;
            out_type.SetUINT32(&MF_MT_VIDEO_PRIMARIES, MFVideoPrimaries_BT709.0 as u32)?;
            out_type.SetUINT32(&MF_MT_TRANSFER_FUNCTION, MFVideoTransFunc_709.0 as u32)?;
            out_type.SetUINT32(&MF_MT_VIDEO_NOMINAL_RANGE, nominal_range)?;
            mft.SetOutputType(0, &out_type, 0)?;

            let in_type: IMFMediaType = MFCreateMediaType()?;
            in_type.SetGUID(&MF_MT_MAJOR_TYPE, &MFMediaType_Video)?;
            in_type.SetGUID(&MF_MT_SUBTYPE, &MFVideoFormat_NV12)?;
            in_type.SetUINT32(&MF_MT_INTERLACE_MODE, MFVideoInterlace_Progressive.0 as u32)?;
            in_type.SetUINT64(&MF_MT_FRAME_SIZE, pack_u32(width, height))?;
            in_type.SetUINT64(&MF_MT_FRAME_RATE, pack_u32(fps, 1))?;
            in_type.SetUINT64(&MF_MT_PIXEL_ASPECT_RATIO, pack_u32(1, 1))?;
            in_type.SetUINT32(&MF_MT_ALL_SAMPLES_INDEPENDENT, 1)?;
            in_type.SetUINT32(&MF_MT_YUV_MATRIX, MFVideoTransferMatrix_BT709.0 as u32)?;
            in_type.SetUINT32(&MF_MT_VIDEO_PRIMARIES, MFVideoPrimaries_BT709.0 as u32)?;
            in_type.SetUINT32(&MF_MT_TRANSFER_FUNCTION, MFVideoTransFunc_709.0 as u32)?;
            in_type.SetUINT32(&MF_MT_VIDEO_NOMINAL_RANGE, nominal_range)?;
            mft.SetInputType(0, &in_type, 0)?;

            let out_info = mft.GetOutputStreamInfo(0)?;
            let provides_samples = (out_info.dwFlags & MFT_OUTPUT_STREAM_PROVIDES_SAMPLES.0 as u32) != 0;
            let out_buf_bytes = out_info.cbSize.max(2 * 1024 * 1024);

            let mut pool = Vec::with_capacity(6);
            for _ in 0..6 {
                let tex = d3d.create_nv12_texture(width, height)?;
                let buffer: IMFMediaBuffer =
                    MFCreateDXGISurfaceBuffer(&ID3D11Texture2D::IID, &tex, 0, false)?;
                let len = width * height * 3 / 2;
                let sample = MFCreateSample()?;
                sample.AddBuffer(&buffer)?;
                pool.push((tex, sample, buffer, len));
            }

            mft.ProcessMessage(MFT_MESSAGE_NOTIFY_BEGIN_STREAMING, 0)?;
            mft.ProcessMessage(MFT_MESSAGE_NOTIFY_START_OF_STREAM, 0)?;
            let event_gen: IMFMediaEventGenerator = mft.cast()?;

            Ok(Self {
                mft,
                event_gen,
                _dxgi_mgr: mgr,
                aac,
                mic_aac,
                muxer: Some(muxer),
                pool,
                provides_samples,
                out_buf_bytes,
                need_input: 0,
                fps: fps.max(1),
                out_frame_idx: 0,
                last_sample_time_hns: None,
                encoder_label: label.to_string(),
                finalized: false,
            })
        }
    }

    pub fn poll_events(&mut self) {
        loop {
            match unsafe { self.event_gen.GetEvent(MEDIA_EVENT_GENERATOR_GET_EVENT_FLAGS(1)) } {
                Ok(ev) => {
                    if let Ok(t) = unsafe { ev.GetType() } {
                        if t == METransformNeedInput.0 as u32 {
                            self.need_input += 1;
                        } else if t == METransformHaveOutput.0 as u32 {
                            self.drain_output();
                        }
                    }
                }
                Err(_) => break,
            }
        }
    }

    pub fn extend_frames_duration(&mut self, count: u64) {
        if count == 0 {
            return;
        }
        let cur = (self.out_frame_idx as u128) * (VIDEO_TIMESCALE as u128) / (self.fps as u128);
        self.out_frame_idx += count;
        let next = (self.out_frame_idx as u128) * (VIDEO_TIMESCALE as u128) / (self.fps as u128);
        let extra = (next - cur).max(1) as u32;
        if let Some(ref mut muxer) = self.muxer {
            muxer.extend_last_video_duration(extra);
        }
    }

    pub fn save_replay_to(&mut self, path: &Path) -> std::io::Result<u64> {
        if let Some(ref mut muxer) = self.muxer {
            muxer.save_replay_to(path)
        } else {
            Err(std::io::Error::new(
                std::io::ErrorKind::Other,
                "муксер уже закрыт",
            ))
        }
    }

    pub fn push_pcm_20ms(&mut self, pcm: &[i16], pts_hns: i64) {
        if let (Some(ref mut aac), Some(ref mut muxer)) = (&mut self.aac, &mut self.muxer) {
            aac.encode_pcm(pcm, pts_hns, muxer);
        }
    }

    pub fn push_pcm_split_20ms(&mut self, sys_pcm: &[i16], mic_pcm: &[i16], pts_hns: i64) {
        if let Some(ref mut muxer) = self.muxer {
            if let Some(ref mut aac) = self.aac {
                aac.encode_pcm(sys_pcm, pts_hns, muxer);
            }
            if let Some(ref mut mic_aac) = self.mic_aac {
                mic_aac.encode_pcm(mic_pcm, pts_hns, muxer);
            }
        }
    }

    pub fn acquire_slot(&mut self) -> Option<(usize, ID3D11Texture2D)> {
        self.poll_events();
        if self.need_input <= 0 {
            return None;
        }
        for (idx, (tex, s, b, _)) in self.pool.iter().enumerate() {
            if unsafe { is_sample_free(s, b) } {
                return Some((idx, tex.clone()));
            }
        }
        None
    }

    pub fn submit_slot(&mut self, slot: usize, pts_hns: i64, dur_hns: i64) -> windows::core::Result<()> {
        let Some((_, ref sample, ref buffer, len)) = self.pool.get(slot) else {
            return Err(windows::core::Error::from(windows::Win32::Foundation::E_INVALIDARG));
        };
        let res = unsafe {
            buffer.SetCurrentLength(*len)?;
            sample.SetSampleTime(pts_hns)?;
            sample.SetSampleDuration(dur_hns)?;
            self.mft.ProcessInput(0, sample, 0)
        };
        match res {
            Ok(()) => {
                self.need_input -= 1;
                Ok(())
            }
            Err(e) if e.code().0 == MF_E_NOTACCEPTING => {
                self.need_input = 0;
                Err(e)
            }
            Err(e) => Err(e),
        }
    }

    fn drain_output(&mut self) {
        let Some(ref mut muxer) = self.muxer else {
            return;
        };
        loop {
            let mut out_buf = [MFT_OUTPUT_DATA_BUFFER::default()];
            let allocated = if !self.provides_samples {
                unsafe {
                    let Ok(s) = MFCreateSample() else { break };
                    let Ok(b) = MFCreateMemoryBuffer(self.out_buf_bytes) else { break };
                    if s.AddBuffer(&b).is_err() {
                        break;
                    }
                    out_buf[0].pSample = std::mem::ManuallyDrop::new(Some(s.clone()));
                    Some(s)
                }
            } else {
                None
            };

            let mut status: u32 = 0;
            let hr = unsafe { self.mft.ProcessOutput(0, &mut out_buf, &mut status) };
            let returned_sample = unsafe { std::mem::ManuallyDrop::take(&mut out_buf[0].pSample) };
            if let Err(e) = hr {
                let code = e.code().0;
                if code == MF_E_TRANSFORM_NEED_MORE_INPUT || code == MF_E_NOTACCEPTING {
                    break;
                }
                break;
            }

            let sample_opt = returned_sample.or(allocated);
            if let Some(sample) = sample_opt {
                unsafe {
                    if let Ok(buf) = sample.ConvertToContiguousBuffer() {
                        let mut ptr = std::ptr::null_mut();
                        let mut cur_len: u32 = 0;
                        if buf.Lock(&mut ptr, None, Some(&mut cur_len)).is_ok() {
                            if !ptr.is_null() && cur_len > 0 {
                                let bytes = std::slice::from_raw_parts(ptr, cur_len as usize);
                                let cfr_dur_ts = {
                                    let cur = (self.out_frame_idx as u128) * (VIDEO_TIMESCALE as u128) / (self.fps as u128);
                                    let next = ((self.out_frame_idx + 1) as u128) * (VIDEO_TIMESCALE as u128) / (self.fps as u128);
                                    self.out_frame_idx += 1;
                                    (next - cur).max(1) as u32
                                };
                                let dur_ts = match sample.GetSampleTime() {
                                    Ok(ts_hns) => {
                                        let d = if let Some(prev_hns) = self.last_sample_time_hns {
                                            let delta_hns = ts_hns - prev_hns;
                                            if delta_hns > 0 {
                                                let ts_val = (delta_hns as i128) * (VIDEO_TIMESCALE as i128) / 10_000_000;
                                                if ts_val > 0 && ts_val <= (u32::MAX as i128) {
                                                    ts_val as u32
                                                } else {
                                                    cfr_dur_ts
                                                }
                                            } else {
                                                cfr_dur_ts
                                            }
                                        } else {
                                            sample
                                                .GetSampleDuration()
                                                .ok()
                                                .and_then(|dur_hns| {
                                                    if dur_hns > 0 {
                                                        let ts_val = (dur_hns as i128) * (VIDEO_TIMESCALE as i128) / 10_000_000;
                                                        if ts_val > 0 && ts_val <= (u32::MAX as i128) {
                                                            Some(ts_val as u32)
                                                        } else {
                                                            None
                                                        }
                                                    } else {
                                                        None
                                                    }
                                                })
                                                .unwrap_or(cfr_dur_ts)
                                        };
                                        self.last_sample_time_hns = Some(ts_hns);
                                        d
                                    }
                                    Err(_) => cfr_dur_ts,
                                };
                                let _ = muxer.push_annexb(bytes, dur_ts);
                            }
                            let _ = buf.Unlock();
                        }
                    }
                }
            }
        }
    }

    pub fn finalize(&mut self) -> std::io::Result<()> {
        if self.finalized {
            return Ok(());
        }
        self.finalized = true;
        if let Some(ref mut muxer) = self.muxer {
            if let Some(ref mut aac) = self.aac {
                aac.finish(muxer);
            }
            if let Some(ref mut mic_aac) = self.mic_aac {
                mic_aac.finish(muxer);
            }
        }
        unsafe {
            let _ = self.mft.ProcessMessage(MFT_MESSAGE_NOTIFY_END_OF_STREAM, 0);
            let _ = self.mft.ProcessMessage(MFT_MESSAGE_COMMAND_DRAIN, 0);
        }
        let drain_end = Instant::now() + Duration::from_millis(1000);
        while Instant::now() < drain_end {
            match unsafe { self.event_gen.GetEvent(MEDIA_EVENT_GENERATOR_GET_EVENT_FLAGS(1)) } {
                Ok(ev) => {
                    if let Ok(t) = unsafe { ev.GetType() } {
                        if t == METransformHaveOutput.0 as u32 {
                            self.drain_output();
                        } else if t == METransformDrainComplete.0 as u32 {
                            self.drain_output();
                            break;
                        }
                    }
                }
                Err(_) => std::thread::sleep(Duration::from_millis(5)),
            }
        }
        if let Ok(sh) = self.mft.cast::<IMFShutdown>() {
            unsafe {
                let _ = sh.Shutdown();
            }
        }
        if let Some(muxer) = self.muxer.take() {
            muxer.finalize()?;
        }
        Ok(())
    }
}

impl Drop for MftMicroFmp4Encoder {
    fn drop(&mut self) {
        let _ = self.finalize();
    }
}
