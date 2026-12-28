import { convertFileSrc, invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";

interface MonitorInfo {
  index: number;
  name: string;
  x: number;
  y: number;
  width: number;
  height: number;
  isPrimary: boolean;
}

interface MonitorStatus {
  info: MonitorInfo;
  wallpaperId: string | null;
  isPlaying: boolean;
  isCovered: boolean;
}

interface EngineStatus {
  mpvFound: boolean;
  mpvPath: string | null;
  monitors: MonitorStatus[];
  globalPaused: boolean;
}

interface WallpaperItem {
  id: string;
  title: string;
  filePath: string;
  thumbnailUrl: string | null;
  source: string;
  category: string;
  mediaType?: string;
  addedAt: string;
  fileSizeBytes: number;
}

interface AppConfig {
  monitorWallpapers: Record<string, string>;
  sameOnAllMonitors: boolean;
  occlusionMode: "pauseCoveredMonitor" | "alwaysPlay" | "pauseAllOnFullscreen";
  ecoFpsCap: number;
  playbackSpeed: number;
  muted: boolean;
  volume: number;
  dailyRandom: boolean;
  playlistShuffle: boolean;
  smoothFade: boolean;
  lastRandomDate: string | null;
  autostart: boolean;
  pexelsApiKey: string;
  pixabayApiKey: string;
  mpvPath: string | null;
}

interface RemoteWallpaper {
  id: string;
  title: string;
  category: string;
  source: string;
  mediaType: string;
  thumbnailUrl: string;
  videoUrl: string;
  resolution: string;
  author: string;
}

interface DownloadProgressEvent {
  remoteId: string;
  title: string;
  downloadedBytes: number;
  totalBytes: number | null;
  percent: number;
  status: string;
}

let config: AppConfig;
let status: EngineStatus;
let library: WallpaperItem[] = [];
let currentSource = "wallhaven";
let exploreLoaded = false;

const toastBar = document.getElementById("toast-bar") as HTMLDivElement;
let toastTimer: number | undefined;

function showToast(msg: string, isError = false) {
  toastBar.textContent = msg;
  toastBar.className = isError ? "toast error" : "toast";
  window.clearTimeout(toastTimer);
  toastTimer = window.setTimeout(() => {
    toastBar.classList.add("hidden");
  }, 4200);
}

function formatSize(bytes: number): string {
  if (!bytes) return "";
  const mb = bytes / (1024 * 1024);
  return `${mb.toFixed(1)} MB`;
}

function escapeHtml(text: string): string {
  return text
    .replaceAll("&", "&amp;")
    .replaceAll("<", "&lt;")
    .replaceAll(">", "&gt;")
    .replaceAll('"', "&quot;");
}

async function refreshAll() {
  try {
    [config, status, library] = await Promise.all([
      invoke<AppConfig>("get_config"),
      invoke<EngineStatus>("get_status"),
      invoke<WallpaperItem[]>("get_library"),
    ]);
    renderSidebarStatus();
    renderLibrary();
    renderMonitors();
    renderSettings();
  } catch (err) {
    showToast(`Error cargando estado: ${err}`, true);
  }
}

function renderSidebarStatus() {
  const dot = document.getElementById("engine-dot")!;
  const label = document.getElementById("engine-label")!;
  const pauseBtn = document.getElementById("btn-pause-toggle")!;

  if (!status.mpvFound) {
    dot.className = "dot warn";
    label.textContent = "mpv.exe no encontrado";
  } else if (status.globalPaused) {
    dot.className = "dot warn";
    label.textContent = "Pausado manualmente";
  } else {
    const playingCount = status.monitors.filter((m) => m.isPlaying).length;
    dot.className = "dot ok";
    label.textContent = `${playingCount}/${status.monitors.length} pantallas activas`;
  }

  pauseBtn.textContent = status.globalPaused ? "▶ Reanudar" : "⏸ Pausar";
}

function renderLibrary() {
  const grid = document.getElementById("library-grid")!;
  const targetWrap = document.getElementById("target-monitor-wrap")!;
  const targetSelect = document.getElementById("target-monitor-select") as HTMLSelectElement;

  const quickDaily = document.getElementById("quick-daily-toggle") as HTMLInputElement;
  quickDaily.checked = config.dailyRandom;
  const playlistBtn = document.getElementById("btn-playlist-shuffle") as HTMLButtonElement;
  playlistBtn.textContent = config.playlistShuffle
    ? "● Aleatorio fluido activo"
    : "▶ Aleatorio fluido";
  const desc = document.getElementById("daily-banner-desc")!;
  desc.textContent = config.playlistShuffle
    ? `Reproduciendo tus ${library.length} videos en orden aleatorio con transición difuminada a oscuro.`
    : "Rota todos tus videos (y el fondo por defecto) con transición difuminada, o elige 1 solo video abajo (también suaviza su reinicio).";

  if (!config.sameOnAllMonitors && status.monitors.length > 1) {
    targetWrap.classList.remove("hidden");
    const prev = targetSelect.value;
    targetSelect.innerHTML =
      `<option value="all">Todos los monitores</option>` +
      status.monitors
        .map(
          (m) =>
            `<option value="${m.info.index}">Monitor ${m.info.index + 1} (${m.info.width}×${m.info.height})</option>`
        )
        .join("");
    if (prev) targetSelect.value = prev;
  } else {
    targetWrap.classList.add("hidden");
  }

  if (library.length === 0) {
    grid.innerHTML = `
      <div class="empty-state">
        <h3>Aún no tienes fondos instalados</h3>
        <p class="muted">Sube un video local (.mp4, .webm, .mov) o ve a <strong>Explorar y Descargar</strong> para bajar paisajes 4K/1080p fluidos.</p>
        <div style="display:flex;gap:10px;margin-top:8px;">
          <button class="btn btn-primary" id="empty-go-explore" type="button">Explorar animaciones gratis</button>
          <button class="btn btn-secondary" id="empty-import" type="button">Subir video local</button>
        </div>
      </div>
    `;
    document.getElementById("empty-go-explore")?.addEventListener("click", () => switchTab("explore"));
    document.getElementById("empty-import")?.addEventListener("click", handleImportLocal);
    return;
  }

  const activeIds = new Set(status.monitors.map((m) => m.wallpaperId).filter(Boolean));

  grid.innerHTML = library
    .map((item) => {
      const isActive = activeIds.has(item.id);
      const isImg =
        item.mediaType === "image" ||
        /\.(jpg|jpeg|png|webp)$/i.test(item.filePath);
      const thumbMarkup = item.thumbnailUrl
        ? `<img src="${escapeHtml(item.thumbnailUrl)}" alt="${escapeHtml(item.title)}" loading="lazy" />`
        : isImg
          ? `<img src="${escapeHtml(convertFileSrc(item.filePath))}" alt="${escapeHtml(item.title)}" loading="lazy" />`
          : `<video src="${escapeHtml(convertFileSrc(item.filePath))}#t=1" muted preload="metadata"></video>`;

      return `
        <article class="wall-card ${isActive ? "active-wall" : ""}" data-id="${escapeHtml(item.id)}">
          <div class="thumb-box" data-apply="${escapeHtml(item.id)}">
            ${thumbMarkup}
            <div class="badge-row">
              <span class="badge">${escapeHtml(item.category)}</span>
              ${isActive ? `<span class="badge active">Activo</span>` : ""}
            </div>
          </div>
          <div class="card-body">
            <div class="card-title" title="${escapeHtml(item.title)}">${escapeHtml(item.title)}</div>
            <div class="card-meta">${escapeHtml(item.source)} · ${formatSize(item.fileSizeBytes)}</div>
            <div class="card-actions">
              <button class="btn ${isActive ? "btn-secondary" : "btn-primary"}" data-apply="${escapeHtml(item.id)}" type="button">
                ${isActive ? "Aplicado" : "Aplicar"}
              </button>
              <button class="btn btn-danger btn-icon" data-delete="${escapeHtml(item.id)}" type="button" title="Eliminar de la biblioteca">
                ✕
              </button>
            </div>
          </div>
        </article>
      `;
    })
    .join("");

  grid.querySelectorAll<HTMLElement>("[data-apply]").forEach((el) => {
    el.addEventListener("click", async () => {
      const id = el.dataset.apply!;
      const monitorIndex =
        !config.sameOnAllMonitors && targetSelect.value !== "all"
          ? Number(targetSelect.value)
          : null;
      try {
        status = await invoke<EngineStatus>("apply_wallpaper", {
          wallpaperId: id,
          monitorIndex,
        });
        config = await invoke<AppConfig>("get_config");
        renderSidebarStatus();
        renderLibrary();
        renderMonitors();
        showToast("Fondo aplicado correctamente.");
      } catch (err) {
        showToast(`No se pudo aplicar el fondo: ${err}`, true);
      }
    });
  });

  grid.querySelectorAll<HTMLElement>("[data-delete]").forEach((el) => {
    el.addEventListener("click", async () => {
      const id = el.dataset.delete!;
      try {
        await invoke("delete_wallpaper", { id });
        await refreshAll();
        showToast("Fondo eliminado de la biblioteca.");
      } catch (err) {
        showToast(`Error al eliminar: ${err}`, true);
      }
    });
  });
}

function renderMonitors() {
  const container = document.getElementById("monitors-visual")!;
  container.innerHTML = status.monitors
    .map((m) => {
      const wall = library.find((w) => w.id === m.wallpaperId);
      const chipClass = m.isPlaying ? "playing" : m.isCovered ? "covered" : "";
      const chipText = m.isPlaying
        ? "● Reproduciendo"
        : m.isCovered
          ? "⏸ Pausado (ventana encima)"
          : "Detenido";

      return `
        <div class="monitor-box ${m.isPlaying ? "playing" : ""}">
          <div class="monitor-header">
            <strong>Monitor ${m.info.index + 1} ${m.info.isPrimary ? "(Principal)" : ""}</strong>
            <span class="status-chip ${chipClass}">${chipText}</span>
          </div>
          <div class="muted">${m.info.width} × ${m.info.height} · Posición (${m.info.x}, ${m.info.y})</div>
          <div style="margin-top:6px;font-size:13px;">
            Fondo actual: <strong>${
              m.wallpaperId === "__playlist__"
                ? "Playlist aleatoria fluida (todos los videos)"
                : wall
                  ? escapeHtml(wall.title)
                  : "Ninguno"
            }</strong>
          </div>
        </div>
      `;
    })
    .join("");

  document
    .querySelectorAll<HTMLInputElement>('input[name="occlusion-mode"]')
    .forEach((radio) => {
      radio.checked = radio.value === config.occlusionMode;
    });

  (document.getElementById("same-all-monitors") as HTMLInputElement).checked =
    config.sameOnAllMonitors;
}

function renderSettings() {
  (document.getElementById("smooth-fade-toggle") as HTMLInputElement).checked = config.smoothFade;
  (document.getElementById("eco-fps-select") as HTMLSelectElement).value = String(
    config.ecoFpsCap
  );
  const speedRange = document.getElementById("speed-range") as HTMLInputElement;
  speedRange.value = String(config.playbackSpeed);
  document.getElementById("speed-value")!.textContent = `${config.playbackSpeed.toFixed(1)}x`;

  (document.getElementById("mute-toggle") as HTMLInputElement).checked = config.muted;
  const volRange = document.getElementById("volume-range") as HTMLInputElement;
  volRange.value = String(config.volume);
  document.getElementById("volume-value")!.textContent = `${config.volume}%`;

  (document.getElementById("settings-daily-toggle") as HTMLInputElement).checked =
    config.dailyRandom;
  (document.getElementById("autostart-toggle") as HTMLInputElement).checked = config.autostart;
  (document.getElementById("pexels-key") as HTMLInputElement).value = config.pexelsApiKey;
  (document.getElementById("pixabay-key") as HTMLInputElement).value = config.pixabayApiKey;
}

async function saveConfigPatch(patch: Partial<AppConfig>) {
  try {
    config = await invoke<AppConfig>("update_config", {
      newConfig: { ...config, ...patch },
    });
    status = await invoke<EngineStatus>("get_status");
    renderSidebarStatus();
    renderLibrary();
    renderMonitors();
    renderSettings();
  } catch (err) {
    showToast(`Error guardando ajustes: ${err}`, true);
  }
}

async function handleImportLocal() {
  try {
    const imported = await invoke<WallpaperItem | null>("import_local_video_dialog");
    if (imported) {
      await refreshAll();
      showToast(`"${imported.title}" agregado a tu biblioteca.`);
    }
  } catch (err) {
    showToast(`Error importando video: ${err}`, true);
  }
}

async function loadExplore() {
  const grid = document.getElementById("explore-grid")!;
  const query = (document.getElementById("explore-query") as HTMLInputElement).value.trim();

  grid.innerHTML = `<div class="empty-state"><p class="muted">Cargando catálogo de animaciones...</p></div>`;

  try {
    const items = await invoke<RemoteWallpaper[]>("browse_remote_wallpapers", {
      source: currentSource,
      query,
    });

    exploreLoaded = true;

    if (items.length === 0) {
      grid.innerHTML = `<div class="empty-state"><p class="muted">No se encontraron resultados para esa búsqueda.</p></div>`;
      return;
    }

    grid.innerHTML = items
      .map(
        (item, idx) => `
        <article class="wall-card">
          <div class="thumb-box">
            ${
              item.thumbnailUrl
                ? `<img src="${escapeHtml(item.thumbnailUrl)}" alt="${escapeHtml(item.title)}" loading="lazy" />`
                : `<div class="thumb-placeholder">▶</div>`
            }
            <div class="badge-row">
              <span class="badge">${escapeHtml(item.category)}</span>
              <span class="badge">${escapeHtml(item.resolution)}</span>
            </div>
          </div>
          <div class="card-body">
            <div class="card-title" title="${escapeHtml(item.title)}">${escapeHtml(item.title)}</div>
            <div class="card-meta">${escapeHtml(item.author)}</div>
            <div class="card-actions">
              <button class="btn btn-primary" data-download-idx="${idx}" type="button">
                ↓ Descargar e instalar
              </button>
            </div>
          </div>
        </article>
      `
      )
      .join("");

    grid.querySelectorAll<HTMLButtonElement>("[data-download-idx]").forEach((btn) => {
      btn.addEventListener("click", async () => {
        const idx = Number(btn.dataset.downloadIdx);
        const remote = items[idx];
        btn.disabled = true;
        btn.textContent = "Descargando...";
        try {
          const saved = await invoke<WallpaperItem>("download_wallpaper", { remote });
          await refreshAll();
          btn.textContent = "✓ Instalado";
          showToast(`"${saved.title}" descargado y listo en tu Biblioteca.`);
        } catch (err) {
          btn.disabled = false;
          btn.textContent = "↓ Reintentar";
          showToast(`Error descargando: ${err}`, true);
        }
      });
    });
  } catch (err) {
    grid.innerHTML = `
      <div class="empty-state">
        <p>${escapeHtml(String(err))}</p>
      </div>
    `;
  }
}

function switchTab(tabName: string) {
  document.querySelectorAll(".nav-item").forEach((b) => {
    b.classList.toggle("active", (b as HTMLElement).dataset.tab === tabName);
  });
  document.querySelectorAll(".tab-panel").forEach((p) => {
    p.classList.toggle("active", p.id === `tab-${tabName}`);
  });
  if (tabName === "explore" && !exploreLoaded) {
    loadExplore();
  }
}

function bindEvents() {
  document.querySelectorAll<HTMLButtonElement>(".nav-item").forEach((btn) => {
    btn.addEventListener("click", () => switchTab(btn.dataset.tab!));
  });

  document.getElementById("btn-import-video")!.addEventListener("click", handleImportLocal);

  document.getElementById("btn-random-now")!.addEventListener("click", async () => {
    try {
      const picked = await invoke<WallpaperItem>("randomize_wallpaper");
      await refreshAll();
      showToast(`Fondo aleatorio aplicado: ${picked.title}`);
    } catch (err) {
      showToast(`${err}`, true);
    }
  });

  document.getElementById("btn-pause-toggle")!.addEventListener("click", async () => {
    status = await invoke<EngineStatus>("toggle_global_pause");
    renderSidebarStatus();
    renderMonitors();
  });

  document.getElementById("btn-stop-all")!.addEventListener("click", async () => {
    status = await invoke<EngineStatus>("stop_all_wallpapers");
    renderSidebarStatus();
    renderLibrary();
    renderMonitors();
    showToast("Fondos detenidos.");
  });

  document.getElementById("btn-refresh-monitors")!.addEventListener("click", refreshAll);

  document.getElementById("btn-playlist-shuffle")!.addEventListener("click", async () => {
    try {
      status = await invoke<EngineStatus>("start_playlist_shuffle");
      config = await invoke<AppConfig>("get_config");
      renderSidebarStatus();
      renderLibrary();
      renderMonitors();
      showToast("Playlist aleatoria fluida activada con transición difuminada.");
    } catch (err) {
      showToast(`${err}`, true);
    }
  });

  document.getElementById("smooth-fade-toggle")!.addEventListener("change", (e) => {
    saveConfigPatch({ smoothFade: (e.target as HTMLInputElement).checked });
  });

  document.getElementById("quick-daily-toggle")!.addEventListener("change", (e) => {
    saveConfigPatch({ dailyRandom: (e.target as HTMLInputElement).checked });
  });

  document.getElementById("settings-daily-toggle")!.addEventListener("change", (e) => {
    saveConfigPatch({ dailyRandom: (e.target as HTMLInputElement).checked });
  });

  document
    .querySelectorAll<HTMLInputElement>('input[name="occlusion-mode"]')
    .forEach((radio) => {
      radio.addEventListener("change", () => {
        if (radio.checked) {
          saveConfigPatch({
            occlusionMode: radio.value as AppConfig["occlusionMode"],
          });
        }
      });
    });

  document.getElementById("same-all-monitors")!.addEventListener("change", (e) => {
    saveConfigPatch({ sameOnAllMonitors: (e.target as HTMLInputElement).checked });
  });

  document.getElementById("eco-fps-select")!.addEventListener("change", (e) => {
    saveConfigPatch({ ecoFpsCap: Number((e.target as HTMLSelectElement).value) });
  });

  const speedRange = document.getElementById("speed-range") as HTMLInputElement;
  speedRange.addEventListener("input", () => {
    document.getElementById("speed-value")!.textContent = `${Number(speedRange.value).toFixed(1)}x`;
  });
  speedRange.addEventListener("change", () => {
    saveConfigPatch({ playbackSpeed: Number(speedRange.value) });
  });

  document.getElementById("mute-toggle")!.addEventListener("change", (e) => {
    saveConfigPatch({ muted: (e.target as HTMLInputElement).checked });
  });

  const volRange = document.getElementById("volume-range") as HTMLInputElement;
  volRange.addEventListener("input", () => {
    document.getElementById("volume-value")!.textContent = `${volRange.value}%`;
  });
  volRange.addEventListener("change", () => {
    saveConfigPatch({ volume: Number(volRange.value) });
  });

  document.getElementById("autostart-toggle")!.addEventListener("change", (e) => {
    saveConfigPatch({ autostart: (e.target as HTMLInputElement).checked });
  });

  document.getElementById("btn-save-keys")!.addEventListener("click", async () => {
    await saveConfigPatch({
      pexelsApiKey: (document.getElementById("pexels-key") as HTMLInputElement).value.trim(),
      pixabayApiKey: (document.getElementById("pixabay-key") as HTMLInputElement).value.trim(),
    });
    showToast("Ajustes y API keys guardados.");
  });

  document.querySelectorAll<HTMLButtonElement>(".seg-btn").forEach((btn) => {
    btn.addEventListener("click", () => {
      document.querySelectorAll(".seg-btn").forEach((b) => b.classList.remove("active"));
      btn.classList.add("active");
      currentSource = btn.dataset.source!;
      loadExplore();
    });
  });

  document.getElementById("explore-search-form")!.addEventListener("submit", (e) => {
    e.preventDefault();
    loadExplore();
  });

  // Live download progress bar
  const progressCard = document.getElementById("download-progress-card")!;
  const progressTitle = document.getElementById("download-title")!;
  const progressPercent = document.getElementById("download-percent")!;
  const progressBar = document.getElementById("download-progress-bar") as HTMLProgressElement;

  listen<DownloadProgressEvent>("download-progress", (event) => {
    const p = event.payload;
    if (p.status === "done") {
      progressCard.classList.add("hidden");
      return;
    }
    progressCard.classList.remove("hidden");
    progressTitle.textContent = `Descargando: ${p.title}`;
    const pct = Math.round(p.percent);
    progressPercent.textContent = p.totalBytes ? `${pct}%` : formatSize(p.downloadedBytes);
    progressBar.value = pct;
  });

  // Gentle UI refresh every 3s while panel is open (0 cost when panel is closed!)
  window.setInterval(async () => {
    try {
      status = await invoke<EngineStatus>("get_status");
      renderSidebarStatus();
      renderMonitors();
    } catch {
      // ignore transient errors
    }
  }, 3000);
}

bindEvents();
refreshAll();
