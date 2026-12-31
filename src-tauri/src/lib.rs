mod autostart;
mod desktop;
mod library;
mod models;
mod monitors;
mod mpv;
mod shader_engine;

use chrono::Local;
use desktop::DesktopHostManager;
use library::LibraryStore;
use models::{
    builtin_shader_scenes, AppConfig, EngineStatus, MonitorInfo, MonitorStatus, OcclusionMode,
    ShaderSceneInfo, WallpaperItem,
};
use mpv::MpvManager;
use shader_engine::{ShaderEngine, ShaderTarget};
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::Duration;
use tauri::menu::{Menu, MenuItem};
use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
use tauri::{AppHandle, Manager, RunEvent, State, WebviewUrl, WebviewWindowBuilder};

struct EngineCore {
    store: LibraryStore,
    config: AppConfig,
    desktop: DesktopHostManager,
    shader: ShaderEngine,
    mpv: MpvManager,
    monitors: Vec<MonitorInfo>,
    covered_flags: Vec<bool>,
    global_paused: bool,
    quitting: bool,
}

impl EngineCore {
    fn new() -> Result<Self, String> {
        let store = LibraryStore::init()?;
        let config = store.load_config();
        let monitors = monitors::enumerate_monitors();
        let covered_flags = vec![false; monitors.len()];

        Ok(Self {
            store,
            config,
            desktop: DesktopHostManager::new(),
            shader: ShaderEngine::new(),
            mpv: MpvManager::new(),
            monitors,
            covered_flags,
            global_paused: false,
            quitting: false,
        })
    }

    fn refresh_monitors(&mut self) {
        self.monitors = monitors::enumerate_monitors();
        if self.covered_flags.len() != self.monitors.len() {
            self.covered_flags = vec![false; self.monitors.len()];
        }
    }

    fn apply_wallpaper_internal(
        &mut self,
        wallpaper_id: &str,
        monitor_index: Option<usize>,
    ) -> Result<(), String> {
        self.refresh_monitors();
        let hosts = self.desktop.ensure_hosts(&self.monitors)?;

        let target_indices: Vec<usize> = match monitor_index {
            Some(idx) if !self.config.same_on_all_monitors => vec![idx],
            _ => self.monitors.iter().map(|m| m.index).collect(),
        };

        // Case 1: Built-in infinite GPU Shader scene ("shader:<name>")
        if let Some(scene) = builtin_shader_scenes()
            .into_iter()
            .find(|s| s.id == wallpaper_id)
        {
            for idx in target_indices {
                self.mpv.stop_monitor(idx);
                if let (Some(&hwnd), Some(mon)) = (
                    hosts.get(&idx),
                    self.monitors.iter().find(|m| m.index == idx),
                ) {
                    self.shader.start_on_monitor(
                        idx,
                        hwnd,
                        mon.width.max(1) as u32,
                        mon.height.max(1) as u32,
                        ShaderTarget::Scene {
                            scene_id: scene.scene_num,
                        },
                        self.config.eco_fps_cap,
                        self.config.playback_speed,
                    )?;
                    self.config
                        .monitor_wallpapers
                        .insert(idx, wallpaper_id.to_string());
                }
            }
            self.global_paused = false;
            self.store.save_config(&self.config)?;
            return Ok(());
        }

        // Case 2: Local Live Image (wgpu + infinite overlay) or Local Video (mpv)
        let library = self.store.load_library();
        let item = library
            .iter()
            .find(|w| w.id == wallpaper_id)
            .ok_or_else(|| "Fondo no encontrado.".to_string())?
            .clone();

        if item.media_type == "image" {
            for idx in target_indices {
                self.mpv.stop_monitor(idx);
                if let (Some(&hwnd), Some(mon)) = (
                    hosts.get(&idx),
                    self.monitors.iter().find(|m| m.index == idx),
                ) {
                    self.shader.start_on_monitor(
                        idx,
                        hwnd,
                        mon.width.max(1) as u32,
                        mon.height.max(1) as u32,
                        ShaderTarget::LiveImage {
                            image_path: PathBuf::from(&item.file_path),
                            overlay_id: item.overlay_id,
                        },
                        self.config.eco_fps_cap,
                        self.config.playback_speed,
                    )?;
                    self.config
                        .monitor_wallpapers
                        .insert(idx, item.id.clone());
                }
            }
        } else {
            let mpv_exe = MpvManager::find_mpv_executable(self.config.mpv_path.as_deref())
                .ok_or_else(|| {
                    "Para videos locales (.mp4/.webm) instala mpv (`winget install shinchiro.mpv`). Las escenas GPU e Imágenes Vivas funcionan sin mpv."
                        .to_string()
                })?;

            for idx in target_indices {
                self.shader.stop_monitor(idx);
                if let Some(&hwnd) = hosts.get(&idx) {
                    self.mpv.play_on_monitor(
                        idx,
                        hwnd,
                        &mpv_exe,
                        &item.file_path,
                        false,
                        None,
                        self.config.eco_fps_cap,
                        self.config.muted,
                        self.config.volume,
                        self.config.playback_speed,
                    )?;
                    self.config
                        .monitor_wallpapers
                        .insert(idx, item.id.clone());
                }
            }
        }

        self.global_paused = false;
        self.store.save_config(&self.config)?;
        Ok(())
    }

    fn all_candidate_ids(&self) -> Vec<String> {
        let mut ids: Vec<String> = builtin_shader_scenes()
            .into_iter()
            .map(|s| s.id)
            .collect();
        for item in self.store.load_library() {
            ids.push(item.id);
        }
        ids
    }

    fn restore_saved_wallpapers(&mut self) {
        self.refresh_monitors();

        // Check daily random first!
        let today = Local::now().format("%Y-%m-%d").to_string();
        if self.config.daily_random
            && self.config.last_random_date.as_deref() != Some(today.as_str())
        {
            if self.randomize_now().is_ok() {
                return;
            }
        }

        if self.config.monitor_wallpapers.is_empty() {
            // Default out-of-the-box infinite calming scene!
            let _ = self.apply_wallpaper_internal("shader:aurora", None);
            return;
        }

        let assignments = self.config.monitor_wallpapers.clone();
        if self.config.same_on_all_monitors {
            if let Some(wid) = assignments.get(&0).or_else(|| assignments.values().next()) {
                if self.apply_wallpaper_internal(wid, None).is_err() {
                    let _ = self.apply_wallpaper_internal("shader:aurora", None);
                }
            }
        } else {
            for mon in self.monitors.clone() {
                if let Some(wid) = assignments.get(&mon.index) {
                    let _ = self.apply_wallpaper_internal(wid, Some(mon.index));
                }
            }
        }
    }

    fn randomize_now(&mut self) -> Result<String, String> {
        let all_ids = self.all_candidate_ids();
        let current_id = self.config.monitor_wallpapers.get(&0).map(|s| s.as_str());
        let picked_id = LibraryStore::pick_random_id(&all_ids, current_id)
            .ok_or_else(|| "No hay escenas disponibles.".to_string())?;

        self.apply_wallpaper_internal(&picked_id, None)?;
        self.config.last_random_date = Some(Local::now().format("%Y-%m-%d").to_string());
        let _ = self.store.save_config(&self.config);
        Ok(picked_id)
    }

    fn tick_health_and_heal(&mut self) {
        if self.global_paused || self.config.monitor_wallpapers.is_empty() {
            return;
        }

        let prev_count = self.monitors.len();
        self.refresh_monitors();
        if self.monitors.is_empty() {
            return;
        }

        // If monitor topology changed or Explorer recreated Progman/WorkerW, rebuild hosts & restore
        if self.monitors.len() != prev_count || !self.desktop.hosts_healthy(&self.monitors) {
            self.mpv.stop_all();
            self.shader.stop_all();
            self.desktop.destroy_hosts();
            self.restore_saved_wallpapers();
            return;
        }

        // Check if any monitor's assigned wallpaper player died silently (e.g. after boot/sleep)
        let library = self.store.load_library();
        let assignments = self.config.monitor_wallpapers.clone();
        let monitors_snapshot = self.monitors.clone();

        for mon in monitors_snapshot {
            let wid = if self.config.same_on_all_monitors {
                assignments.get(&0).or_else(|| assignments.values().next())
            } else {
                assignments.get(&mon.index)
            };
            let Some(wid) = wid else { continue };

            let is_video = library
                .iter()
                .find(|w| &w.id == wid)
                .map(|w| w.media_type == "video")
                .unwrap_or(false);

            if is_video && !self.mpv.is_alive(mon.index) {
                let _ = self.apply_wallpaper_internal(wid, Some(mon.index));
            }
        }
    }

    fn tick_occlusion(&mut self) {
        if self.monitors.is_empty() {
            return;
        }
        if self.global_paused {
            for m in &self.monitors {
                self.shader.set_paused(m.index, true);
                self.mpv.set_paused(m.index, true);
            }
            return;
        }

        let covered = monitors::detect_covered_monitors(&self.monitors);
        self.covered_flags = covered.clone();

        match self.config.occlusion_mode {
            OcclusionMode::AlwaysPlay => {
                for m in &self.monitors {
                    self.shader.set_paused(m.index, false);
                    self.mpv.set_paused(m.index, false);
                }
            }
            OcclusionMode::PauseCoveredMonitor => {
                for (i, m) in self.monitors.iter().enumerate() {
                    let is_cov = covered.get(i).copied().unwrap_or(false);
                    self.shader.set_paused(m.index, is_cov);
                    self.mpv.set_paused(m.index, is_cov);
                }
            }
            OcclusionMode::PauseAllOnFullscreen => {
                let any_cov = covered.iter().any(|&c| c);
                for m in &self.monitors {
                    self.shader.set_paused(m.index, any_cov);
                    self.mpv.set_paused(m.index, any_cov);
                }
            }
        }
    }

    fn status(&self) -> EngineStatus {
        let mpv_found = MpvManager::find_mpv_executable(self.config.mpv_path.as_deref()).is_some();
        let monitor_statuses = self
            .monitors
            .iter()
            .enumerate()
            .map(|(i, info)| MonitorStatus {
                info: info.clone(),
                wallpaper_id: self.config.monitor_wallpapers.get(&info.index).cloned(),
                is_playing: self.shader.is_playing(info.index) || self.mpv.is_playing(info.index),
                is_covered: self.covered_flags.get(i).copied().unwrap_or(false),
            })
            .collect();

        EngineStatus {
            gpu_ready: true,
            mpv_found,
            monitors: monitor_statuses,
            global_paused: self.global_paused,
        }
    }
}

type SharedEngine = Arc<Mutex<EngineCore>>;

fn open_or_focus_panel(app: &AppHandle) {
    if let Some(win) = app.get_webview_window("main") {
        let _ = win.show();
        let _ = win.unminimize();
        let _ = win.set_focus();
        return;
    }

    // Recreate panel on demand (0 MB WebView2 RAM while closed!)
    let _ = WebviewWindowBuilder::new(app, "main", WebviewUrl::App("index.html".into()))
        .title("CalmWall")
        .inner_size(1080.0, 720.0)
        .min_inner_size(820.0, 560.0)
        .center()
        .resizable(true)
        .build();
}

#[tauri::command]
fn get_shader_scenes() -> Vec<ShaderSceneInfo> {
    builtin_shader_scenes()
}

#[tauri::command]
fn get_status(state: State<'_, SharedEngine>) -> Result<EngineStatus, String> {
    let mut engine = state.lock().map_err(|_| "Lock error".to_string())?;
    engine.refresh_monitors();
    Ok(engine.status())
}

#[tauri::command]
fn get_config(state: State<'_, SharedEngine>) -> Result<AppConfig, String> {
    let engine = state.lock().map_err(|_| "Lock error".to_string())?;
    Ok(engine.config.clone())
}

#[tauri::command]
fn update_config(state: State<'_, SharedEngine>, new_config: AppConfig) -> Result<AppConfig, String> {
    let mut engine = state.lock().map_err(|_| "Lock error".to_string())?;

    let autostart_changed = engine.config.autostart != new_config.autostart;
    if autostart_changed {
        autostart::set_autostart(new_config.autostart)?;
    }

    engine.config = new_config.clone();
    engine.store.save_config(&engine.config)?;

    let fps = engine.config.eco_fps_cap;
    let speed = engine.config.playback_speed;
    let muted = engine.config.muted;
    let volume = engine.config.volume;

    engine.shader.update_params(fps, speed);
    engine.mpv.update_playback_props(muted, volume, speed);
    engine.tick_occlusion();

    Ok(engine.config.clone())
}

#[tauri::command]
fn get_library(state: State<'_, SharedEngine>) -> Result<Vec<WallpaperItem>, String> {
    let engine = state.lock().map_err(|_| "Lock error".to_string())?;
    let mut items = engine.store.load_library();
    let mpv_exe = MpvManager::find_mpv_executable(engine.config.mpv_path.as_deref());

    let mut changed = false;
    for item in &mut items {
        let needs_thumb = item
            .thumbnail_path
            .as_deref()
            .map(|p| !std::path::Path::new(p).is_file())
            .unwrap_or(true);

        if needs_thumb {
            let generated = if item.media_type == "image" {
                engine
                    .store
                    .generate_image_thumbnail(&item.id, &item.file_path)
            } else if let Some(ref exe) = mpv_exe {
                engine
                    .store
                    .generate_video_thumbnail(exe, &item.id, &item.file_path)
            } else {
                None
            };
            if let Some(t) = generated {
                item.thumbnail_path = Some(t);
                changed = true;
            }
        }
    }

    if changed {
        // Save without inline base64 so library.json stays tiny
        let _ = engine.store.save_library(&items);
    }

    // Populate inline base64 data URLs in memory for guaranteed WebView rendering
    for item in &mut items {
        if let Some(ref tp) = item.thumbnail_path {
            item.thumbnail_data_url = LibraryStore::read_thumbnail_data_url(tp);
        }
    }

    Ok(items)
}

#[tauri::command]
fn import_local_media_dialog(state: State<'_, SharedEngine>) -> Result<Vec<WallpaperItem>, String> {
    let files = rfd::FileDialog::new()
        .set_title("Seleccionar fotos o videos (puedes elegir varios a la vez)")
        .add_filter(
            "Imágenes y videos",
            &["jpg", "jpeg", "png", "webp", "mp4", "webm", "mkv", "mov"],
        )
        .pick_files();

    let Some(paths) = files else {
        return Ok(Vec::new());
    };

    let engine = state.lock().map_err(|_| "Lock error".to_string())?;
    let mut imported = Vec::new();
    for path in paths {
        if let Ok(item) = engine.store.import_local_media(&path) {
            imported.push(item);
        }
    }
    Ok(imported)
}

#[tauri::command]
fn set_image_overlay(
    state: State<'_, SharedEngine>,
    id: String,
    overlay_id: u32,
) -> Result<EngineStatus, String> {
    let mut engine = state.lock().map_err(|_| "Lock error".to_string())?;
    engine.store.update_item_overlay(&id, overlay_id)?;

    // Re-apply immediately if this Live Image is currently active on any monitor
    let active_monitors: Vec<usize> = engine
        .config
        .monitor_wallpapers
        .iter()
        .filter_map(|(&idx, wid)| if wid == &id { Some(idx) } else { None })
        .collect();

    if !active_monitors.is_empty() {
        if engine.config.same_on_all_monitors {
            let _ = engine.apply_wallpaper_internal(&id, None);
        } else {
            for idx in active_monitors {
                let _ = engine.apply_wallpaper_internal(&id, Some(idx));
            }
        }
    }

    Ok(engine.status())
}

#[tauri::command]
fn delete_wallpaper(state: State<'_, SharedEngine>, id: String) -> Result<(), String> {
    let mut engine = state.lock().map_err(|_| "Lock error".to_string())?;
    let affected: Vec<usize> = engine
        .config
        .monitor_wallpapers
        .iter()
        .filter_map(|(&idx, wid)| if wid == &id { Some(idx) } else { None })
        .collect();
    for idx in affected {
        engine.shader.stop_monitor(idx);
        engine.mpv.stop_monitor(idx);
        engine.config.monitor_wallpapers.remove(&idx);
    }
    engine.store.remove_wallpaper(&id)?;
    let _ = engine.store.save_config(&engine.config);
    Ok(())
}

#[tauri::command]
fn apply_wallpaper(
    state: State<'_, SharedEngine>,
    wallpaper_id: String,
    monitor_index: Option<usize>,
) -> Result<EngineStatus, String> {
    let mut engine = state.lock().map_err(|_| "Lock error".to_string())?;
    engine.apply_wallpaper_internal(&wallpaper_id, monitor_index)?;
    Ok(engine.status())
}

#[tauri::command]
fn stop_all_wallpapers(state: State<'_, SharedEngine>) -> Result<EngineStatus, String> {
    let mut engine = state.lock().map_err(|_| "Lock error".to_string())?;
    engine.shader.stop_all();
    engine.mpv.stop_all();
    engine.config.monitor_wallpapers.clear();
    let _ = engine.store.save_config(&engine.config);
    Ok(engine.status())
}

#[tauri::command]
fn toggle_global_pause(state: State<'_, SharedEngine>) -> Result<EngineStatus, String> {
    let mut engine = state.lock().map_err(|_| "Lock error".to_string())?;
    engine.global_paused = !engine.global_paused;
    engine.tick_occlusion();
    Ok(engine.status())
}

#[tauri::command]
fn randomize_wallpaper(state: State<'_, SharedEngine>) -> Result<String, String> {
    let mut engine = state.lock().map_err(|_| "Lock error".to_string())?;
    engine.randomize_now()
}

#[tauri::command]
fn open_resource_site(url: String) -> Result<(), String> {
    // Allowlist of safe, curated free wallpaper galleries only
    const ALLOWED_PREFIXES: &[&str] = &[
        "https://motionbgs.com/",
        "https://moewalls.com/",
        "https://www.pexels.com/",
        "https://pixabay.com/",
        "https://wallhaven.cc/",
        "https://unsplash.com/",
    ];
    if !ALLOWED_PREFIXES.iter().any(|p| url.starts_with(p)) {
        return Err("Enlace no permitido.".to_string());
    }

    #[cfg(windows)]
    {
        use windows::core::{w, PCWSTR};
        use windows::Win32::Foundation::HWND;
        use windows::Win32::UI::Shell::ShellExecuteW;
        use windows::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;

        let mut wide: Vec<u16> = url.encode_utf16().collect();
        wide.push(0);
        unsafe {
            ShellExecuteW(
                HWND::default(),
                w!("open"),
                PCWSTR(wide.as_ptr()),
                PCWSTR::null(),
                PCWSTR::null(),
                SW_SHOWNORMAL,
            );
        }
    }
    Ok(())
}

pub fn run() {
    std::panic::set_hook(Box::new(|info| {
        if let Some(dir) = dirs::config_dir() {
            let log_path = dir.join("CalmWall").join("crash.log");
            let msg = format!("{info}\n");
            let _ = std::fs::write(&log_path, msg);
        }
    }));

    let start_minimized = std::env::args().any(|a| a == "--minimized");
    let engine = Arc::new(Mutex::new(
        EngineCore::new().expect("No se pudo inicializar CalmWall"),
    ));

    let engine_setup = engine.clone();
    let engine_run = engine.clone();

    let app = tauri::Builder::default()
        .manage(engine)
        .invoke_handler(tauri::generate_handler![
            get_shader_scenes,
            get_status,
            get_config,
            update_config,
            get_library,
            import_local_media_dialog,
            set_image_overlay,
            delete_wallpaper,
            apply_wallpaper,
            stop_all_wallpapers,
            toggle_global_pause,
            randomize_wallpaper,
            open_resource_site,
        ])
        .setup(move |app| {
            if start_minimized {
                if let Some(win) = app.get_webview_window("main") {
                    let _ = win.close();
                }
            }

            let open_i = MenuItem::with_id(app, "open", "Abrir panel CalmWall", true, None::<&str>)?;
            let rand_i = MenuItem::with_id(app, "random", "Escena aleatoria ahora", true, None::<&str>)?;
            let pause_i = MenuItem::with_id(app, "pause", "Pausar / Reanudar", true, None::<&str>)?;
            let quit_i = MenuItem::with_id(app, "quit", "Salir", true, None::<&str>)?;
            let menu = Menu::with_items(app, &[&open_i, &rand_i, &pause_i, &quit_i])?;

            let engine_menu = engine_setup.clone();
            TrayIconBuilder::new()
                .icon(app.default_window_icon().unwrap().clone())
                .tooltip("CalmWall — Escenas GPU infinitas")
                .menu(&menu)
                .show_menu_on_left_click(false)
                .on_menu_event(move |app, event| match event.id.as_ref() {
                    "open" => open_or_focus_panel(app),
                    "random" => {
                        if let Ok(mut eng) = engine_menu.lock() {
                            let _ = eng.randomize_now();
                        }
                    }
                    "pause" => {
                        if let Ok(mut eng) = engine_menu.lock() {
                            eng.global_paused = !eng.global_paused;
                            eng.tick_occlusion();
                        }
                    }
                    "quit" => {
                        if let Ok(mut eng) = engine_menu.lock() {
                            eng.quitting = true;
                            eng.shader.stop_all();
                            eng.mpv.stop_all();
                            eng.desktop.destroy_hosts();
                        }
                        app.exit(0);
                    }
                    _ => {}
                })
                .on_tray_icon_event(|tray, event| {
                    if let TrayIconEvent::Click {
                        button: MouseButton::Left,
                        button_state: MouseButtonState::Up,
                        ..
                    } = event
                    {
                        open_or_focus_panel(tray.app_handle());
                    }
                })
                .build(app)?;

            // Sync Windows autostart registry entry with installed exe path
            if let Ok(eng) = engine_setup.lock() {
                if eng.config.autostart {
                    let _ = autostart::set_autostart(true);
                }
            }

            // Restore saved wallpaper(s) — when started on Windows boot (--minimized),
            // wait 3s so Explorer (Progman/WorkerW), GPU drivers, and all monitors finish initializing.
            if start_minimized {
                let engine_boot = engine_setup.clone();
                tauri::async_runtime::spawn(async move {
                    tokio::time::sleep(Duration::from_secs(3)).await;
                    if let Ok(mut eng) = engine_boot.lock() {
                        if !eng.quitting {
                            eng.restore_saved_wallpapers();
                        }
                    }
                });
            } else if let Ok(mut eng) = engine_setup.lock() {
                eng.restore_saved_wallpapers();
            }

            // Lightweight background watcher:
            // - Per-monitor occlusion check every 750ms (~0% CPU)
            // - Self-healing health check every ~5s (restarts any dead mpv or recreated desktop host)
            // - Daily random rotation check every 60s
            let engine_bg = engine_setup.clone();
            tauri::async_runtime::spawn(async move {
                let mut tick_count: u64 = 0;
                let mut interval = tokio::time::interval(Duration::from_millis(750));
                loop {
                    interval.tick().await;
                    tick_count += 1;

                    if let Ok(mut eng) = engine_bg.lock() {
                        if eng.quitting {
                            break;
                        }
                        eng.tick_occlusion();

                        if tick_count % 7 == 0 {
                            eng.tick_health_and_heal();
                        }

                        if tick_count % 80 == 0 && eng.config.daily_random {
                            let today = Local::now().format("%Y-%m-%d").to_string();
                            if eng.config.last_random_date.as_deref() != Some(today.as_str()) {
                                let _ = eng.randomize_now();
                            }
                        }
                    }
                }
            });

            Ok(())
        })
        .build(tauri::generate_context!())
        .expect("Error construyendo CalmWall");

    app.run(move |_app_handle, event| {
        if let RunEvent::ExitRequested { api, .. } = event {
            let should_quit = engine_run.lock().map(|e| e.quitting).unwrap_or(true);
            if !should_quit {
                api.prevent_exit();
            }
        }
    });
}
