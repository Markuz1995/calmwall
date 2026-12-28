import { convertFileSrc, invoke } from "@tauri-apps/api/core";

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
  gpuReady: boolean;
  mpvFound: boolean;
  monitors: MonitorStatus[];
  globalPaused: boolean;
}

interface ShaderSceneInfo {
  id: string;
  sceneNum: number;
  title: string;
  subtitle: string;
  gradientCss: string;
}

interface WallpaperItem {
  id: string;
  title: string;
  filePath: string;
  source: string;
  category: string;
  mediaType: string;
  overlayId: number;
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
  lastRandomDate: string | null;
  autostart: boolean;
  mpvPath: string | null;
}

let config: AppConfig;
let status: EngineStatus;
let scenes: ShaderSceneInfo[] = [];
let library: WallpaperItem[] = [];

const toastBar = document.getElementById("toast-bar") as HTMLDivElement;
let toastTimer: number | undefined;

function showToast(msg: string, isError = false) {
  toastBar.textContent = msg;
  toastBar.className = isError ? "toast error" : "toast";
  window.clearTimeout(toastTimer);
  toastTimer = window.setTimeout(() => {
    toastBar.classList.add("hidden");
  }, 4000);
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

function getWallpaperLabel(id: string | null): string {
  if (!id) return "Ninguno";
  const s = scenes.find((x) => x.id === id);
  if (s) return `${s.title} (GPU Infinito)`;
  const w = library.find((x) => x.id === id);
  if (w) return w.title;
  return id;
}

async function refreshAll() {
  try {
    [scenes, config, status, library] = await Promise.all([
      invoke<ShaderSceneInfo[]>("get_shader_scenes"),
      invoke<AppConfig>("get_config"),
      invoke<EngineStatus>("get_status"),
      invoke<WallpaperItem[]>("get_library"),
    ]);
    renderSidebarStatus();
    renderScenes();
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

  if (status.globalPaused) {
    dot.className = "dot warn";
    label.textContent = "Pausado manualmente";
  } else {
    const playingCount = status.monitors.filter((m) => m.isPlaying).length;
    dot.className = "dot ok";
    label.textContent = `GPU · ${playingCount}/${status.monitors.length} pantallas activas`;
  }

  pauseBtn.textContent = status.globalPaused ? "▶ Reanudar" : "⏸ Pausar";
}

function getSelectedMonitorTarget(): number | null {
  const targetSelect = document.getElementById("target-monitor-select") as HTMLSelectElement;
  if (!config.sameOnAllMonitors && targetSelect && targetSelect.value && targetSelect.value !== "all") {
    return Number(targetSelect.value);
  }
  return null;
}

function renderScenes() {
  const grid = document.getElementById("scenes-grid")!;
  const targetWrap = document.getElementById("target-monitor-wrap")!;
  const targetSelect = document.getElementById("target-monitor-select") as HTMLSelectElement;

  const quickDaily = document.getElementById("quick-daily-toggle") as HTMLInputElement;
  quickDaily.checked = config.dailyRandom;
  const desc = document.getElementById("daily-banner-desc")!;
  desc.textContent = config.lastRandomDate
    ? `Último cambio automático: ${config.lastRandomDate}. Flujo 100% continuo sin cortes.`
    : "Cambia automáticamente a una nueva escena relajante cada día.";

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

  const activeIds = new Set(status.monitors.map((m) => m.wallpaperId).filter(Boolean));

  grid.innerHTML = scenes
    .map((scene) => {
      const isActive = activeIds.has(scene.id);
      return `
        <article class="wall-card ${isActive ? "active-wall" : ""}">
          <div class="thumb-box" data-apply-scene="${escapeHtml(scene.id)}" style="background:${escapeHtml(scene.gradientCss)};">
            <div class="badge-row">
              <span class="badge">∞ GPU</span>
              ${isActive ? `<span class="badge active">Activo</span>` : ""}
            </div>
          </div>
          <div class="card-body">
            <div class="card-title">${escapeHtml(scene.title)}</div>
            <div class="card-meta">${escapeHtml(scene.subtitle)}</div>
            <div class="card-actions">
              <button class="btn ${isActive ? "btn-secondary" : "btn-primary"}" data-apply-scene="${escapeHtml(scene.id)}" type="button">
                ${isActive ? "Aplicado" : "Aplicar escena"}
              </button>
            </div>
          </div>
        </article>
      `;
    })
    .join("");

  grid.querySelectorAll<HTMLElement>("[data-apply-scene]").forEach((el) => {
    el.addEventListener("click", async () => {
      const id = el.dataset.applyScene!;
      try {
        status = await invoke<EngineStatus>("apply_wallpaper", {
          wallpaperId: id,
          monitorIndex: getSelectedMonitorTarget(),
        });
        renderSidebarStatus();
        renderScenes();
        renderLibrary();
        renderMonitors();
        showToast("Escena infinita aplicada en GPU.");
      } catch (err) {
        showToast(`Error aplicando escena: ${err}`, true);
      }
    });
  });
}

function renderLibrary() {
  const grid = document.getElementById("library-grid")!;

  if (library.length === 0) {
    grid.innerHTML = `
      <div class="empty-state">
        <h3>Sin imágenes o videos locales todavía</h3>
        <p class="muted">Sube cualquier imagen (.jpg, .png, .webp) para convertirla en una <strong>Imagen Viva</strong> con lluvia, luciérnagas, niebla o estrellas infinitas en GPU.</p>
        <button class="btn btn-primary" id="empty-import" type="button" style="margin-top:8px;">+ Subir imagen o video</button>
      </div>
    `;
    document.getElementById("empty-import")?.addEventListener("click", handleImportLocal);
    return;
  }

  const activeIds = new Set(status.monitors.map((m) => m.wallpaperId).filter(Boolean));

  grid.innerHTML = library
    .map((item) => {
      const isActive = activeIds.has(item.id);
      const isImg = item.mediaType === "image";
      const thumbMarkup = isImg
        ? `<img src="${escapeHtml(convertFileSrc(item.filePath))}" alt="${escapeHtml(item.title)}" loading="lazy" />`
        : `<video src="${escapeHtml(convertFileSrc(item.filePath))}#t=1" muted preload="metadata"></video>`;

      const overlayControl = isImg
        ? `
          <select class="overlay-select" data-overlay-id="${escapeHtml(item.id)}" aria-label="Efecto GPU">
            <option value="2" ${item.overlayId === 2 ? "selected" : ""}>✨ Luciérnagas (GPU)</option>
            <option value="1" ${item.overlayId === 1 ? "selected" : ""}>🌧 Lluvia suave (GPU)</option>
            <option value="3" ${item.overlayId === 3 ? "selected" : ""}>🌫 Niebla lenta (GPU)</option>
            <option value="4" ${item.overlayId === 4 ? "selected" : ""}>✦ Estrellas (GPU)</option>
            <option value="0" ${item.overlayId === 0 ? "selected" : ""}>Imagen limpia (Sin efecto)</option>
          </select>
        `
        : "";

      return `
        <article class="wall-card ${isActive ? "active-wall" : ""}">
          <div class="thumb-box" data-apply="${escapeHtml(item.id)}">
            ${thumbMarkup}
            <div class="badge-row">
              <span class="badge">${escapeHtml(item.category)}</span>
              ${isActive ? `<span class="badge active">Activo</span>` : ""}
            </div>
          </div>
          <div class="card-body">
            <div class="card-title" title="${escapeHtml(item.title)}">${escapeHtml(item.title)}</div>
            <div class="card-meta">${formatSize(item.fileSizeBytes)}</div>
            ${overlayControl}
            <div class="card-actions">
              <button class="btn ${isActive ? "btn-secondary" : "btn-primary"}" data-apply="${escapeHtml(item.id)}" type="button">
                ${isActive ? "Aplicado" : "Aplicar"}
              </button>
              <button class="btn btn-danger btn-icon" data-delete="${escapeHtml(item.id)}" type="button" title="Eliminar">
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
      try {
        status = await invoke<EngineStatus>("apply_wallpaper", {
          wallpaperId: id,
          monitorIndex: getSelectedMonitorTarget(),
        });
        renderSidebarStatus();
        renderScenes();
        renderLibrary();
        renderMonitors();
        showToast("Fondo aplicado correctamente.");
      } catch (err) {
        showToast(`No se pudo aplicar: ${err}`, true);
      }
    });
  });

  grid.querySelectorAll<HTMLSelectElement>("[data-overlay-id]").forEach((sel) => {
    sel.addEventListener("change", async () => {
      const id = sel.dataset.overlayId!;
      const overlayId = Number(sel.value);
      try {
        status = await invoke<EngineStatus>("set_image_overlay", { id, overlayId });
        library = await invoke<WallpaperItem[]>("get_library");
        showToast("Efecto GPU actualizado.");
      } catch (err) {
        showToast(`Error cambiando efecto: ${err}`, true);
      }
    });
  });

  grid.querySelectorAll<HTMLElement>("[data-delete]").forEach((el) => {
    el.addEventListener("click", async () => {
      const id = el.dataset.delete!;
      try {
        await invoke("delete_wallpaper", { id });
        await refreshAll();
        showToast("Fondo eliminado.");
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
      const chipClass = m.isPlaying ? "playing" : m.isCovered ? "covered" : "";
      const chipText = m.isPlaying
        ? "● Reproduciendo (GPU)"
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
            Escena actual: <strong>${escapeHtml(getWallpaperLabel(m.wallpaperId))}</strong>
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
  (document.getElementById("eco-fps-select") as HTMLSelectElement).value = String(
    config.ecoFpsCap === 60 ? 60 : 30
  );
  const speedRange = document.getElementById("speed-range") as HTMLInputElement;
  speedRange.value = String(config.playbackSpeed);
  document.getElementById("speed-value")!.textContent = `${config.playbackSpeed.toFixed(1)}x`;

  (document.getElementById("settings-daily-toggle") as HTMLInputElement).checked =
    config.dailyRandom;
  (document.getElementById("autostart-toggle") as HTMLInputElement).checked = config.autostart;
}

async function saveConfigPatch(patch: Partial<AppConfig>) {
  try {
    config = await invoke<AppConfig>("update_config", {
      newConfig: { ...config, ...patch },
    });
    status = await invoke<EngineStatus>("get_status");
    renderSidebarStatus();
    renderScenes();
    renderLibrary();
    renderMonitors();
    renderSettings();
  } catch (err) {
    showToast(`Error guardando ajustes: ${err}`, true);
  }
}

async function handleImportLocal() {
  try {
    const imported = await invoke<WallpaperItem | null>("import_local_media_dialog");
    if (imported) {
      await refreshAll();
      showToast(`"${imported.title}" agregado. Haz clic para aplicarlo.`);
    }
  } catch (err) {
    showToast(`Error importando archivo: ${err}`, true);
  }
}

function switchTab(tabName: string) {
  document.querySelectorAll(".nav-item").forEach((b) => {
    b.classList.toggle("active", (b as HTMLElement).dataset.tab === tabName);
  });
  document.querySelectorAll(".tab-panel").forEach((p) => {
    p.classList.toggle("active", p.id === `tab-${tabName}`);
  });
}

function bindEvents() {
  document.querySelectorAll<HTMLButtonElement>(".nav-item").forEach((btn) => {
    btn.addEventListener("click", () => switchTab(btn.dataset.tab!));
  });

  document.getElementById("btn-import-media")!.addEventListener("click", handleImportLocal);

  document.getElementById("btn-random-now")!.addEventListener("click", async () => {
    try {
      const pickedId = await invoke<string>("randomize_wallpaper");
      await refreshAll();
      showToast(`Escena aleatoria: ${getWallpaperLabel(pickedId)}`);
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
    renderScenes();
    renderLibrary();
    renderMonitors();
    showToast("Fondos detenidos.");
  });

  document.getElementById("btn-refresh-monitors")!.addEventListener("click", refreshAll);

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

  document.getElementById("autostart-toggle")!.addEventListener("change", (e) => {
    saveConfigPatch({ autostart: (e.target as HTMLInputElement).checked });
  });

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
