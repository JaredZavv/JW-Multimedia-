# JMultimedia 2.7 — informe de ingeniería inversa

Análisis estático del artefacto suministrado, sin ejecutarlo. No se cargó el
ensamblado en un CLR ni se decompiló C# (no hay decompilador/CLR instalado en
la máquina de análisis); por tanto lo que sigue son **observaciones de
metadatos, recursos, cadenas y archivos de datos**, no reconstrucción de
cuerpos de método.

## 1. Identidad del artefacto

| Campo | Valor |
|-------|-------|
| Archivo | `JMultimedia.exe` (971.776 bytes) |
| SHA-256 | `64a087cac9f8818477806de7516a38f4df72c265db87e9d946e40d6bb77eec6f` |
| Formato | PE32, machine `0x014C` (x86), `IL-only`, `32-bit-required` |
| Runtime | .NET Framework 4.7.2 (`v4.0.30319`) |
| Ensamblado | `JMultimedia, Version=2.7.0.0` |
| MVID | `79f7853e-3616-40c6-a2a3-f9f8458b81e3` |
| Metadatos | 85 tipos, 1.360 campos, 2.223 métodos, 1.347 cadenas de usuario |

### Dependencias observadas en el directorio

| Componente | Uso inferido |
|------------|--------------|
| DevExpress 19.1 (XtraBars, XtraGrid, XtraEditors, Charts, RichEdit, Spreadsheet, PdfViewer, Printing) | Toda la UI WinForms y la exportación de documentos |
| `Vlc.DotNet.Core` + `libvlc.dll` / `libvlccore.dll` + `plugins/` | Reproducción de vídeo/audio |
| `NAudio`, `NAudio.Lame`, `lame_enc.dll`, `libmp3lame.*` | Grabación a MP3 |
| `taglib-sharp` | Lectura/escritura de etiquetas de audio |
| `System.Data.SQLite` + `SQLite.Interop.dll` | Persistencia (biblioteca/etiquetas) |
| `HtmlAgilityPack`, `Newtonsoft.Json` | Scraping/JSON de jw.org |
| `Grapevine.dll` | Servidor HTTP de CRONOWEB |
| `jFirewall.exe`, `jVisorMonitor.exe` | Utilidades de red y monitor secundario |

## 2. Tipos recuperados (85)

Núcleo funcional:

- `JWMultimedia.frmControl` — ventana principal, 321 campos y 805 métodos.
- `JWMultimedia.frmConfiguracion`, `frmListas`, `frmVisor`, `frmDiscursante`,
  `frmCuentaAtras`, `frmHorarioInicioReunion`, `frmDescargarCanticos`,
  `frmSelectPerfil`, `frmPreviewImagen`, `frmPreviewVideo`, `frmEditTag`,
  `frmNotificaciones`, `frmInfoCronoWeb(Site)`, `VentanaZoom`.
- `JWMultimedia.cCronoCore` — motor de cronómetro (23 campos, 42 métodos).
- `JWMultimedia.Biblia.*` — `cBibliaEpub`, `cLibro`, `cCapitulo`, `cVersiculo`,
  `cTexto`, `cGeneraImagen` (lector EPUB y generación de imágenes de texto).
- `JWMultimedia.cDatosIdioma`, `cIdioma`, `cIdiomaJW` — localización.
- `JWMultimedia.jwLibrary`, `gzipWebClient`, `Comunicacion`, `cNotificaciones`.
- `JWMultimedia.ConfigData`, `cSettings(Data)`, `cCuentaAtrasData`,
  `cBibliaData`, `PlantillaData` — modelos serializados.
- `JWMultimedia.cItemLista`, `Modelos.ListaAsig`, `Modelos.Crono`,
  `ItemJwData`, `ItemTextoAtalaya`, `JsonHelper`.

## 3. Configuración (`ConfigData`, 65 campos)

Agrupados por función (nombres originales, en PascalCase):

- **Pestañas/visibilidad**: `SeleccionTab`, `MostrarCanciones`,
  `MostrarMultimedia`, `MostrarNavegador`, `MostrarMensaje`, `MostrarGrabador`,
  `MostrarMusica`, `MostrarNumCancion`, `MostrarTextoAnual`,
  `MostrarDiscursoPublico`, `MostrarTexto`, `MostrarFondoNegro`,
  `MostrarDuplicarPantalla`, `MostrarCrono`, `MostrarDesfase`, `MostrarGrupos`,
  `LimpiarBotones`.
- **Monitores**: `MonitorMultimedia`, `MonitorCrono`.
- **Geometría/escala**: `PorcentajeReloj`, `PorcentajeMensaje`,
  `SegundosFinales`, `TipoSegundosFinales`, `FormatoHora`, `DifuminadoImagen`,
  `ZoomVideoLetras`, `CronoProgresivo`.
- **Carpetas**: `CarpetasAutomaticas`, `BorradoCarpetas`, `CarpetaCanciones`,
  `CarpetaMusica`, `CarpetaMultimedia`, `CarpetaJWLibraryVideos`,
  `CarpetaJWLibraryAudios`, `CarpetaGrabacion`, `MensajesPreconfigurados`.
- **Música ambiente**: `IniciarMusicaAuto`, `DetenerMusicaAuto`, `Volumen`,
  `SegundosDetenerMusica`.
- **Descargas/medios**: `CalidadDescargaMultimedia`, `OrigenDescargaMultimedia`,
  `MultimediaDobleClick`, `CancionesSoloAudio`.
- **CRONOWEB**: `CronoWeb`, `CronoWebSite`, `CronoWebSiteID`,
  `CronoWebSitePass`, `ServerPuerto`, `ServerPass1`, `ServerPass2`.
- **Zoom**: `Zoom_SendKeyAbrir`, `Zoom_SendKeyCerrar`, `Zoom_BotonZoom`.
- **Colores**: `ColorFuente1..3`, `ColorFondo1..3`.
- **Horario**: `Horarios` (`List<string>`), `CuentaAtras`
  (`cCuentaAtrasData`), `Biblia` (`cBibliaData`).

`cCuentaAtrasData` (35 campos) define posición/tamaño/colores de reloj, cronómetro,
hora y fondo, además de `Video`, `VideoSegundos`, `ImagenFondo`, `Minutos`,
`Opacidad`, `PantallaX/Y/W/H`.

`cBibliaData` define márgenes, fuentes, alineación de la cita, color de fondo,
`MostrarNumVersiculos` y la ruta del EPUB.

## 4. CRONOWEB

La página incluida `Public/index.html` revela el contrato exacto:

```
GET http://HOST:1914/comandos/?comando=crono&token=2414
GET http://HOST:1914/comandos/?comando=foto&token=2414
GET http://HOST:1914/comandos/?comando=lista&token=2414
```

Respuesta de `crono` (claves de una letra) y su significado:

| Clave | Significado |
|-------|-------------|
| `P` | `2` si la parte actual es un consejo |
| `CS` | índice de la asignación actual (`-1` sin partes) |
| `C` | cronómetro `MM:SS` |
| `H` | hora actual `HH:MM` |
| `D` | desfase; `MiraColor()` pinta verde si empieza por `-` |
| `I` | marcador de foto (texto > 5 caracteres) |
| `C1` / `C2` | color de fuente / fondo |

`comando=lista` devuelve un array; el índice `+1` se usa para leer `C2`
(duración). El puerto y el token son configurables en la app original
(`ServerPuerto`), aunque el HTML distribuido fija `1914` y `2414`.

También existen cadenas de sincronización con `crono.jwmultimedia.org`
(`/Account/login.aspx?id=`, `/Account/data.aspx?id=`) activadas por
`CronoWebSite`.

## 5. Formatos de archivo observados

| Archivo | Evidencia | Uso |
|---------|-----------|-----|
| `perfiles.txt` | contenido: `1\|Español\|español.txt\|es\|es` | perfiles de idioma |
| `Idiomas/*.txt` | listas de etiquetas de UI por idioma | localización |
| `Idiomas/_def.txt`, `_dis.txt`, `_song.txt`, `_music.txt` | XML `PlantillaData` | plantillas de proyección |
| `Idiomas/idiomas.jw`, `idiomas2020.jw` | cadenas `.jw` | catálogo de idiomas JW |
| `config\config`, `config\setting.xml` | cadenas `config\\config`, `config\\setting.xml` | configuración persistida |
| `.jwlc` (`lista.jwlc`) | filtros `jwlc\|*.jwlc` | lista JW Library |
| `.jwmml` (`s*.jwmml`) | filtros `s*.jwmml` | lista multimedia |
| `.jwlt` (`textos.jwlt`) | filtro `jwlt\|*.jwlt` | lista de textos |
| `_fav.txt` | cadena `_fav.txt` | favoritos |
| `nwt_*.epub` | cadena `nwt_*.epub` | Biblia |
| `crono.txt` | cadena `crono.txt` | datos del cronómetro |
| `listas/d_es.txt` | UTF-16 LE, títulos de discursos | catálogo de discursos públicos |

Las plantillas `PlantillaData` contienen `Alineacion`, `FondoHorientacion`,
`FontName`, `FontSize`, `FontStyle`, `texto` (con marcadores `{0}..{3}`),
`imagen`, márgenes y colores. Los marcadores se corresponden con número,
título, letra y cita en `_song.txt`.

## 6. Integraciones de red

Cadenas literales recuperadas:

```
https://b.jw-cdn.org/apis/pub-media/GETPUBMEDIALINKS?fileformat={2}&issue=&output=json&pub={1}&langwritten={0}
https://www.jw.org/download/?booknum=0&output=html&pub=nwt&fileformat=EPUB&alllangs=0&langwritten={0}&txtCMSLang={0}&isBible=1
http://wol.jw.org/{0}/wol/h/{1}/{2}
http://wol.jw.org/{0}/wol/dt/{1}/{2}/{3}/{4}/{5}
http://tv.jw.org/#{0}
https://www.jw.org/{0}
http://api.jwmultimedia.org/ApiV2/jwmultimedia.aspx?cmd=idiomas
http://crono.jwmultimedia.org
http://www.tjutil.com/tjextractor/at
```

Funciones asociadas: descarga de canciones/multimedia de JW Library, descarga
del EPUB de la Biblia, extracción de textos de La Atalaya y sincronización del
cronómetro web.

## 7. Funciones de la UI (etiquetas en español)

Videos, Canciones, Imagenes, Audios, Documentos, Multimedia, Varios, Abrir
Carpeta, Musica Ambiente, Play Cancion, Recargar Lista, Tipo de Vista (Normal,
Ampliada, Página), Navegador Web, Mantener Sincronizado, Sincronizar Actual,
Limpiar Selección, Herramientas, Idiomas, Idioma App, Idioma Congre,
Configuración, Reloj, Cronómetro, Grabador, Colores, Perfiles, Duplicar
Pantalla, Descargar Imagenes, Cancion Inicio/Central/Final, Mensaje al
Discursante, Hora Inicio/Conclusión, Palabras de Introducción, Discurso Tesoros
de la Biblia, Busquemos Perlas Escondidas, Lectura de la Biblia, Presentaciones
de este mes, Asignación 1–3, Parte 1–3, Estudio Bíblico de Congregación,
Discurso Público, Estudio de La Atalaya, Discurso Servicio, Palabras de
Conclusión, Visita de Circuito, Esta Semana, Próxima Semana, Entre Semana, Fin
de Semana, Por Semanas, Por Reunión, Carpetas Automáticas, Monitor Crono,
Monitor Multimedia, Fondo Negro, Num Cancion, Texto del Año, Mensaje %, Reloj %,
Favoritos, Original, Traduccion, Escritorio, Timbre, Vista Preliminar, Mostrar
Texto, Fuente, Plantilla Común, Carpetas, Grabación, Formato Hora, Desfase,
Recordar, Días de la semana, Inicio/Detener Automáticamente, Volumen, Crono
Web, Reproductor, Difuminado Imágenes, Descargas, Zoom Video Letras, Captura de
Pantalla, Cuenta Atrás, Tamaño Letra, Posición, Imagen de Fondo, Opacidad,
Pantalla, Pantalla Completa, Doble Click, Solo Audio, Visor Monitor, Biblia,
Puerto, Tamaño Reloj, Tamaño Círculo, Marcas Minuto, Colores, Tamaño Imagen,
Márgenes, Num Versículo, Cita, Horizontal, Vertical.

## 8. Lagunas y trabajo pendiente

- **Cuerpos C#**: no decompilados. La lógica exacta de `frmControl` (805
  métodos) no está reconstruida; se infirió por nombres, metadatos y archivos.
- **`config\config` y `config\setting.xml`**: no hay muestras en la instalación
  analizada; se desconoce si es XML, binario o JSON. La reescritura define un
  esquema JSON propio y versionado.
- **`.jwlc` / `.jwmml`**: no hay muestras; el lector actual acepta JSON y líneas
  de rutas, marcando el formato como no confirmado.
- **Algoritmo exacto del desfase**: se dedujo la regla de color del HTML
  (`-` = verde), no la fórmula interna.
- **Duraciones por defecto** de las partes: no están en los archivos
  inspeccionados; el ejemplo de la UI es editable y no pretende ser canónico.
- **Grabador MP3**: identificado (NAudio + LAME) y descartado por decisión de producto.
- **Descargas jw.org**: implementadas en la fase 3 (sección 11).
- **EPUB**: implementado en `jwm_core::bible`; ver sección 10.
- **Recursos incrustados** (19 recursos de manifiesto) no extraídos en detalle.

## 9. Correspondencia con la reescritura

| Original | Reescritura |
|----------|-------------|
| WinForms + DevExpress | HTML/CSS/JS en WebView (Tauri) |
| `ConfigData` | `jwm_core::Config` (serde JSON) |
| `cCronoCore` | `jwm_core::countdown::CountdownEngine` |
| `MonitorMultimedia` / `MonitorCrono` | ventanas `visor` y `visor-crono`, cada una a su monitor |
| `Grapevine` + CRONOWEB | `jwm_core::remote` (TcpListener, sin dependencias) |
| VLC / WMP | `<video>`/WebKit para vista previa y `ffplay` para proyección |
| NAudio + LAME | fuera de alcance por decisión de producto |
| EPUB `nwt_*.epub` | `jwm_core::bible` (`zip` + `quick-xml`) |
| Descargas jw.org | `jwm_core::jworg` + `reqwest` en Tauri |
| VLC embebido | `ffplay` (ffmpeg) en el monitor multimedia |
| SQLite | no necesario para el alcance actual |

Las referencias de evidencia del análisis están asociadas al SHA-256 anterior;
cualquier comparación con otra compilación debe rehacerse.

## 10. Lector EPUB implementado

`jwm_core::bible` implementa el flujo que usaba `JWMultimedia.Biblia.cBibliaEpub`:

1. `META-INF/container.xml` → `rootfile` → OPF.
2. OPF: `dc:title`, `manifest`, `spine` y `spine@toc`.
3. Índice:
   - EPUB 3: documento `properties="nav"`, `<nav epub:type="toc">`, anidamiento
     de `<ol>` y etiquetas de grupo (`<span>` o enlaces padre).
   - EPUB 2: `toc.ncx`, jerarquía `navPoint` y `content@src`.
   - Respaldo: orden del spine.
4. Texto: conversión de XHTML a párrafos, decodificación de entidades y
   detección de versículos con `<sup>` numérico o elementos con clase `vl` /
   `verse`.
5. Proyección por rango (`Desde`/`Hasta`) y cita editable.

Pruebas incluidas en `crates/jwm-core/src/bible.rs`:

- `opens_epub_and_navigation`: OPF, nav anidado y spine.
- `extracts_verses_from_sup_and_vl`: ambos marcadores de versículo.
- `resolves_relative_and_parent_paths`: rutas `../`, `/` y porcentajes.
- `decodes_entities`: `&amp;`, `&#49;`, `&laquo;`, etc.

Validación con el EPUB real `nwt_S.epub` (14,9 MB):

- 1.590 entradas de índice (libros, capítulos, contenido y apéndices).
- 1.189 capítulos bíblicos; los cinco libros de un solo capítulo (Abdías,
  Filemón, 2 Juan, 3 Juan, Judas) se enlazan directamente.
- 30.964 versículos extraídos, 0 errores de lectura.
- Los huecos de numeración corresponden a versículos omitidos por la NWT
  (Mat. 17:21; 18:11; 23:14; Mar. 7:16; 9:44,46; 11:26; 15:28; Luc. 17:36;
  23:17; Juan 5:4; Hech. 8:37; 15:34; 24:7; 28:29; Rom. 16:24). Juan 8 empieza
  en el versículo 12, como en esta edición.
- Los capítulos reales usan `biblechapternavN.xhtml` como índice de capítulos y
  `chapterN_verseM` como anclas; el número de capítulo (`class="w_ch"`) se
  descarta y las notas al pie (`groupFootnote`, `noteref`) se excluyen.

Límites conocidos: no se soporta `.jwpub` (SQLite cifrado de JW Library); un
capítulo enlazado con ancla dentro de un documento grande muestra el documento
completo y el rango de versículos filtra la selección.

## 11. Descargas de jw.org implementadas

La API usada por el original se reimplementó en `jwm_core::jworg`:

```
GET https://b.jw-cdn.org/apis/pub-media/GETPUBMEDIALINKS
    ?pub={símbolo}&langwritten={código}&fileformat={EPUB,MP3,...}&issue={YYYYMM}&output=json
```

- El código de idioma debe ser el de JW, no el ISO (`S`, `E`, `F`, `X`…).
  `Idiomas/idiomas.jw` guarda la correspondencia en el campo `Lp` (`lp-s` → `S`);
  `iso_to_jw()` incluye las lenguas más habituales.
- Formatos verificados: `EPUB`, `JWPUB`, `PDF`, `MP3`, `MP4`.
- Presets: `nwt` (Biblia, EPUB/MP3), `sjjm` (cancionero, MP3/MP4), `osg`
  (canciones originales), `mwb` (cuaderno, EPUB/JWPUB/PDF, edición bimestral) y
  `w` (Atalaya de estudio, EPUB/JWPUB/PDF, edición mensual).
- La respuesta se aplana a archivos con título, formato, tamaño, duración y
  nombre sugerido. Los nombres se toman del último segmento de la URL oficial
  (`nwt_S.epub`, `nwt_01_Ge_S_01.mp3`), que evita colisiones de `track` entre
  libros bíblicos.
- Las descargas se hacen con `reqwest` en hilo bloqueante, escriben un `.part`
  y renombran al terminar. Se emiten eventos `jw-download` con bytes y total.
- Verificación: el EPUB descargado coincide byte a byte (SHA-256) con el
  `nwt_S.epub` de la carpeta de Descargas del usuario.
