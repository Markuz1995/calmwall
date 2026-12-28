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
pub struct ShaderSceneInfo {
    pub id: String,
    pub scene_num: u32,
    pub title: String,
    pub subtitle: String,
    pub gradient_css: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WallpaperItem {
    pub id: String,
    pub title: String,
    pub file_path: String,
    #[serde(default)]
    pub thumbnail_path: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub thumbnail_data_url: Option<String>,
    pub source: String,     // "local"
    pub category: String,   // "Imagen Viva" | "Video local"
    pub media_type: String, // "image" | "video"
    #[serde(default)]
    pub overlay_id: u32, // 0=none, 1=rain, 2=fireflies, 3=fog, 4=stars
    pub added_at: String,
    pub file_size_bytes: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AppConfig {
    /// Maps monitor index -> wallpaper ID (either "shader:<id>" or local item UUID)
    #[serde(default)]
    pub monitor_wallpapers: HashMap<usize, String>,
    #[serde(default = "default_true")]
    pub same_on_all_monitors: bool,
    #[serde(default)]
    pub occlusion_mode: OcclusionMode,
    /// 30 = Eco 30 FPS (Recommended), 60 = Smooth 60 FPS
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
    pub last_random_date: Option<String>,
    #[serde(default = "default_true")]
    pub autostart: bool,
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
            last_random_date: None,
            autostart: true,
            mpv_path: None,
        }
    }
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
    pub gpu_ready: bool,
    pub mpv_found: bool,
    pub monitors: Vec<MonitorStatus>,
    pub global_paused: bool,
}

pub fn builtin_shader_scenes() -> Vec<ShaderSceneInfo> {
    vec![
        ShaderSceneInfo {
            id: "shader:aurora".to_string(),
            scene_num: 0,
            title: "Aurora Boreal".to_string(),
            subtitle: "Cortinas polares esmeralda y violeta sobre cielo estrellado".to_string(),
            gradient_css: "linear-gradient(135deg, #071022 0%, #0d4a4d 50%, #3d2c7a 100%)".to_string(),
        },
        ShaderSceneInfo {
            id: "shader:ocean".to_string(),
            scene_num: 1,
            title: "Olas Oceánicas".to_string(),
            subtitle: "Ondas marinas suaves con brillo bioluminiscente continuo".to_string(),
            gradient_css: "linear-gradient(135deg, #06182c 0%, #0d4e6b 55%, #1d8a99 100%)".to_string(),
        },
        ShaderSceneInfo {
            id: "shader:fog".to_string(),
            scene_num: 2,
            title: "Niebla Nocturna".to_string(),
            subtitle: "Bruma fluida estilo Vanta en tonos índigo y turquesa".to_string(),
            gradient_css: "linear-gradient(135deg, #0b1322 0%, #164459 55%, #2d336b 100%)".to_string(),
        },
        ShaderSceneInfo {
            id: "shader:cosmic".to_string(),
            scene_num: 3,
            title: "Nebulosa Cósmica".to_string(),
            subtitle: "Nubes espaciales lentas y estrellas parpadeantes infinitas".to_string(),
            gradient_css: "linear-gradient(135deg, #090b1c 0%, #4b1d78 52%, #115880 100%)".to_string(),
        },
        ShaderSceneInfo {
            id: "shader:rain".to_string(),
            scene_num: 4,
            title: "Lluvia Minimalista".to_string(),
            subtitle: "Gotas luminosas suaves sobre atmósfera nocturna calmada".to_string(),
            gradient_css: "linear-gradient(135deg, #0c1524 0%, #1a3147 55%, #2c5270 100%)".to_string(),
        },
        ShaderSceneInfo {
            id: "shader:fireflies".to_string(),
            scene_num: 5,
            title: "Bosque de Luciérnagas".to_string(),
            subtitle: "Colinas nocturnas con destellos cálidos flotando sin fin".to_string(),
            gradient_css: "linear-gradient(135deg, #06141a 0%, #103634 60%, #7a6428 100%)".to_string(),
        },
        ShaderSceneInfo {
            id: "shader:zen".to_string(),
            scene_num: 6,
            title: "Respiración Zen".to_string(),
            subtitle: "Degradado orgánico ultra-ligero (consumo mínimo de GPU)".to_string(),
            gradient_css: "linear-gradient(135deg, #0c172b 0%, #146970 50%, #373d8c 100%)".to_string(),
        },
        ShaderSceneInfo {
            id: "shader:dunes".to_string(),
            scene_num: 7,
            title: "Dunas de Atardecer".to_string(),
            subtitle: "Ondas cálidas de horizonte en tonos ámbar y ciruela".to_string(),
            gradient_css: "linear-gradient(135deg, #1f1333 0%, #7d3648 55%, #cf7b4e 100%)".to_string(),
        },
    ]
}
