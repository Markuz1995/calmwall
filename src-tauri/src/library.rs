use crate::models::{AppConfig, WallpaperItem};
use chrono::Local;
use rand::seq::SliceRandom;
use std::fs;
use std::path::{Path, PathBuf};
use uuid::Uuid;

pub struct LibraryStore {
    pub wallpapers_dir: PathBuf,
    pub thumbs_dir: PathBuf,
    pub config_path: PathBuf,
    pub library_path: PathBuf,
}

impl LibraryStore {
    pub fn init() -> Result<Self, String> {
        let base_dir = dirs::config_dir()
            .unwrap_or_else(|| PathBuf::from("."))
            .join("CalmWall");
        let wallpapers_dir = base_dir.join("wallpapers");
        let thumbs_dir = base_dir.join("thumbs");
        fs::create_dir_all(&wallpapers_dir)
            .map_err(|e| format!("No se pudo crear carpeta de fondos: {e}"))?;
        let _ = fs::create_dir_all(&thumbs_dir);

        let config_path = base_dir.join("config.json");
        let library_path = base_dir.join("library.json");

        Ok(Self {
            wallpapers_dir,
            thumbs_dir,
            config_path,
            library_path,
        })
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

    pub fn import_local_media(&self, source_path: &Path) -> Result<WallpaperItem, String> {
        if !source_path.is_file() {
            return Err("El archivo seleccionado no existe.".to_string());
        }

        let ext = source_path
            .extension()
            .and_then(|e| e.to_str())
            .unwrap_or("png")
            .to_lowercase();

        let title = source_path
            .file_stem()
            .and_then(|s| s.to_str())
            .unwrap_or("Fondo local")
            .replace(['_', '-'], " ");

        let id = Uuid::new_v4().to_string();
        let dest_name = format!("{id}.{ext}");
        let dest_path = self.wallpapers_dir.join(&dest_name);

        fs::copy(source_path, &dest_path)
            .map_err(|e| format!("No se pudo copiar el archivo a la biblioteca: {e}"))?;

        let file_size_bytes = fs::metadata(&dest_path).map(|m| m.len()).unwrap_or(0);
        let is_image = matches!(ext.as_str(), "jpg" | "jpeg" | "png" | "webp");

        let item = WallpaperItem {
            id,
            title,
            file_path: dest_path.to_string_lossy().to_string(),
            thumbnail_path: None,
            thumbnail_data_url: None,
            source: "local".to_string(),
            category: if is_image {
                "Imagen Viva".to_string()
            } else {
                "Video local".to_string()
            },
            media_type: if is_image {
                "image".to_string()
            } else {
                "video".to_string()
            },
            // Default calming fireflies overlay for newly imported Live Images!
            overlay_id: if is_image { 2 } else { 0 },
            added_at: Local::now().format("%Y-%m-%d %H:%M").to_string(),
            file_size_bytes,
        };

        let mut list = self.load_library();
        list.insert(0, item.clone());
        self.save_library(&list)?;

        Ok(item)
    }

    pub fn update_item_overlay(&self, id: &str, overlay_id: u32) -> Result<Option<WallpaperItem>, String> {
        let mut list = self.load_library();
        let mut updated = None;
        for item in &mut list {
            if item.id == id {
                item.overlay_id = overlay_id;
                updated = Some(item.clone());
                break;
            }
        }
        self.save_library(&list)?;
        Ok(updated)
    }

    pub fn generate_video_thumbnail(
        &self,
        mpv_exe: &Path,
        item_id: &str,
        video_path: &str,
    ) -> Option<String> {
        let final_thumb = self.thumbs_dir.join(format!("{item_id}.jpg"));
        if final_thumb.is_file() {
            return Some(final_thumb.to_string_lossy().to_string());
        }

        let tmp_dir = self.thumbs_dir.join(format!("tmp-{item_id}"));
        let _ = fs::create_dir_all(&tmp_dir);

        let mut cmd = std::process::Command::new(mpv_exe);
        cmd.arg("--no-config")
            .arg("--no-audio")
            .arg("--vo=image")
            .arg("--vo-image-format=jpg")
            .arg("--vo-image-jpeg-quality=80")
            .arg(format!("--vo-image-outdir={}", tmp_dir.display()))
            .arg("--frames=1")
            .arg("--start=1")
            .arg("--vf=scale=480:-2")
            .arg(video_path);

        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            cmd.creation_flags(0x08000000);
        }

        let _ = cmd.output();

        let generated = tmp_dir.join("00000001.jpg");
        let result = if generated.is_file() && fs::rename(&generated, &final_thumb).is_ok() {
            Some(final_thumb.to_string_lossy().to_string())
        } else {
            None
        };
        let _ = fs::remove_dir_all(&tmp_dir);
        result
    }

    pub fn generate_image_thumbnail(&self, item_id: &str, image_path: &str) -> Option<String> {
        let final_thumb = self.thumbs_dir.join(format!("{item_id}.jpg"));
        if final_thumb.is_file() {
            return Some(final_thumb.to_string_lossy().to_string());
        }
        let img = image::open(image_path).ok()?;
        let resized = img.thumbnail(480, 270);
        resized.save(&final_thumb).ok()?;
        Some(final_thumb.to_string_lossy().to_string())
    }

    pub fn read_thumbnail_data_url(thumb_path: &str) -> Option<String> {
        let bytes = fs::read(thumb_path).ok()?;
        if bytes.is_empty() || bytes.len() > 512_000 {
            return None;
        }
        Some(format!("data:image/jpeg;base64,{}", encode_base64(&bytes)))
    }

    pub fn remove_wallpaper(&self, id: &str) -> Result<(), String> {
        let mut list = self.load_library();
        if let Some(pos) = list.iter().position(|w| w.id == id) {
            let removed = list.remove(pos);
            let p = Path::new(&removed.file_path);
            if p.starts_with(&self.wallpapers_dir) && p.is_file() {
                let _ = fs::remove_file(p);
            }
            let thumb = self.thumbs_dir.join(format!("{id}.jpg"));
            if thumb.is_file() {
                let _ = fs::remove_file(thumb);
            }
            self.save_library(&list)?;
        }
        Ok(())
    }

    pub fn pick_random_id(all_ids: &[String], exclude_id: Option<&str>) -> Option<String> {
        if all_ids.is_empty() {
            return None;
        }
        let mut rng = rand::thread_rng();
        if all_ids.len() == 1 {
            return all_ids.first().cloned();
        }
        let candidates: Vec<&String> = all_ids
            .iter()
            .filter(|id| exclude_id.map(|ex| id.as_str() != ex).unwrap_or(true))
            .collect();
        candidates
            .choose(&mut rng)
            .map(|s| (*s).clone())
            .or_else(|| all_ids.choose(&mut rng).cloned())
    }
}

fn encode_base64(input: &[u8]) -> String {
    const TABLE: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity(((input.len() + 2) / 3) * 4);
    for chunk in input.chunks(3) {
        let b0 = chunk[0] as u32;
        let b1 = if chunk.len() > 1 { chunk[1] as u32 } else { 0 };
        let b2 = if chunk.len() > 2 { chunk[2] as u32 } else { 0 };
        let n = (b0 << 16) | (b1 << 8) | b2;
        out.push(TABLE[((n >> 18) & 63) as usize] as char);
        out.push(TABLE[((n >> 12) & 63) as usize] as char);
        out.push(if chunk.len() > 1 {
            TABLE[((n >> 6) & 63) as usize] as char
        } else {
            '='
        });
        out.push(if chunk.len() > 2 {
            TABLE[(n & 63) as usize] as char
        } else {
            '='
        });
    }
    out
}
