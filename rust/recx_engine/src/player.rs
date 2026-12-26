use std::collections::VecDeque;
use std::sync::atomic::{AtomicBool, AtomicI64, AtomicU32, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

use windows::core::{GUID, HSTRING, Interface};
use windows::Win32::Media::Audio::{
    eConsole, eRender, IAudioClient, IAudioRenderClient, IMMDeviceEnumerator, MMDeviceEnumerator,
    AUDCLNT_BUFFERFLAGS_SILENT, AUDCLNT_SHAREMODE_SHARED, AUDCLNT_STREAMFLAGS_AUTOCONVERTPCM,
    AUDCLNT_STREAMFLAGS_SRC_DEFAULT_QUALITY, WAVEFORMATEX, WAVE_FORMAT_PCM,
};
use windows::Win32::Media::MediaFoundation::{
    IMF2DBuffer, IMFAttributes, IMFMediaType, IMFSample, IMFSourceReader, MFAudioFormat_PCM,
    MFCreateAttributes, MFCreateMediaType, MFCreateSourceReaderFromURL, MFMediaType_Audio,
    MFMediaType_Video, MFVideoFormat_RGB32, MF_MT_AUDIO_AVG_BYTES_PER_SECOND,
    MF_MT_AUDIO_BITS_PER_SAMPLE, MF_MT_AUDIO_BLOCK_ALIGNMENT, MF_MT_AUDIO_NUM_CHANNELS,
    MF_MT_AUDIO_SAMPLES_PER_SECOND, MF_MT_DEFAULT_STRIDE, MF_MT_FRAME_SIZE, MF_MT_MAJOR_TYPE,
    MF_MT_SUBTYPE, MF_PD_DURATION, MF_READWRITE_ENABLE_HARDWARE_TRANSFORMS,
    MF_SOURCE_READER_ENABLE_VIDEO_PROCESSING, MF_SOURCE_READER_FIRST_AUDIO_STREAM,
    MF_SOURCE_READER_FIRST_VIDEO_STREAM, MF_SOURCE_READER_MEDIASOURCE,
};
use windows::Win32::System::Com::StructuredStorage::PROPVARIANT;
use windows::Win32::System::Com::{
    CoCreateInstance, CoInitializeEx, CoUninitialize, CLSCTX_ALL, COINIT_MULTITHREADED,
};
use windows::Win32::System::Variant::{VT_I8, VT_UI8};

use crate::encoder::ensure_mf_started;
use crate::recorder::PreviewFrameStore;

const MF_SOURCE_READERF_ERROR: u32 = 0x0000_0001;
const MF_SOURCE_READERF_ENDOFSTREAM: u32 = 0x0000_0002;
const MF_SOURCE_READERF_CURRENTMEDIATYPECHANGED: u32 = 0x0000_0020;
const MF_SOURCE_READERF_STREAMTICK: u32 = 0x0000_0100;
const MAX_SEEK_EMPTY_READS: u32 = 32;
const AUDIO_TARGET_RATE: u32 = 48_000;
const AUDIO_TARGET_CHANNELS: u16 = 2;
const AUDIO_TARGET_BITS: u16 = 16;
const AUDIO_BUFFER_DURATION_HNS: i64 = 2_000_000;
const AUDIO_MAX_READS_PER_TICK: usize = 8;
const AUDIO_TARGET_QUEUE_MS: usize = 250;

fn snap_speed(speed: f32) -> f32 {
    if !speed.is_finite() {
        return 1.0;
    }
    const ALLOWED: [f32; 4] = [0.5, 1.0, 1.5, 2.0];
    let mut best = 1.0;
    let mut best_diff = f32::INFINITY;
    for &cand in &ALLOWED {
        let diff = (speed - cand).abs();
        if diff < best_diff {
            best_diff = diff;
            best = cand;
        }
    }
    best
}

struct PlayerShared {
    stop: AtomicBool,
    paused: AtomicBool,
    active: AtomicBool,
    eof: AtomicBool,
    muted: AtomicBool,
    speed_bits: AtomicU32,
    seek_req_ms: AtomicI64,
    step_req: AtomicBool,
    pos_ms: AtomicU64,
    dur_ms: AtomicU64,
    width: AtomicU32,
    height: AtomicU32,
    path: Mutex<String>,
}

pub struct NativeVideoPlayer {
    shared: Arc<PlayerShared>,
    thread: Option<JoinHandle<()>>,
}

impl NativeVideoPlayer {
    pub fn new() -> Self {
        Self {
            shared: Arc::new(PlayerShared {
                stop: AtomicBool::new(false),
                paused: AtomicBool::new(false),
                active: AtomicBool::new(false),
                eof: AtomicBool::new(false),
                muted: AtomicBool::new(false),
                speed_bits: AtomicU32::new(1.0f32.to_bits()),
                seek_req_ms: AtomicI64::new(-1),
                step_req: AtomicBool::new(false),
                pos_ms: AtomicU64::new(0),
                dur_ms: AtomicU64::new(0),
                width: AtomicU32::new(0),
                height: AtomicU32::new(0),
                path: Mutex::new(String::new()),
            }),
            thread: None,
        }
    }

    pub fn open(
        &mut self,
        path: String,
        preview_store: Arc<Mutex<PreviewFrameStore>>,
    ) {
        self.stop();
        self.shared.stop.store(false, Ordering::Release);
        self.shared.paused.store(false, Ordering::Release);
        self.shared.eof.store(false, Ordering::Release);
        self.shared.seek_req_ms.store(-1, Ordering::Release);
        self.shared.step_req.store(false, Ordering::Release);
        self.shared.pos_ms.store(0, Ordering::Release);
        self.shared.dur_ms.store(0, Ordering::Release);
        if let Ok(mut p) = self.shared.path.lock() {
            *p = path.clone();
        }
        let shared = Arc::clone(&self.shared);
        self.thread = Some(thread::spawn(move || {
            run_player_thread(path, shared, preview_store);
        }));
    }

    pub fn toggle_pause(&self) -> bool {
        let prev = self.shared.paused.fetch_xor(true, Ordering::AcqRel);
        let next = !prev;
        if !next && self.shared.eof.load(Ordering::Acquire) {
            self.shared.eof.store(false, Ordering::Release);
            self.shared.seek_req_ms.store(0, Ordering::Release);
        }
        next
    }

    pub fn set_muted(&self, muted: bool) -> bool {
        self.shared.muted.store(muted, Ordering::Release);
        muted
    }

    pub fn set_speed(&self, speed: f32) -> f32 {
        let snapped = snap_speed(speed);
        self.shared.speed_bits.store(snapped.to_bits(), Ordering::Release);
        snapped
    }

    pub fn step_frame(&self) {
        self.shared.paused.store(true, Ordering::Release);
        self.shared.step_req.store(true, Ordering::Release);
    }

    pub fn seek(&self, pos_ms: u64) {
        let dur_ms = self.shared.dur_ms.load(Ordering::Acquire);
        let clamped = if dur_ms > 0 { pos_ms.min(dur_ms) } else { pos_ms };
        let req = clamped.min(i64::MAX as u64) as i64;
        self.shared.seek_req_ms.store(req, Ordering::Release);
    }

    pub fn stop(&mut self) {
        self.shared.stop.store(true, Ordering::Release);
        if let Some(j) = self.thread.take() {
            let _ = j.join();
        }
        self.shared.paused.store(false, Ordering::Release);
        self.shared.eof.store(false, Ordering::Release);
        self.shared.active.store(false, Ordering::Release);
    }

    pub fn state_json(&self) -> String {
        let path = self.shared.path.lock().map(|s| s.clone()).unwrap_or_default();
        let speed = f32::from_bits(self.shared.speed_bits.load(Ordering::Acquire));
        serde_json::json!({
            "active": self.shared.active.load(Ordering::Acquire),
            "paused": self.shared.paused.load(Ordering::Acquire),
            "eof": self.shared.eof.load(Ordering::Acquire),
            "muted": self.shared.muted.load(Ordering::Acquire),
            "speed": speed,
            "pos_ms": self.shared.pos_ms.load(Ordering::Acquire),
            "dur_ms": self.shared.dur_ms.load(Ordering::Acquire),
            "width": self.shared.width.load(Ordering::Acquire),
            "height": self.shared.height.load(Ordering::Acquire),
            "path": path,
        })
        .to_string()
    }
}

impl Drop for NativeVideoPlayer {
    fn drop(&mut self) {
        self.stop();
    }
}

fn propvariant_i64(val: i64) -> PROPVARIANT {
    PROPVARIANT::from(val)
}

unsafe fn copy_rgb32_to_rgba_scaled(
    src_ptr: *const u8,
    src_stride: isize,
    src_w: usize,
    src_h: usize,
    dst_w: usize,
    dst_h: usize,
    dst_rgba: &mut [u8],
) {
    let dst_row_bytes = dst_w * 4;
    if dst_rgba.len() < dst_row_bytes * dst_h || src_w == 0 || src_h == 0 || dst_w == 0 || dst_h == 0 {
        return;
    }
    if src_w == dst_w && src_h == dst_h {
        let row_bytes = src_w * 4;
        for y in 0..src_h {
            let row_ptr = src_ptr.offset((y as isize) * src_stride);
            let src_row = std::slice::from_raw_parts(row_ptr, row_bytes);
            let dst_row = &mut dst_rgba[y * row_bytes..(y + 1) * row_bytes];
            for (s_px, d_px) in src_row.chunks_exact(4).zip(dst_row.chunks_exact_mut(4)) {
                d_px[0] = s_px[2];
                d_px[1] = s_px[1];
                d_px[2] = s_px[0];
                d_px[3] = 255;
            }
        }
        return;
    }
    for dy in 0..dst_h {
        let sy = (dy * src_h) / dst_h;
        let row_ptr = src_ptr.offset((sy as isize) * src_stride);
        let src_row = std::slice::from_raw_parts(row_ptr, src_w * 4);
        let dst_row = &mut dst_rgba[dy * dst_row_bytes..(dy + 1) * dst_row_bytes];
        for dx in 0..dst_w {
            let sx = (dx * src_w) / dst_w;
            let si = sx * 4;
            let di = dx * 4;
            dst_row[di] = src_row[si + 2];
            dst_row[di + 1] = src_row[si + 1];
            dst_row[di + 2] = src_row[si];
            dst_row[di + 3] = 255;
        }
    }
}


struct WasapiRenderer {
    client: IAudioClient,
    render: IAudioRenderClient,
    buffer_frames: u32,
    channels: usize,
    sample_rate: u32,
    started: bool,
    pcm_queue: VecDeque<i16>,
    pending_byte: Option<u8>,
    scratch: Vec<i16>,
    phase: f64,
}

impl WasapiRenderer {
    unsafe fn create(sample_rate: u32, channels: u16) -> Option<Self> {
        let enumerator: IMMDeviceEnumerator =
            CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL).ok()?;
        let device = enumerator.GetDefaultAudioEndpoint(eRender, eConsole).ok()?;
        let client: IAudioClient = device.Activate(CLSCTX_ALL, None).ok()?;

        let block_align = channels * (AUDIO_TARGET_BITS / 8);
        let format = WAVEFORMATEX {
            wFormatTag: WAVE_FORMAT_PCM as u16,
            nChannels: channels,
            nSamplesPerSec: sample_rate,
            nAvgBytesPerSec: sample_rate * (block_align as u32),
            nBlockAlign: block_align,
            wBitsPerSample: AUDIO_TARGET_BITS,
            cbSize: 0,
        };

        let flags = AUDCLNT_STREAMFLAGS_AUTOCONVERTPCM | AUDCLNT_STREAMFLAGS_SRC_DEFAULT_QUALITY;
        client
            .Initialize(
                AUDCLNT_SHAREMODE_SHARED,
                flags,
                AUDIO_BUFFER_DURATION_HNS,
                0,
                &format,
                None,
            )
            .ok()?;

        let buffer_frames = client.GetBufferSize().ok()?;
        if buffer_frames == 0 {
            return None;
        }
        let render: IAudioRenderClient = client.GetService().ok()?;
        let _ = client.Start();

        Some(Self {
            client,
            render,
            buffer_frames,
            channels: channels as usize,
            sample_rate,
            started: true,
            pcm_queue: VecDeque::new(),
            pending_byte: None,
            scratch: Vec::new(),
            phase: 0.0,
        })
    }

    fn target_queue_samples(&self) -> usize {
        (self.sample_rate as usize * AUDIO_TARGET_QUEUE_MS / 1000) * self.channels
    }

    fn queued_samples(&self) -> usize {
        self.pcm_queue.len()
    }

    fn set_paused(&mut self, paused: bool) {
        unsafe {
            if paused && self.started {
                let _ = self.client.Stop();
                self.started = false;
            } else if !paused && !self.started {
                let _ = self.client.Start();
                self.started = true;
            }
        }
    }

    fn reset_and_clear(&mut self) {
        self.pcm_queue.clear();
        self.pending_byte = None;
        self.phase = 0.0;
        unsafe {
            let _ = self.client.Stop();
            let _ = self.client.Reset();
            self.started = false;
        }
    }

    fn push_bytes_i16_le(&mut self, bytes: &[u8]) {
        if bytes.is_empty() {
            return;
        }
        let mut slice = bytes;
        if let Some(prev) = self.pending_byte.take() {
            self.pcm_queue.push_back(i16::from_le_bytes([prev, slice[0]]));
            slice = &slice[1..];
        }
        let valid_len = slice.len() & !1;
        for pair in slice[..valid_len].chunks_exact(2) {
            self.pcm_queue.push_back(i16::from_le_bytes([pair[0], pair[1]]));
        }
        if slice.len() > valid_len {
            self.pending_byte = Some(slice[valid_len]);
        }
    }

    /// Consumes queued PCM at `speed` and submits available frames to WASAPI.
    /// Returns `false` if the audio device was invalidated/disconnected.
    fn pump(&mut self, speed: f32, muted: bool) -> bool {
        if !self.started {
            return true;
        }
        let ch = self.channels;
        if ch == 0 {
            return false;
        }
        let padding = match unsafe { self.client.GetCurrentPadding() } {
            Ok(p) => p,
            Err(_) => return false,
        };
        let avail = self.buffer_frames.saturating_sub(padding) as usize;
        if avail == 0 {
            return true;
        }

        let q_frames = self.pcm_queue.len() / ch;
        if q_frames == 0 {
            return true;
        }

        self.scratch.clear();
        let mut written_frames = 0usize;

        if (speed - 1.0).abs() < 0.01 {
            let frames = avail.min(q_frames);
            let samples = frames * ch;
            self.scratch.reserve(samples);
            for _ in 0..samples {
                self.scratch.push(self.pcm_queue.pop_front().unwrap_or(0));
            }
            self.phase = 0.0;
            written_frames = frames;
        } else {
            let step = speed.clamp(0.5, 2.0) as f64;
            let max_samples = avail * ch;
            self.scratch.reserve(max_samples);
            let mut pos = self.phase;
            while written_frames < avail {
                let i0 = pos.floor() as usize;
                let i1 = i0 + 1;
                if i1 >= q_frames {
                    break;
                }
                let frac = (pos - i0 as f64) as f32;
                if !muted {
                    for c in 0..ch {
                        let s0 = self.pcm_queue[i0 * ch + c] as f32;
                        let s1 = self.pcm_queue[i1 * ch + c] as f32;
                        let v = (s0 + (s1 - s0) * frac).round().clamp(-32768.0, 32767.0) as i16;
                        self.scratch.push(v);
                    }
                }
                pos += step;
                written_frames += 1;
            }
            let consume = (pos.floor() as usize).min(q_frames);
            self.pcm_queue.drain(..consume * ch);
            self.phase = pos - consume as f64;
        }

        if written_frames == 0 {
            return true;
        }

        unsafe {
            let Ok(dst_ptr) = self.render.GetBuffer(written_frames as u32) else {
                return false;
            };
            if muted {
                let _ = self
                    .render
                    .ReleaseBuffer(written_frames as u32, AUDCLNT_BUFFERFLAGS_SILENT.0 as u32);
            } else {
                let dst = std::slice::from_raw_parts_mut(
                    dst_ptr as *mut i16,
                    written_frames * ch,
                );
                let copy_len = self.scratch.len().min(dst.len());
                dst[..copy_len].copy_from_slice(&self.scratch[..copy_len]);
                let _ = self.render.ReleaseBuffer(written_frames as u32, 0);
            }
        }
        true
    }
}

impl Drop for WasapiRenderer {
    fn drop(&mut self) {
        if self.started {
            unsafe {
                let _ = self.client.Stop();
            }
            self.started = false;
        }
    }
}

unsafe fn setup_audio_stream(reader: &IMFSourceReader) -> Option<(u32, WasapiRenderer)> {
    let audio_idx = MF_SOURCE_READER_FIRST_AUDIO_STREAM.0 as u32;
    let out_type: IMFMediaType = MFCreateMediaType().ok()?;
    let block_align = AUDIO_TARGET_CHANNELS * (AUDIO_TARGET_BITS / 8);
    out_type.SetGUID(&MF_MT_MAJOR_TYPE, &MFMediaType_Audio).ok()?;
    out_type.SetGUID(&MF_MT_SUBTYPE, &MFAudioFormat_PCM).ok()?;
    out_type.SetUINT32(&MF_MT_AUDIO_NUM_CHANNELS, AUDIO_TARGET_CHANNELS as u32).ok()?;
    out_type.SetUINT32(&MF_MT_AUDIO_SAMPLES_PER_SECOND, AUDIO_TARGET_RATE).ok()?;
    out_type.SetUINT32(&MF_MT_AUDIO_BITS_PER_SAMPLE, AUDIO_TARGET_BITS as u32).ok()?;
    out_type.SetUINT32(&MF_MT_AUDIO_BLOCK_ALIGNMENT, block_align as u32).ok()?;
    out_type
        .SetUINT32(
            &MF_MT_AUDIO_AVG_BYTES_PER_SECOND,
            AUDIO_TARGET_RATE * (block_align as u32),
        )
        .ok()?;

    if reader.SetCurrentMediaType(audio_idx, None, &out_type).is_err() {
        let _ = reader.SetStreamSelection(audio_idx, false);
        return None;
    }

    let cur = match reader.GetCurrentMediaType(audio_idx) {
        Ok(t) => t,
        Err(_) => {
            let _ = reader.SetStreamSelection(audio_idx, false);
            return None;
        }
    };
    let rate = cur.GetUINT32(&MF_MT_AUDIO_SAMPLES_PER_SECOND).unwrap_or(0);
    let ch = cur.GetUINT32(&MF_MT_AUDIO_NUM_CHANNELS).unwrap_or(0) as u16;
    let bits = cur.GetUINT32(&MF_MT_AUDIO_BITS_PER_SAMPLE).unwrap_or(0);
    if bits != 16 || rate == 0 || (ch != 1 && ch != 2) {
        let _ = reader.SetStreamSelection(audio_idx, false);
        return None;
    }

    match WasapiRenderer::create(rate, ch) {
        Some(renderer) => Some((audio_idx, renderer)),
        None => {
            let _ = reader.SetStreamSelection(audio_idx, false);
            None
        }
    }
}

fn current_virtual_pts_hns(base_wall: Instant, base_pts_hns: i64, speed: f32) -> i64 {
    let elapsed_hns = base_wall.elapsed().as_nanos() as f64 / 100.0;
    base_pts_hns.saturating_add((elapsed_hns * (speed as f64)) as i64)
}

fn run_player_thread(
    path: String,
    shared: Arc<PlayerShared>,
    preview_store: Arc<Mutex<PreviewFrameStore>>,
) {
    unsafe {
        let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
    }
    if ensure_mf_started().is_err() {
        shared.active.store(false, Ordering::Release);
        unsafe { CoUninitialize() };
        return;
    }

    let _ = (|| -> windows::core::Result<()> {
        unsafe {
            let mut attrs: Option<IMFAttributes> = None;
            MFCreateAttributes(&mut attrs, 2)?;
            let attrs = attrs.ok_or_else(windows::core::Error::from_thread)?;
            attrs.SetUINT32(&MF_READWRITE_ENABLE_HARDWARE_TRANSFORMS, 1)?;
            attrs.SetUINT32(&MF_SOURCE_READER_ENABLE_VIDEO_PROCESSING, 1)?;

            let url = HSTRING::from(path.as_str());
            let reader: IMFSourceReader = MFCreateSourceReaderFromURL(&url, &attrs)?;

            if let Ok(pv) = reader.GetPresentationAttribute(
                MF_SOURCE_READER_MEDIASOURCE.0 as u32,
                &MF_PD_DURATION,
            ) {
                let vt = pv.Anonymous.Anonymous.vt;
                let hns_u64 = if vt == VT_UI8 {
                    pv.Anonymous.Anonymous.Anonymous.uhVal
                } else if vt == VT_I8 {
                    pv.Anonymous.Anonymous.Anonymous.hVal.max(0) as u64
                } else {
                    0
                };
                if hns_u64 > 0 {
                    shared.dur_ms.store(hns_u64 / 10_000, Ordering::Release);
                }
            }

            let stream_idx_req = MF_SOURCE_READER_FIRST_VIDEO_STREAM.0 as u32;
            let out_type: IMFMediaType = MFCreateMediaType()?;
            out_type.SetGUID(&MF_MT_MAJOR_TYPE, &MFMediaType_Video)?;
            out_type.SetGUID(&MF_MT_SUBTYPE, &MFVideoFormat_RGB32)?;
            reader.SetCurrentMediaType(stream_idx_req, None, &out_type)?;

            let cur_type = reader.GetCurrentMediaType(stream_idx_req)?;
            let fs = cur_type.GetUINT64(&MF_MT_FRAME_SIZE).unwrap_or(0);
            let mut width = ((fs >> 32) as u32).max(16);
            let mut height = ((fs & 0xFFFF_FFFF) as u32).max(16);
            let (mut out_w, mut out_h) = (width, height);
            let mut row_bytes = (width as usize) * 4;
            let mut expected = row_bytes * (height as usize);
            let mut out_expected = (out_w as usize) * (out_h as usize) * 4;
            let mut default_stride = cur_type
                .GetUINT32(&MF_MT_DEFAULT_STRIDE)
                .map(|v| v as i32)
                .unwrap_or(row_bytes as i32);

            let mut audio_state = setup_audio_stream(&reader);
            let mut audio_eos = audio_state.is_none();

            shared.width.store(out_w, Ordering::Release);
            shared.height.store(out_h, Ordering::Release);
            shared.active.store(true, Ordering::Release);

            let mut rgba = vec![0u8; out_expected];
            let mut base_wall = Instant::now();
            let mut base_pts_hns: i64 = 0;
            let mut last_speed = f32::from_bits(shared.speed_bits.load(Ordering::Acquire));
            let mut eos = false;
            let mut force_render_one = false;
            let mut seek_empty_reads: u32 = 0;
            let mut pending_video: Option<(i64, IMFSample)> = None;

            while !shared.stop.load(Ordering::Acquire) {
                let speed = f32::from_bits(shared.speed_bits.load(Ordering::Acquire));
                let muted = shared.muted.load(Ordering::Acquire);
                if (speed - last_speed).abs() > 0.001 {
                    base_pts_hns = current_virtual_pts_hns(base_wall, base_pts_hns, last_speed);
                    base_wall = Instant::now();
                    last_speed = speed;
                }

                let seek_ms = shared.seek_req_ms.swap(-1, Ordering::AcqRel);
                if seek_ms >= 0 {
                    let dur_ms = shared.dur_ms.load(Ordering::Acquire) as i64;
                    let target_ms = if dur_ms > 0 { seek_ms.min(dur_ms) } else { seek_ms };
                    let target_hns = target_ms.saturating_mul(10_000);
                    let _ = reader.Flush(stream_idx_req);
                    if let Some((audio_idx, ref mut renderer)) = audio_state {
                        let _ = reader.Flush(audio_idx);
                        renderer.reset_and_clear();
                        audio_eos = false;
                    }
                    pending_video = None;
                    let pv = propvariant_i64(target_hns);
                    match reader.SetCurrentPosition(&GUID::zeroed(), &pv) {
                        Ok(()) => {
                            base_wall = Instant::now();
                            base_pts_hns = target_hns;
                            shared.pos_ms.store(target_ms as u64, Ordering::Release);
                            eos = false;
                            shared.eof.store(false, Ordering::Release);
                            force_render_one = true;
                            seek_empty_reads = 0;
                        }
                        Err(_) => {
                            let cur_pos = shared.pos_ms.load(Ordering::Acquire) as i64;
                            base_wall = Instant::now();
                            base_pts_hns = cur_pos.saturating_mul(10_000);
                            eos = false;
                            shared.eof.store(false, Ordering::Release);
                            force_render_one = false;
                            seek_empty_reads = 0;
                        }
                    }
                }

                if shared.step_req.swap(false, Ordering::AcqRel) {
                    if !eos || pending_video.is_some() {
                        force_render_one = true;
                        seek_empty_reads = 0;
                    }
                }

                let is_paused = shared.paused.load(Ordering::Acquire);
                if is_paused && !force_render_one {
                    if let Some((_, ref mut renderer)) = audio_state {
                        renderer.set_paused(true);
                    }
                    let cur_pos = shared.pos_ms.load(Ordering::Acquire) as i64;
                    base_wall = Instant::now();
                    base_pts_hns = cur_pos.saturating_mul(10_000);
                    thread::sleep(Duration::from_millis(16));
                    continue;
                }

                if eos && pending_video.is_none() {
                    force_render_one = false;
                    if let Some((_, ref mut renderer)) = audio_state {
                        renderer.set_paused(true);
                    }
                    shared.paused.store(true, Ordering::Release);
                    thread::sleep(Duration::from_millis(16));
                    continue;
                }

                if !is_paused {
                    let mut drop_audio = false;
                    if let Some((audio_idx, ref mut renderer)) = audio_state {
                        renderer.set_paused(false);
                        if !audio_eos && !force_render_one {
                            let target_samples = renderer.target_queue_samples();
                            let now_pts =
                                current_virtual_pts_hns(base_wall, base_pts_hns, last_speed);
                            for _ in 0..AUDIO_MAX_READS_PER_TICK {
                                if renderer.queued_samples() >= target_samples {
                                    break;
                                }
                                let mut a_stream = 0u32;
                                let mut a_flags = 0u32;
                                let mut a_ts = 0i64;
                                let mut a_sample = None;
                                let a_hr = reader.ReadSample(
                                    audio_idx,
                                    0,
                                    Some(&mut a_stream),
                                    Some(&mut a_flags),
                                    Some(&mut a_ts),
                                    Some(&mut a_sample),
                                );
                                if a_hr.is_err() || (a_flags & MF_SOURCE_READERF_ERROR) != 0 {
                                    audio_eos = true;
                                    break;
                                }
                                if (a_flags & MF_SOURCE_READERF_CURRENTMEDIATYPECHANGED) != 0 {
                                    if let Ok(cur) = reader.GetCurrentMediaType(audio_idx) {
                                        let rate = cur.GetUINT32(&MF_MT_AUDIO_SAMPLES_PER_SECOND).unwrap_or(0);
                                        let ch = cur.GetUINT32(&MF_MT_AUDIO_NUM_CHANNELS).unwrap_or(0) as u16;
                                        let bits = cur.GetUINT32(&MF_MT_AUDIO_BITS_PER_SAMPLE).unwrap_or(0);
                                        if bits != 16 || rate == 0 || (ch != 1 && ch != 2) {
                                            drop_audio = true;
                                            break;
                                        }
                                        if rate != renderer.sample_rate || ch as usize != renderer.channels {
                                            if let Some(new_renderer) = WasapiRenderer::create(rate, ch) {
                                                *renderer = new_renderer;
                                            } else {
                                                drop_audio = true;
                                                break;
                                            }
                                        }
                                    }
                                }
                                if (a_flags & MF_SOURCE_READERF_ENDOFSTREAM) != 0 {
                                    audio_eos = true;
                                    break;
                                }
                                if (a_flags & MF_SOURCE_READERF_STREAMTICK) != 0 && a_sample.is_none() {
                                    continue;
                                }
                                if let Some(s) = a_sample {
                                    if a_ts + 1_200_000 >= now_pts {
                                        if let Ok(buf) = s.ConvertToContiguousBuffer() {
                                            let mut ptr = std::ptr::null_mut();
                                            let mut len = 0u32;
                                            if buf.Lock(&mut ptr, None, Some(&mut len)).is_ok() {
                                                if !ptr.is_null() && len > 0 {
                                                    let bytes = std::slice::from_raw_parts(
                                                        ptr as *const u8,
                                                        len as usize,
                                                    );
                                                    renderer.push_bytes_i16_le(bytes);
                                                }
                                                let _ = buf.Unlock();
                                            }
                                        }
                                    }
                                } else {
                                    break;
                                }
                            }
                        }
                        if drop_audio || !renderer.pump(last_speed, muted) {
                            drop_audio = true;
                        }
                    }
                    if drop_audio {
                        audio_state = None;
                        audio_eos = true;
                    }
                }

                if pending_video.is_none() && !eos {
                    let mut stream_idx = 0u32;
                    let mut flags = 0u32;
                    let mut timestamp = 0i64;
                    let mut sample = None;
                    let hr = reader.ReadSample(
                        stream_idx_req,
                        0,
                        Some(&mut stream_idx),
                        Some(&mut flags),
                        Some(&mut timestamp),
                        Some(&mut sample),
                    );
                    if hr.is_err() || (flags & MF_SOURCE_READERF_ERROR) != 0 {
                        force_render_one = false;
                        seek_empty_reads = 0;
                        shared.paused.store(true, Ordering::Release);
                        continue;
                    }
                    if (flags & MF_SOURCE_READERF_CURRENTMEDIATYPECHANGED) != 0 {
                        if let Ok(new_type) = reader.GetCurrentMediaType(stream_idx_req) {
                            let new_fs = new_type.GetUINT64(&MF_MT_FRAME_SIZE).unwrap_or(0);
                            width = ((new_fs >> 32) as u32).max(16);
                            height = ((new_fs & 0xFFFF_FFFF) as u32).max(16);
                            out_w = width;
                            out_h = height;
                            row_bytes = (width as usize) * 4;
                            expected = row_bytes * (height as usize);
                            out_expected = (out_w as usize) * (out_h as usize) * 4;
                            default_stride = new_type
                                .GetUINT32(&MF_MT_DEFAULT_STRIDE)
                                .map(|v| v as i32)
                                .unwrap_or(row_bytes as i32);
                            if rgba.len() != out_expected {
                                rgba.resize(out_expected, 0);
                            }
                            shared.width.store(out_w, Ordering::Release);
                            shared.height.store(out_h, Ordering::Release);
                        }
                    }
                    if (flags & MF_SOURCE_READERF_ENDOFSTREAM) != 0 {
                        eos = true;
                        shared.eof.store(true, Ordering::Release);
                        shared.paused.store(true, Ordering::Release);
                        force_render_one = false;
                        seek_empty_reads = 0;
                        continue;
                    }
                    if (flags & MF_SOURCE_READERF_STREAMTICK) != 0 && sample.is_none() {
                        continue;
                    }
                    if let Some(s) = sample {
                        pending_video = Some((timestamp, s));
                    } else if force_render_one {
                        seek_empty_reads += 1;
                        if seek_empty_reads >= MAX_SEEK_EMPTY_READS {
                            force_render_one = false;
                            seek_empty_reads = 0;
                        }
                    }
                }

                if let Some((timestamp, _)) = pending_video.as_ref() {
                    let ts = *timestamp;
                    let now_pts = current_virtual_pts_hns(base_wall, base_pts_hns, last_speed);
                    if !force_render_one && ts > now_pts + 20_000 {
                        let diff_ms = ((ts - now_pts) / 10_000) as f64 / (last_speed as f64);
                        let wait_ms = diff_ms.clamp(1.0, 8.0) as u64;
                        thread::sleep(Duration::from_millis(wait_ms));
                        continue;
                    }

                    let Some((_, s)) = pending_video.take() else {
                        continue;
                    };
                    let cur_ms = (ts / 10_000).max(0);
                    shared.pos_ms.store(cur_ms as u64, Ordering::Release);

                    if force_render_one {
                        base_wall = Instant::now();
                        base_pts_hns = ts.max(0);
                    }

                    let mut rendered = false;
                    if let Ok(buf) = s.ConvertToContiguousBuffer() {
                        if let Ok(buf2d) = buf.cast::<IMF2DBuffer>() {
                            let mut ptr = std::ptr::null_mut();
                            let mut pitch = 0i32;
                            if buf2d.Lock2D(&mut ptr, &mut pitch).is_ok() {
                                let abs_pitch = pitch.unsigned_abs() as usize;
                                if !ptr.is_null() && abs_pitch >= row_bytes {
                                    copy_rgb32_to_rgba_scaled(
                                        ptr,
                                        pitch as isize,
                                        width as usize,
                                        height as usize,
                                        out_w as usize,
                                        out_h as usize,
                                        &mut rgba,
                                    );
                                    rendered = true;
                                }
                                let _ = buf2d.Unlock2D();
                            }
                        }

                        if !rendered {
                            let mut ptr = std::ptr::null_mut();
                            let mut len = 0u32;
                            if buf.Lock(&mut ptr, None, Some(&mut len)).is_ok() {
                                let stride_abs = default_stride.unsigned_abs() as usize;
                                let stride_ok = stride_abs >= row_bytes
                                    && (len as usize) >= stride_abs * (height as usize);
                                if !ptr.is_null() && (len as usize) >= expected {
                                    let (src_ptr, src_stride) = if stride_ok && default_stride < 0 {
                                        let last_row =
                                            ptr.add(stride_abs * ((height as usize) - 1));
                                        (last_row as *const u8, -(stride_abs as isize))
                                    } else if stride_ok {
                                        (ptr as *const u8, stride_abs as isize)
                                    } else {
                                        (ptr as *const u8, row_bytes as isize)
                                    };
                                    copy_rgb32_to_rgba_scaled(
                                        src_ptr,
                                        src_stride,
                                        width as usize,
                                        height as usize,
                                        out_w as usize,
                                        out_h as usize,
                                        &mut rgba,
                                    );
                                    rendered = true;
                                }
                                let _ = buf.Unlock();
                            }
                        }
                    }

                    if rendered {
                        let notify = preview_store
                            .lock()
                            .ok()
                            .and_then(|mut st| st.update(out_w, out_h, &rgba));
                        if let Some((cb, ctx)) = notify {
                            cb(ctx as *mut std::ffi::c_void);
                        }
                        if force_render_one {
                            force_render_one = false;
                            seek_empty_reads = 0;
                        }
                    } else if force_render_one {
                        seek_empty_reads += 1;
                        if seek_empty_reads >= MAX_SEEK_EMPTY_READS {
                            force_render_one = false;
                            seek_empty_reads = 0;
                        }
                    }
                }
            }
            drop(audio_state);
            Ok(())
        }
    })();

    shared.active.store(false, Ordering::Release);
    unsafe { CoUninitialize() };
}
