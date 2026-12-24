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
    COINIT_APARTMENTTHREADED,
};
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

pub fn apply_exclude_from_capture(hwnd_raw: i64, exclude: bool) {
    if hwnd_raw == 0 {
        return;
    }
    let hwnd = HWND(hwnd_raw as isize as *mut _);
    let affinity = if exclude {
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
