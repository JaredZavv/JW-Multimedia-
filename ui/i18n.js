/* JW Multimedia + — lightweight Spanish/English UI dictionary.
 *
 * Spanish is the source language and the default. Keys are the canonical
 * Spanish strings used by the markup and the controllers; `en` holds the
 * English translation. Dynamic messages may use `{name}` placeholders.
 */
(function () {
  const EN = {
    /* Navigation and general */
    "Perfil": "Profile",
    "Multimedia": "Multimedia",
    "Canciones": "Songs",
    "Texto": "Text",
    "Biblia": "Bible",
    "Cronómetro": "Timer",
    "Descargas": "Downloads",
    "Ajustes": "Settings",
    "Actualizaciones": "Updates",
    "Comprueba nuevas versiones publicadas en GitHub.": "Check for new versions published on GitHub.",
    "Buscar actualizaciones": "Check for updates",
    "Actualizar ahora": "Update now",
    "La actualización se instala automáticamente y conserva tu configuración y datos.": "The update is installed automatically and keeps your settings and data.",
    "Actualización disponible": "Update available",
    "Actualización disponible: {version}": "Update available: {version}",
    "Cambios nuevos en GitHub": "New changes on GitHub",
    "Buscando actualizaciones…": "Checking for updates…",
    "Descargando actualización…": "Downloading update…",
    "Descargando actualización… {progress} %": "Downloading update… {progress} %",
    "Instalando actualización…": "Installing update…",
    "Hay cambios nuevos en GitHub; aún no hay una release para instalar.": "There are new changes on GitHub; there is no release available to install yet.",
    "La aplicación está actualizada (v{version}).": "The app is up to date (v{version}).",
    "La aplicación está actualizada.": "The app is up to date.",
    "Español": "Spanish",
    "English": "English",
    "Inglés": "English",
    "Portugués": "Portuguese",
    "Francés": "French",
    "Alemán": "German",
    "Italiano": "Italian",
    "Neerlandés": "Dutch",
    "Ruso": "Russian",
    "Polaco": "Polish",
    "Griego": "Greek",
    "Rumano": "Romanian",
    "Catalán": "Catalan",
    "Ucraniano": "Ukrainian",
    "Sueco": "Swedish",
    "Danés": "Danish",
    "Noruego": "Norwegian",
    "Finés": "Finnish",
    "Checo": "Czech",
    "Eslovaco": "Slovak",
    "Esloveno": "Slovenian",
    "Croata": "Croatian",
    "Búlgaro": "Bulgarian",
    "Húngaro": "Hungarian",
    "Turco": "Turkish",
    "Árabe": "Arabic",
    "Hebreo": "Hebrew",
    "Hindi": "Hindi",
    "Indonesio": "Indonesian",
    "Cingalés": "Sinhala",
    "Vietnamita": "Vietnamese",
    "Coreano": "Korean",
    "Japonés": "Japanese",
    "Chino simplificado": "Simplified Chinese",
    "Chino tradicional": "Traditional Chinese",
    "Suajili": "Swahili",
    "Afrikáans": "Afrikaans",
    "Tagalo": "Tagalog",
    "Cebuano": "Cebuano",
    "Waray": "Waray",
    "Ilocano": "Ilocano",
    "Sesotho": "Sesotho",
    "Amárico": "Amharic",
    "Bengalí": "Bengali",
    "Persa": "Persian",
    "Guyaratí": "Gujarati",
    "Canarés": "Kannada",
    "Birmano": "Burmese",
    "Maratí": "Marathi",
    "Nepalí": "Nepali",
    "Panyabí": "Punjabi",
    "Shona": "Shona",
    "Tamil": "Tamil",
    "Telugu": "Telugu",
    "Urdu": "Urdu",
    "Zulú": "Zulu",
    "Otro": "Other",

    /* Library / songs */
    "Biblioteca": "Library",
    "Filtro de semana": "Week filter",
    "Buscar en la biblioteca…": "Search the library…",
    "Importar": "Import",
    "Recargar": "Reload",
    "Sin resultados": "No results",
    "Configura tus carpetas en <strong>Ajustes</strong> y pulsa Recargar.":
      "Configure your folders in <strong>Settings</strong> and press Reload.",
    "Buscar canción o número…": "Search song or number…",
    "Reunión de esta semana": "This week’s meeting",
    "Reunión de fin de semana": "Weekend meeting",
    "Vista previa": "Preview",
    "Selecciona una canción": "Select a song",
    "Se mostrará la letra tal como se proyectará.": "The lyrics will be shown as they will be projected.",
    "Entre semana": "Midweek",
    "Fin de semana": "Weekend",
    "Importados": "Imported",
    "Guía de actividades": "Activity Guide",
    "Visita de circuito": "Circuit visit",
    "Música": "Music",
    "Videos JW Library": "JW Library Videos",
    "Grabaciones": "Recordings",
    "Video": "Video",
    "Audio": "Audio",
    "Imagen": "Image",
    "Documento": "Document",
    "Canción": "Song",
    "Archivo": "File",
    "Lectura": "Reading",
    "elemento": "item",
    "elementos": "items",
    "Sin archivos": "No files",
    "Nada seleccionado": "Nothing selected",
    "Elige un elemento de la biblioteca.": "Choose an item from the library.",
    "Selecciona un archivo": "Select a file",
    "Ilustración {number}": "Illustration {number}",
    "Recargando biblioteca…": "Reloading library…",
    "Sin canciones": "No songs",
    "Apunta la carpeta de canciones en Ajustes.": "Set the songs folder in Settings.",
    "Canción {number}": "Song {number}",
    "Dejar de proyectar": "Stop projecting",
    "Proyectar selección": "Project selection",
    "Selecciona algo primero": "Select something first",
    "Proyectado en la salida": "Projected to output",
    " · pendiente": " · pending",
    " · ya descargada": " · already downloaded",
    "{count} canción(es) todavía no están descargadas. Pulsa «Actualizar reunión ahora» en Ajustes.":
      "{count} song(s) are not downloaded yet. Click “Update meetings now” in Settings.",
    "Canciones que se usarán en esta reunión. Se reutilizan las que ya tienes descargadas.":
      "Songs that will be used at this meeting. Any already downloaded are reused.",
    "Nunca": "Never",
    "Sin actualizar": "Not updated",
    "Entre semana: {image} img, {videos} videos, {songs} canciones ({updated})":
      "Midweek: {image} img, {videos} videos, {songs} songs ({updated})",
    "Fin de semana: {image} img, {songs} canciones ({updated})":
      "Weekend: {image} img, {songs} songs ({updated})",
    "Actualizando reuniones…": "Updating meetings…",
    "Entre semana: {image} img, {songs} canciones · Fin de semana: {weekendImage} img, {weekendSongs} canciones":
      "Midweek: {image} img, {songs} songs · Weekend: {weekendImage} img, {weekendSongs} songs",

    /* Player / transport */
    "Selecciona un audio o vídeo": "Select an audio or video",
    "El reproductor integrado no soporta este códec. Puedes usar «Abrir con app del sistema».":
      "The built-in player does not support this codec. You can use “Open with system app”.",
    "No se pudo reproducir este formato": "Could not play this format",
    "No se pudo reproducir en el reproductor integrado. Usa «Abrir con app del sistema».":
      "Could not play in the built-in player. Use “Open with system app”.",
    "No se pudo abrir el reproductor externo; usando la salida integrada.":
      "Could not open the external player; using the built-in output.",
    "En espera": "Idle",
    "Reproduciendo": "Playing",
    "Finalizado": "Finished",
    "En pausa": "Paused",
    "Listo": "Ready",
    "Sin reproducción": "Not playing",
    "Anterior": "Previous",
    "Reproducir": "Play",
    "Pausar": "Pause",
    "Siguiente": "Next",
    "Posición de reproducción": "Playback position",
    "Silenciar": "Mute",
    "Activar sonido": "Unmute",
    "Volumen": "Volume",

    /* Text templates */
    "Texto del año": "Year Text",
    "Texto del año {year}": "Year Text {year}",
    "Texto del año 2026": "Year Text 2026",
    "Se actualiza cada año desde WOL.": "Updated every year from WOL.",
    "Nueva plantilla": "New template",
    "Proyectar": "Project",
    "Textos de la reunión": "Meeting texts",
    "Sin textos bíblicos para esta reunión.": "No Bible texts for this meeting.",
    "La Atalaya": "The Watchtower",
    "No se encontró el libro en la Biblia": "The book was not found in the Bible",
    "No se encontró el capítulo en la Biblia": "The chapter was not found in the Bible",
    "Vista previa real": "Live preview",
    "Nombre de la plantilla": "Template name",
    "Eliminar": "Delete",
    "Título": "Title",
    "Letra": "Font",
    "Elegir letra": "Choose font",
    "Tamaño": "Size",
    "Color": "Color",
    "Alineación": "Alignment",
    "Centrado": "Center",
    "Izquierda": "Left",
    "Derecha": "Right",
    "Fondo": "Background",
    "Imagen de fondo": "Background image",
    "ninguna": "none",
    "Elegir…": "Choose…",
    "Quitar": "Clear",
    "Negrita": "Bold",
    "Cursiva": "Italic",
    "Mostrar título": "Show title",
    "Mostrar etiqueta": "Show label",
    "Guardar plantilla": "Save template",
    "Plantilla": "Template",
    "Plantilla guardada": "Template saved",
    "Estilo biblia": "Bible style",
    "Texto bíblico": "Bible text",
    "Escribe aquí el texto bíblico…": "Enter the Bible text here…",
    "Discurso público": "Public talk",
    "Proyectar discurso público": "Project public talk text",
    "No se encontró la plantilla del discurso público": "Public talk template not found",
    "Escribe aquí el título o el texto del discurso…": "Enter the talk title or text here…",
    "“Felices los que reconocen sus necesidades espirituales” (Mt 5:3)":
      "“Happy are those conscious of their spiritual need” (Mt 5:3)",
    "Sin texto": "No text",
    "Plantilla creada. Edita el texto y pulsa Guardar plantilla.":
      "Template created. Edit the text and click Save template.",
    "Las plantillas predeterminadas no se pueden eliminar": "Default templates cannot be deleted",
    "Disponible en la aplicación": "Available in the app",
    "Imágenes": "Images",
    "Texto proyectado": "Text projected",
    "Texto del año {year} actualizado": "Year Text {year} updated",
    "La importación está disponible en la aplicación": "Importing is available in the app",
    "Importar archivos adicionales": "Import additional files",
    "Todos": "All",
    "Todos los archivos": "All files",
    "Importados {count} archivo(s)": "{count} file(s) imported",
    "Nueva parte": "New part",

    /* Bible */
    "EPUB": "EPUB",
    "Abrir": "Open",
    "Buscar libro…": "Search book…",
    "Sin EPUB": "No EPUB",
    "Preparando la Biblia…": "Preparing the Bible…",
    "Descargando la Biblia…": "Downloading the Bible…",
    "La Biblia se descarga automáticamente.": "The Bible is downloaded automatically.",
    "Abre tu archivo de la Biblia para ver los libros.": "Open your Bible file to see the books.",
    "Formatos: EPUB 2 y EPUB 3.": "Formats: EPUB 2 and EPUB 3.",
    "Sin capítulo": "No chapter",
    "1 o 1-5": "1 or 1-5",
    "Versículos": "Verses",
    "Seleccionar": "Select",
    "Guardar más tarde": "Save for later",
    "Selecciona un libro y un capítulo": "Select a book and a chapter",
    "Escribe «1» o «1-5» para elegir los versículos.": "Enter “1” or “1-5” to choose the verses.",
    "Abre tu archivo de la Biblia.": "Open your Bible file.",
    "Sin coincidencias": "No matches",
    "Escribe la ruta del EPUB": "Enter the EPUB path",
    "Abriendo EPUB…": "Opening EPUB…",
    "{books} libros · {documents} documentos": "{books} books · {documents} documents",
    "El EPUB no tiene un índice de libros utilizable": "The EPUB has no usable book index",
    "Este documento no contiene texto.": "This document contains no text.",
    "Selecciona un capítulo o versículos.": "Select a chapter or verses.",
    "Lecturas guardadas": "Saved readings",
    "Sin lecturas": "No saved readings",
    "Guarda una lectura desde la Biblia.": "Save a reading from the Bible.",
    "Proyectar lectura": "Project reading",
    "Selecciona un capítulo primero": "Select a chapter first",
    "Escribe un versículo o rango válido": "Enter a valid verse or range",
    "No hay texto en ese rango": "There is no text in that range",
    "Lectura guardada": "Reading saved",
    "Lectura detenida. Puedes proyectar la siguiente.": "Reading stopped. You can project the next one.",
    "Lectura proyectada": "Reading projected",

    /* Timer */
    "Cronómetro de reunión": "Meeting timer",
    "Parte": "Part",
    "Duración": "Duration",
    "Consejo": "Counsel",
    "+ Añadir parte": "+ Add part",
    "Sin partes": "No parts",
    "Salida preparada": "Output ready",
    "‹ Anterior": "‹ Previous",
    "Siguiente ›": "Next ›",
    "Iniciar": "Start",
    "Detener": "Stop",
    "Activo": "Running",
    "Excedido": "Over time",
    "Fin del programa": "End of program",
    "Sin partes programadas": "No scheduled parts",
    "{index} de {total} partes": "Part {index} of {total}",
    "Parte {number}": "Part {number}",
    "mm:ss o segundos": "mm:ss or seconds",
    "Sección: {section}": "Section: {section}",
    "Parte anterior": "Previous part",
    "Parte siguiente": "Next part",
    "Palabras de introducción": "Opening words",
    "Discurso: Tesoros de la Biblia": "Talk: Treasures From God’s Word",
    "Busquemos perlas escondidas": "Digging for Spiritual Gems",
    "Lectura de la Biblia": "Bible Reading",
    "Presentaciones de este mes": "This Month’s Presentations",
    "Estudio bíblico de congregación": "Congregation Bible Study",
    "Consejo del superintendente": "Superintendent’s Counsel",
    "Palabras de conclusión": "Concluding words",
    "Empecemos conversaciones": "Starting a Conversation",
    "Hagamos revisitas": "Making Return Visits",
    "Hagamos discípulos": "Making Disciples",
    "Estudio bíblico de la congregación": "Congregation Bible Study",
    "Estudio de La Atalaya": "Watchtower Study",
    "Reunión con los ancianos": "Meeting with elders",
    "Discurso para la congregación": "Talk to the congregation",
    "Estudio bíblico": "Bible study",

    /* Downloads */
    "Descargas de jw.org": "jw.org Downloads",
    "Biblia EPUB": "Bible EPUB",
    "Cancionero audio": "Songbook audio",
    "Consulta": "Query",
    "Publicación": "Publication",
    "Biblia — EPUB": "Bible — EPUB",
    "Biblia — audio MP3": "Bible — MP3 audio",
    "Cancionero — audio": "Songbook — audio",
    "Cancionero — vídeo": "Songbook — video",
    "Canciones originales": "Original songs",
    "Cuaderno de reunión — EPUB": "Meeting workbook — EPUB",
    "Atalaya de estudio — EPUB": "Study Watchtower — EPUB",
    "Personalizado…": "Custom…",
    "Símbolo": "Symbol",
    "Idioma": "Language",
    "Formatos": "Formats",
    "Edición": "Issue",
    "opcional": "optional",
    "Consultar": "Search",
    "Carpeta de descarga": "Download folder",
    "Examinar…": "Browse…",
    "La edición solo hace falta para revistas y cuadernos. Descarga contenido público para uso personal.":
      "The issue is only needed for magazines and workbooks. Download public content for personal use.",
    "Resultados": "Results",
    "Sin consulta": "No query",
    "Filtrar…": "Filter…",
    "Consulta una publicación": "Search for a publication",
    "Los archivos aparecerán aquí con su formato y tamaño.": "Files will appear here with their format and size.",
    "0 archivos": "0 files",
    "Descargar seleccionados": "Download selected",
    "Cola de descargas": "Download queue",
    "archivo": "file",
    "archivos": "files",
    "archivo encontrado": "file found",
    "archivos encontrados": "files found",
    "archivo descargado": "file downloaded",
    "archivos descargados": "files downloaded",
    "Indica publicación, idioma y al menos un formato": "Enter a publication, language, and at least one format",
    "Consultando jw.org…": "Searching jw.org…",
    "{selected} de {total} seleccionados · {size}": "{selected} of {total} selected · {size}",
    "En cola": "Queued",
    "Error": "Error",
    "Completado": "Completed",
    "Ya hay descargas en curso": "Downloads are already in progress",
    "Selecciona al menos un archivo": "Select at least one file",
    "Indica una carpeta de descarga": "Set a download folder",
    "Vas a descargar {count} archivos ({size}). ¿Continuar?":
      "You are about to download {count} files ({size}). Continue?",
    ", {count} con error": ", {count} failed",
    "Elegir carpeta": "Choose folder",
    "Elegir carpeta de descarga": "Choose download folder",
    "Escribe la carpeta de JMultimedia": "Enter the JMultimedia folder",
    "perfil importado": "profile imported",
    "perfiles importados": "profiles imported",
    "Error al iniciar: {error}": "Startup error: {error}",

    /* Settings — general */
    "Elige las carpetas, las salidas de pantalla y cómo funciona el cronómetro.":
      "Choose folders, screen outputs, and how the timer works.",
    "Los cambios se aplican al guardar": "Changes are applied when saved",
    "Guardar cambios": "Save changes",
    "General": "General",
    "Secciones de ajustes": "Settings sections",
    "Salidas y monitores": "Outputs and monitors",
    "Controla qué salida puede usarse según cuántas pantallas tengas conectadas.":
      "Control which output can be used based on how many screens are connected.",
    "Detectando monitores…": "Detecting monitors…",
    "Con 1 o 2 monitores, habilitar": "With 1 or 2 monitors, enable",
    "Con 3 o más monitores, multimedia y cronómetro quedan disponibles a la vez. El monitor de cada salida se elige en su pestaña.":
      "With 3 or more monitors, multimedia and timer are available at the same time. Each output’s monitor is chosen in its tab.",
    "Carpetas": "Folders",
    "Ubicaciones que usa la aplicación para leer y guardar archivos. Déjalas vacías para usar las rutas predeterminadas.":
      "Locations the app uses to read and save files. Leave them empty to use the default paths.",
    "Música ambiente": "Background music",
    "No se encontraron canciones en la computadora": "No songs were found on the computer",
    "No se pudo reproducir la música ambiente": "Could not play background music",
    "Apaga la música ambiente antes de proyectar": "Turn off background music before projecting",
    "Detén la proyección antes de activar la música ambiente": "Stop the projection before turning on background music",
    "Vídeos JW Library": "JW Library videos",
    "Audios JW Library": "JW Library audio",
    "Interfaz": "Interface",
    "Idioma de la interfaz": "Interface language",
    "Cambia el idioma de los textos de la aplicación. Se aplica al guardar.":
      "Changes the language of the app’s text. Applied when saved.",
    "Idioma de la interfaz, tamaño de los textos y lengua usada en las descargas.":
      "Interface language, text size, and language used for downloads.",
    "Tamaño de la interfaz": "Interface size",
    "100 % es el tamaño normal; 125 % agranda textos y controles de toda la interfaz. Se previsualiza al instante y se guarda con «Guardar cambios».":
      "100% is the normal size; 125% enlarges text and controls across the interface. Preview updates instantly and is saved with “Save changes”.",
    "Restablecer 100 %": "Reset to 100%",
    "Idioma para las descargas de jw.org": "Language for jw.org downloads",
    "Se usa al consultar publicaciones y al buscar contenido semanal en jw.org.":
      "Used when searching publications and weekly content on jw.org.",
    "Comportamiento": "Behavior",
    "Opciones generales de presentación y reproducción.": "General presentation and playback options.",
    "Cronómetro progresivo": "Progressive timer",
    "El tiempo avanza en vivo y se recalcula con el reloj.": "Time advances live and is recalculated against the clock.",
    "Mostrar desfase": "Show offset",
    "Indica cuánto se adelanta o se retrasa la parte activa.": "Shows how far ahead or behind the active part is.",
    "Mostrar número de canción": "Show song number",
    "Incluye el número junto al título en la salida.": "Includes the number next to the title on the output.",
    "Duplicar pantalla": "Duplicate screen",
    "Muestra la misma vista también en la pantalla secundaria.": "Shows the same view on the secondary screen as well.",
    "Migración desde JMultimedia clásico": "Migration from classic JMultimedia",
    "Importa los perfiles de una instalación antigua.": "Imports profiles from an old installation.",
    "Carpeta con perfiles.txt": "Folder containing perfiles.txt",
    "Carpeta que contiene perfiles.txt": "Folder containing perfiles.txt",
    "Importar perfiles": "Import profiles",
    "Copia los perfiles encontrados a la carpeta de datos de la aplicación.":
      "Copies found profiles into the app data folder.",
    "JW Multimedia + 0.1.11 · Rust + Tauri · Reconstruido a partir de JMultimedia 2.7.0.0 (.NET, WinForms, VLC, NAudio, SQLite, EPUB).":
      "JW Multimedia + 0.1.11 · Rust + Tauri · Rebuilt from JMultimedia 2.7.0.0 (.NET, WinForms, VLC, NAudio, SQLite, EPUB).",
    "Elegir carpeta de canciones": "Choose songs folder",
    "Elegir carpeta de música ambiente": "Choose background music folder",
    "Elegir carpeta multimedia": "Choose multimedia folder",
    "Elegir carpeta de grabaciones": "Choose recordings folder",
    "Elegir carpeta de vídeos de JW Library": "Choose JW Library videos folder",
    "Elegir carpeta de audios de JW Library": "Choose JW Library audio folder",
    "Elegir carpeta de descargas": "Choose downloads folder",
    "Elegir carpeta de la reunión": "Choose meeting folder",
    "Elegir carpeta de JMultimedia clásico": "Choose classic JMultimedia folder",

    /* Settings — output monitor rules */
    "Monitor {number}": "Monitor {number}",
    "Pantalla {number}": "Screen {number}",
    "{count} monitor": "{count} monitor",
    "{count} monitores": "{count} monitors",
    "Sin asignar": "Unassigned",
    "Bloqueada": "Locked",
    "Disponible": "Available",
    "No se pudo detectar la cantidad de pantallas. Ambas salidas quedan disponibles; la regla se aplicará cuando se detecten monitores.":
      "Could not detect the number of screens. Both outputs remain available; the rule will apply once monitors are detected.",
    "Hay {count} monitores detectados: multimedia y cronómetro están disponibles a la vez. Esta regla solo se aplica con 1 o 2 monitores.":
      "{count} monitors detected: multimedia and timer are both available. This rule only applies with 1 or 2 monitors.",
    "Con {count} monitor solo puede usarse {output}. Conecta un tercer monitor para habilitar las dos salidas.":
      "With {count} monitor, only {output} can be used. Connect a third monitor to enable both outputs.",
    "Con {count} monitores solo puede usarse {output}. Conecta un tercer monitor para habilitar las dos salidas.":
      "With {count} monitors, only {output} can be used. Connect a third monitor to enable both outputs.",
    "el cronómetro": "the timer",
    " Pulsa «Guardar cambios» para aplicar la nueva regla.": " Press “Save changes” to apply the new rule.",
    "con {count} monitor": "with {count} monitor",
    "con {count} monitores": "with {count} monitors",
    "Salida bloqueada {countLabel}: la salida activa es Cronómetro. Cambia la regla en General → Salidas y monitores o conecta un tercer monitor.":
      "Output locked {countLabel}: the active output is Timer. Change the rule in General → Outputs and monitors or connect a third monitor.",
    "Salida bloqueada {countLabel}: la salida activa es Multimedia. Cambia la regla en General → Salidas y monitores o conecta un tercer monitor.":
      "Output locked {countLabel}: the active output is Multimedia. Change the rule in General → Outputs and monitors or connect a third monitor.",
    "La salida multimedia está bloqueada; la plantilla se habilitará cuando esa salida esté disponible.":
      "The multimedia output is locked; the template will be enabled when that output is available.",
    "Activa «Mostrar texto cuando no hay proyección» para elegir la plantilla.":
      "Turn on “Show text when nothing is projected” to choose the template.",
    "Guarda los cambios para aplicar la nueva regla de monitores.":
      "Save your changes to apply the new monitor rule.",
    "Multimedia está bloqueada con 1 o 2 monitores. Cámbialo en Ajustes → General → Salidas y monitores.":
      "Multimedia is locked with 1 or 2 monitors. Change it in Settings → General → Outputs and monitors.",
    "El cronómetro está bloqueado con 1 o 2 monitores. Cámbialo en Ajustes → General → Salidas y monitores.":
      "The timer is locked with 1 or 2 monitors. Change it in Settings → General → Outputs and monitors.",
    "Ajustes guardados": "Settings saved",

    /* Settings — multimedia */
    "Salida multimedia": "Multimedia output",
    "Vídeo, imágenes y texto en la pantalla principal.": "Video, images, and text on the main output.",
    "Monitor de salida": "Output monitor",
    "Volumen de salida (%)": "Output volume (%)",
    "Mostrar siempre en este monitor": "Always show on this monitor",
    "Abre la salida multimedia al iniciar y la mantiene lista para proyectar.":
      "Opens the multimedia output at startup and keeps it ready to project.",
    "Mostrar texto cuando no hay proyección": "Show text when nothing is projected",
    "Muestra la plantilla elegida en la salida mientras no se proyecta multimedia.":
      "Shows the selected template on the output while no multimedia is being projected.",
    "Plantilla de texto": "Text template",
    "Mostrar salida ahora": "Show output now",
    "Muestra el contenido actual en la salida multimedia.": "Shows the current content on the multimedia output.",
    "Opciones para consultar, descargar y actualizar el contenido semanal.":
      "Options for searching, downloading, and updating weekly content.",
    "Calidad preferida de vídeo": "Preferred video quality",
    "Todas las calidades": "All qualities",
    "Mostrar audiodescripciones": "Show audio descriptions",
    "Incluye las versiones con audiodescripción en los resultados.":
      "Includes audio-described versions in results.",
    "Carpeta de la reunión (opcional)": "Meeting folder (optional)",
    "Si queda vacía se usa la carpeta de descargas de jw.org seguida de «Reunión».":
      "If empty, the jw.org downloads folder followed by “Reunión” is used.",
    "Actualizar programa y multimedia cada lunes": "Update program and media every Monday",
    "Comprueba la semana al iniciar y cada minuto: al cambiar el lunes descarga el programa y la multimedia correspondientes.":
      "Checks the week at startup and every minute: when Monday arrives, it downloads that week’s program and media.",
    "Actualizar reuniones ahora": "Update meetings now",
    "Los vídeos se reproducen a pantalla completa con audio en el monitor elegido. La vista previa y la barra inferior usan el mismo reproductor.":
      "Videos play full screen with audio on the selected monitor. The preview and bottom bar use the same player.",

    /* Settings — timer */
    "Salida cronómetro": "Timer output",
    "Cuenta atrás para las partes de la reunión.": "Countdown for meeting parts.",
    "Abre la salida del cronómetro al iniciar y la mantiene visible.":
      "Opens the timer output at startup and keeps it visible.",
    "Ver multimedia en esta salida": "Show multimedia on this output",
    "Refleja el contenido de multimedia con un reloj compacto superpuesto. La salida cronómetro debe estar habilitada.":
      "Mirrors multimedia content with a compact clock overlay. The timer output must be enabled.",
    "Mostrar cronómetro ahora": "Show timer now",
    "Abre la salida del cronómetro con la parte actual.": "Opens the timer output with the current part.",
    "Números y alerta": "Numbers and alert",
    "Aspecto de la cuenta atrás y aviso antes de llegar a cero.":
      "Countdown appearance and warning before reaching zero.",
    "Tamaño de los números": "Number size",
    "Arrastra el control o usa la rueda del ratón sobre la salida del cronómetro para ajustar los números.":
      "Drag the slider or use the mouse wheel over the timer output to adjust the numbers.",
    "Avisar cuando queden (segundos)": "Alert with (seconds) remaining",
    "Color de alerta": "Alert color",
    "Durante los últimos segundos indicados, el tiempo cambia al color de alerta y parpadea. Al llegar a cero no avanza automáticamente: usa «Siguiente» para continuar.":
      "During the last specified seconds, the time changes to the alert color and blinks. At zero it does not advance automatically: use “Next” to continue.",
    "En la pestaña Cronómetro, «Detener» finaliza la parte actual y deja la siguiente seleccionada en pausa. Pulsa «Iniciar» para comenzarla.":
      "On the Timer tab, “Stop” ends the current part and leaves the next one selected in pause. Press “Start” to begin it.",

    /* Stage sidebar */
    "Seleccionado": "Selected",
    "Proyectar selección": "Project selection",
    "Lecturas guardadas": "Saved readings",
    "Siguiente": "Next",

    /* Output window */
    "Salida": "Output",
    "Formato de vídeo no compatible": "Unsupported video format",
    "Usa «Abrir con app del sistema» en la ventana principal.":
      "Use “Open with system app” in the main window.",

    /* Font samples */
    "Elegancia clásica": "Classic elegance",
    "Refinada y legible": "Refined and readable",
    "Estilo biblia": "Bible style",
    "Lectura cálida": "Warm reading",
    "Alta legibilidad": "High legibility",
    "Moderna y limpia": "Modern and clean",
    "Geométrica y suave": "Geometric and soft",
    "Clásica de imprenta": "Print classic",
    "Editorial y sobria": "Editorial and sober",
    "Serif muy legible": "Highly readable serif",
    "Rusa y equilibrada": "Russian and balanced",
    "Cobertura universal": "Universal coverage",
    "Periodística fina": "Fine journalistic",
    "Elegante y amplia": "Elegant and wide",
    "Contraste moderno": "Modern contrast",
    "Firme y cálida": "Firm and warm",
    "Académica antigua": "Old academic",
    "Humanista viva": "Lively humanist",
    "Libro clásico": "Classic book",
    "Slab suave": "Soft slab",
    "Slab geométrica": "Geometric slab",
    "Slab robusta": "Robust slab",
    "Tradición rusa": "Russian tradition",
    "Display femenina": "Feminine display",
    "Capitular romana": "Roman initial",
    "Títulos con carácter": "Characterful titles",
    "Lectura con contraste": "Contrasted reading",
    "Periodismo actual": "Modern journalism",
    "Lectura digital": "Digital reading",
    "Interfaz nítida": "Crisp interface",
    "Neutral y versátil": "Neutral and versatile",
    "Amable y clara": "Friendly and clear",
    "Sobria y redonda": "Sober and round",
    "Elegante geométrica": "Elegant geometric",
    "Compacta moderna": "Modern compact",
    "Redondeada suave": "Soft rounded",
    "Ligera y actual": "Light and current",
    "Grotesca expresiva": "Expressive grotesque",
    "Redonda amable": "Friendly round",
    "Semi-condensada": "Semi-condensed",
    "Grotesca firme": "Firm grotesque",
    "Minimalista": "Minimalist",
    "Geométrica limpia": "Clean geometric",
    "Tecnológica": "Technological",
    "Futurista": "Futuristic",
    "Clara y geométrica": "Clear and geometric",
    "Suave y legible": "Soft and readable",
    "Impacto en mayúsculas": "Uppercase impact",
    "Titular contundente": "Bold headline",
    "Condensada fuerte": "Strong condensed",
    "Pincel informal": "Casual brush",
    "Caligrafía fluida": "Fluid calligraphy",
    "Cursiva elegante": "Elegant cursive",
    "Trazo delicado": "Delicate stroke",
    "Brocha clásica": "Classic brush",
    "Retro divertida": "Playful retro",
    "Manuscrita casual": "Casual handwriting",
    "Máquina de escribir": "Typewriter",
    "Monoespaciada técnica": "Technical monospaced",
    "Mono retro": "Retro mono",
    "Manuscrita estrecha": "Narrow handwriting",
    "Firma vintage": "Vintage signature",
    "Cursiva romántica": "Romantic cursive",
    "Script desenfadada": "Casual script",
    "Rotulador": "Marker",
  };

  let lang = "es";

  function normalize(value) {
    return String(value || "").trim().toLowerCase().startsWith("en") ? "en" : "es";
  }

  function tr(key, vars) {
    let text = key;
    if (lang === "en" && Object.prototype.hasOwnProperty.call(EN, key)) {
      text = EN[key];
    }
    if (vars) {
      text = text.replace(/\{(\w+)\}/g, (match, name) =>
        Object.prototype.hasOwnProperty.call(vars, name) ? String(vars[name]) : match
      );
    }
    return text;
  }

  function applyStatic(root = document) {
    if (!root || !root.querySelectorAll) return;
    root.querySelectorAll("[data-i18n]").forEach((element) => {
      element.textContent = tr(element.dataset.i18n);
    });
    root.querySelectorAll("[data-i18n-html]").forEach((element) => {
      element.innerHTML = tr(element.dataset.i18nHtml);
    });
    root.querySelectorAll("[data-i18n-placeholder]").forEach((element) => {
      element.setAttribute("placeholder", tr(element.dataset.i18nPlaceholder));
    });
    root.querySelectorAll("[data-i18n-title]").forEach((element) => {
      element.setAttribute("title", tr(element.dataset.i18nTitle));
    });
    root.querySelectorAll("[data-i18n-aria-label]").forEach((element) => {
      element.setAttribute("aria-label", tr(element.dataset.i18nAriaLabel));
    });
    if (root === document) {
      document.documentElement.lang = lang;
    }
  }

  function setLanguage(value) {
    const next = normalize(value);
    const changed = next !== lang;
    lang = next;
    applyStatic(document);
    return changed;
  }

  window.tr = tr;
  window.JWM_I18N = {
    get lang() {
      return lang;
    },
    normalize,
    setLanguage,
    applyStatic,
    translations: EN,
  };

  if (document.readyState === "loading") {
    document.addEventListener("DOMContentLoaded", () => applyStatic(document));
  } else {
    applyStatic(document);
  }
})();
