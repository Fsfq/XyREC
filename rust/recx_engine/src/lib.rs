mod audio;
mod capture;
mod d3d;
mod encoder;
mod enumerate;
mod hotkeys;
mod library;
mod recorder;
mod types;

use std::ffi::{c_char, c_void, CStr, CString};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, OnceLock};

use crate::enumerate::get_sources_snapshot;
use crate::library::{
    delete_file, list_recordings, open_path, pick_folder_dialog, reveal_in_explorer, window_action,
};
use crate::recorder::{PreviewFrameStore, PreviewNotifyFn, RecXController};
use crate::types::RecordingConfig;

static MINI_MODE: AtomicBool = AtomicBool::new(false);
static PREVIEW_STORE: OnceLock<Arc<Mutex<PreviewFrameStore>>> = OnceLock::new();
static ENGINE: OnceLock<Mutex<RecXController>> = OnceLock::new();

fn preview_store() -> &'static Arc<Mutex<PreviewFrameStore>> {
    PREVIEW_STORE.get_or_init(|| Arc::new(Mutex::new(PreviewFrameStore::default())))
}

fn engine() -> &'static Mutex<RecXController> {
    ENGINE.get_or_init(|| Mutex::new(RecXController::new(Arc::clone(preview_store()))))
}

fn to_c_string(s: String) -> *mut c_char {
    let clean = s.replace('\0', "");
    CString::new(clean)
        .unwrap_or_else(|_| CString::new("{}").unwrap())
        .into_raw()
}

fn from_c_str(ptr: *const c_char) -> Option<String> {
    if ptr.is_null() {
        return None;
    }
    unsafe { CStr::from_ptr(ptr).to_str().ok().map(|s| s.to_string()) }
}

#[no_mangle]
pub extern "C" fn recx_init() -> i32 {
    let _ = engine();
    1
}

#[no_mangle]
pub extern "C" fn recx_shutdown() {
    if let Some(m) = ENGINE.get() {
        if let Ok(mut ctrl) = m.lock() {
            ctrl.shutdown();
        }
    }
}

#[no_mangle]
pub extern "C" fn recx_free_string(ptr: *mut c_char) {
    if !ptr.is_null() {
        unsafe {
            let _ = CString::from_raw(ptr);
        }
    }
}

static HOST_HWND: std::sync::atomic::AtomicI64 = std::sync::atomic::AtomicI64::new(0);

#[no_mangle]
pub extern "C" fn recx_set_host_hwnd(hwnd: i64) {
    HOST_HWND.store(hwnd, Ordering::Release);
    if let Ok(ctrl) = engine().lock() {
        ctrl.set_host_hwnd(hwnd);
    }
}

#[no_mangle]
pub extern "C" fn recx_set_texture_id(texture_id: i64) {
    if let Ok(ctrl) = engine().lock() {
        ctrl.set_texture_id(texture_id);
    }
}

#[no_mangle]
pub extern "C" fn recx_get_texture_id() -> i64 {
    engine().lock().map(|c| c.texture_id()).unwrap_or(-1)
}

#[no_mangle]
pub extern "C" fn recx_set_preview_callback(cb: Option<PreviewNotifyFn>, user_data: *mut c_void) {
    if let Ok(mut store) = preview_store().lock() {
        store.set_callback(cb, user_data);
    }
}

#[no_mangle]
pub extern "C" fn recx_copy_preview_rgba(
    dst_buf: *mut u8,
    dst_cap: usize,
    out_w: *mut u32,
    out_h: *mut u32,
) -> i32 {
    let Ok(store) = preview_store().lock() else {
        return 0;
    };
    store.copy_rgba(dst_buf, dst_cap, out_w, out_h)
}

#[no_mangle]
pub extern "C" fn recx_get_sources_json() -> *mut c_char {
    let exclude = engine().lock().map(|c| c.host_hwnd()).unwrap_or(0);
    let snap = get_sources_snapshot(exclude);
    let json = serde_json::to_string(&snap).unwrap_or_else(|_| "{}".to_string());
    to_c_string(json)
}

#[no_mangle]
pub extern "C" fn recx_get_config_json() -> *mut c_char {
    let json = engine()
        .lock()
        .ok()
        .and_then(|c| serde_json::to_string(c.config()).ok())
        .unwrap_or_else(|| "{}".to_string());
    to_c_string(json)
}

#[no_mangle]
pub extern "C" fn recx_set_config_json(json_ptr: *const c_char) -> i32 {
    let Some(text) = from_c_str(json_ptr) else {
        return 0;
    };
    let Ok(cfg) = serde_json::from_str::<RecordingConfig>(&text) else {
        return 0;
    };
    if let Ok(mut ctrl) = engine().lock() {
        ctrl.update_config(cfg);
        return 1;
    }
    0
}

#[no_mangle]
pub extern "C" fn recx_set_preview_enabled(enabled: i32) {
    if let Ok(mut ctrl) = engine().lock() {
        ctrl.set_preview_enabled(enabled != 0);
    }
}

#[no_mangle]
pub extern "C" fn recx_set_window_visible(visible: i32) {
    if let Ok(mut ctrl) = engine().lock() {
        ctrl.set_window_visible(visible != 0);
    }
}

#[no_mangle]
pub extern "C" fn recx_start_recording() -> *mut c_char {
    let resp = match engine().lock() {
        Ok(mut ctrl) => match ctrl.start_recording() {
            Ok(path) => serde_json::json!({ "ok": true, "path": path }).to_string(),
            Err(e) => serde_json::json!({ "ok": false, "error": e }).to_string(),
        },
        Err(_) => serde_json::json!({ "ok": false, "error": "Lock error" }).to_string(),
    };
    to_c_string(resp)
}

#[no_mangle]
pub extern "C" fn recx_pause_recording(paused: i32) -> i32 {
    engine()
        .lock()
        .map(|mut c| if c.pause_recording(paused != 0) { 1 } else { 0 })
        .unwrap_or(0)
}

#[no_mangle]
pub extern "C" fn recx_stop_recording() -> *mut c_char {
    let path = engine()
        .lock()
        .map(|mut c| c.stop_recording_async())
        .unwrap_or_default();
    to_c_string(path)
}

#[no_mangle]
pub extern "C" fn recx_take_screenshot() -> *mut c_char {
    let plan = match engine().lock() {
        Ok(mut ctrl) => Ok(ctrl.prepare_screenshot()),
        Err(_) => Err("Lock error".to_string()),
    };
    let resp = match plan {
        Ok(p) => match p.execute() {
            Ok(path) => serde_json::json!({ "ok": true, "path": path }).to_string(),
            Err(e) => serde_json::json!({ "ok": false, "error": e }).to_string(),
        },
        Err(e) => serde_json::json!({ "ok": false, "error": e }).to_string(),
    };
    to_c_string(resp)
}

#[no_mangle]
pub extern "C" fn recx_get_telemetry_json() -> *mut c_char {
    let json = engine()
        .lock()
        .ok()
        .and_then(|mut c| serde_json::to_string(&c.telemetry()).ok())
        .unwrap_or_else(|| "{}".to_string());
    to_c_string(json)
}

#[no_mangle]
pub extern "C" fn recx_list_recordings_json() -> *mut c_char {
    let dir = engine()
        .lock()
        .map(|c| c.config().output_dir.clone())
        .unwrap_or_default();
    let entries = list_recordings(&dir);
    let json = serde_json::to_string(&entries).unwrap_or_else(|_| "[]".to_string());
    to_c_string(json)
}

#[no_mangle]
pub extern "C" fn recx_open_path(path_ptr: *const c_char) -> i32 {
    let Some(p) = from_c_str(path_ptr) else {
        return 0;
    };
    if open_path(&p) { 1 } else { 0 }
}

#[no_mangle]
pub extern "C" fn recx_reveal_in_explorer(path_ptr: *const c_char) -> i32 {
    let Some(p) = from_c_str(path_ptr) else {
        return 0;
    };
    if reveal_in_explorer(&p) { 1 } else { 0 }
}

#[no_mangle]
pub extern "C" fn recx_delete_recording(path_ptr: *const c_char) -> i32 {
    let Some(p) = from_c_str(path_ptr) else {
        return 0;
    };
    if delete_file(&p) { 1 } else { 0 }
}

#[no_mangle]
pub extern "C" fn recx_pick_output_folder() -> *mut c_char {
    let owner = engine().lock().map(|c| c.host_hwnd()).unwrap_or(0);
    let chosen = pick_folder_dialog(owner).unwrap_or_default();
    to_c_string(chosen)
}

#[no_mangle]
pub extern "C" fn recx_window_action(action: i32) {
    let hwnd = HOST_HWND.load(Ordering::Acquire);
    window_action(hwnd, action);
}

#[no_mangle]
pub extern "C" fn recx_get_close_to_tray() -> i32 {
    engine()
        .lock()
        .map(|c| if c.close_to_tray() { 1 } else { 0 })
        .unwrap_or(1)
}

#[no_mangle]
pub extern "C" fn recx_get_mini_mode() -> i32 {
    if MINI_MODE.load(Ordering::Acquire) { 1 } else { 0 }
}

#[no_mangle]
pub extern "C" fn recx_set_mini_mode(enabled: i32) {
    MINI_MODE.store(enabled != 0, Ordering::Release);
}
