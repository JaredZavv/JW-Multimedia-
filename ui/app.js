/* JW Multimedia + — frontend controller.
 * Works inside Tauri (window.__TAURI__) and standalone in a browser with a
 * small mock backend, which is handy for UI work without the Rust shell. */

const TAURI = window.__TAURI__;
const IS_TAURI = Boolean(TAURI && TAURI.core && TAURI.core.invoke);
const invoke = IS_TAURI ? TAURI.core.invoke : mockInvoke;
const assetUrl = IS_TAURI ? TAURI.core.convertFileSrc : (p) => p;
const $ = (sel) => document.querySelector(sel);
const $$ = (sel) => Array.from(document.querySelectorAll(sel));
const esc = (s) => String(s ?? "").replace(/[&<>"']/g, (c) => ({ "&": "&amp;", "<": "&lt;", ">": "&gt;", '"': "&quot;", "'": "&#39;" }[c]));

let projectedVideoPath = null;
let isUserSeeking = false;
// Pending manual seek: while the output webview applies it, ignore stale
// time reports so the slider does not jump backwards.
let pendingSeekTime = null;
let seekLockUntil = 0;
let lastSeekAt = 0;
let lastLocalSeekAt = 0;
let currentUiScale = 100;
const I18N = window.JWM_I18N || null;
let currentUiLanguage = "es";

function normalizeUiLanguage(value) {
  if (I18N?.normalize) return I18N.normalize(value);
  return String(value || "").trim().toLowerCase().startsWith("en") ? "en" : "es";
}

function T(key, vars) {
  return window.tr ? window.tr(key, vars) : String(key ?? "").replace(/\{(\w+)\}/g, (m, name) =>
    vars && Object.prototype.hasOwnProperty.call(vars, name) ? String(vars[name]) : m
  );
}

function tplural(count, singular, pluralWord) {
  return plural(count, singular, pluralWord);
}

function displayGroup(group) {
  if (!group) return "";
  if (group === "Musica") return T("Música");
  return T(group);
}

function displayPartName(name) {
  if (!name) return "";
  return T(name);
}

function syncLanguageControls(value) {
  const next = normalizeUiLanguage(value);
  const quick = $("#ui-language-select");
  if (quick) quick.value = next;
  const settings = $("#cfg-idioma-interfaz");
  if (settings) settings.value = next;
}

function applyUiLanguage(value, rerender = false) {
  const next = normalizeUiLanguage(value);
  const changed = I18N?.setLanguage ? I18N.setLanguage(next) : false;
  currentUiLanguage = next;
  document.documentElement.lang = next;
  syncLanguageControls(next);
  const preview = $("#text-preview-frame");
  try {
    if (preview?.contentWindow) {
      preview.contentWindow.JWM_I18N?.setLanguage(next);
      preview.contentWindow.postMessage({ type: "language", lang: next }, "*");
    }
  } catch {
    /* preview iframe may not be ready yet */
  }
  if (rerender && changed) rerenderLocalizedUi();
  return next;
}

function rerenderLocalizedUi() {
  if (!state.config) return;
  if (state.cronoAssignments) {
    renderCronoSections();
    renderAssignments();
    if (state.crono) applyCrono(state.crono);
  }
  renderChips();
  renderGrid();
  updateLibrarySummary();
  renderSongs();
  renderMeetingSongs();
  renderWeekendSongs();
  refreshMeetingStatus();
  renderSelectionInfo();
  renderTextTemplates();
  if (bibleInfo) {
    renderBibleBooks();
    renderBibleChapters();
    if (bibleSection) renderBibleSection();
    else {
      $("#bible-kicker").textContent = T("Biblia");
      $("#bible-title").textContent = T("Sin capítulo");
    }
    const status = $("#bible-status");
    if (status && state.config?.biblia?.epubPath) {
      status.textContent = T("{books} libros · {documents} documentos", {
        books: bibleBooks.length,
        documents: bibleInfo.spineLen,
      });
    }
  } else {
    renderBibleBooks();
    const status = $("#bible-status");
    if (status) status.textContent = T("Formatos: EPUB 2 y EPUB 3.");
    const kicker = $("#bible-kicker");
    if (kicker) kicker.textContent = T("Biblia");
    const title = $("#bible-title");
    if (title) title.textContent = T("Sin capítulo");
  }
  updateBibleQueueCard();
  renderBibleSuggestions();
  renderUpdaterStatus();
  if (state.song) renderSongPreview(state.song);
  populateJwLanguageSelect($("#cfg-jwlang"), $("#cfg-jwlang")?.value || state.config.jwLanguage || "S");
  populateJwLanguageSelect($("#jw-lang"), $("#jw-lang")?.value || state.config.jwLanguage || "S");
  if (state.jwResult) {
    updateJwStatus();
    renderJw();
  } else {
    const resultTitle = $("#jw-result-title");
    if (resultTitle) resultTitle.textContent = T("Sin consulta");
    const status = $("#jw-status");
    if (status) status.textContent = "";
    const summary = $("#jw-summary");
    if (summary) summary.textContent = T("0 archivos");
  }
  applyMonitorLockUI();
  updateProjectButton();
  updateTextProjectButton();
  updateMuteButton();
  updatePlayStatus();
  const playButton = $("#btn-play");
  if (playButton) setPlayButtonState(playButton.textContent === "❚❚");
}

// Route a transport command to the output webview. `projectedVideoPath` is
// the source of truth, independent of window visibility events.
function pushVisorCommand(command) {
  if (!projectedVideoPath) return;
  if (!IS_TAURI) return;
  invoke("visor_command", { command }).catch(() => {});
}

// Throttle seeks while dragging: each seek flushes the decoder and briefly
// blanks the picture. Sending ~6/s keeps scrubbing responsive and the output
// smooth; the final position is always pushed on release.
function pushSeek(targetTime, force = false) {
  if (!projectedVideoPath || !isFinite(targetTime)) return;
  pendingSeekTime = targetTime;
  seekLockUntil = performance.now() + 1500;
  const now = performance.now();
  if (!force && now - lastSeekAt < 160) return;
  lastSeekAt = now;
  pushVisorCommand({ action: "seek", time: targetTime });
}

const state = {
  config: null,
  baseDir: "",
  profiles: [],
  library: { items: [], groups: {} },
  view: "multimedia",
  group: [0, 6].includes(new Date().getDay()) ? "Fin de semana" : "Entre semana",
  query: "",
  selected: null,
  song: null,
  songTitles: {},
  videoMeta: {},
  videoMetaAttempted: new Set(),
  localThumbs: {},
  thumbQueue: [],
  thumbPending: new Set(),
  thumbDone: new Set(),
  thumbProcessing: false,
  assignments: [],
  cronoSection: "entre-semana",
  cronoAssignments: {},
  crono: null,
  running: false,
  jwResult: null,
  jwSelected: new Set(),
  jwDownloading: false,
  cronoStale: true,
  meeting: null,
  weekend: null,
  projectedItem: null,
  projectedTemplateId: null,
  selectedTextId: null,
  outputMuted: false,
  yearText: null,
  bibleBook: null,
  bibleQueue: [],
  bibleQueueProjectedId: null,
  bibleLoading: false,
  bibleSuggestionSection: null,
  updater: { currentVersion: "0.1.1", latestVersion: "", available: false, checking: false, downloading: false, installing: false, progress: 0, commitChanged: false, error: "", latestCommit: "", currentCommit: "" },
  ambientPlaying: false,
  ambientLoading: false,
  ambientTrack: "",
  monitorCount: 0,
  meetingSyncing: false,
  lastAutoSyncAttempt: 0,
};

const DEFAULT_ASSIGNMENTS = [
  { name: "Palabras de introducción", seconds: 300, consejo: false },
  { name: "Discurso: Tesoros de la Biblia", seconds: 600, consejo: false },
  { name: "Busquemos perlas escondidas", seconds: 600, consejo: false },
  { name: "Lectura de la Biblia", seconds: 240, consejo: false },
  { name: "Presentaciones de este mes", seconds: 240, consejo: false },
  { name: "Estudio bíblico de congregación", seconds: 1800, consejo: false },
  { name: "Consejo del superintendente", seconds: 60, consejo: true },
  { name: "Palabras de conclusión", seconds: 180, consejo: false },
];

const WEEKEND_ASSIGNMENTS = [
  { name: "Palabras de introducción", seconds: 60, consejo: false },
  { name: "Discurso público", seconds: 1800, consejo: false },
  { name: "Estudio de La Atalaya", seconds: 3600, consejo: false },
  { name: "Palabras de conclusión", seconds: 180, consejo: false },
];

const CIRCUIT_ASSIGNMENTS = [
  { name: "Reunión con los ancianos", seconds: 3600, consejo: false },
  { name: "Discurso para la congregación", seconds: 1800, consejo: false },
  { name: "Estudio bíblico", seconds: 1800, consejo: false },
  { name: "Palabras de conclusión", seconds: 300, consejo: false },
];

const CRONO_SECTIONS = [
  { id: "entre-semana", label: "Entre semana", defaults: DEFAULT_ASSIGNMENTS },
  { id: "fin-semana", label: "Fin de semana", defaults: WEEKEND_ASSIGNMENTS },
  { id: "visita-circuito", label: "Visita de circuito", defaults: CIRCUIT_ASSIGNMENTS },
];

function defaultCronoAssignments() {
  const result = {};
  for (const section of CRONO_SECTIONS) {
    result[section.id] = section.defaults.map((item) => ({ ...item }));
  }
  return result;
}

function loadCronoAssignments() {
  const result = defaultCronoAssignments();
  try {
    const saved = JSON.parse(localStorage.getItem("jwm.crono.assignments") || "null");
    if (saved && typeof saved === "object") {
      for (const section of CRONO_SECTIONS) {
        if (Array.isArray(saved[section.id]) && saved[section.id].length) {
          result[section.id] = saved[section.id];
        }
      }
    }
  } catch {
    /* use defaults */
  }
  return result;
}

function persistCronoAssignments() {
  try {
    localStorage.setItem("jwm.crono.assignments", JSON.stringify(state.cronoAssignments));
  } catch {
    /* storage unavailable */
  }
}

/* ------------------------------------------------------------------ utils */
function toast(msg) {
  const el = $("#toast");
  el.textContent = msg;
  el.classList.add("show");
  clearTimeout(toast._t);
  toast._t = setTimeout(() => el.classList.remove("show"), 2200);
}

function normalizeUiScale(value) {
  const n = Number(value);
  if (!Number.isFinite(n)) return 100;
  return Math.min(150, Math.max(90, Math.round(n / 5) * 5));
}

function applyUiScale(value) {
  const pct = normalizeUiScale(value);
  currentUiScale = pct;
  document.documentElement.style.setProperty("--ui-scale", (pct / 100).toFixed(2));
  if (IS_TAURI) {
    invoke("set_ui_scale", { percent: pct }).catch(() => {});
  } else {
    document.body.style.zoom = String(pct / 100);
  }
  requestAnimationFrame(scalePreviewFrame);
  return pct;
}

function fmt(seconds) {
  const s = Math.max(0, Math.round(seconds));
  const h = Math.floor(s / 3600);
  const m = Math.floor((s % 3600) / 60);
  const sec = s % 60;
  return h > 0 ? `${h}:${String(m).padStart(2, "0")}:${String(sec).padStart(2, "0")}`
               : `${m}:${String(sec).padStart(2, "0")}`;
}

function plural(n, one, many) {
  return `${n} ${T(n === 1 ? one : many)}`;
}

function fmtBytes(n) {
  if (!n) return "0 B";
  const units = ["B", "KB", "MB", "GB"];
  let i = 0;
  while (n >= 1024 && i < units.length - 1) { n /= 1024; i++; }
  return `${n.toFixed(i === 0 ? 0 : 1)} ${units[i]}`;
}

function parseDuration(input) {
  const value = String(input || "").trim();
  if (value.includes(":")) {
    const parts = value.split(":").map((p) => Number(p) || 0);
    return parts.reduce((acc, part) => acc * 60 + part, 0);
  }
  return Math.max(0, Number(value) || 0);
}

function kindGlyph(kind) {
  return { video: "▶", audio: "♪", image: "▣", document: "▤", song: "♫" }[kind] || "◆";
}

function kindLabel(kind) {
  return T({ video: "Video", audio: "Audio", image: "Imagen", document: "Documento", song: "Canción" }[kind] || "Archivo");
}

function itemKindLabel(item) {
  if (!item) return T("Archivo");
  return isSongItem(item) ? T("Canción") : kindLabel(item.kind);
}

// Human-friendly fallback for raw illustration filenames such as
// "202026407_univ_cnt_1" so the library never leads with an opaque code.
function prettyStem(stem) {
  const raw = String(stem || "").trim();
  if (!raw) return "";
  const illustration = raw.match(/(?:^|[_-])cnt[_-]?(\d+)$/i);
  if (illustration) return T("Ilustración {number}", { number: Number(illustration[1]) });
  const cleaned = raw
    .replace(/^\d{6,}[_-]+/, "")
    .replace(/[_-]+/g, " ")
    .replace(/\s+/g, " ")
    .trim();
  if (!cleaned) return raw;
  return cleaned.charAt(0).toUpperCase() + cleaned.slice(1);
}

/* ---------------------------------------------------------------- tabs */
function setView(view) {
  const previous = state.view;
  state.view = view;
  $$("#rail .rail-item").forEach((b) => b.classList.toggle("active", b.dataset.view === view));
  $$("section.view").forEach((s) => s.classList.toggle("active", s.dataset.view === view));
  if (previous === "ajustes" && view !== "ajustes") {
    const saved = normalizeUiScale(state.config?.escalaInterfaz ?? 100);
    if (saved !== currentUiScale) applyUiScale(saved);
  }
  if (view === "ajustes") {
    loadMonitors().then(fillSettings);
  }
  if (view === "biblia") {
    renderBibleSuggestions();
    if (!bibleInfo && !state.bibleLoading) openBible().catch(() => {});
  }
  if (view === "texto") {
    requestAnimationFrame(scalePreviewFrame);
  }
}

$$("#rail .rail-item").forEach((btn) => {
  btn.addEventListener("click", () => setView(btn.dataset.view));
});

/* ---------------------------------------------------------------- boot */
async function getConfigReady() {
  let lastError = null;
  for (let attempt = 0; attempt < 40; attempt++) {
    try {
      return await invoke("get_config");
    } catch (err) {
      lastError = err;
      const message = String(err || "");
      if (!message.includes("state not managed")) throw err;
      await new Promise((resolve) => setTimeout(resolve, 100));
    }
  }
  throw lastError || new Error("No se pudo iniciar la aplicación");
}

async function boot() {
  state.config = await getConfigReady();
  applyUiLanguage(state.config?.idiomaInterfaz ?? "es");
  applyUiScale(state.config?.escalaInterfaz ?? 100);
  populateJwLanguageSelect($("#cfg-jwlang"), state.config?.jwLanguage);
  populateJwLanguageSelect($("#jw-lang"), state.config?.jwLanguage);
  state.baseDir = await invoke("get_base_dir");
  state.profiles = await invoke("load_profiles");
  state.bibleQueue = loadBibleQueue();
  state.cronoAssignments = loadCronoAssignments();
  state.cronoSection = "entre-semana";
  state.assignments = state.cronoAssignments[state.cronoSection];
  await loadMonitors();
  fillSettings();
  await initDownloads();
  ensureTextTemplates();
  renderTextTemplates();
  loadYearText(false).catch(() => {});
  loadSongCatalog().catch(() => {});
  setView("multimedia");
  await rescan();
  await loadMeetingManifest();
  autoSyncMeeting(true);
  renderCronoSections();
  renderAssignments();
  await refreshCrono();
  updateBibleQueueCard();
  updateMuteButton();
  updatePlayStatus();
  renderSelectionInfo();
  rerenderLocalizedUi();
  tickClock();
  setInterval(tickClock, 1000);
  setInterval(refreshMonitorCount, 5000);
  setInterval(() => autoSyncMeeting(), 60 * 1000);
  document.addEventListener("visibilitychange", () => {
    if (!document.hidden) autoSyncMeeting();
  });
  window.addEventListener("focus", () => autoSyncMeeting());
  setInterval(() => {
    if (!state.running) return;
    invoke("crono_snapshot")
      .then((snap) => applyCrono(snap))
      .catch(() => {});
  }, 1000);

  renderUpdaterStatus();
  invoke("updater_status").then(applyUpdaterStatus).catch(() => {});
  setTimeout(() => checkUpdater(false), 2500);
  setInterval(() => checkUpdater(false), 5 * 60 * 1000);
  openBible().catch(() => {});
  if (IS_TAURI) {
    TAURI.event.listen("updater-status", (event) => applyUpdaterStatus(event.payload));
    TAURI.event.listen("bible-download", (event) => {
      const status = $("#bible-status");
      if (!status) return;
      if (event.payload && !bibleInfo) status.textContent = T("Descargando la Biblia…");
    });
  }
  if (state.config?.multimediaAlwaysOn || state.config?.cronoAlwaysOn || state.config?.mostrarTextoSalida) {
    applyAlwaysOn().catch(() => {});
  }

  if (IS_TAURI) {
    TAURI.event.listen("crono-tick", (event) => onCronoTick(event.payload));
    TAURI.event.listen("visor-hidden", (event) => {
      if (event.payload === "visor") {
        projectedVideoPath = null;
        state.projectedItem = null;
        state.projectedTemplateId = null;
        state.outputMuted = false;
        const player = $("#player");
        player.pause();
        player.muted = false;
        setPlayButtonState(false);
        updateProjectButton();
        updateTextProjectButton();
        updateMuteButton();
        updatePlayStatus();
      }
    });
    TAURI.event.listen("visor-timeupdate", (event) => onVisorTimeUpdate(event.payload));
    TAURI.event.listen("visor-video-ended", () => onVisorVideoEnded());
    TAURI.event.listen("jw-download", (event) => onJwProgress(event.payload));
    TAURI.event.listen("video-fallback", () => {
      toast(T("No se pudo abrir el reproductor externo; usando la salida integrada."));
    });
    TAURI.event.listen("config-updated", (event) => {
      const cfg = event.payload;
      if (!cfg) return;
      if (typeof cfg.idiomaInterfaz === "string") {
        const nextLang = normalizeUiLanguage(cfg.idiomaInterfaz);
        if (state.config) state.config.idiomaInterfaz = nextLang;
        const languageSelect = $("#cfg-idioma-interfaz");
        if (languageSelect) languageSelect.value = nextLang;
        if (nextLang !== currentUiLanguage) applyUiLanguage(nextLang, true);
      }
      if (typeof cfg.escalaInterfaz === "number") {
        const pct = normalizeUiScale(cfg.escalaInterfaz);
        if (state.config) state.config.escalaInterfaz = pct;
        const scaleSlider = $("#cfg-escala-interfaz");
        if (scaleSlider) scaleSlider.value = String(pct);
        const scaleOutput = $("#ui-scale-value");
        if (scaleOutput) scaleOutput.textContent = `${pct} %`;
        if (pct !== currentUiScale) applyUiScale(pct);
      }
      const size = cfg.cuentaAtras?.cronoSize;
      if (typeof size !== "number") return;
      if (state.config) {
        state.config.cuentaAtras = {
          ...(state.config.cuentaAtras || {}),
          cronoSize: size,
        };
      }
      const slider = $("#cfg-crono-size");
      if (slider) slider.value = String(size);
      const label = $("#crono-size-value");
      if (label) label.textContent = `${size} px`;
    });
  }
}

function tickClock() {
  const now = new Date();
  $("#clock").textContent = now.toLocaleTimeString([], { hour: "2-digit", minute: "2-digit", hour12: false });
  const cronoClock = $("#crono-view-clock");
  if (cronoClock) {
    cronoClock.textContent = [now.getHours(), now.getMinutes(), now.getSeconds()]
      .map((value) => String(value).padStart(2, "0"))
      .join(":");
  }
}

/* ------------------------------------------------------------ library */
async function rescan(silent = false) {
  if (!silent) toast(T("Recargando biblioteca…"));
  state.library = await invoke("scan_library", { baseDir: state.baseDir });
  renderChips();
  renderGrid();
  renderSongs();
  updateLibrarySummary();
  loadVideoMetadata().catch(() => {});
}

function refreshContentLanguage(previousJwLanguage) {
  const nextJw = String(state.config?.jwLanguage || "S").toUpperCase();
  const previousJw = String(previousJwLanguage || "S").toUpperCase();
  if (nextJw === previousJw) return;
  populateJwLanguageSelect($("#cfg-jwlang"), nextJw);
  populateJwLanguageSelect($("#jw-lang"), nextJw);
  loadSongCatalog().catch(() => {});
  loadYearText(false).catch(() => {});
  syncMeeting(true).catch(() => {});
  openBible().catch(() => {});
}

function videoMeta(item) {
  return item && state.videoMeta ? state.videoMeta[item.path] || null : null;
}

function videoThumbnail(item) {
  if (!item || item.kind !== "video") return "";
  return videoMeta(item)?.thumbnail || state.localThumbs[item.path] || "";
}

function assetOrDataUrl(path) {
  if (!path) return "";
  return /^(data:|blob:|https?:)/i.test(String(path)) ? path : assetUrl(path);
}

async function loadVideoMetadata() {
  if (!IS_TAURI) return;
  const paths = [
    ...new Set(
      [...libraryItems(), ...songItems()]
        .filter((item) => item.kind === "video" && !videoMeta(item))
        .map((item) => item.path)
    ),
  ];
  if (!paths.length) return;
  let metas = {};
  try {
    metas = await invoke("video_metadata", { paths });
  } catch {
    metas = {};
  }
  if (!metas || typeof metas !== "object") metas = {};
  paths.forEach((path) => state.videoMetaAttempted.add(path));
  state.videoMeta = { ...state.videoMeta, ...metas };
  renderGrid();
  renderSongs();
  renderMeetingSongs();
  renderWeekendSongs();
  updatePlayerPoster(state.selected);
  if (state.selected) {
    renderSelectionInfo();
  }
}

// Fallback for machines without ffmpeg: extract a frame from the local video
// with a hidden <video> + <canvas>, so every video still gets a thumbnail.
function ensureVideoThumbnail(item) {
  if (item?.kind === "video" && !videoThumbnail(item) && state.videoMetaAttempted.has(item.path)) {
    queueLocalThumbnail(item);
  }
}

function queueLocalThumbnail(item) {
  if (!IS_TAURI) return;
  if (!item || item.kind !== "video" || !item.path) return;
  if (videoThumbnail(item)) return;
  if (state.thumbPending.has(item.path) || state.thumbDone.has(item.path)) return;
  state.thumbPending.add(item.path);
  state.thumbQueue.push(item.path);
  processThumbQueue();
}

async function processThumbQueue() {
  if (state.thumbProcessing) return;
  state.thumbProcessing = true;
  try {
    while (state.thumbQueue.length) {
      const path = state.thumbQueue.shift();
      let data = null;
      try {
        data = await extractLocalVideoThumbnail(path);
      } catch {
        data = null;
      }
      state.thumbPending.delete(path);
      state.thumbDone.add(path);
      if (data) {
        state.localThumbs[path] = data;
        if (state.view === "multimedia") renderGrid();
        renderSongs();
        renderMeetingSongs();
        renderWeekendSongs();
        if (state.selected?.path === path) updatePlayerPoster(state.selected);
      }
    }
  } finally {
    state.thumbProcessing = false;
  }
}

function extractLocalVideoThumbnail(path) {
  return new Promise((resolve) => {
    const video = document.createElement("video");
    video.preload = "auto";
    video.muted = true;
    video.playsInline = true;
    video.style.cssText =
      "position:fixed;left:-9999px;top:-9999px;width:2px;height:2px;opacity:0;pointer-events:none";
    let settled = false;
    const finish = (value) => {
      if (settled) return;
      settled = true;
      clearTimeout(timer);
      video.removeEventListener("loadeddata", onReady);
      video.removeEventListener("seeked", onSeeked);
      video.removeEventListener("error", onError);
      try {
        video.pause();
        video.removeAttribute("src");
        video.load();
      } catch {
        /* ignore */
      }
      video.remove();
      resolve(value);
    };
    const onError = () => finish(null);
    const capture = () => {
      try {
        const width = video.videoWidth;
        const height = video.videoHeight;
        if (!width || !height) return finish(null);
        const canvas = document.createElement("canvas");
        const targetWidth = 480;
        const targetHeight = Math.max(1, Math.round((targetWidth * height) / width));
        canvas.width = targetWidth;
        canvas.height = targetHeight;
        const ctx = canvas.getContext("2d");
        if (!ctx) return finish(null);
        ctx.drawImage(video, 0, 0, targetWidth, targetHeight);
        finish(canvas.toDataURL("image/jpeg", 0.78));
      } catch {
        finish(null);
      }
    };
    const onSeeked = () => capture();
    const onReady = () => {
      let target = 0;
      if (Number.isFinite(video.duration) && video.duration > 0) {
        target = video.duration <= 1
          ? video.duration / 2
          : Math.min(Math.max(video.duration * 0.1, 0.5), video.duration - 0.5);
      }
      try {
        video.currentTime = target;
        if (target <= 0.01 && video.readyState >= 2) capture();
      } catch {
        capture();
      }
    };
    const timer = setTimeout(() => finish(null), 12000);
    video.addEventListener("loadeddata", onReady, { once: true });
    video.addEventListener("seeked", onSeeked, { once: true });
    video.addEventListener("error", onError, { once: true });
    document.body.appendChild(video);
    video.src = assetUrl(path);
    video.load();
  });
}

function isSjjmSongPath(path) {
  const name = String(path || "").split(/[\\/]+/).pop() || "";
  return /^sjjm[_-]/i.test(name);
}

function isSjjmSongItem(item) {
  if (!item) return false;
  return isSjjmSongPath(item.path || item.name);
}

function isSjjmSongEntry(entry) {
  if (!entry || entry.kind !== "song" || pathIsImported(entry.path)) return false;
  if (entry.path && !isSjjmSongPath(entry.path)) return false;
  return !entry.publication || entry.publication.toLowerCase() === "sjjm";
}

function manifestSongPathSet(manifest) {
  return new Set(
    (manifest?.items || [])
      .filter((item) => isSjjmSongEntry(item) && item.path)
      .map((item) => item.path)
  );
}

function manifestPathSet(manifest) {
  return new Set(
    (manifest?.items || [])
      .filter((item) => item.path)
      .map((item) => item.path)
  );
}

function manifestItemForPath(path) {
  if (!path) return null;
  return (
    (state.meeting?.items || []).find((item) => item.path === path) ||
    (state.weekend?.items || []).find((item) => item.path === path) ||
    null
  );
}

function pathIsImported(path) {
  return String(path || "")
    .split(/[\\/]+/)
    .some((part) => part.toLowerCase() === "importados");
}

function isImportedLibraryItem(item) {
  if (!item || !pathIsImported(item.path)) return false;
  return Boolean(manifestItemForPath(item.path));
}

function isStudyImageItem(item) {
  if (!item || item.kind !== "image" || pathIsImported(item.path)) return false;
  const entry = manifestItemForPath(item.path);
  return Boolean(entry && entry.kind === "image" && entry.publication);
}

function libraryItems() {
  // Only the current weeks' meeting images/videos and songs are listed in the
  // library; older weeks stay on disk but are hidden.
  const midSongs = manifestSongPathSet(state.meeting);
  const weekendSongs = manifestSongPathSet(state.weekend);
  const midPaths = manifestPathSet(state.meeting);
  const weekendPaths = manifestPathSet(state.weekend);
  return state.library.items.filter((item) => {
    if (item.group === "Entre semana") return midPaths.has(item.path);
    if (item.group === "Fin de semana") return weekendPaths.has(item.path);
    if (item.group === "Canciones") {
      return midPaths.has(item.path) || weekendPaths.has(item.path);
    }
    return true;
  });
}

function updateLibrarySummary() {
  const el = $("#library-summary");
  if (!el) return;
  const items = sectionItems(state.group);
  el.textContent = items.length
    ? tplural(items.length, "elemento", "elementos")
    : T("Sin archivos");
}

function manifestOrderIndex(manifest, path) {
  const index = (manifest?.items || []).findIndex((item) => item.path === path);
  return index < 0 ? Number.MAX_SAFE_INTEGER : index;
}

function sectionItems(group) {
  const midPaths = manifestPathSet(state.meeting);
  const weekendPaths = manifestPathSet(state.weekend);
  const manifest = group === "Fin de semana" ? state.weekend : state.meeting;
  const items = libraryItems().filter((item) => {
    if (group === "Entre semana") {
      return item.group === "Entre semana" ||
        (item.group === "Canciones" && midPaths.has(item.path));
    }
    if (group === "Fin de semana") {
      return item.group === "Fin de semana" ||
        (item.group === "Canciones" && weekendPaths.has(item.path));
    }
    return false;
  });
  // The manifest is stored in activity-guide order; library scans are
  // alphabetical, so restore the guide sequence here.
  items.sort((a, b) => {
    const delta =
      manifestOrderIndex(manifest, a.path) - manifestOrderIndex(manifest, b.path);
    return delta || a.name.localeCompare(b.name);
  });
  return items;
}

function renderChips() {
  const groups = ["Entre semana", "Fin de semana"];
  if (!groups.includes(state.group)) state.group = groups[0];
  const chips = groups.map((group) => {
    const count = sectionItems(group).length;
    const active = state.group === group ? "active" : "";
    return `<button class="chip ${active}" role="tab" aria-selected="${active ? "true" : "false"}" data-group="${group}"><span>${esc(displayGroup(group))}</span><span class="chip-count">${count}</span></button>`;
  });
  $("#group-chips").innerHTML = chips.join("");
  $$("#group-chips .chip").forEach((chip) => {
    chip.onclick = () => {
      state.group = chip.dataset.group;
      state.bibleSuggestionSection = state.group === "Fin de semana" ? "fin-semana" : "entre-semana";
      renderChips();
      renderGrid();
      updateLibrarySummary();
      renderBibleSuggestions();
    };
  });
}

function visibleItems() {
  const q = state.query.trim().toLowerCase();
  const items = sectionItems(state.group);
  if (!q) return items;
  return items.filter((item) => {
    return item.name.toLowerCase().includes(q) ||
      item.stem.toLowerCase().includes(q) ||
      libraryDisplayTitle(item).toLowerCase().includes(q);
  });
}

function manifestEntry(item) {
  return manifestItemForPath(item?.path);
}

// In the midweek meeting, original song videos (osg) are played during an
// activity-guide part, so they belong to the guide media group.
function isGuideVideoItem(item) {
  if (!item) return false;
  const entry = manifestEntry(item);
  if (!entry) return item.kind === "video";
  if (entry.kind === "video") return true;
  // Original song videos (osg) are played during an activity-guide part, but
  // they are not songbook songs (sjjm).
  return entry.kind === "song" && !isSjjmSongEntry(entry) && item.kind === "video";
}

function isGuideSongItem(item) {
  if (!item) return false;
  const entry = manifestEntry(item);
  if (!entry) return isSongItem(item) && isSjjmSongItem(item);
  return isSjjmSongEntry(entry);
}

// Inside each top-level week section, cards are grouped under a titled rule:
// songs, activity-guide media (images and videos), Bible-study publication
// images and imported files, all keeping the guide's internal order.
function topicGroups(group, items) {
  const order = [];
  const buckets = new Map();
  const add = (key, item) => {
    if (!buckets.has(key)) {
      buckets.set(key, []);
      order.push(key);
    }
    buckets.get(key).push(item);
  };
  for (const item of items) {
    const entry = manifestEntry(item);
    if (isImportedLibraryItem(item)) {
      add("Importados", item);
    } else if (group === "Entre semana") {
      if (isStudyImageItem(item)) add("Estudio bíblico", item);
      else if (isGuideSongItem(item)) add("Canciones", item);
      else if (isGuideVideoItem(item) || item.kind === "image") add("Guía de actividades", item);
      else add("Multimedia", item);
    } else if (item.kind === "image") {
      add("Estudio de La Atalaya", item);
    } else if (isSjjmSongItem(item) || isSjjmSongEntry(entry)) {
      add("Canciones", item);
    } else {
      add("Multimedia", item);
    }
  }
  const rank = group === "Entre semana"
    ? ["Canciones", "Guía de actividades", "Estudio bíblico", "Multimedia", "Importados"]
    : ["Canciones", "Estudio de La Atalaya", "Multimedia", "Importados"];
  order.sort((a, b) => {
    const ra = rank.indexOf(a);
    const rb = rank.indexOf(b);
    return (ra < 0 ? rank.length : ra) - (rb < 0 ? rank.length : rb);
  });
  return order.map((key) => ({ title: T(key), items: buckets.get(key) }));
}

function renderGrid() {
  const items = visibleItems();
  const groups = topicGroups(state.group, items);
  const grid = $("#media-grid");
  $("#media-empty").hidden = items.length > 0;
  grid.innerHTML = groups.map((group) => {
    const heading = `<div class="media-group-head"><span>${esc(group.title)}</span><span class="media-group-count">${group.items.length}</span></div>`;
    const cards = group.items.map((item) => {
      const selected = state.selected && state.selected.path === item.path ? "selected" : "";
      const meta = videoMeta(item);
      const videoThumb = videoThumbnail(item);
      if (item.kind === "video" && !videoThumb) ensureVideoThumbnail(item);
      const img = item.kind === "image"
        ? `<img loading="lazy" src="${esc(assetUrl(item.path))}" alt="" onerror="this.remove()">`
        : videoThumb
        ? `<img loading="lazy" src="${esc(assetOrDataUrl(videoThumb))}" alt="" onerror="this.remove()">`
        : "";
      const glyph = item.kind === "video" && videoThumb
        ? `<span class="play-badge" aria-hidden="true">▶</span>`
        : `<span class="glyph" aria-hidden="true">${kindGlyph(item.kind)}</span>`;
      const title = libraryDisplayTitle(item);
      const kindText = itemKindLabel(item);
      const detail = (item.kind === "video" || isSongItem(item)) && meta?.duration
        ? fmt(meta.duration)
        : fmtBytes(item.size);
      return `
        <article class="card-media ${item.kind === "video" ? "video-card" : ""} ${selected}" data-path="${esc(item.path)}" tabindex="0" role="button" aria-pressed="${selected ? "true" : "false"}" aria-label="${esc(title)}">
          <div class="thumb">${glyph}${img}</div>
          <div class="card-body">
            <div class="card-title" title="${esc(title)}">${esc(title)}</div>
            <div class="card-meta"><span>${esc(kindText)}</span><span>${esc(detail)}</span></div>
          </div>
        </article>`;
    }).join("");
    return heading + cards;
  }).join("");
  $$("#media-grid .card-media").forEach((card) => {
    const item = state.library.items.find((i) => i.path === card.dataset.path);
    card.onclick = () => selectItem(item);
    card.onkeydown = (event) => {
      if (event.key === "Enter" || event.key === " ") {
        event.preventDefault();
        selectItem(item);
      }
    };
  });
}

function isSongItem(item) {
  // Songs come as audio (mp3/m4a) or, from jw.org, as video clips (mp4) and
  // lyric sheets (txt). All of them belong in the Canciones view.
  return item && (item.group === "Canciones" || item.group === "Musica") &&
    (item.kind === "audio" || item.kind === "video" || item.extension === "txt");
}

// jw.org song files look like `sjjm_S_164_r720P.mp4`: language S/E and track
// number. The visible title comes from the song catalog (jw.org metadata),
// never from the file code.
function songTrackNumber(item) {
  const jw = item.name.match(/_(\d{1,4})_/);
  if (jw) return String(Number(jw[1]));
  const leading = item.stem.match(/^\s*(\d{1,3})\b/);
  return leading ? String(Number(leading[1])) : null;
}

function songCatalogTrack(item) {
  // The catalog maps the recorded songbook (sjjm/sjj) numbers. Other
  // publications (like osg original songs) use their own titles.
  if (!/^(sjjm|sjj)[_-]/i.test(item.name)) return null;
  const jw = item.name.match(/_(\d{1,4})_/);
  return jw ? String(Number(jw[1])) : null;
}

function songLanguageCode(item) {
  const match = item.name.match(/_([A-Za-z]{1,2})_\d{1,4}_/);
  return match ? match[1].toUpperCase() : null;
}

function songResolution(item) {
  const match = item.name.match(/_r(\d{3,4})P/i);
  return match ? `${Number(match[1])}p` : "";
}

function meetingItemTitle(path) {
  const entry = [...(state.meeting?.items || []), ...(state.weekend?.items || [])].find(
    (item) => item.path === path
  );
  return entry?.title || null;
}

function isOpaqueMediaTitle(raw) {
  const value = String(raw || "").trim();
  if (!value) return true;
  // jw.org media codes such as sjjm_S_128_r720P or jwb_S_202005_03.
  return /^[a-z0-9]+_[a-z]{1,4}_\d+(?:_\d+)?(?:_r\d{3,4}p)?(?:\.[a-z0-9]{2,5})?$/i.test(value);
}

function usableMediaTitle(raw, item) {
  const value = String(raw || "").trim();
  if (!value) return "";
  if (item && (value === item.stem || value === item.name)) return "";
  if (isOpaqueMediaTitle(value)) return "";
  return value;
}

function libraryDisplayTitle(item) {
  if (!item) return "";
  if (isSongItem(item)) return songDisplayTitle(item);
  const metaTitle = String(videoMeta(item)?.title || "").trim();
  if (metaTitle && !isOpaqueMediaTitle(metaTitle)) return metaTitle;
  const fromMeeting = meetingItemTitle(item.path);
  if (item.kind === "image") {
    // Meeting manifests often repeat the file code as title; prefer a
    // readable illustration label unless a real descriptive title exists.
    const raw = String(fromMeeting || "").trim();
    const looksLikeFilename = !raw ||
      raw === item.stem ||
      raw === item.name ||
      /\.(jpe?g|png|webp|gif|bmp)$/i.test(raw) ||
      /(?:^|[_-])cnt[_-]?\d+$/i.test(raw);
    if (!looksLikeFilename) return raw;
    return prettyStem(item.stem);
  }
  const meetingTitle = usableMediaTitle(fromMeeting, item);
  if (meetingTitle) return meetingTitle;
  return prettyStem(item.stem) || item.stem;
}

function meetingSongTitle(path) {
  const entry = [...(state.meeting?.items || []), ...(state.weekend?.items || [])].find(
    (item) => item.kind === "song" && item.path === path
  );
  return entry?.title || null;
}

function songCatalogTitle(track) {
  if (!track) return "";
  if (state.songTitles && state.songTitles[track]) return state.songTitles[track];
  return `${T("Canción")} ${track}`;
}

function songDisplayTitle(item) {
  if (!item) return "";
  const fromMeeting = usableMediaTitle(meetingSongTitle(item.path), item);
  if (fromMeeting) return fromMeeting;
  const track = songCatalogTrack(item);
  if (track) return songCatalogTitle(track);
  const metaTitle = String(videoMeta(item)?.title || "").trim();
  if (metaTitle && !isOpaqueMediaTitle(metaTitle)) return metaTitle;
  return prettyStem(item.stem) || item.stem;
}

function renderSelectionInfo() {
  const item = state.selected;
  const isSong = isSongItem(item);
  const title = item ? libraryDisplayTitle(item) : T("Nada seleccionado");
  $("#selection-title").textContent = title;
  $("#selection-meta").textContent = item
    ? `${itemKindLabel(item)}${item.group ? " · " + displayGroup(item.group) : ""}${fmtBytes(item.size) ? " · " + fmtBytes(item.size) : ""}`
    : T("Elige un elemento de la biblioteca.");
  $("#now-title").textContent = title;
  $("#now-sub").textContent = item
    ? (isSong
        ? [displayGroup(item.group), songResolution(item) || item.extension].filter(Boolean).join(" · ")
        : `${itemKindLabel(item)} · ${fmtBytes(item.size)}`)
    : T("Selecciona un archivo");
  $("#now-cover").textContent = item ? kindGlyph(item.kind) : "♪";
}

async function selectItem(item) {
  state.selected = item;
  syncBibleSectionForItem(item);
  renderGrid();
  renderSongs();
  const isSong = isSongItem(item);
  renderSelectionInfo();

  if (item && (item.kind === "video" || item.kind === "audio")) {
    loadPlayer(item);
  }
  if (isSongItem(item)) {
    await loadSong(item);
    showStagePreview(item);
  } else if (item && item.path) {
    showStagePreview(item);
  }
  updateProjectButton();
}

function isSelectedProjected() {
  return Boolean(
    state.projectedItem &&
    state.selected &&
    state.projectedItem.path === state.selected.path
  );
}

function setPlayButtonState(playing) {
  const button = $("#btn-play");
  if (!button) return;
  button.textContent = playing ? "❚❚" : "▶";
  button.title = T(playing ? "Pausar" : "Reproducir");
}

function updateProjectButton() {
  const button = $("#selection-project");
  if (!button) return;
  const active = isSelectedProjected();
  button.textContent = active ? T("Dejar de proyectar") : T("Proyectar selección");
  button.classList.toggle("primary", !active);
  button.classList.toggle("ghost", active);
}

async function stopProjection() {
  state.projectedItem = null;
  state.projectedTemplateId = null;
  projectedVideoPath = null;
  state.outputMuted = false;
  clearBibleQueueProjection();
  const player = $("#player");
  if (player) {
    player.pause();
    player.muted = false;
    setPlayButtonState(false);
  }
  updateMuteButton();
  updatePlayStatus();
  try {
    await showIdleScreen();
  } catch (err) {
    toast(String(err));
  }
  updateProjectButton();
  updateTextProjectButton();
}

function ambientMusicActive() {
  const media = $("#ambient-audio");
  return Boolean(
    state.ambientPlaying ||
    state.ambientLoading ||
    (media && media.src && !media.paused && !media.ended)
  );
}

function blockProjectionForAmbient() {
  if (!ambientMusicActive()) return false;
  toast(T("Apaga la música ambiente antes de proyectar"));
  return true;
}

function hasActiveProjection() {
  return Boolean(
    state.projectedItem ||
    state.projectedTemplateId ||
    state.bibleQueueProjectedId ||
    projectedVideoPath
  );
}

function hasProjectedVisual() {
  if (projectedVideoPath) return true;
  const item = state.projectedItem;
  return Boolean(item && (item.kind === "video" || item.kind === "image"));
}

async function projectItem(item) {
  if (!item) return toast(T("Selecciona algo primero"));
  if (blockProjectionForAmbient()) return;
  syncBibleSectionForItem(item);
  let payload;
  if (isSongItem(item) && item.extension === "txt") {
    projectedVideoPath = null;
    $("#player").pause();
    setPlayButtonState(false);
    const song = state.song && state.song.path === item.path ? state.song : await invoke("read_song", { path: item.path });
    payload = {
      kind: "song",
      title: [song.number, song.title].filter(Boolean).join(" · "),
      body: song.body,
      accent: state.config?.colorFuente2 || "#FFD166",
    };
  } else if (item.kind === "image") {
    projectedVideoPath = null;
    $("#player").pause();
    setPlayButtonState(false);
    payload = { kind: "image", path: item.path, title: item.stem };
  } else if (item.kind === "video") {
    projectedVideoPath = item.path;
    const player = $("#player");
    if (player.dataset.path !== item.path) {
      player.dataset.path = item.path;
      player.src = assetUrl(item.path);
      player.load();
    }
    showStagePreview(item);
    // Keep local preview muted to eliminate audio echo / device contention
    state.outputMuted = false;
    player.muted = true;
    updateMuteButton();
    player.currentTime = 0;
    player.play().catch(() => {});
    setPlayButtonState(true);

    let poster = null;
    try {
      poster = await invoke("video_poster", { path: item.path });
    } catch {
      /* ffmpeg may be unavailable; the countdown uses a neutral background */
    }
    const currentVolume = Number($("#volume")?.value ?? 80) / 100;
    payload = { kind: "video", path: item.path, title: libraryDisplayTitle(item), poster, volume: currentVolume };
  } else {
    projectedVideoPath = null;
    $("#player").pause();
    setPlayButtonState(false);
    payload = { kind: "text", title: item.stem, body: item.path };
  }
  await invoke("visor_show", { payload });
  state.projectedItem = item;
  state.projectedTemplateId = null;
  clearBibleQueueProjection();
  updateProjectButton();
  updateTextProjectButton();
  toast(T("Proyectado en la salida"));
}

/* ------------------------------------------------------------- songs */
function songItems() {
  const lang = String(state.config?.jwLanguage || "S").toUpperCase();
  return state.library.items.filter((item) => {
    if (!isSongItem(item)) return false;
    // The Canciones view is only for the current songbook (sjjm). Imported
    // files and other recordings (osg, etc.) must not appear here.
    if (!isSjjmSongItem(item)) return false;
    // Hide songs in other languages: with the app in Spanish, the English
    // track (sjjm_E_...) must not appear, and vice versa.
    const code = songLanguageCode(item);
    if (code && code !== lang) return false;
    return true;
  });
}

function renderSongs() {
  const q = $("#song-search")?.value.trim().toLowerCase() || "";
  const items = songItems().filter((i) => {
    if (!q) return true;
    return songDisplayTitle(i).toLowerCase().includes(q) || i.name.toLowerCase().includes(q);
  });
  const list = $("#song-list");
  list.innerHTML = items.length
    ? items.map((item) => {
        const selected = state.selected && state.selected.path === item.path ? "selected" : "";
        const num = songTrackNumber(item) || "♪";
        const title = songDisplayTitle(item);
        const sub = [displayGroup(item.group), songResolution(item) || item.extension].filter(Boolean).join(" · ");
        const thumb = videoThumbnail(item);
        ensureVideoThumbnail(item);
        const thumbInner = thumb
          ? `<img loading="lazy" src="${esc(assetOrDataUrl(thumb))}" alt="" onerror="this.remove()">`
          : `<span class="glyph" aria-hidden="true">${item.kind === "video" ? "▶" : item.kind === "audio" ? "♪" : "♫"}</span>`;
        return `<div class="song-row ${selected}" data-path="${esc(item.path)}">
          <div class="song-thumb" aria-hidden="true">${thumbInner}</div>
          <div class="song-num">${esc(num)}</div>
          <div style="min-width:0">
            <div class="song-name">${esc(title)}</div>
            <div class="song-sub">${esc(sub)}</div>
          </div>
        </div>`;
      }).join("")
    : `<div class="empty"><h3>${esc(T("Sin canciones"))}</h3><p>${esc(T("Apunta la carpeta de canciones en Ajustes."))}</p></div>`;
  $$("#song-list .song-row").forEach((row) => {
    const item = state.library.items.find((i) => i.path === row.dataset.path);
    row.onclick = () => selectItem(item);
  });
}

async function loadSongCatalog() {
  const language = String(state.config?.jwLanguage || "S").toUpperCase();
  try {
    state.songTitles = await invoke("song_catalog", { language });
  } catch {
    state.songTitles = {};
  }
  renderSongs();
}

/* ---------------------------------------------------------- meeting sync */
function meetingUpdatedLabel(seconds) {
  if (!seconds) return T("Nunca");
  const date = new Date(Number(seconds) * 1000);
  return date.toLocaleString(currentUiLanguage === "en" ? "en" : "es", { dateStyle: "short", timeStyle: "short" });
}

function manifestCounts(manifest) {
  const counts = { image: 0, video: 0, song: 0 };
  (manifest?.items || []).forEach((item) => {
    if (counts[item.kind] !== undefined) counts[item.kind] += 1;
  });
  return counts;
}

function refreshMeetingStatus() {
  const el = $("#reunion-status");
  if (!el) return;
  const parts = [];
  if (state.meeting) {
    const counts = manifestCounts(state.meeting);
    parts.push(T("Entre semana: {image} img, {videos} videos, {songs} canciones ({updated})", {
      image: counts.image,
      videos: counts.video,
      songs: counts.song,
      updated: meetingUpdatedLabel(state.meeting.updated),
    }));
  }
  if (state.weekend) {
    const counts = manifestCounts(state.weekend);
    parts.push(T("Fin de semana: {image} img, {songs} canciones ({updated})", {
      image: counts.image,
      songs: counts.song,
      updated: meetingUpdatedLabel(state.weekend.updated),
    }));
  }
  el.textContent = parts.length ? parts.join(" · ") : T("Sin actualizar");
}

function renderManifestSongs(manifest, ui, groupLabel, titleText) {
  const panel = $(ui.panel);
  const list = $(ui.list);
  const note = $(ui.note);
  if (!panel || !list) return;
  if (!manifest) {
    panel.hidden = true;
    return;
  }
  const songs = (manifest.items || []).filter(isSjjmSongEntry);
  if (!songs.length) {
    panel.hidden = true;
    return;
  }
  panel.hidden = false;
  $(ui.title).textContent = titleText;
  $(ui.issue).textContent = manifest.week || manifest.issue;
  list.innerHTML = songs.map((song) => {
    const item = state.library.items.find((entry) => entry.path === song.path);
    const title = item ? libraryDisplayTitle(item) : (usableMediaTitle(song.title, null) || T("Canción"));
    const status = song.downloaded === false
      ? T(" · pendiente")
      : (song.reused ? T(" · ya descargada") : "");
    const thumb = item ? videoThumbnail(item) : "";
    ensureVideoThumbnail(item);
    const thumbInner = thumb
      ? `<img loading="lazy" src="${esc(assetOrDataUrl(thumb))}" alt="" onerror="this.remove()">`
      : `<span class="glyph" aria-hidden="true">${item?.kind === "video" || song.downloaded === false ? "▶" : "♫"}</span>`;
    return `<div class="song-row" data-path="${esc(song.path || "")}">
      <div class="song-thumb" aria-hidden="true">${thumbInner}</div>
      <div class="song-num">${esc(song.track ?? "♪")}</div>
      <div style="min-width:0">
        <div class="song-name">${esc(title)}</div>
        <div class="song-sub">${esc(groupLabel)}${esc(status)}</div>
      </div>
    </div>`;
  }).join("");
  $$(`${ui.list} .song-row`).forEach((row) => {
    const item = state.library.items.find((entry) => entry.path === row.dataset.path);
    if (!item) {
      row.style.opacity = ".55";
      return;
    }
    row.onclick = () => selectItem(item);
  });
  if (note) {
    const missing = songs.filter((song) => song.downloaded === false).length;
    note.textContent = missing
      ? T("{count} canción(es) todavía no están descargadas. Pulsa «Actualizar reunión ahora» en Ajustes.", { count: missing })
      : T("Canciones que se usarán en esta reunión. Se reutilizan las que ya tienes descargadas.");
  }
}

function renderMeetingSongs(manifest = state.meeting) {
  renderManifestSongs(
    manifest,
    {
      panel: "#meeting-panel",
      list: "#meeting-songs",
      note: "#meeting-note",
      title: "#meeting-title",
      issue: "#meeting-issue",
    },
    T("Entre semana"),
    T("Reunión de esta semana")
  );
}

function renderWeekendSongs(manifest = state.weekend) {
  renderManifestSongs(
    manifest,
    {
      panel: "#weekend-panel",
      list: "#weekend-songs",
      note: "#weekend-note",
      title: "#weekend-title",
      issue: "#weekend-issue",
    },
    T("Fin de semana"),
    T("Reunión de fin de semana")
  );
}

async function loadMeetingManifest() {
  const results = await Promise.allSettled([
    invoke("meeting_manifest"),
    invoke("weekend_manifest"),
  ]);
  if (results[0].status === "fulfilled") state.meeting = results[0].value;
  if (results[1].status === "fulfilled") state.weekend = results[1].value;
  applyWeeklyCronoAssignments();
  renderMeetingSongs();
  renderWeekendSongs();
  renderSongs();
  renderChips();
  renderGrid();
  updateLibrarySummary();
  refreshMeetingStatus();
  renderBibleSuggestions();
  loadVideoMetadata().catch(() => {});
}

async function syncMeeting(silent = false) {
  if (state.meetingSyncing) return;
  state.meetingSyncing = true;
  if (!silent) toast(T("Actualizando reuniones…"));
  try {
    const results = await Promise.allSettled([
      invoke("meeting_sync"),
      invoke("weekend_sync"),
    ]);
    let midweek = state.meeting;
    let weekend = state.weekend;
    if (results[0].status === "fulfilled" && results[0].value) {
      midweek = results[0].value;
      state.meeting = midweek;
      if (state.config) state.config.ultimaActualizacionReunion = midweek.updated;
    }
    if (results[1].status === "fulfilled" && results[1].value) {
      weekend = results[1].value;
      state.weekend = weekend;
    }
    await rescan(silent);
    applyWeeklyCronoAssignments();
    renderMeetingSongs();
    renderWeekendSongs();
    refreshMeetingStatus();
    renderBibleSuggestions();
    if (!silent) {
      const errors = results
        .filter((result) => result.status === "rejected")
        .map((result) => String(result.reason));
      if (errors.length) {
        toast(errors[0]);
      } else {
        const midCounts = manifestCounts(midweek);
        const weekendCounts = manifestCounts(weekend);
        toast(T("Entre semana: {image} img, {songs} canciones · Fin de semana: {weekendImage} img, {weekendSongs} canciones", {
          image: midCounts.image,
          songs: midCounts.song,
          weekendImage: weekendCounts.image,
          weekendSongs: weekendCounts.song,
        }));
      }
    }
  } catch (err) {
    if (!silent) toast(String(err));
  } finally {
    state.meetingSyncing = false;
  }
}

function localIsoDate(date = new Date()) {
  const y = date.getFullYear();
  const m = String(date.getMonth() + 1).padStart(2, "0");
  const d = String(date.getDate()).padStart(2, "0");
  return `${y}-${m}-${d}`;
}

function manifestCoversDate(manifest, isoDate) {
  const start = String(manifest?.weekStart || "").trim();
  const end = String(manifest?.weekEnd || "").trim();
  if (!/^\d{4}-\d{2}-\d{2}$/.test(start) || !/^\d{4}-\d{2}-\d{2}$/.test(end)) {
    return false;
  }
  return isoDate >= start && isoDate <= end;
}

// Refresh when the current calendar week is not covered by either manifest,
// not on a rolling 7-day timer (which misses the Monday week change).
function meetingManifestOutdated(now = new Date()) {
  const today = localIsoDate(now);
  return (
    !manifestCoversDate(state.meeting, today) ||
    !manifestCoversDate(state.weekend, today) ||
    state.meeting?.scriptureVersion !== 1 ||
    state.weekend?.scriptureVersion !== 1
  );
}

function autoSyncMeeting(force = false) {
  const cfg = state.config;
  if (!cfg?.actualizacionSemanal) return;
  if (!meetingManifestOutdated()) return;
  const now = Date.now();
  // Avoid hammering jw.org if a silent refresh fails while offline.
  if (!force && now - Number(state.lastAutoSyncAttempt || 0) < 10 * 60 * 1000) return;
  state.lastAutoSyncAttempt = now;
  syncMeeting(true).catch(() => {});
}

async function loadSong(item) {
  if (item.extension !== "txt") return;
  try {
    state.song = await invoke("read_song", { path: item.path });
    renderSongPreview(state.song);
  } catch (err) {
    toast(String(err));
  }
}

function renderSongPreview(song) {
  $("#song-preview").innerHTML = `
    <div class="lyric-sheet">
      ${song.number ? `<div class="number">${esc(T("Canción {number}", { number: song.number }))}</div>` : ""}
      <h3>${esc(song.title)}</h3>
      <pre>${esc(song.body)}</pre>
    </div>`;
}

/* ------------------------------------------------------------- player */
function loadPlayer(item) {
  const player = $("#player");
  if (player.dataset.path === item.path) return;
  player.dataset.path = item.path;
  player.src = assetUrl(item.path);
  updatePlayerPoster(item);
  player.load();
  $("#time-total").textContent = "0:00";
  $("#time-current").textContent = "0:00";
}

function updatePlayerPoster(item) {
  const player = $("#player");
  if (!player || !item || item.kind !== "video") return;
  if (player.dataset.path && player.dataset.path !== item.path) return;
  const thumb = videoThumbnail(item);
  if (thumb) player.setAttribute("poster", assetOrDataUrl(thumb));
  else player.removeAttribute("poster");
}

async function togglePlay() {
  const player = $("#player");
  if (!player.src) return toast(T("Selecciona un audio o vídeo"));

  if (projectedVideoPath) {
    if (player.paused) {
      player.muted = true;
      await player.play().catch(() => {});
      setPlayButtonState(true);
      pushVisorCommand({ action: "play" });
    } else {
      player.pause();
      setPlayButtonState(false);
      pushVisorCommand({ action: "pause" });
    }
    return;
  }

  try {
    player.muted = false;
    if (player.paused) {
      await player.play();
      setPlayButtonState(true);
    } else {
      player.pause();
      setPlayButtonState(false);
    }
    updateMuteButton();
    updatePlayStatus();
  } catch (err) {
    const code = player.error?.code;
    toast(
      code === 4
        ? T("El reproductor integrado no soporta este códec. Puedes usar «Abrir con app del sistema».")
        : T("No se pudo reproducir este formato")
    );
  }
}

function toggleMute() {
  const player = $("#player");
  if (!player || !player.src) return toast(T("Selecciona un audio o vídeo"));
  if (projectedVideoPath) {
    state.outputMuted = !state.outputMuted;
    pushVisorCommand({ action: "mute", muted: state.outputMuted });
    player.muted = true;
  } else {
    player.muted = !player.muted;
  }
  updateMuteButton();
}

function updateMuteButton() {
  const button = $("#btn-mute");
  if (!button) return;
  const player = $("#player");
  const muted = projectedVideoPath ? Boolean(state.outputMuted) : Boolean(player?.muted);
  button.classList.toggle("muted", muted);
  button.setAttribute("aria-pressed", muted ? "true" : "false");
  button.title = muted ? T("Activar sonido") : T("Silenciar");
}

function updatePlayStatus() {
  const player = $("#player");
  const box = $("#play-status");
  const label = $("#play-status-text");
  if (!player || !box || !label) return;
  const hasSource = Boolean(player.getAttribute("src") || player.currentSrc);
  let text = T("En espera");
  let mode = "idle";
  if (hasSource) {
    if (!player.paused && !player.ended) {
      text = T("Reproduciendo");
      mode = "playing";
    } else if (player.ended) {
      text = T("Finalizado");
      mode = "idle";
    } else if (player.currentTime > 0) {
      text = T("En pausa");
      mode = "paused";
    } else {
      text = T("Listo");
      mode = "ready";
    }
  }
  label.textContent = text;
  box.dataset.state = mode;
}

function onVisorTimeUpdate(report) {
  if (!report || !projectedVideoPath || report.path !== projectedVideoPath) return;

  // Ignore stale reports until the output applies a manual seek.
  if (pendingSeekTime !== null) {
    const nearTarget = Math.abs(report.currentTime - pendingSeekTime) <= 0.75;
    if (!nearTarget && performance.now() < seekLockUntil) return;
    pendingSeekTime = null;
    seekLockUntil = 0;
  }

  const player = $("#player");
  $("#time-current").textContent = fmt(report.currentTime);
  if (report.duration) {
    $("#time-total").textContent = fmt(report.duration);
    if (!isUserSeeking) {
      $("#seek").value = Math.round((report.currentTime / report.duration) * 1000);
    }
  }
  // Keep operator preview in lockstep with output window
  if (!player.paused && Math.abs(player.currentTime - report.currentTime) > 0.25) {
    player.currentTime = report.currentTime;
  }
  if (report.paused && !player.paused) {
    player.pause();
    setPlayButtonState(false);
  } else if (!report.paused && player.paused) {
    player.play().catch(() => {});
    setPlayButtonState(true);
  }
}

function onVisorVideoEnded() {
  projectedVideoPath = null;
  state.projectedItem = null;
  state.projectedTemplateId = null;
  state.outputMuted = false;
  clearBibleQueueProjection();
  const player = $("#player");
  player.pause();
  player.muted = false;
  player.currentTime = 0;
  setPlayButtonState(false);
  $("#seek").value = 0;
  $("#time-current").textContent = "0:00";
  updateProjectButton();
  updateTextProjectButton();
  updateMuteButton();
  updatePlayStatus();
  showIdleScreen().catch(() => {});
}

function updateAmbientButton() {
  const button = $("#ambient-music-toggle");
  if (!button) return;
  const active = Boolean(state.ambientPlaying);
  button.classList.toggle("active", active);
  button.setAttribute("aria-pressed", active ? "true" : "false");
  button.disabled = Boolean(state.ambientLoading);
}

async function startAmbientMusic(exclude = "") {
  const audio = $("#ambient-audio");
  if (!audio) return;
  state.ambientLoading = true;
  updateAmbientButton();
  try {
    const track = await invoke("random_ambient_track", {
      exclude: exclude || null,
    });
    if (hasActiveProjection()) await stopProjection();
    audio.pause();
    audio.removeAttribute("poster");
    audio.src = assetUrl(track.path);
    audio.muted = false;
    audio.volume = 0.5;
    audio.load();
    state.ambientTrack = track.path;
    await audio.play();
    audio.muted = false;
    audio.volume = 0.5;
    state.ambientPlaying = true;
  } catch (err) {
    state.ambientPlaying = false;
    state.ambientTrack = "";
    audio.pause();
    const message = String(err || "");
    toast(
      message.includes("No se encontraron canciones")
        ? T("No se encontraron canciones en la computadora")
        : T("No se pudo reproducir la música ambiente")
    );
  } finally {
    state.ambientLoading = false;
    updateAmbientButton();
  }
}

function toggleAmbientMusic() {
  const audio = $("#ambient-audio");
  if (!audio) return;
  if (state.ambientPlaying || (!audio.paused && audio.src)) {
    state.ambientPlaying = false;
    audio.pause();
    audio.currentTime = 0;
    updateAmbientButton();
    return;
  }
  if (hasProjectedVisual()) {
    toast(T("Detén la proyección antes de activar la música ambiente"));
    return;
  }
  startAmbientMusic("");
}

function wirePlayer() {
  const player = $("#player");
  const ambientButton = $("#ambient-music-toggle");
  if (ambientButton) ambientButton.onclick = toggleAmbientMusic;
  const ambientAudio = $("#ambient-audio");
  if (ambientAudio) {
    ambientAudio.volume = 0.5;
    ambientAudio.addEventListener("playing", () => {
      ambientAudio.muted = false;
      ambientAudio.volume = 0.5;
      state.ambientPlaying = true;
      updateAmbientButton();
    });
    ambientAudio.addEventListener("ended", () => {
      if (state.ambientPlaying) startAmbientMusic(state.ambientTrack);
    });
    ambientAudio.addEventListener("error", () => {
      if (!state.ambientPlaying) return;
      state.ambientPlaying = false;
      updateAmbientButton();
      toast(T("No se pudo reproducir la música ambiente"));
    });
  }
  $("#btn-play").onclick = togglePlay;
  const muteBtn = $("#btn-mute");
  if (muteBtn) muteBtn.onclick = toggleMute;
  ["play", "pause", "playing", "ended", "emptied", "loadedmetadata"].forEach((eventName) => {
    player.addEventListener(eventName, updatePlayStatus);
  });
  $("#btn-next-media").onclick = () => {
    const items = visibleItems();
    if (!state.selected || !items.length) return;
    const i = items.findIndex((x) => x.path === state.selected.path);
    selectItem(items[(i + 1) % items.length]);
  };
  player.addEventListener("timeupdate", () => {
    if (!projectedVideoPath) {
      $("#time-current").textContent = fmt(player.currentTime);
      if (player.duration) {
        if (!isUserSeeking) {
          $("#seek").value = Math.round((player.currentTime / player.duration) * 1000);
        }
        $("#time-total").textContent = fmt(player.duration);
      }
    }
  });
  player.addEventListener("ended", () => {
    if (!projectedVideoPath) {
      setPlayButtonState(false);
    }
  });
  player.addEventListener("error", () => {
    if (!player.src) return;
    toast(T("No se pudo reproducir en el reproductor integrado. Usa «Abrir con app del sistema»."));
  });

  const seekSlider = $("#seek");
  const updateSeekUI = () => {
    if (!isUserSeeking && player.duration) {
      const percent = player.currentTime / player.duration;
      const remainingPercent = 1 - percent;
      const thumbStyle = `radial-gradient(circle at right, var(--accent) 16px, var(--line-strong) 16px)`;
      const trackStyle = `linear-gradient(to right, var(--accent) ${percent * 100}%, var(--line-strong) ${percent * 100}%)`;
      if (seekSlider.style) {
        seekSlider.style.background = trackStyle;
        seekSlider.style.setProperty("--seek-thumb", thumbStyle);
      }
    }
  };

  seekSlider.addEventListener("mousedown", () => { isUserSeeking = true; });
  seekSlider.addEventListener("touchstart", () => { isUserSeeking = true; });
  const finishSeek = () => {
    if (!isUserSeeking) return;
    isUserSeeking = false;
    if (player.duration) {
      const targetTime = (Number(seekSlider.value) / 1000) * player.duration;
      player.currentTime = targetTime;
      pushSeek(targetTime, true);
    }
  };
  seekSlider.addEventListener("mouseup", finishSeek);
  seekSlider.addEventListener("touchend", finishSeek);
  seekSlider.addEventListener("change", finishSeek);
  seekSlider.oninput = () => {
    if (player.duration) {
      const targetTime = (Number(seekSlider.value) / 1000) * player.duration;
      $("#time-current").textContent = fmt(targetTime);
      // Throttle the local preview as well so it does not flash on every
      // pixel of the drag; the final position is applied on release.
      const now = performance.now();
      if (now - lastLocalSeekAt > 140) {
        lastLocalSeekAt = now;
        player.currentTime = targetTime;
      }
      pushSeek(targetTime);
    }
  };

  const volumeSlider = $("#volume");
  volumeSlider.oninput = () => {
    const vol = Number(volumeSlider.value) / 100;
    if (!projectedVideoPath) {
      player.volume = vol;
    }
    if (state.config) state.config.volumen = Number(volumeSlider.value);
    if (projectedVideoPath) {
      pushVisorCommand({ action: "volume", volume: vol });
    }
  };

  $("#selection-project").onclick = () => {
    if (isSelectedProjected()) stopProjection();
    else projectItem(state.selected);
  };
}

function parkPlayer() {
  const player = $("#player");
  if (player.parentElement !== document.body) document.body.appendChild(player);
}

function showStagePreview(item) {
  const screen = $("#stage-screen");
  const player = $("#player");
  if (item.kind === "video") {
    // Move the real player into the stage: preview and bottom transport are
    // literally the same element, so they can never drift apart.
    screen.replaceChildren(player);
    return;
  }
  parkPlayer();
  if (item.kind === "image") {
    player.pause();
    screen.innerHTML = `<img src="${esc(assetUrl(item.path))}" alt="">`;
  } else if (item.kind === "audio") {
    screen.innerHTML = `<div class="stage-idle">
      <div class="stage-time">${kindGlyph(item.kind)}</div>
      <div class="stage-sub">${esc(libraryDisplayTitle(item))}</div>
    </div>`;
  } else {
    player.pause();
    screen.innerHTML = `<div class="stage-idle">
      <div class="stage-time">${kindGlyph(item.kind)}</div>
      <div class="stage-sub">${esc(libraryDisplayTitle(item))}</div>
    </div>`;
  }
}

/* ----------------------------------------------------------- updater */
function updaterDisplayMessage(status) {
  if (status.error) return status.error;
  if (status.installing) return T("Instalando actualización…");
  if (status.downloading) {
    return T("Descargando actualización… {progress} %", {
      progress: Math.round(Number(status.progress) || 0),
    });
  }
  if (status.checking) return T("Buscando actualizaciones…");
  if (status.available) {
    return T("Actualización disponible: {version}", {
      version: status.latestVersion || T("Actualización disponible"),
    });
  }
  if (status.commitChanged) {
    return T("Hay cambios nuevos en GitHub; aún no hay una release para instalar.");
  }
  if (status.currentVersion) {
    return T("La aplicación está actualizada (v{version}).", {
      version: status.currentVersion,
    });
  }
  return T("Buscando actualizaciones…");
}

function renderUpdaterStatus() {
  const status = state.updater || {};
  const versionChip = $("#updater-current-version");
  if (versionChip) {
    versionChip.textContent = status.currentVersion ? `v${status.currentVersion}` : "";
  }
  const statusText = $("#updater-status-text");
  if (statusText) statusText.textContent = updaterDisplayMessage(status);
  const checkButton = $("#btn-update-check");
  if (checkButton) {
    checkButton.disabled = Boolean(status.checking || status.downloading || status.installing);
  }
  const installButton = $("#btn-update-install");
  if (installButton) {
    installButton.disabled = Boolean(
      !status.available || status.checking || status.downloading || status.installing
    );
  }
  const pill = $("#update-pill");
  const pillText = $("#update-pill-text");
  const busy = Boolean(status.downloading || status.installing);
  const visible = Boolean(status.available || status.commitChanged || busy);
  if (pill) {
    pill.hidden = !visible;
    pill.disabled = busy || !status.available;
    pill.title = updaterDisplayMessage(status);
  }
  if (pillText) {
    if (status.installing) pillText.textContent = T("Instalando actualización…");
    else if (status.downloading) {
      pillText.textContent = `${T("Descargando actualización…")} ${Math.round(Number(status.progress) || 0)} %`;
    } else if (status.available) {
      pillText.textContent = status.latestVersion
        ? `${T("Actualización disponible")} · ${status.latestVersion}`
        : T("Actualización disponible");
    } else if (status.commitChanged) {
      pillText.textContent = T("Cambios nuevos en GitHub");
    } else {
      pillText.textContent = T("Actualización disponible");
    }
  }
}

function applyUpdaterStatus(status) {
  if (!status || typeof status !== "object") return;
  state.updater = { ...(state.updater || {}), ...status };
  renderUpdaterStatus();
}

async function checkUpdater(showToast = false) {
  try {
    const status = await invoke("updater_check");
    applyUpdaterStatus(status);
    if (showToast) {
      if (status.error) toast(status.error);
      else if (status.available) {
        toast(T("Actualización disponible: {version}", { version: status.latestVersion }));
      } else if (status.commitChanged) {
        toast(T("Hay cambios nuevos en GitHub; aún no hay una release para instalar."));
      } else {
        toast(T("La aplicación está actualizada."));
      }
    }
  } catch (err) {
    if (showToast) toast(String(err));
  }
}

async function installUpdater() {
  const status = state.updater || {};
  if (!status.available || status.downloading || status.installing) return;
  try {
    const result = await invoke("updater_install");
    applyUpdaterStatus(result);
  } catch (err) {
    toast(String(err));
    checkUpdater(false).catch(() => {});
  }
}

/* ------------------------------------------------------------- crono */
function renderCronoSections() {
  const container = $("#crono-sections");
  if (!container) return;
  container.innerHTML = CRONO_SECTIONS.map(
    (section) =>
      `<button class="chip ${state.cronoSection === section.id ? "active" : ""}" data-section="${section.id}">${esc(T(section.label))}</button>`
  ).join("");
  $$("#crono-sections .chip").forEach((chip) => {
    chip.onclick = () => switchCronoSection(chip.dataset.section);
  });
}

async function switchCronoSection(id) {
  if (id === state.cronoSection || !state.cronoAssignments[id]) return;
  state.cronoSection = id;
  state.bibleSuggestionSection = id;
  renderBibleSuggestions();
  state.assignments = state.cronoAssignments[id];
  state.cronoStale = true;
  persistCronoAssignments();
  renderCronoSections();
  renderAssignments();
  const section = CRONO_SECTIONS.find((entry) => entry.id === id);
  toast(T("Sección: {section}", { section: section ? T(section.label) : id }));
  try {
    state.crono = await invoke("crono_load", { assignments: state.assignments });
    state.cronoStale = false;
    state.running = false;
    applyCrono(state.crono);
  } catch {
    /* keep the list */
  }
}

function applyWeeklyCronoAssignments() {
  let currentChanged = false;
  const apply = (sectionId, manifest) => {
    const parts = manifest?.parts;
    if (!Array.isArray(parts) || !parts.length) return;
    const weekKey = manifest.weekStart || manifest.week || manifest.issue || "";
    if (!weekKey) return;
    const storageKey = `jwm.crono.weekKey.v2.${sectionId}`;
    let previousKey = "";
    try {
      previousKey = localStorage.getItem(storageKey) || "";
    } catch {
      /* storage unavailable */
    }
    if (previousKey === weekKey) return;
    state.cronoAssignments[sectionId] = parts.map((part) => ({
      name: part.name || T("Parte"),
      seconds: Math.max(0, Number(part.seconds) || 0),
      consejo: Boolean(part.consejo),
    }));
    try {
      localStorage.setItem(storageKey, weekKey);
    } catch {
      /* storage unavailable */
    }
    if (state.cronoSection === sectionId) currentChanged = true;
  };
  apply("entre-semana", state.meeting);
  apply("fin-semana", state.weekend);
  persistCronoAssignments();
  renderCronoSections();
  if (!currentChanged) return;
  state.assignments = state.cronoAssignments[state.cronoSection];
  state.cronoStale = true;
  renderAssignments();
  invoke("crono_load", { assignments: state.assignments })
    .then((snap) => {
      state.crono = snap;
      state.cronoStale = false;
      state.running = false;
      applyCrono(snap);
    })
    .catch(() => {});
}

function syncCronoEngine() {
  invoke("crono_update", { assignments: state.assignments })
    .then((snap) => {
      state.crono = snap;
      state.cronoStale = false;
      applyCrono(snap);
    })
    .catch(() => {});
}

async function selectCronoPart(index) {
  try {
    state.crono = await invoke("crono_set_index", { index });
    state.cronoStale = false;
    state.running = false;
    applyCrono(state.crono);
  } catch (err) {
    toast(String(err));
  }
}

function renderAssignments() {
  const list = $("#assignment-list");
  list.innerHTML = state.assignments.map((a, i) => {
    const current = state.crono && state.crono.cs === i ? "current" : "";
    return `<div class="assignment ${current}" data-index="${i}">
      <div class="idx">${i + 1}</div>
      <input type="text" value="${esc(displayPartName(a.name))}" data-field="name" aria-label="${esc(T("Parte {number}", { number: i + 1 }))}">
      <input type="text" inputmode="numeric" value="${fmt(a.seconds)}" data-field="seconds" title="${esc(T("mm:ss o segundos"))}" aria-label="${esc(T("Duración"))}">
      <input type="checkbox" data-field="consejo" ${a.consejo ? "checked" : ""} aria-label="${esc(T("Consejo"))}">
      <button class="rm" title="${esc(T("Quitar"))}">×</button>
    </div>`;
  }).join("");

  $$("#assignment-list .assignment").forEach((row) => {
    const index = Number(row.dataset.index);
    row.querySelectorAll("input").forEach((input) => {
      input.addEventListener("change", () => {
        const field = input.dataset.field;
        if (field === "name") state.assignments[index].name = input.value;
        if (field === "seconds") state.assignments[index].seconds = parseDuration(input.value);
        if (field === "consejo") state.assignments[index].consejo = input.checked;
        state.cronoStale = true;
        persistCronoAssignments();
        syncCronoEngine();
      });
    });
    row.querySelector(".rm").onclick = () => {
      state.assignments.splice(index, 1);
      state.cronoStale = true;
      persistCronoAssignments();
      renderAssignments();
      syncCronoEngine();
    };
    row.onclick = (event) => {
      if (event.target.closest("input, button")) return;
      selectCronoPart(index);
    };
  });
}

async function refreshCrono() {
  state.crono = await invoke("crono_snapshot");
  applyCrono(state.crono);
}

async function cronoReload() {
  state.crono = await invoke("crono_load", { assignments: state.assignments });
  applyCrono(state.crono);
}

async function toggleCrono() {
  if (state.running) {
    state.crono = await invoke("crono_stop");
    state.running = false;
  } else {
    if (state.cronoStale || !state.crono || state.crono.CS < 0) {
      state.crono = await invoke("crono_load", { assignments: state.assignments });
      state.cronoStale = false;
    }
    state.crono = await invoke("crono_start");
    state.running = true;
  }
  applyCrono(state.crono);
}

function onCronoTick(snap) {
  applyCrono(snap);
}

function applyCrono(snap) {
  if (!snap) return;
  state.crono = snap;
  state.running = Boolean(snap.running);
  const idle = snap.CS < 0 || !state.assignments.length;
  const time = idle ? (state.assignments.length ? fmt(state.assignments[0].seconds) : "--:--") : snap.C;
  const remaining = Number(snap.remainingSeconds ?? 0);
  const alertSeconds = Math.max(0, Number(state.config?.alertaSegundos ?? 60));
  const alertColor = normalizeHex(state.config?.alertaColor, "#ffb020");
  const alerting = state.running && !idle && remaining > 0 && remaining <= alertSeconds;
  const over = !idle && remaining < 0;
  document.documentElement.style.setProperty("--alert-color", alertColor);
  const bigTimer = $("#big-timer");
  const sideTimer = $("#side-timer");
  bigTimer.textContent = time;
  sideTimer.textContent = time;
  bigTimer.classList.toggle("alert", alerting);
  bigTimer.classList.toggle("over", over);
  sideTimer.classList.toggle("alert", alerting);
  sideTimer.classList.toggle("over", over);
  const cronoStage = document.querySelector(".crono-stage");
  if (cronoStage) cronoStage.classList.toggle("crono-over", over);
  const sideCard = document.querySelector(".side-timer-card");
  if (sideCard) sideCard.classList.toggle("crono-over", over);
  const stageTimer = $("#stage-timer");
  if (stageTimer) stageTimer.textContent = time;
  const bigName = $("#big-name");
  if (bigName) {
    bigName.textContent = idle
      ? (displayPartName(state.assignments[0]?.name) || T("Sin partes"))
      : (displayPartName(snap.currentName) || "—");
  }
  const stageName = $("#stage-name");
  if (stageName) {
    stageName.textContent = idle ? T("Salida preparada") : (displayPartName(snap.currentName) || "—");
  }
  const sideName = $("#side-timer-name");
  if (sideName) {
    sideName.textContent = idle
      ? (displayPartName(state.assignments[0]?.name) || T("Sin partes"))
      : (displayPartName(snap.currentName) || "—");
  }
  const offset = $("#big-offset");
  if (offset) {
    offset.textContent = idle ? "-00:00" : snap.D;
    offset.className = "ring-offset " + (idle || snap.D.startsWith("-") ? "green" : "red");
  }
  const sideOffset = $("#side-timer-offset");
  if (sideOffset) {
    sideOffset.textContent = idle ? "-00:00" : snap.D;
    sideOffset.className = "side-timer-offset" + (idle || snap.D.startsWith("-") ? "" : " over");
  }

  const circumference = 2 * Math.PI * 52;
  const progress = idle ? 0 : Math.min(1, Math.max(0, snap.progress || 0));
  const ring = $("#ring-fg");
  if (ring) {
    ring.style.strokeDasharray = `${circumference}`;
    ring.style.strokeDashoffset = `${circumference * (1 - progress)}`;
    ring.style.stroke = alerting || over
      ? alertColor
      : (progress > 0.9 ? "var(--danger)" : "var(--accent)");
  }

  const timerStatusText = idle
    ? T("En espera")
    : over
    ? T("Excedido")
    : (state.running ? T("Activo") : T("En pausa"));
  const timerStatusClass = idle ? "idle" : over ? "over" : (state.running ? "running" : "paused");
  for (const id of ["#side-timer-status", "#big-timer-status"]) {
    const el = $(id);
    if (!el) continue;
    el.textContent = timerStatusText;
    el.className = `timer-status ${timerStatusClass}`;
  }
  const sideProgress = $("#side-timer-progress");
  if (sideProgress) {
    sideProgress.style.width = `${Math.round(progress * 100)}%`;
  }
  if (sideCard) {
    sideCard.classList.toggle("crono-running", state.running && !idle);
    sideCard.classList.toggle("crono-paused", !state.running && !idle);
  }

  const label = state.running ? T("Detener") : T("Iniciar");
  $("#crono-start").textContent = label;
  $("#side-crono-start").textContent = label;

  $$("#assignment-list .assignment").forEach((row, i) => {
    row.classList.toggle("current", snap.CS === i);
  });
}

/* ------------------------------------------------------------- settings */
function setSettingsTab(tab) {
  $$(".settings-tab").forEach((button) => {
    const active = button.dataset.settingsTab === tab;
    button.classList.toggle("active", active);
    button.setAttribute("aria-selected", active ? "true" : "false");
  });
  $$(".settings-page").forEach((page) => {
    page.classList.toggle("active", page.dataset.settingsPage === tab);
  });
}

async function loadMonitors() {
  let monitors = [];
  let actualCount = 0;
  try {
    monitors = await invoke("list_monitors");
    actualCount = monitors.length;
  } catch {
    monitors = [];
  }
  state.monitorCount = actualCount;
  if (!monitors.length) {
    monitors = [
      { index: 1, name: T("Pantalla {number}", { number: 1 }), width: 0, height: 0 },
      { index: 2, name: T("Pantalla {number}", { number: 2 }), width: 0, height: 0 },
    ];
  }
  const previous = {
    media: $("#cfg-monitor-media")?.value,
    crono: $("#cfg-monitor-crono")?.value,
  };
  const options = monitors
    .map((m) => {
      const size = m.width && m.height ? ` · ${m.width}×${m.height}` : "";
      return `<option value="${m.index}">${m.index} · ${esc(m.name)}${size}</option>`;
    })
    .join("");
  for (const id of ["#cfg-monitor-media", "#cfg-monitor-crono"]) {
    const el = $(id);
    if (el) el.innerHTML = options;
  }
  if (previous.media) $("#cfg-monitor-media").value = previous.media;
  if (previous.crono) $("#cfg-monitor-crono").value = previous.crono;
  applyMonitorLockUI();
}

function outputLocked(kind) {
  const count = Number(state.monitorCount || 0);
  if (count === 0 || count > 2) return false;
  const preferred =
    state.config?.salidaConDosMonitores === "crono" ? "crono" : "multimedia";
  return preferred !== kind;
}

function currentMonitorRule(override) {
  if (override === "crono" || override === "multimedia") return override;
  const selected = $("#cfg-dos-monitores")?.value;
  if (selected === "crono" || selected === "multimedia") return selected;
  return state.config?.salidaConDosMonitores === "crono" ? "crono" : "multimedia";
}

function monitorRuleDirty() {
  if (!state.config) return false;
  const count = Number(state.monitorCount || 0);
  if (count <= 0 || count > 2) return false;
  const saved = state.config.salidaConDosMonitores === "crono" ? "crono" : "multimedia";
  return currentMonitorRule() !== saved;
}

function setLockNote(selector, text) {
  const note = $(selector);
  if (!note) return;
  note.textContent = text || "";
  note.hidden = !text;
}

function updateOutputSummary(mediaLocked, cronoLocked) {
  const mediaSelect = $("#cfg-monitor-media");
  const cronoSelect = $("#cfg-monitor-crono");
  const mediaText = $("#summary-media-text");
  const cronoText = $("#summary-crono-text");
  if (mediaText) {
    mediaText.textContent = mediaSelect?.value
      ? T("Monitor {number}", { number: mediaSelect.value })
      : T("Sin asignar");
  }
  if (cronoText) {
    cronoText.textContent = cronoSelect?.value
      ? T("Monitor {number}", { number: cronoSelect.value })
      : T("Sin asignar");
  }
  const mediaState = $("#summary-media-state");
  const cronoState = $("#summary-crono-state");
  if (mediaState) mediaState.textContent = mediaLocked ? T("Bloqueada") : T("Disponible");
  if (cronoState) cronoState.textContent = cronoLocked ? T("Bloqueada") : T("Disponible");
  $("#summary-media")?.classList.toggle("is-locked", mediaLocked);
  $("#summary-crono")?.classList.toggle("is-locked", cronoLocked);
}

function applyMonitorLockUI(override) {
  const count = Number(state.monitorCount || 0);
  const limited = count > 0 && count <= 2;
  const preferred = currentMonitorRule(override);
  const ruleSelect = $("#cfg-dos-monitores");
  if (ruleSelect) {
    ruleSelect.value = preferred;
    ruleSelect.disabled = !limited;
  }
  const mediaLocked = limited && preferred !== "multimedia";
  const cronoLocked = limited && preferred !== "crono";
  const showText = Boolean($("#cfg-show-text")?.checked);
  const lockable = [
    ["#cfg-monitor-media", mediaLocked],
    ["#cfg-always-media", mediaLocked],
    ["#cfg-show-text", mediaLocked],
    ["#btn-show-media", mediaLocked],
    ["#cfg-monitor-crono", cronoLocked],
    ["#cfg-always-crono", cronoLocked],
    ["#cfg-ver-multimedia", cronoLocked],
    ["#btn-show-crono", cronoLocked],
  ];
  for (const [selector, locked] of lockable) {
    const el = $(selector);
    if (el) el.disabled = locked;
  }
  const template = $("#cfg-show-text-template");
  if (template) template.disabled = mediaLocked || !showText;
  for (const [kind, locked] of [["multimedia", mediaLocked], ["crono", cronoLocked]]) {
    const card = document.querySelector(`[data-output-card="${kind}"]`);
    if (!card) continue;
    card.classList.toggle("is-locked", locked);
    const tag = card.querySelector(".lock-tag");
    if (tag) tag.hidden = !locked;
  }

  const chip = $("#monitor-count-chip");
  if (chip) {
    chip.textContent = count <= 0
      ? T("Detectando monitores…")
      : T(count === 1 ? "{count} monitor" : "{count} monitores", { count });
  }
  let generalText = "";
  if (count <= 0) {
    generalText = T(
      "No se pudo detectar la cantidad de pantallas. Ambas salidas quedan disponibles; la regla se aplicará cuando se detecten monitores."
    );
  } else if (count > 2) {
    generalText = T(
      "Hay {count} monitores detectados: multimedia y cronómetro están disponibles a la vez. Esta regla solo se aplica con 1 o 2 monitores.",
      { count }
    );
  } else {
    generalText = T(
      count === 1
        ? "Con {count} monitor solo puede usarse {output}. Conecta un tercer monitor para habilitar las dos salidas."
        : "Con {count} monitores solo puede usarse {output}. Conecta un tercer monitor para habilitar las dos salidas.",
      {
        count,
        output: T(preferred === "crono" ? "el cronómetro" : "multimedia"),
      }
    );
  }
  if (limited && preferred !== (state.config?.salidaConDosMonitores === "crono" ? "crono" : "multimedia")) {
    generalText += T(" Pulsa «Guardar cambios» para aplicar la nueva regla.");
  }
  const hint = $("#monitor-lock-hint");
  if (hint) hint.textContent = generalText;

  const shortCount = count > 0 && count <= 2
    ? T(count === 1 ? "con {count} monitor" : "con {count} monitores", { count })
    : "";
  setLockNote(
    "#monitor-media-hint",
    mediaLocked
      ? T(
          "Salida bloqueada {countLabel}: la salida activa es Cronómetro. Cambia la regla en General → Salidas y monitores o conecta un tercer monitor.",
          { countLabel: shortCount }
        )
      : ""
  );
  setLockNote(
    "#monitor-crono-hint",
    cronoLocked
      ? T(
          "Salida bloqueada {countLabel}: la salida activa es Multimedia. Cambia la regla en General → Salidas y monitores o conecta un tercer monitor.",
          { countLabel: shortCount }
        )
      : ""
  );
  let templateHint = "";
  if (mediaLocked) {
    templateHint = T(
      "La salida multimedia está bloqueada; la plantilla se habilitará cuando esa salida esté disponible."
    );
  } else if (!showText) {
    templateHint = T(
      "Activa «Mostrar texto cuando no hay proyección» para elegir la plantilla."
    );
  }
  setLockNote("#show-text-template-hint", templateHint);
  updateOutputSummary(mediaLocked, cronoLocked);
}

function refreshMonitorCount() {
  invoke("list_monitors")
    .then((monitors) => {
      const count = Array.isArray(monitors) ? monitors.length : 0;
      if (count === Number(state.monitorCount || 0)) return;
      loadMonitors().then(() => applyAlwaysOn().catch(() => {}));
    })
    .catch(() => {});
}

async function showIdleScreen() {
  const cfg = state.config;
  let template = null;
  if (cfg?.mostrarTextoSalida) {
    const id = cfg.plantillaSalida || "default-year";
    template = (cfg.textTemplates || []).find((entry) => entry.id === id);
  }
  if (template) {
    try {
      await invoke("visor_show", {
        payload: {
          kind: "text",
          title: template.title || "",
          body: template.body || "",
          style: templateStyle(template),
          idle: true,
        },
      });
    } catch {
      /* keep the last frame */
    }
  } else {
    await invoke("visor_show", { payload: { kind: "idle", idle: true } });
  }
}

async function showMediaNow() {
  if (monitorRuleDirty()) {
    toast(T("Guarda los cambios para aplicar la nueva regla de monitores."));
    return;
  }
  if (outputLocked("multimedia")) {
    toast(T("Multimedia está bloqueada con 1 o 2 monitores. Cámbialo en Ajustes → General → Salidas y monitores."));
    return;
  }
  state.projectedItem = null;
  state.projectedTemplateId = null;
  clearBibleQueueProjection();
  updateProjectButton();
  updateTextProjectButton();
  await showIdleScreen();
}

async function showCronoNow() {
  if (monitorRuleDirty()) {
    toast(T("Guarda los cambios para aplicar la nueva regla de monitores."));
    return;
  }
  if (outputLocked("crono")) {
    toast(T("El cronómetro está bloqueado con 1 o 2 monitores. Cámbialo en Ajustes → General → Salidas y monitores."));
    return;
  }
  if (!state.crono || state.crono.CS < 0) {
    state.crono = await invoke("crono_load", { assignments: state.assignments });
    state.cronoStale = false;
    applyCrono(state.crono);
  }
  await invoke("visor_show", {
    payload: { kind: "countdown", cronoSize: state.config?.cuentaAtras?.cronoSize ?? 64 },
  });
  state.projectedItem = null;
  state.projectedTemplateId = null;
  clearBibleQueueProjection();
  updateProjectButton();
  updateTextProjectButton();
}

async function applyAlwaysOn() {
  const mirror = Boolean(state.config?.verMultimediaEnCrono);
  const mediaAllowed = !outputLocked("multimedia");
  const cronoAllowed = !outputLocked("crono");
  const media = Boolean(state.config?.multimediaAlwaysOn) && mediaAllowed;
  const showText = Boolean(state.config?.mostrarTextoSalida) && mediaAllowed;
  const crono = Boolean(state.config?.cronoAlwaysOn) && cronoAllowed;
  if (outputLocked("multimedia")) await invoke("media_hide").catch(() => {});
  if (outputLocked("crono")) await invoke("crono_hide").catch(() => {});
  if (media || showText) await showMediaNow();
  else await invoke("media_hide");
  if (crono) await showCronoNow();
  else await invoke("crono_hide");
  if (mirror && !mediaAllowed && cronoAllowed && crono) {
    // The countdown output is mirroring: keep the idle/text screen there too.
    await showIdleScreen().catch(() => {});
  }
}

function fillSettings() {
  const c = state.config;
  if (!c) return;
  $("#cfg-canciones").value = c.carpetaCanciones || "";
  $("#cfg-musica").value = c.carpetaMusica || "";
  $("#cfg-multimedia").value = c.carpetaMultimedia || "";
  $("#cfg-jwvideos").value = c.carpetaJwLibraryVideos || "";
  $("#cfg-jwaudios").value = c.carpetaJwLibraryAudios || "";
  $("#cfg-grabacion").value = c.carpetaGrabacion || "";
  $("#cfg-descargas").value = c.carpetaDescargas || "";
  const languageSelect = $("#cfg-idioma-interfaz");
  if (languageSelect) languageSelect.value = normalizeUiLanguage(c.idiomaInterfaz);
  populateJwLanguageSelect($("#cfg-jwlang"), c.jwLanguage || "S");
  populateJwLanguageSelect($("#jw-lang"), c.jwLanguage || "S");
  const scale = normalizeUiScale(c.escalaInterfaz ?? 100);
  const scaleSlider = $("#cfg-escala-interfaz");
  if (scaleSlider) scaleSlider.value = String(scale);
  const scaleOutput = $("#ui-scale-value");
  if (scaleOutput) scaleOutput.textContent = `${scale} %`;
  applyUiScale(scale);
  $("#cfg-always-media").checked = Boolean(c.multimediaAlwaysOn);
  $("#cfg-always-crono").checked = Boolean(c.cronoAlwaysOn);
  $("#cfg-ver-multimedia").checked = Boolean(c.verMultimediaEnCrono);
  $("#cfg-show-text").checked = Boolean(c.mostrarTextoSalida);
  renderTextTemplateOptions();
  const cronoSize = c.cuentaAtras?.cronoSize ?? 64;
  $("#cfg-crono-size").value = cronoSize;
  $("#crono-size-value").textContent = `${cronoSize} px`;
  $("#cfg-alerta-segundos").value = c.alertaSegundos ?? 60;
  $("#cfg-alerta-color").value = normalizeHex(c.alertaColor, "#ffb020");
  $("#cfg-cronoprog").checked = Boolean(c.cronoProgresivo);
  $("#cfg-desfase").checked = Boolean(c.mostrarDesfase);
  $("#cfg-numcancion").checked = Boolean(c.mostrarNumCancion);
  $("#cfg-duplicar").checked = Boolean(c.mostrarDuplicarPantalla);
  $("#cfg-volumen").value = c.volumen ?? 80;
  const quality = String(c.calidadDescargaMultimedia || "720p").toLowerCase();
  const qualities = ["240p", "360p", "480p", "720p", "1080p"];
  $("#cfg-calidad-media").value = qualities.includes(quality) ? quality : "todas";
  $("#cfg-audiodesc").checked = Boolean(c.mostrarAudiodescripciones);
  $("#cfg-reunion").value = c.carpetaReunion || "";
  $("#cfg-auto-reunion").checked = Boolean(c.actualizacionSemanal);
  refreshMeetingStatus();
  $("#cfg-monitor-media").value = String(c.monitorMultimedia ?? 1);
  $("#cfg-monitor-crono").value = String(c.monitorCrono ?? 1);
  const preferred = c.salidaConDosMonitores === "crono" ? "crono" : "multimedia";
  if ($("#cfg-dos-monitores")) $("#cfg-dos-monitores").value = preferred;
  applyMonitorLockUI(preferred);
  $("#volume").value = c.volumen ?? 80;
  $("#player").volume = (c.volumen ?? 80) / 100;
}

async function saveSettings() {
  const c = state.config;
  const previousJwLanguage = String(c?.jwLanguage || "S").toUpperCase();
  const previousUiLanguage = normalizeUiLanguage(c?.idiomaInterfaz ?? currentUiLanguage);
  Object.assign(c, {
    carpetaCanciones: $("#cfg-canciones").value.trim(),
    carpetaMusica: $("#cfg-musica").value.trim(),
    carpetaMultimedia: $("#cfg-multimedia").value.trim(),
    carpetaJwLibraryVideos: $("#cfg-jwvideos").value.trim(),
    carpetaJwLibraryAudios: $("#cfg-jwaudios").value.trim(),
    carpetaGrabacion: $("#cfg-grabacion").value.trim(),
    carpetaDescargas: $("#cfg-descargas").value.trim(),
    jwLanguage: ($("#cfg-jwlang").value.trim() || "S").toUpperCase(),
    multimediaAlwaysOn: $("#cfg-always-media").checked,
    mostrarTextoSalida: $("#cfg-show-text").checked,
    plantillaSalida: $("#cfg-show-text-template").value || "default-year",
    cronoAlwaysOn: $("#cfg-always-crono").checked,
    verMultimediaEnCrono: $("#cfg-ver-multimedia").checked,
    cronoProgresivo: $("#cfg-cronoprog").checked,
    mostrarDesfase: $("#cfg-desfase").checked,
    alertaSegundos: Math.max(0, Number($("#cfg-alerta-segundos").value) || 0),
    alertaColor: $("#cfg-alerta-color").value || "#ffb020",
    mostrarNumCancion: $("#cfg-numcancion").checked,
    mostrarDuplicarPantalla: $("#cfg-duplicar").checked,
    monitorMultimedia: Math.max(1, Number($("#cfg-monitor-media").value) || 1),
    monitorCrono: Math.max(1, Number($("#cfg-monitor-crono").value) || 1),
    salidaConDosMonitores:
      $("#cfg-dos-monitores")?.value === "crono" ? "crono" : "multimedia",
    escalaInterfaz: normalizeUiScale($("#cfg-escala-interfaz").value),
    idiomaInterfaz: normalizeUiLanguage($("#cfg-idioma-interfaz")?.value),
    volumen: Number($("#cfg-volumen").value) || 80,
    calidadDescargaMultimedia: $("#cfg-calidad-media").value.trim() || "720p",
    mostrarAudiodescripciones: $("#cfg-audiodesc").checked,
    carpetaReunion: $("#cfg-reunion").value.trim(),
    actualizacionSemanal: $("#cfg-auto-reunion").checked,
  });
  c.cuentaAtras = {
    ...(c.cuentaAtras || {}),
    cronoSize: Number($("#cfg-crono-size").value) || 64,
  };
  state.config = await invoke("save_config", { config: c });
  const savedUiLanguage = normalizeUiLanguage(
    state.config?.idiomaInterfaz ?? c.idiomaInterfaz
  );
  if (savedUiLanguage !== previousUiLanguage) {
    const currentJw = String(state.config?.jwLanguage || "S").toUpperCase();
    const companion =
      (savedUiLanguage === "en" && currentJw === "S") ||
      (savedUiLanguage === "es" && currentJw === "E");
    if (companion) {
      state.config.jwLanguage = savedUiLanguage === "en" ? "E" : "S";
      try {
        state.config = await invoke("save_config", { config: state.config });
      } catch {
        /* keep the in-memory choice */
      }
    }
  }
  applyUiLanguage(state.config?.idiomaInterfaz ?? c.idiomaInterfaz, true);
  applyUiScale(state.config?.escalaInterfaz ?? c.escalaInterfaz);
  toast(T("Ajustes guardados"));
  applyMonitorLockUI();
  await applyAlwaysOn();
  if (!outputLocked("multimedia")) {
    invoke("visor_move", { label: "visor", monitor: state.config.monitorMultimedia }).catch(() => {});
  }
  if (!outputLocked("crono")) {
    invoke("visor_move", { label: "visor-crono", monitor: state.config.monitorCrono }).catch(() => {});
  }
  populateJwLanguageSelect($("#cfg-jwlang"), state.config.jwLanguage || "S");
  populateJwLanguageSelect($("#jw-lang"), state.config.jwLanguage || "S");
  try {
    $("#jw-dest").value = await invoke("default_download_dir");
  } catch {
    /* ignore */
  }
  await rescan();
  loadSongCatalog().catch(() => {});
  if (state.jwResult) renderJw();
  renderTextTemplateOptions();
  refreshContentLanguage(previousJwLanguage);
  if (!bibleInfo || previousJwLanguage !== String(state.config?.jwLanguage || "S").toUpperCase()) {
    openBible().catch(() => {});
  }
}

/* ------------------------------------------------------------- bible */
let bibleInfo = null;
let bibleSection = null;
let bibleEntry = null;
let bibleBooks = [];

function loadBibleQueue() {
  try {
    const saved = JSON.parse(localStorage.getItem("jwm.bible.queue") || "[]");
    return Array.isArray(saved) ? saved : [];
  } catch {
    return [];
  }
}

function persistBibleQueue() {
  try {
    localStorage.setItem("jwm.bible.queue", JSON.stringify(state.bibleQueue));
  } catch {
    /* storage unavailable */
  }
}

const BIBLE_BOOK_HEADING_KEYS = new Set(
  [
    "Génesis", "Éxodo", "Levítico", "Números", "Deuteronomio", "Josué",
    "Jueces", "Rut", "1 Samuel", "2 Samuel", "1 Reyes", "2 Reyes",
    "1 Crónicas", "2 Crónicas", "Esdras", "Nehemías", "Ester", "Job",
    "Salmos", "Proverbios", "Eclesiastés", "Cantar de los Cantares",
    "El Cantar de los Cantares", "Isaías", "Jeremías", "Lamentaciones",
    "Ezequiel", "Daniel", "Oseas", "Joel", "Amós", "Abdías", "Jonás",
    "Miqueas", "Nahúm", "Habacuc", "Sofonías", "Ageo", "Zacarías",
    "Malaquías", "Mateo", "Marcos", "Lucas", "Juan", "Hechos",
    "Hechos de los Apóstoles", "Romanos", "1 Corintios", "2 Corintios",
    "Gálatas", "Efesios", "Filipenses", "Colosenses", "1 Tesalonicenses",
    "2 Tesalonicenses", "1 Timoteo", "2 Timoteo", "Tito", "Filemón",
    "Hebreos", "Santiago", "1 Pedro", "2 Pedro", "1 Juan", "2 Juan",
    "3 Juan", "Judas", "Apocalipsis",
    "Genesis", "Exodus", "Leviticus", "Numbers", "Deuteronomy", "Joshua",
    "Judges", "Ruth", "1 Samuel", "2 Samuel", "1 Kings", "2 Kings",
    "1 Chronicles", "2 Chronicles", "Ezra", "Nehemiah", "Esther", "Job",
    "Psalms", "Proverbs", "Ecclesiastes", "Song of Solomon", "Isaiah",
    "Jeremiah", "Lamentations", "Ezekiel", "Daniel", "Hosea", "Joel",
    "Amos", "Obadiah", "Jonah", "Micah", "Nahum", "Habakkuk", "Zephaniah",
    "Haggai", "Zechariah", "Malachi", "Matthew", "Mark", "Luke", "John",
    "Acts", "Romans", "1 Corinthians", "2 Corinthians", "Galatians",
    "Ephesians", "Philippians", "Colossians", "1 Thessalonians",
    "2 Thessalonians", "1 Timothy", "2 Timothy", "Titus", "Philemon",
    "Hebrews", "James", "1 Peter", "2 Peter", "1 John", "2 John", "3 John",
    "Jude", "Revelation",
  ].map((name) => foldText(name))
);

function isBibleBookHeading(label) {
  const text = String(label || "").trim();
  if (!text) return false;
  return BIBLE_BOOK_HEADING_KEYS.has(foldText(text));
}

function buildBibleBooks() {
  const groups = new Map();
  const headings = new Map();
  if (!bibleInfo) return [];
  for (const entry of bibleInfo.toc) {
    const display = entry.display || entry.title || "";
    const parts = display.split(" · ").map((part) => part.trim()).filter(Boolean);
    if (
      parts.length >= 2 &&
      /^\d+$/.test(String(entry.title).trim())
    ) {
      const book = parts[0];
      if (!groups.has(book)) groups.set(book, []);
      groups.get(book).push(entry);
      continue;
    }
    if (
      Number(entry.level) === 1 &&
      parts.length < 2 &&
      isBibleBookHeading(display)
    ) {
      if (!groups.has(display)) groups.set(display, []);
      headings.set(display, entry);
    }
  }
  const books = [];
  for (const [name, entries] of groups) {
    if (!entries.length) {
      const heading = headings.get(name);
      if (heading) {
        entries.push({
          ...heading,
          title: "1",
          display: `${name} · 1`,
          anchor: heading.anchor || "",
        });
      }
    }
    if (!entries.length) continue;
    entries.sort((left, right) => Number(left.title) - Number(right.title));
    books.push({ name, entries });
  }
  return books;
}

function currentBibleBook() {
  return bibleBooks.find((book) => book.name === state.bibleBook) || null;
}

function renderBibleBooks() {
  const list = $("#bible-book-list");
  if (!list) return;
  if (!bibleInfo) {
    list.innerHTML = `<div class="preview-empty" style="padding:32px 8px">
      <span class="eyebrow">${esc(T("Preparando la Biblia…"))}</span><p>${esc(T("La Biblia se descarga automáticamente."))}</p></div>`;
    return;
  }
  const query = foldText($("#bible-search").value || "");
  const books = bibleBooks.filter((book) => !query || foldText(book.name).includes(query));
  list.innerHTML = books.length
    ? books.map((book) => {
        const active = book.name === state.bibleBook ? "active" : "";
        return `<div class="toc-item ${active}" data-book="${esc(book.name)}">
          <span class="label" title="${esc(book.name)}">${esc(book.name)}</span>
        </div>`;
      }).join("")
    : `<div class="empty" style="padding:32px 8px"><h3>${esc(T("Sin coincidencias"))}</h3></div>`;
  $$("#bible-book-list .toc-item").forEach((row) => {
    row.onclick = () => selectBibleBook(row.dataset.book);
  });
}

async function selectBibleBook(name) {
  const book = bibleBooks.find((entry) => entry.name === name);
  if (!book) return;
  state.bibleBook = book.name;
  renderBibleBooks();
  renderBibleChapters();
  if (book.entries.length) await selectBibleEntry(book.entries[0]);
}

function renderBibleChapters() {
  const container = $("#bible-chapters");
  if (!container) return;
  const book = currentBibleBook();
  if (!book) {
    container.innerHTML = "";
    return;
  }
  container.innerHTML = book.entries.map((entry) => {
    const active =
      bibleEntry && bibleEntry.href === entry.href && bibleEntry.anchor === entry.anchor
        ? "active"
        : "";
    return `<button class="chip ${active}" data-chapter="${esc(entry.title)}">${esc(entry.title)}</button>`;
  }).join("");
  $$("#bible-chapters .chip").forEach((chip) => {
    chip.onclick = () => {
      const entry = book.entries.find((candidate) => candidate.title === chip.dataset.chapter);
      selectBibleEntry(entry);
    };
  });
}

async function openBible() {
  if (state.bibleLoading) return;
  state.bibleLoading = true;
  const status = $("#bible-status");
  if (status) status.textContent = T("Preparando la Biblia…");
  if (!bibleInfo) renderBibleBooks();
  try {
    const info = await invoke("ensure_bible");
    bibleInfo = info;
    if (state.config) {
      state.config.biblia = {
        ...(state.config.biblia || {}),
        epubPath: info.path || "",
      };
    }
    bibleBooks = buildBibleBooks();
    renderBibleSuggestions();
    if (status) {
      status.textContent = T("{books} libros · {documents} documentos", {
        books: bibleBooks.length,
        documents: bibleInfo.spineLen,
      });
    }
    renderBibleBooks();
    if (bibleBooks.length) {
      const current = bibleBooks.find((book) => book.name === state.bibleBook);
      const first = current || bibleBooks[0];
      state.bibleBook = first.name;
      renderBibleBooks();
      renderBibleChapters();
      if (first.entries.length) await selectBibleEntry(first.entries[0]);
    } else {
      toast(T("El EPUB no tiene un índice de libros utilizable"));
    }
    updateBibleQueueCard();
  } catch (err) {
    if (status) status.textContent = String(err);
    toast(String(err));
  } finally {
    state.bibleLoading = false;
  }
}

function foldText(value) {
  return String(value || "")
    .normalize("NFD")
    .replace(/[\u0300-\u036f]/g, "")
    .toLowerCase();
}

function syncBibleSectionForItem(item) {
  if (!item?.path) return;
  const inMidweek = (state.meeting?.items || []).some((entry) => entry.path === item.path);
  const inWeekend = (state.weekend?.items || []).some((entry) => entry.path === item.path);
  let section = null;
  if (inWeekend && !inMidweek) section = "fin-semana";
  else if (inMidweek && !inWeekend) section = "entre-semana";
  else if (inMidweek && inWeekend) {
    section = state.group === "Fin de semana" ? "fin-semana" : "entre-semana";
  }
  if (!section) return;
  state.bibleSuggestionSection = section;
  if (state.view === "biblia") renderBibleSuggestions();
}

function activeBibleSuggestionSection() {
  if (state.bibleSuggestionSection) return state.bibleSuggestionSection;
  return state.group === "Fin de semana" ? "fin-semana" : "entre-semana";
}

function findScriptureBook(reference) {
  const wanted = foldText(reference?.book || "");
  if (wanted) {
    const exact = bibleBooks.find((book) => foldText(book.name) === wanted);
    if (exact) return exact;
    const loose = bibleBooks.find((book) => {
      const name = foldText(book.name).replace(/^el /, "");
      const target = wanted.replace(/^el /, "");
      return name.startsWith(target) || target.startsWith(name);
    });
    if (loose) return loose;
  }
  const index = Number(reference?.bookIndex);
  if (Number.isInteger(index) && index >= 0 && bibleBooks[index]) return bibleBooks[index];
  return null;
}

function scriptureReferenceLabel(reference) {
  const book = findScriptureBook(reference)?.name || reference?.book || T("Biblia");
  const chapter = Number(reference?.chapter) || 0;
  const hasVerse =
    reference?.startVerse !== null && reference?.startVerse !== undefined;
  if (!hasVerse) return `${book} ${chapter}`.trim();
  const start = Number(reference.startVerse);
  const end =
    reference?.endVerse !== null && reference?.endVerse !== undefined
      ? Number(reference.endVerse)
      : start;
  return `${book} ${chapter}:${start}${end !== start ? `-${end}` : ""}`;
}

function scriptureGroupsFor(section) {
  const manifest = section === "fin-semana" ? state.weekend : state.meeting;
  const groups = Array.isArray(manifest?.scriptureGroups) ? manifest.scriptureGroups : [];
  return groups.filter(
    (group) => group && Array.isArray(group.references) && group.references.length
  );
}

function renderBibleSuggestions() {
  const tabs = $("#bible-suggestion-tabs");
  const list = $("#bible-suggestion-list");
  if (!tabs || !list) return;
  const section = activeBibleSuggestionSection();
  const sections = [
    ["entre-semana", "Entre semana"],
    ["fin-semana", "Fin de semana"],
  ];
  tabs.innerHTML = sections
    .map(([id, label]) => {
      const groups = scriptureGroupsFor(id);
      const count = groups.reduce((total, group) => total + group.references.length, 0);
      return `<button class="chip ${section === id ? "active" : ""}" data-bible-section="${id}" role="tab" aria-selected="${section === id ? "true" : "false"}">${esc(T(label))}<span class="chip-count">${count}</span></button>`;
    })
    .join("");
  $$("#bible-suggestion-tabs .chip").forEach((chip) => {
    chip.onclick = () => {
      state.bibleSuggestionSection = chip.dataset.bibleSection;
      renderBibleSuggestions();
    };
  });

  const groups = scriptureGroupsFor(section);
  if (!groups.length) {
    list.innerHTML = `<div class="bible-suggest-empty">${esc(T("Sin textos bíblicos para esta reunión."))}</div>`;
    return;
  }
  const titles = {
    activity: "Guía de actividades",
    study: "Estudio bíblico",
    watchtower: "La Atalaya",
  };
  list.innerHTML = groups
    .map((group) => {
      const rows = group.references
        .map((reference, index) => {
          const label = scriptureReferenceLabel(reference);
          return `<div class="scripture-row" data-group="${esc(group.key)}" data-index="${index}">
            <button class="scripture-load" title="${esc(label)}" type="button">${esc(label)}</button>
            <button class="btn primary small scripture-project" type="button">${esc(T("Proyectar"))}</button>
          </div>`;
        })
        .join("");
      return `<div class="scripture-group">
        <div class="scripture-group-title"><span>${esc(T(titles[group.key] || group.key))}</span><span>${group.references.length}</span></div>
        ${rows}
      </div>`;
    })
    .join("");
  $$("#bible-suggestion-list .scripture-row").forEach((row) => {
    const group = groups.find((entry) => entry.key === row.dataset.group);
    const reference = group?.references[Number(row.dataset.index)];
    if (!reference) return;
    const loadButton = row.querySelector(".scripture-load");
    const projectButton = row.querySelector(".scripture-project");
    if (loadButton) loadButton.onclick = () => loadSuggestedScripture(reference);
    if (projectButton) projectButton.onclick = () => projectSuggestedScripture(reference);
  });
}

async function scriptureReadingForRef(reference) {
  const book = findScriptureBook(reference);
  if (!book) throw new Error(T("No se encontró el libro en la Biblia"));
  const chapterNumber = Number(reference.chapter);
  const entry = book.entries.find(
    (candidate) => Number(String(candidate.title).trim()) === chapterNumber
  );
  if (!entry) throw new Error(T("No se encontró el capítulo en la Biblia"));
  const section = await invoke("bible_read", { href: entry.href });
  const hasVerse =
    reference.startVerse !== null && reference.startVerse !== undefined;
  let body = "";
  let range = null;
  if (hasVerse) {
    const from = Number(reference.startVerse);
    const end =
      reference.endVerse !== null && reference.endVerse !== undefined
        ? Number(reference.endVerse)
        : from;
    const to = Math.max(from, end);
    range = { from, to };
    const verses = (section.verses || []).filter(
      (verse) => verse.number >= from && verse.number <= to
    );
    if (verses.length) body = verses.map((verse) => `${verse.number} ${verse.text}`).join("\n");
  }
  if (!body) body = section.text || (section.paragraphs || []).join("\n\n");
  return {
    book,
    entry,
    section,
    range,
    label: scriptureReferenceLabel(reference),
    body,
  };
}

function applyScriptureReadingToReader(reading) {
  bibleSection = reading.section;
  bibleEntry = reading.entry;
  state.bibleBook = reading.book.name;
  renderBibleBooks();
  renderBibleChapters();
  renderBibleSection();
  if (reading.range) {
    $("#bible-range").value =
      reading.range.from === reading.range.to
        ? String(reading.range.from)
        : `${reading.range.from}-${reading.range.to}`;
    applyBibleRange();
  }
}

async function loadSuggestedScripture(reference) {
  if (!reference) return;
  try {
    const reading = await scriptureReadingForRef(reference);
    applyScriptureReadingToReader(reading);
  } catch (err) {
    toast(String(err));
  }
}

async function projectSuggestedScripture(reference) {
  if (!reference) return;
  if (blockProjectionForAmbient()) return;
  try {
    const reading = await scriptureReadingForRef(reference);
    applyScriptureReadingToReader(reading);
    const template = (state.config?.textTemplates || []).find(
      (entry) => entry.id === "default-bible"
    );
    await invoke("visor_show", {
      payload: {
        kind: "song",
        title: reading.label,
        body: reading.body,
        accent: "#5EEAD4",
        style: template ? templateStyle(template) : undefined,
      },
    });
    state.projectedItem = null;
    state.projectedTemplateId = null;
    clearBibleQueueProjection();
    updateProjectButton();
    updateTextProjectButton();
    updateBibleQueueCard();
    toast(T("Lectura proyectada"));
  } catch (err) {
    toast(String(err));
  }
}

async function selectBibleEntry(entry) {
  if (!entry) return;
  try {
    bibleSection = await invoke("bible_read", { href: entry.href });
    bibleEntry = entry;
    const parts = String(entry.display || "").split(" · ").map((part) => part.trim()).filter(Boolean);
    if (parts.length) state.bibleBook = parts[0];
    renderBibleSection();
    renderBibleBooks();
    renderBibleChapters();
  } catch (err) {
    toast(String(err));
  }
}

function renderBibleSection() {
  const section = bibleSection;
  if (!section) return;
  const book = state.bibleBook || T("Biblia");
  const chapter = bibleEntry?.title || "";
  $("#bible-title").textContent = `${book} ${chapter}`.trim();
  $("#bible-kicker").textContent = T("Biblia");
  const box = $("#bible-text");
  if (section.verses.length) {
    const first = section.verses[0].number;
    $("#bible-range").value = String(first);
    box.innerHTML = section.verses
      .map(
        (verse) => `<div class="verse in-range" data-v="${verse.number}">
          <span class="vn">${verse.number}</span><span>${esc(verse.text)}</span></div>`
      )
      .join("");
    box.scrollTop = 0;
  } else {
    $("#bible-range").value = "";
    box.innerHTML = section.paragraphs.length
      ? section.paragraphs.map((paragraph) => `<p>${esc(paragraph)}</p>`).join("")
      : `<div class="preview-empty"><p>${esc(T("Este documento no contiene texto."))}</p></div>`;
  }
  applyBibleRange();
}

function parseBibleRange() {
  if (!bibleSection || !bibleSection.verses.length) return null;
  const verses = bibleSection.verses;
  const first = verses[0].number;
  const last = verses[verses.length - 1].number;
  const raw = String($("#bible-range").value || "").trim();
  const match = raw.match(/^(\d+)(?:\s*[-–]\s*(\d+))?$/);
  if (!match) return { from: first, to: last };
  let from = Math.min(last, Math.max(first, Number(match[1])));
  let to = Math.min(last, Math.max(first, Number(match[2] || match[1])));
  if (from > to) [from, to] = [to, from];
  return { from, to };
}

function selectedBibleText(range = null) {
  if (!bibleSection) return "";
  const chosenRange = range || parseBibleRange();
  if (!chosenRange) return bibleSection.text || bibleSection.paragraphs.join("\n\n");
  const chosen = bibleSection.verses.filter(
    (verse) => verse.number >= chosenRange.from && verse.number <= chosenRange.to
  );
  if (chosen.length) return chosen.map((verse) => `${verse.number} ${verse.text}`).join("\n");
  return bibleSection.text || bibleSection.paragraphs.join("\n\n");
}

function bibleCite(range) {
  const book = state.bibleBook || T("Biblia");
  const chapter = bibleEntry?.title || "";
  if (!range) return `${book} ${chapter}`.trim();
  const suffix = range.from === range.to ? `${range.from}` : `${range.from}-${range.to}`;
  return `${book} ${chapter}:${suffix}`.trim();
}

function applyBibleRange() {
  if (!bibleSection) return;
  const range = parseBibleRange();
  if (!range) {
    updateBiblePreview(null);
    return;
  }
  $$("#bible-text .verse").forEach((row) => {
    const number = Number(row.dataset.v);
    row.classList.toggle("in-range", number >= range.from && number <= range.to);
  });
  updateBiblePreview(range);
}

function updateBiblePreview(range) {
  const citeEl = $("#bible-preview-cite");
  const bodyEl = $("#bible-preview-body");
  const panel = $("#bible-preview");
  if (!citeEl || !bodyEl) return;
  if (!range) {
    citeEl.textContent = "";
    bodyEl.textContent = T("Selecciona un capítulo o versículos.");
    bodyEl.className = "bible-preview-placeholder";
    return;
  }
  const template = (state.config?.textTemplates || []).find(
    (entry) => entry.id === "default-bible"
  );
  const body = selectedBibleText(range);
  bodyEl.className = "";
  citeEl.textContent = template?.showTitle === false ? "" : bibleCite(range);
  bodyEl.textContent = body;
  if (template) {
    bodyEl.style.fontFamily = template.fontFamily || "'EB Garamond', serif";
    bodyEl.style.color = template.color || "#f3e7c9";
    bodyEl.style.fontSize = `${Math.max(12, Math.round((Number(template.fontSize) || 54) * 0.33))}px`;
    bodyEl.style.fontWeight = template.bold ? "700" : "400";
    bodyEl.style.fontStyle = template.italic ? "italic" : "normal";
    if (panel) panel.style.background = normalizeHex(template.background, "#090b10");
  }
}

function clearBibleQueueProjection() {
  if (!state.bibleQueueProjectedId) return;
  state.bibleQueueProjectedId = null;
  updateBibleQueueCard();
}

function updateBibleQueueCard() {
  const item = state.bibleQueue[0];
  const titleEl = $("#bible-queue-title");
  const metaEl = $("#bible-queue-meta");
  const button = $("#bible-queue-project");
  if (!titleEl || !metaEl || !button) return;
  if (!item) {
    titleEl.textContent = T("Sin lecturas");
    metaEl.textContent = T("Guarda una lectura desde la Biblia.");
    button.disabled = true;
    button.textContent = T("Proyectar lectura");
    button.classList.add("primary");
    button.classList.remove("ghost");
    return;
  }
  titleEl.textContent = item.title;
  metaEl.textContent = item.body.length > 160 ? `${item.body.slice(0, 160)}…` : item.body;
  button.disabled = false;
  const active = state.bibleQueueProjectedId === item.id;
  button.textContent = active ? T("Dejar de proyectar") : T("Proyectar lectura");
  button.classList.toggle("primary", !active);
  button.classList.toggle("ghost", active);
}

function saveBibleReading() {
  if (!bibleSection) return toast(T("Selecciona un capítulo primero"));
  const range = parseBibleRange();
  if (!range) return toast(T("Escribe un versículo o rango válido"));
  const body = selectedBibleText(range);
  if (!body) return toast(T("No hay texto en ese rango"));
  state.bibleQueue.push({
    id: `bible-${Date.now()}`,
    title: bibleCite(range),
    body,
  });
  persistBibleQueue();
  updateBibleQueueCard();
  toast(T("Lectura guardada"));
}

async function projectBibleQueue() {
  const item = state.bibleQueue[0];
  if (!item) return;
  if (state.bibleQueueProjectedId === item.id) {
    await showIdleScreen().catch(() => {});
    state.bibleQueueProjectedId = null;
    state.bibleQueue.shift();
    persistBibleQueue();
    updateBibleQueueCard();
    toast(T("Lectura detenida. Puedes proyectar la siguiente."));
    return;
  }
  if (blockProjectionForAmbient()) return;
  const template = (state.config?.textTemplates || []).find(
    (entry) => entry.id === "default-bible"
  );
  try {
    await invoke("visor_show", {
      payload: {
        kind: "song",
        title: item.title,
        body: item.body,
        accent: "#5EEAD4",
        style: template ? templateStyle(template) : undefined,
      },
    });
    state.bibleQueueProjectedId = item.id;
    state.projectedItem = null;
    state.projectedTemplateId = null;
    updateProjectButton();
    updateTextProjectButton();
    updateBibleQueueCard();
    toast(T("Lectura proyectada"));
  } catch (err) {
    toast(String(err));
  }
}

/* ---------------------------------------------------------- textos */
const TEXT_FONTS = [
  { name: "Playfair Display", family: "'Playfair Display', serif", sample: "Elegancia clásica" },
  { name: "Cormorant Garamond", family: "'Cormorant Garamond', serif", sample: "Refinada y legible" },
  { name: "EB Garamond", family: "'EB Garamond', serif", sample: "Estilo biblia" },
  { name: "Lora", family: "'Lora', serif", sample: "Lectura cálida" },
  { name: "Merriweather", family: "'Merriweather', serif", sample: "Alta legibilidad" },
  { name: "Montserrat", family: "'Montserrat', sans-serif", sample: "Moderna y limpia" },
  { name: "Poppins", family: "'Poppins', sans-serif", sample: "Geométrica y suave" },
  { name: "Libre Baskerville", family: "'Libre Baskerville', serif", sample: "Clásica de imprenta" },
  { name: "Crimson Pro", family: "'Crimson Pro', serif", sample: "Editorial y sobria" },
  { name: "Bitter", family: "'Bitter', serif", sample: "Serif muy legible" },
  { name: "PT Serif", family: "'PT Serif', serif", sample: "Rusa y equilibrada" },
  { name: "Noto Serif", family: "'Noto Serif', serif", sample: "Cobertura universal" },
  { name: "Source Serif 4", family: "'Source Serif 4', serif", sample: "Periodística fina" },
  { name: "Spectral", family: "'Spectral', serif", sample: "Elegante y amplia" },
  { name: "Frank Ruhl Libre", family: "'Frank Ruhl Libre', serif", sample: "Contraste moderno" },
  { name: "Domine", family: "'Domine', serif", sample: "Firme y cálida" },
  { name: "Cardo", family: "'Cardo', serif", sample: "Académica antigua" },
  { name: "Alegreya", family: "'Alegreya', serif", sample: "Humanista viva" },
  { name: "Vollkorn", family: "'Vollkorn', serif", sample: "Libro clásico" },
  { name: "Zilla Slab", family: "'Zilla Slab', serif", sample: "Slab suave" },
  { name: "Roboto Slab", family: "'Roboto Slab', serif", sample: "Slab geométrica" },
  { name: "Arvo", family: "'Arvo', serif", sample: "Slab robusta" },
  { name: "Old Standard TT", family: "'Old Standard TT', serif", sample: "Tradición rusa" },
  { name: "Prata", family: "'Prata', serif", sample: "Display femenina" },
  { name: "Cinzel", family: "'Cinzel', serif", sample: "Capitular romana" },
  { name: "DM Serif Display", family: "'DM Serif Display', serif", sample: "Títulos con carácter" },
  { name: "DM Serif Text", family: "'DM Serif Text', serif", sample: "Lectura con contraste" },
  { name: "Newsreader", family: "'Newsreader', serif", sample: "Periodismo actual" },
  { name: "Literata", family: "'Literata', serif", sample: "Lectura digital" },
  { name: "Inter", family: "'Inter', sans-serif", sample: "Interfaz nítida" },
  { name: "Roboto", family: "'Roboto', sans-serif", sample: "Neutral y versátil" },
  { name: "Open Sans", family: "'Open Sans', sans-serif", sample: "Amable y clara" },
  { name: "Lato", family: "'Lato', sans-serif", sample: "Sobria y redonda" },
  { name: "Raleway", family: "'Raleway', sans-serif", sample: "Elegante geométrica" },
  { name: "Work Sans", family: "'Work Sans', sans-serif", sample: "Compacta moderna" },
  { name: "Nunito", family: "'Nunito', sans-serif", sample: "Redondeada suave" },
  { name: "Rubik", family: "'Rubik', sans-serif", sample: "Ligera y actual" },
  { name: "Karla", family: "'Karla', sans-serif", sample: "Grotesca expresiva" },
  { name: "Quicksand", family: "'Quicksand', sans-serif", sample: "Redonda amable" },
  { name: "Barlow", family: "'Barlow', sans-serif", sample: "Semi-condensada" },
  { name: "Archivo", family: "'Archivo', sans-serif", sample: "Grotesca firme" },
  { name: "Manrope", family: "'Manrope', sans-serif", sample: "Minimalista" },
  { name: "Outfit", family: "'Outfit', sans-serif", sample: "Geométrica limpia" },
  { name: "Sora", family: "'Sora', sans-serif", sample: "Tecnológica" },
  { name: "Space Grotesk", family: "'Space Grotesk', sans-serif", sample: "Futurista" },
  { name: "DM Sans", family: "'DM Sans', sans-serif", sample: "Clara y geométrica" },
  { name: "Mulish", family: "'Mulish', sans-serif", sample: "Suave y legible" },
  { name: "Bebas Neue", family: "'Bebas Neue', sans-serif", sample: "Impacto en mayúsculas" },
  { name: "Anton", family: "'Anton', sans-serif", sample: "Titular contundente" },
  { name: "Oswald", family: "'Oswald', sans-serif", sample: "Condensada fuerte" },
  { name: "Pacifico", family: "'Pacifico', cursive", sample: "Pincel informal" },
  { name: "Dancing Script", family: "'Dancing Script', cursive", sample: "Caligrafía fluida" },
  { name: "Great Vibes", family: "'Great Vibes', cursive", sample: "Cursiva elegante" },
  { name: "Allura", family: "'Allura', cursive", sample: "Trazo delicado" },
  { name: "Alex Brush", family: "'Alex Brush', cursive", sample: "Brocha clásica" },
  { name: "Lobster", family: "'Lobster', cursive", sample: "Retro divertida" },
  { name: "Caveat", family: "'Caveat', cursive", sample: "Manuscrita casual" },
  { name: "Special Elite", family: "'Special Elite', monospace", sample: "Máquina de escribir" },
  { name: "JetBrains Mono", family: "'JetBrains Mono', monospace", sample: "Monoespaciada técnica" },
  { name: "Space Mono", family: "'Space Mono', monospace", sample: "Mono retro" },
  { name: "Amatic SC", family: "'Amatic SC', cursive", sample: "Manuscrita estrecha" },
  { name: "Sacramento", family: "'Sacramento', cursive", sample: "Firma vintage" },
  { name: "Parisienne", family: "'Parisienne', cursive", sample: "Cursiva romántica" },
  { name: "Satisfy", family: "'Satisfy', cursive", sample: "Script desenfadada" },
  { name: "Permanent Marker", family: "'Permanent Marker', cursive", sample: "Rotulador" },
];

function defaultTextTemplates() {
  const year = new Date().getFullYear();
  return [
    {
      id: "default-year",
      name: "Texto del año",
      title: T("Texto del año {year}", { year }),
      body: T("“Felices los que reconocen sus necesidades espirituales” (Mt 5:3)"),
      fontFamily: "'Playfair Display', serif",
      fontSize: 72,
      color: "#f5e6c8",
      align: "center",
      background: "#0b0b10",
      backgroundImage: "",
      bold: true,
      italic: false,
      autoYear: true,
      showTitle: false,
      showKicker: false,
    },
    {
      id: "default-bible",
      name: "Estilo biblia",
      title: T("Texto bíblico"),
      body: T("Escribe aquí el texto bíblico…"),
      fontFamily: "'EB Garamond', serif",
      fontSize: 54,
      color: "#f3e7c9",
      align: "center",
      background: "#090b10",
      backgroundImage: "",
      bold: false,
      italic: false,
      autoYear: false,
      showTitle: true,
      showKicker: false,
    },
    {
      id: "default-talk",
      name: "Discurso público",
      title: T("Discurso público"),
      body: T("Escribe aquí el título o el texto del discurso…"),
      fontFamily: "'Montserrat', sans-serif",
      fontSize: 44,
      color: "#ffffff",
      align: "center",
      background: "#151329",
      backgroundImage: "",
      bold: true,
      italic: false,
      autoYear: false,
      showTitle: true,
      showKicker: false,
    },
  ];
}

function migrateTextTemplates() {
  const defaults = defaultTextTemplates();
  const oldFamilies = [
    "Georgia, 'Times New Roman', serif",
    "'Times New Roman', Georgia, serif",
    "Inter, system-ui, sans-serif",
  ];
  let changed = false;
  for (const template of state.config.textTemplates) {
    const defaultTemplate = defaults.find((entry) => entry.id === template.id);
    if (defaultTemplate && oldFamilies.includes(template.fontFamily)) {
      template.fontFamily = defaultTemplate.fontFamily;
      template.showTitle = defaultTemplate.showTitle;
      template.showKicker = defaultTemplate.showKicker;
      changed = true;
    }
    if (typeof template.showTitle !== "boolean") {
      template.showTitle = template.id !== "default-year";
      changed = true;
    }
    if (typeof template.showKicker !== "boolean") {
      template.showKicker = false;
      changed = true;
    }
  }
  return changed;
}

function normalizeHex(value, fallback) {
  return /^#[0-9a-fA-F]{6}$/.test(String(value || "")) ? value : fallback;
}

function ensureTextTemplates() {
  if (!state.config) return;
  let changed = false;
  if (!Array.isArray(state.config.textTemplates) || !state.config.textTemplates.length) {
    state.config.textTemplates = defaultTextTemplates();
    changed = true;
  }
  if (migrateTextTemplates()) changed = true;
  if (!state.selectedTextId || !state.config.textTemplates.some((t) => t.id === state.selectedTextId)) {
    state.selectedTextId = state.config.textTemplates[0].id;
  }
  if (changed) persistTemplates(false);
  renderTextTemplateOptions();
}

const BUILTIN_TEMPLATE_NAMES = {
  "default-year": "Texto del año",
  "default-bible": "Estilo biblia",
  "default-talk": "Discurso público",
};

// Built-in template names are localized only for display; the stored Spanish
// name stays intact unless the operator actually edits the name field.
function templateDisplayName(template) {
  if (!template) return "";
  const key = BUILTIN_TEMPLATE_NAMES[template.id];
  if (key && (!template.name || template.name === key)) return T(key);
  return template.name || T("Plantilla");
}

function selectedTextTemplate() {
  return (state.config?.textTemplates || []).find((t) => t.id === state.selectedTextId) || null;
}

async function persistTemplates(showToastFlag = false) {
  if (!state.config) return;
  try {
    state.config = await invoke("save_config", { config: state.config });
    if (showToastFlag) toast(T("Plantilla guardada"));
  } catch (err) {
    toast(String(err));
  }
}

function templateStyle(template) {
  return {
    fontFamily: template.fontFamily || "",
    fontSize: Number(template.fontSize) || 48,
    color: template.color || "#ffffff",
    align: template.align || "center",
    background: template.background || "#0b0b10",
    backgroundImage: template.backgroundImage || "",
    bold: Boolean(template.bold),
    italic: Boolean(template.italic),
    showTitle: Boolean(template.showTitle),
    showKicker: Boolean(template.showKicker),
  };
}

function fontLabel(family) {
  const font = TEXT_FONTS.find((entry) => entry.family === family);
  if (font) return font.name;
  return String(family || "").split(",")[0].replace(/['"]/g, "").trim() || T("Elegir letra");
}

function updateFontButton(family) {
  const button = $("#text-font-button");
  if (!button) return;
  button.textContent = fontLabel(family);
  button.style.fontFamily = family || "inherit";
}

function scalePreviewFrame() {
  const wrapper = document.querySelector(".text-preview-frame");
  const frame = $("#text-preview-frame");
  if (!wrapper || !frame) return;
  const width = wrapper.clientWidth;
  if (!width) return;
  // WebKitGTK's page zoom shrinks an iframe's inner layout viewport by the
  // zoom factor. Compensate on the design canvas so the 1920x1080 preview
  // fills the whole frame at every interface scale (100 %, 125 %, ...).
  // WebKitGTK's page zoom shrinks an iframe's inner viewport by the zoom
  // factor and clips towards the top-left. Oversizing the iframe canvas by
  // the zoom factor and requesting it at the real figure aspect scale makes
  // the 1920x1080 preview fill the wrapper at every interface scale.
  const zoom = Math.max(0.5, currentUiScale / 100);
  frame.style.width = `${1920 * zoom}px`;
  frame.style.height = `${1080 * zoom}px`;
  frame.style.transform = `scale(${width / 1920})`;
}

function sendTextPreview() {
  const template = selectedTextTemplate();
  const frame = $("#text-preview-frame");
  if (!template || !frame || !frame.contentWindow) return;
  const payload = {
    kind: "text",
    title: template.title || "",
    body: template.body || "",
    style: templateStyle(template),
  };
  try {
    if (typeof frame.contentWindow.previewShow === "function") {
      frame.contentWindow.previewShow(payload);
      return;
    }
  } catch {
    /* fall through to postMessage */
  }
  frame.contentWindow.postMessage({ type: "preview", payload }, "*");
}

function renderFallbackPreview() {
  const template = selectedTextTemplate();
  const box = $("#text-preview-fallback");
  if (!template || !box) return;
  const kicker = $("#fallback-kicker");
  const title = $("#fallback-title");
  const body = $("#fallback-body");
  kicker.textContent = template.showKicker ? T("Texto") : "";
  kicker.style.display = template.showKicker ? "" : "none";
  title.textContent = template.showTitle ? (template.title || "") : "";
  title.style.display = template.showTitle ? "" : "none";
  body.textContent = template.body || "";
  box.style.background = template.backgroundImage
    ? `linear-gradient(rgba(0,0,0,.52), rgba(0,0,0,.52)), url("${assetUrl(template.backgroundImage)}") center/cover`
    : (template.background || "#0b0b10");
  box.style.fontFamily = template.fontFamily || "";
  box.style.textAlign = template.align || "center";
  kicker.style.color = template.showKicker ? (template.color || "#8fb3e8") : "";
  title.style.color = template.color || "#ffffff";
  body.style.color = template.color || "#ffffff";
  const size = Number(template.fontSize) || 48;
  title.style.fontSize = `${Math.max(14, Math.round(size * 0.5))}px`;
  body.style.fontSize = `${Math.max(12, Math.round(size * 0.35))}px`;
  body.style.fontWeight = template.bold ? "700" : "400";
  body.style.fontStyle = template.italic ? "italic" : "normal";
}

function ensurePreviewVisible() {
  const frame = $("#text-preview-frame");
  const fallback = $("#text-preview-fallback");
  if (!frame || !fallback) return;
  let ok = false;
  try {
    const doc = frame.contentDocument;
    ok = Boolean(doc && doc.body && !doc.body.classList.contains("mode-blank"));
  } catch {
    ok = false;
  }
  if (ok) {
    fallback.hidden = true;
  } else {
    renderFallbackPreview();
    fallback.hidden = false;
  }
}

function updateTextPreview() {
  const template = selectedTextTemplate();
  if (!template) return;
  const status = $("#text-status");
  if (status) {
    status.textContent = template.autoYear ? T("Se actualiza cada año desde WOL.") : "";
  }
  scalePreviewFrame();
  sendTextPreview();
  setTimeout(sendTextPreview, 120);
  setTimeout(ensurePreviewVisible, 1000);
}

function renderFontPicker() {
  const menu = $("#text-font-menu");
  if (!menu) return;
  menu.innerHTML = TEXT_FONTS.map(
    (font) =>
      `<button type="button" class="font-option" data-family="${esc(font.family)}" style="font-family:${esc(font.family)}">${esc(font.name)}<small>${esc(T(font.sample))}</small></button>`
  ).join("");
  $$("#text-font-menu .font-option").forEach((button) => {
    button.onclick = () => {
      const template = selectedTextTemplate();
      if (!template) return;
      template.fontFamily = button.dataset.family;
      updateFontButton(template.fontFamily);
      menu.hidden = true;
      updateTextPreview();
    };
  });
}

function renderTextTemplateOptions() {
  const select = $("#cfg-show-text-template");
  if (!select) return;
  const templates = state.config?.textTemplates || [];
  const current = state.config?.plantillaSalida || "default-year";
  select.innerHTML = templates
    .map((template) => `<option value="${esc(template.id)}">${esc(templateDisplayName(template))}</option>`)
    .join("");
  select.value = templates.some((template) => template.id === current)
    ? current
    : (templates[0]?.id || "");
}

function updateTalkProjectButton() {
  const button = $("#talk-project");
  if (!button) return;
  const active = state.projectedTemplateId === "default-talk";
  button.textContent = active ? T("Dejar de proyectar") : T("Proyectar discurso público");
  button.classList.toggle("primary", !active);
  button.classList.toggle("ghost", active);
}

function updateTextProjectButton() {
  const button = $("#text-project");
  if (button) {
    const active = Boolean(
      state.projectedTemplateId && state.projectedTemplateId === state.selectedTextId
    );
    button.textContent = active ? T("Dejar de proyectar") : T("Proyectar");
    button.classList.toggle("primary", !active);
    button.classList.toggle("ghost", active);
  }
  updateTalkProjectButton();
}

function loadTextTemplate(id) {
  const template = (state.config?.textTemplates || []).find((t) => t.id === id);
  if (!template) return;
  state.selectedTextId = template.id;
  if (template.autoYear && state.yearText) {
    template.title = T("Texto del año {year}", { year: state.yearText.year });
    template.body = state.yearText.text;
  }
  $$("#text-template-list .song-row").forEach((row) => {
    row.classList.toggle("selected", row.dataset.id === template.id);
  });
  $("#text-name").value = templateDisplayName(template);
  $("#text-title").value = template.title || "";
  $("#text-body").value = template.body || "";
  updateFontButton(template.fontFamily);
  $("#text-size").value = Number(template.fontSize) || 48;
  $("#text-color").value = normalizeHex(template.color, "#ffffff");
  $("#text-align").value = template.align || "center";
  $("#text-bg").value = normalizeHex(template.background, "#0b0b10");
  $("#text-bg-image").value = template.backgroundImage || "";
  $("#text-bold").checked = Boolean(template.bold);
  $("#text-italic").checked = Boolean(template.italic);
  $("#text-show-title").checked = Boolean(template.showTitle);
  $("#text-show-kicker").checked = Boolean(template.showKicker);
  updateTextPreview();
  updateTextProjectButton();
}

function renderTextTemplates() {
  ensureTextTemplates();
  const list = $("#text-template-list");
  if (!list) return;
  const templates = state.config?.textTemplates || [];
  list.innerHTML = templates
    .map((template) => {
      const selected = template.id === state.selectedTextId ? "selected" : "";
      const preview = (template.body || "").split("\n")[0].slice(0, 80);
      return `<div class="song-row ${selected}" data-id="${esc(template.id)}">
        <div class="song-num">T</div>
        <div style="min-width:0">
          <div class="song-name">${esc(templateDisplayName(template))}</div>
          <div class="song-sub">${esc(preview || T("Sin texto"))}</div>
        </div>
      </div>`;
    })
    .join("");
  $$("#text-template-list .song-row").forEach((row) => {
    row.onclick = () => loadTextTemplate(row.dataset.id);
  });
  loadTextTemplate(state.selectedTextId);
  renderTextTemplateOptions();
}

function syncTextEditor() {
  const template = selectedTextTemplate();
  if (!template) return;
  const nameInput = $("#text-name").value.trim();
  if (nameInput !== templateDisplayName(template)) {
    template.name = nameInput || T("Plantilla");
  }
  template.title = $("#text-title").value;
  template.body = $("#text-body").value;
  template.fontSize = Math.max(10, Number($("#text-size").value) || 48);
  template.color = $("#text-color").value || "#ffffff";
  template.align = $("#text-align").value || "center";
  template.background = $("#text-bg").value || "#0b0b10";
  template.backgroundImage = $("#text-bg-image").value.trim();
  template.bold = $("#text-bold").checked;
  template.italic = $("#text-italic").checked;
  template.showTitle = $("#text-show-title").checked;
  template.showKicker = $("#text-show-kicker").checked;
  updateTextPreview();
}

async function saveTextTemplate() {
  syncTextEditor();
  await persistTemplates(true);
  renderTextTemplates();
  if (state.view === "biblia") applyBibleRange();
  if (state.config?.mostrarTextoSalida && !state.projectedItem && !state.projectedTemplateId) {
    showIdleScreen().catch(() => {});
  }
}

function newTextTemplate() {
  ensureTextTemplates();
  const base = selectedTextTemplate() || defaultTextTemplates()[2];
  const template = {
    ...base,
    id: `custom-${Date.now()}`,
    name: T("Nueva plantilla"),
    title: T("Título"),
    body: "",
    autoYear: false,
  };
  state.config.textTemplates.push(template);
  state.selectedTextId = template.id;
  renderTextTemplates();
  persistTemplates(false);
  toast(T("Plantilla creada. Edita el texto y pulsa Guardar plantilla."));
}

async function deleteTextTemplate() {
  const template = selectedTextTemplate();
  if (!template) return;
  if (template.id.startsWith("default-")) {
    return toast(T("Las plantillas predeterminadas no se pueden eliminar"));
  }
  state.config.textTemplates = state.config.textTemplates.filter((t) => t.id !== template.id);
  state.selectedTextId = state.config.textTemplates[0]?.id || null;
  renderTextTemplates();
  await persistTemplates(true);
}

async function pickTextBackground() {
  if (!IS_TAURI) return toast(T("Disponible en la aplicación"));
  try {
    const selected = await invoke("plugin:dialog|open", {
      options: {
        title: T("Imagen de fondo"),
        multiple: false,
        directory: false,
        filters: [
          { name: T("Imágenes"), extensions: ["jpg", "jpeg", "png", "webp", "gif", "bmp"] },
        ],
      },
    });
    const path = Array.isArray(selected) ? selected[0] : selected;
    if (!path) return;
    $("#text-bg-image").value = path;
    syncTextEditor();
  } catch (err) {
    toast(String(err));
  }
}

async function projectPublicTalk() {
  ensureTextTemplates();
  const template = (state.config?.textTemplates || []).find(
    (entry) => entry.id === "default-talk"
  );
  if (!template) return toast(T("No se encontró la plantilla del discurso público"));
  if (state.projectedTemplateId === template.id) {
    await stopProjection();
    state.projectedTemplateId = null;
    updateTextProjectButton();
    return;
  }
  if (blockProjectionForAmbient()) return;
  try {
    await invoke("visor_show", {
      payload: {
        kind: "text",
        title: template.title || template.name,
        body: template.body || "",
        style: templateStyle(template),
      },
    });
    state.projectedTemplateId = template.id;
    state.projectedItem = null;
    clearBibleQueueProjection();
    updateProjectButton();
    updateTextProjectButton();
    toast(T("Texto proyectado"));
  } catch (err) {
    toast(String(err));
  }
}

async function projectTextTemplate() {
  const template = selectedTextTemplate();
  if (!template) return;
  syncTextEditor();
  if (state.projectedTemplateId === template.id) {
    await stopProjection();
    state.projectedTemplateId = null;
    updateTextProjectButton();
    return;
  }
  if (blockProjectionForAmbient()) return;
  try {
    await invoke("visor_show", {
      payload: {
        kind: "text",
        title: template.title || template.name,
        body: template.body || "",
        style: templateStyle(template),
      },
    });
    state.projectedTemplateId = template.id;
    state.projectedItem = null;
    clearBibleQueueProjection();
    updateProjectButton();
    updateTextProjectButton();
    toast(T("Texto proyectado"));
  } catch (err) {
    toast(String(err));
  }
}

async function loadYearText(showToastFlag = false) {
  try {
    const result = await invoke("year_text", {
      year: new Date().getFullYear(),
      language: state.config?.jwLanguage || "S",
    });
    state.yearText = result;
    const template = (state.config?.textTemplates || []).find((t) => t.id === "default-year");
    if (template && template.autoYear) {
      template.title = T("Texto del año {year}", { year: result.year });
      template.body = result.text;
      if (state.selectedTextId === template.id) loadTextTemplate(template.id);
      await persistTemplates(false);
    }
    if (showToastFlag) toast(T("Texto del año {year} actualizado", { year: result.year }));
    if (state.config?.mostrarTextoSalida && !state.projectedItem && !state.projectedTemplateId) {
      showIdleScreen().catch(() => {});
    }
  } catch (err) {
    if (showToastFlag) toast(String(err));
  }
}

async function importFiles() {
  if (!IS_TAURI) {
    toast(T("La importación está disponible en la aplicación"));
    return;
  }
  try {
    const selected = await invoke("plugin:dialog|open", {
      options: {
        title: T("Importar archivos adicionales"),
        multiple: true,
        directory: false,
        filters: [
          {
            name: "Multimedia",
            extensions: [
              "mp4", "mkv", "avi", "mov", "webm", "m4v", "wmv",
              "mp3", "m4a", "aac", "wav", "flac", "ogg", "opus",
              "jpg", "jpeg", "png", "webp", "gif", "bmp",
            ],
          },
          { name: T("Todos"), extensions: ["*"] },
        ],
      },
    });
    const paths = Array.isArray(selected) ? selected : (selected ? [selected] : []);
    if (!paths.length) return;
    const manifest = await invoke("import_files", { paths });
    state.meeting = manifest;
    // Imported files live in the midweek meeting manifest under Importados.
    state.group = "Entre semana";
    await rescan();
    renderMeetingSongs();
    refreshMeetingStatus();
    toast(T("Importados {count} archivo(s)", { count: paths.length }));
  } catch (err) {
    toast(String(err));
  }
}

function wire() {
  $("#search").oninput = (e) => { state.query = e.target.value; renderGrid(); };
  $("#song-search").oninput = renderSongs;
  $("#text-new").onclick = newTextTemplate;
  $("#text-save").onclick = saveTextTemplate;
  $("#text-delete").onclick = deleteTextTemplate;
  $("#text-project").onclick = projectTextTemplate;
  $("#talk-project").onclick = projectPublicTalk;
  $("#text-year-refresh").onclick = () => loadYearText(true);
  $("#text-bg-pick").onclick = pickTextBackground;
  $("#text-bg-clear").onclick = () => {
    $("#text-bg-image").value = "";
    syncTextEditor();
  };
  [
    "#text-name", "#text-title", "#text-body", "#text-size",
    "#text-color", "#text-align", "#text-bg", "#text-bg-image",
    "#text-bold", "#text-italic", "#text-show-title", "#text-show-kicker",
  ].forEach((selector) => {
    const element = $(selector);
    if (!element) return;
    element.addEventListener("input", syncTextEditor);
    element.addEventListener("change", syncTextEditor);
  });
  renderFontPicker();
  $("#text-font-button").onclick = () => {
    const menu = $("#text-font-menu");
    if (menu) menu.hidden = !menu.hidden;
  };
  const previewFrame = $("#text-preview-frame");
  if (previewFrame) {
    previewFrame.onload = () => {
      scalePreviewFrame();
      sendTextPreview();
      setTimeout(sendTextPreview, 120);
      setTimeout(ensurePreviewVisible, 800);
    };
  }
  const previewWrapper = document.querySelector(".text-preview-frame");
  if (previewWrapper && window.ResizeObserver) {
    new ResizeObserver(scalePreviewFrame).observe(previewWrapper);
  }
  window.addEventListener("resize", scalePreviewFrame);
  document.addEventListener("click", (event) => {
    const menu = $("#text-font-menu");
    if (!menu || menu.hidden) return;
    if (!menu.contains(event.target) && event.target.id !== "text-font-button") {
      menu.hidden = true;
    }
  });
  $("#btn-rescan").onclick = () => {
    window.location.reload();
  };
  const updateCheck = $("#btn-update-check");
  if (updateCheck) updateCheck.onclick = () => checkUpdater(true);
  const updateInstall = $("#btn-update-install");
  if (updateInstall) updateInstall.onclick = installUpdater;
  const updatePill = $("#update-pill");
  if (updatePill) updatePill.onclick = installUpdater;
  $("#btn-import").onclick = importFiles;
  $("#btn-save").onclick = saveSettings;
  $$(".settings-tab").forEach((button) => {
    button.onclick = () => setSettingsTab(button.dataset.settingsTab);
  });
  $("#btn-show-media").onclick = showMediaNow;
  $("#btn-sync-reunion").onclick = () => syncMeeting(false);
  $("#btn-show-crono").onclick = showCronoNow;
  $("#cfg-crono-size").oninput = () => {
    $("#crono-size-value").textContent = `${$("#cfg-crono-size").value} px`;
  };
  $("#cfg-dos-monitores").onchange = () => {
    applyMonitorLockUI($("#cfg-dos-monitores").value);
  };
  $("#cfg-show-text").onchange = () => applyMonitorLockUI();
  for (const id of ["#cfg-monitor-media", "#cfg-monitor-crono"]) {
    const select = $(id);
    if (select) select.onchange = () => applyMonitorLockUI();
  }
  const scaleSlider = $("#cfg-escala-interfaz");
  if (scaleSlider) {
    scaleSlider.oninput = () => {
      const pct = normalizeUiScale(scaleSlider.value);
      const output = $("#ui-scale-value");
      if (output) output.textContent = `${pct} %`;
      applyUiScale(pct);
    };
  }
  const scaleReset = $("#btn-ui-scale-reset");
  if (scaleReset) {
    scaleReset.onclick = () => {
      if (scaleSlider) scaleSlider.value = "100";
      const output = $("#ui-scale-value");
      if (output) output.textContent = "100 %";
      applyUiScale(100);
    };
  }
  $$(".path-browse").forEach((button) => {
    button.onclick = async () => {
      const input = document.getElementById(button.dataset.browse);
      if (!input) return;
      if (!IS_TAURI) return toast(T("Disponible en la aplicación"));
      try {
        const options = {
          title: button.dataset.title ? T(button.dataset.title) : T("Elegir carpeta"),
          directory: true,
          multiple: false,
        };
        const current = input.value.trim();
        if (current) options.defaultPath = current;
        const selected = await invoke("plugin:dialog|open", { options });
        const path = Array.isArray(selected) ? selected[0] : selected;
        if (path) input.value = path;
      } catch (err) {
        toast(String(err));
      }
    };
  });
  $("#jw-preset").onchange = () => applyJwPreset($("#jw-preset").value);
  $("#jw-query").onclick = queryJw;
  $("#jw-filter").oninput = renderJw;
  $("#jw-select-all").onclick = toggleAllJw;
  $("#jw-download").onclick = downloadJwSelected;
  $("#jw-quick-bible").onclick = () => {
    $("#jw-preset").value = "nwt|EPUB|";
    applyJwPreset("nwt|EPUB|");
    queryJw();
  };
  $("#jw-quick-songs").onclick = () => {
    $("#jw-preset").value = "sjjm|MP3|";
    applyJwPreset("sjjm|MP3|");
    queryJw();
  };
  const quickLanguage = $("#ui-language-select");
  if (quickLanguage) {
    quickLanguage.onchange = async () => {
      if (!state.config) return;
      const next = normalizeUiLanguage(quickLanguage.value);
      const previous = normalizeUiLanguage(state.config.idiomaInterfaz ?? currentUiLanguage);
      if (next === previous) return;
      const previousJw = String(state.config.jwLanguage || "S").toUpperCase();
      let nextJw = previousJw;
      if (next === "en" && previousJw === "S") nextJw = "E";
      else if (next === "es" && previousJw === "E") nextJw = "S";
      try {
        const saved = await invoke("save_config", {
          config: { ...state.config, idiomaInterfaz: next, jwLanguage: nextJw },
        });
        if (saved) state.config = saved;
        else {
          state.config.idiomaInterfaz = next;
          state.config.jwLanguage = nextJw;
        }
        applyUiLanguage(state.config.idiomaInterfaz ?? next, true);
        refreshContentLanguage(previousJw);
      } catch (err) {
        syncLanguageControls(previous);
        toast(String(err));
      }
    };
  }
  $("#bible-search").oninput = renderBibleBooks;
  $("#bible-range").oninput = applyBibleRange;
  $("#bible-range").onkeydown = (event) => {
    if (event.key === "Enter") {
      event.preventDefault();
      applyBibleRange();
    }
  };
  $("#bible-select-range").onclick = applyBibleRange;
  $("#bible-save-later").onclick = saveBibleReading;
  $("#bible-queue-project").onclick = projectBibleQueue;
  $("#btn-import-legacy").onclick = async () => {
    const dir = $("#cfg-legacy").value.trim();
    if (!dir) return toast(T("Escribe la carpeta de JMultimedia"));
    try {
      const profiles = await invoke("import_legacy_profiles", { dir });
      state.profiles = profiles;
      toast(plural(profiles.length, "perfil importado", "perfiles importados"));
    } catch (err) {
      toast(String(err));
    }
  };

  $("#crono-start").onclick = toggleCrono;
  $("#side-crono-start").onclick = toggleCrono;
  $("#crono-next").onclick = async () => { applyCrono(await invoke("crono_next")); };
  $("#crono-prev").onclick = async () => { applyCrono(await invoke("crono_prev")); };
  $("#side-crono-next").onclick = async () => { applyCrono(await invoke("crono_next")); };
  $("#side-crono-prev").onclick = async () => { applyCrono(await invoke("crono_prev")); };
  $("#assignment-add").onclick = () => {
    state.assignments.push({ name: T("Nueva parte"), seconds: 300, consejo: false });
    state.cronoStale = true;
    persistCronoAssignments();
    renderAssignments();
    syncCronoEngine();
  };

  wirePlayer();
  document.addEventListener("keydown", (e) => {
    if (e.target.matches("input, textarea, select")) return;
    if (e.code === "Space") { e.preventDefault(); togglePlay(); }
    if (e.key === "Escape") {
      state.projectedItem = null;
      updateProjectButton();
      invoke("visor_hide");
    }
    if (e.key === "F5") { e.preventDefault(); projectItem(state.selected); }
  });
}


/* ------------------------------------------------------------- jw.org */
// Language codes accepted by jw.org, labelled for the operator UI.
const JW_LANGUAGES = [
  ["S", "Español"], ["E", "Inglés"], ["T", "Portugués"], ["F", "Francés"],
  ["X", "Alemán"], ["I", "Italiano"], ["O", "Neerlandés"], ["U", "Ruso"],
  ["P", "Polaco"], ["G", "Griego"], ["M", "Rumano"], ["AN", "Catalán"],
  ["K", "Ucraniano"], ["Z", "Sueco"], ["D", "Danés"], ["N", "Noruego"],
  ["FI", "Finés"], ["B", "Checo"], ["V", "Eslovaco"], ["SV", "Esloveno"],
  ["C", "Croata"], ["BL", "Búlgaro"], ["H", "Húngaro"], ["TK", "Turco"],
  ["A", "Árabe"], ["Q", "Hebreo"], ["HI", "Hindi"], ["IN", "Indonesio"],
  ["SI", "Cingalés"], ["VT", "Vietnamita"], ["KO", "Coreano"], ["J", "Japonés"],
  ["CHS", "Chino simplificado"], ["CH", "Chino tradicional"], ["SW", "Suajili"],
  ["AF", "Afrikáans"], ["TG", "Tagalo"], ["CV", "Cebuano"], ["SA", "Waray"],
  ["IL", "Ilocano"], ["ST", "Sesotho"], ["AM", "Amárico"], ["BE", "Bengalí"],
  ["PR", "Persa"], ["GU", "Guyaratí"], ["KA", "Canarés"], ["MY", "Birmano"],
  ["MR", "Maratí"], ["NP", "Nepalí"], ["PJ", "Panyabí"], ["SN", "Shona"],
  ["TL", "Tamil"], ["TU", "Telugu"], ["UD", "Urdu"], ["ZU", "Zulú"],
];

function populateJwLanguageSelect(select, selected) {
  if (!select) return;
  const current = String(selected || select.value || "S").trim().toUpperCase() || "S";
  const entries = JW_LANGUAGES.map((entry) => entry.slice());
  if (!entries.some(([code]) => code === current)) entries.unshift([current, "Otro"]);
  select.innerHTML = entries
    .map(([code, name]) => `<option value="${esc(code)}">${esc(T(name))} (${esc(code)})</option>`)
    .join("");
  select.value = current;
}

function localizedJwLanguageName(code, fallback) {
  const current = String(code || "").trim().toUpperCase();
  const entry = JW_LANGUAGES.find(([candidate]) => candidate === current);
  if (entry) return T(entry[1]);
  return fallback || code || "";
}

function updateJwStatus() {
  const el = $("#jw-status");
  const result = state.jwResult;
  if (!el || !result) return;
  const count = Array.isArray(result.items) ? result.items.length : 0;
  el.textContent = `${plural(count, "archivo", "archivos")} · ${localizedJwLanguageName(result.language, result.languageName)}`;
}

const ISO_TO_JW = {
  es: "S", en: "E", pt: "T", fr: "F", de: "X", it: "I", nl: "O", ru: "U",
  pl: "P", el: "G", ro: "M", ca: "AN", uk: "K", sv: "Z", da: "D", no: "N",
  fi: "FI", cs: "B", sk: "V", sl: "SV", hr: "C", bg: "BL", hu: "H", tr: "TK",
  ar: "A", he: "Q", hi: "HI", id: "IN", th: "SI", vi: "VT", ko: "KO", ja: "J",
  zh: "CHS", "zh-hans": "CHS", "zh-hant": "CH", sw: "SW", af: "AF", tl: "TG",
  ceb: "CV", war: "SA", ilo: "IL", et: "ST", am: "AM", bn: "BE", fa: "PR",
  gu: "GU", kn: "KA", ml: "MY", mr: "MR", ne: "NP", pa: "PJ", si: "SN",
  ta: "TL", te: "TU", ur: "UD", zu: "ZU",
};

function jwCodeForProfile() {
  const profile = state.profiles[0];
  if (!profile) return "";
  const iso = String(profile.jwCode || profile.appCode || "").toLowerCase();
  return ISO_TO_JW[iso] || "";
}

function jwMonthIssue() {
  const now = new Date();
  return `${now.getFullYear()}${String(now.getMonth() + 1).padStart(2, "0")}`;
}

function jwMwbIssue() {
  const now = new Date();
  let month = now.getMonth() + 1;
  if (month % 2 === 0) month -= 1;
  return `${now.getFullYear()}${String(month).padStart(2, "0")}`;
}

async function initDownloads() {
  const code = state.config?.jwLanguage || jwCodeForProfile() || "S";
  populateJwLanguageSelect($("#jw-lang"), code);
  try {
    const dir = await invoke("default_download_dir");
    if (dir) $("#jw-dest").value = dir;
  } catch {
    /* no default folder */
  }
}

function applyJwPreset(value) {
  if (!value || value === "custom") return;
  const [publication, formats, issueKind] = value.split("|");
  $("#jw-pub").value = publication;
  $("#jw-formats").value = formats;
  $("#jw-issue").value =
    issueKind === "mwb" ? jwMwbIssue() : issueKind === "w" ? jwMonthIssue() : "";
}

async function queryJw() {
  const publication = $("#jw-pub").value.trim();
  const language = $("#jw-lang").value.trim().toUpperCase();
  const formats = $("#jw-formats")
    .value.split(",")
    .map((f) => f.trim())
    .filter(Boolean);
  const issue = $("#jw-issue").value.trim();
  if (!publication || !language || !formats.length) {
    return toast(T("Indica publicación, idioma y al menos un formato"));
  }
  $("#jw-status").textContent = T("Consultando jw.org…");
  $("#jw-query").disabled = true;
  try {
    const result = await invoke("jw_query", { publication, language, formats, issue });
    state.jwResult = result;
    state.jwSelected.clear();
    $("#jw-filter").value = "";
    $("#jw-result-title").textContent = `${result.title}${result.issue ? " · " + result.issue : ""}`;
    updateJwStatus();
    renderJw();
    toast(`jw.org: ${plural(result.items.length, "archivo encontrado", "archivos encontrados")}`);
  } catch (err) {
    $("#jw-status").textContent = String(err);
    toast(String(err));
  } finally {
    $("#jw-query").disabled = false;
  }
}

function jwDuration(seconds) {
  const total = Math.max(0, Math.round(seconds || 0));
  return `${Math.floor(total / 60)}:${String(total % 60).padStart(2, "0")}`;
}

function jwPreferredQuality() {
  const quality = String(state.config?.calidadDescargaMultimedia || "720p").trim().toLowerCase();
  return quality && quality !== "todas" && quality !== "auto" ? quality : "";
}

function jwIsVideoFormat(format) {
  return /^(mp4|webm|mkv|avi|mov|m4v)$/i.test(String(format || "").trim());
}

function jwItemAllowed(item) {
  // Hide audio-description variants unless the user asked for them.
  if (!state.config?.mostrarAudiodescripciones &&
      /audiodescrip|audio\s*descrip/i.test(item.title || "")) {
    return false;
  }
  // Video files: only the preferred quality.
  const quality = jwPreferredQuality();
  if (quality && jwIsVideoFormat(item.format)) {
    const label = String(item.label || "").trim().toLowerCase();
    if (label && label !== "0p" && label !== quality) return false;
  }
  return true;
}

function jwVisibleRows() {
  const result = state.jwResult;
  if (!result) return [];
  const query = ($("#jw-filter").value || "").trim().toLowerCase();
  return result.items
    .map((item, index) => ({ item, index }))
    .filter(({ item }) => {
      if (!jwItemAllowed(item)) return false;
      if (!query) return true;
      return (
        item.title.toLowerCase().includes(query) ||
        item.format.toLowerCase().includes(query) ||
        item.filename.toLowerCase().includes(query)
      );
    });
}

function renderJw() {
  const list = $("#jw-items");
  const result = state.jwResult;
  if (!result) return;
  const rows = jwVisibleRows();
  // Drop selections that the current quality/language filters hide.
  const visibleIndexes = new Set(rows.map(({ index }) => index));
  for (const index of Array.from(state.jwSelected)) {
    if (!visibleIndexes.has(index)) state.jwSelected.delete(index);
  }

  if (!rows.length) {
    list.innerHTML = `<div class="empty" style="padding:40px 0"><h3>${esc(T("Sin coincidencias"))}</h3></div>`;
  } else {
    list.innerHTML = rows
      .map(({ item, index }) => {
        const selected = state.jwSelected.has(index) ? "checked" : "";
        const sub = [item.filename, item.label && item.label !== "0p" ? item.label : ""]
          .filter(Boolean)
          .join(" · ");
        return `<label class="dl-row">
          <input type="checkbox" data-i="${index}" ${selected}>
          <div style="min-width:0">
            <div class="dl-title" title="${esc(item.title)}">${esc(item.title)}</div>
            <div class="dl-sub" title="${esc(sub)}">${esc(sub)}</div>
          </div>
          <span class="badge">${esc(item.format)}</span>
          <span class="dl-size">${fmtBytes(item.size)}</span>
          <span class="dl-dur">${item.duration ? jwDuration(item.duration) : ""}</span>
        </label>`;
      })
      .join("");
  }

  $$("#jw-items input[type=checkbox]").forEach((box) => {
    box.onchange = () => {
      const index = Number(box.dataset.i);
      if (box.checked) state.jwSelected.add(index);
      else state.jwSelected.delete(index);
      updateJwSummary();
    };
  });
  updateJwSummary();
}

function updateJwSummary() {
  const rows = jwVisibleRows();
  const visibleIndexes = new Set(rows.map(({ index }) => index));
  const selected = Array.from(state.jwSelected).filter((index) => visibleIndexes.has(index));
  const items = state.jwResult?.items || [];
  const total = selected.reduce((sum, index) => sum + (items[index]?.size || 0), 0);
  $("#jw-summary").textContent = T("{selected} de {total} seleccionados · {size}", {
    selected: selected.length,
    total: rows.length,
    size: fmtBytes(total),
  });
}

function toggleAllJw() {
  const rows = jwVisibleRows();
  if (!rows.length) return;
  if (rows.every(({ index }) => state.jwSelected.has(index))) {
    rows.forEach(({ index }) => state.jwSelected.delete(index));
  } else {
    rows.forEach(({ index }) => state.jwSelected.add(index));
  }
  renderJw();
}

function onJwProgress(progress) {
  const row = document.getElementById(progress.id);
  if (!row) return;
  const bar = row.querySelector(".progress");
  const fill = bar?.querySelector("i");
  const stateEl = row.querySelector(".queue-state");
  const total = progress.total || 0;
  const percent = total ? Math.min(100, Math.round((progress.received / total) * 100)) : 0;
  if (fill) fill.style.width = `${percent}%`;
  if (progress.done) {
    bar?.classList.add(progress.error ? "error" : "done");
    if (stateEl) stateEl.textContent = progress.error ? T("Error") : T("Completado");
  } else if (stateEl) {
    stateEl.textContent = `${percent}% · ${fmtBytes(progress.received)}`;
  }
}

function addQueueRow(id, item) {
  const row = document.createElement("div");
  row.className = "queue-row";
  row.id = id;
  row.innerHTML = `
    <div style="min-width:0">
      <div class="queue-title" title="${esc(item.title)}">${esc(item.title)}</div>
      <div class="queue-sub">${esc(item.filename)}</div>
    </div>
    <div class="progress"><i></i></div>
    <div class="queue-state">${esc(T("En cola"))}</div>`;
  $("#jw-queue").appendChild(row);
  return row;
}

async function downloadJwSelected() {
  if (state.jwDownloading) return toast(T("Ya hay descargas en curso"));
  const items = state.jwResult?.items || [];
  const selected = Array.from(state.jwSelected).sort((a, b) => a - b);
  if (!selected.length) return toast(T("Selecciona al menos un archivo"));
  const folder = $("#jw-dest").value.trim();
  if (!folder) return toast(T("Indica una carpeta de descarga"));
  const total = selected.reduce((sum, index) => sum + (items[index]?.size || 0), 0);
  if (selected.length > 20 || total > 800 * 1024 * 1024) {
    const prompt = T("Vas a descargar {count} archivos ({size}). ¿Continuar?", {
      count: selected.length,
      size: fmtBytes(total),
    });
    if (!confirm(prompt)) {
      return;
    }
  }

  const panel = $("#jw-queue-panel");
  const button = $("#jw-download");
  panel.hidden = false;
  $("#jw-queue").innerHTML = "";
  state.jwDownloading = true;
  button.disabled = true;
  let completed = 0;
  let failed = 0;

  try {
    for (const index of selected) {
      const item = items[index];
      if (!item) continue;
      const id = `jw-${Date.now()}-${index}`;
      addQueueRow(id, item);
      try {
        await invoke("jw_download", {
          url: item.url,
          folder,
          filename: item.filename,
          expectedSize: item.size,
          id,
        });
        const row = document.getElementById(id);
        row?.querySelector(".progress")?.classList.add("done");
        if (row) row.querySelector(".queue-state").textContent = T("Completado");
        completed += 1;
      } catch (err) {
        const row = document.getElementById(id);
        row?.querySelector(".progress")?.classList.add("error");
        if (row) row.querySelector(".queue-state").textContent = String(err);
        failed += 1;
      }
    }
  } finally {
    state.jwDownloading = false;
    button.disabled = false;
  }
  let message = plural(completed, "archivo descargado", "archivos descargados");
  if (failed) message += T(", {count} con error", { count: failed });
  toast(message);
}

/* ----------------------------------------------------------------- mock */
const DEMO_CONFIG = {
  carpetaCanciones: "~/Música/Canciones", carpetaMusica: "~/Música/Ambiente",
  carpetaMultimedia: "~/Videos/Reunión", carpetaJwLibraryVideos: "", carpetaJwLibraryAudios: "",
  carpetaGrabacion: "", serverPuerto: 1914, serverToken: "2414", cronoWeb: true,
  cronoProgresivo: true, mostrarDesfase: true, mostrarNumCancion: true,
  mostrarDuplicarPantalla: false, monitorMultimedia: 1, monitorCrono: 1, volumen: 80, colorFuente2: "#FFD166",
  salidaConDosMonitores: "multimedia", verMultimediaEnCrono: false, escalaInterfaz: 100,
  idiomaInterfaz: "es",
  carpetaDescargas: "~/Descargas/JW Multimedia", jwLanguage: "S",
  biblia: { epubPath: "" },
};

function demoItem(stem, ext, kind, group) {
  return { path: `/demo/${stem}.${ext}`, name: `${stem}.${ext}`, stem, extension: ext, kind, size: 4_200_000, modifiedMs: 0, group };
}

const DEMO_ITEMS = [
  demoItem("001 - Cantemos a Jehová", "txt", "document", "Canciones"),
  demoItem("002 - Jehová es mi fuerza", "txt", "document", "Canciones"),
  demoItem("003 - Gracias, Jehová", "txt", "document", "Canciones"),
  demoItem("Canción 001", "mp3", "audio", "Canciones"),
  demoItem("Conoce bien a Dios", "mp4", "video", "Multimedia"),
  demoItem("Fondo Biblia 1", "jpg", "image", "Multimedia"),
  demoItem("Fondo Reunión", "png", "image", "Multimedia"),
  demoItem("Discurso sin título", "JPG", "image", "Multimedia"),
  demoItem("Vídeo JW Library 2026", "mp4", "video", "Videos JW Library"),
];

let mockStart = null;
function mockInvoke(cmd, args = {}) {
  switch (cmd) {
    case "get_config": return Promise.resolve({ ...DEMO_CONFIG });
    case "save_config": return Promise.resolve(args.config);
    case "set_ui_scale": return Promise.resolve(args.percent);
    case "get_base_dir": return Promise.resolve("~");
    case "load_profiles": return Promise.resolve([
      { id: 1, nombre: "Español", archivo: "español.txt", jwCode: "es", appCode: "es" },
      { id: 1, nombre: "English", archivo: "english.txt", jwCode: "en", appCode: "en" },
    ]);
    case "scan_library": {
      const groups = {};
      DEMO_ITEMS.forEach((i) => (groups[i.group] = (groups[i.group] || 0) + 1));
      return Promise.resolve({ items: DEMO_ITEMS, groups, warnings: [] });
    }
    case "read_song": {
      const stem = args.path.split("/").pop().replace(".txt", "");
      return Promise.resolve({
        path: args.path, number: (stem.match(/^(\d+)/) || [])[1] || null,
        title: stem.replace(/^\d+\s*-\s*/, ""),
        body: "1\nJehová es mi fuerza y mi escudo,\nen él confío de corazón.\n\n2\nCantaré sus alabanzas\nmientras tenga voz y razón.",
      });
    }
    case "crono_load": { mockStart = null; return Promise.resolve(mockSnap(args.assignments, false)); }
    case "crono_start": { mockStart = mockStart || Date.now(); return Promise.resolve(mockSnap(args.assignments, true)); }
    case "crono_stop": return Promise.resolve(mockSnap(null, false));
    case "crono_reset": { mockStart = null; return Promise.resolve(mockSnap(null, false)); }
    case "crono_next": return Promise.resolve(mockSnap(null, false, 1));
    case "crono_prev": return Promise.resolve(mockSnap(null, false, -1));
    case "crono_snapshot": return Promise.resolve(mockSnap(null, Boolean(mockStart)));
    case "visor_show": case "visor_hide": case "visor_command": case "visor_report_time": return Promise.resolve();
    case "remote_status": return Promise.resolve({ running: true, port: 1914, url: "http://localhost:1914/" });
    case "list_monitors":
      return Promise.resolve([
        { index: 1, name: "eDP-1", width: 1920, height: 1080 },
        { index: 2, name: "HDMI-1", width: 1280, height: 720 },
      ]);
    case "crono_hide": return Promise.resolve();
    case "open_external": return Promise.resolve();
    case "video_poster": return Promise.resolve(null);
    case "video_metadata": return Promise.resolve({});
    case "song_catalog": return Promise.resolve({ "164": "164. Confiar en ti" });
    case "meeting_manifest": return Promise.resolve(null);
    case "weekend_manifest": return Promise.resolve(null);
    case "meeting_sync": return Promise.resolve({ issue: "202611", language: "S", updated: Math.floor(Date.now() / 1000), items: [] });
    case "weekend_sync": return Promise.resolve({ issue: "202610", language: "S", updated: Math.floor(Date.now() / 1000), items: [] });
    case "import_files": return Promise.resolve(state.meeting || { issue: "202611", week: "Importados", language: "S", updated: Math.floor(Date.now() / 1000), items: [] });
    case "default_download_dir": return Promise.resolve("/home/jared/Descargas/JW Multimedia");
    case "random_ambient_track": return Promise.resolve({ path: "/demo/sjjm_S_128.mp4", title: "Música ambiente" });
    case "updater_status":
      return Promise.resolve({
        currentVersion: "0.1.1",
        latestVersion: "0.1.1",
        available: false,
        checking: false,
        downloading: false,
        installing: false,
        progress: 0,
        message: "",
        releaseUrl: "",
        assetName: "",
        assetUrl: "",
        assetDigest: "",
        latestCommit: "",
        currentCommit: "",
        commitChanged: false,
        error: "",
      });
    case "updater_check": return invoke("updater_status");
    case "updater_install": return invoke("updater_status");
    case "jw_query":
      return Promise.resolve({
        title: "La Biblia. Traducción del Nuevo Mundo (demo)",
        publication: "nwt",
        issue: "",
        language: "S",
        languageName: "español",
        formats: ["EPUB", "MP3"],
        items: [
          { title: "La Biblia (EPUB)", format: "EPUB", url: "https://example.invalid/nwt_S.epub", size: 14945282, label: "0p", track: 0, duration: 0, mimetype: "application/epub+zip", filename: "nwt_S.epub" },
          { title: "Génesis - Capítulo 1", format: "MP3", url: "https://example.invalid/nwt_01_Ge_S_01.mp3", size: 2666147, label: "0p", track: 1, duration: 328, mimetype: "audio/mpeg", filename: "nwt_01_Ge_S_01.mp3" },
          { title: "2. Tu nombre es Jehová", format: "MP3", url: "https://example.invalid/sjjm_S_002.mp3", size: 6257555, label: "0p", track: 2, duration: 176.2, mimetype: "audio/mpeg", filename: "sjjm_S_002.mp3" },
        ],
      });
    case "jw_download":
      return new Promise((resolve) => setTimeout(() => resolve(args.folder + "/" + args.filename), 900));
    case "open_list": return Promise.resolve({ format: "lines", entries: ["Uno.mp4", "Dos.jpg"], warnings: [] });
    case "ensure_bible":
      return mockInvoke("open_bible", { path: "/demo/biblia/nwt_S.epub" });
    case "open_bible":
      return Promise.resolve({
        path: args.path,
        title: "Santa Biblia (demo)",
        spineLen: 2,
        hasNavigation: true,
        toc: [
          { title: "Juan", display: "Biblia · Juan", href: "OEBPS/juan1.xhtml", anchor: "", level: 2 },
          { title: "Capítulo 3", display: "Biblia · Juan · Capítulo 3", href: "OEBPS/juan3.xhtml", anchor: "", level: 3 },
          { title: "Capítulo 4", display: "Biblia · Juan · Capítulo 4", href: "OEBPS/juan4.xhtml", anchor: "", level: 3 },
        ],
      });
    case "bible_read": {
      const verses = [
        { number: 16, text: "Porque tanto amó Dios al mundo que dio a su Hijo unigénito." },
        { number: 17, text: "Porque Dios no envió a su Hijo al mundo para juzgar al mundo." },
        { number: 18, text: "El que ejerce fe en él no será juzgado." },
      ];
      return Promise.resolve({
        href: args.href,
        title: args.href.includes("juan3") ? "Juan 3" : "Juan 1",
        paragraphs: verses.map((v) => v.text),
        verses,
        text: verses.map((v) => `${v.number} ${v.text}`).join("\n"),
      });
    }
    case "import_legacy_profiles":
      return Promise.resolve([
        { id: 1, nombre: "Español", archivo: "español.txt", jwCode: "es", appCode: "es" },
        { id: 1, nombre: "English", archivo: "english.txt", jwCode: "en", appCode: "en" },
      ]);
    default: return Promise.reject(new Error(`mock: ${cmd}`));
  }
}

let mockIndex = 0;
function mockSnap(assignments, running, delta = 0) {
  if (assignments) mockIndex = 0;
  const list = state.assignments.length ? state.assignments : DEFAULT_ASSIGNMENTS;
  mockIndex = Math.min(Math.max(0, mockIndex + delta), list.length - 1);
  const a = list[mockIndex];
  const elapsed = running && mockStart ? (Date.now() - mockStart) / 1000 : 0;
  const remaining = Math.max(-60, a.seconds - elapsed);
  const over = remaining < 0;
  return {
    P: a.consejo ? 2 : 1, CS: mockIndex,
    C: fmt(Math.abs(remaining)), H: new Date().toTimeString().slice(0, 5),
    D: (over ? "+" : "-") + fmt(Math.abs(remaining)), I: "",
    C1: "#FFFFFF", C2: "#101014", running, currentName: a.name,
    remainingSeconds: remaining, progress: Math.min(1, elapsed / a.seconds),
  };
}

/* ------------------------------------------------------------------ go */
wire();
boot().catch((err) => {
  console.error(err);
  document.body.dataset.bootError = String(err);
  const message = T("Error al iniciar: {error}", { error: String(err) });
  const summary = $("#library-summary");
  if (summary) summary.textContent = message;
  toast(message);
});
