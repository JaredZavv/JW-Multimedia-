# JW Multimedia +

[Español](#español) · [English](#english)

[![License: MITNC-1.0](https://img.shields.io/badge/License-MITNC--1.0-red.svg)](LICENSE)

## Español

Aplicación de escritorio multiplataforma para gestionar y proyectar el contenido de las reuniones: biblioteca multimedia, canciones, textos, Biblia EPUB, cronómetro y descargas semanales desde jw.org.

Construida con **Rust + Tauri 2**, funciona en **Linux y Windows** usando el WebView del sistema, sin .NET ni VLC.

### Características

- **Biblioteca multimedia:** escaneo de carpetas, búsqueda, miniaturas reales y reproducción de video, audio e imágenes.
- **Reunión semanal:** separación entre **Entre semana** y **Fin de semana**, con grupos internos por tema:
  - Canciones
  - Guía de actividades
  - Estudio bíblico
  - Estudio de La Atalaya
  - Importados
- **Orden de la guía:** imágenes, videos y canciones respetan el orden del cuaderno; los videos de la guía se muestran en su sección.
- **Canciones:** solo se listan archivos `sjjm`
- **Música ambiente:** elige una canción aleatoria de los videos `sjjm`, reproduce solo su audio al 50 % y no proyecta nada. Bloquea la proyección mientras está activa y viceversa.
- **Texto:** plantillas editables, texto del año actualizado automáticamente y proyección a pantalla completa.
- **Biblia EPUB:** descarga automática del EPUB `nwt` en el idioma configurado, navegación por libros y capítulos, búsqueda de versículos, vista previa y proyección por rango.
- **Textos bíblicos de la semana:** en la vista de Biblia aparecen las citas de la Guía de actividades y del Estudio bíblico para **Entre semana**, o de La Atalaya para **Fin de semana**, con carga y proyección directa.
- **Cronómetro:** partes editables, cuenta atrás, alerta configurable, tiempo excedido, reloj con segundos en la esquina inferior derecha y secciones Entre semana / Fin de semana / Visita de circuito.
- **Salidas independientes:** ventana multimedia y ventana cronómetro, asignables a monitores distintos, con reglas para 1, 2 o 3+ monitores.
- **Descargas jw.org:** consulta y descarga de publicaciones y multimedia con progreso.
- **Actualización semanal automática:** cada lunes comprueba y actualiza el programa y la multimedia de la semana, reutilizando archivos ya descargados. Activada por defecto.
- **Limpieza automática:** elimina carpetas de reuniones con más de un mes de antigüedad, conservando siempre las canciones.
- **Instalador Windows:** selector de idioma de instalación (Español / English) que configura la interfaz y el contenido de jw.org en ese idioma.
- **Actualizaciones automáticas:** consulta el repositorio de GitHub, avisa cuando hay una release nueva y la instala en segundo plano conservando la configuración y los datos.

### Descargar

Los paquetes están disponibles en la página de releases del repositorio:

- **Linux:** archivo `.AppImage`. Dale permisos de ejecución y ábrelo:
  ```bash
  chmod +x JW-Multimedia-Plus-0.1.14-linux-x86_64.AppImage
  ./JW-Multimedia-Plus-0.1.14-linux-x86_64.AppImage
  ```
  Si el sistema no tiene FUSE:
  ```bash
  ./JW-Multimedia-Plus-0.1.14-linux-x86_64.AppImage --appimage-extract-and-run
  ```
- **Windows:** ejecuta el instalador `...-windows-x64-setup.exe` y elige el idioma de instalación. También se publica una versión portable.

### Compilar desde el código

#### Requisitos comunes

- [Rust](https://rustup.rs) estable
- [Tauri CLI 2](https://v2.tauri.app/start/prerequisites/):
  ```bash
  cargo install tauri-cli --version '^2' --locked
  ```
- Node.js no es necesario para ejecutar la aplicación; la interfaz usa HTML/CSS/JS sin bundler.

#### Linux

Instala las dependencias del sistema según tu distribución.

**Debian / Ubuntu:**

```bash
sudo apt update
sudo apt install libwebkit2gtk-4.1-dev libsoup-3.0-dev build-essential \
  curl wget file libxdo-dev libssl-dev libayatana-appindicator3-dev \
  librsvg2-dev pkg-config
```

**Fedora / RHEL:**

```bash
sudo dnf install webkit2gtk4.1-devel javascriptcoregtk4.1-devel \
  libsoup3-devel gtk3-devel librsvg2-devel openssl-devel dbus-devel \
  libappindicator-gtk3-devel pkgconf-pkg-config
```

Para reproducir todos los formatos de video se recomienda tener `ffmpeg` y los códecs de GStreamer:

```bash
# Fedora
sudo dnf install ffmpeg gstreamer1-plugins-libav gstreamer1-plugins-good gstreamer1-plugins-bad-free
# Debian / Ubuntu
sudo apt install ffmpeg gstreamer1.0-libav gstreamer1.0-plugins-good gstreamer1.0-plugins-bad
```

Compilar:

```bash
cd src-tauri
cargo tauri build --bundles appimage
```

El AppImage queda en `src-tauri/target/release/bundle/appimage/`. También se pueden generar paquetes `.deb` o `.rpm` con `--bundles deb,rpm`.

#### Windows

1. Instala [Rust](https://rustup.rs) y las **Visual Studio Build Tools** con el componente de C++.
2. Instala Tauri CLI:
   ```powershell
   cargo install tauri-cli --version "^2" --locked
   ```
3. Compila el instalador NSIS:
   ```powershell
   cd src-tauri
   cargo tauri build
   ```
4. El instalador y el ejecutable portable quedan en `src-tauri/target/release/bundle/nsis/` y `src-tauri/target/release/`.

El instalador incluye el bootstrapper de WebView2 y permite instalar por usuario sin permisos de administrador. Para compilar para Windows desde Linux, consulta [`docs/BUILD-WINDOWS.md`](docs/BUILD-WINDOWS.md).

### Uso

1. Abre **Ajustes** y configura tus carpetas de canciones, multimedia, música ambiente y biblioteca JW.
2. Pulsa **Recargar** para escanear los archivos.
3. En **Multimedia** elige **Entre semana** o **Fin de semana**. Usa **Importar** para añadir archivos propios; se mostrarán en el grupo **Importados**.
4. Selecciona un elemento y pulsa **Proyectar selección**. Si hay música ambiente activa, la proyección queda bloqueada hasta apagarla.
5. Activa **Música ambiente** para reproducir solo el audio de un video `sjjm` aleatorio al 50 %.
6. En **Texto** edita plantillas, fuentes, tamaños, fondos y proyecta el texto del año o el discurso público.
7. En **Biblia** la app descarga y abre automáticamente el EPUB del idioma configurado. El panel **Textos de la reunión** muestra las citas de la semana según el modo activo; pulsa una cita para cargarla o **Proyectar** para enviarla a la salida.
8. En **Cronómetro** edita las partes, inicia o detiene la cuenta atrás y usa **Siguiente** o **Anterior**. El reloj con segundos permanece visible en la esquina inferior derecha.
9. En **Descargas** consulta y descarga publicaciones o multimedia desde jw.org.
10. En **Ajustes → General** cambia el idioma de la interfaz y el tamaño de la UI. Si eliges English desde la barra superior, el idioma del contenido se ajusta a inglés cuando corresponde.
11. Con **Actualizar programa y multimedia cada lunes** activado (por defecto), la app sincroniza automáticamente el cuaderno, las imágenes, los videos, las canciones y las publicaciones de la semana actual.
12. La app comprueba el repositorio de GitHub al iniciar y cada pocos minutos. Si hay una release nueva muestra **Actualización disponible**; al pulsarla descarga e instala la actualización automáticamente sin borrar la configuración.

### Arquitectura

```text
crates/jwm-core/   Lógica de dominio sin GUI
  config.rs        Configuración
  profiles.rs      Lectura de perfiles.txt
  library.rs       Escaneo de biblioteca y decodificación de texto
  lists.rs         Listas .jwlc / .jwmml / .jwlt
  countdown.rs     Motor de cronómetro y CRONOWEB
  bible.rs         Lector EPUB 2/3 y extracción de versículos
  jworg.rs         Cliente de la API de jw.org
  meeting.rs       Cuaderno semanal, publicaciones, imágenes y limpieza
  scriptures.rs    Extracción y normalización de citas bíblicas
  remote.rs        Servidor HTTP local de CRONOWEB
src-tauri/         Shell Tauri 2: comandos, ventanas y medios
ui/                Interfaz HTML/CSS/JS y ventana de salida
samples/           EPUB de demostración
scripts/           Scripts de empaquetado
docs/              Documentación técnica
```

### Pruebas

```bash
cargo test -p jwm-core
cargo test --manifest-path src-tauri/Cargo.toml --lib
```

Las pruebas de `jwm-core` cubren configuración, perfiles, biblioteca, listas, cronómetro, servidor HTTP, EPUB, API de jw.org, cuaderno semanal, publicaciones de estudio, citas bíblicas, limpieza de reuniones antiguas y extracción de medios. Algunas pruebas usan EPUB reales si se proporcionan mediante las variables de entorno `MWB_EPUB_TEST`, `WCG_EPUB_TEST`, `W_EPUB_TEST`, `MWB_2023_EPUB_TEST` y `LFF_EPUB_TEST`.

### Licencia

Este proyecto se distribuye bajo **MITNC-1.0 (MIT + No Claude License)**, una licencia tipo MIT con una restricción específica para Anthropic, PBC y sus afiliados. Consulta el archivo [`LICENSE`](LICENSE) para los términos completos.

`JMultimedia` es obra de terceros; este proyecto no incluye ni redistribuye sus binarios. Las dependencias de terceros conservan sus propias licencias.

## English

Cross-platform desktop application for managing and projecting meeting content: multimedia library, songs, texts, EPUB Bible, countdown timer, and weekly downloads from jw.org.

Built with **Rust + Tauri 2**, it runs on **Linux and Windows** using the system WebView, without .NET or VLC.

### Features

- **Multimedia library:** folder scanning, search, real thumbnails, and video, audio, and image playback.
- **Weekly meeting:** separate **Midweek** and **Weekend** sections, with internal groups by topic:
  - Songs
  - Activity guide
  - Bible study
  - Watchtower Study
  - Imported
- **Guide order:** images, videos, and songs follow the workbook order; guide videos appear in their section.
- **Songs:** only `sjjm` files are listed.
- **Background music:** picks a random song from the `sjjm` videos, plays only its audio at 50%, and projects nothing. It blocks projection while active and vice versa.
- **Text:** editable templates, current year text updated automatically, and fullscreen projection.
- **EPUB Bible:** automatic download of the `nwt` EPUB in the configured language, navigation by book and chapter, verse search, preview, and range projection.
- **Weekly Bible texts:** the Bible view shows citations from the Activity Guide and Bible Study for **Midweek**, or from the Watchtower for **Weekend**, with direct loading and projection.
- **Countdown timer:** editable parts, countdown, configurable alert, overtime, clock with seconds in the bottom-right corner, and Midweek / Weekend / Circuit Overseer Visit sections.
- **Independent outputs:** multimedia and countdown windows, assignable to different monitors, with rules for 1, 2, or 3+ monitors.
- **jw.org downloads:** browse and download publications and multimedia with progress.
- **Automatic weekly update:** every Monday it checks for and updates the program and the week's multimedia, reusing already downloaded files. Enabled by default.
- **Automatic cleanup:** removes meeting folders older than one month while always preserving songs.
- **Windows installer:** install language selector (Spanish / English) that configures the interface and jw.org content in that language.
- **Automatic updates:** checks the GitHub repository, notifies when a new release is available, and installs it in the background while preserving settings and data.

### Download

Packages are available on the repository's releases page:

- **Linux:** `.AppImage` file. Make it executable and run it:
  ```bash
  chmod +x JW-Multimedia-Plus-0.1.14-linux-x86_64.AppImage
  ./JW-Multimedia-Plus-0.1.14-linux-x86_64.AppImage
  ```
  If the system does not have FUSE:
  ```bash
  ./JW-Multimedia-Plus-0.1.14-linux-x86_64.AppImage --appimage-extract-and-run
  ```
- **Windows:** run the `...-windows-x64-setup.exe` installer and choose the install language. A portable version is also published.

### Build from Source

#### Common Requirements

- Stable [Rust](https://rustup.rs)
- [Tauri CLI 2](https://v2.tauri.app/start/prerequisites/):
  ```bash
  cargo install tauri-cli --version '^2' --locked
  ```
- Node.js is not required to run the application; the interface uses plain HTML/CSS/JS without a bundler.

#### Linux

Install the system dependencies for your distribution.

**Debian / Ubuntu:**

```bash
sudo apt update
sudo apt install libwebkit2gtk-4.1-dev libsoup-3.0-dev build-essential \
  curl wget file libxdo-dev libssl-dev libayatana-appindicator3-dev \
  librsvg2-dev pkg-config
```

**Fedora / RHEL:**

```bash
sudo dnf install webkit2gtk4.1-devel javascriptcoregtk4.1-devel \
  libsoup3-devel gtk3-devel librsvg2-devel openssl-devel dbus-devel \
  libappindicator-gtk3-devel pkgconf-pkg-config
```

To play all video formats, `ffmpeg` and the GStreamer codecs are recommended:

```bash
# Fedora
sudo dnf install ffmpeg gstreamer1-plugins-libav gstreamer1-plugins-good gstreamer1-plugins-bad-free
# Debian / Ubuntu
sudo apt install ffmpeg gstreamer1.0-libav gstreamer1.0-plugins-good gstreamer1.0-plugins-bad
```

Build:

```bash
cd src-tauri
cargo tauri build --bundles appimage
```

The AppImage is placed in `src-tauri/target/release/bundle/appimage/`. You can also generate `.deb` or `.rpm` packages with `--bundles deb,rpm`.

#### Windows

1. Install [Rust](https://rustup.rs) and the **Visual Studio Build Tools** with the C++ component.
2. Install Tauri CLI:
   ```powershell
   cargo install tauri-cli --version "^2" --locked
   ```
3. Build the NSIS installer:
   ```powershell
   cd src-tauri
   cargo tauri build
   ```
4. The installer and portable executable are placed in `src-tauri/target/release/bundle/nsis/` and `src-tauri/target/release/`.

The installer includes the WebView2 bootstrapper and supports per-user installation without administrator permissions. To build for Windows from Linux, see [`docs/BUILD-WINDOWS.md`](docs/BUILD-WINDOWS.md).

### Usage

1. Open **Settings** and configure your songs, multimedia, background music, and JW library folders.
2. Click **Reload** to scan the files.
3. In **Multimedia**, choose **Midweek** or **Weekend**. Use **Import** to add your own files; they will appear in the **Imported** group.
4. Select an item and click **Project selection**. If background music is active, projection is blocked until it is turned off.
5. Turn on **Background music** to play only the audio of a random `sjjm` video at 50%.
6. In **Text**, edit templates, fonts, sizes, and backgrounds, and project the year text or public talk.
7. In **Bible**, the app automatically downloads and opens the EPUB for the configured language. The **Meeting texts** panel shows the week's citations according to the active mode; click a citation to load it or **Project** to send it to the output.
8. In **Countdown timer**, edit the parts, start or stop the countdown, and use **Next** or **Previous**. The clock with seconds remains visible in the bottom-right corner.
9. In **Downloads**, browse and download publications or multimedia from jw.org.
10. In **Settings → General**, change the interface language and UI size. If you choose English from the top bar, the content language is adjusted to English when applicable.
11. With **Update program and multimedia every Monday** enabled (default), the app automatically synchronizes the workbook, images, videos, songs, and publications for the current week.
12. The app checks the GitHub repository on startup and every few minutes. If a new release is available, it shows **Update available**; clicking it downloads and installs the update automatically without erasing your settings.

### Architecture

```text
crates/jwm-core/   Domain logic without GUI
  config.rs        Configuration
  profiles.rs      Reading perfiles.txt
  library.rs       Library scanning and text decoding
  lists.rs         .jwlc / .jwmml / .jwlt lists
  countdown.rs     Countdown engine and CRONOWEB
  bible.rs         EPUB 2/3 reader and verse extraction
  jworg.rs         jw.org API client
  meeting.rs       Weekly workbook, publications, images, and cleanup
  scriptures.rs    Bible citation extraction and normalization
  remote.rs        Local HTTP server for CRONOWEB
src-tauri/         Tauri 2 shell: commands, windows, and media
ui/                HTML/CSS/JS interface and output window
samples/           Demo EPUB files
scripts/           Packaging scripts
docs/              Technical documentation
```

### Tests

```bash
cargo test -p jwm-core
cargo test --manifest-path src-tauri/Cargo.toml --lib
```

The `jwm-core` tests cover configuration, profiles, library, lists, countdown timer, HTTP server, EPUB, jw.org API, weekly workbook, study publications, Bible citations, cleanup of old meetings, and media extraction. Some tests use real EPUB files when provided through the `MWB_EPUB_TEST`, `WCG_EPUB_TEST`, `W_EPUB_TEST`, `MWB_2023_EPUB_TEST`, and `LFF_EPUB_TEST` environment variables.

### License

This project is distributed under **MITNC-1.0 (MIT + No Claude License)**, an MIT-style license with a specific restriction for Anthropic, PBC and its affiliates. See the [`LICENSE`](LICENSE) file for the full terms.

`JMultimedia` is third-party work; this project does not include or redistribute its binaries. Third-party dependencies retain their own licenses.
