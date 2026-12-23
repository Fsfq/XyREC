use std::collections::VecDeque;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::{Arc, Mutex};
use std::thread::{self, JoinHandle};
use std::time::Duration;

use windows::core::PCWSTR;
use windows::Win32::Media::Audio::{
    eCapture, eConsole, eRender, EDataFlow, IAudioCaptureClient, IAudioClient, IMMDevice,
    IMMDeviceEnumerator, MMDeviceEnumerator, AUDCLNT_BUFFERFLAGS_SILENT, AUDCLNT_SHAREMODE_SHARED,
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
const MAX_RING_SAMPLES: usize = (AUDIO_SAMPLE_RATE as usize * 2) * 140 / 1000;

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
            ring: Mutex::new(VecDeque::with_capacity(MAX_RING_SAMPLES)),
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
}

pub struct AudioEngine {
    stop_flag: Arc<AtomicBool>,
    system: Arc<SharedAudioTrack>,
    mic: Arc<SharedAudioTrack>,
    mic_ns: Arc<AtomicBool>,
    ns_state: std::sync::Mutex<MicNsState>,
    threads: Vec<JoinHandle<()>>,
}

struct MicNsState {
    hp_prev_in: f32,
    hp_prev_out: f32,
    noise_floor: f32,
    gain: f32,
}

impl Default for MicNsState {
    fn default() -> Self {
        Self {
            hp_prev_in: 0.0,
            hp_prev_out: 0.0,
            noise_floor: 0.004,
            gain: 1.0,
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

        if system_enabled {
            let sf = Arc::clone(&stop_flag);
            let tr = Arc::clone(&system);
            threads.push(thread::spawn(move || {
                capture_wasapi_loop(eRender, true, system_device_id, sf, tr);
            }));
        }

        if mic_enabled {
            let sf = Arc::clone(&stop_flag);
            let tr = Arc::clone(&mic);
            threads.push(thread::spawn(move || {
                capture_wasapi_loop(eCapture, false, mic_device_id, sf, tr);
            }));
        }

        Self {
            stop_flag,
            system,
            mic,
            mic_ns: Arc::new(AtomicBool::new(true)),
            ns_state: std::sync::Mutex::new(MicNsState::default()),
            threads,
        }
    }

    pub fn set_recording(&self, active: bool) {
        self.system.recording.store(active, Ordering::Release);
        self.mic.recording.store(active, Ordering::Release);
        if active {
            self.system.clear_ring();
            self.mic.clear_ring();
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

        if self.system.enabled.load(Ordering::Relaxed) {
            if let Ok(mut q) = self.system.ring.lock() {
                let take = q.len().min(CHUNK_SAMPLES_20MS);
                if take > 0 {
                    has_sys = true;
                    for slot in sys_buf.iter_mut().take(take) {
                        *slot = q.pop_front().unwrap_or(0);
                    }
                }
            }
        }

        if self.mic.enabled.load(Ordering::Relaxed) {
            if let Ok(mut q) = self.mic.ring.lock() {
                let take = q.len().min(CHUNK_SAMPLES_20MS);
                if take > 0 {
                    has_mic = true;
                    for slot in mic_buf.iter_mut().take(take) {
                        *slot = q.pop_front().unwrap_or(0);
                    }
                }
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

        for i in 0..CHUNK_SAMPLES_20MS {
            let s = if has_sys {
                (sys_buf[i] as f32 / 32768.0) * sys_vol
            } else {
                0.0
            };
            let m = if has_mic {
                let raw = (mic_buf[i] as f32 / 32768.0) * mic_vol;
                if let Some(ref mut st) = ns {
                    let hp = 0.989 * (st.hp_prev_out + raw - st.hp_prev_in);
                    st.hp_prev_in = raw;
                    st.hp_prev_out = hp;
                    let abs_hp = hp.abs();
                    if abs_hp < st.noise_floor * 2.5 {
                        st.noise_floor = st.noise_floor * 0.999 + abs_hp * 0.001;
                    }
                    let thresh = (st.noise_floor * 2.2).clamp(0.004, 0.04);
                    let target_gain = if abs_hp > thresh { 1.0 } else { (abs_hp / thresh).powi(2) * 0.15 };
                    let coef = if target_gain > st.gain { 0.15 } else { 0.004 };
                    st.gain += (target_gain - st.gain) * coef;
                    hp * st.gain
                } else {
                    raw
                }
            } else {
                0.0
            };
            let sum = s + m;
            // Лимитер пиков
            let limited = if sum.abs() > 0.92 {
                sum.signum() * (0.92 + 0.08 * ((sum.abs() - 0.92) / 0.08).tanh())
            } else {
                sum
            };
            out[i] = (limited.clamp(-1.0, 1.0) * 32767.0) as i16;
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

fn capture_wasapi_loop(
    flow: EDataFlow,
    loopback: bool,
    device_id: String,
    stop: Arc<AtomicBool>,
    track: Arc<SharedAudioTrack>,
) {
    unsafe {
        let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
    }

    let _ = run_wasapi_inner(flow, loopback, &device_id, &stop, &track);
    track.set_peak(0.0);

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
        while !stop.load(Ordering::Relaxed) {
            let mut packet_len = capture_client.GetNextPacketSize().unwrap_or(0);
            if packet_len == 0 {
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
                if capture_client
                    .GetBuffer(&mut data_ptr, &mut num_frames, &mut buf_flags, None, None)
                    .is_err()
                {
                    break;
                }

                let sample_count = (num_frames as usize) * (AUDIO_CHANNELS as usize);
                let is_silent = (buf_flags & (AUDCLNT_BUFFERFLAGS_SILENT.0 as u32)) != 0
                    || data_ptr.is_null();

                let vol = track.volume();
                let mut local_peak = 0.0f32;

                if !is_silent && sample_count > 0 {
                    let samples = std::slice::from_raw_parts(data_ptr as *const i16, sample_count);
                    for &s in samples {
                        let a = (s as f32 / 32768.0).abs() * vol;
                        if a > local_peak {
                            local_peak = a;
                        }
                    }

                    if track.recording.load(Ordering::Relaxed) {
                        if let Ok(mut q) = track.ring.lock() {
                            if q.len() + sample_count > MAX_RING_SAMPLES {
                                let overflow = (q.len() + sample_count) - MAX_RING_SAMPLES;
                                let drop_n = overflow.min(q.len());
                                q.drain(..drop_n);
                            }
                            q.extend(samples.iter().copied());
                        }
                    }
                } else if track.recording.load(Ordering::Relaxed) && sample_count > 0 {
                    if let Ok(mut q) = track.ring.lock() {
                        if q.len() + sample_count <= MAX_RING_SAMPLES {
                            q.extend(std::iter::repeat(0i16).take(sample_count));
                        }
                    }
                }

                let _ = capture_client.ReleaseBuffer(num_frames);

                let visual = local_peak.clamp(0.0, 1.0).powf(0.62);
                smooth_peak = if visual > smooth_peak {
                    smooth_peak * 0.35 + visual * 0.65
                } else {
                    smooth_peak * 0.80 + visual * 0.20
                };
                track.set_peak(smooth_peak);

                packet_len = capture_client.GetNextPacketSize().unwrap_or(0);
            }
        }

        let _ = audio_client.Stop();
        Ok(())
    }
}
