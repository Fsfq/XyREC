#![windows_subsystem = "windows"]

mod engine_bridge;

use std::cell::RefCell;
use std::rc::Rc;
use std::time::{Duration, Instant};

use i_slint_backend_winit::WinitWindowAccessor;
use slint::{ComponentHandle, Image, ModelRc, Rgba8Pixel, SharedPixelBuffer, SharedString, Timer, TimerMode, VecModel};

use engine_bridge as eng;
use eng::{RecordingConfig, RecordingEntry, SourcesSnapshot};

slint::include_modules!();

struct AppState {
    config: RecordingConfig,
    sources: SourcesSnapshot,
    recordings: Vec<RecordingEntry>,
    filter: i32,
    pending_delete_path: String,
    preview_buf: Vec<u8>,
    last_preview_seq: u64,
    last_error_seen: String,
    pending_saved_path: String,
    was_active: bool,
    toast_until: Option<Instant>,
}

fn sync_sources_to_ui(app: &AppWindow, st: &AppState) {
    let mut names: Vec<SharedString> = Vec::new();
    let mut sel_idx: i32 = 0;
    if st.config.mode == "display" {
        for (i, m) in st.sources.monitors.iter().enumerate() {
            names.push(SharedString::from(format!("{} ({}×{})", m.name, m.width, m.height)));
            if m.id == st.config.target_id {
                sel_idx = i as i32;
            }
        }
    } else if st.config.mode == "window" {
        for (i, w) in st.sources.windows.iter().enumerate() {
            names.push(SharedString::from(w.title.clone()));
            if w.id == st.config.target_id {
                sel_idx = i as i32;
            }
        }
    }
    app.set_source_names(ModelRc::new(VecModel::from(names)));
    app.set_selected_source_idx(sel_idx);
}

fn sync_recordings_to_ui(app: &AppWindow, st: &AppState) {
    let items: Vec<RecordingItem> = st
        .recordings
        .iter()
        .filter(|e| match st.filter {
            1 => e.is_video(),
            2 => e.is_audio(),
            3 => e.is_image(),
            _ => true,
        })
        .map(|e| RecordingItem {
            path: SharedString::from(e.path.clone()),
            filename: SharedString::from(e.filename.clone()),
            meta: SharedString::from(format!(
                "{}   {}",
                eng::format_bytes(e.size_bytes),
                eng::format_duration_ms(e.duration_ms)
            )),
        })
        .collect();
    app.set_recordings(ModelRc::new(VecModel::from(items)));
}

fn sync_config_to_ui(app: &AppWindow, cfg: &RecordingConfig) {
    app.set_capture_mode(SharedString::from(cfg.mode.clone()));
    app.set_preview_quality(SharedString::from(cfg.preview_quality.clone()));
    app.set_fps(cfg.fps as i32);
    app.set_resolution_idx(match cfg.resolution.as_str() {
        "p1440" => 1,
        "p1080" => 2,
        "p720" => 3,
        _ => 0,
    });
    app.set_sys_audio(cfg.record_system_audio);
    app.set_sys_vol(cfg.system_volume);
    app.set_mic_audio(cfg.record_mic);
    app.set_mic_vol(cfg.mic_volume);
    app.set_bitrate_mbps((cfg.bitrate_kbps / 1000) as i32);
    app.set_hw_encoder(cfg.hardware_encoder);
    app.set_capture_cursor(cfg.capture_cursor);
    app.set_borderless(cfg.borderless_capture);
    app.set_exclude_capture(cfg.exclude_from_capture);
    app.set_output_dir(SharedString::from(if cfg.output_dir.is_empty() {
        "Папка по умолчанию".to_string()
    } else {
        cfg.output_dir.clone()
    }));
}

fn show_toast(app: &AppWindow, st: &mut AppState, msg: impl Into<String>) {
    let m = msg.into();
    app.set_toast_text(SharedString::from(m));
    st.toast_until = Some(Instant::now() + Duration::from_secs(3));
}

fn main() -> Result<(), slint::PlatformError> {
    eng::init();

    let mut config = eng::get_config();
    let sources = eng::get_sources();
    if config.mode == "display" && config.target_id == 0 && !sources.monitors.is_empty() {
        let primary = sources
            .monitors
            .iter()
            .find(|m| m.is_primary)
            .unwrap_or(&sources.monitors[0]);
        config.target_id = primary.id;
        eng::set_config(&config);
    }
    let recordings = eng::list_recordings();

    let state = Rc::new(RefCell::new(AppState {
        config,
        sources,
        recordings,
        filter: 0,
        pending_delete_path: String::new(),
        preview_buf: Vec::new(),
        last_preview_seq: 0,
        last_error_seen: String::new(),
        pending_saved_path: String::new(),
        was_active: false,
        toast_until: None,
    }));

    let app = AppWindow::new()?;
    {
        let st = state.borrow();
        sync_config_to_ui(&app, &st.config);
        sync_sources_to_ui(&app, &st);
        sync_recordings_to_ui(&app, &st);
    }

    // Window controls
    {
        let w = app.as_weak();
        app.on_drag_window(move || {
            if let Some(a) = w.upgrade() {
                a.window().with_winit_window(|ww| {
                    let _ = ww.drag_window();
                });
            }
        });
    }
    {
        let w = app.as_weak();
        app.on_minimize_window(move || {
            if let Some(a) = w.upgrade() {
                a.window().set_minimized(true);
            }
        });
    }
    {
        let w = app.as_weak();
        app.on_maximize_window(move || {
            if let Some(a) = w.upgrade() {
                let m = a.window().is_maximized();
                a.window().set_maximized(!m);
            }
        });
    }
    {
        let w = app.as_weak();
        app.on_close_window(move || {
            if let Some(a) = w.upgrade() {
                let _ = a.hide();
            }
        });
    }

    // Studio callbacks
    {
        let w = app.as_weak();
        let st_rc = Rc::clone(&state);
        app.on_mode_changed(move |mode| {
            let Some(a) = w.upgrade() else { return };
            let mut st = st_rc.borrow_mut();
            st.config.mode = mode.to_string();
            if st.config.mode == "display" && !st.sources.monitors.is_empty() {
                let p = st.sources.monitors.iter().find(|m| m.is_primary).unwrap_or(&st.sources.monitors[0]);
                st.config.target_id = p.id;
            } else if st.config.mode == "window" {
                st.sources = eng::get_sources();
                st.config.target_id = st.sources.windows.first().map(|x| x.id).unwrap_or(0);
            }
            eng::set_config(&st.config);
            a.set_capture_mode(mode);
            sync_sources_to_ui(&a, &st);
        });
    }
    {
        let w = app.as_weak();
        let st_rc = Rc::clone(&state);
        app.on_preview_quality_changed(move |pq| {
            let Some(a) = w.upgrade() else { return };
            let mut st = st_rc.borrow_mut();
            st.config.preview_quality = pq.to_string();
            eng::set_config(&st.config);
            a.set_preview_quality(pq);
        });
    }
    {
        let w = app.as_weak();
        app.on_toggle_preview(move || {
            if let Some(a) = w.upgrade() {
                let next = !a.get_preview_enabled();
                a.set_preview_enabled(next);
                eng::set_preview_enabled(next);
            }
        });
    }
    {
        let w = app.as_weak();
        let st_rc = Rc::clone(&state);
        app.on_refresh_sources(move || {
            if let Some(a) = w.upgrade() {
                let mut st = st_rc.borrow_mut();
                st.sources = eng::get_sources();
                sync_sources_to_ui(&a, &st);
            }
        });
    }
    {
        let st_rc = Rc::clone(&state);
        app.on_source_selected(move |idx| {
            let mut st = st_rc.borrow_mut();
            let i = idx as usize;
            if st.config.mode == "display" {
                if let Some(m) = st.sources.monitors.get(i) {
                    st.config.target_id = m.id;
                }
            } else if st.config.mode == "window" {
                if let Some(win) = st.sources.windows.get(i) {
                    st.config.target_id = win.id;
                }
            }
            eng::set_config(&st.config);
        });
    }
    {
        let st_rc = Rc::clone(&state);
        app.on_fps_changed(move |fps| {
            let mut st = st_rc.borrow_mut();
            st.config.fps = fps.clamp(15, 240) as u32;
            eng::set_config(&st.config);
        });
    }
    {
        let st_rc = Rc::clone(&state);
        app.on_resolution_changed(move |idx| {
            let mut st = st_rc.borrow_mut();
            st.config.resolution = match idx {
                1 => "p1440",
                2 => "p1080",
                3 => "p720",
                _ => "native",
            }
            .to_string();
            eng::set_config(&st.config);
        });
    }
    {
        let w = app.as_weak();
        let st_rc = Rc::clone(&state);
        app.on_audio_changed(move || {
            let Some(a) = w.upgrade() else { return };
            let mut st = st_rc.borrow_mut();
            st.config.record_system_audio = a.get_sys_audio();
            st.config.system_volume = a.get_sys_vol();
            st.config.record_mic = a.get_mic_audio();
            st.config.mic_volume = a.get_mic_vol();
            eng::set_config(&st.config);
        });
    }

    // Recording & Screenshot
    {
        let w = app.as_weak();
        let st_rc = Rc::clone(&state);
        app.on_toggle_recording(move || {
            let Some(a) = w.upgrade() else { return };
            let mut st = st_rc.borrow_mut();
            let tel = eng::get_telemetry();
            if tel.is_active() {
                st.pending_saved_path = eng::stop_recording();
            } else if let Err(e) = eng::start_recording() {
                show_toast(&a, &mut st, e);
            }
        });
    }
    app.on_toggle_pause(move || {
        let tel = eng::get_telemetry();
        if tel.is_active() {
            eng::pause_recording(!tel.is_paused());
        }
    });
    {
        let w = app.as_weak();
        let st_rc = Rc::clone(&state);
        app.on_take_screenshot(move || {
            let Some(a) = w.upgrade() else { return };
            let mut st = st_rc.borrow_mut();
            match eng::take_screenshot() {
                Ok(p) => {
                    let name = p.rsplit('\\').next().unwrap_or(&p);
                    show_toast(&a, &mut st, format!("Скриншот (в буфере): {name}"));
                    st.recordings = eng::list_recordings();
                    sync_recordings_to_ui(&a, &st);
                }
                Err(e) => show_toast(&a, &mut st, e),
            }
        });
    }

    // Library
    {
        let w = app.as_weak();
        let st_rc = Rc::clone(&state);
        app.on_open_folder(move || {
            let Some(a) = w.upgrade() else { return };
            let mut st = st_rc.borrow_mut();
            if !eng::open_path(&st.config.output_dir) {
                show_toast(&a, &mut st, "Не удалось открыть папку");
            }
        });
    }
    {
        let w = app.as_weak();
        let st_rc = Rc::clone(&state);
        app.on_refresh_recordings(move || {
            if let Some(a) = w.upgrade() {
                let mut st = st_rc.borrow_mut();
                st.recordings = eng::list_recordings();
                sync_recordings_to_ui(&a, &st);
            }
        });
    }
    {
        let w = app.as_weak();
        let st_rc = Rc::clone(&state);
        app.on_filter_changed(move |f| {
            if let Some(a) = w.upgrade() {
                let mut st = st_rc.borrow_mut();
                st.filter = f;
                a.set_library_filter(f);
                sync_recordings_to_ui(&a, &st);
            }
        });
    }
    app.on_open_recording(move |p| {
        eng::open_path(p.as_str());
    });
    app.on_reveal_recording(move |p| {
        eng::reveal_in_explorer(p.as_str());
    });
    {
        let w = app.as_weak();
        let st_rc = Rc::clone(&state);
        app.on_ask_delete_recording(move |path, name| {
            if let Some(a) = w.upgrade() {
                st_rc.borrow_mut().pending_delete_path = path.to_string();
                a.set_delete_filename(name);
                a.set_show_delete_modal(true);
            }
        });
    }
    {
        let w = app.as_weak();
        let st_rc = Rc::clone(&state);
        app.on_cancel_delete(move || {
            if let Some(a) = w.upgrade() {
                a.set_show_delete_modal(false);
            }
            st_rc.borrow_mut().pending_delete_path.clear();
        });
    }
    {
        let w = app.as_weak();
        let st_rc = Rc::clone(&state);
        app.on_confirm_delete(move || {
            let Some(a) = w.upgrade() else { return };
            let mut st = st_rc.borrow_mut();
            let path = std::mem::take(&mut st.pending_delete_path);
            a.set_show_delete_modal(false);
            if !path.is_empty() && eng::delete_recording(&path) {
                show_toast(&a, &mut st, "Файл удалён");
                st.recordings = eng::list_recordings();
                sync_recordings_to_ui(&a, &st);
            } else {
                show_toast(&a, &mut st, "Не удалось удалить файл");
            }
        });
    }

    // Settings
    {
        let w = app.as_weak();
        let st_rc = Rc::clone(&state);
        app.on_settings_changed(move || {
            let Some(a) = w.upgrade() else { return };
            let mut st = st_rc.borrow_mut();
            st.config.bitrate_kbps = (a.get_bitrate_mbps().clamp(2, 100) as u32) * 1000;
            st.config.hardware_encoder = a.get_hw_encoder();
            st.config.capture_cursor = a.get_capture_cursor();
            st.config.borderless_capture = a.get_borderless();
            st.config.exclude_from_capture = a.get_exclude_capture();
            eng::set_config(&st.config);
        });
    }
    {
        let w = app.as_weak();
        let st_rc = Rc::clone(&state);
        app.on_pick_folder(move || {
            let Some(a) = w.upgrade() else { return };
            let chosen = eng::pick_output_folder();
            if !chosen.is_empty() {
                let mut st = st_rc.borrow_mut();
                st.config.output_dir = chosen.clone();
                eng::set_config(&st.config);
                a.set_output_dir(SharedString::from(chosen));
                st.recordings = eng::list_recordings();
                sync_recordings_to_ui(&a, &st);
            }
        });
    }

    // Poll timer (60ms)
    let timer = Timer::default();
    {
        let w = app.as_weak();
        let st_rc = Rc::clone(&state);
        timer.start(TimerMode::Repeated, Duration::from_millis(60), move || {
            let Some(a) = w.upgrade() else { return };
            let mut st = st_rc.borrow_mut();

            if st.toast_until.is_some_and(|u| Instant::now() >= u) {
                st.toast_until = None;
                a.set_toast_text(SharedString::default());
            }

            let tel = eng::get_telemetry();
            a.set_title_telemetry(SharedString::from(format!(
                "{:.1}% CPU   {:.0} МБ   {:.1} ГБ свободно",
                tel.process_cpu_pct, tel.process_ram_mb, tel.disk_free_gb
            )));
            a.set_is_active(tel.is_active());
            a.set_is_paused(tel.is_paused());
            a.set_system_peak(tel.system_peak);
            a.set_mic_peak(tel.mic_peak);

            let status = if tel.is_active() {
                format!(
                    "{}   {}   {:.0} FPS   {}",
                    eng::format_duration_ms(tel.elapsed_ms),
                    tel.encoder_label,
                    tel.current_fps,
                    eng::format_bytes(tel.file_size_bytes)
                )
            } else if st.config.mode == "audio_only" {
                format!(
                    "{}   {} кбит/с",
                    st.config.audio_only_format.to_uppercase(),
                    st.config.audio_bitrate_kbps
                )
            } else {
                format!(
                    "{} FPS   {}   {} Мбит/с",
                    st.config.fps,
                    st.config.codec.to_uppercase(),
                    st.config.bitrate_kbps / 1000
                )
            };
            a.set_transport_status(SharedString::from(status));

            if st.was_active && !tel.is_active() {
                st.recordings = eng::list_recordings();
                sync_recordings_to_ui(&a, &st);
                let saved = if !st.pending_saved_path.is_empty() {
                    std::mem::take(&mut st.pending_saved_path)
                } else {
                    tel.output_path.clone()
                };
                if !saved.is_empty() && tel.last_error.is_empty() {
                    let name = saved.rsplit('\\').next().unwrap_or(&saved);
                    show_toast(&a, &mut st, format!("Сохранено: {name}"));
                }
            }
            st.was_active = tel.is_active();

            if !tel.last_error.is_empty() && tel.last_error != st.last_error_seen {
                st.last_error_seen = tel.last_error.clone();
                show_toast(&a, &mut st, tel.last_error.clone());
            } else if tel.last_error.is_empty() {
                st.last_error_seen.clear();
            }

            if a.get_preview_enabled()
                && st.config.mode != "audio_only"
                && tel.preview_seq != st.last_preview_seq
            {
                if let Some((pw, ph)) = eng::copy_preview_rgba(&mut st.preview_buf) {
                    st.last_preview_seq = tel.preview_seq;
                    let len = (pw as usize) * (ph as usize) * 4;
                    if st.preview_buf.len() >= len {
                        let px = SharedPixelBuffer::<Rgba8Pixel>::clone_from_slice(
                            &st.preview_buf[..len],
                            pw,
                            ph,
                        );
                        a.set_preview_image(Image::from_rgba8(px));
                        a.set_has_preview(true);
                    }
                }
            }

            match tel.pending_hotkey {
                1 => {
                    if tel.is_active() {
                        st.pending_saved_path = eng::stop_recording();
                    } else if let Err(e) = eng::start_recording() {
                        show_toast(&a, &mut st, e);
                    }
                }
                2 if tel.is_active() => eng::pause_recording(!tel.is_paused()),
                3 => {
                    if let Ok(p) = eng::take_screenshot() {
                        let name = p.rsplit('\\').next().unwrap_or(&p);
                        show_toast(&a, &mut st, format!("Скриншот (в буфере): {name}"));
                        st.recordings = eng::list_recordings();
                        sync_recordings_to_ui(&a, &st);
                    }
                }
                _ => {}
            }
        });
    }

    let res = app.run();
    eng::shutdown();
    res
}
