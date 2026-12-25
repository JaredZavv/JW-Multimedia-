# Estado del Proyecto: JW Multimedia + (Rust + Tauri)

**Fecha:** Diciembre 2026  
**Versión actual:** `0.1.11`  
**Objetivo:** Reimplementación moderna, ligera y multiplataforma (Linux y Windows) de `JMultimedia.exe` (originalmente en .NET Framework 4.7.2 / VLC / DevExpress) utilizando **Rust** en el backend y **Tauri 2 (WebKitGTK / WebView2)** en la interfaz de usuario.

---

## 1. Resumen Ejecutivo

El proyecto ha superado con éxito la migración de las funcionalidades principales de JMultimedia. La aplicación es completamente funcional como binario nativo independiente, sin dependencias de .NET, sin VLC y con un consumo de memoria y CPU muy reducido.

Actualmente, el núcleo del reproductor multimedia, el visor de proyección externa, el cronómetro de reunión, CRONOWEB, la importación de perfiles y el lector bíblico están implementados. Nos encontramos en la fase de **optimización de sincronización y fluidez del reproductor de video en vivo**.

---

## 2. Lo que ya está terminado y funcionando (✅)

### 2.1. Arquitectura y Rendimiento
- **Backend en Rust:** Arquitectura modular (`jwm-core` + `src-tauri`) con alta concurrencia y bajo uso de memoria.
- **Protocolo de streaming `asset://`:** Integración del plugin GStreamer (`libgsttauriasset.so`) para reproducción eficiente de archivos locales en WebKitGTK (Linux) y WebView2 (Windows).
- **Enrutamiento de eventos selectivo:** Comunicación IPC dirigida mediante `EventTarget::webview_window` para evitar sobrecargar ventanas secundarias.

### 2.2. Biblioteca Multimedia
- Escaneo recursivo y rápido de carpetas locales configuradas.
- Clasificación automática por categorías:
  - 🎬 **Videos** (MP4, MKV, WebM, AVI, etc.)
  - 🎵 **Canciones y Música** (MP3, M4A, FLAC, etc.)
  - 🖼️ **Imágenes** (JPG, PNG, WebP, AVIF)
  - 📄 **Documentos** (PDF, EPUB)
- Extracción y caché de miniaturas / pósters (`~/.cache/jwmultimedia/posters`).
- Búsqueda en tiempo real y filtrado dinámico.

### 2.3. Ventana de Salida / Visor Independiente
- Gestión de monitores independientes (`MonitorMultimedia` y `MonitorCrono`).
- Modos de salida configurables:
  - Salida permanente (*Always On*) o bajo demanda.
  - Modo Multimedia (reproducción de video e imágenes a pantalla completa).
  - Modo Pantalla Negra / Telón.
  - Modo Cronómetro de reunión.
- Transiciones suaves entre estados y fondos.

### 2.4. Cronómetro de Reunión
- Motor de tiempos con soporte de partes de reunión, cuenta progresiva y regresiva.
- Indicador visual de tiempo excedido y cálculo de desfase acumulado.
- Anillo de progreso SVG dinámico.
- **Fondo con póster/imagen integrado:** Al seleccionar un video o imagen, el visor del cronómetro muestra el fondo con una transición suave (0.7s) y un filtro de desenfoque (`blur(12px)`) para garantizar la total legibilidad de los números (tamaño por defecto optimizado a `64px`).

### 2.5. CRONOWEB (Servidor Web Remoto)
- Servidor HTTP ligero integrado en Rust con soporte para eventos en tiempo real (Server-Sent Events / SSE).
- Interfaz web accesible desde móviles y tabletas para que los oradores o el operador consulten el cronómetro desde cualquier navegador en la red local.

### 2.6. Lector de la Biblia (EPUB)
- Descompresión y lectura de biblias en formato EPUB.
- Selector rápido de libros, capítulos y versículos con proyección inmediata en el visor.

### 2.7. Integración jw.org y Perfiles
- Descarga y búsqueda directa de archivos multimedia y canciones desde los servidores de jw.org según el idioma configurado.
- Importación de perfiles existentes del JMultimedia original (.NET) manteniendo asignaciones de idioma y configuración.

---

### 2.8. Sincronización de Video y Control de Transporte (✅ Completado)
- **Solución al congelamiento de video:** Eliminadas las llamadas redundantes a `setMode` y reinicializaciones de pipeline en `visor.js` generadas por eventos de foco/visibilidad y doble emisión de eventos. Idempotencia completa en la carga del medio.
- **Sincronización bidireccional en tiempo real:**
  - El visor de salida actúa como reloj maestro emitiendo reportes de tiempo throttled (`visor-timeupdate`) al operador.
  - La pequeña vista previa en vivo (`#stage-screen`) reproduce el video de manera continua y sincronizada en tiempo real con corrección de desfase (<250ms).
  - La vista previa del operador se mantiene silenciada (`muted = true`) durante la proyección para prevenir eco y contienda en los decodificadores/sinks de audio (PipeWire/PulseAudio en Linux y DirectSound en Windows).
  - Los controles de transporte del operador (`#btn-play`, `#seek`, `#volume`) controlan simultáneamente la previsualización y la salida externa mediante comandos IPC dedicados (`visor_command`).
  - Al terminar el video (`visor-video-ended`), tanto la salida como la consola del operador retornan de forma limpia y sincronizada al estado pausado/idle.

---

## 3. Próximos Pasos (⏳)
- Pruebas adicionales en escenarios multimonitor mixtos (Wayland / X11 en Linux y monitores DPI mixtos en Windows).
- Validación de paquetes e instaladores (`.deb`, `.rpm`, `.AppImage`, instalador `.msi` / `.exe` para Windows).

---

## 4. Estructura del Código

```
jwmultimedia-rs/
├── crates/
│   └── jwm-core/            # Lógica pura en Rust (Config, Crono, Biblioteca, EPUB, HTTP)
├── src-tauri/
│   ├── src/                 # Comandos Tauri, IPC, integración GStreamer y gestión de ventanas
│   └── gstreamer-1.0/       # Plugin libgsttauriasset para streaming directo
├── ui/
│   ├── index.html           # Interfaz principal del operador
│   ├── app.js               # Lógica de la interfaz de usuario, transporte y sincronización
│   ├── styles.css           # Estilos de la aplicación
│   ├── visor.html           # Ventana de salida a proyectores/pantallas
│   ├── visor.js             # Lógica de renderizado de la ventana de salida
│   └── visor.css            # Estilos del visor a pantalla completa
└── docs/                    # Documentación técnica e ingeniería inversa
```
