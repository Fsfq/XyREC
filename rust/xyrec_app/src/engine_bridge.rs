use std::ffi::{CStr, CString};
use std::os::raw::c_char;

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct RecordingConfig {
    pub mode: String,
    pub target_id: i64,
    pub fps: u32,
    pub bitrate_kbps: u32,
    pub codec: String,
    pub resolution: String,
    pub hardware_encoder: bool,
    pub capture_cursor: bool,
    pub borderless_capture: bool,
    pub record_system_audio: bool,
    pub record_mic: bool,
    pub system_audio_device_id: String,
    pub mic_device_id: String,
    pub system_volume: f32,
    pub mic_volume: f32,
    pub audio_bitrate_kbps: u32,
    pub audio_only_format: String,
    pub output_dir: String,
    pub eco_preview_during_record: bool,
    pub exclude_from_capture: bool,
    pub gpu_index: i32,
    pub color_range: String,
    pub rate_control: String,
    pub quality: u32,
    pub keyframe_interval_sec: u32,
    pub encoder_preset: String,
    pub close_to_tray: bool,
    pub preview_quality: String,
    pub countdown_sec: u32,
}

impl Default for RecordingConfig {
    fn default() -> Self {
        Self {
            mode: "display".into(),
            target_id: 0,
            fps: 60,
            bitrate_kbps: 10000,
            codec: "h264".into(),
            resolution: "native".into(),
            hardware_encoder: true,
            capture_cursor: true,
            borderless_capture: true,
            record_system_audio: true,
            record_mic: false,
            system_audio_device_id: String::new(),
            mic_device_id: String::new(),
            system_volume: 1.0,
            mic_volume: 1.0,
            audio_bitrate_kbps: 192,
            audio_only_format: "m4a".into(),
            output_dir: String::new(),
            eco_preview_during_record: true,
            exclude_from_capture: true,
            gpu_index: -1,
            color_range: "limited".into(),
            rate_control: "vbr".into(),
            quality: 85,
            keyframe_interval_sec: 2,
            encoder_preset: "balanced".into(),
            close_to_tray: true,
            preview_quality: "sharp".into(),
            countdown_sec: 0,
        }
    }
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default)]
pub struct MonitorInfo {
    pub id: i64,
    pub name: String,
    pub width: u32,
    pub height: u32,
    pub refresh_hz: u32,
    pub is_primary: bool,
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default)]
pub struct WindowInfo {
    pub id: i64,
    pub title: String,
    pub process_name: String,
    pub width: u32,
    pub height: u32,
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default)]
pub struct AudioDeviceInfo {
    pub id: String,
    pub name: String,
    pub is_default: bool,
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default)]
pub struct GpuInfo {
    pub index: i32,
    pub name: String,
    pub has_hw_h264: bool,
    pub has_hw_hevc: bool,
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default)]
pub struct SourcesSnapshot {
    pub monitors: Vec<MonitorInfo>,
    pub windows: Vec<WindowInfo>,
    pub output_devices: Vec<AudioDeviceInfo>,
    pub input_devices: Vec<AudioDeviceInfo>,
    pub gpus: Vec<GpuInfo>,
    pub gpu_name: String,
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default)]
pub struct TelemetrySnapshot {
    pub state: String,
    pub elapsed_ms: u64,
    pub encoded_frames: u64,
    pub dropped_frames: u64,
    pub current_fps: f32,
    pub file_size_bytes: u64,
    pub output_path: String,
    pub encoder_label: String,
    pub video_width: u32,
    pub video_height: u32,
    pub system_peak: f32,
    pub mic_peak: f32,
    pub process_ram_mb: f32,
    pub process_cpu_pct: f32,
    pub disk_free_gb: f32,
    pub preview_active: bool,
    pub preview_width: u32,
    pub preview_height: u32,
    pub preview_seq: u64,
    pub last_error: String,
    pub pending_hotkey: i32,
}

impl TelemetrySnapshot {
    pub fn is_active(&self) -> bool {
        matches!(
            self.state.as_str(),
            "starting" | "recording" | "paused" | "stopping"
        )
    }

    pub fn is_recording(&self) -> bool {
        self.state == "recording"
    }

    pub fn is_paused(&self) -> bool {
        self.state == "paused"
    }
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default)]
pub struct RecordingEntry {
    pub path: String,
    pub filename: String,
    pub extension: String,
    pub size_bytes: u64,
    pub modified_epoch_ms: u64,
    pub duration_ms: u64,
    pub width: u32,
    pub height: u32,
}

impl RecordingEntry {
    pub fn is_video(&self) -> bool {
        self.extension == "mp4"
    }
    pub fn is_audio(&self) -> bool {
        matches!(self.extension.as_str(), "m4a" | "wav")
    }
    pub fn is_image(&self) -> bool {
        self.extension == "png"
    }
}

fn take_c_str(ptr: *mut c_char) -> String {
    if ptr.is_null() {
        return String::new();
    }
    let s = unsafe { CStr::from_ptr(ptr) }.to_string_lossy().into_owned();
    recx_engine::recx_free_string(ptr);
    s
}

pub fn init() {
    recx_engine::recx_init();
}

pub fn shutdown() {
    recx_engine::recx_shutdown();
}

pub fn get_config() -> RecordingConfig {
    let s = take_c_str(recx_engine::recx_get_config_json());
    serde_json::from_str(&s).unwrap_or_default()
}

pub fn set_config(cfg: &RecordingConfig) -> bool {
    let Ok(json) = serde_json::to_string(cfg) else {
        return false;
    };
    let Ok(cstr) = CString::new(json) else {
        return false;
    };
    recx_engine::recx_set_config_json(cstr.as_ptr()) != 0
}

pub fn get_sources() -> SourcesSnapshot {
    let s = take_c_str(recx_engine::recx_get_sources_json());
    serde_json::from_str(&s).unwrap_or_default()
}

pub fn get_telemetry() -> TelemetrySnapshot {
    let s = take_c_str(recx_engine::recx_get_telemetry_json());
    serde_json::from_str(&s).unwrap_or_default()
}

pub fn list_recordings() -> Vec<RecordingEntry> {
    let s = take_c_str(recx_engine::recx_list_recordings_json());
    serde_json::from_str(&s).unwrap_or_default()
}

pub fn start_recording() -> Result<(), String> {
    let s = take_c_str(recx_engine::recx_start_recording());
    let v: serde_json::Value = serde_json::from_str(&s).unwrap_or_default();
    if v["ok"].as_bool() == Some(true) {
        Ok(())
    } else {
        Err(v["error"]
            .as_str()
            .unwrap_or("Не удалось начать запись")
            .to_string())
    }
}

pub fn stop_recording() -> String {
    take_c_str(recx_engine::recx_stop_recording())
}

pub fn pause_recording(paused: bool) {
    recx_engine::recx_pause_recording(if paused { 1 } else { 0 });
}

pub fn take_screenshot() -> Result<String, String> {
    let s = take_c_str(recx_engine::recx_take_screenshot());
    let v: serde_json::Value = serde_json::from_str(&s).unwrap_or_default();
    if v["ok"].as_bool() == Some(true) {
        Ok(v["path"].as_str().unwrap_or("").to_string())
    } else {
        Err(v["error"]
            .as_str()
            .unwrap_or("Ошибка скриншота")
            .to_string())
    }
}

pub fn set_preview_enabled(enabled: bool) {
    recx_engine::recx_set_preview_enabled(if enabled { 1 } else { 0 });
}

pub fn copy_preview_rgba(buf: &mut Vec<u8>) -> Option<(u32, u32)> {
    let mut w = 0u32;
    let mut h = 0u32;
    if buf.len() < 1920 * 1080 * 4 {
        buf.resize(1920 * 1080 * 4, 0);
    }
    let copied = recx_engine::recx_copy_preview_rgba(
        buf.as_mut_ptr(),
        buf.len(),
        &mut w,
        &mut h,
    );
    if copied > 0 && w > 0 && h > 0 {
        Some((w, h))
    } else {
        None
    }
}

pub fn pick_output_folder() -> String {
    take_c_str(recx_engine::recx_pick_output_folder())
}

pub fn open_path(path: &str) -> bool {
    let Ok(cstr) = CString::new(path) else {
        return false;
    };
    recx_engine::recx_open_path(cstr.as_ptr()) != 0
}

pub fn reveal_in_explorer(path: &str) -> bool {
    let Ok(cstr) = CString::new(path) else {
        return false;
    };
    recx_engine::recx_reveal_in_explorer(cstr.as_ptr()) != 0
}

pub fn delete_recording(path: &str) -> bool {
    let Ok(cstr) = CString::new(path) else {
        return false;
    };
    recx_engine::recx_delete_recording(cstr.as_ptr()) != 0
}

pub fn format_duration_ms(ms: u64) -> String {
    let secs = ms / 1000;
    let h = secs / 3600;
    let m = (secs % 3600) / 60;
    let s = secs % 60;
    if h > 0 {
        format!("{h:02}:{m:02}:{s:02}")
    } else {
        format!("{m:02}:{s:02}")
    }
}

pub fn format_bytes(bytes: u64) -> String {
    const KB: f64 = 1024.0;
    const MB: f64 = KB * 1024.0;
    const GB: f64 = MB * 1024.0;
    let b = bytes as f64;
    if b >= GB {
        format!("{:.2} ГБ", b / GB)
    } else if b >= MB {
        format!("{:.1} МБ", b / MB)
    } else if b >= KB {
        format!("{:.0} КБ", b / KB)
    } else {
        format!("{bytes} Б")
    }
}
