# 🌊 CalmWall

**Aplicación ultraligera de fondos de pantalla relajantes (videos, fotos animadas y escenas incluidas) para Windows 10 y 11**, construida en **Rust + Tauri v2**.

Pensada para setups de **1 o 2 monitores** con mínimo consumo de recursos, sin telemetría y 100% open-source.

[![Release](https://img.shields.io/github/v/release/Markuz1995/calmwall?style=flat-square&color=14b8a6)](https://github.com/Markuz1995/calmwall/releases/latest)
[![Platform](https://img.shields.io/badge/Windows-10%20%2F%2011-0078d4?style=flat-square)](https://github.com/Markuz1995/calmwall/releases/latest)
[![Built with Rust](https://img.shields.io/badge/Built%20with-Rust%20%2B%20Tauri%20v2-orange?style=flat-square)](https://tauri.app/)
[![License: MIT](https://img.shields.io/badge/License-MIT-blue?style=flat-square)](LICENSE)

---

## 🖼️ Vista previa

![CalmWall — Panel Mis Fondos](docs/screenshots/calmwall-library.png)

---

## ⬇️ Descarga desde Releases

Descarga la última versión desde **[Releases](https://github.com/Markuz1995/calmwall/releases/latest)** (compilada automáticamente por GitHub Actions con *Build Provenance Attestation* y `checksums.sha256`):

| Archivo | Formato | Recomendado para |
| :--- | :--- | :--- |
| **CalmWall_1.2.4_x64_en-US.msi** | Instalador Windows (`.msi`) | **Recomendado** — menor probabilidad de avisos en el navegador |
| **CalmWall_1.2.4_x64_portable.zip** | Portable (`.zip`) | Descomprimir y abrir `calmwall.exe` sin instalar |
| **CalmWall_1.2.4_x64-setup.exe** | Instalador NSIS (`.exe`) | Instalación rápida con asistente e ícono personalizado |
| **checksums.sha256** | Hashes SHA-256 | Verificación de integridad de cada archivo |

> **Nota sobre avisos de Windows Defender / SmartScreen:**
> Como CalmWall es un proyecto open-source independiente sin certificado comercial de firma de código (*Code Signing*), algunos navegadores o Windows Defender pueden mostrar un falso positivo o *"no se descarga habitualmente"* al bajar ejecutables nuevos.
> * **Alternativa 1:** Descarga el archivo **`.msi`** o el **`.zip` portable** desde Releases.
> * **Alternativa 2 (100% libre de bloqueos):** Compila CalmWall directamente en tu equipo siguiendo la guía paso a paso de abajo.
> * **Verificación SHA-256 en PowerShell:**
>   ```powershell
>   Get-FileHash .\CalmWall_1.2.2_x64_en-US.msi -Algorithm SHA256
>   ```

---

## ✨ Qué puedes hacer con CalmWall

* **🖼️ Mis Fondos (Videos y Fotos Vivas):** Agrega múltiples fotos o videos a la vez. A cualquier foto HD/4K puedes añadirle efectos suaves (**luciérnagas**, **lluvia**, **niebla** o **estrellas**), o dejarla fija con **0% de consumo**.
* **🌐 Conseguir Fondos:** Acceso directo a galerías gratuitas de videos en bucle (*MotionBgs*, *MoeWalls*, *Pexels*, *Pixabay*) e imágenes 4K (*Wallhaven*, *Unsplash*).
* **✦ 8 Escenas Incluidas:** Aurora Boreal, Olas Oceánicas, Niebla Nocturna, Nebulosa Cósmica, Lluvia Minimalista, Bosque de Luciérnagas, Respiración Zen y Dunas de Atardecer.
* **🖥️ Multimonitor inteligente:** Si abres un programa maximizado en una pantalla, solo esa pantalla se pausa para ahorrar energía mientras tu otra pantalla sigue mostrando el fondo relajante.
* **🪶 Bajo consumo y compatibilidad sin GPU dedicada:** Al cerrar el panel de configuración se libera la ventana por completo; funciona incluso en equipos sin tarjeta gráfica dedicada.
* **🎲 Cambio aleatorio diario** e **inicio automático con Windows** junto al reloj.

---

## 🛠️ Cómo instalar el repositorio y compilar CalmWall en local (Paso a paso)

Si prefieres compilar el programa tú mismo desde el código fuente (evitando cualquier bloqueo de descargas del navegador), sigue estos pasos en **Windows PowerShell**:

### 1. Requisitos previos
Instala las herramientas necesarias (si ya tienes alguna, puedes omitir su línea):

```powershell
# 1. Git
winget install --id Git.Git -e --accept-package-agreements --accept-source-agreements

# 2. Node.js (incluye npm)
winget install --id OpenJS.NodeJS.LTS -e --accept-package-agreements --accept-source-agreements

# 3. Rust (toolchain MSVC)
winget install --id Rustlang.Rustup -e --accept-package-agreements --accept-source-agreements

# 4. Visual Studio Build Tools (carga de trabajo C++ requerida por Rust en Windows)
winget install --id Microsoft.VisualStudio.2022.BuildTools -e --accept-package-agreements --accept-source-agreements --override "--quiet --wait --norestart --add Microsoft.VisualStudio.Workload.VCTools --includeRecommended"

# 5. (Opcional) mpv — solo necesario si quieres reproducir videos locales (.mp4 / .webm / .mov)
winget install --id shinchiro.mpv -e --accept-package-agreements --accept-source-agreements
```

Cierra y vuelve a abrir PowerShell para que se actualice el `PATH`, e instala `pnpm`:

```powershell
npm install -g pnpm
```

### 2. Clonar el repositorio
```powershell
git clone https://github.com/Markuz1995/calmwall.git
cd calmwall
```

### 3. Instalar dependencias y compilar
```powershell
pnpm install
pnpm tauri build
```

*(La primera compilación tarda ~2–4 minutos mientras Rust compila las dependencias; las siguientes son mucho más rápidas).*

### 4. Ejecutar o instalar el resultado
Al terminar, encontrarás tus archivos compilados localmente en:
* **Ejecutable directo:** `src-tauri\target\release\calmwall.exe`
* **Instalador MSI:** `src-tauri\target\release\bundle\msi\CalmWall_1.2.2_x64_en-US.msi`
* **Instalador Setup (.exe):** `src-tauri\target\release\bundle\nsis\CalmWall_1.2.2_x64-setup.exe`

---

## 📄 Licencia

Distribuido bajo la licencia **MIT**. Consulta [LICENSE](LICENSE).
