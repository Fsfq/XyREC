use std::collections::VecDeque;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::{Arc, Mutex};
use std::thread::{self, JoinHandle};
use std::time::Duration;

use windows::core::PCWSTR;
use windows::Win32::Media::Audio::{
    eCapture, eConsole, eRender, EDataFlow, IAudioCaptureClient, IAudioClient, IMMDevice,
    IMMDeviceEnumerator, MMDeviceEnumerator, AUDCLNT_BUFFERFLAGS_SILENT,
    AUDCLNT_E_DEVICE_INVALIDATED, AUDCLNT_E_RESOURCES_INVALIDATED, AUDCLNT_SHAREMODE_SHARED,
    AUDCLNT_STREAMFLAGS_AUTOCONVERTPCM, AUDCLNT_STREAMFLAGS_LOOPBACK,
    AUDCLNT_STREAMFLAGS_SRC_DEFAULT_QUALITY, WAVEFORMATEX, WAVE_FORMAT_PCM,
};
use windows::Win32::System::Com::{
    CoCreateInstance, CoInitializeEx, CoUninitialize, CLSCTX_ALL, COINIT_MULTITHREADED,
};

pub const AUDIO_SAMPLE_RATE: u32 = 48_000;
pub const AUDIO_CHANNELS: u16 = 2;
pub const AUDIO_BITS: u16 = 16;
pub const CHUNK_FRAMES_20MS: usize = 960;
pub const CHUNK_SAMPLES_20MS: usize = CHUNK_FRAMES_20MS * 2;
const MAX_RING_SAMPLES: usize = (AUDIO_SAMPLE_RATE as usize * 2) * 100 / 1000;

struct SharedAudioTrack {
    ring: Mutex<VecDeque<i16>>,
    peak_bits: AtomicU32,
    volume_bits: AtomicU32,
    enabled: AtomicBool,
    recording: AtomicBool,
}

impl SharedAudioTrack {
    fn new(enabled: bool, volume: f32) -> Self {
        Self {
            ring: Mutex::new(VecDeque::new()),
            peak_bits: AtomicU32::new(0.0f32.to_bits()),
            volume_bits: AtomicU32::new(volume.to_bits()),
            enabled: AtomicBool::new(enabled),
            recording: AtomicBool::new(false),
        }
    }

    fn peak(&self) -> f32 {
        f32::from_bits(self.peak_bits.load(Ordering::Relaxed))
    }

    fn set_peak(&self, v: f32) {
        self.peak_bits.store(v.clamp(0.0, 1.0).to_bits(), Ordering::Relaxed);
    }

    fn volume(&self) -> f32 {
        f32::from_bits(self.volume_bits.load(Ordering::Relaxed))
    }

    fn set_volume(&self, v: f32) {
        self.volume_bits.store(v.clamp(0.0, 2.0).to_bits(), Ordering::Relaxed);
    }

    fn clear_ring(&self) {
        if let Ok(mut q) = self.ring.lock() {
            q.clear();
        }
    }

    fn shrink_ring(&self) {
        if let Ok(mut q) = self.ring.lock() {
            q.clear();
            q.shrink_to_fit();
        }
    }

    fn reserve_ring(&self) {
        if let Ok(mut q) = self.ring.lock() {
            q.clear();
            let need = MAX_RING_SAMPLES.saturating_sub(q.capacity());
            if need > 0 {
                q.reserve(need);
            }
        }
    }
}

pub struct AudioEngine {
    stop_flag: Arc<AtomicBool>,
    system: Arc<SharedAudioTrack>,
    mic: Arc<SharedAudioTrack>,
    mic_ns: Arc<AtomicBool>,
    ns_state: Arc<std::sync::Mutex<MicNsState>>,
    threads: Vec<JoinHandle<()>>,
}

struct MicNsState {
    hp_prev_in: [f32; 2],
    hp_prev_out: [f32; 2],
    noise_floor: f32,
    gain: f32,
    hangover_chunks: u8,
}

impl Default for MicNsState {
    fn default() -> Self {
        Self {
            hp_prev_in: [0.0; 2],
            hp_prev_out: [0.0; 2],
            noise_floor: 0.004,
            gain: 1.0,
            hangover_chunks: 0,
        }
    }
}

impl AudioEngine {
    pub fn start(
        system_enabled: bool,
        mic_enabled: bool,
        system_device_id: String,
        mic_device_id: String,
        system_volume: f32,
        mic_volume: f32,
    ) -> Self {
        let stop_flag = Arc::new(AtomicBool::new(false));
        let system = Arc::new(SharedAudioTrack::new(system_enabled, system_volume));
        let mic = Arc::new(SharedAudioTrack::new(mic_enabled, mic_volume));
        let mut threads = Vec::new();

        let ns_state = Arc::new(std::sync::Mutex::new(MicNsState::default()));

        if system_enabled {
            let sf = Arc::clone(&stop_flag);
            let tr = Arc::clone(&system);
            threads.push(thread::spawn(move || {
                capture_wasapi_loop(eRender, true, system_device_id, sf, tr, None);
            }));
        }

        if mic_enabled {
            let sf = Arc::clone(&stop_flag);
            let tr = Arc::clone(&mic);
            let ns_st = Arc::clone(&ns_state);
            threads.push(thread::spawn(move || {
                capture_wasapi_loop(eCapture, false, mic_device_id, sf, tr, Some(ns_st));
            }));
        }

        Self {
            stop_flag,
            system,
            mic,
            mic_ns: Arc::new(AtomicBool::new(true)),
            ns_state,
            threads,
        }
    }

    pub fn set_recording(&self, active: bool) {
        self.system.recording.store(active, Ordering::Release);
        self.mic.recording.store(active, Ordering::Release);
        if active {
            if let Ok(mut st) = self.ns_state.lock() {
                *st = MicNsState::default();
            }
            if self.system.enabled.load(Ordering::Relaxed) {
                self.system.reserve_ring();
            }
            if self.mic.enabled.load(Ordering::Relaxed) {
                self.mic.reserve_ring();
            }
        } else {
            self.system.shrink_ring();
            self.mic.shrink_ring();
        }
    }

    pub fn set_mic_noise_suppression(&self, enabled: bool) {
        self.mic_ns.store(enabled, Ordering::Relaxed);
    }

    pub fn set_volumes(&self, system_vol: f32, mic_vol: f32) {
        self.system.set_volume(system_vol);
        self.mic.set_volume(mic_vol);
    }

    pub fn peaks(&self) -> (f32, f32) {
        (self.system.peak(), self.mic.peak())
    }

    pub fn drain_rings(&self) {
        self.system.clear_ring();
        self.mic.clear_ring();
    }

    pub fn mix_chunk_20ms(&self, out: &mut [i16; CHUNK_SAMPLES_20MS]) {
        out.fill(0);
        let sys_vol = self.system.volume();
        let mic_vol = self.mic.volume();

        let mut sys_buf = [0i16; CHUNK_SAMPLES_20MS];
        let mut mic_buf = [0i16; CHUNK_SAMPLES_20MS];
        let mut has_sys = false;
        let mut has_mic = false;

        let mut sys_take = 0usize;
        if self.system.enabled.load(Ordering::Relaxed) {
            if let Ok(mut q) = self.system.ring.lock() {
                let take = (q.len().min(CHUNK_SAMPLES_20MS)) & !1;
                if take > 0 {
                    has_sys = true;
                    sys_take = take;
                    let (a, b) = q.as_slices();
                    let n1 = a.len().min(take);
                    sys_buf[..n1].copy_from_slice(&a[..n1]);
                    if n1 < take {
                        let n2 = take - n1;
                        sys_buf[n1..take].copy_from_slice(&b[..n2]);
                    }
                    q.drain(..take);
                }
            }
        }
        if has_sys && sys_take < CHUNK_SAMPLES_20MS && sys_take >= 2 {
            let fade_frames = 96usize.min(CHUNK_FRAMES_20MS - sys_take / 2);
            let last_l = sys_buf[sys_take - 2] as f32;
            let last_r = sys_buf[sys_take - 1] as f32;
            for f in 0..fade_frames {
                let g = 1.0 - ((f + 1) as f32 / (fade_frames + 1) as f32);
                sys_buf[sys_take + f * 2] = (last_l * g) as i16;
                sys_buf[sys_take + f * 2 + 1] = (last_r * g) as i16;
            }
        }

        let mut mic_take = 0usize;
        if self.mic.enabled.load(Ordering::Relaxed) {
            if let Ok(mut q) = self.mic.ring.lock() {
                let take = (q.len().min(CHUNK_SAMPLES_20MS)) & !1;
                if take > 0 {
                    has_mic = true;
                    mic_take = take;
                    let (a, b) = q.as_slices();
                    let n1 = a.len().min(take);
                    mic_buf[..n1].copy_from_slice(&a[..n1]);
                    if n1 < take {
                        let n2 = take - n1;
                        mic_buf[n1..take].copy_from_slice(&b[..n2]);
                    }
                    q.drain(..take);
                }
            }
        }
        if has_mic && mic_take < CHUNK_SAMPLES_20MS && mic_take >= 2 {
            let fade_frames = 96usize.min(CHUNK_FRAMES_20MS - mic_take / 2);
            let last_l = mic_buf[mic_take - 2] as f32;
            let last_r = mic_buf[mic_take - 1] as f32;
            for f in 0..fade_frames {
                let g = 1.0 - ((f + 1) as f32 / (fade_frames + 1) as f32);
                mic_buf[mic_take + f * 2] = (last_l * g) as i16;
                mic_buf[mic_take + f * 2 + 1] = (last_r * g) as i16;
            }
        }

        if !has_sys && !has_mic {
            return;
        }

        let ns_enabled = has_mic && self.mic_ns.load(Ordering::Relaxed);
        let mut ns = if ns_enabled {
            self.ns_state.lock().ok()
        } else {
            None
        };

        let mut mic_hp = [0.0f32; CHUNK_SAMPLES_20MS];
        let mut target_gain = 1.0f32;
        if let Some(ref mut st) = ns {
            let mut sum_sq = 0.0f32;
            for frame in 0..CHUNK_FRAMES_20MS {
                let idx = frame * 2;
                let raw_l = (mic_buf[idx] as f32 / 32768.0) * mic_vol;
                let raw_r = (mic_buf[idx + 1] as f32 / 32768.0) * mic_vol;
                let hp_l = 0.989 * (st.hp_prev_out[0] + raw_l - st.hp_prev_in[0]);
                st.hp_prev_in[0] = raw_l;
                st.hp_prev_out[0] = hp_l;
                let hp_r = 0.989 * (st.hp_prev_out[1] + raw_r - st.hp_prev_in[1]);
                st.hp_prev_in[1] = raw_r;
                st.hp_prev_out[1] = hp_r;
                mic_hp[idx] = hp_l;
                mic_hp[idx + 1] = hp_r;
                sum_sq += 0.5 * (hp_l * hp_l + hp_r * hp_r);
            }
            let rms = (sum_sq / CHUNK_FRAMES_20MS as f32).sqrt();
            if rms < st.noise_floor * 2.5 {
                let alpha = if rms < st.noise_floor { 0.08 } else { 0.02 };
                st.noise_floor = st.noise_floor * (1.0 - alpha) + rms * alpha;
            }
            let open_thresh = (st.noise_floor * 2.4).clamp(0.004, 0.045);
            let close_thresh = open_thresh * 0.65;
            if rms > open_thresh {
                st.hangover_chunks = 9;
                target_gain = 1.0;
            } else if st.hangover_chunks > 0 {
                st.hangover_chunks -= 1;
                target_gain = 1.0;
            } else if rms > close_thresh {
                target_gain = (rms / open_thresh).powi(2).max(0.25);
            } else {
                target_gain = 0.08;
            }
        }

        for frame in 0..CHUNK_FRAMES_20MS {
            let idx = frame * 2;
            let (s_l, s_r) = if has_sys {
                (
                    (sys_buf[idx] as f32 / 32768.0) * sys_vol,
                    (sys_buf[idx + 1] as f32 / 32768.0) * sys_vol,
                )
            } else {
                (0.0, 0.0)
            };
            let (m_l, m_r) = if has_mic {
                if let Some(ref mut st) = ns {
                    let coef = if target_gain > st.gain { 0.08 } else { 0.004 };
                    st.gain += (target_gain - st.gain) * coef;
                    (mic_hp[idx] * st.gain, mic_hp[idx + 1] * st.gain)
                } else {
                    (
                        (mic_buf[idx] as f32 / 32768.0) * mic_vol,
                        (mic_buf[idx + 1] as f32 / 32768.0) * mic_vol,
                    )
                }
            } else {
                (0.0, 0.0)
            };
            let sum_l = s_l + m_l;
            let sum_r = s_r + m_r;
            let peak = sum_l.abs().max(sum_r.abs());
            let (lim_l, lim_r) = if peak > 0.92 {
                let target_peak = 0.92 + 0.08 * ((peak - 0.92) / 0.08).tanh();
                let g = target_peak / peak;
                (sum_l * g, sum_r * g)
            } else {
                (sum_l, sum_r)
            };
            out[idx] = (lim_l.clamp(-1.0, 1.0) * 32767.0) as i16;
            out[idx + 1] = (lim_r.clamp(-1.0, 1.0) * 32767.0) as i16;
        }
    }

    pub fn mix_split_20ms(
        &self,
        sys_out: &mut [i16; CHUNK_SAMPLES_20MS],
        mic_out: &mut [i16; CHUNK_SAMPLES_20MS],
    ) {
        sys_out.fill(0);
        mic_out.fill(0);
        let sys_vol = self.system.volume();
        let mic_vol = self.mic.volume();

        let mut sys_buf = [0i16; CHUNK_SAMPLES_20MS];
        let mut mic_buf = [0i16; CHUNK_SAMPLES_20MS];
        let has_sys = read_track_20ms(&self.system, &mut sys_buf);
        let has_mic = read_track_20ms(&self.mic, &mut mic_buf);

        if has_sys {
            for frame in 0..CHUNK_FRAMES_20MS {
                let idx = frame * 2;
                let s_l = (sys_buf[idx] as f32 / 32768.0) * sys_vol;
                let s_r = (sys_buf[idx + 1] as f32 / 32768.0) * sys_vol;
                let (o_l, o_r) = soft_limit_i16(s_l, s_r);
                sys_out[idx] = o_l;
                sys_out[idx + 1] = o_r;
            }
        }

        if has_mic {
            let ns_enabled = self.mic_ns.load(Ordering::Relaxed);
            let mut ns = if ns_enabled {
                self.ns_state.lock().ok()
            } else {
                None
            };

            let mut mic_hp = [0.0f32; CHUNK_SAMPLES_20MS];
            let mut target_gain = 1.0f32;
            if let Some(ref mut st) = ns {
                target_gain = update_mic_ns_chunk(st, &mic_buf, mic_vol, &mut mic_hp);
            }

            for frame in 0..CHUNK_FRAMES_20MS {
                let idx = frame * 2;
                let (m_l, m_r) = if let Some(ref mut st) = ns {
                    let coef = if target_gain > st.gain { 0.08 } else { 0.004 };
                    st.gain += (target_gain - st.gain) * coef;
                    (mic_hp[idx] * st.gain, mic_hp[idx + 1] * st.gain)
                } else {
                    (
                        (mic_buf[idx] as f32 / 32768.0) * mic_vol,
                        (mic_buf[idx + 1] as f32 / 32768.0) * mic_vol,
                    )
                };
                let (o_l, o_r) = soft_limit_i16(m_l, m_r);
                mic_out[idx] = o_l;
                mic_out[idx + 1] = o_r;
            }
        }
    }

    pub fn stop(&mut self) {
        self.stop_flag.store(true, Ordering::Release);
        for handle in self.threads.drain(..) {
            let _ = handle.join();
        }
    }
}

impl Drop for AudioEngine {
    fn drop(&mut self) {
        self.stop();
    }
}

fn read_track_20ms(track: &SharedAudioTrack, buf: &mut [i16; CHUNK_SAMPLES_20MS]) -> bool {
    let mut has_data = false;
    let mut taken = 0usize;
    if track.enabled.load(Ordering::Relaxed) {
        if let Ok(mut q) = track.ring.lock() {
            let take = (q.len().min(CHUNK_SAMPLES_20MS)) & !1;
            if take > 0 {
                has_data = true;
                taken = take;
                let (a, b) = q.as_slices();
                let n1 = a.len().min(take);
                buf[..n1].copy_from_slice(&a[..n1]);
                if n1 < take {
                    let n2 = take - n1;
                    buf[n1..take].copy_from_slice(&b[..n2]);
                }
                q.drain(..take);
            }
        }
    }
    if has_data && taken < CHUNK_SAMPLES_20MS && taken >= 2 {
        let fade_frames = 96usize.min(CHUNK_FRAMES_20MS - taken / 2);
        let last_l = buf[taken - 2] as f32;
        let last_r = buf[taken - 1] as f32;
        for f in 0..fade_frames {
            let g = 1.0 - ((f + 1) as f32 / (fade_frames + 1) as f32);
            buf[taken + f * 2] = (last_l * g) as i16;
            buf[taken + f * 2 + 1] = (last_r * g) as i16;
        }
    }
    has_data
}

fn update_mic_ns_chunk(
    st: &mut MicNsState,
    mic_buf: &[i16; CHUNK_SAMPLES_20MS],
    mic_vol: f32,
    mic_hp: &mut [f32; CHUNK_SAMPLES_20MS],
) -> f32 {
    let mut sum_sq = 0.0f32;
    for frame in 0..CHUNK_FRAMES_20MS {
        let idx = frame * 2;
        let raw_l = (mic_buf[idx] as f32 / 32768.0) * mic_vol;
        let raw_r = (mic_buf[idx + 1] as f32 / 32768.0) * mic_vol;
        let hp_l = 0.989 * (st.hp_prev_out[0] + raw_l - st.hp_prev_in[0]);
        st.hp_prev_in[0] = raw_l;
        st.hp_prev_out[0] = hp_l;
        let hp_r = 0.989 * (st.hp_prev_out[1] + raw_r - st.hp_prev_in[1]);
        st.hp_prev_in[1] = raw_r;
        st.hp_prev_out[1] = hp_r;
        mic_hp[idx] = hp_l;
        mic_hp[idx + 1] = hp_r;
        sum_sq += 0.5 * (hp_l * hp_l + hp_r * hp_r);
    }
    let rms = (sum_sq / CHUNK_FRAMES_20MS as f32).sqrt();
    if rms < st.noise_floor * 2.5 {
        let alpha = if rms < st.noise_floor { 0.08 } else { 0.02 };
        st.noise_floor = st.noise_floor * (1.0 - alpha) + rms * alpha;
    }
    let open_thresh = (st.noise_floor * 2.4).clamp(0.004, 0.045);
    let close_thresh = open_thresh * 0.65;
    if rms > open_thresh {
        st.hangover_chunks = 9;
        1.0
    } else if st.hangover_chunks > 0 {
        st.hangover_chunks -= 1;
        1.0
    } else if rms > close_thresh {
        (rms / open_thresh).powi(2).max(0.25)
    } else {
        0.08
    }
}

fn soft_limit_i16(l: f32, r: f32) -> (i16, i16) {
    let peak = l.abs().max(r.abs());
    let (lim_l, lim_r) = if peak > 0.92 {
        let target_peak = 0.92 + 0.08 * ((peak - 0.92) / 0.08).tanh();
        let g = target_peak / peak;
        (l * g, r * g)
    } else {
        (l, r)
    };
    (
        (lim_l.clamp(-1.0, 1.0) * 32767.0) as i16,
        (lim_r.clamp(-1.0, 1.0) * 32767.0) as i16,
    )
}

#[link(name = "avrt")]
extern "system" {
    fn AvSetMmThreadCharacteristicsW(task_name: *const u16, task_index: *mut u32) -> *mut std::ffi::c_void;
    fn AvRevertMmThreadCharacteristics(avrt_handle: *mut std::ffi::c_void) -> i32;
}

pub(crate) struct MmcssGuard(*mut std::ffi::c_void);

impl MmcssGuard {
    fn register_pro_audio() -> Self {
        let name: [u16; 10] = [
            b'P' as u16, b'r' as u16, b'o' as u16, b' ' as u16,
            b'A' as u16, b'u' as u16, b'd' as u16, b'i' as u16, b'o' as u16, 0,
        ];
        let mut idx = 0u32;
        let handle = unsafe { AvSetMmThreadCharacteristicsW(name.as_ptr(), &mut idx) };
        Self(handle)
    }

    pub(crate) fn register_capture() -> Self {
        let name: [u16; 8] = [
            b'C' as u16, b'a' as u16, b'p' as u16, b't' as u16,
            b'u' as u16, b'r' as u16, b'e' as u16, 0,
        ];
        let mut idx = 0u32;
        let handle = unsafe { AvSetMmThreadCharacteristicsW(name.as_ptr(), &mut idx) };
        Self(handle)
    }
}

impl Drop for MmcssGuard {
    fn drop(&mut self) {
        if !self.0.is_null() {
            unsafe {
                let _ = AvRevertMmThreadCharacteristics(self.0);
            }
        }
    }
}

fn capture_wasapi_loop(
    flow: EDataFlow,
    loopback: bool,
    device_id: String,
    stop: Arc<AtomicBool>,
    track: Arc<SharedAudioTrack>,
    ns_state: Option<Arc<std::sync::Mutex<MicNsState>>>,
) {
    unsafe {
        let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
    }
    let _mmcss = MmcssGuard::register_pro_audio();

    let mut backoff_ms = 250u64;
    while !stop.load(Ordering::Relaxed) {
        let started = std::time::Instant::now();
        let res = run_wasapi_inner(flow, loopback, &device_id, &stop, &track);
        track.set_peak(0.0);
        if stop.load(Ordering::Relaxed) || res.is_ok() {
            break;
        }
        if let Some(ref ns_st) = ns_state {
            if let Ok(mut st) = ns_st.lock() {
                *st = MicNsState::default();
            }
        }
        if started.elapsed() >= Duration::from_secs(2) {
            backoff_ms = 250;
        }
        let mut slept = 0u64;
        while slept < backoff_ms && !stop.load(Ordering::Relaxed) {
            if track.recording.load(Ordering::Relaxed) {
                if let Ok(mut q) = track.ring.lock() {
                    if q.len() + CHUNK_SAMPLES_20MS <= MAX_RING_SAMPLES {
                        let new_len = q.len() + CHUNK_SAMPLES_20MS;
                        q.resize(new_len, 0i16);
                    }
                }
            }
            thread::sleep(Duration::from_millis(20));
            slept += 20;
        }
        backoff_ms = (backoff_ms * 2).min(2000);
    }

    unsafe {
        CoUninitialize();
    }
}

fn open_device(
    enumerator: &IMMDeviceEnumerator,
    flow: EDataFlow,
    device_id: &str,
) -> windows::core::Result<IMMDevice> {
    unsafe {
        if !device_id.is_empty() {
            let wide: Vec<u16> = device_id.encode_utf16().chain(std::iter::once(0)).collect();
            if let Ok(dev) = enumerator.GetDevice(PCWSTR(wide.as_ptr())) {
                return Ok(dev);
            }
        }
        enumerator.GetDefaultAudioEndpoint(flow, eConsole)
    }
}

fn run_wasapi_inner(
    flow: EDataFlow,
    loopback: bool,
    device_id: &str,
    stop: &Arc<AtomicBool>,
    track: &Arc<SharedAudioTrack>,
) -> windows::core::Result<()> {
    unsafe {
        let enumerator: IMMDeviceEnumerator =
            CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)?;
        let device = open_device(&enumerator, flow, device_id)?;
        let audio_client: IAudioClient = device.Activate(CLSCTX_ALL, None)?;

        let format = WAVEFORMATEX {
            wFormatTag: WAVE_FORMAT_PCM as u16,
            nChannels: AUDIO_CHANNELS,
            nSamplesPerSec: AUDIO_SAMPLE_RATE,
            nAvgBytesPerSec: AUDIO_SAMPLE_RATE * (AUDIO_CHANNELS as u32) * (AUDIO_BITS as u32 / 8),
            nBlockAlign: AUDIO_CHANNELS * (AUDIO_BITS / 8),
            wBitsPerSample: AUDIO_BITS,
            cbSize: 0,
        };

        let mut flags = AUDCLNT_STREAMFLAGS_AUTOCONVERTPCM | AUDCLNT_STREAMFLAGS_SRC_DEFAULT_QUALITY;
        if loopback {
            flags |= AUDCLNT_STREAMFLAGS_LOOPBACK;
        }

        audio_client.Initialize(
            AUDCLNT_SHAREMODE_SHARED,
            flags,
            500_000,
            0,
            &format,
            None,
        )?;

        let capture_client: IAudioCaptureClient = audio_client.GetService()?;
        audio_client.Start()?;

        let mut smooth_peak = 0.0f32;
        let mut scratch: Vec<i16> = Vec::new();
        while !stop.load(Ordering::Relaxed) {
            let mut packet_len = match capture_client.GetNextPacketSize() {
                Ok(len) => len,
                Err(err) => {
                    let code = err.code();
                    if code == AUDCLNT_E_DEVICE_INVALIDATED
                        || code == AUDCLNT_E_RESOURCES_INVALIDATED
                    {
                        let _ = audio_client.Stop();
                        return Err(err);
                    }
                    0
                }
            };
            if packet_len == 0 {
                if !track.recording.load(Ordering::Relaxed) && scratch.capacity() > 0 {
                    scratch.clear();
                    scratch.shrink_to_fit();
                } else if scratch.capacity() > CHUNK_SAMPLES_20MS * 4 {
                    scratch.clear();
                    scratch.shrink_to_fit();
                }
                smooth_peak *= 0.84;
                if smooth_peak < 0.002 {
                    smooth_peak = 0.0;
                }
                track.set_peak(smooth_peak);
                thread::sleep(Duration::from_millis(8));
                continue;
            }

            while packet_len > 0 && !stop.load(Ordering::Relaxed) {
                let mut data_ptr = std::ptr::null_mut();
                let mut num_frames = 0u32;
                let mut buf_flags = 0u32;
                if let Err(err) = capture_client
                    .GetBuffer(&mut data_ptr, &mut num_frames, &mut buf_flags, None, None)
                {
                    let code = err.code();
                    if code == AUDCLNT_E_DEVICE_INVALIDATED
                        || code == AUDCLNT_E_RESOURCES_INVALIDATED
                    {
                        let _ = audio_client.Stop();
                        return Err(err);
                    }
                    break;
                }

                let sample_count = (num_frames as usize) * (AUDIO_CHANNELS as usize);
                let is_silent = (buf_flags & (AUDCLNT_BUFFERFLAGS_SILENT.0 as u32)) != 0
                    || data_ptr.is_null();

                let vol = track.volume();
                let mut local_peak = 0.0f32;
                let is_rec = track.recording.load(Ordering::Relaxed);
                let mut copied_to_scratch = false;

                if !is_silent && sample_count > 0 {
                    let samples = std::slice::from_raw_parts(data_ptr as *const i16, sample_count);
                    for &s in samples {
                        let a = (s as f32 / 32768.0).abs() * vol;
                        if a > local_peak {
                            local_peak = a;
                        }
                    }

                    if is_rec {
                        scratch.clear();
                        scratch.extend_from_slice(samples);
                        copied_to_scratch = true;
                    }
                }

                let _ = capture_client.ReleaseBuffer(num_frames);

                if is_rec && sample_count > 0 {
                    if copied_to_scratch {
                        if let Ok(mut q) = track.ring.lock() {
                            if q.len() + scratch.len() > MAX_RING_SAMPLES {
                                let overflow = (q.len() + scratch.len()) - MAX_RING_SAMPLES;
                                let drop_n = ((overflow + 1) & !1).min(q.len() & !1);
                                q.drain(..drop_n);
                            }
                            q.extend(scratch.iter().copied());
                        }
                    } else if is_silent {
                        if let Ok(mut q) = track.ring.lock() {
                            if q.len() + sample_count <= MAX_RING_SAMPLES {
                                let new_len = q.len() + sample_count;
                                q.resize(new_len, 0i16);
                            }
                        }
                    }
                }

                let visual = local_peak.clamp(0.0, 1.0).powf(0.62);
                smooth_peak = if visual > smooth_peak {
                    smooth_peak * 0.35 + visual * 0.65
                } else {
                    smooth_peak * 0.80 + visual * 0.20
                };
                track.set_peak(smooth_peak);

                packet_len = match capture_client.GetNextPacketSize() {
                    Ok(len) => len,
                    Err(err) => {
                        let code = err.code();
                        if code == AUDCLNT_E_DEVICE_INVALIDATED
                            || code == AUDCLNT_E_RESOURCES_INVALIDATED
                        {
                            let _ = audio_client.Stop();
                            return Err(err);
                        }
                        break;
                    }
                };
            }
        }

        let _ = audio_client.Stop();
        Ok(())
    }
}
