# 🌊 CalmWall

**Gestor ultraligero y seguro de fondos de pantalla dinámicos (videos e imágenes HD/4K) para Windows 11**, construido en **Rust + Tauri v2**.

Diseñado para ofrecer fondos fluidos y relajantes en configuraciones **multimonitor** con el **mínimo consumo de CPU, GPU y RAM**, sin telemetría y 100% open-source.

[![Release](https://img.shields.io/github/v/release/Markuz1995/calmwall?style=flat-square&color=14b8a6)](https://github.com/Markuz1995/calmwall/releases/latest)
[![Platform](https://img.shields.io/badge/Windows-11%20(24H2%2B)-0078d4?style=flat-square)](https://github.com/Markuz1995/calmwall/releases/latest)
[![Built with Rust](https://img.shields.io/badge/Built%20with-Rust%20%2B%20Tauri%20v2-orange?style=flat-square)](https://tauri.app/)
[![License: MIT](https://img.shields.io/badge/License-MIT-blue?style=flat-square)](LICENSE)

---

## ⬇️ Descarga directa (Releases)

Descarga el instalador más reciente desde la sección de **[Releases](https://github.com/Markuz1995/calmwall/releases/latest)**:

| Instalador | Formato | Recomendado para |
| :--- | :--- | :--- |
| **CalmWall_1.0.1_x64_en-US.msi** | Instalador nativo Windows (`.msi`) | Instalación estándar en Windows 10/11 |
| **CalmWall_1.0.1_x64-setup.exe** | Instalador rápido NSIS (`.exe`) | Instalación rápida por usuario |

---

## ✨ Características principales

* **🪶 Ultraligero (~5 MB RAM en segundo plano):**
  * Al cerrar el panel de configuración, la ventana WebView2 se destruye por completo (**0 MB extra**); solo queda el demonio en Rust en la bandeja del sistema (*system tray*).
  * Decodificación 100% por hardware GPU (`d3d11va` vía `mpv`) y **Modo Eco a 30 FPS** por defecto.
* **🖥️ Multimonitor inteligente (Windows 11 24H2+):**
  * Compatible con la jerarquía moderna `Progman` / `SHELLDLL_DefView` / `WorkerW` de Windows 11 24H2+.
  * **Pausa inteligente por monitor:** si trabajas o juegas en pantalla completa en el Monitor 1, solo ese monitor se pausa para ahorrar GPU, mientras el Monitor 2 sigue reproduciendo tu fondo relajante automáticamente (también incluye modo *Reproducir siempre*).
* **🎬 Transición difuminada suave a oscuro (Fade-in / Fade-out en GPU):**
  * **Playlist Aleatoria Fluida:** rota todos tus videos e imágenes en orden aleatorio oscureciendo y apareciendo suavemente entre cada clip, sin cortes bruscos ni parpadeos.
  * **Video individual:** suaviza el reinicio a `0` con el mismo difuminado a oscuro.
  * **Aleatorio diario** y botón de cambio aleatorio instantáneo desde la bandeja del sistema.
* **🌐 Biblioteca local + Descargador integrado (Videos e Imágenes):**
  * **Wallhaven (Gratis, sin API key):** imágenes HD/4K 16:9 listas para usar y descarga automática de un fondo calmado por defecto.
  * **Pexels Videos & Pexels Fotos:** miles de videos y fotos HD/4K gratuitos con una sola API key gratuita.
  * **Pixabay Videos:** videos y animaciones gratuitas con API key gratuita.
  * **Archivos locales:** importa tus propios `.mp4`, `.webm`, `.mkv`, `.mov`, `.jpg`, `.png` o `.webp`.
* **🔒 Seguridad y buenas prácticas:**
  * `mpv` se ejecuta con `--no-config` y bajo un **Windows Job Object (`KILL_ON_JOB_CLOSE`)** que garantiza cero procesos huérfanos.
  * Descargas estrictamente por **HTTPS** con verificación TLS completa y límite seguro de tamaño.
  * `assetProtocol` restringido únicamente a `%APPDATA%\CalmWall\wallpapers\`.
  * Tus claves API se guardan únicamente en local (`%APPDATA%\CalmWall\config.json`), nunca en la nube ni en el repositorio.

---

## 📦 Guía paso a paso de instalación

### Paso 1: Instalar `mpv` (motor de video acelerado por GPU)
CalmWall utiliza el reproductor open-source `mpv` para decodificar video por hardware sin cargar la CPU. Abre **PowerShell** o **Símbolo del sistema** y ejecuta:

```powershell
winget install --id shinchiro.mpv -e --accept-package-agreements --accept-source-agreements
```

### Paso 2: Instalar CalmWall
1. Ve a **[Releases](https://github.com/Markuz1995/calmwall/releases/latest)** y descarga `CalmWall_1.0.1_x64_en-US.msi` (o `CalmWall_1.0.1_x64-setup.exe`).
2. Ejecuta el instalador y sigue el asistente.
3. Abre **CalmWall** desde el Menú Inicio.

> **Nota sobre Microsoft Defender SmartScreen:**
> Como CalmWall es un proyecto open-source independiente sin certificado comercial de firma de código (*Code Signing*), Edge o Windows pueden mostrar *"no se descarga habitualmente"* o *"Windows protegió su PC"*.
> * En Edge: haz clic en `...` → **Conservar** → **Mostrar más** → **Mantener de todos modos**.
> * En Windows: haz clic en **Más información** → **Ejecutar de todas formas**.
> * **Verificación de integridad:** Todos los instaladores se compilan de forma transparente desde este repositorio mediante GitHub Actions. A partir de los nuevos releases puedes verificar el hash con PowerShell frente al archivo `checksums.sha256` adjunto:
>   ```powershell
>   Get-FileHash .\CalmWall_1.0.1_x64_en-US.msi -Algorithm SHA256
>   ```
> * Si prefieres no usar binarios precompilados, puedes compilar CalmWall tú mismo desde el código fuente más abajo.

### Paso 3: Usar fondos y configurar fuentes (Opcional)
* **Sin claves:** Abre **Explorar y Descargar** → **Wallhaven Imágenes** para bajar fondos 1080p/4K de inmediato, o sube tus propios videos/imágenes en **Biblioteca**.
* **Con Pexels (Videos + Fotos gratis):**
  1. Crea una cuenta gratuita en [pexels.com/api](https://www.pexels.com/api/) y obtén tu API key.
  2. Pégala en CalmWall → **Rendimiento y Ajustes** → **Pexels API Key** → **Guardar ajustes**.
* **Con Pixabay (Videos gratis):**
  1. Crea una cuenta gratuita en [pixabay.com/api/docs](https://pixabay.com/api/docs/) y copia tu clave personal.
  2. Pégala en **Rendimiento y Ajustes** → **Pixabay API Key** → **Guardar ajustes**.
* **Activa el modo fluido:** En **Biblioteca**, haz clic en **▶ Aleatorio fluido** para rotar todos tus fondos con transición difuminada, o haz clic en un solo fondo para dejarlo fijo con reinicio suavizado.
* **Cierra la ventana sin miedo:** CalmWall seguirá corriendo en la bandeja del sistema (junto al reloj) consumiendo ~5 MB de RAM.

---

## 🛠️ Compilar desde el código fuente

### Requisitos
* [Rust](https://rustup.rs/) (toolchain MSVC en Windows)
* [Node.js](https://nodejs.org/) (v20+) y `pnpm`
* Visual Studio Build Tools (carga de trabajo C++)
* `mpv` (`winget install shinchiro.mpv`)

### Comandos
```powershell
git clone https://github.com/Markuz1995/calmwall.git
cd calmwall
pnpm install
pnpm tauri build
```

Los instaladores se generan automáticamente en:
* `src-tauri/target/release/bundle/msi/`
* `src-tauri/target/release/bundle/nsis/`

---

## 🤖 Releases automatizados

Este repositorio incluye un workflow de GitHub Actions ([`.github/workflows/release.yml`](.github/workflows/release.yml)). Cada vez que el mantenedor publica un tag con formato `v*` (por ejemplo `v1.1.0`), GitHub compila y publica automáticamente los instaladores `.msi` y `.exe` en la sección de **Releases**.

---

## 📄 Licencia

Distribuido bajo la licencia **MIT**. Consulta el archivo [LICENSE](LICENSE) para más información.
