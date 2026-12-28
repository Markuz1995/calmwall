use serde::{Deserialize, Serialize};
use std::collections::HashMap;

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MonitorInfo {
    pub index: usize,
    pub name: String,
    pub x: i32,
    pub y: i32,
    pub width: i32,
    pub height: i32,
    pub work_x: i32,
    pub work_y: i32,
    pub work_width: i32,
    pub work_height: i32,
    pub is_primary: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum OcclusionMode {
    /// Pauses ONLY the monitor covered by a maximized/fullscreen window.
    /// Other monitors keep playing smoothly.
    PauseCoveredMonitor,
    /// Never pause behind open windows.
    AlwaysPlay,
    /// Pause all monitors if any monitor has a maximized/fullscreen window.
    PauseAllOnFullscreen,
}

impl Default for OcclusionMode {
    fn default() -> Self {
        Self::PauseCoveredMonitor
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WallpaperItem {
    pub id: String,
    pub title: String,
    pub file_path: String,
    pub thumbnail_url: Option<String>,
    pub source: String,
    pub category: String,
    #[serde(default = "default_media_video")]
    pub media_type: String, // "video" | "image"
    pub added_at: String,
    pub file_size_bytes: u64,
}

fn default_media_video() -> String {
    "video".to_string()
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AppConfig {
    #[serde(default)]
    pub monitor_wallpapers: HashMap<usize, String>,
    #[serde(default = "default_true")]
    pub same_on_all_monitors: bool,
    #[serde(default)]
    pub occlusion_mode: OcclusionMode,
    /// 0 = native FPS, 30 = eco 30 FPS, 60 = smooth 60 FPS
    #[serde(default = "default_eco_fps")]
    pub eco_fps_cap: u32,
    #[serde(default = "default_speed")]
    pub playback_speed: f32,
    #[serde(default = "default_true")]
    pub muted: bool,
    #[serde(default)]
    pub volume: u32,
    #[serde(default)]
    pub daily_random: bool,
    #[serde(default)]
    pub playlist_shuffle: bool,
    #[serde(default = "default_true")]
    pub smooth_fade: bool,
    #[serde(default)]
    pub last_random_date: Option<String>,
    #[serde(default = "default_true")]
    pub autostart: bool,
    #[serde(default)]
    pub pexels_api_key: String,
    #[serde(default)]
    pub pixabay_api_key: String,
    #[serde(default)]
    pub mpv_path: Option<String>,
}

fn default_true() -> bool {
    true
}

fn default_eco_fps() -> u32 {
    30
}

fn default_speed() -> f32 {
    1.0
}

impl Default for AppConfig {
    fn default() -> Self {
        Self {
            monitor_wallpapers: HashMap::new(),
            same_on_all_monitors: true,
            occlusion_mode: OcclusionMode::PauseCoveredMonitor,
            eco_fps_cap: 30,
            playback_speed: 1.0,
            muted: true,
            volume: 0,
            daily_random: false,
            playlist_shuffle: false,
            smooth_fade: true,
            last_random_date: None,
            autostart: true,
            pexels_api_key: String::new(),
            pixabay_api_key: String::new(),
            mpv_path: None,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RemoteWallpaper {
    pub id: String,
    pub title: String,
    pub category: String,
    pub source: String,
    #[serde(default = "default_media_video")]
    pub media_type: String, // "video" | "image"
    pub thumbnail_url: String,
    pub video_url: String,
    pub resolution: String,
    pub author: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MonitorStatus {
    pub info: MonitorInfo,
    pub wallpaper_id: Option<String>,
    pub is_playing: bool,
    pub is_covered: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct EngineStatus {
    pub mpv_found: bool,
    pub mpv_path: Option<String>,
    pub monitors: Vec<MonitorStatus>,
    pub global_paused: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DownloadProgressEvent {
    pub remote_id: String,
    pub title: String,
    pub downloaded_bytes: u64,
    pub total_bytes: Option<u64>,
    pub percent: f32,
    pub status: String, // "downloading" | "done" | "error"
}
