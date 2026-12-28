# 🌊 CalmWall

**Motor ultraligero de fondos de pantalla dinámicos infinitos en GPU para Windows 11**, escrito en **Rust + wgpu + Tauri v2**.

Flujo **100% continuo e infinito** (sin cortes, sin reinicios bruscos, sin descargas externas ni API keys), diseñado para configuraciones **multimonitor** con mínimo consumo de CPU, GPU y RAM.

[![Release](https://img.shields.io/github/v/release/Markuz1995/calmwall?style=flat-square&color=14b8a6)](https://github.com/Markuz1995/calmwall/releases/latest)
[![Platform](https://img.shields.io/badge/Windows-11%20(24H2%2B)-0078d4?style=flat-square)](https://github.com/Markuz1995/calmwall/releases/latest)
[![Built with Rust](https://img.shields.io/badge/Built%20with-Rust%20%2B%20wgpu%20%2B%20Tauri%20v2-orange?style=flat-square)](https://tauri.app/)
[![License: MIT](https://img.shields.io/badge/License-MIT-blue?style=flat-square)](LICENSE)

---

## ⬇️ Descarga directa (Releases)

Descarga el instalador más reciente desde **[Releases](https://github.com/Markuz1995/calmwall/releases/latest)** (incluye verificación `checksums.sha256`):

| Archivo | Formato | Descripción |
| :--- | :--- | :--- |
| **CalmWall_1.1.1_x64-setup.exe** | Instalador Windows NSIS (`.exe`) | **Recomendado** — muestra el ícono propio de CalmWall y asistente personalizado |
| **CalmWall_1.1.1_x64_en-US.msi** | Instalador Windows (`.msi`) | Instalación empresarial/estándar con asistente personalizado |
| **checksums.sha256** | Hashes SHA-256 | Verificación de integridad de cada instalador |

---

## ✨ Características principales

* **✦ 8 Escenas Infinitas nativas en GPU (WGSL / `wgpu`):**
  * **Aurora Boreal**, **Olas Oceánicas**, **Niebla Nocturna**, **Nebulosa Cósmica**, **Lluvia Minimalista**, **Bosque de Luciérnagas**, **Respiración Zen** y **Dunas de Atardecer**.
  * Renderizadas matemáticamente en tiempo real en tu GPU: **nunca terminan, nunca parpadean y no pesan nada**.
* **🖼️ Modo "Imagen Viva" (estilo Wallpaper Engine):**
  * Sube cualquier imagen HD/4K (`.jpg`, `.png`, `.webp`) y superpone capas animadas infinitas en GPU: **Luciérnagas**, **Lluvia suave**, **Niebla lenta** o **Estrellas**.
* **🖥️ Multimonitor inteligente (Windows 11 24H2+):**
  * Compatible con la jerarquía moderna `Progman` / `SHELLDLL_DefView` / `WorkerW`.
  * **Pausa inteligente por monitor:** si trabajas en pantalla completa en el Monitor 1, ese monitor libera el 100% de su GPU mientras el Monitor 2 sigue reproduciendo tu fondo relajante automáticamente.
* **🪶 Ultraligero y 100% offline:**
  * Sin API keys, sin descargas de terceros y sin telemetría.
  * Al cerrar el panel de configuración, la ventana WebView2 se destruye (**0 MB extra**); solo queda el demonio nativo en Rust en la bandeja del sistema.
  * **Inicio automático con Windows** activado por defecto (`--minimized`) y **Modo Eco 30 FPS**.
* **🎲 Aleatorio diario e instantáneo:**
  * Rota automáticamente entre todas tus escenas infinitas e Imágenes Vivas cada día o con un clic desde la bandeja del sistema.

---

## 📦 Guía paso a paso de instalación

1. Ve a **[Releases](https://github.com/Markuz1995/calmwall/releases/latest)** y descarga `CalmWall_1.1.0_x64_en-US.msi` (o `CalmWall_1.1.0_x64-setup.exe`).
2. Ejecuta el instalador y sigue el asistente.
3. Abre **CalmWall** desde el Menú Inicio:
   * Al abrirse por primera vez, activa automáticamente la escena infinita **Aurora Boreal** y configura el inicio automático con Windows.
   * Cierra la ventana cuando termines de elegir tu escena: CalmWall seguirá corriendo silenciosamente en la bandeja del sistema (junto al reloj).

> **Nota sobre Microsoft Defender SmartScreen y verificación SHA-256:**
> Como CalmWall es un proyecto open-source independiente sin certificado comercial de firma de código (*Code Signing*), Edge o Windows pueden mostrar *"no se descarga habitualmente"* o *"Windows protegió su PC"*.
> * En Edge: `...` → **Conservar** → **Mostrar más** → **Mantener de todos modos**.
> * En Windows: **Más información** → **Ejecutar de todas formas**.
> * **Verificación de integridad:** Todos los instaladores se compilan de forma pública en GitHub Actions. Puedes comprobar el hash SHA-256 con PowerShell frente al archivo `checksums.sha256` del Release:
>   ```powershell
>   Get-FileHash .\CalmWall_1.1.0_x64_en-US.msi -Algorithm SHA256
>   ```

---

## 🛠️ Compilar desde el código fuente

### Requisitos
* [Rust](https://rustup.rs/) (toolchain MSVC en Windows)
* [Node.js](https://nodejs.org/) (v20+) y `pnpm`
* Visual Studio Build Tools (carga de trabajo C++)

### Comandos
```powershell
git clone https://github.com/Markuz1995/calmwall.git
cd calmwall
pnpm install
pnpm tauri build
```

Los instaladores generados quedan en `src-tauri/target/release/bundle/msi/` y `src-tauri/target/release/bundle/nsis/`.

---

## 📄 Licencia

Distribuido bajo la licencia **MIT**. Consulta [LICENSE](LICENSE).
