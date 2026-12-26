use std::ffi::c_void;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicI64, AtomicU32, AtomicU64, AtomicU8, Ordering};
use std::sync::mpsc::{self, SyncSender};
use std::sync::{Arc, Mutex};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

type ScreenshotReq = Arc<Mutex<Option<(PathBuf, SyncSender<Result<(), String>>)>>>;
type ReplayReq = Arc<Mutex<Option<(PathBuf, SyncSender<Result<u64, String>>)>>>;

use windows::Win32::Foundation::{CloseHandle, HANDLE};
use windows::Win32::Graphics::Direct3D11::ID3D11Texture2D;
use windows::Win32::Graphics::Dxgi::Common::DXGI_FORMAT_B8G8R8A8_UNORM;
use windows::Win32::System::Com::{CoInitializeEx, CoUninitialize, COINIT_MULTITHREADED};
use windows::Win32::System::Threading::{
    CreateWaitableTimerExW, GetCurrentThread, SetThreadPriority, SetWaitableTimer,
    WaitForSingleObject, CREATE_WAITABLE_TIMER_HIGH_RESOLUTION, INFINITE,
    THREAD_PRIORITY_ABOVE_NORMAL, TIMER_ALL_ACCESS,
};
use windows::Win32::System::WinRT::{RoInitialize, RoUninitialize, RO_INIT_MULTITHREADED};

use crate::audio::{AudioEngine, CHUNK_SAMPLES_20MS};
use crate::capture::WgcCapture;
use crate::d3d::{
    blt_convert, compute_output_size, compute_preview_size, compute_preview_size_for,
    copy_to_staging, readback_bgra_tight, readback_bgra_to_rgba, save_bgra_texture_to_png,
    try_readback_staging_to_rgba, D3dContext, GpuVideoConverter,
};
use crate::encoder::{Mp4Encoder, VideoInputPath, WavWriter};
use crate::hotkeys::HotkeyListener;
use crate::library::{
    apply_exclude_from_capture, disk_free_gb, generate_output_path, load_config, process_ram_mb,
    save_config, CpuMeter,
};
use crate::types::{
    AudioOnlyFormat, CaptureMode, ColorRange, PreviewQuality, RecorderState, RecordingConfig,
    ResolutionPreset, TelemetrySnapshot,
};

pub type PreviewNotifyFn = extern "C" fn(user_data: *mut c_void);

pub struct PreviewFrameStore {
    rgba: Vec<u8>,
    width: u32,
    height: u32,
    notify_fn: Option<PreviewNotifyFn>,
    notify_ctx: usize,
}

impl Default for PreviewFrameStore {
    fn default() -> Self {
        Self {
            rgba: Vec::new(),
            width: 0,
            height: 0,
            notify_fn: None,
            notify_ctx: 0,
        }
    }
}

impl PreviewFrameStore {
    pub(crate) fn update(&mut self, width: u32, height: u32, src: &[u8]) -> Option<(PreviewNotifyFn, usize)> {
        if self.rgba.len() != src.len() {
            self.rgba.resize(src.len(), 255);
            if self.rgba.capacity() > src.len().saturating_mul(2) {
                self.rgba.shrink_to_fit();
            }
        }
        self.rgba.copy_from_slice(src);
        self.width = width;
        self.height = height;
        self.notify_target()
    }

    pub fn clear_and_shrink(&mut self) {
        self.rgba.clear();
        self.rgba.shrink_to_fit();
        self.width = 0;
        self.height = 0;
    }

    fn notify_target(&self) -> Option<(PreviewNotifyFn, usize)> {
        if self.width > 0 && self.height > 0 && !self.rgba.is_empty() {
            self.notify_fn.map(|cb| (cb, self.notify_ctx))
        } else {
            None
        }
    }

    pub fn set_callback(&mut self, cb: Option<PreviewNotifyFn>, ctx: *mut c_void) {
        self.notify_fn = cb;
        self.notify_ctx = ctx as usize;
    }

    pub fn copy_rgba(
        &self,
        dst_buf: *mut u8,
        dst_cap: usize,
        out_w: *mut u32,
        out_h: *mut u32,
    ) -> i32 {
        if self.width == 0 || self.height == 0 || self.rgba.is_empty() {
            return 0;
        }
        unsafe {
            if !out_w.is_null() {
                *out_w = self.width;
            }
            if !out_h.is_null() {
                *out_h = self.height;
            }
            if dst_buf.is_null() || dst_cap < self.rgba.len() {
                return -(self.rgba.len() as i32);
            }
            std::ptr::copy_nonoverlapping(self.rgba.as_ptr(), dst_buf, self.rgba.len());
        }
        1
    }
}

struct RecordingClock {
    start: Instant,
    paused_total: Duration,
    pause_started: Option<Instant>,
}

impl RecordingClock {
    fn new() -> Self {
        Self {
            start: Instant::now(),
            paused_total: Duration::ZERO,
            pause_started: None,
        }
    }

    fn set_paused(&mut self, paused: bool) {
        match (paused, self.pause_started) {
            (true, None) => self.pause_started = Some(Instant::now()),
            (false, Some(ps)) => {
                self.paused_total += ps.elapsed();
                self.pause_started = None;
            }
            _ => {}
        }
    }

    fn elapsed(&self) -> Duration {
        let now = self.pause_started.unwrap_or_else(Instant::now);
        now.saturating_duration_since(self.start)
            .saturating_sub(self.paused_total)
    }

    fn elapsed_hns(&self) -> i64 {
        (self.elapsed().as_nanos() / 100) as i64
    }
}

struct HighResTimer {
    handle: Option<HANDLE>,
}

impl HighResTimer {
    fn new() -> Self {
        let handle = unsafe {
            CreateWaitableTimerExW(
                None,
                None,
                CREATE_WAITABLE_TIMER_HIGH_RESOLUTION,
                TIMER_ALL_ACCESS.0,
            )
            .ok()
        };
        Self { handle }
    }

    fn sleep_hns(&self, hns: i64) {
        if hns <= 0 {
            return;
        }
        if let Some(h) = self.handle {
            let due = -hns;
            unsafe {
                if SetWaitableTimer(h, &due, 0, None, None, false).is_ok() {
                    let _ = WaitForSingleObject(h, INFINITE);
                    return;
                }
            }
        }
        let micros = (hns / 10).max(1) as u64;
        thread::sleep(Duration::from_micros(micros));
    }
}

impl Drop for HighResTimer {
    fn drop(&mut self) {
        if let Some(h) = self.handle {
            unsafe {
                let _ = CloseHandle(h);
            }
        }
    }
}

struct SharedMetrics {
    state: AtomicU8,
    elapsed_ms: AtomicU64,
    encoded_frames: AtomicU64,
    dropped_frames: AtomicU64,
    current_fps_bits: AtomicU32,
    file_size_bytes: AtomicU64,
    video_width: AtomicU32,
    video_height: AtomicU32,
    system_peak_bits: AtomicU32,
    mic_peak_bits: AtomicU32,
    preview_active: AtomicBool,
    preview_width: AtomicU32,
    preview_height: AtomicU32,
    strings_ver: AtomicU64,
    output_path: Mutex<String>,
    encoder_label: Mutex<String>,
    last_error: Mutex<String>,
}

impl SharedMetrics {
    fn new() -> Self {
        Self {
            state: AtomicU8::new(Self::state_to_u8(RecorderState::Idle)),
            elapsed_ms: AtomicU64::new(0),
            encoded_frames: AtomicU64::new(0),
            dropped_frames: AtomicU64::new(0),
            current_fps_bits: AtomicU32::new(0.0f32.to_bits()),
            file_size_bytes: AtomicU64::new(0),
            video_width: AtomicU32::new(0),
            video_height: AtomicU32::new(0),
            system_peak_bits: AtomicU32::new(0.0f32.to_bits()),
            mic_peak_bits: AtomicU32::new(0.0f32.to_bits()),
            preview_active: AtomicBool::new(false),
            preview_width: AtomicU32::new(0),
            preview_height: AtomicU32::new(0),
            strings_ver: AtomicU64::new(0),
            output_path: Mutex::new(String::new()),
            encoder_label: Mutex::new(String::new()),
            last_error: Mutex::new(String::new()),
        }
    }

    fn state_to_u8(s: RecorderState) -> u8 {
        match s {
            RecorderState::Idle => 0,
            RecorderState::Starting => 1,
            RecorderState::Recording => 2,
            RecorderState::Paused => 3,
            RecorderState::Stopping => 4,
            RecorderState::Error => 5,
        }
    }

    fn get_state(&self) -> RecorderState {
        match self.state.load(Ordering::Acquire) {
            1 => RecorderState::Starting,
            2 => RecorderState::Recording,
            3 => RecorderState::Paused,
            4 => RecorderState::Stopping,
            5 => RecorderState::Error,
            _ => RecorderState::Idle,
        }
    }

    fn set_state(&self, s: RecorderState) {
        self.state.store(Self::state_to_u8(s), Ordering::Release);
    }

    fn set_error(&self, msg: String) {
        let changed = if let Ok(mut e) = self.last_error.lock() {
            if *e != msg {
                *e = msg;
                true
            } else {
                false
            }
        } else {
            false
        };
        if changed {
            self.strings_ver.fetch_add(1, Ordering::Release);
        }
        self.set_state(RecorderState::Error);
    }

    fn set_output_path(&self, path: String) {
        let changed = if let Ok(mut p) = self.output_path.lock() {
            if *p != path {
                *p = path;
                true
            } else {
                false
            }
        } else {
            false
        };
        if changed {
            self.strings_ver.fetch_add(1, Ordering::Release);
        }
    }

    fn set_encoder_label(&self, label: String) {
        let changed = if let Ok(mut l) = self.encoder_label.lock() {
            if *l != label {
                *l = label;
                true
            } else {
                false
            }
        } else {
            false
        };
        if changed {
            self.strings_ver.fetch_add(1, Ordering::Release);
        }
    }

    fn clear_error(&self) {
        let changed = if let Ok(mut e) = self.last_error.lock() {
            let was_non_empty = !e.is_empty();
            e.clear();
            if e.capacity() > 128 {
                e.shrink_to_fit();
            }
            was_non_empty
        } else {
            false
        };
        if changed {
            self.strings_ver.fetch_add(1, Ordering::Release);
        }
    }
}

struct ActiveRecording {
    stop_flag: Arc<AtomicBool>,
    pause_flag: Arc<AtomicBool>,
    screenshot_req: ScreenshotReq,
    replay_req: ReplayReq,
    audio_volumes: Arc<Mutex<(f32, f32)>>,
    join: Option<JoinHandle<()>>,
}

struct PreviewWorker {
    stop_flag: Arc<AtomicBool>,
    screenshot_req: ScreenshotReq,
    join: Option<JoinHandle<()>>,
    mode: CaptureMode,
    target_id: i64,
    capture_cursor: bool,
    borderless: bool,
    preview_quality: PreviewQuality,
    resolution: ResolutionPreset,
    color_range: ColorRange,
    gpu_index: i32,
}

pub struct ScreenshotPlan {
    out: PathBuf,
    rec_rx: Option<mpsc::Receiver<Result<(), String>>>,
    preview_rx: Option<mpsc::Receiver<Result<(), String>>>,
    mode: CaptureMode,
    target_id: i64,
    capture_cursor: bool,
    borderless: bool,
}

impl ScreenshotPlan {
    pub fn execute(self) -> Result<String, String> {
        let out_str = self.out.to_string_lossy().to_string();
        if let Some(rx) = self.rec_rx {
            if let Ok(res) = rx.recv_timeout(Duration::from_millis(1500)) {
                return res.map(|_| out_str);
            }
        }
        if let Some(rx) = self.preview_rx {
            if let Ok(res) = rx.recv_timeout(Duration::from_millis(1500)) {
                return res.map(|_| out_str);
            }
        }

        let out_clone = self.out;
        let mode = self.mode;
        let target_id = self.target_id;
        let cursor = self.capture_cursor;
        let borderless = self.borderless;

        let res = thread::spawn(move || -> Result<(), String> {
            unsafe {
                let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
                let _ = RoInitialize(RO_INIT_MULTITHREADED);
            }
            let r = (|| -> Result<(), String> {
                let d3d = D3dContext::new().map_err(|e| e.to_string())?;
                let cap = WgcCapture::start(&d3d, mode, target_id, cursor, borderless)
                    .map_err(|e| e.to_string())?;
                let deadline = Instant::now() + Duration::from_millis(1200);
                while cap.sequence() == 0 && Instant::now() < deadline {
                    thread::sleep(Duration::from_millis(10));
                }
                let Some((tex, _, _)) = cap.latest_texture() else {
                    return Err("Не удалось получить кадр для скриншота".to_string());
                };
                save_bgra_texture_to_png(&d3d, &tex, &out_clone).map_err(|e| e.to_string())?;
                Ok(())
            })();
            unsafe {
                RoUninitialize();
                CoUninitialize();
            }
            r
        })
        .join()
        .map_err(|_| "Ошибка потока скриншота".to_string())?;

        res?;
        Ok(out_str)
    }
}

pub struct RecXController {
    config: RecordingConfig,
    metrics: Arc<SharedMetrics>,
    preview_store: Arc<Mutex<PreviewFrameStore>>,
    preview_enabled: Arc<AtomicBool>,
    window_visible: Arc<AtomicBool>,
    host_hwnd: AtomicI64,
    texture_id: AtomicI64,
    active_recording: Option<ActiveRecording>,
    preview_worker: Option<PreviewWorker>,
    idle_audio: Option<AudioEngine>,
    idle_audio_sig: (bool, bool, String, String),
    hotkeys: HotkeyListener,
    cpu_meter: CpuMeter,
    last_cpu_pct: f32,
    last_disk_check: Instant,
    cached_disk_free_gb: f32,
    last_size_check: Instant,
    cached_file_size: u64,
    cached_strings_ver: u64,
    cached_output_path: String,
    cached_encoder_label: String,
    cached_last_error: String,
}

impl RecXController {
    pub fn new(preview_store: Arc<Mutex<PreviewFrameStore>>) -> Self {
        let config = load_config();
        let metrics = Arc::new(SharedMetrics::new());
        let hotkeys = HotkeyListener::start_with_replay(
            config.hotkey_record_vk,
            config.hotkey_pause_vk,
            config.hotkey_shot_vk,
            config.hotkey_replay_vk,
        );
        let mut ctrl = Self {
            config,
            metrics,
            preview_store,
            preview_enabled: Arc::new(AtomicBool::new(true)),
            window_visible: Arc::new(AtomicBool::new(true)),
            host_hwnd: AtomicI64::new(0),
            texture_id: AtomicI64::new(-1),
            active_recording: None,
            preview_worker: None,
            idle_audio: None,
            idle_audio_sig: (false, false, String::new(), String::new()),
            hotkeys,
            cpu_meter: CpuMeter::new(),
            last_cpu_pct: 0.0,
            last_disk_check: Instant::now() - Duration::from_secs(10),
            cached_disk_free_gb: 0.0,
            last_size_check: Instant::now() - Duration::from_secs(10),
            cached_file_size: 0,
            cached_strings_ver: 0,
            cached_output_path: String::new(),
            cached_encoder_label: String::new(),
            cached_last_error: String::new(),
        };
        ctrl.sync_idle_audio();
        ctrl.sync_preview_worker();
        ctrl
    }

    pub fn set_host_hwnd(&self, hwnd: i64) {
        self.host_hwnd.store(hwnd, Ordering::Release);
        apply_exclude_from_capture(hwnd, self.config.exclude_from_capture);
    }

    pub fn host_hwnd(&self) -> i64 {
        self.host_hwnd.load(Ordering::Acquire)
    }

    pub fn set_texture_id(&self, id: i64) {
        self.texture_id.store(id, Ordering::Release);
    }

    pub fn texture_id(&self) -> i64 {
        self.texture_id.load(Ordering::Acquire)
    }

    pub fn config(&self) -> &RecordingConfig {
        &self.config
    }

    pub fn close_to_tray(&self) -> bool {
        self.config.close_to_tray
    }

    pub fn update_config(&mut self, mut new_cfg: RecordingConfig) {
        if new_cfg.output_dir.trim().is_empty() {
            new_cfg.output_dir = self.config.output_dir.clone();
        }
        new_cfg.fps = new_cfg.fps.clamp(15, 240);
        new_cfg.bitrate_kbps = new_cfg.bitrate_kbps.clamp(2_000, 100_000);
        new_cfg.system_volume = new_cfg.system_volume.clamp(0.0, 2.0);
        new_cfg.mic_volume = new_cfg.mic_volume.clamp(0.0, 2.0);

        let cfg_to_save = new_cfg.clone();
        thread::spawn(move || save_config(&cfg_to_save));
        apply_exclude_from_capture(self.host_hwnd(), new_cfg.exclude_from_capture);
        let hk_changed = new_cfg.hotkey_record_vk != self.config.hotkey_record_vk
            || new_cfg.hotkey_pause_vk != self.config.hotkey_pause_vk
            || new_cfg.hotkey_shot_vk != self.config.hotkey_shot_vk
            || new_cfg.hotkey_replay_vk != self.config.hotkey_replay_vk;
        self.config = new_cfg;
        if hk_changed {
            self.hotkeys.stop();
            self.hotkeys = HotkeyListener::start_with_replay(
                self.config.hotkey_record_vk,
                self.config.hotkey_pause_vk,
                self.config.hotkey_shot_vk,
                self.config.hotkey_replay_vk,
            );
        }

        if let Some(ref rec) = self.active_recording {
            if let Ok(mut vols) = rec.audio_volumes.lock() {
                *vols = (self.config.system_volume, self.config.mic_volume);
            }
        } else {
            self.sync_idle_audio();
            self.sync_preview_worker();
        }
    }

    pub fn set_preview_enabled(&mut self, enabled: bool) {
        self.preview_enabled.store(enabled, Ordering::Release);
        if !enabled {
            if let Ok(mut store) = self.preview_store.lock() {
                store.clear_and_shrink();
            }
        }
        if self.active_recording.is_none() {
            self.sync_preview_worker();
        }
    }

    pub fn set_window_visible(&mut self, visible: bool) {
        self.window_visible.store(visible, Ordering::Release);
        if !visible {
            if let Ok(mut store) = self.preview_store.lock() {
                store.clear_and_shrink();
            }
        }
        if self.active_recording.is_none() {
            self.sync_preview_worker();
        }
    }

    fn sync_idle_audio(&mut self) {
        if self.active_recording.is_some() {
            return;
        }
        let unchanged = self.idle_audio_sig.0 == self.config.record_system_audio
            && self.idle_audio_sig.1 == self.config.record_mic
            && self.idle_audio_sig.2 == self.config.system_audio_device_id
            && self.idle_audio_sig.3 == self.config.mic_device_id;
        if self.idle_audio.is_some() && unchanged {
            if let Some(ref eng) = self.idle_audio {
                eng.set_volumes(self.config.system_volume, self.config.mic_volume);
                eng.set_mic_noise_suppression(self.config.mic_noise_suppression);
            }
            return;
        }
        let sig = (
            self.config.record_system_audio,
            self.config.record_mic,
            self.config.system_audio_device_id.clone(),
            self.config.mic_device_id.clone(),
        );
        if let Some(old) = self.idle_audio.take() {
            thread::spawn(move || drop(old));
        }
        self.idle_audio_sig = sig;
        if self.config.record_system_audio || self.config.record_mic {
            let eng = AudioEngine::start(
                self.config.record_system_audio,
                self.config.record_mic,
                self.config.system_audio_device_id.clone(),
                self.config.mic_device_id.clone(),
                self.config.system_volume,
                self.config.mic_volume,
            );
            eng.set_mic_noise_suppression(self.config.mic_noise_suppression);
            self.idle_audio = Some(eng);
        }
    }

    fn stop_preview_worker(&mut self) {
        if let Some(mut pw) = self.preview_worker.take() {
            pw.stop_flag.store(true, Ordering::Release);
            if let Some(j) = pw.join.take() {
                // Фоновая очистка
                thread::spawn(move || {
                    let _ = j.join();
                });
            }
        }
        self.metrics.preview_active.store(false, Ordering::Release);
    }

    fn sync_preview_worker(&mut self) {
        if self.active_recording.is_some() {
            return;
        }
        let want_preview = self.preview_enabled.load(Ordering::Acquire)
            && self.window_visible.load(Ordering::Acquire)
            && self.config.mode != CaptureMode::AudioOnly;

        if !want_preview {
            self.stop_preview_worker();
            if let Ok(mut store) = self.preview_store.lock() {
                store.clear_and_shrink();
            }
            return;
        }

        if let Some(ref pw) = self.preview_worker {
            if pw.mode == self.config.mode
                && pw.target_id == self.config.target_id
                && pw.capture_cursor == self.config.capture_cursor
                && pw.borderless == self.config.borderless_capture
                && pw.preview_quality == self.config.preview_quality
                && pw.resolution == self.config.resolution
                && pw.color_range == self.config.color_range
                && pw.gpu_index == self.config.gpu_index
            {
                return;
            }
            let quality_changed = pw.preview_quality != self.config.preview_quality
                || pw.resolution != self.config.resolution;
            if quality_changed {
                if let Ok(mut store) = self.preview_store.lock() {
                    store.clear_and_shrink();
                }
            }
        }

        self.stop_preview_worker();

        let mode = self.config.mode;
        let target_id = self.config.target_id;
        let capture_cursor = self.config.capture_cursor;
        let borderless = self.config.borderless_capture;
        let preview_quality = self.config.preview_quality;
        let resolution = self.config.resolution;
        let color_range = self.config.color_range;
        let gpu_index = self.config.gpu_index;
        let stop_flag = Arc::new(AtomicBool::new(false));
        let screenshot_req: ScreenshotReq = Arc::new(Mutex::new(None));

        let sf = Arc::clone(&stop_flag);
        let sc_req = Arc::clone(&screenshot_req);
        let store = Arc::clone(&self.preview_store);
        let metrics = Arc::clone(&self.metrics);

        let join = thread::spawn(move || {
            run_idle_preview_thread(
                mode,
                target_id,
                capture_cursor,
                borderless,
                preview_quality,
                resolution,
                color_range,
                gpu_index,
                sf,
                sc_req,
                store,
                metrics,
            );
        });

        self.preview_worker = Some(PreviewWorker {
            stop_flag,
            screenshot_req,
            join: Some(join),
            mode,
            target_id,
            capture_cursor,
            borderless,
            preview_quality,
            resolution,
            color_range,
            gpu_index,
        });
    }

    pub fn start_recording(&mut self) -> Result<String, String> {
        self.reap_finished_recording();
        if self.active_recording.is_some() {
            return Err("Запись уже идёт".to_string());
        }

        self.stop_preview_worker();
        if let Some(mut idle) = self.idle_audio.take() {
            idle.stop();
        }

        let cfg = self.config.clone();
        let (prefix, ext) = match cfg.mode {
            CaptureMode::AudioOnly => match cfg.audio_only_format {
                AudioOnlyFormat::M4a => ("XyREC_Audio", "m4a"),
                AudioOnlyFormat::Wav => ("XyREC_Audio", "wav"),
            },
            _ => ("XyREC", "mp4"),
        };
        let output_path = generate_output_path(&cfg.output_dir, prefix, ext);
        let output_str = output_path.to_string_lossy().to_string();

        self.metrics.set_state(RecorderState::Starting);
        self.metrics.elapsed_ms.store(0, Ordering::Release);
        self.metrics.encoded_frames.store(0, Ordering::Release);
        self.metrics.dropped_frames.store(0, Ordering::Release);
        self.metrics
            .current_fps_bits
            .store(0.0f32.to_bits(), Ordering::Release);
        self.metrics.file_size_bytes.store(0, Ordering::Release);
        self.metrics.set_output_path(output_str.clone());
        self.metrics.clear_error();
        if cfg.mode == CaptureMode::AudioOnly || cfg.eco_preview_during_record {
            if let Ok(mut store) = self.preview_store.lock() {
                store.clear_and_shrink();
            }
        }

        let stop_flag = Arc::new(AtomicBool::new(false));
        let pause_flag = Arc::new(AtomicBool::new(false));
        let screenshot_req: ScreenshotReq = Arc::new(Mutex::new(None));
        let replay_req: ReplayReq = Arc::new(Mutex::new(None));
        let audio_volumes = Arc::new(Mutex::new((cfg.system_volume, cfg.mic_volume)));

        let sf = Arc::clone(&stop_flag);
        let pf = Arc::clone(&pause_flag);
        let sc = Arc::clone(&screenshot_req);
        let rr = Arc::clone(&replay_req);
        let av = Arc::clone(&audio_volumes);
        let metrics = Arc::clone(&self.metrics);
        let preview_store = Arc::clone(&self.preview_store);
        let preview_enabled = Arc::clone(&self.preview_enabled);
        let window_visible = Arc::clone(&self.window_visible);
        let out_clone = output_path.clone();

        let join = thread::spawn(move || {
            run_recording_thread(
                cfg,
                out_clone,
                sf,
                pf,
                sc,
                rr,
                av,
                metrics,
                preview_store,
                preview_enabled,
                window_visible,
            );
        });

        self.active_recording = Some(ActiveRecording {
            stop_flag,
            pause_flag,
            screenshot_req,
            replay_req,
            audio_volumes,
            join: Some(join),
        });

        Ok(output_str)
    }

    pub fn save_replay(&mut self) -> Result<String, String> {
        let Some(ref rec) = self.active_recording else {
            return Err("Режим «Удачный кадр» не запущен".to_string());
        };
        let out = generate_output_path(&self.config.output_dir, "XyREC_Moment", "mp4");
        let (tx, rx) = mpsc::sync_channel(1);
        if let Ok(mut slot) = rec.replay_req.lock() {
            *slot = Some((out.clone(), tx));
        } else {
            return Err("Ошибка блокировки буфера повтора".to_string());
        }
        match rx.recv_timeout(Duration::from_secs(5)) {
            Ok(Ok(_bytes)) => Ok(out.to_string_lossy().to_string()),
            Ok(Err(e)) => Err(e),
            Err(_) => Err("Таймаут сохранения момента".to_string()),
        }
    }

    pub fn pause_recording(&mut self, paused: bool) -> bool {
        if let Some(ref rec) = self.active_recording {
            rec.pause_flag.store(paused, Ordering::Release);
            let cur = self.metrics.get_state();
            if paused && cur == RecorderState::Recording {
                self.metrics.set_state(RecorderState::Paused);
            } else if !paused && cur == RecorderState::Paused {
                self.metrics.set_state(RecorderState::Recording);
            }
            return true;
        }
        false
    }

    pub fn stop_recording_async(&mut self) -> String {
        if let Some(ref rec) = self.active_recording {
            self.metrics.set_state(RecorderState::Stopping);
            rec.stop_flag.store(true, Ordering::Release);
        }
        self.metrics
            .output_path
            .lock()
            .map(|s| s.clone())
            .unwrap_or_default()
    }

    pub fn stop_recording_blocking(&mut self) -> String {
        if let Some(mut rec) = self.active_recording.take() {
            self.metrics.set_state(RecorderState::Stopping);
            rec.stop_flag.store(true, Ordering::Release);
            if let Some(join) = rec.join.take() {
                let _ = join.join();
            }
            if self.metrics.get_state() != RecorderState::Error {
                self.metrics.set_state(RecorderState::Idle);
            }
        }
        self.metrics
            .output_path
            .lock()
            .map(|s| s.clone())
            .unwrap_or_default()
    }

    pub fn prepare_screenshot(&mut self) -> ScreenshotPlan {
        let out = generate_output_path(&self.config.output_dir, "XyREC_Shot", "png");
        let rec_rx = if self.config.mode != CaptureMode::AudioOnly {
            if let Some(ref rec) = self.active_recording {
                let (tx, rx) = mpsc::sync_channel(1);
                if let Ok(mut slot) = rec.screenshot_req.lock() {
                    *slot = Some((out.clone(), tx));
                    Some(rx)
                } else {
                    None
                }
            } else {
                None
            }
        } else {
            None
        };
        let preview_rx = if rec_rx.is_none() {
            if let Some(ref pw) = self.preview_worker {
                let (tx, rx) = mpsc::sync_channel(1);
                if let Ok(mut slot) = pw.screenshot_req.lock() {
                    *slot = Some((out.clone(), tx));
                    Some(rx)
                } else {
                    None
                }
            } else {
                None
            }
        } else {
            None
        };
        let mode = if self.config.mode == CaptureMode::AudioOnly {
            CaptureMode::Display
        } else {
            self.config.mode
        };
        ScreenshotPlan {
            out,
            rec_rx,
            preview_rx,
            mode,
            target_id: self.config.target_id,
            capture_cursor: self.config.capture_cursor,
            borderless: self.config.borderless_capture,
        }
    }

    fn reap_finished_recording(&mut self) {
        let finished = self
            .active_recording
            .as_ref()
            .and_then(|r| r.join.as_ref())
            .map(|j| j.is_finished())
            .unwrap_or(false);
        if finished {
            if let Some(mut rec) = self.active_recording.take() {
                if let Some(j) = rec.join.take() {
                    let _ = j.join();
                }
            }
            self.sync_idle_audio();
            self.sync_preview_worker();
        }
    }

    pub fn telemetry(&mut self) -> TelemetrySnapshot {
        self.reap_finished_recording();

        let cpu = self.cpu_meter.sample_pct();
        if cpu >= 0.0 {
            self.last_cpu_pct = cpu;
        }

        let (sys_peak, mic_peak) = if self.active_recording.is_some() {
            (
                f32::from_bits(self.metrics.system_peak_bits.load(Ordering::Relaxed)),
                f32::from_bits(self.metrics.mic_peak_bits.load(Ordering::Relaxed)),
            )
        } else if let Some(ref idle) = self.idle_audio {
            idle.peaks()
        } else {
            (0.0, 0.0)
        };

        let ver = self.metrics.strings_ver.load(Ordering::Acquire);
        if ver != self.cached_strings_ver {
            self.cached_strings_ver = ver;
            if let Ok(op) = self.metrics.output_path.lock() {
                self.cached_output_path.clone_from(&op);
            }
            if let Ok(el) = self.metrics.encoder_label.lock() {
                self.cached_encoder_label.clone_from(&el);
            }
            if let Ok(le) = self.metrics.last_error.lock() {
                self.cached_last_error.clone_from(&le);
            }
        }

        let file_size_bytes =
            if self.active_recording.is_some() && !self.cached_output_path.is_empty() {
                if self.last_size_check.elapsed() >= Duration::from_millis(500) {
                    self.last_size_check = Instant::now();
                    self.cached_file_size = std::fs::metadata(&self.cached_output_path)
                        .map(|m| m.len())
                        .unwrap_or(self.cached_file_size);
                }
                self.cached_file_size
            } else {
                let sz = self.metrics.file_size_bytes.load(Ordering::Relaxed);
                self.cached_file_size = sz;
                sz
            };

        if self.last_disk_check.elapsed() >= Duration::from_secs(2) {
            self.last_disk_check = Instant::now();
            self.cached_disk_free_gb = disk_free_gb(&self.config.output_dir);
        }
        let free_gb = self.cached_disk_free_gb;
        if free_gb > 0.0 && free_gb < 0.5 {
            if let Some(ref rec) = self.active_recording {
                if !rec.stop_flag.swap(true, Ordering::AcqRel) {
                    self.metrics
                        .set_error("Мало места на диске (<500 МБ) — запись остановлена".to_string());
                    if let Ok(le) = self.metrics.last_error.lock() {
                        self.cached_last_error.clone_from(&le);
                    }
                    self.cached_strings_ver = self.metrics.strings_ver.load(Ordering::Acquire);
                }
            }
        }

        TelemetrySnapshot {
            state: self.metrics.get_state(),
            elapsed_ms: self.metrics.elapsed_ms.load(Ordering::Relaxed),
            encoded_frames: self.metrics.encoded_frames.load(Ordering::Relaxed),
            dropped_frames: self.metrics.dropped_frames.load(Ordering::Relaxed),
            current_fps: f32::from_bits(self.metrics.current_fps_bits.load(Ordering::Relaxed)),
            file_size_bytes,
            output_path: self.cached_output_path.clone(),
            encoder_label: self.cached_encoder_label.clone(),
            video_width: self.metrics.video_width.load(Ordering::Relaxed),
            video_height: self.metrics.video_height.load(Ordering::Relaxed),
            system_peak: sys_peak,
            mic_peak,
            process_ram_mb: process_ram_mb(),
            process_cpu_pct: self.last_cpu_pct,
            disk_free_gb: free_gb,
            preview_active: self.metrics.preview_active.load(Ordering::Relaxed),
            preview_width: self.metrics.preview_width.load(Ordering::Relaxed),
            preview_height: self.metrics.preview_height.load(Ordering::Relaxed),
            last_error: self.cached_last_error.clone(),
            pending_hotkey: self.hotkeys.take_pending(),
        }
    }

    pub fn shutdown(&mut self) {
        self.hotkeys.stop();
        let _ = self.stop_recording_blocking();
        if let Some(mut pw) = self.preview_worker.take() {
            pw.stop_flag.store(true, Ordering::Release);
            if let Some(j) = pw.join.take() {
                let _ = j.join();
            }
        }
        self.metrics.preview_active.store(false, Ordering::Release);
        if let Ok(mut store) = self.preview_store.lock() {
            store.clear_and_shrink();
        }
        if let Some(mut idle) = self.idle_audio.take() {
            idle.stop();
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn run_idle_preview_thread(
    mode: CaptureMode,
    target_id: i64,
    capture_cursor: bool,
    borderless: bool,
    preview_quality: PreviewQuality,
    resolution: ResolutionPreset,
    color_range: ColorRange,
    gpu_index: i32,
    stop: Arc<AtomicBool>,
    screenshot_req: ScreenshotReq,
    preview_store: Arc<Mutex<PreviewFrameStore>>,
    metrics: Arc<SharedMetrics>,
) {
    unsafe {
        let _ = SetThreadPriority(GetCurrentThread(), THREAD_PRIORITY_ABOVE_NORMAL);
        let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
        let _ = RoInitialize(RO_INIT_MULTITHREADED);
    }

    let _ = (|| -> windows::core::Result<()> {
        let mut d3d = D3dContext::new_for_adapter(gpu_index)?;
        let cap = match WgcCapture::start(&d3d, mode, target_id, capture_cursor, borderless) {
            Ok(c) => c,
            Err(_) if gpu_index >= 0 => {
                d3d = D3dContext::new()?;
                WgcCapture::start(&d3d, mode, target_id, capture_cursor, borderless)?
            }
            Err(e) => return Err(e),
        };
        metrics.preview_active.store(true, Ordering::Release);

        let full_range = color_range == ColorRange::Full;
        let (max_w, max_h) = match preview_quality {
            PreviewQuality::Compressed => (640.0, 360.0),
            PreviewQuality::Sharp => (1280.0, 720.0),
            PreviewQuality::Exact => (1920.0, 1080.0),
        };

        let mut last_seq = 0u64;
        let mut conv: Option<GpuVideoConverter> = None;
        let mut exact_to_nv12: Option<GpuVideoConverter> = None;
        let mut exact_nv12_tex: Option<ID3D11Texture2D> = None;
        let mut exact_to_bgra: Option<GpuVideoConverter> = None;
        let mut cur_out_dims = (0u32, 0u32);
        let mut scaled_tex: Option<ID3D11Texture2D> = None;
        let mut staging_tex: Option<ID3D11Texture2D> = None;
        let mut rgba_buf: Vec<u8> = Vec::new();
        let mut cur_pw = 0u32;
        let mut cur_ph = 0u32;
        let mut last_notify = Instant::now();

        while !stop.load(Ordering::Relaxed) {
            let seq = cap.sequence();
            let has_shot = screenshot_req
                .lock()
                .ok()
                .map(|s| s.is_some())
                .unwrap_or(false);

            if seq != last_seq || has_shot {
                if let Some((src_tex, sw, sh)) = cap.latest_texture() {
                    last_seq = seq;

                    if let Some((shot_path, tx)) =
                        screenshot_req.lock().ok().and_then(|mut s| s.take())
                    {
                        let r = save_bgra_texture_to_png(&d3d, &src_tex, &shot_path)
                            .map_err(|e| e.to_string());
                        let _ = tx.send(r);
                    }

                    let (pw, ph) = compute_preview_size_for(sw, sh, max_w, max_h);
                    if cur_pw != pw || cur_ph != ph || staging_tex.is_none() {
                        cur_pw = pw;
                        cur_ph = ph;
                        drop(conv.take());
                        drop(scaled_tex.take());
                        drop(staging_tex.take());
                        if rgba_buf.capacity() > (pw as usize * ph as usize * 4).saturating_mul(2) {
                            rgba_buf.clear();
                            rgba_buf.shrink_to_fit();
                        }
                        conv = GpuVideoConverter::new(&d3d, sw, sh, pw, ph, false, true).ok();
                        scaled_tex = d3d.create_bgra_texture(pw, ph).ok();
                        staging_tex = d3d
                            .create_staging_texture(pw, ph, DXGI_FORMAT_B8G8R8A8_UNORM)
                            .ok();
                    } else if let Some(ref c) = conv {
                        if !c.matches(sw, sh, pw, ph) {
                            conv = GpuVideoConverter::new(&d3d, sw, sh, pw, ph, false, true).ok();
                        }
                    }

                    let mut converted_ok = false;
                    if preview_quality == PreviewQuality::Exact {
                        let (ow, oh) = compute_output_size(sw, sh, resolution);
                        if cur_out_dims != (ow, oh) || exact_nv12_tex.is_none() {
                            cur_out_dims = (ow, oh);
                            exact_to_nv12 =
                                GpuVideoConverter::new(&d3d, sw, sh, ow, oh, true, full_range).ok();
                            exact_nv12_tex = d3d.create_nv12_texture(ow, oh).ok();
                            exact_to_bgra =
                                GpuVideoConverter::new_nv12_to_bgra(&d3d, ow, oh, pw, ph, full_range)
                                    .ok();
                        } else if let Some(ref c) = exact_to_bgra {
                            if !c.matches(ow, oh, pw, ph) {
                                exact_to_bgra = GpuVideoConverter::new_nv12_to_bgra(
                                    &d3d, ow, oh, pw, ph, full_range,
                                )
                                .ok();
                            }
                        }

                        if let (
                            Some(ref c_nv12),
                            Some(ref nv12),
                            Some(ref c_bgra),
                            Some(ref stex),
                        ) = (&exact_to_nv12, &exact_nv12_tex, &exact_to_bgra, &scaled_tex)
                        {
                            if blt_convert(c_nv12, &src_tex, nv12).is_ok()
                                && blt_convert(c_bgra, nv12, stex).is_ok()
                            {
                                converted_ok = true;
                            }
                        }
                    }

                    if !converted_ok {
                        if let (Some(ref c), Some(ref stex)) = (&conv, &scaled_tex) {
                            converted_ok = blt_convert(c, &src_tex, stex).is_ok();
                        }
                    }

                    if converted_ok {
                        if let (Some(ref stex), Some(ref stage)) = (&scaled_tex, &staging_tex) {
                            if readback_bgra_to_rgba(&d3d, stex, stage, pw, ph, &mut rgba_buf)
                                .is_ok()
                            {
                                metrics.preview_width.store(pw, Ordering::Relaxed);
                                metrics.preview_height.store(ph, Ordering::Relaxed);
                                let notify = preview_store
                                    .lock()
                                    .ok()
                                    .and_then(|mut s| s.update(pw, ph, &rgba_buf));
                                if let Some((cb, ctx)) = notify {
                                    cb(ctx as *mut c_void);
                                }
                                last_notify = Instant::now();
                            }
                        }
                    }
                }
            } else if last_notify.elapsed() >= Duration::from_millis(250) {
                let notify = preview_store
                    .lock()
                    .ok()
                    .and_then(|s| s.notify_target());
                if let Some((cb, ctx)) = notify {
                    cb(ctx as *mut c_void);
                }
                last_notify = Instant::now();
            }
            let sleep_ms = if preview_quality == PreviewQuality::Exact { 33 } else { 42 };
            thread::sleep(Duration::from_millis(sleep_ms));
        }
        Ok(())
    })();

    if !stop.load(Ordering::Acquire) {
        metrics.preview_active.store(false, Ordering::Release);
    }
    if let Some((_, tx)) = screenshot_req.lock().ok().and_then(|mut s| s.take()) {
        let _ = tx.send(Err("Предпросмотр остановлен".to_string()));
    }
    unsafe {
        RoUninitialize();
        CoUninitialize();
    }
}

#[allow(clippy::too_many_arguments)]
fn run_recording_thread(
    cfg: RecordingConfig,
    output_path: PathBuf,
    stop_flag: Arc<AtomicBool>,
    pause_flag: Arc<AtomicBool>,
    screenshot_req: ScreenshotReq,
    replay_req: ReplayReq,
    audio_volumes: Arc<Mutex<(f32, f32)>>,
    metrics: Arc<SharedMetrics>,
    preview_store: Arc<Mutex<PreviewFrameStore>>,
    preview_enabled: Arc<AtomicBool>,
    window_visible: Arc<AtomicBool>,
) {
    unsafe {
        let _ = SetThreadPriority(GetCurrentThread(), THREAD_PRIORITY_ABOVE_NORMAL);
        let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
        let _ = RoInitialize(RO_INIT_MULTITHREADED);
    }

    let result = if cfg.mode == CaptureMode::AudioOnly {
        run_audio_only_recording(&cfg, &output_path, &stop_flag, &pause_flag, &audio_volumes, &metrics)
    } else {
        run_video_recording(
            &cfg,
            &output_path,
            &stop_flag,
            &pause_flag,
            &screenshot_req,
            &replay_req,
            &audio_volumes,
            &metrics,
            &preview_store,
            &preview_enabled,
            &window_visible,
        )
    };

    if let Err(err) = result {
        metrics.set_error(err);
    } else {
        if let Ok(meta) = std::fs::metadata(&output_path) {
            metrics.file_size_bytes.store(meta.len(), Ordering::Release);
        }
        if metrics.get_state() != RecorderState::Error {
            metrics.set_state(RecorderState::Idle);
        }
    }

    unsafe {
        RoUninitialize();
        CoUninitialize();
    }
}

fn run_audio_only_recording(
    cfg: &RecordingConfig,
    output_path: &PathBuf,
    stop_flag: &Arc<AtomicBool>,
    pause_flag: &Arc<AtomicBool>,
    audio_volumes: &Arc<Mutex<(f32, f32)>>,
    metrics: &Arc<SharedMetrics>,
) -> Result<(), String> {
    let sys_on = cfg.record_system_audio || !cfg.record_mic;
    let mic_on = cfg.record_mic;

    let mut audio = AudioEngine::start(
        sys_on,
        mic_on,
        cfg.system_audio_device_id.clone(),
        cfg.mic_device_id.clone(),
        cfg.system_volume,
        cfg.mic_volume,
    );
    audio.set_mic_noise_suppression(cfg.mic_noise_suppression);
    audio.set_recording(true);

    let mut m4a_enc = None;
    let mut wav_enc = None;
    match cfg.audio_only_format {
        AudioOnlyFormat::M4a => {
            let enc = Mp4Encoder::create_audio_only_m4a(output_path, cfg.audio_bitrate_kbps)
                .map_err(|e| format!("Ошибка инициализации AAC: {}", e))?;
            metrics.set_encoder_label(enc.encoder_label.clone());
            m4a_enc = Some(enc);
        }
        AudioOnlyFormat::Wav => {
            let wav = WavWriter::create(output_path)
                .map_err(|e| format!("Ошибка создания WAV: {}", e))?;
            metrics.set_encoder_label("PCM WAV 48kHz 16-bit".to_string());
            wav_enc = Some(wav);
        }
    }

    metrics.video_width.store(0, Ordering::Release);
    metrics.video_height.store(0, Ordering::Release);
    metrics.set_state(RecorderState::Recording);

    let timer = HighResTimer::new();
    let mut clock = RecordingClock::new();
    let mut chunk = [0i16; CHUNK_SAMPLES_20MS];
    let mut chunk_idx: u64 = 0;
    let chunk_dur_hns: i64 = 200_000;

    while !stop_flag.load(Ordering::Relaxed) {
        if let Ok(vols) = audio_volumes.lock() {
            audio.set_volumes(vols.0, vols.1);
        }
        let (sp, mp) = audio.peaks();
        metrics.system_peak_bits.store(sp.to_bits(), Ordering::Relaxed);
        metrics.mic_peak_bits.store(mp.to_bits(), Ordering::Relaxed);

        let paused = pause_flag.load(Ordering::Acquire);
        clock.set_paused(paused);
        if paused {
            audio.drain_rings();
            timer.sleep_hns(200_000);
            continue;
        }

        let target_hns = (chunk_idx as i64) * chunk_dur_hns;
        let now_hns = clock.elapsed_hns();
        if now_hns < target_hns {
            timer.sleep_hns((target_hns - now_hns).min(250_000));
            continue;
        }

        audio.mix_chunk_20ms(&mut chunk);
        if let Some(ref mut enc) = m4a_enc {
            let _ = enc.write_pcm_audio(&chunk, target_hns, chunk_dur_hns);
        }
        if let Some(ref mut wav) = wav_enc {
            let _ = wav.write_samples(&chunk);
        }

        chunk_idx += 1;
        metrics
            .elapsed_ms
            .store(clock.elapsed().as_millis() as u64, Ordering::Relaxed);
    }

    audio.set_recording(false);
    audio.stop();
    if let Some(ref mut enc) = m4a_enc {
        enc.finalize()
            .map_err(|e| format!("Ошибка финализации M4A: {}", e))?;
    }
    if let Some(ref mut wav) = wav_enc {
        wav.finalize()
            .map_err(|e| format!("Ошибка финализации WAV: {}", e))?;
    }
    Ok(())
}

#[allow(clippy::too_many_arguments)]
fn run_video_recording(
    cfg: &RecordingConfig,
    output_path: &PathBuf,
    stop_flag: &Arc<AtomicBool>,
    pause_flag: &Arc<AtomicBool>,
    screenshot_req: &ScreenshotReq,
    replay_req: &ReplayReq,
    audio_volumes: &Arc<Mutex<(f32, f32)>>,
    metrics: &Arc<SharedMetrics>,
    preview_store: &Arc<Mutex<PreviewFrameStore>>,
    preview_enabled: &Arc<AtomicBool>,
    window_visible: &Arc<AtomicBool>,
) -> Result<(), String> {
    let mut d3d = D3dContext::new_for_adapter(cfg.gpu_index)
        .map_err(|e| format!("Ошибка Direct3D 11: {}", e))?;
    let capture = match WgcCapture::start(
        &d3d,
        cfg.mode,
        cfg.target_id,
        cfg.capture_cursor,
        cfg.borderless_capture,
    ) {
        Ok(c) => c,
        Err(e) if cfg.gpu_index >= 0 => {
            d3d = D3dContext::new().map_err(|e2| format!("Ошибка Direct3D 11: {}", e2))?;
            WgcCapture::start(
                &d3d,
                cfg.mode,
                cfg.target_id,
                cfg.capture_cursor,
                cfg.borderless_capture,
            )
            .map_err(|_| format!("Ошибка захвата WGC: {}", e))?
        }
        Err(e) => return Err(format!("Ошибка захвата WGC: {}", e)),
    };

    let wait_deadline = Instant::now() + Duration::from_secs(2);
    while capture.sequence() == 0 && !stop_flag.load(Ordering::Relaxed) && Instant::now() < wait_deadline {
        thread::sleep(Duration::from_millis(5));
    }
    if stop_flag.load(Ordering::Relaxed) {
        return Ok(());
    }

    let (init_sw, init_sh) = capture
        .latest_texture()
        .map(|(_, w, h)| (w, h))
        .unwrap_or_else(|| capture.initial_size());
    let (out_w, out_h) = compute_output_size(init_sw, init_sh, cfg.resolution);
    let fps = cfg.fps.clamp(15, 240);
    let _mmcss = crate::audio::MmcssGuard::register_capture();
    unsafe {
        let _ = windows::Win32::System::Threading::SetThreadPriority(
            windows::Win32::System::Threading::GetCurrentThread(),
            windows::Win32::System::Threading::THREAD_PRIORITY_ABOVE_NORMAL,
        );
    }
    let has_any_audio = cfg.record_system_audio || cfg.record_mic;
    let separate_tracks = cfg.separate_audio_tracks && cfg.record_system_audio && cfg.record_mic;
    let use_mft = (cfg.experimental_micro_fmp4 || cfg.replay_mode)
        && cfg.codec != crate::types::VideoCodec::Av1;
    if use_mft {
        let created = if cfg.replay_mode {
            crate::mft_encoder::MftMicroFmp4Encoder::create_replay(
                cfg.replay_buffer_sec.clamp(15, 300),
                &d3d,
                out_w,
                out_h,
                fps,
                cfg.bitrate_kbps,
                cfg.codec,
                cfg.color_range,
                cfg.rate_control,
                cfg.quality,
                cfg.keyframe_interval_sec,
                cfg.encoder_preset,
                cfg.audio_bitrate_kbps,
                separate_tracks,
            )
        } else {
            crate::mft_encoder::MftMicroFmp4Encoder::create(
                output_path,
                &d3d,
                out_w,
                out_h,
                fps,
                cfg.bitrate_kbps,
                cfg.codec,
                cfg.color_range,
                cfg.rate_control,
                cfg.quality,
                cfg.keyframe_interval_sec,
                cfg.encoder_preset,
                cfg.audio_bitrate_kbps,
                separate_tracks,
            )
        };
        if let Ok(mut mft_enc) = created {
            metrics.video_width.store(out_w, Ordering::Release);
            metrics.video_height.store(out_h, Ordering::Release);
            metrics.set_encoder_label(mft_enc.encoder_label.clone());

            let mft_audio = if has_any_audio {
                let eng = AudioEngine::start(
                    cfg.record_system_audio,
                    cfg.record_mic,
                    cfg.system_audio_device_id.clone(),
                    cfg.mic_device_id.clone(),
                    cfg.system_volume,
                    cfg.mic_volume,
                );
                eng.set_mic_noise_suppression(cfg.mic_noise_suppression);
                eng.set_recording(true);
                Some(eng)
            } else {
                None
            };

            metrics.set_state(RecorderState::Recording);
            let mut mft_conv: Option<GpuVideoConverter> = None;
            let timer = HighResTimer::new();
            let mut clock = RecordingClock::new();
            let mut frame_idx: u64 = 0;
            let mut audio_chunk_idx: u64 = 0;
            let audio_dur_hns: i64 = 200_000;
            let mut audio_pcm = [0i16; CHUNK_SAMPLES_20MS];
            let mut mic_pcm = [0i16; CHUNK_SAMPLES_20MS];
            let mut last_seq: u64 = 0;
            let mut last_submit_hns: i64 = -1_000_000;
            let heartbeat_hns: i64 = 2_500_000;
            let mut fps_win_start = Instant::now();
            let mut fps_win_frames: u64 = 0;
            let mut window_closed_err: Option<String> = None;

            while !stop_flag.load(Ordering::Relaxed) {
                if capture.is_closed() {
                    window_closed_err = Some("Записываемое окно было закрыто".to_string());
                    break;
                }
                if let Some(ref eng) = mft_audio {
                    if let Ok(vols) = audio_volumes.lock() {
                        eng.set_volumes(vols.0, vols.1);
                    }
                    let (sp, mp) = eng.peaks();
                    metrics.system_peak_bits.store(sp.to_bits(), Ordering::Relaxed);
                    metrics.mic_peak_bits.store(mp.to_bits(), Ordering::Relaxed);
                }
                let paused = pause_flag.load(Ordering::Acquire);
                clock.set_paused(paused);
                if paused {
                    if let Some((shot_path, tx)) = screenshot_req.lock().ok().and_then(|mut s| s.take()) {
                        let r = if let Some((src_tex, _, _)) = capture.latest_texture() {
                            save_bgra_texture_to_png(&d3d, &src_tex, &shot_path).map_err(|e| e.to_string())
                        } else {
                            Err("Нет доступного кадра для скриншота".to_string())
                        };
                        let _ = tx.send(r);
                    }
                    if let Some(ref eng) = mft_audio {
                        eng.drain_rings();
                    }
                    timer.sleep_hns(150_000);
                    continue;
                }
                mft_enc.poll_events();
                if let Some((shot_path, tx)) = replay_req.lock().ok().and_then(|mut s| s.take()) {
                    let r = mft_enc.save_replay_to(&shot_path).map_err(|e| e.to_string());
                    let _ = tx.send(r);
                }
                let now_hns = clock.elapsed_hns();

                let mut caught_up = 0usize;
                while ((audio_chunk_idx as i64) * audio_dur_hns) <= now_hns && caught_up < 8 {
                    let pts = (audio_chunk_idx as i64) * audio_dur_hns;
                    if let Some(ref eng) = mft_audio {
                        if separate_tracks {
                            eng.mix_split_20ms(&mut audio_pcm, &mut mic_pcm);
                            mft_enc.push_pcm_split_20ms(&audio_pcm, &mic_pcm, pts);
                        } else {
                            eng.mix_chunk_20ms(&mut audio_pcm);
                            mft_enc.push_pcm_20ms(&audio_pcm, pts);
                        }
                    } else {
                        audio_pcm.fill(0);
                        mft_enc.push_pcm_20ms(&audio_pcm, pts);
                    }
                    audio_chunk_idx += 1;
                    caught_up += 1;
                }

                let target_hns = ((frame_idx as i128) * 10_000_000 / (fps as i128)) as i64;
                let next_hns = (((frame_idx + 1) as i128) * 10_000_000 / (fps as i128)) as i64;
                let exact_dur = (next_hns - target_hns).max(1);
                let frame_dur_hns: i64 = 10_000_000 / (fps as i64);
                if now_hns < target_hns {
                    let rem = target_hns - now_hns;
                    if rem > 150_000 {
                        timer.sleep_hns(150_000);
                        continue;
                    }
                    if rem > 5_000 {
                        timer.sleep_hns(rem - 5_000);
                    }
                    while clock.elapsed_hns() < target_hns && !stop_flag.load(Ordering::Relaxed) {
                        std::hint::spin_loop();
                    }
                    if stop_flag.load(Ordering::Relaxed) || pause_flag.load(Ordering::Acquire) {
                        continue;
                    }
                } else if now_hns - target_hns > frame_dur_hns * 6 {
                    let expected_idx = ((now_hns as i128) * (fps as i128) / 10_000_000) as u64;
                    let skipped = expected_idx.saturating_sub(frame_idx);
                    if skipped > 0 {
                        // продлеваем длительность, чтобы видео не уходило короче аудио при лаге
                        mft_enc.extend_frames_duration(skipped);
                        metrics.dropped_frames.fetch_add(skipped, Ordering::Relaxed);
                        frame_idx = expected_idx;
                    }
                }
                let cur_seq = capture.sequence();
                if let Some((src_tex, sw, sh)) = capture.latest_texture() {
                    if let Some((shot_path, tx)) = screenshot_req.lock().ok().and_then(|mut s| s.take()) {
                        let r = save_bgra_texture_to_png(&d3d, &src_tex, &shot_path)
                            .map_err(|e| e.to_string());
                        let _ = tx.send(r);
                    }
                    let is_static = last_submit_hns >= 0
                        && cur_seq == last_seq
                        && (target_hns - last_submit_hns) < heartbeat_hns;
                    if is_static {
                        // Bounded-VFR: спим VCN на статике, растим длительность последнего сэмпла
                        mft_enc.extend_frames_duration(1);
                        metrics.encoded_frames.fetch_add(1, Ordering::Relaxed);
                        fps_win_frames += 1;
                    } else {
                        let full_range = cfg.color_range == ColorRange::Full;
                        let need_conv = mft_conv
                            .as_ref()
                            .map(|c| !c.matches(sw, sh, out_w, out_h))
                            .unwrap_or(true);
                        if need_conv {
                            mft_conv = GpuVideoConverter::new_with_fps(
                                &d3d, sw, sh, out_w, out_h, true, full_range, fps,
                            )
                            .ok();
                        }
                        let mut slot_opt = mft_enc.acquire_slot();
                        if slot_opt.is_none() {
                            // ждём до 1 мс освобождения слота вместо мгновенного дропа
                            for _ in 0..5 {
                                timer.sleep_hns(2_000);
                                slot_opt = mft_enc.acquire_slot();
                                if slot_opt.is_some() {
                                    break;
                                }
                            }
                        }
                        if let (Some(ref conv), Some((slot, nv12_tex))) = (&mft_conv, slot_opt) {
                            if blt_convert(conv, &src_tex, &nv12_tex).is_ok()
                                && mft_enc.submit_slot(slot, target_hns, exact_dur).is_ok()
                            {
                                last_seq = cur_seq;
                                last_submit_hns = target_hns;
                                metrics.encoded_frames.fetch_add(1, Ordering::Relaxed);
                                fps_win_frames += 1;
                            } else {
                                mft_enc.extend_frames_duration(1);
                                metrics.dropped_frames.fetch_add(1, Ordering::Relaxed);
                            }
                        } else {
                            mft_enc.extend_frames_duration(1);
                            metrics.dropped_frames.fetch_add(1, Ordering::Relaxed);
                        }
                    }
                }
                frame_idx += 1;
                metrics.elapsed_ms.store(clock.elapsed().as_millis() as u64, Ordering::Relaxed);
                let win_s = fps_win_start.elapsed().as_secs_f32();
                if win_s >= 0.5 {
                    metrics.current_fps_bits.store((fps_win_frames as f32 / win_s).to_bits(), Ordering::Relaxed);
                    fps_win_start = Instant::now();
                    fps_win_frames = 0;
                }
            }
            if let Some((_, tx)) = screenshot_req.lock().ok().and_then(|mut s| s.take()) {
                let _ = tx.send(Err("Запись завершена".to_string()));
            }
            if let Some((_, tx)) = replay_req.lock().ok().and_then(|mut s| s.take()) {
                let _ = tx.send(Err("Запись завершена".to_string()));
            }
            if let Some(mut eng) = mft_audio {
                eng.set_recording(false);
                eng.stop();
            }
            mft_enc
                .finalize()
                .map_err(|e| format!("Ошибка финализации fMP4: {}", e))?;
            if let Some(err) = window_closed_err {
                return Err(err);
            }
            return Ok(());
        }
    }
    // без AAC тг и дискорд кидают видео как гифку
    let with_audio = true;

    let mut encoder = Mp4Encoder::create_video_mp4(
        output_path,
        &d3d,
        out_w,
        out_h,
        fps,
        cfg.bitrate_kbps,
        cfg.codec,
        cfg.hardware_encoder,
        cfg.color_range,
        cfg.rate_control,
        cfg.quality,
        cfg.keyframe_interval_sec,
        cfg.encoder_preset,
        with_audio,
        cfg.audio_bitrate_kbps,
    )
    .map_err(|e| format!("Ошибка Media Foundation энкодера: {}", e))?;

    metrics.video_width.store(out_w, Ordering::Release);
    metrics.video_height.store(out_h, Ordering::Release);
    metrics.set_encoder_label(encoder.encoder_label.clone());

    let cpu_scaled_tex = if encoder.input_path == VideoInputPath::CpuRgb32 {
        Some(
            d3d.create_bgra_texture(out_w, out_h)
                .map_err(|e| e.to_string())?,
        )
    } else {
        None
    };
    let cpu_staging_tex = if encoder.input_path == VideoInputPath::CpuRgb32 {
        Some(
            d3d.create_staging_texture(out_w, out_h, DXGI_FORMAT_B8G8R8A8_UNORM)
                .map_err(|e| e.to_string())?,
        )
    } else {
        None
    };
    let mut cpu_bgra_buf: Vec<u8> = Vec::new();
    let mut enc_conv: Option<GpuVideoConverter> = None;

    let mut prev_conv: Option<GpuVideoConverter> = None;
    let mut prev_scaled: Option<ID3D11Texture2D> = None;
    let mut prev_stages: [Option<ID3D11Texture2D>; 2] = [None, None];
    let mut prev_stage_idx: usize = 0;
    let mut prev_stage_primed: bool = false;
    let mut prev_rgba: Vec<u8> = Vec::new();
    let mut prev_dims = (0u32, 0u32);
    let mut last_preview_time = Instant::now();

    let audio_engine = if has_any_audio {
        let eng = AudioEngine::start(
            cfg.record_system_audio,
            cfg.record_mic,
            cfg.system_audio_device_id.clone(),
            cfg.mic_device_id.clone(),
            cfg.system_volume,
            cfg.mic_volume,
        );
        eng.set_mic_noise_suppression(cfg.mic_noise_suppression);
        eng.set_recording(true);
        Some(eng)
    } else {
        None
    };

    metrics.set_state(RecorderState::Recording);

    let timer = HighResTimer::new();
    let mut clock = RecordingClock::new();
    let frame_dur_hns: i64 = 10_000_000 / (fps as i64);
    let audio_dur_hns: i64 = 200_000;
    let mut frame_idx: u64 = 0;
    let mut audio_chunk_idx: u64 = 0;
    let mut audio_pcm = [0i16; CHUNK_SAMPLES_20MS];
    let mut fps_window_start = Instant::now();
    let mut fps_window_frames: u64 = 0;
    let mut last_window_drops: u64 = 0;
    let mut recent_drop = false;
    let mut last_encoded_seq: u64 = 0;
    let mut has_encoded_frame = false;
    let mut last_nv12_slot: Option<usize> = None;

    let mut window_closed_err: Option<String> = None;
    while !stop_flag.load(Ordering::Relaxed) {
        if capture.is_closed() {
            window_closed_err = Some("Записываемое окно было закрыто".to_string());
            break;
        }
        if let Some(ref eng) = audio_engine {
            if let Ok(vols) = audio_volumes.lock() {
                eng.set_volumes(vols.0, vols.1);
            }
            let (sp, mp) = eng.peaks();
            metrics.system_peak_bits.store(sp.to_bits(), Ordering::Relaxed);
            metrics.mic_peak_bits.store(mp.to_bits(), Ordering::Relaxed);
        }

        let paused = pause_flag.load(Ordering::Acquire);
        clock.set_paused(paused);
        if paused {
            if let Some((shot_path, tx)) = screenshot_req.lock().ok().and_then(|mut s| s.take()) {
                let r = if let Some((src_tex, _, _)) = capture.latest_texture() {
                    save_bgra_texture_to_png(&d3d, &src_tex, &shot_path).map_err(|e| e.to_string())
                } else {
                    Err("Нет доступного кадра для скриншота".to_string())
                };
                let _ = tx.send(r);
            }
            if let Some(ref eng) = audio_engine {
                eng.drain_rings();
            }
            timer.sleep_hns(150_000);
            continue;
        }

        let mut now_hns = clock.elapsed_hns();

        let mut audio_caught_up = 0usize;
        while ((audio_chunk_idx as i64) * audio_dur_hns) <= now_hns && audio_caught_up < 8 {
            let pts = (audio_chunk_idx as i64) * audio_dur_hns;
            if let Some(ref eng) = audio_engine {
                eng.mix_chunk_20ms(&mut audio_pcm);
            }
            let _ = encoder.write_pcm_audio(&audio_pcm, pts, audio_dur_hns);
            audio_chunk_idx += 1;
            audio_caught_up += 1;
        }

        let target_video_hns = ((frame_idx as i128) * 10_000_000 / (fps as i128)) as i64;
        let next_video_hns = (((frame_idx + 1) as i128) * 10_000_000 / (fps as i128)) as i64;
        let exact_dur_hns = (next_video_hns - target_video_hns).max(1);
        if now_hns < target_video_hns {
            let remaining_hns = target_video_hns - now_hns;
            if remaining_hns > 200_000 {
                timer.sleep_hns(200_000);
                continue;
            }
            if remaining_hns > 5_000 {
                timer.sleep_hns(remaining_hns - 5_000);
            }
            while clock.elapsed_hns() < target_video_hns && !stop_flag.load(Ordering::Relaxed) {
                std::hint::spin_loop();
            }
            if stop_flag.load(Ordering::Relaxed) || pause_flag.load(Ordering::Acquire) {
                continue;
            }
            now_hns = clock.elapsed_hns();
            while ((audio_chunk_idx as i64) * audio_dur_hns) <= now_hns && audio_caught_up < 8 {
                let pts = (audio_chunk_idx as i64) * audio_dur_hns;
                if let Some(ref eng) = audio_engine {
                    eng.mix_chunk_20ms(&mut audio_pcm);
                }
                let _ = encoder.write_pcm_audio(&audio_pcm, pts, audio_dur_hns);
                audio_chunk_idx += 1;
                audio_caught_up += 1;
            }
        }

        // догоняем рассинхрон (6 кадров, гасим микролаги DWM)
        if now_hns - target_video_hns > frame_dur_hns * 6 {
            let expected_idx = ((now_hns as i128) * (fps as i128) / 10_000_000) as u64;
            let skipped = expected_idx.saturating_sub(frame_idx);
            if skipped > 0 {
                metrics.dropped_frames.fetch_add(skipped, Ordering::Relaxed);
                frame_idx = expected_idx;
            }
        }

        let pts_hns = ((frame_idx as i128) * 10_000_000 / (fps as i128)) as i64;
        let cur_seq = capture.sequence();
        if let Some((src_tex, sw, sh)) = capture.latest_texture() {
            if let Some((shot_path, tx)) = screenshot_req.lock().ok().and_then(|mut s| s.take()) {
                let r = save_bgra_texture_to_png(&d3d, &src_tex, &shot_path)
                    .map_err(|e| e.to_string());
                let _ = tx.send(r);
            }

            let static_repeat = has_encoded_frame && cur_seq == last_encoded_seq;
            let write_ok = if static_repeat {
                match encoder.input_path {
                    VideoInputPath::GpuNv12 => {
                        if let Some(prev_slot) = last_nv12_slot {
                            if let Some(used_slot) =
                                encoder.repeat_gpu_nv12_slot(prev_slot, &d3d, pts_hns, exact_dur_hns)
                            {
                                last_nv12_slot = Some(used_slot);
                                true
                            } else {
                                false
                            }
                        } else {
                            false
                        }
                    }
                    VideoInputPath::CpuRgb32 => !cpu_bgra_buf.is_empty()
                        && encoder
                            .write_cpu_rgb32_frame(&cpu_bgra_buf, pts_hns, exact_dur_hns)
                            .is_ok(),
                }
            } else {
                let enc_is_nv12 = encoder.input_path == VideoInputPath::GpuNv12;
                let full_range = cfg.color_range == ColorRange::Full;
                let need_conv = enc_conv
                    .as_ref()
                    .map(|c| !c.matches(sw, sh, out_w, out_h))
                    .unwrap_or(true);
                if need_conv {
                    enc_conv = GpuVideoConverter::new_with_fps(
                        &d3d,
                        sw,
                        sh,
                        out_w,
                        out_h,
                        enc_is_nv12,
                        full_range,
                        fps,
                    )
                    .ok();
                }

                match encoder.input_path {
                    VideoInputPath::GpuNv12 => {
                        if let (Some(ref conv), Some((slot, nv12_tex))) =
                            (&enc_conv, encoder.acquire_nv12_slot(&d3d))
                        {
                            if blt_convert(conv, &src_tex, &nv12_tex).is_ok()
                                && encoder
                                    .write_gpu_nv12_slot(slot, pts_hns, exact_dur_hns)
                                    .is_ok()
                            {
                                last_nv12_slot = Some(slot);
                                last_encoded_seq = cur_seq;
                                has_encoded_frame = true;
                                true
                            } else {
                                false
                            }
                        } else {
                            false
                        }
                    }
                    VideoInputPath::CpuRgb32 => {
                        if let (Some(ref conv), Some(ref stex), Some(ref stage)) =
                            (&enc_conv, &cpu_scaled_tex, &cpu_staging_tex)
                        {
                            if blt_convert(conv, &src_tex, stex).is_ok()
                                && readback_bgra_tight(
                                    &d3d,
                                    stex,
                                    stage,
                                    out_w,
                                    out_h,
                                    &mut cpu_bgra_buf,
                                )
                                .is_ok()
                                && encoder
                                    .write_cpu_rgb32_frame(&cpu_bgra_buf, pts_hns, exact_dur_hns)
                                    .is_ok()
                            {
                                last_encoded_seq = cur_seq;
                                has_encoded_frame = true;
                                true
                            } else {
                                false
                            }
                        } else {
                            false
                        }
                    }
                }
            };

            if write_ok {
                metrics.encoded_frames.fetch_add(1, Ordering::Relaxed);
                fps_window_frames += 1;
            } else {
                metrics.dropped_frames.fetch_add(1, Ordering::Relaxed);
            }

            let want_live_preview = preview_enabled.load(Ordering::Relaxed)
                && window_visible.load(Ordering::Relaxed)
                && !cfg.eco_preview_during_record;
            metrics
                .preview_active
                .store(want_live_preview, Ordering::Relaxed);

            let behind = clock.elapsed_hns() - target_video_hns > frame_dur_hns;
            let preview_interval = if behind || recent_drop {
                Duration::from_millis(750)
            } else {
                Duration::from_millis(200)
            };

            if !want_live_preview {
                if prev_stages[0].is_some()
                    || prev_stages[1].is_some()
                    || prev_conv.is_some()
                    || prev_rgba.capacity() > 0
                {
                    drop(prev_conv.take());
                    drop(prev_scaled.take());
                    drop(prev_stages[0].take());
                    drop(prev_stages[1].take());
                    prev_stage_idx = 0;
                    prev_stage_primed = false;
                    prev_dims = (0, 0);
                    prev_rgba.clear();
                    prev_rgba.shrink_to_fit();
                    if let Ok(mut store) = preview_store.lock() {
                        store.clear_and_shrink();
                    }
                }
            } else if last_preview_time.elapsed() >= preview_interval {
                last_preview_time = Instant::now();
                let (pw, ph) = compute_preview_size(sw, sh);
                if prev_dims != (pw, ph) || prev_stages[0].is_none() || prev_stages[1].is_none() {
                    prev_dims = (pw, ph);
                    drop(prev_conv.take());
                    drop(prev_scaled.take());
                    drop(prev_stages[0].take());
                    drop(prev_stages[1].take());
                    prev_stage_idx = 0;
                    prev_stage_primed = false;
                    if prev_rgba.capacity() > (pw as usize * ph as usize * 4).saturating_mul(2) {
                        prev_rgba.clear();
                        prev_rgba.shrink_to_fit();
                    }
                    prev_conv = GpuVideoConverter::new(&d3d, sw, sh, pw, ph, false, true).ok();
                    prev_scaled = d3d.create_bgra_texture(pw, ph).ok();
                    prev_stages[0] = d3d
                        .create_staging_texture(pw, ph, DXGI_FORMAT_B8G8R8A8_UNORM)
                        .ok();
                    prev_stages[1] = d3d
                        .create_staging_texture(pw, ph, DXGI_FORMAT_B8G8R8A8_UNORM)
                        .ok();
                } else if let Some(ref c) = prev_conv {
                    if !c.matches(sw, sh, pw, ph) {
                        prev_conv = GpuVideoConverter::new(&d3d, sw, sh, pw, ph, false, true).ok();
                    }
                }
                if let (Some(ref c), Some(ref stex), Some(ref cur_stage), Some(ref prev_stage)) = (
                    &prev_conv,
                    &prev_scaled,
                    &prev_stages[prev_stage_idx],
                    &prev_stages[1 - prev_stage_idx],
                ) {
                    if blt_convert(c, &src_tex, stex).is_ok() {
                        copy_to_staging(&d3d, stex, cur_stage);
                        if !prev_stage_primed {
                            prev_stage_primed = true;
                            prev_stage_idx = 1 - prev_stage_idx;
                        } else if try_readback_staging_to_rgba(
                            &d3d,
                            prev_stage,
                            pw,
                            ph,
                            &mut prev_rgba,
                        ) {
                            metrics.preview_width.store(pw, Ordering::Relaxed);
                            metrics.preview_height.store(ph, Ordering::Relaxed);
                            let notify = preview_store
                                .lock()
                                .ok()
                                .and_then(|mut s| s.update(pw, ph, &prev_rgba));
                            if let Some((cb, ctx)) = notify {
                                cb(ctx as *mut c_void);
                            }
                            prev_stage_idx = 1 - prev_stage_idx;
                        }
                    }
                }
            }
        }

        frame_idx += 1;
        metrics
            .elapsed_ms
            .store(clock.elapsed().as_millis() as u64, Ordering::Relaxed);

        let win_secs = fps_window_start.elapsed().as_secs_f32();
        if win_secs >= 0.5 {
            let measured = fps_window_frames as f32 / win_secs;
            metrics
                .current_fps_bits
                .store(measured.to_bits(), Ordering::Relaxed);
            let cur_drops = metrics.dropped_frames.load(Ordering::Relaxed);
            recent_drop = cur_drops > last_window_drops;
            last_window_drops = cur_drops;
            fps_window_start = Instant::now();
            fps_window_frames = 0;
        }
    }

    if let Some((_, tx)) = screenshot_req.lock().ok().and_then(|mut s| s.take()) {
        let _ = tx.send(Err("Запись завершена".to_string()));
    }

    if let Some(mut eng) = audio_engine {
        eng.set_recording(false);
        eng.stop();
    }

    encoder
        .finalize()
        .map_err(|e| format!("Ошибка финализации MP4: {}", e))?;

    if let Some(err) = window_closed_err {
        return Err(err);
    }

    Ok(())
}
