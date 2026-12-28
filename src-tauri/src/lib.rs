mod autostart;
mod desktop;
mod downloader;
mod library;
mod models;
mod monitors;
mod mpv;

use chrono::Local;
use desktop::DesktopHostManager;
use library::LibraryStore;
use models::{AppConfig, EngineStatus, MonitorInfo, MonitorStatus, OcclusionMode, RemoteWallpaper, WallpaperItem};
use mpv::MpvManager;
use std::sync::{Arc, Mutex};
use std::time::Duration;
use tauri::menu::{Menu, MenuItem};
use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
use tauri::{AppHandle, Manager, RunEvent, State, WebviewUrl, WebviewWindowBuilder};

struct EngineCore {
    store: LibraryStore,
    config: AppConfig,
    desktop: DesktopHostManager,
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
        let library = self.store.load_library();
        let item = library
            .iter()
            .find(|w| w.id == wallpaper_id)
            .ok_or_else(|| "Fondo no encontrado en la biblioteca.".to_string())?
            .clone();

        let mpv_exe = MpvManager::find_mpv_executable(self.config.mpv_path.as_deref())
            .ok_or_else(|| {
                "No se encontró mpv.exe. Instálalo con winget (shinchiro.mpv) o indica su ruta en Ajustes."
                    .to_string()
            })?;

        let hosts = self.desktop.ensure_hosts(&self.monitors)?;
        let fade_script = if self.config.smooth_fade {
            Some(self.store.fade_script_path.as_path())
        } else {
            None
        };

        // Selecting a specific single wallpaper disables playlist shuffle so that single
        // video loops cleanly with smooth fade-to-black on restart.
        self.config.playlist_shuffle = false;

        let target_indices: Vec<usize> = match monitor_index {
            Some(idx) if !self.config.same_on_all_monitors => vec![idx],
            _ => self.monitors.iter().map(|m| m.index).collect(),
        };

        for idx in target_indices {
            self.config
                .monitor_wallpapers
                .insert(idx, item.id.clone());

            if let Some(&hwnd) = hosts.get(&idx) {
                self.mpv.play_on_monitor(
                    idx,
                    hwnd,
                    &mpv_exe,
                    &item.file_path,
                    false,
                    fade_script,
                    self.config.eco_fps_cap,
                    self.config.muted,
                    self.config.volume,
                    self.config.playback_speed,
                )?;
            }
        }

        self.global_paused = false;
        self.store.save_config(&self.config)?;
        Ok(())
    }

    fn apply_playlist_shuffle_internal(&mut self) -> Result<(), String> {
        self.refresh_monitors();
        let library = self.store.load_library();
        if library.is_empty() {
            return Err("Tu biblioteca está vacía. Descarga o sube al menos un video.".to_string());
        }

        let mpv_exe = MpvManager::find_mpv_executable(self.config.mpv_path.as_deref())
            .ok_or_else(|| {
                "No se encontró mpv.exe. Instálalo con winget (shinchiro.mpv) o indica su ruta en Ajustes."
                    .to_string()
            })?;

        let playlist_path = self.store.write_playlist(&library)?;
        let playlist_str = playlist_path.to_string_lossy().to_string();
        let hosts = self.desktop.ensure_hosts(&self.monitors)?;
        let fade_script = if self.config.smooth_fade {
            Some(self.store.fade_script_path.as_path())
        } else {
            None
        };

        self.config.playlist_shuffle = true;

        for mon in &self.monitors {
            self.config
                .monitor_wallpapers
                .insert(mon.index, "__playlist__".to_string());
            if let Some(&hwnd) = hosts.get(&mon.index) {
                self.mpv.play_on_monitor(
                    mon.index,
                    hwnd,
                    &mpv_exe,
                    &playlist_str,
                    true,
                    fade_script,
                    self.config.eco_fps_cap,
                    self.config.muted,
                    self.config.volume,
                    self.config.playback_speed,
                )?;
            }
        }

        self.global_paused = false;
        self.store.save_config(&self.config)?;
        Ok(())
    }

    fn restore_saved_wallpapers(&mut self) {
        self.refresh_monitors();
        let library = self.store.load_library();
        if library.is_empty() {
            return;
        }

        if self.config.playlist_shuffle {
            let _ = self.apply_playlist_shuffle_internal();
            return;
        }

        // Check daily random first!
        let today = Local::now().format("%Y-%m-%d").to_string();
        if self.config.daily_random
            && self.config.last_random_date.as_deref() != Some(today.as_str())
        {
            let current_id = self.config.monitor_wallpapers.get(&0).map(|s| s.as_str());
            if let Some(picked) = LibraryStore::pick_random(&library, current_id) {
                let picked_id = picked.id.clone();
                if self.apply_wallpaper_internal(&picked_id, None).is_ok() {
                    self.config.last_random_date = Some(today);
                    let _ = self.store.save_config(&self.config);
                    return;
                }
            }
        }

        let assignments = self.config.monitor_wallpapers.clone();
        if assignments.is_empty() {
            return;
        }

        let Some(mpv_exe) = MpvManager::find_mpv_executable(self.config.mpv_path.as_deref()) else {
            return;
        };
        let Ok(hosts) = self.desktop.ensure_hosts(&self.monitors) else {
            return;
        };
        let fade_script = if self.config.smooth_fade {
            Some(self.store.fade_script_path.as_path())
        } else {
            None
        };

        for mon in &self.monitors {
            let wid = if self.config.same_on_all_monitors {
                assignments.get(&0).or_else(|| assignments.values().next())
            } else {
                assignments.get(&mon.index)
            };

            if let Some(wid) = wid {
                if let Some(item) = library.iter().find(|w| &w.id == wid) {
                    if let Some(&hwnd) = hosts.get(&mon.index) {
                        let _ = self.mpv.play_on_monitor(
                            mon.index,
                            hwnd,
                            &mpv_exe,
                            &item.file_path,
                            false,
                            fade_script,
                            self.config.eco_fps_cap,
                            self.config.muted,
                            self.config.volume,
                            self.config.playback_speed,
                        );
                    }
                }
            }
        }
    }

    fn randomize_now(&mut self) -> Result<WallpaperItem, String> {
        let library = self.store.load_library();
        let current_id = self.config.monitor_wallpapers.get(&0).map(|s| s.as_str());
        let picked = LibraryStore::pick_random(&library, current_id)
            .ok_or_else(|| "Tu biblioteca está vacía. Importa o descarga al menos un video.".to_string())?
            .clone();

        self.apply_wallpaper_internal(&picked.id, None)?;
        self.config.last_random_date = Some(Local::now().format("%Y-%m-%d").to_string());
        let _ = self.store.save_config(&self.config);
        Ok(picked)
    }

    fn tick_occlusion(&mut self) {
        if self.monitors.is_empty() {
            return;
        }
        if self.global_paused {
            for m in &self.monitors {
                self.mpv.set_paused(m.index, true);
            }
            return;
        }

        let covered = monitors::detect_covered_monitors(&self.monitors);
        self.covered_flags = covered.clone();

        match self.config.occlusion_mode {
            OcclusionMode::AlwaysPlay => {
                for m in &self.monitors {
                    self.mpv.set_paused(m.index, false);
                }
            }
            OcclusionMode::PauseCoveredMonitor => {
                // KEY FEATURE: only pause the specific monitor covered by a maximized/fullscreen app!
                // Free monitors keep playing calmly!
                for (i, m) in self.monitors.iter().enumerate() {
                    let is_cov = covered.get(i).copied().unwrap_or(false);
                    self.mpv.set_paused(m.index, is_cov);
                }
            }
            OcclusionMode::PauseAllOnFullscreen => {
                let any_cov = covered.iter().any(|&c| c);
                for m in &self.monitors {
                    self.mpv.set_paused(m.index, any_cov);
                }
            }
        }
    }

    fn status(&self) -> EngineStatus {
        let mpv_exe = MpvManager::find_mpv_executable(self.config.mpv_path.as_deref());
        let monitor_statuses = self
            .monitors
            .iter()
            .enumerate()
            .map(|(i, info)| MonitorStatus {
                info: info.clone(),
                wallpaper_id: self.config.monitor_wallpapers.get(&info.index).cloned(),
                is_playing: self.mpv.is_playing(info.index),
                is_covered: self.covered_flags.get(i).copied().unwrap_or(false),
            })
            .collect();

        EngineStatus {
            mpv_found: mpv_exe.is_some(),
            mpv_path: mpv_exe.map(|p| p.to_string_lossy().to_string()),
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

    // Recreate the panel on demand (0 MB WebView RAM while closed!)
    let _ = WebviewWindowBuilder::new(app, "main", WebviewUrl::App("index.html".into()))
        .title("CalmWall")
        .inner_size(1080.0, 720.0)
        .min_inner_size(820.0, 560.0)
        .center()
        .resizable(true)
        .build();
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
    let fps_changed = engine.config.eco_fps_cap != new_config.eco_fps_cap;
    let fade_changed = engine.config.smooth_fade != new_config.smooth_fade;
    let playlist_changed = engine.config.playlist_shuffle != new_config.playlist_shuffle;

    if autostart_changed {
        autostart::set_autostart(new_config.autostart)?;
    }

    engine.config = new_config.clone();
    engine.store.save_config(&engine.config)?;

    let muted = engine.config.muted;
    let volume = engine.config.volume;
    let speed = engine.config.playback_speed;
    engine.mpv.update_playback_props(muted, volume, speed);

    if fps_changed || fade_changed || playlist_changed {
        engine.mpv.stop_all();
        engine.restore_saved_wallpapers();
    } else {
        engine.tick_occlusion();
    }

    Ok(engine.config.clone())
}

#[tauri::command]
fn start_playlist_shuffle(state: State<'_, SharedEngine>) -> Result<EngineStatus, String> {
    let mut engine = state.lock().map_err(|_| "Lock error".to_string())?;
    engine.apply_playlist_shuffle_internal()?;
    Ok(engine.status())
}

#[tauri::command]
fn get_library(state: State<'_, SharedEngine>) -> Result<Vec<WallpaperItem>, String> {
    let engine = state.lock().map_err(|_| "Lock error".to_string())?;
    Ok(engine.store.load_library())
}

#[tauri::command]
fn import_local_video_dialog(state: State<'_, SharedEngine>) -> Result<Option<WallpaperItem>, String> {
    let file = rfd::FileDialog::new()
        .set_title("Seleccionar video o imagen para fondo de pantalla")
        .add_filter(
            "Videos e imágenes",
            &["mp4", "webm", "mkv", "mov", "avi", "jpg", "jpeg", "png", "webp"],
        )
        .pick_file();

    let Some(path) = file else {
        return Ok(None);
    };

    let engine = state.lock().map_err(|_| "Lock error".to_string())?;
    let item = engine.store.import_local_video(&path)?;
    Ok(Some(item))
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
fn randomize_wallpaper(state: State<'_, SharedEngine>) -> Result<WallpaperItem, String> {
    let mut engine = state.lock().map_err(|_| "Lock error".to_string())?;
    engine.randomize_now()
}

#[tauri::command]
async fn browse_remote_wallpapers(
    state: State<'_, SharedEngine>,
    source: String,
    query: String,
) -> Result<Vec<RemoteWallpaper>, String> {
    let (pexels_key, pixabay_key) = {
        let engine = state.lock().map_err(|_| "Lock error".to_string())?;
        (
            engine.config.pexels_api_key.clone(),
            engine.config.pixabay_api_key.clone(),
        )
    };

    match source.as_str() {
        "wallhaven" => downloader::search_wallhaven(&query).await,
        "pexels_videos" => downloader::search_pexels_videos(&pexels_key, &query).await,
        "pexels_photos" => downloader::search_pexels_photos(&pexels_key, &query).await,
        "pixabay" => downloader::search_pixabay(&pixabay_key, &query).await,
        _ => Err("Fuente no soportada.".to_string()),
    }
}

#[tauri::command]
async fn download_wallpaper(
    app: AppHandle,
    remote: RemoteWallpaper,
) -> Result<WallpaperItem, String> {
    let store = LibraryStore::init()?;
    downloader::download_remote_wallpaper(&app, &store, remote).await
}

pub fn run() {
    let start_minimized = std::env::args().any(|a| a == "--minimized");
    let engine = Arc::new(Mutex::new(
        EngineCore::new().expect("No se pudo inicializar CalmWall"),
    ));

    let engine_setup = engine.clone();
    let engine_run = engine.clone();

    let app = tauri::Builder::default()
        .manage(engine)
        .invoke_handler(tauri::generate_handler![
            get_status,
            get_config,
            update_config,
            get_library,
            import_local_video_dialog,
            delete_wallpaper,
            apply_wallpaper,
            start_playlist_shuffle,
            stop_all_wallpapers,
            toggle_global_pause,
            randomize_wallpaper,
            browse_remote_wallpapers,
            download_wallpaper,
        ])
        .setup(move |app| {
            // If started with --minimized (autostart), destroy initial panel window immediately
            // so WebView2 uses 0 MB RAM in background.
            if start_minimized {
                if let Some(win) = app.get_webview_window("main") {
                    let _ = win.close();
                }
            }

            // Build system tray menu
            let open_i = MenuItem::with_id(app, "open", "Abrir panel CalmWall", true, None::<&str>)?;
            let rand_i = MenuItem::with_id(app, "random", "Fondo aleatorio ahora", true, None::<&str>)?;
            let pause_i = MenuItem::with_id(app, "pause", "Pausar / Reanudar", true, None::<&str>)?;
            let quit_i = MenuItem::with_id(app, "quit", "Salir", true, None::<&str>)?;
            let menu = Menu::with_items(app, &[&open_i, &rand_i, &pause_i, &quit_i])?;

            let engine_menu = engine_setup.clone();
            TrayIconBuilder::new()
                .icon(app.default_window_icon().unwrap().clone())
                .tooltip("CalmWall — Fondos dinámicos ligeros")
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

            // Sync Windows autostart registry entry with current installed exe path
            if let Ok(eng) = engine_setup.lock() {
                if eng.config.autostart {
                    let _ = autostart::set_autostart(true);
                }
            }

            // Restore saved wallpaper(s) or daily random on boot
            if let Ok(mut eng) = engine_setup.lock() {
                eng.restore_saved_wallpapers();
            }

            // Ensure default calming timelapse is downloaded locally in background
            let engine_seed = engine_setup.clone();
            tauri::async_runtime::spawn(async move {
                if let Ok(store) = LibraryStore::init() {
                    if let Ok(Some(_added)) = downloader::ensure_default_wallpaper(&store).await {
                        if let Ok(mut eng) = engine_seed.lock() {
                            if eng.config.playlist_shuffle || eng.config.monitor_wallpapers.is_empty() {
                                let _ = eng.apply_playlist_shuffle_internal();
                            }
                        }
                    }
                }
            });

            // Lightweight background watcher:
            // - Per-monitor occlusion check every 750ms (~0% CPU)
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

                        // Every ~60 seconds, check if a new day has started for daily random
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
            // Keep Rust daemon alive in system tray when user closes the settings panel!
            // Because the WebView window is destroyed, RAM usage drops to ~5 MB.
            let should_quit = engine_run
                .lock()
                .map(|e| e.quitting)
                .unwrap_or(true);
            if !should_quit {
                api.prevent_exit();
            }
        }
    });
}
