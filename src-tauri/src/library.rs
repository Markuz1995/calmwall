use crate::models::{AppConfig, WallpaperItem};
use chrono::Local;
use rand::seq::SliceRandom;
use std::fs;
use std::path::{Path, PathBuf};
use uuid::Uuid;

pub struct LibraryStore {
    pub base_dir: PathBuf,
    pub wallpapers_dir: PathBuf,
    pub config_path: PathBuf,
    pub library_path: PathBuf,
    pub fade_script_path: PathBuf,
    pub playlist_path: PathBuf,
}

const SMOOTH_FADE_LUA: &str = r#"-- CalmWall GPU Smooth Fade-to-Black / Fade-In transition
-- Works seamlessly for videos, static images, single-file loops, and shuffled playlists.
local FADE_MAX = 1.5
local last_brightness = -100
local static_fade_elapsed = 0.0

local function clamp(v, lo, hi)
    if v < lo then return lo end
    if v > hi then return hi end
    return v
end

local function apply_alpha(alpha)
    local eased = alpha * alpha * (3.0 - 2.0 * alpha)
    local target = math.floor(-100.0 + eased * 100.0 + 0.5)
    if target ~= last_brightness then
        last_brightness = target
        mp.set_property_number("brightness", target)
    end
end

local function update_fade()
    local dur = mp.get_property_number("duration", 0)
    local pos = mp.get_property_number("time-pos", 0)
    local rem = mp.get_property_number("time-remaining", 999)

    -- Static image with infinite display duration: smoothly fade in once and hold at 0
    if not dur or dur <= 0.5 or not rem then
        if last_brightness < 0 then
            static_fade_elapsed = static_fade_elapsed + 0.033
            apply_alpha(clamp(static_fade_elapsed / 1.0, 0.0, 1.0))
        end
        return
    end

    local fade = math.min(FADE_MAX, dur * 0.28)
    if fade < 0.3 then fade = 0.3 end

    local alpha = 1.0
    if pos < fade then
        alpha = clamp(pos / fade, 0.0, 1.0)
    elseif rem < fade then
        alpha = clamp(rem / fade, 0.0, 1.0)
    end

    apply_alpha(alpha)
end

mp.register_event("start-file", function()
    last_brightness = -100
    static_fade_elapsed = 0.0
    mp.set_property_number("brightness", -100)
end)

mp.add_periodic_timer(0.033, update_fade)
"#;

impl LibraryStore {
    pub fn init() -> Result<Self, String> {
        let base_dir = dirs::config_dir()
            .unwrap_or_else(|| PathBuf::from("."))
            .join("CalmWall");
        let wallpapers_dir = base_dir.join("wallpapers");
        fs::create_dir_all(&wallpapers_dir)
            .map_err(|e| format!("No se pudo crear carpeta de fondos: {e}"))?;

        let config_path = base_dir.join("config.json");
        let library_path = base_dir.join("library.json");
        let fade_script_path = base_dir.join("smooth-fade.lua");
        let playlist_path = base_dir.join("playlist.m3u8");

        let _ = fs::write(&fade_script_path, SMOOTH_FADE_LUA);

        Ok(Self {
            base_dir,
            wallpapers_dir,
            config_path,
            library_path,
            fade_script_path,
            playlist_path,
        })
    }

    pub fn write_playlist(&self, items: &[WallpaperItem]) -> Result<PathBuf, String> {
        let mut content = String::from("#EXTM3U\n");
        for item in items {
            if Path::new(&item.file_path).is_file() {
                content.push_str(&item.file_path);
                content.push('\n');
            }
        }
        fs::write(&self.playlist_path, content)
            .map_err(|e| format!("No se pudo escribir playlist.m3u8: {e}"))?;
        Ok(self.playlist_path.clone())
    }

    pub fn load_config(&self) -> AppConfig {
        fs::read_to_string(&self.config_path)
            .ok()
            .and_then(|s| serde_json::from_str(&s).ok())
            .unwrap_or_default()
    }

    pub fn save_config(&self, config: &AppConfig) -> Result<(), String> {
        let json = serde_json::to_string_pretty(config)
            .map_err(|e| format!("Error serializando configuración: {e}"))?;
        fs::write(&self.config_path, json)
            .map_err(|e| format!("Error guardando config.json: {e}"))
    }

    pub fn load_library(&self) -> Vec<WallpaperItem> {
        let items: Vec<WallpaperItem> = fs::read_to_string(&self.library_path)
            .ok()
            .and_then(|s| serde_json::from_str(&s).ok())
            .unwrap_or_default();

        // Keep only entries whose files still exist on disk
        items
            .into_iter()
            .filter(|w| Path::new(&w.file_path).is_file())
            .collect()
    }

    pub fn save_library(&self, items: &[WallpaperItem]) -> Result<(), String> {
        let json = serde_json::to_string_pretty(items)
            .map_err(|e| format!("Error serializando biblioteca: {e}"))?;
        fs::write(&self.library_path, json)
            .map_err(|e| format!("Error guardando library.json: {e}"))
    }

    pub fn import_local_video(&self, source_path: &Path) -> Result<WallpaperItem, String> {
        if !source_path.is_file() {
            return Err("El archivo seleccionado no existe.".to_string());
        }

        let ext = source_path
            .extension()
            .and_then(|e| e.to_str())
            .unwrap_or("mp4")
            .to_lowercase();

        let title = source_path
            .file_stem()
            .and_then(|s| s.to_str())
            .unwrap_or("Video local")
            .replace(['_', '-'], " ");

        let id = Uuid::new_v4().to_string();
        let dest_name = format!("{id}.{ext}");
        let dest_path = self.wallpapers_dir.join(&dest_name);

        fs::copy(source_path, &dest_path)
            .map_err(|e| format!("No se pudo copiar el video a la biblioteca: {e}"))?;

        let file_size_bytes = fs::metadata(&dest_path).map(|m| m.len()).unwrap_or(0);

        let media_type = match ext.as_str() {
            "jpg" | "jpeg" | "png" | "webp" => "image",
            _ => "video",
        }
        .to_string();

        let item = WallpaperItem {
            id,
            title,
            file_path: dest_path.to_string_lossy().to_string(),
            thumbnail_url: None,
            source: "local".to_string(),
            category: if media_type == "image" {
                "Imagen local".to_string()
            } else {
                "Video local".to_string()
            },
            media_type,
            added_at: Local::now().format("%Y-%m-%d %H:%M").to_string(),
            file_size_bytes,
        };

        let mut list = self.load_library();
        list.insert(0, item.clone());
        self.save_library(&list)?;

        Ok(item)
    }

    pub fn add_downloaded_item(&self, item: WallpaperItem) -> Result<WallpaperItem, String> {
        let mut list = self.load_library();
        list.insert(0, item.clone());
        self.save_library(&list)?;
        Ok(item)
    }

    pub fn remove_wallpaper(&self, id: &str) -> Result<(), String> {
        let mut list = self.load_library();
        if let Some(pos) = list.iter().position(|w| w.id == id) {
            let removed = list.remove(pos);
            let p = Path::new(&removed.file_path);
            if p.starts_with(&self.wallpapers_dir) && p.is_file() {
                let _ = fs::remove_file(p);
            }
            self.save_library(&list)?;
        }
        Ok(())
    }

    pub fn pick_random<'a>(
        items: &'a [WallpaperItem],
        exclude_id: Option<&str>,
    ) -> Option<&'a WallpaperItem> {
        if items.is_empty() {
            return None;
        }
        let mut rng = rand::thread_rng();
        if items.len() == 1 {
            return items.first();
        }
        let candidates: Vec<&WallpaperItem> = items
            .iter()
            .filter(|w| exclude_id.map(|ex| w.id != ex).unwrap_or(true))
            .collect();
        candidates
            .choose(&mut rng)
            .copied()
            .or_else(|| items.choose(&mut rng))
    }
}
