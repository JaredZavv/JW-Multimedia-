# JW Multimedia + · reescritura moderna

Reimplementación en **Rust + Tauri** de `JMultimedia.exe` 2.7 (aplicación .NET
Framework 4.7.2 para Windows). Funciona en **Linux y Windows**, sin .NET, sin
VLC y sin DevExpress, con un binario ligero (WebView del sistema).

> Estado: **fase 3**. Biblioteca, letras, cronómetro, CRONOWEB, lector EPUB de
> la Biblia, importación de perfiles y descargas desde jw.org. El grabador MP3
> quedó fuera de alcance por decisión de producto.

## Qué incluye

| Área | Estado | Notas |
|------|--------|-------|
| Biblioteca multimedia | ✅ | Escaneo recursivo de carpetas y agrupación (Videos, Canciones, Imágenes, Audios, Documentos) |
| Vídeo e imágenes | ✅ | MP4/MKV/WebM/AVI/… y JPG/PNG/WebP/AVIF/…; vídeo a pantalla completa con audio |
| Letras / proyección | ✅ | Ventana de salida a pantalla completa, autoajuste de texto |
| Cronómetro de reunión | ✅ | Partes, duración, modo consejo, desfase, anillo de progreso |
| Salidas independientes | ✅ | Ventana multimedia y ventana cronómetro, cada una en su monitor (`MonitorMultimedia` / `MonitorCrono`) |
| CRONOWEB | ✅ | Servidor HTTP local compatible (`/comandos/?comando=crono&token=…`) + página remota |
| Perfiles / idiomas | ✅ | Lectura de `perfiles.txt`; selector Español/English en la barra superior |
| Listas `.jwlc/.jwmml/.jwlt` | ⚠️ | Lector tolerante (JSON o rutas por línea); formato binario sin confirmar |
| Biblia EPUB | ✅ | Descarga automática del EPUB `nwt`; índice, capítulos, versículos, textos sugeridos de la reunión y proyección por rango |
| Descargas jw.org | ✅ | Consulta `GETPUBMEDIALINKS`, presets y descarga con progreso |
| Migración clásica | ✅ | Importa `perfiles.txt` desde la instalación antigua |
| Grabador MP3 | — | Fuera de alcance (decisión de producto) |

## Arquitectura

```
crates/jwm-core      Dominio puro, sin GUI (52 tests)
  config.rs          Modelo de configuración (espejo de ConfigData, 65 campos)
  profiles.rs        perfiles.txt (pipe-separated, BOM UTF-8)
  library.rs         Escaneo + decodificación UTF-8/UTF-16
  lists.rs           .jwlc / .jwmml / .jwlt
  countdown.rs       Motor de cronómetro + protocolo CRONOWEB
  bible.rs           Lector EPUB 2/3 (container, OPF, nav/NCX, versículos)
  jworg.rs           API GETPUBMEDIALINKS: consulta, modelos y nombres de archivo
  remote.rs          Servidor HTTP sin dependencias (puerto 1914)
src-tauri            Shell Tauri 2: comandos, ventana principal + ventana "visor"
ui                   HTML/CSS/JS sin bundler (rápido, cero npm en runtime)
```

La UI también funciona **en un navegador** con un backend simulado
(`mockInvoke` en `ui/app.js`), útil para diseñar sin compilar.

## Verificado

- `cargo test -p jwm-core`: **52 tests** (config, perfiles, biblioteca, listas,
  cronómetro, servidor HTTP, EPUB, API de jw.org, cuaderno semanal, citas
  bíblicas por semana, limpieza de reuniones antiguas y extensiones de medios).
- `cargo build --release`: ~21 MB de binario (sin .NET, sin VLC).
- Biblia probada con el **EPUB real** `nwt_S.epub` (14,9 MB): 1.590 entradas de
  índice, 1.189 capítulos y 30.964 versículos, sin errores de lectura. Los
  huecos detectados (Mat. 17:21, Juan 8:1-11, etc.) coinciden con los versículos
  omitidos de la Traducción del Nuevo Mundo.
- También se incluye un EPUB sintético (`samples/nwt_demo.epub`) para demos
  portables y pruebas automatizadas.
- Dos ventanas de salida independientes verificadas con monitores virtuales:
  multimedia en el monitor 1 y cronómetro en el 2. `Esc` en cada visor oculta
  solo esa salida.
- Descargas verificadas contra jw.org: `nwt_S.epub` (14,9 MB, SHA-256 idéntico
  al archivo oficial) y una canción del cancionero en MP3 256 kbps.
- Arranque real en Nobara 44 con WebKitGTK 2.54: UI, cronómetro en vivo,
  ventana de salida a pantalla completa y CRONOWEB en el puerto 1914
  (`/comandos/?comando=crono`, `comando=lista` y `comando=foto`).
- Vídeo probado con **MP4 (H.264/AAC), MKV y WebM**; imágenes **JPG, PNG y
  WebP** en la biblioteca, vista previa y salida. La proyección de vídeo se
  reproduce **dentro de la ventana de salida multimedia** (con audio) y al
  terminar vuelve a la pantalla de espera. La salida del cronómetro usa la
  imagen o un fotograma del vídeo como fondo atenuado con transición.
- La vista previa de vídeo y la barra de reproducción inferior son **el mismo
  elemento**, así que no pueden desincronizarse. El cronómetro avanza de parte
  al pulsar Detener y conserva el índice al volver a Iniciar.
- Ajustes separados en General / Multimedia / Cronómetro, con monitor y
  “Mostrar siempre” independientes. La salida multimedia muestra una pantalla
  de espera (JW Multimedia +) cuando no hay nada seleccionado y va actualizando
  imagen/letra/vídeo al seleccionar.
- Evidencia del análisis guardada en
  [`docs/jwm-evidence.rea.json.gz`](docs/jwm-evidence.rea.json.gz) (2,4 MB).

## Vídeo e imágenes

- **Linux**: la vista previa y la proyección usan WebKitGTK con el plugin
  GStreamer incluido en `src-tauri/gstreamer-1.0` (se añade a
  `GST_PLUGIN_PATH` al arrancar). Los vídeos se reproducen **en la propia
  ventana de salida**, en el monitor multimedia y con audio. Si WebKit no
  puede decodificar un formato, se usa `ffplay` (ffmpeg) como reserva y se
  avisa; instala `ffmpeg` para esa reserva.
- El cronómetro usa `ffmpeg` (si está disponible) para extraer un fotograma
  del vídeo y mostrarlo como fondo de la salida de cronómetro. Sin `ffmpeg`
  se mantiene el fondo neutro.
- En Windows y macOS la salida integrada (WebView) reproduce vídeo directamente.
- **Imágenes**: JPG, JPEG, PNG, GIF, BMP, WebP, TIFF, SVG, AVIF, JFIF e ICO.
- La vista previa del vídeo en la ventana principal es silenciosa; el audio sale
  por la ventana de proyección.

Si al reproducir un formato ves un aviso de códec, instala los códecs de
GStreamer/ffmpeg:

```bash
sudo dnf install ffmpeg gstreamer1-plugins-libav gstreamer1-plugins-good \
  gstreamer1-plugins-bad-free
```

## Compilar en Linux (Nobara / Fedora)

Dependencias de sistema (requieren `sudo`):

```bash
sudo dnf install webkit2gtk4.1-devel javascriptcoregtk4.1-devel \
  libsoup3-devel gtk3-devel librsvg2-devel openssl-devel dbus-devel \
  libappindicator-gtk3-devel pkgconf-pkg-config
```

Después:

```bash
cd src-tauri
cargo install tauri-cli --version '^2' --locked   # una vez
cargo tauri dev
# o para producir un paquete:
cargo tauri build --bundles deb,rpm
```

> En esta máquina las librerías de ejecución ya están instaladas
> (`webkit2gtk-4.1`, `libsoup-3.0`), pero faltan las cabeceras `-devel`, por eso
> `cargo check` del shell Tauri no puede completarse todavía.

## Compilar en Windows

1. Instala [Rust](https://rustup.rs) y Visual Studio Build Tools (C++).
2. `cd src-tauri && cargo install tauri-cli --version "^2" --locked`
3. `cargo tauri build` genera `.msi` / `.exe` con WebView2. El instalador NSIS
   pregunta el idioma de instalación (Español / English) y configura la interfaz
   y todo el contenido de jw.org (videos, Biblia, imágenes y publicaciones) en
   ese idioma. La actualización semanal de los lunes queda activada por defecto.

## Uso

1. Abre **Ajustes** y apunta las carpetas (canciones, multimedia, JW Library).
2. Pulsa **Recargar**.
3. Selecciona un elemento y **Proyectar** (o doble clic). El texto, las letras,
   las imágenes y los vídeos se muestran en la ventana de salida; los vídeos se
   reproducen con audio y al terminar vuelve la pantalla de espera. Usa
   **Cerrar salidas** o `Esc` para detenerlos.
4. En **Cronómetro**, edita las partes y pulsa **Iniciar**. Al pulsar
   **Detener**, la parte actual termina y queda seleccionada la **siguiente**
   en pausa (por ejemplo, de la parte de 5 min a la de 10 min); pulsa
   **Iniciar** para comenzarla. Si quieres, abre
   `http://IP-DEL-EQUIPO:1914/` en un móvil (token configurable; por defecto
   `2414`, igual que la página `Public/index.html` original).
5. En **Ajustes** hay tres pestañas: **General**, **Multimedia** y
   **Cronómetro**. En Multimedia eliges su monitor y “Mostrar siempre”; en
   Cronómetro, su monitor y “Mostrar siempre”. En Cronómetro también ajustas el
   tamaño de los dígitos. Con dos pantallas puedes mandar la biblioteca/letras a
   una y el reloj/tiempo a la otra. Si activas “Mostrar siempre”, la salida se
   abre al iniciar y se actualiza al seleccionar medios, sin pulsar Proyectar.
6. En **Biblia**, la app descarga automáticamente el EPUB `nwt` del idioma JW
   configurado y lo abre sin pedir ninguna ruta. Elige un capítulo en el índice,
   ajusta **Desde/Hasta** y pulsa **Proyectar**. Para probar sin un EPUB real:
   `samples/nwt_demo.epub` (sintético, solo demo).
7. En **Descargas**, elige un preset (Biblia, cancionero, cuaderno, Atalaya),
   el idioma JW (S español, E inglés…), consulta y descarga. La carpeta se
   configura en Ajustes. El contenido se descarga para uso personal.
8. En **Ajustes → Migración desde JMultimedia clásico**, apunta a la carpeta del
   programa antiguo (la que contiene `perfiles.txt`) e **Importar perfiles**.
9. El selector **Idioma** de la barra superior cambia toda la interfaz entre
   Español e English al instante y guarda la preferencia.
10. Con **Actualizar programa y multimedia cada lunes** activado, la aplicación
   comprueba la semana al iniciar y cada minuto: cuando llega el lunes (o si los
   datos guardados ya no cubren la fecha actual) descarga el programa y la
   multimedia de esa semana sin pedir confirmación, reutilizando los archivos
   que ya estén descargados.

## Ingeniería inversa

El detalle de lo recuperado del binario (tipos, campos, endpoints, formatos y
lagunas) está en [`docs/REVERSE-ENGINEERING.md`](docs/REVERSE-ENGINEERING.md).

Artefacto analizado:

```
JMultimedia.exe
SHA-256 64a087cac9f8818477806de7516a38f4df72c265db87e9d946e40d6bb77eec6f
PE x86 · IL-only · .NET Framework 4.7.2
Assembly JMultimedia, Version=2.7.0.0
MVID 79f7853e-3616-40c6-a2a3-f9f8458b81e3
```

## Licencia

MIT para este código. `JMultimedia` es obra de terceros; este proyecto no
incluye ni redistribuye sus binarios ni sus recursos.
