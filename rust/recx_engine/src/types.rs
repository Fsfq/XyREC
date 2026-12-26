use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CaptureMode {
    Display,
    Window,
    AudioOnly,
}

impl Default for CaptureMode {
    fn default() -> Self {
        Self::Display
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum VideoCodec {
    H264,
    Hevc,
    Av1,
}

impl Default for VideoCodec {
    fn default() -> Self {
        Self::H264
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ResolutionPreset {
    Native,
    P1440,
    P1080,
    P720,
}

impl Default for ResolutionPreset {
    fn default() -> Self {
        Self::Native
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AudioOnlyFormat {
    M4a,
    Wav,
}

impl Default for AudioOnlyFormat {
    fn default() -> Self {
        Self::M4a
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ColorRange {
    Full,
    Limited,
}

impl Default for ColorRange {
    fn default() -> Self {
        Self::Limited
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RateControlMode {
    Vbr,
    Cbr,
    Quality,
}

impl Default for RateControlMode {
    fn default() -> Self {
        Self::Vbr
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum EncoderPreset {
    Speed,
    Balanced,
    Quality,
}

impl Default for EncoderPreset {
    fn default() -> Self {
        Self::Quality
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PreviewQuality {
    Compressed,
    Sharp,
    Exact,
}

impl Default for PreviewQuality {
    fn default() -> Self {
        Self::Sharp
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct RecordingConfig {
    pub mode: CaptureMode,
    pub target_id: i64,
    pub fps: u32,
    pub bitrate_kbps: u32,
    pub codec: VideoCodec,
    pub resolution: ResolutionPreset,
    pub hardware_encoder: bool,
    pub capture_cursor: bool,
    pub borderless_capture: bool,
    pub record_system_audio: bool,
    pub record_mic: bool,
    pub system_audio_device_id: String,
    pub mic_device_id: String,
    pub system_volume: f32,
    pub mic_volume: f32,
    pub mic_noise_suppression: bool,
    pub audio_bitrate_kbps: u32,
    pub audio_only_format: AudioOnlyFormat,
    pub output_dir: String,
    pub eco_preview_during_record: bool,
    pub theme_seed: u32,
    pub dark_mode: bool,
    pub expressive_motion: bool,
    pub minimize_on_record: bool,
    pub exclude_from_capture: bool,
    pub gpu_index: i32,
    pub color_range: ColorRange,
    pub rate_control: RateControlMode,
    pub quality: u32,
    pub keyframe_interval_sec: u32,
    pub encoder_preset: EncoderPreset,
    pub close_to_tray: bool,
    pub preview_quality: PreviewQuality,
    pub countdown_sec: u32,
    pub hotkey_record_vk: u32,
    pub hotkey_pause_vk: u32,
    pub hotkey_shot_vk: u32,
    pub separate_audio_tracks: bool,
    pub region_x: i32,
    pub region_y: i32,
    pub region_w: u32,
    pub region_h: u32,
    #[serde(default)]
    pub experimental_micro_fmp4: bool,
    #[serde(default)]
    pub replay_mode: bool,
    #[serde(default = "default_replay_sec")]
    pub replay_buffer_sec: u32,
    #[serde(default = "default_replay_vk")]
    pub hotkey_replay_vk: u32,
}

fn default_replay_sec() -> u32 {
    70
}

fn default_replay_vk() -> u32 {
    0x77
}

impl Default for RecordingConfig {
    fn default() -> Self {
        Self {
            mode: CaptureMode::Display,
            target_id: 0,
            fps: 60,
            bitrate_kbps: 8_000,
            codec: VideoCodec::H264,
            resolution: ResolutionPreset::Native,
            hardware_encoder: true,
            capture_cursor: true,
            borderless_capture: true,
            record_system_audio: true,
            record_mic: false,
            system_audio_device_id: String::new(),
            mic_device_id: String::new(),
            system_volume: 1.0,
            mic_volume: 1.0,
            mic_noise_suppression: true,
            audio_bitrate_kbps: 192,
            audio_only_format: AudioOnlyFormat::M4a,
            output_dir: String::new(),
            eco_preview_during_record: false,
            theme_seed: 0xFF6750A4,
            dark_mode: true,
            expressive_motion: true,
            minimize_on_record: false,
            exclude_from_capture: true,
            gpu_index: -1,
            color_range: ColorRange::Limited,
            rate_control: RateControlMode::Vbr,
            quality: 85,
            keyframe_interval_sec: 2,
            encoder_preset: EncoderPreset::Balanced,
            close_to_tray: true,
            preview_quality: PreviewQuality::Sharp,
            countdown_sec: 0,
            hotkey_record_vk: 0x78,
            hotkey_pause_vk: 0x79,
            hotkey_shot_vk: 0x7A,
            separate_audio_tracks: false,
            region_x: 0,
            region_y: 0,
            region_w: 1280,
            region_h: 720,
            experimental_micro_fmp4: false,
            replay_mode: false,
            replay_buffer_sec: 70,
            hotkey_replay_vk: 0x77,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MonitorInfo {
    pub id: i64,
    pub name: String,
    pub width: u32,
    pub height: u32,
    pub x: i32,
    pub y: i32,
    pub refresh_hz: u32,
    pub is_primary: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WindowInfo {
    pub id: i64,
    pub title: String,
    pub process_name: String,
    pub width: u32,
    pub height: u32,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AudioDeviceInfo {
    pub id: String,
    pub name: String,
    pub is_default: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GpuAdapterInfo {
    pub index: i32,
    pub name: String,
    pub vram_mb: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SourcesSnapshot {
    pub monitors: Vec<MonitorInfo>,
    pub windows: Vec<WindowInfo>,
    pub output_devices: Vec<AudioDeviceInfo>,
    pub input_devices: Vec<AudioDeviceInfo>,
    pub gpu_name: String,
    pub gpu_adapters: Vec<GpuAdapterInfo>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RecorderState {
    Idle,
    Starting,
    Recording,
    Paused,
    Stopping,
    Error,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TelemetrySnapshot {
    pub state: RecorderState,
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
    pub last_error: String,
    pub pending_hotkey: i32,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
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
