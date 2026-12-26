use std::path::Path;

use windows::core::{Interface, HSTRING};
use windows::Graphics::DirectX::Direct3D11::IDirect3DDevice;
use windows::Win32::Foundation::{GENERIC_WRITE, HMODULE, RECT};
use windows::Win32::Graphics::Direct3D::{
    D3D_DRIVER_TYPE_HARDWARE, D3D_DRIVER_TYPE_UNKNOWN, D3D_FEATURE_LEVEL_11_0,
};
use windows::Win32::Graphics::Direct3D10::ID3D10Multithread;
use windows::Win32::Graphics::Direct3D11::{
    D3D11CreateDevice, ID3D11Device, ID3D11DeviceContext, ID3D11Texture2D, ID3D11VideoContext,
    ID3D11VideoContext1, ID3D11VideoDevice, ID3D11VideoProcessor, ID3D11VideoProcessorEnumerator,
    ID3D11VideoProcessorInputView, ID3D11VideoProcessorOutputView, D3D11_BIND_RENDER_TARGET,
    D3D11_BIND_SHADER_RESOURCE, D3D11_CPU_ACCESS_READ, D3D11_CREATE_DEVICE_BGRA_SUPPORT,
    D3D11_CREATE_DEVICE_VIDEO_SUPPORT, D3D11_MAP_FLAG_DO_NOT_WAIT, D3D11_MAP_READ,
    D3D11_MAPPED_SUBRESOURCE, D3D11_SDK_VERSION,
    D3D11_TEXTURE2D_DESC, D3D11_USAGE_DEFAULT, D3D11_USAGE_STAGING,
    D3D11_VIDEO_FRAME_FORMAT_PROGRESSIVE, D3D11_VIDEO_PROCESSOR_CONTENT_DESC,
    D3D11_VIDEO_PROCESSOR_INPUT_VIEW_DESC, D3D11_VIDEO_PROCESSOR_OUTPUT_VIEW_DESC,
    D3D11_VIDEO_PROCESSOR_STREAM, D3D11_VIDEO_USAGE_OPTIMAL_QUALITY,
    D3D11_VIDEO_USAGE_OPTIMAL_SPEED, D3D11_VPIV_DIMENSION_TEXTURE2D,
    D3D11_VPOV_DIMENSION_TEXTURE2D,
};
use windows::Win32::Graphics::Dxgi::Common::{
    DXGI_COLOR_SPACE_RGB_FULL_G10_NONE_P709, DXGI_COLOR_SPACE_RGB_FULL_G2084_NONE_P2020,
    DXGI_COLOR_SPACE_RGB_FULL_G22_NONE_P709, DXGI_COLOR_SPACE_TYPE,
    DXGI_COLOR_SPACE_YCBCR_FULL_G22_LEFT_P709, DXGI_COLOR_SPACE_YCBCR_STUDIO_G22_LEFT_P709,
    DXGI_FORMAT, DXGI_FORMAT_B8G8R8A8_UNORM, DXGI_FORMAT_NV12, DXGI_FORMAT_R10G10B10A2_UNORM,
    DXGI_FORMAT_R16G16B16A16_FLOAT, DXGI_RATIONAL, DXGI_SAMPLE_DESC,
};
use windows::Win32::Graphics::Dxgi::{CreateDXGIFactory1, IDXGIAdapter, IDXGIDevice, IDXGIFactory1};
use windows::Win32::Graphics::Imaging::{
    CLSID_WICImagingFactory, GUID_ContainerFormatPng, GUID_WICPixelFormat32bppBGRA,
    IWICImagingFactory, WICBitmapEncoderNoCache,
};
use windows::Win32::System::Com::{
    CoCreateInstance, CoInitializeEx, CoUninitialize, CLSCTX_INPROC_SERVER, COINIT_MULTITHREADED,
};

struct ComGuard(bool);

impl ComGuard {
    fn init_mta() -> Self {
        unsafe { Self(CoInitializeEx(None, COINIT_MULTITHREADED).is_ok()) }
    }
}

impl Drop for ComGuard {
    fn drop(&mut self) {
        if self.0 {
            unsafe { CoUninitialize() };
        }
    }
}
use windows::Win32::System::WinRT::Direct3D11::CreateDirect3D11DeviceFromDXGIDevice;

pub struct D3dContext {
    pub device: ID3D11Device,
    pub context: ID3D11DeviceContext,
    pub winrt_device: IDirect3DDevice,
    pub video_device: Option<ID3D11VideoDevice>,
    pub video_context: Option<ID3D11VideoContext>,
}

impl D3dContext {
    pub fn new() -> windows::core::Result<Self> {
        Self::new_for_adapter(-1)
    }

    pub fn new_for_adapter(gpu_index: i32) -> windows::core::Result<Self> {
        unsafe {
            let mut chosen_adapter: Option<IDXGIAdapter> = None;
            if gpu_index >= 0 {
                if let Ok(factory) = CreateDXGIFactory1::<IDXGIFactory1>() {
                    if let Ok(ad1) = factory.EnumAdapters1(gpu_index as u32) {
                        chosen_adapter = ad1.cast::<IDXGIAdapter>().ok();
                    }
                }
            }

            let mut device = None;
            let mut context = None;
            let flags = D3D11_CREATE_DEVICE_BGRA_SUPPORT | D3D11_CREATE_DEVICE_VIDEO_SUPPORT;
            let levels = [D3D_FEATURE_LEVEL_11_0];
            let driver_type = if chosen_adapter.is_some() {
                D3D_DRIVER_TYPE_UNKNOWN
            } else {
                D3D_DRIVER_TYPE_HARDWARE
            };

            let res = D3D11CreateDevice(
                chosen_adapter.as_ref(),
                driver_type,
                HMODULE::default(),
                flags,
                Some(&levels),
                D3D11_SDK_VERSION,
                Some(&mut device),
                None,
                Some(&mut context),
            );
            if res.is_err() {
                D3D11CreateDevice(
                    None,
                    D3D_DRIVER_TYPE_HARDWARE,
                    HMODULE::default(),
                    D3D11_CREATE_DEVICE_BGRA_SUPPORT | D3D11_CREATE_DEVICE_VIDEO_SUPPORT,
                    Some(&levels),
                    D3D11_SDK_VERSION,
                    Some(&mut device),
                    None,
                    Some(&mut context),
                )
                .or_else(|_| {
                    D3D11CreateDevice(
                        None,
                        D3D_DRIVER_TYPE_HARDWARE,
                        HMODULE::default(),
                        D3D11_CREATE_DEVICE_BGRA_SUPPORT,
                        Some(&levels),
                        D3D11_SDK_VERSION,
                        Some(&mut device),
                        None,
                        Some(&mut context),
                    )
                })?;
            }

            let device = device.ok_or_else(windows::core::Error::from_thread)?;
            let context = context.ok_or_else(windows::core::Error::from_thread)?;

            if let Ok(mt) = device.cast::<ID3D10Multithread>() {
                let _ = mt.SetMultithreadProtected(true);
            }

            let dxgi_device: IDXGIDevice = device.cast()?;
            let _ = dxgi_device.SetGPUThreadPriority(5);
            let inspectable = CreateDirect3D11DeviceFromDXGIDevice(&dxgi_device)?;
            let winrt_device: IDirect3DDevice = inspectable.cast()?;

            let video_device = device.cast::<ID3D11VideoDevice>().ok();
            let video_context = context.cast::<ID3D11VideoContext>().ok();

            Ok(Self {
                device,
                context,
                winrt_device,
                video_device,
                video_context,
            })
        }
    }

    pub fn create_bgra_texture(
        &self,
        width: u32,
        height: u32,
    ) -> windows::core::Result<ID3D11Texture2D> {
        let desc = D3D11_TEXTURE2D_DESC {
            Width: width,
            Height: height,
            MipLevels: 1,
            ArraySize: 1,
            Format: DXGI_FORMAT_B8G8R8A8_UNORM,
            SampleDesc: DXGI_SAMPLE_DESC {
                Count: 1,
                Quality: 0,
            },
            Usage: D3D11_USAGE_DEFAULT,
            BindFlags: (D3D11_BIND_RENDER_TARGET.0 | D3D11_BIND_SHADER_RESOURCE.0) as u32,
            CPUAccessFlags: 0,
            MiscFlags: 0,
        };
        unsafe {
            let mut tex = None;
            self.device.CreateTexture2D(&desc, None, Some(&mut tex))?;
            tex.ok_or_else(windows::core::Error::from_thread)
        }
    }

    pub fn create_nv12_texture(
        &self,
        width: u32,
        height: u32,
    ) -> windows::core::Result<ID3D11Texture2D> {
        let desc = D3D11_TEXTURE2D_DESC {
            Width: width,
            Height: height,
            MipLevels: 1,
            ArraySize: 1,
            Format: DXGI_FORMAT_NV12,
            SampleDesc: DXGI_SAMPLE_DESC {
                Count: 1,
                Quality: 0,
            },
            Usage: D3D11_USAGE_DEFAULT,
            BindFlags: D3D11_BIND_RENDER_TARGET.0 as u32,
            CPUAccessFlags: 0,
            MiscFlags: 0,
        };
        unsafe {
            let mut tex = None;
            self.device.CreateTexture2D(&desc, None, Some(&mut tex))?;
            tex.ok_or_else(windows::core::Error::from_thread)
        }
    }

    pub fn create_staging_texture(
        &self,
        width: u32,
        height: u32,
        format: DXGI_FORMAT,
    ) -> windows::core::Result<ID3D11Texture2D> {
        let desc = D3D11_TEXTURE2D_DESC {
            Width: width,
            Height: height,
            MipLevels: 1,
            ArraySize: 1,
            Format: format,
            SampleDesc: DXGI_SAMPLE_DESC {
                Count: 1,
                Quality: 0,
            },
            Usage: D3D11_USAGE_STAGING,
            BindFlags: 0,
            CPUAccessFlags: D3D11_CPU_ACCESS_READ.0 as u32,
            MiscFlags: 0,
        };
        unsafe {
            let mut tex = None;
            self.device.CreateTexture2D(&desc, None, Some(&mut tex))?;
            tex.ok_or_else(windows::core::Error::from_thread)
        }
    }
}

pub struct GpuVideoConverter {
    video_device: ID3D11VideoDevice,
    video_context: ID3D11VideoContext,
    enumerator: ID3D11VideoProcessorEnumerator,
    processor: ID3D11VideoProcessor,
    src_w: u32,
    src_h: u32,
    dst_w: u32,
    dst_h: u32,
    cached_in_views: std::cell::RefCell<
        Vec<(
            usize,
            ID3D11Texture2D,
            ID3D11VideoProcessorInputView,
            Option<DXGI_COLOR_SPACE_TYPE>,
        )>,
    >,
    cached_out_view: std::cell::RefCell<Vec<(usize, ID3D11Texture2D, ID3D11VideoProcessorOutputView)>>,
    last_stream_cs: std::cell::Cell<DXGI_COLOR_SPACE_TYPE>,
}

impl Drop for GpuVideoConverter {
    fn drop(&mut self) {
        self.clear_cached_views();
    }
}

impl GpuVideoConverter {
    pub fn new(
        d3d: &D3dContext,
        src_w: u32,
        src_h: u32,
        dst_w: u32,
        dst_h: u32,
        output_is_nv12: bool,
        full_range: bool,
    ) -> windows::core::Result<Self> {
        Self::new_with_fps(d3d, src_w, src_h, dst_w, dst_h, output_is_nv12, full_range, 60)
    }

    #[allow(clippy::too_many_arguments)]
    pub fn new_with_fps(
        d3d: &D3dContext,
        src_w: u32,
        src_h: u32,
        dst_w: u32,
        dst_h: u32,
        output_is_nv12: bool,
        full_range: bool,
        fps: u32,
    ) -> windows::core::Result<Self> {
        let video_device = d3d
            .video_device
            .clone()
            .ok_or_else(|| windows::core::Error::from(windows::Win32::Foundation::E_NOINTERFACE))?;
        let video_context = d3d
            .video_context
            .clone()
            .ok_or_else(|| windows::core::Error::from(windows::Win32::Foundation::E_NOINTERFACE))?;

        let rate = DXGI_RATIONAL {
            Numerator: fps.max(1),
            Denominator: 1,
        };
        const HIGH_RES_SPEED_PIXELS: u64 = 2560 * 1440;
        let prefer_speed = !output_is_nv12
            || fps >= 120
            || (src_w as u64).saturating_mul(src_h as u64) >= HIGH_RES_SPEED_PIXELS;
        let content_desc = D3D11_VIDEO_PROCESSOR_CONTENT_DESC {
            InputFrameFormat: D3D11_VIDEO_FRAME_FORMAT_PROGRESSIVE,
            InputFrameRate: rate,
            InputWidth: src_w,
            InputHeight: src_h,
            OutputFrameRate: rate,
            OutputWidth: dst_w,
            OutputHeight: dst_h,
            Usage: if prefer_speed {
                D3D11_VIDEO_USAGE_OPTIMAL_SPEED
            } else {
                D3D11_VIDEO_USAGE_OPTIMAL_QUALITY
            },
        };

        unsafe {
            let enumerator = video_device.CreateVideoProcessorEnumerator(&content_desc)?;
            let processor = video_device.CreateVideoProcessor(&enumerator, 0)?;

            let src_rect = RECT {
                left: 0,
                top: 0,
                right: src_w as i32,
                bottom: src_h as i32,
            };
            let dst_rect = RECT {
                left: 0,
                top: 0,
                right: dst_w as i32,
                bottom: dst_h as i32,
            };
            video_context.VideoProcessorSetStreamSourceRect(&processor, 0, true, Some(&src_rect));
            video_context.VideoProcessorSetStreamDestRect(&processor, 0, true, Some(&dst_rect));
            video_context.VideoProcessorSetOutputTargetRect(&processor, true, Some(&dst_rect));
            video_context.VideoProcessorSetStreamAutoProcessingMode(&processor, 0, false);

            if let Ok(vc1) = video_context.cast::<ID3D11VideoContext1>() {
                vc1.VideoProcessorSetStreamColorSpace1(
                    &processor,
                    0,
                    DXGI_COLOR_SPACE_RGB_FULL_G22_NONE_P709,
                );
                let out_cs = if output_is_nv12 {
                    if full_range {
                        DXGI_COLOR_SPACE_YCBCR_FULL_G22_LEFT_P709
                    } else {
                        DXGI_COLOR_SPACE_YCBCR_STUDIO_G22_LEFT_P709
                    }
                } else {
                    DXGI_COLOR_SPACE_RGB_FULL_G22_NONE_P709
                };
                vc1.VideoProcessorSetOutputColorSpace1(&processor, out_cs);
            }

            Ok(Self {
                video_device,
                video_context,
                enumerator,
                processor,
                src_w,
                src_h,
                dst_w,
                dst_h,
                cached_in_views: std::cell::RefCell::new(Vec::with_capacity(4)),
                cached_out_view: std::cell::RefCell::new(Vec::with_capacity(12)),
                last_stream_cs: std::cell::Cell::new(DXGI_COLOR_SPACE_RGB_FULL_G22_NONE_P709),
            })
        }
    }

    pub fn new_nv12_to_bgra(
        d3d: &D3dContext,
        src_w: u32,
        src_h: u32,
        dst_w: u32,
        dst_h: u32,
        full_range: bool,
    ) -> windows::core::Result<Self> {
        let video_device = d3d
            .video_device
            .clone()
            .ok_or_else(|| windows::core::Error::from(windows::Win32::Foundation::E_NOINTERFACE))?;
        let video_context = d3d
            .video_context
            .clone()
            .ok_or_else(|| windows::core::Error::from(windows::Win32::Foundation::E_NOINTERFACE))?;

        let default_rate = DXGI_RATIONAL {
            Numerator: 60,
            Denominator: 1,
        };
        let content_desc = D3D11_VIDEO_PROCESSOR_CONTENT_DESC {
            InputFrameFormat: D3D11_VIDEO_FRAME_FORMAT_PROGRESSIVE,
            InputFrameRate: default_rate,
            InputWidth: src_w,
            InputHeight: src_h,
            OutputFrameRate: default_rate,
            OutputWidth: dst_w,
            OutputHeight: dst_h,
            Usage: D3D11_VIDEO_USAGE_OPTIMAL_QUALITY,
        };

        unsafe {
            let enumerator = video_device.CreateVideoProcessorEnumerator(&content_desc)?;
            let processor = video_device.CreateVideoProcessor(&enumerator, 0)?;

            let src_rect = RECT {
                left: 0,
                top: 0,
                right: src_w as i32,
                bottom: src_h as i32,
            };
            let dst_rect = RECT {
                left: 0,
                top: 0,
                right: dst_w as i32,
                bottom: dst_h as i32,
            };
            video_context.VideoProcessorSetStreamSourceRect(&processor, 0, true, Some(&src_rect));
            video_context.VideoProcessorSetStreamDestRect(&processor, 0, true, Some(&dst_rect));
            video_context.VideoProcessorSetOutputTargetRect(&processor, true, Some(&dst_rect));
            video_context.VideoProcessorSetStreamAutoProcessingMode(&processor, 0, false);

            let initial_in_cs = if full_range {
                DXGI_COLOR_SPACE_YCBCR_FULL_G22_LEFT_P709
            } else {
                DXGI_COLOR_SPACE_YCBCR_STUDIO_G22_LEFT_P709
            };
            if let Ok(vc1) = video_context.cast::<ID3D11VideoContext1>() {
                vc1.VideoProcessorSetStreamColorSpace1(&processor, 0, initial_in_cs);
                vc1.VideoProcessorSetOutputColorSpace1(
                    &processor,
                    DXGI_COLOR_SPACE_RGB_FULL_G22_NONE_P709,
                );
            }

            Ok(Self {
                video_device,
                video_context,
                enumerator,
                processor,
                src_w,
                src_h,
                dst_w,
                dst_h,
                cached_in_views: std::cell::RefCell::new(Vec::with_capacity(4)),
                cached_out_view: std::cell::RefCell::new(Vec::with_capacity(12)),
                last_stream_cs: std::cell::Cell::new(initial_in_cs),
            })
        }
    }

    pub fn matches(&self, src_w: u32, src_h: u32, dst_w: u32, dst_h: u32) -> bool {
        self.src_w == src_w && self.src_h == src_h && self.dst_w == dst_w && self.dst_h == dst_h
    }

    pub fn clear_cached_views(&self) {
        let mut in_v = self.cached_in_views.borrow_mut();
        in_v.clear();
        in_v.shrink_to_fit();
        drop(in_v);
        let mut out_v = self.cached_out_view.borrow_mut();
        out_v.clear();
        out_v.shrink_to_fit();
    }
}

pub fn blt_convert(
    conv: &GpuVideoConverter,
    src_texture: &ID3D11Texture2D,
    dst_texture: &ID3D11Texture2D,
) -> windows::core::Result<()> {
    unsafe {
        let src_ptr = windows::core::Interface::as_raw(src_texture) as usize;
        let (in_view, stream_cs) = {
            let found = conv
                .cached_in_views
                .borrow()
                .iter()
                .find(|(ptr, _, _, _)| *ptr == src_ptr)
                .map(|(_, _, v, cs)| (v.clone(), *cs));
            if let Some((view, cs)) = found {
                (view, cs)
            } else {
                let mut desc = D3D11_TEXTURE2D_DESC::default();
                src_texture.GetDesc(&mut desc);
                let target_cs = match desc.Format {
                    DXGI_FORMAT_R16G16B16A16_FLOAT => {
                        Some(DXGI_COLOR_SPACE_RGB_FULL_G10_NONE_P709)
                    }
                    DXGI_FORMAT_R10G10B10A2_UNORM => {
                        Some(DXGI_COLOR_SPACE_RGB_FULL_G2084_NONE_P2020)
                    }
                    DXGI_FORMAT_NV12 => None,
                    _ => Some(DXGI_COLOR_SPACE_RGB_FULL_G22_NONE_P709),
                };
                let in_desc = D3D11_VIDEO_PROCESSOR_INPUT_VIEW_DESC {
                    FourCC: 0,
                    ViewDimension: D3D11_VPIV_DIMENSION_TEXTURE2D,
                    Anonymous: windows::Win32::Graphics::Direct3D11::D3D11_VIDEO_PROCESSOR_INPUT_VIEW_DESC_0 {
                        Texture2D: windows::Win32::Graphics::Direct3D11::D3D11_TEX2D_VPIV {
                            MipSlice: 0,
                            ArraySlice: 0,
                        },
                    },
                };
                let mut v: Option<ID3D11VideoProcessorInputView> = None;
                conv.video_device.CreateVideoProcessorInputView(
                    src_texture,
                    &conv.enumerator,
                    &in_desc,
                    Some(&mut v),
                )?;
                let v = v.ok_or_else(windows::core::Error::from_thread)?;
                let mut cache = conv.cached_in_views.borrow_mut();
                if cache.len() >= 4 {
                    cache.remove(0);
                }
                cache.push((src_ptr, src_texture.clone(), v.clone(), target_cs));
                (v, target_cs)
            }
        };

        if let Some(cs) = stream_cs {
            if conv.last_stream_cs.get() != cs {
                if let Ok(vc1) = conv.video_context.cast::<ID3D11VideoContext1>() {
                    vc1.VideoProcessorSetStreamColorSpace1(&conv.processor, 0, cs);
                    conv.last_stream_cs.set(cs);
                }
            }
        }

        let dst_ptr = windows::core::Interface::as_raw(dst_texture) as usize;
        let out_view = {
            let found = conv
                .cached_out_view
                .borrow()
                .iter()
                .find(|(ptr, _, _)| *ptr == dst_ptr)
                .map(|(_, _, v)| v.clone());
            if let Some(view) = found {
                view
            } else {
                let out_desc = D3D11_VIDEO_PROCESSOR_OUTPUT_VIEW_DESC {
                    ViewDimension: D3D11_VPOV_DIMENSION_TEXTURE2D,
                    Anonymous: windows::Win32::Graphics::Direct3D11::D3D11_VIDEO_PROCESSOR_OUTPUT_VIEW_DESC_0 {
                        Texture2D: windows::Win32::Graphics::Direct3D11::D3D11_TEX2D_VPOV {
                            MipSlice: 0,
                        },
                    },
                };
                let mut v: Option<ID3D11VideoProcessorOutputView> = None;
                conv.video_device.CreateVideoProcessorOutputView(
                    dst_texture,
                    &conv.enumerator,
                    &out_desc,
                    Some(&mut v),
                )?;
                let v = v.ok_or_else(windows::core::Error::from_thread)?;
                let mut cache = conv.cached_out_view.borrow_mut();
                if cache.len() >= 12 {
                    cache.remove(0);
                }
                cache.push((dst_ptr, dst_texture.clone(), v.clone()));
                v
            }
        };

        let mut streams = [D3D11_VIDEO_PROCESSOR_STREAM {
            Enable: true.into(),
            OutputIndex: 0,
            InputFrameOrField: 0,
            PastFrames: 0,
            FutureFrames: 0,
            ppPastSurfaces: std::ptr::null_mut(),
            pInputSurface: std::mem::ManuallyDrop::new(Some(in_view)),
            ppFutureSurfaces: std::ptr::null_mut(),
            ppPastSurfacesRight: std::ptr::null_mut(),
            pInputSurfaceRight: std::mem::ManuallyDrop::new(None),
            ppFutureSurfacesRight: std::ptr::null_mut(),
        }];

        let res = conv
            .video_context
            .VideoProcessorBlt(&conv.processor, &out_view, 0, &streams);

        std::mem::ManuallyDrop::drop(&mut streams[0].pInputSurface);
        res
    }
}

pub fn readback_bgra_to_rgba(
    d3d: &D3dContext,
    src_bgra: &ID3D11Texture2D,
    staging: &ID3D11Texture2D,
    width: u32,
    height: u32,
    out_rgba: &mut Vec<u8>,
) -> windows::core::Result<()> {
    unsafe {
        d3d.context.CopyResource(staging, src_bgra);
        let mut mapped = D3D11_MAPPED_SUBRESOURCE::default();
        d3d.context
            .Map(staging, 0, D3D11_MAP_READ, 0, Some(&mut mapped))?;

        let row_bytes = (width as usize) * 4;
        let total = row_bytes * (height as usize);
        if out_rgba.len() != total {
            out_rgba.resize(total, 255);
        }
        if out_rgba.capacity() > total.saturating_mul(2) {
            out_rgba.shrink_to_fit();
        }

        let src_base = mapped.pData as *const u8;
        let pitch = mapped.RowPitch as usize;
        if src_base.is_null() || pitch < row_bytes {
            d3d.context.Unmap(staging, 0);
            return Err(windows::core::Error::from(windows::Win32::Foundation::E_FAIL));
        }
        for y in 0..(height as usize) {
            let src_row = std::slice::from_raw_parts(src_base.add(y * pitch), row_bytes);
            let dst_row = &mut out_rgba[y * row_bytes..(y + 1) * row_bytes];
            for (s, d) in src_row.chunks_exact(4).zip(dst_row.chunks_exact_mut(4)) {
                let p = u32::from_ne_bytes([s[0], s[1], s[2], s[3]]);
                let swapped = (p & 0x0000_FF00)
                    | ((p & 0x00FF_0000) >> 16)
                    | ((p & 0x0000_00FF) << 16)
                    | 0xFF00_0000;
                d.copy_from_slice(&swapped.to_ne_bytes());
            }
        }

        d3d.context.Unmap(staging, 0);
        Ok(())
    }
}

pub fn copy_to_staging(
    d3d: &D3dContext,
    src_bgra: &ID3D11Texture2D,
    staging: &ID3D11Texture2D,
) {
    unsafe {
        d3d.context.CopyResource(staging, src_bgra);
    }
}

pub fn try_readback_staging_to_rgba(
    d3d: &D3dContext,
    staging: &ID3D11Texture2D,
    width: u32,
    height: u32,
    out_rgba: &mut Vec<u8>,
) -> bool {
    unsafe {
        let mut mapped = D3D11_MAPPED_SUBRESOURCE::default();
        if d3d
            .context
            .Map(
                staging,
                0,
                D3D11_MAP_READ,
                D3D11_MAP_FLAG_DO_NOT_WAIT.0 as u32,
                Some(&mut mapped),
            )
            .is_err()
        {
            return false;
        }

        let row_bytes = (width as usize) * 4;
        let total = row_bytes * (height as usize);
        if out_rgba.len() != total {
            out_rgba.resize(total, 255);
        }
        if out_rgba.capacity() > total.saturating_mul(2) {
            out_rgba.shrink_to_fit();
        }

        let src_base = mapped.pData as *const u8;
        let pitch = mapped.RowPitch as usize;
        if src_base.is_null() || pitch < row_bytes {
            d3d.context.Unmap(staging, 0);
            return false;
        }
        for y in 0..(height as usize) {
            let src_row = std::slice::from_raw_parts(src_base.add(y * pitch), row_bytes);
            let dst_row = &mut out_rgba[y * row_bytes..(y + 1) * row_bytes];
            for (s, d) in src_row.chunks_exact(4).zip(dst_row.chunks_exact_mut(4)) {
                let p = u32::from_ne_bytes([s[0], s[1], s[2], s[3]]);
                let swapped = (p & 0x0000_FF00)
                    | ((p & 0x00FF_0000) >> 16)
                    | ((p & 0x0000_00FF) << 16)
                    | 0xFF00_0000;
                d.copy_from_slice(&swapped.to_ne_bytes());
            }
        }

        d3d.context.Unmap(staging, 0);
        true
    }
}

pub fn readback_bgra_tight(
    d3d: &D3dContext,
    src_bgra: &ID3D11Texture2D,
    staging: &ID3D11Texture2D,
    width: u32,
    height: u32,
    out_bgra: &mut Vec<u8>,
) -> windows::core::Result<()> {
    unsafe {
        d3d.context.CopyResource(staging, src_bgra);
        let mut mapped = D3D11_MAPPED_SUBRESOURCE::default();
        d3d.context
            .Map(staging, 0, D3D11_MAP_READ, 0, Some(&mut mapped))?;

        let row_bytes = (width as usize) * 4;
        let total = row_bytes * (height as usize);
        if out_bgra.len() != total {
            out_bgra.resize(total, 0);
        }
        if out_bgra.capacity() > total.saturating_mul(2) {
            out_bgra.shrink_to_fit();
        }

        let src_base = mapped.pData as *const u8;
        let pitch = mapped.RowPitch as usize;
        if src_base.is_null() || pitch < row_bytes {
            d3d.context.Unmap(staging, 0);
            return Err(windows::core::Error::from(windows::Win32::Foundation::E_FAIL));
        }
        for y in 0..(height as usize) {
            let src_row = std::slice::from_raw_parts(src_base.add(y * pitch), row_bytes);
            let dst_row = &mut out_bgra[y * row_bytes..(y + 1) * row_bytes];
            dst_row.copy_from_slice(src_row);
        }

        d3d.context.Unmap(staging, 0);
        Ok(())
    }
}

pub fn save_bgra_texture_to_png(
    d3d: &D3dContext,
    src_bgra: &ID3D11Texture2D,
    path: &Path,
) -> windows::core::Result<()> {
    unsafe {
        let mut desc = D3D11_TEXTURE2D_DESC::default();
        src_bgra.GetDesc(&mut desc);
        let staging = d3d.create_staging_texture(desc.Width, desc.Height, DXGI_FORMAT_B8G8R8A8_UNORM)?;
        let mut bgra = Vec::new();
        readback_bgra_tight(d3d, src_bgra, &staging, desc.Width, desc.Height, &mut bgra)?;

        let _com = ComGuard::init_mta();
        let factory: IWICImagingFactory =
            CoCreateInstance(&CLSID_WICImagingFactory, None, CLSCTX_INPROC_SERVER)?;
        let stream = factory.CreateStream()?;
        let path_h = HSTRING::from(path.as_os_str());
        stream.InitializeFromFilename(&path_h, GENERIC_WRITE.0)?;

        let encoder = factory.CreateEncoder(&GUID_ContainerFormatPng, std::ptr::null())?;
        encoder.Initialize(&stream, WICBitmapEncoderNoCache)?;

        let mut frame = None;
        let mut props = None;
        encoder.CreateNewFrame(&mut frame, &mut props)?;
        let frame = frame.ok_or_else(windows::core::Error::from_thread)?;
        frame.Initialize(props.as_ref())?;
        frame.SetSize(desc.Width, desc.Height)?;

        let mut fmt = GUID_WICPixelFormat32bppBGRA;
        frame.SetPixelFormat(&mut fmt)?;
        let stride = desc.Width * 4;
        frame.WritePixels(desc.Height, stride, &bgra)?;
        frame.Commit()?;
        encoder.Commit()?;

        copy_bgra_to_clipboard(desc.Width, desc.Height, &bgra);
        Ok(())
    }
}

fn copy_bgra_to_clipboard(width: u32, height: u32, bgra_top_down: &[u8]) {
    use windows::Win32::Foundation::HANDLE;
    use windows::Win32::Graphics::Gdi::{BITMAPINFOHEADER, BI_RGB};
    use windows::Win32::System::DataExchange::{
        CloseClipboard, EmptyClipboard, OpenClipboard, SetClipboardData,
    };
    use windows::Win32::System::Memory::{GlobalAlloc, GlobalLock, GlobalUnlock, GMEM_MOVEABLE};

    const CF_DIB_FMT: u32 = 8;
    let row_bytes = (width as usize) * 4;
    let expected = row_bytes.saturating_mul(height as usize);
    if width == 0 || height == 0 || bgra_top_down.len() < expected {
        return;
    }
    let header_size = std::mem::size_of::<BITMAPINFOHEADER>();
    let total_size = header_size + expected;

    unsafe {
        if OpenClipboard(None).is_err() {
            return;
        }
        if EmptyClipboard().is_err() {
            let _ = CloseClipboard();
            return;
        }
        if let Ok(hmem) = GlobalAlloc(GMEM_MOVEABLE, total_size) {
            let ptr = GlobalLock(hmem) as *mut u8;
            if !ptr.is_null() {
                let bih = BITMAPINFOHEADER {
                    biSize: header_size as u32,
                    biWidth: width as i32,
                    biHeight: height as i32,
                    biPlanes: 1,
                    biBitCount: 32,
                    biCompression: BI_RGB.0,
                    biSizeImage: expected as u32,
                    biXPelsPerMeter: 0,
                    biYPelsPerMeter: 0,
                    biClrUsed: 0,
                    biClrImportant: 0,
                };
                std::ptr::copy_nonoverlapping(
                    &bih as *const BITMAPINFOHEADER as *const u8,
                    ptr,
                    header_size,
                );
                let dst_pixels = ptr.add(header_size);
                for y in 0..(height as usize) {
                    let src_y = (height as usize) - 1 - y;
                    std::ptr::copy_nonoverlapping(
                        bgra_top_down.as_ptr().add(src_y * row_bytes),
                        dst_pixels.add(y * row_bytes),
                        row_bytes,
                    );
                }
                let _ = GlobalUnlock(hmem);
                if SetClipboardData(CF_DIB_FMT, Some(HANDLE(hmem.0))).is_err() {
                    let _ = windows::Win32::Foundation::GlobalFree(Some(hmem));
                }
            } else {
                let _ = windows::Win32::Foundation::GlobalFree(Some(hmem));
            }
        }
        let _ = CloseClipboard();
    }
}

pub fn compute_output_size(src_w: u32, src_h: u32, preset: crate::types::ResolutionPreset) -> (u32, u32) {
    let max_h = match preset {
        crate::types::ResolutionPreset::Native => src_h,
        crate::types::ResolutionPreset::P1440 => 1440,
        crate::types::ResolutionPreset::P1080 => 1080,
        crate::types::ResolutionPreset::P720 => 720,
    };
    let (mut w, mut h) = if src_h > max_h && max_h > 0 {
        let scale = max_h as f64 / src_h as f64;
        ((src_w as f64 * scale).round() as u32, max_h)
    } else {
        (src_w, src_h)
    };
    w = (w & !1).max(16);
    h = (h & !1).max(16);
    (w, h)
}

pub fn compute_preview_size_for(src_w: u32, src_h: u32, max_w: f64, max_h: f64) -> (u32, u32) {
    let scale = (max_w / src_w.max(1) as f64)
        .min(max_h / src_h.max(1) as f64)
        .min(1.0);
    let w = (((src_w as f64 * scale).round() as u32) & !1).max(16);
    let h = (((src_h as f64 * scale).round() as u32) & !1).max(16);
    (w, h)
}

pub fn compute_preview_size(src_w: u32, src_h: u32) -> (u32, u32) {
    compute_preview_size_for(src_w, src_h, 640.0, 360.0)
}
