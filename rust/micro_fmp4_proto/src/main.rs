mod fmp4;

use std::path::PathBuf;
use std::time::{Duration, Instant};

use fmp4::{HevcFmp4Muxer, TIMESCALE};
use windows::core::{Interface, GUID};
use windows::Win32::Foundation::{HMODULE, VARIANT_TRUE};
use windows::Win32::Graphics::Direct3D::{D3D_DRIVER_TYPE_UNKNOWN, D3D_FEATURE_LEVEL_11_0};
use windows::Win32::Graphics::Direct3D10::ID3D10Multithread;
use windows::Win32::Graphics::Direct3D11::{
    D3D11CreateDevice, ID3D11Device, ID3D11DeviceContext, ID3D11Texture2D,
    D3D11_BIND_RENDER_TARGET, D3D11_BIND_SHADER_RESOURCE, D3D11_CREATE_DEVICE_BGRA_SUPPORT,
    D3D11_CREATE_DEVICE_VIDEO_SUPPORT, D3D11_SDK_VERSION, D3D11_TEXTURE2D_DESC, D3D11_USAGE_DEFAULT,
};
use windows::Win32::Graphics::Dxgi::Common::{DXGI_FORMAT_NV12, DXGI_SAMPLE_DESC};
use windows::Win32::Graphics::Dxgi::{CreateDXGIFactory1, IDXGIAdapter1, IDXGIFactory1};
use windows::Win32::Media::MediaFoundation::{
    eAVEncCommonRateControlMode_UnconstrainedVBR, ICodecAPI, IMFActivate, IMFDXGIDeviceManager,
    IMFMediaBuffer, IMFMediaEventGenerator, IMFMediaType, IMFSample, IMFShutdown, IMFTransform,
    METransformHaveOutput, METransformNeedInput, MFCreateDXGIDeviceManager,
    MFCreateDXGISurfaceBuffer, MFCreateMediaType, MFCreateSample, MFMediaType_Video,
    MFNominalRange_16_235, MFStartup, MFTEnumEx, MFVideoFormat_HEVC, MFVideoFormat_NV12,
    MFVideoInterlace_Progressive, MFVideoPrimaries_BT709, MFVideoTransFunc_709,
    MFVideoTransferMatrix_BT709, CODECAPI_AVEncCommonLowLatency, CODECAPI_AVEncCommonQualityVsSpeed,
    CODECAPI_AVEncCommonRateControlMode, CODECAPI_AVEncMPVDefaultBPictureCount,
    CODECAPI_AVEncMPVGOPSize, MFT_CATEGORY_VIDEO_ENCODER, MFT_ENUM_FLAG_ASYNCMFT,
    MFT_ENUM_FLAG_HARDWARE, MFT_ENUM_FLAG_SORTANDFILTER, MFT_MESSAGE_NOTIFY_BEGIN_STREAMING,
    MFT_MESSAGE_NOTIFY_END_OF_STREAM, MFT_MESSAGE_NOTIFY_START_OF_STREAM, MFT_MESSAGE_SET_D3D_MANAGER,
    MFT_OUTPUT_DATA_BUFFER, MFT_OUTPUT_STREAM_INFO, MFT_OUTPUT_STREAM_PROVIDES_SAMPLES,
    MFT_REGISTER_TYPE_INFO, MF_TRANSFORM_ASYNC_UNLOCK, MEDIA_EVENT_GENERATOR_GET_EVENT_FLAGS, MFSTARTUP_NOSOCKET, MF_LOW_LATENCY,
    MF_MT_ALL_SAMPLES_INDEPENDENT, MF_MT_AVG_BITRATE, MF_MT_FRAME_RATE, MF_MT_FRAME_SIZE,
    MF_MT_INTERLACE_MODE, MF_MT_MAJOR_TYPE, MF_MT_PIXEL_ASPECT_RATIO, MF_MT_SUBTYPE,
    MF_MT_TRANSFER_FUNCTION, MF_MT_VIDEO_NOMINAL_RANGE, MF_MT_VIDEO_PRIMARIES, MF_MT_YUV_MATRIX,
    MF_VERSION,
};
use windows::Win32::System::Com::{CoInitializeEx, CoTaskMemFree, COINIT_MULTITHREADED};
use windows::Win32::System::ProcessStatus::{GetProcessMemoryInfo, PROCESS_MEMORY_COUNTERS};
use windows::Win32::System::Threading::GetCurrentProcess;
use windows::Win32::System::Variant::{VARIANT, VARIANT_0, VARIANT_0_0, VARIANT_0_0_0, VT_BOOL, VT_UI4};

const MF_E_NOTACCEPTING: i32 = -1072861852; // 0xC00D36B5
const MF_E_TRANSFORM_NEED_MORE_INPUT: i32 = -1072861838; // 0xC00D6D72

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
                    boolVal: if val { VARIANT_TRUE } else { windows::Win32::Foundation::VARIANT_FALSE },
                },
            }),
        },
    }
}

fn pack_u32(hi: u32, lo: u32) -> u64 {
    ((hi as u64) << 32) | (lo as u64)
}

fn working_set_mb() -> f64 {
    unsafe {
        let mut pmc = PROCESS_MEMORY_COUNTERS::default();
        pmc.cb = std::mem::size_of::<PROCESS_MEMORY_COUNTERS>() as u32;
        if GetProcessMemoryInfo(GetCurrentProcess(), &mut pmc, pmc.cb).is_ok() {
            pmc.WorkingSetSize as f64 / (1024.0 * 1024.0)
        } else {
            0.0
        }
    }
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

fn create_d3d_on_adapter(gpu_idx: u32) -> windows::core::Result<(ID3D11Device, ID3D11DeviceContext, String)> {
    unsafe {
        let factory: IDXGIFactory1 = CreateDXGIFactory1()?;
        let adapter: IDXGIAdapter1 = factory.EnumAdapters1(gpu_idx)?;
        let desc = adapter.GetDesc1()?;
        let name_end = desc.Description.iter().position(|&c| c == 0).unwrap_or(desc.Description.len());
        let name = String::from_utf16_lossy(&desc.Description[..name_end]);
        let luid = desc.AdapterLuid;

        let mut device = None;
        let mut context = None;
        let flags = D3D11_CREATE_DEVICE_BGRA_SUPPORT | D3D11_CREATE_DEVICE_VIDEO_SUPPORT;
        let levels = [D3D_FEATURE_LEVEL_11_0];
        D3D11CreateDevice(
            &adapter,
            D3D_DRIVER_TYPE_UNKNOWN,
            HMODULE::default(),
            flags,
            Some(&levels),
            D3D11_SDK_VERSION,
            Some(&mut device),
            None,
            Some(&mut context),
        )?;
        let device = device.ok_or_else(windows::core::Error::from_thread)?;
        let context = context.ok_or_else(windows::core::Error::from_thread)?;
        if let Ok(mt) = device.cast::<ID3D10Multithread>() {
            let _ = mt.SetMultithreadProtected(true);
        }
        Ok((device, context, format!("{} (LUID {:x}:{:x})", name, luid.HighPart, luid.LowPart)))
    }
}

fn create_nv12_pool(device: &ID3D11Device, width: u32, height: u32, count: usize) -> windows::core::Result<Vec<(ID3D11Texture2D, IMFSample, IMFMediaBuffer, u32)>> {
    let mut pool = Vec::with_capacity(count);
    let desc = D3D11_TEXTURE2D_DESC {
        Width: width,
        Height: height,
        MipLevels: 1,
        ArraySize: 1,
        Format: DXGI_FORMAT_NV12,
        SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
        Usage: D3D11_USAGE_DEFAULT,
        BindFlags: (D3D11_BIND_RENDER_TARGET.0 | D3D11_BIND_SHADER_RESOURCE.0) as u32,
        CPUAccessFlags: 0,
        MiscFlags: 0,
    };
    unsafe {
        for _ in 0..count {
            let mut tex = None;
            device.CreateTexture2D(&desc, None, Some(&mut tex))?;
            let tex = tex.ok_or_else(windows::core::Error::from_thread)?;
            let buffer: IMFMediaBuffer = MFCreateDXGISurfaceBuffer(&ID3D11Texture2D::IID, &tex, 0, false)?;
            let len = width * height * 3 / 2;
            let sample = MFCreateSample()?;
            sample.AddBuffer(&buffer)?;
            pool.push((tex, sample, buffer, len));
        }
    }
    Ok(pool)
}

fn create_hw_hevc_mft(device: &ID3D11Device, width: u32, height: u32, fps: u32, bitrate_kbps: u32) -> windows::core::Result<(IMFTransform, IMFDXGIDeviceManager, bool)> {
    unsafe {
        let out_info = MFT_REGISTER_TYPE_INFO {
            guidMajorType: MFMediaType_Video,
            guidSubtype: MFVideoFormat_HEVC,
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
        if count == 0 || activates_ptr.is_null() {
            return Err(windows::core::Error::from(windows::Win32::Foundation::E_FAIL));
        }
        let slice = std::slice::from_raw_parts(activates_ptr, count as usize);
        let activate = slice[0].clone().ok_or_else(windows::core::Error::from_thread)?;
        let mft: IMFTransform = activate.ActivateObject()?;
        for a in slice {
            drop(a.clone());
        }
        CoTaskMemFree(Some(activates_ptr as *const _));

        // разблокировка async MFT
        if let Ok(attrs) = mft.GetAttributes() {
            let _ = attrs.SetUINT32(&MF_TRANSFORM_ASYNC_UNLOCK, 1);
            let _ = attrs.SetUINT32(&MF_LOW_LATENCY, 1);
        }

        let mut reset_token: u32 = 0;
        let mut mgr = None;
        MFCreateDXGIDeviceManager(&mut reset_token, &mut mgr)?;
        let mgr = mgr.ok_or_else(windows::core::Error::from_thread)?;
        mgr.ResetDevice(device, reset_token)?;
        mft.ProcessMessage(MFT_MESSAGE_SET_D3D_MANAGER, mgr.as_raw() as usize)?;

        // ICodecAPI: low-latency, 0 B-frames, VBR, QVS=20
        if let Ok(codec_api) = mft.cast::<ICodecAPI>() {
            let _ = codec_api.SetValue(&CODECAPI_AVEncCommonLowLatency, &variant_bool(true));
            let _ = codec_api.SetValue(&CODECAPI_AVEncMPVDefaultBPictureCount, &variant_u32(0));
            let _ = codec_api.SetValue(&CODECAPI_AVEncCommonRateControlMode, &variant_u32(eAVEncCommonRateControlMode_UnconstrainedVBR.0 as u32));
            let _ = codec_api.SetValue(&CODECAPI_AVEncCommonQualityVsSpeed, &variant_u32(20));
            let _ = codec_api.SetValue(&CODECAPI_AVEncMPVGOPSize, &variant_u32(fps));
        }

        let out_type: IMFMediaType = MFCreateMediaType()?;
        out_type.SetGUID(&MF_MT_MAJOR_TYPE, &MFMediaType_Video)?;
        out_type.SetGUID(&MF_MT_SUBTYPE, &MFVideoFormat_HEVC)?;
        out_type.SetUINT32(&MF_MT_AVG_BITRATE, bitrate_kbps * 1000)?;
        out_type.SetUINT32(&MF_MT_INTERLACE_MODE, MFVideoInterlace_Progressive.0 as u32)?;
        out_type.SetUINT64(&MF_MT_FRAME_SIZE, pack_u32(width, height))?;
        out_type.SetUINT64(&MF_MT_FRAME_RATE, pack_u32(fps, 1))?;
        out_type.SetUINT64(&MF_MT_PIXEL_ASPECT_RATIO, pack_u32(1, 1))?;
        out_type.SetUINT32(&MF_MT_YUV_MATRIX, MFVideoTransferMatrix_BT709.0 as u32)?;
        out_type.SetUINT32(&MF_MT_VIDEO_PRIMARIES, MFVideoPrimaries_BT709.0 as u32)?;
        out_type.SetUINT32(&MF_MT_TRANSFER_FUNCTION, MFVideoTransFunc_709.0 as u32)?;
        out_type.SetUINT32(&MF_MT_VIDEO_NOMINAL_RANGE, MFNominalRange_16_235.0 as u32)?;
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
        in_type.SetUINT32(&MF_MT_VIDEO_NOMINAL_RANGE, MFNominalRange_16_235.0 as u32)?;
        mft.SetInputType(0, &in_type, 0)?;

        let out_stream_info: MFT_OUTPUT_STREAM_INFO = mft.GetOutputStreamInfo(0)?;
        let provides_samples = (out_stream_info.dwFlags & MFT_OUTPUT_STREAM_PROVIDES_SAMPLES.0 as u32) != 0;

        mft.ProcessMessage(MFT_MESSAGE_NOTIFY_BEGIN_STREAMING, 0)?;
        mft.ProcessMessage(MFT_MESSAGE_NOTIFY_START_OF_STREAM, 0)?;

        Ok((mft, mgr, provides_samples))
    }
}

fn drain_output(
    mft: &IMFTransform,
    provides_samples: bool,
    muxer: &mut HevcFmp4Muxer,
    frame_dur_ts: u32,
) -> u32 {
    let mut got = 0u32;
    loop {
        let mut out_buf = [MFT_OUTPUT_DATA_BUFFER::default()];
        let allocated_sample = if !provides_samples {
            unsafe {
                let Ok(s) = MFCreateSample() else { break };
                let Ok(b) = windows::Win32::Media::MediaFoundation::MFCreateMemoryBuffer(2 * 1024 * 1024) else { break };
                if s.AddBuffer(&b).is_err() { break; }
                out_buf[0].pSample = std::mem::ManuallyDrop::new(Some(s.clone()));
                Some(s)
            }
        } else {
            None
        };

        let mut status: u32 = 0;
        let hr = unsafe { mft.ProcessOutput(0, &mut out_buf, &mut status) };
        if let Err(e) = hr {
            let code = e.code().0;
            if code == MF_E_TRANSFORM_NEED_MORE_INPUT || code == MF_E_NOTACCEPTING {
                break;
            }
            break;
        }

        let sample_opt = unsafe { std::mem::ManuallyDrop::take(&mut out_buf[0].pSample) }.or(allocated_sample);
        if let Some(sample) = sample_opt {
            unsafe {
                if let Ok(buf) = sample.ConvertToContiguousBuffer() {
                    let mut ptr = std::ptr::null_mut();
                    let mut cur_len: u32 = 0;
                    if buf.Lock(&mut ptr, None, Some(&mut cur_len)).is_ok() {
                        if !ptr.is_null() && cur_len > 0 {
                            let bytes = std::slice::from_raw_parts(ptr, cur_len as usize);
                            let _ = muxer.push_annexb(bytes, frame_dur_ts);
                            got += 1;
                        }
                        let _ = buf.Unlock();
                    }
                }
            }
        }
    }
    got
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let gpu_idx: u32 = args
        .windows(2)
        .find(|w| w[0] == "--gpu")
        .and_then(|w| w[1].parse().ok())
        .unwrap_or(0);
    let simulate_crash = args.iter().any(|a| a == "--simulate-crash");
    let out_path = PathBuf::from(
        args.windows(2)
            .find(|w| w[0] == "--out")
            .map(|w| w[1].as_str())
            .unwrap_or("proto_out.mp4"),
    );

    let width = 2560u32;
    let height = 1440u32;
    let fps = 165u32;
    let bitrate_kbps = 12_000u32;
    let total_sec = 4u64;
    let frame_dur_hns = 10_000_000i64 / (fps as i64);
    let frame_dur_ts = TIMESCALE / fps;

    unsafe {
        let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
        MFStartup(MF_VERSION, MFSTARTUP_NOSOCKET).expect("MFStartup");
    }

    let (device, _ctx, adapter_label) = create_d3d_on_adapter(gpu_idx).expect("create_d3d_on_adapter");
    println!("Adapter: {}", adapter_label);
    println!("RAM before pool: {:.1} MB", working_set_mb());

    let pool = create_nv12_pool(&device, width, height, 4).expect("create_nv12_pool");
    println!("Pool: 4x NV12 {}x{} (~{:.1} MB raw)", width, height, (width * height * 3 / 2 * 4) as f64 / (1024.0 * 1024.0));

    let (mft, _mgr, provides_samples) = create_hw_hevc_mft(&device, width, height, fps, bitrate_kbps).expect("create_hw_hevc_mft");
    println!("Async HEVC MFT initialized (provides_samples={})", provides_samples);
    println!("RAM after MFT init: {:.1} MB", working_set_mb());

    let event_gen: IMFMediaEventGenerator = mft.cast().expect("IMFMediaEventGenerator");
    let mut muxer = HevcFmp4Muxer::create(&out_path, width, height, 1000).expect("HevcFmp4Muxer");

    let mut need_input: i32 = 0;
    let mut not_accepting: u32 = 0;
    let mut inputs_sent: u32 = 0;
    let mut outputs_got: u32 = 0;
    let mut latest_wins_skips: u32 = 0;
    let mut peak_ram = working_set_mb();

    let t0 = Instant::now();
    let deadline = Duration::from_secs(total_sec);
    let mut next_pts_hns: i64 = 0;

    while t0.elapsed() < deadline {
        // 1. Вычитываем все события MFT без блокировки (если need_input > 0)
        loop {
            let flags = if need_input > 0 { 1u32 /* MF_EVENT_FLAG_NO_WAIT */ } else { 0u32 };
            match unsafe { event_gen.GetEvent(MEDIA_EVENT_GENERATOR_GET_EVENT_FLAGS(flags)) } {
                Ok(ev) => {
                    if let Ok(t) = unsafe { ev.GetType() } {
                        if t == METransformNeedInput.0 as u32 {
                            need_input += 1;
                        } else if t == METransformHaveOutput.0 as u32 {
                            outputs_got += drain_output(&mft, provides_samples, &mut muxer, frame_dur_ts);
                        }
                    }
                }
                Err(_) => break,
            }
            if need_input > 0 && flags == 0 {
                break;
            }
        }

        // 2. Если MFT ждёт вход — берём свободный слот из 4-слотового пула
        if need_input > 0 {
            let mut found = None;
            for (idx, (_, s, b, _)) in pool.iter().enumerate() {
                if unsafe { is_sample_free(s, b) } {
                    found = Some(idx);
                    break;
                }
            }
            if let Some(idx) = found {
                let (_, ref sample, ref buffer, len) = pool[idx];
                let res = unsafe {
                    let _ = buffer.SetCurrentLength(len);
                    let _ = sample.SetSampleTime(next_pts_hns);
                    let _ = sample.SetSampleDuration(frame_dur_hns);
                    mft.ProcessInput(0, sample, 0)
                };
                match res {
                    Ok(()) => {
                        need_input -= 1;
                        inputs_sent += 1;
                        next_pts_hns += frame_dur_hns;
                    }
                    Err(e) if e.code().0 == MF_E_NOTACCEPTING => {
                        not_accepting += 1;
                        need_input = 0;
                    }
                    Err(e) => {
                        eprintln!("ProcessInput err: {:?}", e);
                        break;
                    }
                }
            } else {
                latest_wins_skips += 1;
                std::thread::sleep(Duration::from_millis(1));
            }
        }

        let r = working_set_mb();
        if r > peak_ram {
            peak_ram = r;
        }
    }

    let elapsed = t0.elapsed();
    let eff_fps = outputs_got as f64 / elapsed.as_secs_f64().max(0.001);

    unsafe {
        let _ = mft.ProcessMessage(MFT_MESSAGE_NOTIFY_END_OF_STREAM, 0);
    }
    let drain_end = Instant::now() + Duration::from_millis(500);
    while Instant::now() < drain_end {
        match unsafe { event_gen.GetEvent(MEDIA_EVENT_GENERATOR_GET_EVENT_FLAGS(1u32)) } {
            Ok(ev) => {
                if let Ok(t) = unsafe { ev.GetType() } {
                    if t == METransformHaveOutput.0 as u32 {
                        outputs_got += drain_output(&mft, provides_samples, &mut muxer, frame_dur_ts);
                    }
                }
            }
            Err(_) => std::thread::sleep(Duration::from_millis(5)),
        }
    }

    if let Ok(sh) = mft.cast::<IMFShutdown>() {
        unsafe {
            let _ = sh.Shutdown();
        }
    }

    if simulate_crash {
        let _ = muxer.flush_fragment();
        println!("SIMULATED CRASH: skipped finalize() (fragments written={})", muxer.fragments_written());
    } else {
        let (frags, dur_ts) = muxer.finalize().expect("finalize");
        println!("Finalized cleanly: fragments={} duration_s={:.2}", frags, dur_ts as f64 / TIMESCALE as f64);
    }

    println!(
        "SUMMARY: elapsed={:.2}s inputs={} outputs={} eff_fps={:.1} not_accepting={} latest_wins_skips={} peak_ram={:.1} MB out={}",
        elapsed.as_secs_f64(),
        inputs_sent,
        outputs_got,
        eff_fps,
        not_accepting,
        latest_wins_skips,
        peak_ram,
        out_path.display()
    );
    let _ = GUID::zeroed();
}
