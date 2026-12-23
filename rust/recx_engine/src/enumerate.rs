use std::ffi::OsString;
use std::mem::size_of;
use std::os::windows::ffi::OsStringExt;
use std::path::Path;

use windows::core::{BOOL, PCWSTR, PWSTR};
use windows::Win32::Devices::FunctionDiscovery::PKEY_Device_FriendlyName;
use windows::Win32::Foundation::{CloseHandle, HWND, LPARAM, RECT};
use windows::Win32::Graphics::Dwm::{DwmGetWindowAttribute, DWMWA_CLOAKED};
use windows::Win32::Graphics::Dxgi::{CreateDXGIFactory1, IDXGIFactory1};
use windows::Win32::Graphics::Gdi::{
    EnumDisplayMonitors, EnumDisplaySettingsW, GetMonitorInfoW, DEVMODEW, ENUM_CURRENT_SETTINGS,
    HDC, HMONITOR, MONITORINFOEXW,
};
use windows::Win32::Media::Audio::{
    eCapture, eConsole, eRender, EDataFlow, IMMDevice, IMMDeviceEnumerator, MMDeviceEnumerator,
    DEVICE_STATE_ACTIVE,
};
use windows::Win32::System::Com::{
    CoCreateInstance, CoInitializeEx, CoTaskMemFree, CLSCTX_ALL, COINIT_MULTITHREADED, STGM_READ,
};
use windows::Win32::System::Threading::{
    OpenProcess, QueryFullProcessImageNameW, PROCESS_NAME_WIN32, PROCESS_QUERY_LIMITED_INFORMATION,
};
use windows::Win32::UI::WindowsAndMessaging::{
    EnumWindows, GetWindowLongW, GetWindowRect, GetWindowTextLengthW, GetWindowTextW,
    GetWindowThreadProcessId, IsIconic, IsWindowVisible, GWL_EXSTYLE, MONITORINFOF_PRIMARY,
    WS_EX_APPWINDOW, WS_EX_TOOLWINDOW,
};

use crate::types::{AudioDeviceInfo, GpuAdapterInfo, MonitorInfo, SourcesSnapshot, WindowInfo};

pub fn list_monitors() -> Vec<MonitorInfo> {
    let mut monitors: Vec<MonitorInfo> = Vec::new();
    unsafe {
        let _ = EnumDisplayMonitors(
            None,
            None,
            Some(monitor_enum_proc),
            LPARAM(&mut monitors as *mut Vec<MonitorInfo> as isize),
        );
    }
    monitors.sort_by(|a, b| b.is_primary.cmp(&a.is_primary).then(a.x.cmp(&b.x)));
    monitors
}

unsafe extern "system" fn monitor_enum_proc(
    hmonitor: HMONITOR,
    _hdc: HDC,
    _lprect: *mut RECT,
    lparam: LPARAM,
) -> BOOL {
    let list = &mut *(lparam.0 as *mut Vec<MonitorInfo>);
    let mut info = MONITORINFOEXW::default();
    info.monitorInfo.cbSize = size_of::<MONITORINFOEXW>() as u32;
    if GetMonitorInfoW(hmonitor, &mut info.monitorInfo as *mut _ as *mut _).as_bool() {
        let rc = info.monitorInfo.rcMonitor;
        let device_name_raw = &info.szDevice;
        let len = device_name_raw
            .iter()
            .position(|&c| c == 0)
            .unwrap_or(device_name_raw.len());
        let dev_str = String::from_utf16_lossy(&device_name_raw[..len]);

        let mut devmode = DEVMODEW::default();
        devmode.dmSize = size_of::<DEVMODEW>() as u16;
        let mut width = (rc.right - rc.left).unsigned_abs();
        let mut height = (rc.bottom - rc.top).unsigned_abs();
        let mut refresh_hz = 60u32;

        if EnumDisplaySettingsW(
            PCWSTR(device_name_raw.as_ptr()),
            ENUM_CURRENT_SETTINGS,
            &mut devmode,
        )
        .as_bool()
        {
            if devmode.dmPelsWidth > 0 && devmode.dmPelsHeight > 0 {
                width = devmode.dmPelsWidth;
                height = devmode.dmPelsHeight;
            }
            if devmode.dmDisplayFrequency > 0 {
                refresh_hz = devmode.dmDisplayFrequency;
            }
        }

        let is_primary = (info.monitorInfo.dwFlags & MONITORINFOF_PRIMARY) != 0;
        let index = list.len() + 1;
        let friendly = if is_primary {
            format!("Основной экран {} ({}×{} @ {}Hz)", index, width, height, refresh_hz)
        } else {
            format!(
                "Экран {} ({}×{} @ {}Hz) [{}]",
                index,
                width,
                height,
                refresh_hz,
                dev_str.trim_start_matches(r"\\.\")
            )
        };

        list.push(MonitorInfo {
            id: hmonitor.0 as isize as i64,
            name: friendly,
            width,
            height,
            x: rc.left,
            y: rc.top,
            refresh_hz,
            is_primary,
        });
    }
    BOOL(1)
}

pub fn list_windows(exclude_hwnd: i64) -> Vec<WindowInfo> {
    let mut ctx = WindowEnumCtx {
        exclude: exclude_hwnd as isize,
        items: Vec::new(),
        title_buf: Vec::new(),
        path_buf: Vec::new(),
    };
    unsafe {
        let _ = EnumWindows(
            Some(window_enum_proc),
            LPARAM(&mut ctx as *mut WindowEnumCtx as isize),
        );
    }
    ctx.items.sort_by(|a, b| {
        a.process_name
            .to_lowercase()
            .cmp(&b.process_name.to_lowercase())
            .then_with(|| a.title.to_lowercase().cmp(&b.title.to_lowercase()))
    });
    ctx.items
}

unsafe extern "system" fn window_enum_proc(hwnd: HWND, lparam: LPARAM) -> BOOL {
    let ctx = &mut *(lparam.0 as *mut WindowEnumCtx);
    if hwnd.0 as isize == ctx.exclude {
        return BOOL(1);
    }
    if !IsWindowVisible(hwnd).as_bool() {
        return BOOL(1);
    }
    let ex_style = GetWindowLongW(hwnd, GWL_EXSTYLE) as u32;
    if (ex_style & WS_EX_TOOLWINDOW.0) != 0 && (ex_style & WS_EX_APPWINDOW.0) == 0 {
        return BOOL(1);
    }

    let mut cloaked: u32 = 0;
    let _ = DwmGetWindowAttribute(
        hwnd,
        DWMWA_CLOAKED,
        &mut cloaked as *mut u32 as *mut _,
        size_of::<u32>() as u32,
    );
    if cloaked != 0 {
        return BOOL(1);
    }

    let title_len = GetWindowTextLengthW(hwnd);
    if title_len <= 0 {
        return BOOL(1);
    }

    let mut rect = RECT::default();
    if GetWindowRect(hwnd, &mut rect).is_err() {
        return BOOL(1);
    }
    let width = (rect.right - rect.left).max(0) as u32;
    let height = (rect.bottom - rect.top).max(0) as u32;
    let minimized = IsIconic(hwnd).as_bool();
    if !minimized && (width < 64 || height < 64) {
        return BOOL(1);
    }

    let need = (title_len + 1) as usize;
    if ctx.title_buf.len() < need {
        ctx.title_buf.resize(need, 0);
    }
    let read = GetWindowTextW(hwnd, &mut ctx.title_buf[..need]);
    if read <= 0 {
        return BOOL(1);
    }
    let title = String::from_utf16_lossy(&ctx.title_buf[..read as usize])
        .trim()
        .to_string();
    if title.is_empty()
        || title == "Program Manager"
        || title == "Windows Input Experience"
        || title == "RecX"
        || title == "Xyrec"
        || title == "XyREC"
    {
        return BOOL(1);
    }

    let mut pid: u32 = 0;
    GetWindowThreadProcessId(hwnd, Some(&mut pid));
    let process_name =
        get_process_name(pid, &mut ctx.path_buf).unwrap_or_else(|| "App".to_string());

    ctx.items.push(WindowInfo {
        id: hwnd.0 as isize as i64,
        title,
        process_name,
        width,
        height,
    });
    BOOL(1)
}

#[repr(C)]
struct WindowEnumCtx {
    exclude: isize,
    items: Vec<WindowInfo>,
    title_buf: Vec<u16>,
    path_buf: Vec<u16>,
}

fn get_process_name(pid: u32, buf: &mut Vec<u16>) -> Option<String> {
    if pid == 0 {
        return None;
    }
    unsafe {
        let handle = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid).ok()?;
        if buf.len() < 512 {
            buf.resize(512, 0);
        }
        let mut size = buf.len() as u32;
        let ok = QueryFullProcessImageNameW(
            handle,
            PROCESS_NAME_WIN32,
            PWSTR(buf.as_mut_ptr()),
            &mut size,
        )
        .is_ok();
        let _ = CloseHandle(handle);
        if !ok || size == 0 {
            return None;
        }
        let path_str = OsString::from_wide(&buf[..size as usize]);
        Path::new(&path_str)
            .file_stem()
            .map(|s| s.to_string_lossy().to_string())
    }
}

pub fn list_audio_devices(flow: EDataFlow) -> Vec<AudioDeviceInfo> {
    let mut devices = Vec::new();
    unsafe {
        let com_hr = CoInitializeEx(None, COINIT_MULTITHREADED);
        struct ComGuard(bool);
        impl Drop for ComGuard {
            fn drop(&mut self) {
                if self.0 {
                    unsafe { windows::Win32::System::Com::CoUninitialize(); }
                }
            }
        }
        let _com_guard = ComGuard(com_hr.is_ok());
        let Ok(enumerator): windows::core::Result<IMMDeviceEnumerator> =
            CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)
        else {
            return devices;
        };

        let default_id = enumerator
            .GetDefaultAudioEndpoint(flow, eConsole)
            .ok()
            .and_then(|d| device_id(&d))
            .unwrap_or_default();

        let Ok(collection) = enumerator.EnumAudioEndpoints(flow, DEVICE_STATE_ACTIVE) else {
            return devices;
        };
        let count = collection.GetCount().unwrap_or(0);
        for i in 0..count {
            let Ok(dev) = collection.Item(i) else {
                continue;
            };
            let Some(id) = device_id(&dev) else {
                continue;
            };
            let name = device_friendly_name(&dev).unwrap_or_else(|| "Аудиоустройство".to_string());
            let is_default = !default_id.is_empty() && id == default_id;
            devices.push(AudioDeviceInfo {
                id,
                name,
                is_default,
            });
        }
    }
    devices.sort_by(|a, b| b.is_default.cmp(&a.is_default).then(a.name.cmp(&b.name)));
    devices
}

unsafe fn device_id(dev: &IMMDevice) -> Option<String> {
    let pwstr = dev.GetId().ok()?;
    let s = pwstr.to_string().ok();
    CoTaskMemFree(Some(pwstr.0 as *const _));
    s
}

unsafe fn device_friendly_name(dev: &IMMDevice) -> Option<String> {
    let store = dev.OpenPropertyStore(STGM_READ).ok()?;
    let prop = store.GetValue(&PKEY_Device_FriendlyName).ok()?;
    let text = prop.to_string();
    if text.is_empty() {
        None
    } else {
        Some(text)
    }
}

pub fn list_gpu_adapters() -> Vec<GpuAdapterInfo> {
    let mut list = Vec::new();
    unsafe {
        if let Ok(factory) = CreateDXGIFactory1::<IDXGIFactory1>() {
            let mut idx = 0u32;
            while let Ok(adapter) = factory.EnumAdapters1(idx) {
                if let Ok(desc) = adapter.GetDesc1() {
                    // Пропуск WARP
                    if (desc.Flags & windows::Win32::Graphics::Dxgi::DXGI_ADAPTER_FLAG_SOFTWARE.0 as u32) == 0 {
                        let len = desc
                            .Description
                            .iter()
                            .position(|&c| c == 0)
                            .unwrap_or(desc.Description.len());
                        let name = String::from_utf16_lossy(&desc.Description[..len])
                            .trim()
                            .to_string();
                        if !name.is_empty() {
                            list.push(GpuAdapterInfo {
                                index: idx as i32,
                                name,
                                vram_mb: (desc.DedicatedVideoMemory as u64) / (1024 * 1024),
                            });
                        }
                    }
                }
                idx += 1;
            }
        }
    }
    list
}

pub fn get_sources_snapshot(exclude_hwnd: i64) -> SourcesSnapshot {
    let gpu_adapters = list_gpu_adapters();
    let gpu_name = gpu_adapters
        .first()
        .map(|g| g.name.clone())
        .unwrap_or_else(|| "Direct3D 11 GPU".to_string());
    SourcesSnapshot {
        monitors: list_monitors(),
        windows: list_windows(exclude_hwnd),
        output_devices: list_audio_devices(eRender),
        input_devices: list_audio_devices(eCapture),
        gpu_name,
        gpu_adapters,
    }
}
