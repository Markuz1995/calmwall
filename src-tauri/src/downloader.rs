use crate::library::LibraryStore;
use crate::models::{DownloadProgressEvent, RemoteWallpaper, WallpaperItem};
use chrono::Local;
use futures_util::StreamExt;
use serde_json::Value;
use std::time::Duration;
use tauri::{AppHandle, Emitter};
use tokio::io::AsyncWriteExt;
use uuid::Uuid;

const MAX_DOWNLOAD_BYTES: u64 = 250 * 1024 * 1024; // 250 MB safety cap

fn build_client() -> Result<reqwest::Client, String> {
    reqwest::Client::builder()
        .user_agent("CalmWall/0.1 (Windows; Rust)")
        .https_only(true)
        .timeout(Duration::from_secs(60))
        .build()
        .map_err(|e| format!("Error creando cliente HTTP: {e}"))
}

/// Searches Wallhaven public API (100% free, NO API key needed, SFW 16:9 HD/4K wallpapers).
pub async fn search_wallhaven(query: &str) -> Result<Vec<RemoteWallpaper>, String> {
    let client = build_client()?;
    let q = if query.trim().is_empty() {
        "calm landscape nature"
    } else {
        query.trim()
    };

    let resp = client
        .get("https://wallhaven.cc/api/v1/search")
        .query(&[
            ("q", q),
            ("purity", "100"),
            ("atleast", "1920x1080"),
            ("ratios", "16x9"),
            ("sorting", "toplist"),
        ])
        .send()
        .await
        .map_err(|e| format!("Error conectando con Wallhaven: {e}"))?;

    if !resp.status().is_success() {
        return Err(format!("Wallhaven respondió con estado {}.", resp.status()));
    }

    let json: Value = resp
        .json()
        .await
        .map_err(|e| format!("Error leyendo respuesta de Wallhaven: {e}"))?;

    let mut out = Vec::new();
    if let Some(items) = json.get("data").and_then(|d| d.as_array()) {
        for item in items {
            let Some(path) = item.get("path").and_then(|p| p.as_str()) else {
                continue;
            };
            if !path.starts_with("https://") {
                continue;
            }
            let id = item
                .get("id")
                .and_then(|v| v.as_str())
                .unwrap_or("wh")
                .to_string();
            let thumb = item
                .get("thumbs")
                .and_then(|t| t.get("large").or_else(|| t.get("small")))
                .and_then(|u| u.as_str())
                .unwrap_or(path)
                .to_string();
            let resolution = item
                .get("resolution")
                .and_then(|r| r.as_str())
                .unwrap_or("HD")
                .to_string();
            let category = item
                .get("category")
                .and_then(|c| c.as_str())
                .unwrap_or("Imagen")
                .to_string();

            out.push(RemoteWallpaper {
                id: format!("wallhaven-{id}"),
                title: format!("{q} #{id}"),
                category,
                source: "wallhaven".to_string(),
                media_type: "image".to_string(),
                thumbnail_url: thumb,
                video_url: path.to_string(),
                resolution,
                author: "Wallhaven".to_string(),
            });
        }
    }

    Ok(out)
}

/// Searches Pexels Video API (free official API key from pexels.com/api).
pub async fn search_pexels_videos(
    api_key: &str,
    query: &str,
) -> Result<Vec<RemoteWallpaper>, String> {
    if api_key.trim().is_empty() {
        return Err(
            "Agrega tu API key gratuita de Pexels en Ajustes para buscar videos en Pexels."
                .to_string(),
        );
    }
    let client = build_client()?;
    let q = if query.trim().is_empty() {
        "calm nature"
    } else {
        query.trim()
    };

    let resp = client
        .get("https://api.pexels.com/videos/search")
        .header("Authorization", api_key.trim())
        .query(&[("query", q), ("orientation", "landscape"), ("per_page", "24")])
        .send()
        .await
        .map_err(|e| format!("Error conectando con Pexels: {e}"))?;

    if !resp.status().is_success() {
        return Err(format!(
            "Pexels respondió con estado {}. Verifica tu API key.",
            resp.status()
        ));
    }

    let json: Value = resp
        .json()
        .await
        .map_err(|e| format!("Error leyendo respuesta de Pexels: {e}"))?;

    let mut out = Vec::new();
    if let Some(videos) = json.get("videos").and_then(|v| v.as_array()) {
        for v in videos {
            let id = v
                .get("id")
                .map(|x| x.to_string())
                .unwrap_or_else(|| Uuid::new_v4().to_string());
            let author = v
                .get("user")
                .and_then(|u| u.get("name"))
                .and_then(|n| n.as_str())
                .unwrap_or("Pexels")
                .to_string();
            let thumb = v
                .get("image")
                .and_then(|i| i.as_str())
                .unwrap_or("")
                .to_string();

            let files = match v.get("video_files").and_then(|f| f.as_array()) {
                Some(f) => f,
                None => continue,
            };

            let best = files
                .iter()
                .filter(|f| {
                    f.get("file_type")
                        .and_then(|t| t.as_str())
                        .map(|t| t.contains("mp4"))
                        .unwrap_or(false)
                })
                .min_by_key(|f| {
                    let w = f.get("width").and_then(|x| x.as_i64()).unwrap_or(0);
                    (w - 1920).abs()
                });

            let Some(file) = best else { continue };
            let Some(video_url) = file.get("link").and_then(|l| l.as_str()) else {
                continue;
            };
            let width = file.get("width").and_then(|x| x.as_i64()).unwrap_or(1920);
            let height = file.get("height").and_then(|x| x.as_i64()).unwrap_or(1080);

            out.push(RemoteWallpaper {
                id: format!("pexels-v-{id}"),
                title: format!("{q} #{id}"),
                category: "Video HD".to_string(),
                source: "pexels".to_string(),
                media_type: "video".to_string(),
                thumbnail_url: thumb,
                video_url: video_url.to_string(),
                resolution: format!("{width}x{height}"),
                author,
            });
        }
    }

    Ok(out)
}

/// Searches Pexels Photos API (uses the SAME free Pexels API key!).
pub async fn search_pexels_photos(
    api_key: &str,
    query: &str,
) -> Result<Vec<RemoteWallpaper>, String> {
    if api_key.trim().is_empty() {
        return Err(
            "Agrega tu API key gratuita de Pexels en Ajustes para buscar fotos en Pexels."
                .to_string(),
        );
    }
    let client = build_client()?;
    let q = if query.trim().is_empty() {
        "calm landscape"
    } else {
        query.trim()
    };

    let resp = client
        .get("https://api.pexels.com/v1/search")
        .header("Authorization", api_key.trim())
        .query(&[("query", q), ("orientation", "landscape"), ("per_page", "24")])
        .send()
        .await
        .map_err(|e| format!("Error conectando con Pexels Fotos: {e}"))?;

    if !resp.status().is_success() {
        return Err(format!(
            "Pexels Fotos respondió con estado {}. Verifica tu API key.",
            resp.status()
        ));
    }

    let json: Value = resp
        .json()
        .await
        .map_err(|e| format!("Error leyendo respuesta de Pexels Fotos: {e}"))?;

    let mut out = Vec::new();
    if let Some(photos) = json.get("photos").and_then(|p| p.as_array()) {
        for p in photos {
            let id = p
                .get("id")
                .map(|x| x.to_string())
                .unwrap_or_else(|| Uuid::new_v4().to_string());
            let author = p
                .get("photographer")
                .and_then(|n| n.as_str())
                .unwrap_or("Pexels")
                .to_string();
            let alt = p
                .get("alt")
                .and_then(|a| a.as_str())
                .filter(|s| !s.trim().is_empty())
                .unwrap_or(q)
                .to_string();
            let src = match p.get("src") {
                Some(s) => s,
                None => continue,
            };
            let Some(full_url) = src
                .get("large2x")
                .or_else(|| src.get("original"))
                .and_then(|u| u.as_str())
            else {
                continue;
            };
            let thumb = src
                .get("medium")
                .or_else(|| src.get("landscape"))
                .and_then(|u| u.as_str())
                .unwrap_or(full_url)
                .to_string();
            let width = p.get("width").and_then(|x| x.as_i64()).unwrap_or(1920);
            let height = p.get("height").and_then(|x| x.as_i64()).unwrap_or(1080);

            out.push(RemoteWallpaper {
                id: format!("pexels-p-{id}"),
                title: alt,
                category: "Foto HD".to_string(),
                source: "pexels_photos".to_string(),
                media_type: "image".to_string(),
                thumbnail_url: thumb,
                video_url: full_url.to_string(),
                resolution: format!("{width}x{height}"),
                author,
            });
        }
    }

    Ok(out)
}

/// Searches Pixabay Video API (free official API key from pixabay.com/api/docs).
pub async fn search_pixabay(api_key: &str, query: &str) -> Result<Vec<RemoteWallpaper>, String> {
    if api_key.trim().is_empty() {
        return Err(
            "Agrega tu API key gratuita de Pixabay en Ajustes para buscar en Pixabay.".to_string(),
        );
    }
    let client = build_client()?;
    // Single keyword default because Pixabay matches all terms strictly
    let q = if query.trim().is_empty() {
        "nature"
    } else {
        query.trim()
    };

    let resp = client
        .get("https://pixabay.com/api/videos/")
        .query(&[
            ("key", api_key.trim()),
            ("q", q),
            ("per_page", "24"),
            ("safesearch", "true"),
        ])
        .send()
        .await
        .map_err(|e| format!("Error conectando con Pixabay: {e}"))?;

    if !resp.status().is_success() {
        let status = resp.status();
        let body = resp.text().await.unwrap_or_default();
        return Err(format!(
            "Pixabay respondió con error {status}. Verifica tu API key en Ajustes. ({body})"
        ));
    }

    let json: Value = resp
        .json()
        .await
        .map_err(|e| format!("Error leyendo respuesta de Pixabay: {e}"))?;

    let mut out = Vec::new();
    if let Some(hits) = json.get("hits").and_then(|h| h.as_array()) {
        for h in hits {
            let id = h
                .get("id")
                .map(|x| x.to_string())
                .unwrap_or_else(|| Uuid::new_v4().to_string());
            let tags = h
                .get("tags")
                .and_then(|t| t.as_str())
                .unwrap_or("Video Pixabay")
                .to_string();
            let author = h
                .get("user")
                .and_then(|u| u.as_str())
                .unwrap_or("Pixabay")
                .to_string();

            let videos = match h.get("videos") {
                Some(v) => v,
                None => continue,
            };

            let picked = videos
                .get("medium")
                .filter(|v| {
                    v.get("url")
                        .and_then(|u| u.as_str())
                        .map(|s| !s.is_empty())
                        .unwrap_or(false)
                })
                .or_else(|| videos.get("large"))
                .or_else(|| videos.get("small"));

            let Some(v) = picked else { continue };
            let Some(video_url) = v.get("url").and_then(|u| u.as_str()) else {
                continue;
            };
            if video_url.is_empty() {
                continue;
            }
            let thumb = v
                .get("thumbnail")
                .or_else(|| videos.get("small").and_then(|s| s.get("thumbnail")))
                .or_else(|| videos.get("tiny").and_then(|s| s.get("thumbnail")))
                .and_then(|t| t.as_str())
                .unwrap_or("")
                .to_string();
            let width = v.get("width").and_then(|x| x.as_i64()).unwrap_or(1920);
            let height = v.get("height").and_then(|x| x.as_i64()).unwrap_or(1080);

            out.push(RemoteWallpaper {
                id: format!("pixabay-{id}"),
                title: tags,
                category: "Video Pixabay".to_string(),
                source: "pixabay".to_string(),
                media_type: "video".to_string(),
                thumbnail_url: thumb,
                video_url: video_url.to_string(),
                resolution: format!("{width}x{height}"),
                author,
            });
        }
    }

    Ok(out)
}

fn safe_extension(url: &str, media_type: &str) -> &'static str {
    let lower = url.to_lowercase();
    if media_type == "image" {
        if lower.contains(".png") {
            "png"
        } else if lower.contains(".webp") {
            "webp"
        } else {
            "jpg"
        }
    } else if lower.contains(".webm") {
        "webm"
    } else if lower.contains(".mov") {
        "mov"
    } else {
        "mp4"
    }
}

/// Streams a remote video or image directly to %APPDATA%\CalmWall\wallpapers\ over HTTPS.
pub async fn download_remote_wallpaper(
    app: &AppHandle,
    store: &LibraryStore,
    remote: RemoteWallpaper,
) -> Result<WallpaperItem, String> {
    if !remote.video_url.starts_with("https://") {
        return Err("Solo se permiten descargas seguras por HTTPS.".to_string());
    }

    let client = reqwest::Client::builder()
        .user_agent("CalmWall/0.1 (Windows; Rust)")
        .https_only(true)
        .timeout(Duration::from_secs(600))
        .build()
        .map_err(|e| format!("Error creando cliente HTTP: {e}"))?;

    let resp = client
        .get(&remote.video_url)
        .send()
        .await
        .map_err(|e| format!("Error descargando archivo: {e}"))?;

    if !resp.status().is_success() {
        return Err(format!("El servidor devolvió error {}", resp.status()));
    }

    let total_bytes = resp.content_length();
    if let Some(total) = total_bytes {
        if total > MAX_DOWNLOAD_BYTES {
            return Err("El archivo supera el límite seguro de 250 MB.".to_string());
        }
    }

    let ext = safe_extension(&remote.video_url, &remote.media_type);
    let id = Uuid::new_v4().to_string();
    let dest_path = store.wallpapers_dir.join(format!("{id}.{ext}"));

    let mut file = tokio::fs::File::create(&dest_path)
        .await
        .map_err(|e| format!("No se pudo crear archivo local: {e}"))?;

    let mut stream = resp.bytes_stream();
    let mut downloaded: u64 = 0;
    let mut last_emitted_pct: i32 = -1;

    while let Some(chunk_res) = stream.next().await {
        let chunk = chunk_res.map_err(|e| format!("Error leyendo descarga: {e}"))?;
        downloaded += chunk.len() as u64;
        if downloaded > MAX_DOWNLOAD_BYTES {
            let _ = tokio::fs::remove_file(&dest_path).await;
            return Err("Descarga cancelada: supera el límite seguro de 250 MB.".to_string());
        }
        file.write_all(&chunk)
            .await
            .map_err(|e| format!("Error escribiendo disco: {e}"))?;

        let pct = match total_bytes {
            Some(total) if total > 0 => ((downloaded as f64 / total as f64) * 100.0) as f32,
            _ => 0.0,
        };
        let pct_int = pct as i32;
        if pct_int != last_emitted_pct {
            last_emitted_pct = pct_int;
            let _ = app.emit(
                "download-progress",
                DownloadProgressEvent {
                    remote_id: remote.id.clone(),
                    title: remote.title.clone(),
                    downloaded_bytes: downloaded,
                    total_bytes,
                    percent: pct,
                    status: "downloading".to_string(),
                },
            );
        }
    }

    file.flush()
        .await
        .map_err(|e| format!("Error finalizando archivo: {e}"))?;

    let item = WallpaperItem {
        id,
        title: remote.title.clone(),
        file_path: dest_path.to_string_lossy().to_string(),
        thumbnail_url: if remote.thumbnail_url.is_empty() {
            None
        } else {
            Some(remote.thumbnail_url)
        },
        source: remote.source,
        category: remote.category,
        media_type: remote.media_type,
        added_at: Local::now().format("%Y-%m-%d %H:%M").to_string(),
        file_size_bytes: downloaded,
    };

    let saved = store.add_downloaded_item(item)?;

    let _ = app.emit(
        "download-progress",
        DownloadProgressEvent {
            remote_id: remote.id,
            title: remote.title,
            downloaded_bytes: downloaded,
            total_bytes,
            percent: 100.0,
            status: "done".to_string(),
        },
    );

    Ok(saved)
}

/// Ensures CalmWall always has a calming default HD wallpaper downloaded locally over valid HTTPS
/// (via Wallhaven public API, no API key required) so it participates in the smooth random playlist.
pub async fn ensure_default_wallpaper(store: &LibraryStore) -> Result<Option<WallpaperItem>, String> {
    let existing = store.load_library();
    if existing.iter().any(|w| w.source == "default") {
        return Ok(None);
    }

    let candidates = search_wallhaven("calm mountains lake sunset").await?;
    let chosen = candidates
        .into_iter()
        .next()
        .ok_or_else(|| "No se encontró fondo por defecto.".to_string())?;

    let client = build_client()?;
    let resp = client
        .get(&chosen.video_url)
        .send()
        .await
        .map_err(|e| format!("Error descargando fondo por defecto: {e}"))?;

    if !resp.status().is_success() {
        return Err(format!("Error HTTP {} descargando fondo por defecto", resp.status()));
    }

    let ext = safe_extension(&chosen.video_url, "image");
    let dest_path = store.wallpapers_dir.join(format!("default-calm.{ext}"));
    let mut file = tokio::fs::File::create(&dest_path)
        .await
        .map_err(|e| format!("Error creando archivo por defecto: {e}"))?;

    let mut stream = resp.bytes_stream();
    let mut downloaded: u64 = 0;
    while let Some(chunk_res) = stream.next().await {
        let chunk = chunk_res.map_err(|e| format!("Error leyendo fondo por defecto: {e}"))?;
        downloaded += chunk.len() as u64;
        if downloaded > MAX_DOWNLOAD_BYTES {
            let _ = tokio::fs::remove_file(&dest_path).await;
            return Err("Archivo por defecto demasiado grande.".to_string());
        }
        file.write_all(&chunk)
            .await
            .map_err(|e| format!("Error escribiendo fondo por defecto: {e}"))?;
    }
    let _ = file.flush().await;

    let item = WallpaperItem {
        id: "default-calm-wallpaper".to_string(),
        title: "Paisaje calmado (Por defecto)".to_string(),
        file_path: dest_path.to_string_lossy().to_string(),
        thumbnail_url: Some(chosen.thumbnail_url),
        source: "default".to_string(),
        category: "Por defecto".to_string(),
        media_type: "image".to_string(),
        added_at: Local::now().format("%Y-%m-%d %H:%M").to_string(),
        file_size_bytes: downloaded,
    };

    let saved = store.add_downloaded_item(item)?;
    Ok(Some(saved))
}
