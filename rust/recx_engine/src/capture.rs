use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};

use windows::core::Interface;
use windows::Foundation::TypedEventHandler;
use windows::Graphics::Capture::{
    Direct3D11CaptureFramePool, GraphicsCaptureItem, GraphicsCaptureSession,
};
use windows::Graphics::DirectX::DirectXPixelFormat;
use windows::Graphics::SizeInt32;
use windows::Win32::Foundation::{HWND, POINT};
use windows::Win32::Graphics::Direct3D11::{
    ID3D11Texture2D, D3D11_BIND_RENDER_TARGET, D3D11_BIND_SHADER_RESOURCE, D3D11_TEXTURE2D_DESC,
    D3D11_USAGE_DEFAULT,
};
use windows::Win32::Graphics::Dxgi::Common::{DXGI_FORMAT_B8G8R8A8_UNORM, DXGI_SAMPLE_DESC};
use windows::Win32::Graphics::Gdi::{MonitorFromPoint, HMONITOR, MONITOR_DEFAULTTOPRIMARY};
use windows::Win32::System::WinRT::Direct3D11::IDirect3DDxgiInterfaceAccess;
use windows::Win32::System::WinRT::Graphics::Capture::IGraphicsCaptureItemInterop;
use windows::Win32::System::WinRT::RoGetActivationFactory;

use crate::d3d::D3dContext;
use crate::types::CaptureMode;

struct SendCom<T>(T);
unsafe impl<T> Send for SendCom<T> {}
unsafe impl<T> Sync for SendCom<T> {}
impl<T> SendCom<T> {
    fn get(&self) -> &T {
        &self.0
    }
}

struct SharedFrameState {
    slots: [Option<SendCom<ID3D11Texture2D>>; 3],
    sizes: [(u32, u32); 3],
    write_idx: usize,
    read_idx: Option<usize>,
    pool_size: SizeInt32,
}

pub struct WgcCapture {
    frame_pool: Direct3D11CaptureFramePool,
    session: GraphicsCaptureSession,
    _item: GraphicsCaptureItem,
    frame_state: Arc<Mutex<SharedFrameState>>,
    frame_seq: Arc<AtomicU64>,
    closed: Arc<AtomicBool>,
    item_width: u32,
    item_height: u32,
}

impl WgcCapture {
    pub fn start(
        d3d: &D3dContext,
        mode: CaptureMode,
        target_id: i64,
        capture_cursor: bool,
        borderless: bool,
    ) -> windows::core::Result<Self> {
        let item = create_capture_item(mode, target_id)?;
        let size = item.Size()?;
        let init_w = size.Width.max(16) as u32;
        let init_h = size.Height.max(16) as u32;

        let safe_size = SizeInt32 {
            Width: init_w as i32,
            Height: init_h as i32,
        };
        let frame_pool = Direct3D11CaptureFramePool::CreateFreeThreaded(
            &d3d.winrt_device,
            DirectXPixelFormat::B8G8R8A8UIntNormalized,
            3,
            safe_size,
        )?;

        let session = frame_pool.CreateCaptureSession(&item)?;
        let _ = session.SetIsCursorCaptureEnabled(capture_cursor);
        if borderless {
            let _ = session.SetIsBorderRequired(false);
        }

        let frame_state = Arc::new(Mutex::new(SharedFrameState {
            slots: [None, None, None],
            sizes: [(init_w, init_h), (init_w, init_h), (init_w, init_h)],
            write_idx: 0,
            read_idx: None,
            pool_size: safe_size,
        }));
        let frame_seq = Arc::new(AtomicU64::new(0));
        let closed = Arc::new(AtomicBool::new(false));
        let item_closed = Arc::clone(&closed);
        let _ = item.Closed(&TypedEventHandler::<
            GraphicsCaptureItem,
            windows::core::IInspectable,
        >::new(move |_, _| {
            item_closed.store(true, Ordering::Release);
            Ok(())
        }));

        let cb_state = Arc::clone(&frame_state);
        let cb_seq = Arc::clone(&frame_seq);
        let cb_closed = Arc::clone(&closed);
        let cb_device = SendCom(d3d.device.clone());
        let cb_ctx = SendCom(d3d.context.clone());
        let cb_winrt_dev = SendCom(d3d.winrt_device.clone());

        frame_pool.FrameArrived(&TypedEventHandler::<
            Direct3D11CaptureFramePool,
            windows::core::IInspectable,
        >::new(move |pool, _| {
            if cb_closed.load(Ordering::Acquire) {
                return Ok(());
            }
            let Some(pool) = pool.as_ref() else {
                return Ok(());
            };
            let Ok(frame) = pool.TryGetNextFrame() else {
                return Ok(());
            };

            let content_size = frame.ContentSize().unwrap_or(SizeInt32 {
                Width: 0,
                Height: 0,
            });

            if let Ok(surface) = frame.Surface() {
                if let Ok(access) = surface.cast::<IDirect3DDxgiInterfaceAccess>() {
                    if let Ok(src_tex) = unsafe { access.GetInterface::<ID3D11Texture2D>() } {
                        let mut desc = D3D11_TEXTURE2D_DESC::default();
                        unsafe { src_tex.GetDesc(&mut desc) };
                        if desc.Format != DXGI_FORMAT_B8G8R8A8_UNORM {
                            let _ = frame.Close();
                            return Ok(());
                        }
                        let w = desc.Width.max(16);
                        let h = desc.Height.max(16);

                        let mut recreate_size: Option<SizeInt32> = None;
                        if let Ok(mut guard) = cb_state.lock() {
                            let w_idx = guard.write_idx;
                            let need_alloc = guard.slots[w_idx].is_none()
                                || guard.sizes[w_idx] != (w, h);
                            if need_alloc {
                                let dst_desc = D3D11_TEXTURE2D_DESC {
                                    Width: w,
                                    Height: h,
                                    MipLevels: 1,
                                    ArraySize: 1,
                                    Format: DXGI_FORMAT_B8G8R8A8_UNORM,
                                    SampleDesc: DXGI_SAMPLE_DESC {
                                        Count: 1,
                                        Quality: 0,
                                    },
                                    Usage: D3D11_USAGE_DEFAULT,
                                    BindFlags: (D3D11_BIND_RENDER_TARGET.0
                                        | D3D11_BIND_SHADER_RESOURCE.0)
                                        as u32,
                                    CPUAccessFlags: 0,
                                    MiscFlags: 0,
                                };
                                let mut dst = None;
                                if unsafe {
                                    cb_device.get().CreateTexture2D(&dst_desc, None, Some(&mut dst))
                                }
                                .is_ok()
                                {
                                    guard.slots[w_idx] = dst.map(SendCom);
                                    guard.sizes[w_idx] = (w, h);
                                }
                            }
                            if guard.sizes[w_idx] == (w, h) {
                                if let Some(ref dst_tex) = guard.slots[w_idx] {
                                    unsafe {
                                        cb_ctx.get().CopyResource(dst_tex.get(), &src_tex);
                                    }
                                    guard.read_idx = Some(w_idx);
                                    guard.write_idx = (w_idx + 1) % 3;
                                    cb_seq.fetch_add(1, Ordering::Release);
                                }
                            }

                            if content_size.Width > 0
                                && content_size.Height > 0
                                && (content_size.Width != guard.pool_size.Width
                                    || content_size.Height != guard.pool_size.Height)
                            {
                                recreate_size = Some(content_size);
                            }
                        }

                        if let Some(new_size) = recreate_size {
                            if !cb_closed.load(Ordering::Acquire) {
                                if pool
                                    .Recreate(
                                        cb_winrt_dev.get(),
                                        DirectXPixelFormat::B8G8R8A8UIntNormalized,
                                        3,
                                        new_size,
                                    )
                                    .is_ok()
                                {
                                    if let Ok(mut guard) = cb_state.lock() {
                                        guard.pool_size = new_size;
                                        guard.slots = [None, None, None];
                                        guard.sizes = [(
                                            new_size.Width.max(16) as u32,
                                            new_size.Height.max(16) as u32,
                                        ); 3];
                                        guard.write_idx = 0;
                                        guard.read_idx = None;
                                    }
                                }
                            }
                        }
                    }
                }
            }
            let _ = frame.Close();
            Ok(())
        }))?;

        session.StartCapture()?;

        Ok(Self {
            frame_pool,
            session,
            _item: item,
            frame_state,
            frame_seq,
            closed,
            item_width: init_w,
            item_height: init_h,
        })
    }

    pub fn initial_size(&self) -> (u32, u32) {
        (self.item_width, self.item_height)
    }

    pub fn sequence(&self) -> u64 {
        self.frame_seq.load(Ordering::Acquire)
    }

    pub fn is_closed(&self) -> bool {
        self.closed.load(Ordering::Acquire)
    }

    pub fn latest_texture(&self) -> Option<(ID3D11Texture2D, u32, u32)> {
        let guard = self.frame_state.lock().ok()?;
        let r_idx = guard.read_idx?;
        let tex = guard.slots[r_idx].as_ref()?.0.clone();
        let (w, h) = guard.sizes[r_idx];
        Some((tex, w, h))
    }
}

impl Drop for WgcCapture {
    fn drop(&mut self) {
        self.closed.store(true, Ordering::Release);
        let _ = self.session.Close();
        let _ = self.frame_pool.Close();
        if let Ok(mut guard) = self.frame_state.lock() {
            guard.slots = [None, None, None];
            guard.read_idx = None;
        }
    }
}

fn create_capture_item(
    mode: CaptureMode,
    target_id: i64,
) -> windows::core::Result<GraphicsCaptureItem> {
    let interop: IGraphicsCaptureItemInterop = unsafe {
        RoGetActivationFactory(&windows::core::HSTRING::from(
            "Windows.Graphics.Capture.GraphicsCaptureItem",
        ))?
    };

    match mode {
        CaptureMode::Display => {
            let hmon = if target_id != 0 {
                HMONITOR(target_id as isize as *mut _)
            } else {
                unsafe { MonitorFromPoint(POINT { x: 0, y: 0 }, MONITOR_DEFAULTTOPRIMARY) }
            };
            unsafe { interop.CreateForMonitor(hmon) }
        }
        CaptureMode::Window => {
            let hwnd = HWND(target_id as isize as *mut _);
            unsafe { interop.CreateForWindow(hwnd) }
        }
        CaptureMode::AudioOnly => Err(windows::core::Error::from(
            windows::Win32::Foundation::E_INVALIDARG,
        )),
    }
}
