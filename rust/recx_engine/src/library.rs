use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::{Mutex, OnceLock};
use std::time::{SystemTime, UNIX_EPOCH};

use windows::core::{HSTRING, PCWSTR};
use windows::Win32::Foundation::{FILETIME, HWND, WPARAM, LPARAM};
use windows::Win32::Media::MediaFoundation::{
    MFCreateSourceReaderFromURL, MF_MT_FRAME_SIZE, MF_PD_DURATION,
    MF_SOURCE_READER_FIRST_VIDEO_STREAM, MF_SOURCE_READER_MEDIASOURCE,
};
use windows::Win32::Storage::FileSystem::GetDiskFreeSpaceExW;
use windows::Win32::System::Com::{
    CoCreateInstance, CoInitializeEx, CoTaskMemFree, CoUninitialize, CLSCTX_INPROC_SERVER,
    COINIT_APARTMENTTHREADED, COINIT_MULTITHREADED,
};

struct ComGuard(bool);

impl ComGuard {
    fn init_sta() -> Self {
        unsafe { Self(CoInitializeEx(None, COINIT_APARTMENTTHREADED).is_ok()) }
    }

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
use windows::Win32::System::ProcessStatus::{GetProcessMemoryInfo, PROCESS_MEMORY_COUNTERS};
use windows::Win32::System::SystemInformation::GetSystemInfo;
use windows::Win32::System::Threading::{GetCurrentProcess, GetProcessTimes};
use windows::Win32::UI::Input::KeyboardAndMouse::ReleaseCapture;
use windows::Win32::UI::Shell::{
    FOLDERID_LocalAppData, FOLDERID_Videos, FileOpenDialog, IFileOpenDialog, SHGetKnownFolderPath,
    ShellExecuteW, FOS_FORCEFILESYSTEM, FOS_PICKFOLDERS, KF_FLAG_DEFAULT, SIGDN_FILESYSPATH,
};
use windows::Win32::UI::WindowsAndMessaging::{
    IsZoomed, PostMessageW, SendMessageW, SetWindowDisplayAffinity, ShowWindow, HTCAPTION,
    SW_MAXIMIZE, SW_MINIMIZE, SW_RESTORE, SW_SHOWNORMAL, WDA_EXCLUDEFROMCAPTURE, WDA_NONE,
    WM_CLOSE, WM_NCLBUTTONDOWN,
};

use crate::encoder::ensure_mf_started;
use crate::types::{RecordingConfig, RecordingEntry};

pub fn default_output_dir() -> PathBuf {
    unsafe {
        if let Ok(pwstr) = SHGetKnownFolderPath(&FOLDERID_Videos, KF_FLAG_DEFAULT, None) {
            let s = pwstr.to_string().ok();
            CoTaskMemFree(Some(pwstr.0 as *const _));
            if let Some(base) = s {
                let dir = PathBuf::from(base).join("XyREC");
                let _ = fs::create_dir_all(&dir);
                return dir;
            }
        }
    }
    let fallback = std::env::current_dir()
        .unwrap_or_else(|_| PathBuf::from("."))
        .join("Recordings");
    let _ = fs::create_dir_all(&fallback);
    fallback
}

pub fn settings_file_path() -> PathBuf {
    unsafe {
        if let Ok(pwstr) = SHGetKnownFolderPath(&FOLDERID_LocalAppData, KF_FLAG_DEFAULT, None) {
            let s = pwstr.to_string().ok();
            CoTaskMemFree(Some(pwstr.0 as *const _));
            if let Some(base) = s {
                let dir = PathBuf::from(base).join("XyREC");
                let _ = fs::create_dir_all(&dir);
                return dir.join("settings.json");
            }
        }
    }
    PathBuf::from("xyrec_settings.json")
}

pub fn load_config() -> RecordingConfig {
    let path = settings_file_path();
    let mut cfg = fs::read_to_string(&path)
        .ok()
        .and_then(|s| serde_json::from_str::<RecordingConfig>(&s).ok())
        .unwrap_or_default();
    if cfg.output_dir.trim().is_empty() {
        cfg.output_dir = default_output_dir().to_string_lossy().to_string();
    } else {
        let _ = fs::create_dir_all(&cfg.output_dir);
    }
    cfg
}

pub fn save_config(cfg: &RecordingConfig) {
    static SAVE_LOCK: std::sync::OnceLock<std::sync::Mutex<()>> = std::sync::OnceLock::new();
    let _guard = SAVE_LOCK
        .get_or_init(|| std::sync::Mutex::new(()))
        .lock()
        .ok();
    let path = settings_file_path();
    if let Ok(json) = serde_json::to_string_pretty(cfg) {
        let tmp = path.with_extension("json.tmp");
        if fs::write(&tmp, json).is_ok() {
            if fs::rename(&tmp, &path).is_err() {
                let _ = fs::remove_file(&path);
                let _ = fs::rename(&tmp, &path);
            }
        }
    }
}

pub fn generate_output_path(dir: &str, prefix: &str, ext: &str) -> PathBuf {
    let base = if dir.trim().is_empty() {
        default_output_dir()
    } else {
        let p = PathBuf::from(dir);
        let _ = fs::create_dir_all(&p);
        p
    };

    let st = unsafe { windows::Win32::System::SystemInformation::GetLocalTime() };
    let stem = format!(
        "{}_{:04}-{:02}-{:02}_{:02}-{:02}-{:02}",
        prefix, st.wYear, st.wMonth, st.wDay, st.wHour, st.wMinute, st.wSecond
    );
    let mut candidate = base.join(format!("{}.{}", stem, ext));
    let mut suffix = 1u32;
    while candidate.exists() && suffix < 1000 {
        candidate = base.join(format!("{}_{}.{}", stem, suffix, ext));
        suffix += 1;
    }
    candidate
}

pub fn list_recordings(dir: &str) -> Vec<RecordingEntry> {
    let base = if dir.trim().is_empty() {
        default_output_dir()
    } else {
        PathBuf::from(dir)
    };
    let Ok(read_dir) = fs::read_dir(&base) else {
        return Vec::new();
    };

    let mut items = Vec::new();
    for entry in read_dir.flatten() {
        let path = entry.path();
        if !path.is_file() {
            continue;
        }
        let ext = path
            .extension()
            .and_then(|e| e.to_str())
            .unwrap_or("")
            .to_lowercase();
        if !matches!(ext.as_str(), "mp4" | "m4a" | "wav" | "png") {
            continue;
        }
        let Ok(meta) = entry.metadata() else {
            continue;
        };
        let modified_epoch_ms = meta
            .modified()
            .ok()
            .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
            .map(|d| d.as_millis() as u64)
            .unwrap_or(0);
        let filename = path
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or("")
            .to_string();

        let (duration_ms, width, height) = if matches!(ext.as_str(), "mp4" | "m4a") {
            probe_mf_metadata_cached(&path, meta.len(), modified_epoch_ms)
        } else if ext == "wav" {
            let data_bytes = meta.len().saturating_sub(44);
            ((data_bytes * 1000) / 192_000, 0, 0)
        } else {
            (0, 0, 0)
        };

        items.push(RecordingEntry {
            path: path.to_string_lossy().to_string(),
            filename,
            extension: ext,
            size_bytes: meta.len(),
            modified_epoch_ms,
            duration_ms,
            width,
            height,
        });
    }

    items.sort_by(|a, b| b.modified_epoch_ms.cmp(&a.modified_epoch_ms));
    items
}

static META_CACHE: OnceLock<Mutex<HashMap<(String, u64, u64), (u64, u32, u32)>>> =
    OnceLock::new();

fn probe_mf_metadata_cached(path: &Path, size: u64, mtime: u64) -> (u64, u32, u32) {
    let key = (path.to_string_lossy().to_string(), size, mtime);
    let cache = META_CACHE.get_or_init(|| Mutex::new(HashMap::new()));
    if let Ok(guard) = cache.lock() {
        if let Some(&val) = guard.get(&key) {
            return val;
        }
    }
    let val = probe_mf_metadata(path);
    if let Ok(mut guard) = cache.lock() {
        if guard.len() > 128 {
            guard.clear();
            guard.shrink_to_fit();
        }
        guard.insert(key, val);
    }
    val
}

fn probe_mf_metadata(path: &Path) -> (u64, u32, u32) {
    if ensure_mf_started().is_err() {
        return (0, 0, 0);
    }
    let _com = ComGuard::init_mta();
    unsafe {
        let url = HSTRING::from(path.as_os_str());
        let Ok(reader) = MFCreateSourceReaderFromURL(&url, None) else {
            return (0, 0, 0);
        };
        let mut duration_ms = 0u64;
        if let Ok(var) = reader.GetPresentationAttribute(
            MF_SOURCE_READER_MEDIASOURCE.0 as u32,
            &MF_PD_DURATION,
        ) {
            if let Ok(hns) = u64::try_from(&var) {
                duration_ms = hns / 10_000;
            }
        }
        let mut w = 0u32;
        let mut h = 0u32;
        if let Ok(mt) = reader.GetNativeMediaType(MF_SOURCE_READER_FIRST_VIDEO_STREAM.0 as u32, 0) {
            if let Ok(packed) = mt.GetUINT64(&MF_MT_FRAME_SIZE) {
                w = (packed >> 32) as u32;
                h = (packed & 0xFFFF_FFFF) as u32;
            }
        }
        (duration_ms, w, h)
    }
}

pub fn open_path(path: &str) -> bool {
    let wide_op: Vec<u16> = "open\0".encode_utf16().collect();
    let wide_path: Vec<u16> = path.encode_utf16().chain(std::iter::once(0)).collect();
    unsafe {
        let res = ShellExecuteW(
            None,
            PCWSTR(wide_op.as_ptr()),
            PCWSTR(wide_path.as_ptr()),
            PCWSTR::null(),
            PCWSTR::null(),
            SW_SHOWNORMAL,
        );
        (res.0 as isize) > 32
    }
}

pub fn reveal_in_explorer(path: &str) -> bool {
    Command::new("explorer.exe")
        .arg(format!("/select,{}", path))
        .spawn()
        .is_ok()
}

pub fn delete_file(path: &str) -> bool {
    fs::remove_file(path).is_ok()
}

fn is_reserved_windows_name(name: &str) -> bool {
    let base = name.split('.').next().unwrap_or("").trim().to_ascii_uppercase();
    matches!(
        base.as_str(),
        "CON"
            | "PRN"
            | "AUX"
            | "NUL"
            | "COM1"
            | "COM2"
            | "COM3"
            | "COM4"
            | "COM5"
            | "COM6"
            | "COM7"
            | "COM8"
            | "COM9"
            | "LPT1"
            | "LPT2"
            | "LPT3"
            | "LPT4"
            | "LPT5"
            | "LPT6"
            | "LPT7"
            | "LPT8"
            | "LPT9"
    )
}

pub fn rename_recording(path: &str, new_name: &str) -> Result<String, String> {
    let src = Path::new(path);
    if !src.is_file() {
        return Err("Файл не найден".to_string());
    }
    let parent = src
        .parent()
        .ok_or_else(|| "Не удалось определить папку файла".to_string())?;
    let src_name = src
        .file_name()
        .and_then(|n| n.to_str())
        .ok_or_else(|| "Некорректное имя исходного файла".to_string())?;
    let orig_ext = src.extension().and_then(|e| e.to_str()).unwrap_or("");

    let trimmed = new_name.trim();
    if trimmed.is_empty() {
        return Err("Имя файла не может быть пустым".to_string());
    }
    if trimmed == "." || trimmed == ".." {
        return Err("Недопустимое имя файла".to_string());
    }
    if trimmed.ends_with('.') {
        return Err("Имя файла не может заканчиваться точкой".to_string());
    }
    if trimmed.chars().any(|c| {
        c < ' ' || matches!(c, '<' | '>' | ':' | '"' | '/' | '\\' | '|' | '?' | '*')
    }) {
        return Err("Имя содержит недопустимые символы".to_string());
    }

    let final_name = if !orig_ext.is_empty() {
        let suffix = format!(".{}", orig_ext);
        let has_ext = trimmed.len() >= suffix.len()
            && trimmed.is_char_boundary(trimmed.len() - suffix.len())
            && trimmed[trimmed.len() - suffix.len()..].eq_ignore_ascii_case(&suffix);
        if has_ext {
            let stem_len = trimmed.len() - suffix.len();
            let stem = trimmed[..stem_len].trim_end_matches(|c| c == ' ' || c == '.');
            if stem.is_empty() {
                return Err("Имя файла не может быть пустым".to_string());
            }
            trimmed.to_string()
        } else {
            format!("{}.{}", trimmed, orig_ext)
        }
    } else {
        trimmed.to_string()
    };

    if is_reserved_windows_name(&final_name) {
        return Err("Зарезервированное имя файла Windows".to_string());
    }

    if final_name == src_name {
        return Ok(src.to_string_lossy().to_string());
    }

    let dest = parent.join(&final_name);
    let case_only_rename = final_name.eq_ignore_ascii_case(src_name);
    if !case_only_rename && dest.exists() {
        return Err("Файл с таким именем уже существует".to_string());
    }

    let old_thumb = if orig_ext.eq_ignore_ascii_case("mp4") {
        fs::metadata(src).ok().map(|meta| {
            let mtime = meta
                .modified()
                .ok()
                .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
                .map(|d| d.as_secs())
                .unwrap_or(0);
            let key = fnv1a_64(&format!("{}|{}|{}", path, meta.len(), mtime));
            let mut thumb_dir = settings_file_path()
                .parent()
                .map(|p| p.to_path_buf())
                .unwrap_or_else(|| PathBuf::from("."));
            thumb_dir.push("thumbs");
            (thumb_dir.join(format!("{:016x}.png", key)), thumb_dir)
        })
    } else {
        None
    };

    fs::rename(src, &dest).map_err(|e| format!("Не удалось переименовать файл: {}", e))?;

    let dest_str = dest.to_string_lossy().to_string();
    if let Some((old_thumb_path, thumb_dir)) = old_thumb {
        if old_thumb_path.exists() {
            if let Ok(new_meta) = fs::metadata(&dest) {
                let new_mtime = new_meta
                    .modified()
                    .ok()
                    .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
                    .map(|d| d.as_secs())
                    .unwrap_or(0);
                let new_key = fnv1a_64(&format!("{}|{}|{}", dest_str, new_meta.len(), new_mtime));
                let new_thumb_path = thumb_dir.join(format!("{:016x}.png", new_key));
                if old_thumb_path != new_thumb_path {
                    let _ = fs::rename(&old_thumb_path, &new_thumb_path);
                }
            }
        }
    }

    Ok(dest_str)
}

pub fn pick_folder_dialog(owner_hwnd: i64) -> Option<String> {
    unsafe {
        let hr = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
        let did_init = hr.is_ok();
        let res = (|| -> Option<String> {
            let dialog: IFileOpenDialog =
                CoCreateInstance(&FileOpenDialog, None, CLSCTX_INPROC_SERVER).ok()?;
            let opts = dialog.GetOptions().ok()?;
            dialog
                .SetOptions(opts | FOS_PICKFOLDERS | FOS_FORCEFILESYSTEM)
                .ok()?;
            let owner = if owner_hwnd != 0 {
                Some(HWND(owner_hwnd as isize as *mut _))
            } else {
                None
            };
            dialog.Show(owner).ok()?;
            let item = dialog.GetResult().ok()?;
            let pwstr = item.GetDisplayName(SIGDN_FILESYSPATH).ok()?;
            let s = pwstr.to_string().ok();
            CoTaskMemFree(Some(pwstr.0 as *const _));
            s
        })();
        if did_init {
            CoUninitialize();
        }
        res
    }
}

pub fn disk_free_gb(dir: &str) -> f32 {
    let wide: Vec<u16> = dir.encode_utf16().chain(std::iter::once(0)).collect();
    let mut avail = 0u64;
    unsafe {
        if GetDiskFreeSpaceExW(PCWSTR(wide.as_ptr()), Some(&mut avail), None, None).is_ok() {
            return (avail as f64 / (1024.0 * 1024.0 * 1024.0)) as f32;
        }
    }
    0.0
}

pub fn process_ram_mb() -> f32 {
    unsafe {
        let mut pmc = PROCESS_MEMORY_COUNTERS::default();
        pmc.cb = std::mem::size_of::<PROCESS_MEMORY_COUNTERS>() as u32;
        if GetProcessMemoryInfo(GetCurrentProcess(), &mut pmc, pmc.cb).is_ok() {
            return (pmc.WorkingSetSize as f64 / (1024.0 * 1024.0)) as f32;
        }
    }
    0.0
}

pub struct CpuMeter {
    last_proc_100ns: u64,
    last_wall: SystemTime,
    num_cpus: f64,
}

impl CpuMeter {
    pub fn new() -> Self {
        let num_cpus = unsafe {
            let mut si = std::mem::zeroed();
            GetSystemInfo(&mut si);
            si.dwNumberOfProcessors.max(1) as f64
        };
        Self {
            last_proc_100ns: Self::proc_time_100ns(),
            last_wall: SystemTime::now(),
            num_cpus,
        }
    }

    fn proc_time_100ns() -> u64 {
        unsafe {
            let mut create = FILETIME::default();
            let mut exit = FILETIME::default();
            let mut kernel = FILETIME::default();
            let mut user = FILETIME::default();
            if GetProcessTimes(
                GetCurrentProcess(),
                &mut create,
                &mut exit,
                &mut kernel,
                &mut user,
            )
            .is_ok()
            {
                let k = ((kernel.dwHighDateTime as u64) << 32) | (kernel.dwLowDateTime as u64);
                let u = ((user.dwHighDateTime as u64) << 32) | (user.dwLowDateTime as u64);
                return k.saturating_add(u);
            }
        }
        0
    }

    pub fn sample_pct(&mut self) -> f32 {
        let now = SystemTime::now();
        let wall_secs = now
            .duration_since(self.last_wall)
            .map(|d| d.as_secs_f64())
            .unwrap_or(0.0);
        if wall_secs < 0.25 {
            return -1.0;
        }
        let cur_proc = Self::proc_time_100ns();
        let proc_secs = cur_proc.saturating_sub(self.last_proc_100ns) as f64 / 10_000_000.0;
        self.last_proc_100ns = cur_proc;
        self.last_wall = now;
        ((proc_secs / (wall_secs * self.num_cpus)) * 100.0).clamp(0.0, 100.0) as f32
    }
}

fn is_win10_2004_or_newer() -> bool {
    use std::sync::OnceLock;
    static OK: OnceLock<bool> = OnceLock::new();
    *OK.get_or_init(|| unsafe {
        #[repr(C)]
        struct OsVersionInfoW {
            dw_os_version_info_size: u32,
            dw_major_version: u32,
            dw_minor_version: u32,
            dw_build_number: u32,
            dw_platform_id: u32,
            sz_csd_version: [u16; 128],
        }
        #[link(name = "ntdll")]
        extern "system" {
            fn RtlGetVersion(lp_version_information: *mut OsVersionInfoW) -> i32;
        }
        let mut info = std::mem::zeroed::<OsVersionInfoW>();
        info.dw_os_version_info_size = std::mem::size_of::<OsVersionInfoW>() as u32;
        if RtlGetVersion(&mut info) == 0 {
            info.dw_major_version > 10
                || (info.dw_major_version == 10 && info.dw_build_number >= 19041)
        } else {
            false
        }
    })
}

pub fn apply_exclude_from_capture(hwnd_raw: i64, exclude: bool) {
    if hwnd_raw == 0 {
        return;
    }
    let hwnd = HWND(hwnd_raw as isize as *mut _);
    let affinity = if exclude && is_win10_2004_or_newer() {
        WDA_EXCLUDEFROMCAPTURE
    } else {
        WDA_NONE
    };
    unsafe {
        let _ = SetWindowDisplayAffinity(hwnd, affinity);
    }
}

pub const WM_APP_SET_MINI_MODE: u32 = 0x8002;
pub const WM_APP_FORCE_QUIT: u32 = 0x8003;

pub fn window_action(hwnd_raw: i64, action: i32) {
    if hwnd_raw == 0 {
        return;
    }
    let hwnd = HWND(hwnd_raw as isize as *mut _);
    unsafe {
        match action {
            1 => {
                let _ = ShowWindow(hwnd, SW_MINIMIZE);
            }
            2 => {
                if IsZoomed(hwnd).as_bool() {
                    let _ = ShowWindow(hwnd, SW_RESTORE);
                } else {
                    let _ = ShowWindow(hwnd, SW_MAXIMIZE);
                }
            }
            3 => {
                let _ = PostMessageW(Some(hwnd), WM_CLOSE, WPARAM(0), LPARAM(0));
            }
            4 => {
                let _ = ReleaseCapture();
                let _ = SendMessageW(hwnd, WM_NCLBUTTONDOWN, Some(WPARAM(HTCAPTION as usize)), Some(LPARAM(0)));
            }
            5 => {
                let _ = PostMessageW(Some(hwnd), WM_APP_SET_MINI_MODE, WPARAM(1), LPARAM(0));
            }
            6 => {
                let _ = PostMessageW(Some(hwnd), WM_APP_SET_MINI_MODE, WPARAM(0), LPARAM(0));
            }
            7 => {
                let _ = PostMessageW(Some(hwnd), WM_APP_FORCE_QUIT, WPARAM(0), LPARAM(0));
            }
            _ => {}
        }
    }
}

fn fnv1a_64(s: &str) -> u64 {
    let mut h: u64 = 0xcbf29ce484222325;
    for b in s.as_bytes() {
        h ^= *b as u64;
        h = h.wrapping_mul(0x100000001b3);
    }
    h
}

pub fn get_video_thumbnail_png(video_path: &str) -> Result<String, String> {
    let src = Path::new(video_path);
    if !src.exists() {
        return Err("Файл не найден".to_string());
    }
    let ext = src
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or("")
        .to_lowercase();
    if ext == "png" {
        return Ok(video_path.to_string());
    }
    if ext != "mp4" {
        return Err("Миниатюра поддерживается только для видео и PNG".to_string());
    }
    let meta = fs::metadata(src).map_err(|e| e.to_string())?;
    let mtime = meta
        .modified()
        .ok()
        .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
        .map(|d| d.as_secs())
        .unwrap_or(0);
    let key = fnv1a_64(&format!("{}|{}|{}", video_path, meta.len(), mtime));
    let mut thumb_dir = settings_file_path()
        .parent()
        .map(|p| p.to_path_buf())
        .unwrap_or_else(|| PathBuf::from("."));
    thumb_dir.push("thumbs");
    let _ = fs::create_dir_all(&thumb_dir);
    let out_path = thumb_dir.join(format!("{:016x}.png", key));
    if out_path.exists() {
        return Ok(out_path.to_string_lossy().to_string());
    }

    use windows::Win32::Foundation::SIZE;
    use windows::Win32::Graphics::Gdi::{
        DeleteObject, GetDC, GetDIBits, GetObjectW, ReleaseDC, BITMAP, BITMAPINFO,
        BITMAPINFOHEADER, BI_RGB, DIB_RGB_COLORS, HBITMAP, HGDIOBJ,
    };
    use windows::Win32::Graphics::Imaging::{
        CLSID_WICImagingFactory, GUID_ContainerFormatPng, GUID_WICPixelFormat32bppBGRA,
        IWICImagingFactory, WICBitmapEncoderNoCache,
    };
    use windows::Win32::UI::Shell::{
        IShellItemImageFactory, SHCreateItemFromParsingName, SIIGBF_RESIZETOFIT,
        SIIGBF_THUMBNAILONLY,
    };

    unsafe {
        let _com = ComGuard::init_sta();
        let wide = HSTRING::from(src.as_os_str());
        let factory: IShellItemImageFactory =
            SHCreateItemFromParsingName(&wide, None).map_err(|e| e.to_string())?;
        let hbmp: HBITMAP = factory
            .GetImage(
                SIZE { cx: 320, cy: 180 },
                SIIGBF_RESIZETOFIT | SIIGBF_THUMBNAILONLY,
            )
            .map_err(|e| e.to_string())?;

        let mut bmp = BITMAP::default();
        let obj_bytes = GetObjectW(
            HGDIOBJ(hbmp.0),
            std::mem::size_of::<BITMAP>() as i32,
            Some(&mut bmp as *mut BITMAP as *mut _),
        );
        if obj_bytes == 0 || bmp.bmWidth <= 0 || bmp.bmHeight <= 0 {
            let _ = DeleteObject(HGDIOBJ(hbmp.0));
            return Err("Не удалось получить размеры миниатюры".to_string());
        }
        let tw = bmp.bmWidth as u32;
        let th = bmp.bmHeight as u32;

        let mut bmi = BITMAPINFO::default();
        bmi.bmiHeader.biSize = std::mem::size_of::<BITMAPINFOHEADER>() as u32;
        bmi.bmiHeader.biWidth = tw as i32;
        bmi.bmiHeader.biHeight = -(th as i32);
        bmi.bmiHeader.biPlanes = 1;
        bmi.bmiHeader.biBitCount = 32;
        bmi.bmiHeader.biCompression = BI_RGB.0;

        let stride = tw * 4;
        let mut bgra = vec![0u8; (stride as usize) * (th as usize)];
        let hdc = GetDC(None);
        let lines = GetDIBits(
            hdc,
            hbmp,
            0,
            th,
            Some(bgra.as_mut_ptr() as *mut _),
            &mut bmi,
            DIB_RGB_COLORS,
        );
        ReleaseDC(None, hdc);
        let _ = DeleteObject(HGDIOBJ(hbmp.0));
        if lines == 0 {
            return Err("Не удалось извлечь кадр".to_string());
        }

        let wic: IWICImagingFactory =
            CoCreateInstance(&CLSID_WICImagingFactory, None, CLSCTX_INPROC_SERVER)
                .map_err(|e| e.to_string())?;
        let stream = wic.CreateStream().map_err(|e| e.to_string())?;
        let out_h = HSTRING::from(out_path.as_os_str());
        stream
            .InitializeFromFilename(&out_h, windows::Win32::Foundation::GENERIC_WRITE.0)
            .map_err(|e| e.to_string())?;
        let encoder = wic
            .CreateEncoder(&GUID_ContainerFormatPng, std::ptr::null())
            .map_err(|e| e.to_string())?;
        encoder
            .Initialize(&stream, WICBitmapEncoderNoCache)
            .map_err(|e| e.to_string())?;
        let mut frame = None;
        let mut props = None;
        encoder
            .CreateNewFrame(&mut frame, &mut props)
            .map_err(|e| e.to_string())?;
        let frame = frame.ok_or_else(|| "WIC frame error".to_string())?;
        frame.Initialize(None).map_err(|e| e.to_string())?;
        frame.SetSize(tw, th).map_err(|e| e.to_string())?;
        let mut fmt = GUID_WICPixelFormat32bppBGRA;
        frame.SetPixelFormat(&mut fmt).map_err(|e| e.to_string())?;
        frame
            .WritePixels(th, stride, &bgra)
            .map_err(|e| e.to_string())?;
        frame.Commit().map_err(|e| e.to_string())?;
        encoder.Commit().map_err(|e| e.to_string())?;
    }
    Ok(out_path.to_string_lossy().to_string())
}

pub fn save_rgba_png(rgba: &[u8], width: u32, height: u32, out_path: &str) -> Result<String, String> {
    use windows::Win32::Graphics::Imaging::{
        CLSID_WICImagingFactory, GUID_ContainerFormatPng, GUID_WICPixelFormat32bppBGRA,
        IWICImagingFactory, WICBitmapEncoderNoCache,
    };

    let expected = (width as usize)
        .checked_mul(height as usize)
        .and_then(|p| p.checked_mul(4))
        .ok_or_else(|| "Переполнение размера кадра".to_string())?;
    if width == 0 || height == 0 || rgba.len() < expected {
        return Err("Нет активного кадра".to_string());
    }
    let mut bgra = Vec::with_capacity(expected);
    for px in rgba[..expected].chunks_exact(4) {
        bgra.push(px[2]);
        bgra.push(px[1]);
        bgra.push(px[0]);
        bgra.push(255);
    }
    unsafe {
        let _com = ComGuard::init_mta();
        let wic: IWICImagingFactory =
            CoCreateInstance(&CLSID_WICImagingFactory, None, CLSCTX_INPROC_SERVER)
                .map_err(|e| e.to_string())?;
        let stream = wic.CreateStream().map_err(|e| e.to_string())?;
        let out_h = HSTRING::from(out_path);
        stream
            .InitializeFromFilename(&out_h, windows::Win32::Foundation::GENERIC_WRITE.0)
            .map_err(|e| e.to_string())?;
        let encoder = wic
            .CreateEncoder(&GUID_ContainerFormatPng, std::ptr::null())
            .map_err(|e| e.to_string())?;
        encoder
            .Initialize(&stream, WICBitmapEncoderNoCache)
            .map_err(|e| e.to_string())?;
        let mut frame = None;
        let mut props = None;
        encoder
            .CreateNewFrame(&mut frame, &mut props)
            .map_err(|e| e.to_string())?;
        let frame = frame.ok_or_else(|| "WIC frame error".to_string())?;
        frame.Initialize(None).map_err(|e| e.to_string())?;
        frame.SetSize(width, height).map_err(|e| e.to_string())?;
        let mut fmt = GUID_WICPixelFormat32bppBGRA;
        frame.SetPixelFormat(&mut fmt).map_err(|e| e.to_string())?;
        frame
            .WritePixels(height, width * 4, &bgra)
            .map_err(|e| e.to_string())?;
        frame.Commit().map_err(|e| e.to_string())?;
        encoder.Commit().map_err(|e| e.to_string())?;
    }
    Ok(out_path.to_string())
}

pub fn copy_file_to_clipboard(path: &str) -> Result<(), String> {
    use windows::Win32::Foundation::{GlobalFree, HANDLE, HGLOBAL};
    use windows::Win32::System::DataExchange::{
        CloseClipboard, EmptyClipboard, OpenClipboard, SetClipboardData,
    };
    use windows::Win32::System::Memory::{
        GlobalAlloc, GlobalLock, GlobalUnlock, GMEM_MOVEABLE, GMEM_ZEROINIT,
    };
    use windows::Win32::System::Ole::CF_HDROP;

    if !Path::new(path).exists() {
        return Err("Файл не найден".to_string());
    }

    #[repr(C)]
    struct DropFiles {
        p_files: u32,
        pt_x: i32,
        pt_y: i32,
        f_nc: i32,
        f_wide: i32,
    }

    let mut wide: Vec<u16> = path.encode_utf16().collect();
    wide.push(0);
    wide.push(0);
    let header_size = std::mem::size_of::<DropFiles>();
    let bytes_len = header_size + wide.len() * 2;

    unsafe {
        if OpenClipboard(None).is_err() {
            return Err("Не удалось открыть буфер обмена".to_string());
        }
        if EmptyClipboard().is_err() {
            let _ = CloseClipboard();
            return Err("Не удалось очистить буфер обмена".to_string());
        }
        let hmem: HGLOBAL = match GlobalAlloc(GMEM_MOVEABLE | GMEM_ZEROINIT, bytes_len) {
            Ok(h) => h,
            Err(e) => {
                let _ = CloseClipboard();
                return Err(e.to_string());
            }
        };
        let ptr = GlobalLock(hmem) as *mut u8;
        if ptr.is_null() {
            let _ = GlobalFree(Some(hmem));
            let _ = CloseClipboard();
            return Err("Ошибка выделения памяти".to_string());
        }
        let hdr = DropFiles {
            p_files: header_size as u32,
            pt_x: 0,
            pt_y: 0,
            f_nc: 0,
            f_wide: 1,
        };
        std::ptr::copy_nonoverlapping(&hdr as *const DropFiles as *const u8, ptr, header_size);
        std::ptr::copy_nonoverlapping(
            wide.as_ptr() as *const u8,
            ptr.add(header_size),
            wide.len() * 2,
        );
        let _ = GlobalUnlock(hmem);
        let res = SetClipboardData(CF_HDROP.0 as u32, Some(HANDLE(hmem.0)));
        let _ = CloseClipboard();
        if res.is_err() {
            let _ = GlobalFree(Some(hmem));
            return Err("Не удалось записать в буфер обмена".to_string());
        }
    }
    Ok(())
}
