const TAURI = window.__TAURI__;
const IS_TAURI = Boolean(TAURI && TAURI.event);
const assetUrl = TAURI && TAURI.core ? TAURI.core.convertFileSrc : (p) => p;
const $ = (s) => document.querySelector(s);
const T = (key, vars) => (window.tr ? window.tr(key, vars) : String(key ?? ""));
const PREVIEW =
  new URLSearchParams(location.search).has("preview") || window.self !== window.top;
let ROLE = "media";
let WINDOW_LABEL = "";
try {
  WINDOW_LABEL = TAURI.window.getCurrentWindow().label || "";
  ROLE = WINDOW_LABEL === "visor-crono" ? "crono" : "media";
} catch {
  ROLE = new URLSearchParams(location.search).get("role") || "media";
}
if (!WINDOW_LABEL) WINDOW_LABEL = ROLE === "crono" ? "visor-crono" : "visor";

const body = document.body;
const IS_CRONO = ROLE === "crono";
let MIRROR_MEDIA = false;
let MIRROR_PRIMARY = false;
let MIRROR_SHOWING = false;
let visorConfig = null;
let timerSizePx = 0;
let lastTimerKey = "";
let lastVideoPath = "";
let lastReportTime = 0;
let freezeToken = 0;
let currentPayloadKey = "";
let pendingPayloadKey = "";
let payloadToken = 0;
let lyricsKickerKey = "";
let visorLanguage = "es";

function formatWallClock(date) {
  return [date.getHours(), date.getMinutes(), date.getSeconds()]
    .map((value) => String(value).padStart(2, "0"))
    .join(":");
}

function updateWallClock() {
  const element = $("#crono-wallclock");
  if (!element) return;
  element.textContent = formatWallClock(new Date());
}

if (IS_CRONO) {
  updateWallClock();
  setInterval(updateWallClock, 1000);
}

function applyVisorLanguage(value) {
  const next = window.JWM_I18N?.normalize
    ? window.JWM_I18N.normalize(value)
    : String(value || "").trim().toLowerCase().startsWith("en") ? "en" : "es";
  window.JWM_I18N?.setLanguage?.(next);
  document.documentElement.lang = next;
  visorLanguage = next;
  if (lyricsKickerKey) {
    const kicker = $("#kicker");
    if (kicker) kicker.textContent = T(lyricsKickerKey);
  }
  if (lastSnap && (body.classList.contains("mode-timer") || mirrorActive())) {
    renderTimer(lastSnap);
  }
  return next;
}

function mirrorActive() {
  return IS_CRONO && MIRROR_MEDIA;
}

function mirrorShowing() {
  return mirrorActive() && MIRROR_SHOWING;
}

function primaryPlayback() {
  return !IS_CRONO || !MIRROR_MEDIA || !MIRROR_SHOWING || MIRROR_PRIMARY;
}

function applyMirrorClasses() {
  body.classList.toggle("mirror", mirrorActive());
  body.classList.toggle("mirror-show", mirrorShowing());
  body.classList.toggle("mirror-secondary", mirrorShowing() && !MIRROR_PRIMARY);
}

function reportTime(force = false) {
  if (!IS_TAURI || !body.classList.contains("mode-video")) return;
  if (mirrorShowing() && !MIRROR_PRIMARY) return;
  const video = $("#video");
  const now = performance.now();
  if (!force && now - lastReportTime < 200) return;
  lastReportTime = now;
  TAURI.core.invoke("visor_report_time", {
    report: {
      source: WINDOW_LABEL,
      path: lastVideoPath || "",
      currentTime: video.currentTime || 0,
      duration: video.duration || 0,
      paused: video.paused,
      ended: video.ended,
    },
  }).catch(() => {});
}

function enter(element) {
  if (!element || PREVIEW) return;
  element.classList.remove("enter");
  void element.offsetWidth;
  element.classList.add("enter");
}

function showCronoMedia(payload) {
  const background = $("#crono-bg");
  if (!background) return;
  if (payload.kind === "image" && payload.path) {
    background.classList.remove("poster");
    background.src = assetUrl(payload.path);
    background.classList.add("visible");
  } else if (payload.kind === "video" && payload.poster) {
    background.classList.add("poster");
    background.src = assetUrl(payload.poster);
    background.classList.add("visible");
  } else {
    background.classList.remove("visible", "poster");
    background.removeAttribute("src");
  }
}

function setMirrorPrimary(primary) {
  MIRROR_PRIMARY = Boolean(primary);
  applyMirrorClasses();
  const video = $("#video");
  if (video && mirrorShowing() && body.classList.contains("mode-video")) {
    video.muted = !MIRROR_PRIMARY;
    if (MIRROR_PRIMARY && video.paused) video.play().catch(() => {});
    reportTime(true);
  }
}

function isIdlePayload(payload) {
  return Boolean(payload) && (payload.idle === true || payload.kind === "idle");
}

function clearMirrorContent() {
  if (!IS_CRONO) return;
  MIRROR_SHOWING = false;
  MIRROR_PRIMARY = false;
  currentPayloadKey = "";
  pendingPayloadKey = "";
  payloadToken++;
  const fade = $("#fade");
  if (fade) fade.classList.remove("show");
  setMode("timer");
  if (lastSnap) renderTimer(lastSnap);
  else refreshSnapshot();
}

async function syncMirrorMedia(force = false) {
  if (!IS_TAURI || !mirrorActive()) return;
  try {
    const media = await TAURI.core.invoke("visor_current", { label: "visor" });
    if (!media || media.kind === "countdown" || isIdlePayload(media)) {
      clearMirrorContent();
      return;
    }
    if (typeof media.mirrorAudio === "boolean") {
      MIRROR_PRIMARY = media.mirrorAudio;
    }
    MIRROR_SHOWING = true;
    applyMirrorClasses();
    if (force && payloadKey(media) === currentPayloadKey) {
      applyPayload(media);
    } else {
      show(media);
    }
  } catch {
    clearMirrorContent();
  }
}

async function setMirror(enabled) {
  if (!IS_CRONO) return;
  const next = Boolean(enabled);
  if (next === MIRROR_MEDIA) {
    applyMirrorClasses();
    return;
  }
  MIRROR_MEDIA = next;
  if (MIRROR_MEDIA) {
    applyMirrorClasses();
    await syncMirrorMedia(true);
    refreshSnapshot();
  } else {
    MIRROR_SHOWING = false;
    MIRROR_PRIMARY = false;
    applyMirrorClasses();
    setMode("timer");
    if (lastSnap) renderTimer(lastSnap);
    else refreshSnapshot();
  }
}

function resetTextStyle() {
  const lyrics = $("#lyrics");
  if (!lyrics) return;
  lyrics.style.fontFamily = "";
  lyrics.style.textAlign = "";
  const kicker = $("#kicker");
  if (kicker) kicker.style.display = "";
  for (const element of [$("#song-title"), $("#song-body")]) {
    if (!element) continue;
    element.style.display = "";
    element.style.color = "";
    element.style.fontSize = "";
    element.style.fontWeight = "";
    element.style.fontStyle = "";
    element.style.textAlign = "";
  }
  document.body.style.background = "";
  const background = $("#bg");
  if (background) background.style.opacity = "";
  body.classList.remove("text-bg");
}

function applyTextStyle(style) {
  if (!style) return;
  const lyrics = $("#lyrics");
  const title = $("#song-title");
  const bodyText = $("#song-body");
  const kicker = $("#kicker");
  if (!lyrics || !title || !bodyText) return;
  if (kicker) kicker.style.display = style.showKicker === false ? "none" : "";
  title.style.display = style.showTitle === false ? "none" : "";
  if (style.fontFamily) lyrics.style.fontFamily = style.fontFamily;
  if (style.align) {
    lyrics.style.textAlign = style.align;
    title.style.textAlign = style.align;
    bodyText.style.textAlign = style.align;
  }
  if (style.color) {
    title.style.color = style.color;
    bodyText.style.color = style.color;
  }
  const size = Number(style.fontSize) || 0;
  if (size > 0) {
    bodyText.style.fontSize = `${size}px`;
    title.style.fontSize = `${Math.round(size * 1.35)}px`;
  }
  if (style.bold) {
    bodyText.style.fontWeight = "700";
    title.style.fontWeight = "800";
  }
  if (style.italic) {
    bodyText.style.fontStyle = "italic";
  }
  if (style.backgroundImage) {
    const background = $("#bg");
    if (background) {
      background.src = assetUrl(style.backgroundImage);
      background.classList.add("visible");
    }
    body.classList.add("text-bg");
  }
  if (style.background) {
    document.body.style.background = style.background;
  }
}

function setMode(mode) {
  const timerOver = body.classList.contains("timer-over");
  body.className = `mode-${mode}`;
  if (timerOver) body.classList.add("timer-over");
  applyMirrorClasses();
  body.classList.remove("video-error");
  resetTextStyle();
  if (mode !== "video") {
    const video = $("#video");
    video.pause();
    video.removeAttribute("src");
    video.load();
    lastVideoPath = "";
    const canvas = $("#freeze");
    if (canvas) {
      freezeToken++;
      canvas.classList.remove("show");
    }
  }
  if (mode !== "image") {
    $("#bg").classList.remove("visible");
    $("#bg").removeAttribute("src");
  }
}

function fitLyrics(pre) {
  $("#lyrics").classList.remove("long", "verylong");
  const len = pre.textContent.length;
  if (len > 900) $("#lyrics").classList.add("verylong");
  else if (len > 420) $("#lyrics").classList.add("long");
}

function payloadKey(payload) {
  return [
    payload.kind || "",
    payload.path || "",
    payload.title || "",
    payload.body ? payload.body.length : 0,
    payload.cronSize || "",
    payload.background || "",
    payload.style ? JSON.stringify(payload.style) : "",
  ].join("|");
}

function show(payload) {
  if (!payload || !payload.kind) return;
  const key = payloadKey(payload);
  if (key === currentPayloadKey || key === pendingPayloadKey) return;
  if (PREVIEW) {
    applyPayload(payload);
    currentPayloadKey = key;
    return;
  }
  pendingPayloadKey = key;
  const token = ++payloadToken;
  const fade = $("#fade");
  if (!fade) {
    applyPayload(payload);
    currentPayloadKey = key;
    pendingPayloadKey = "";
    return;
  }
  fade.classList.add("show");
  setTimeout(() => {
    if (token !== payloadToken) return;
    applyPayload(payload);
    currentPayloadKey = key;
    pendingPayloadKey = "";
    requestAnimationFrame(() => requestAnimationFrame(() => {
      if (token === payloadToken) fade.classList.remove("show");
    }));
  }, 260);
}

function clampTimerSize(size) {
  return Math.min(400, Math.max(32, Math.round(Number(size) || 64)));
}

function setTimerSize(size) {
  const next = clampTimerSize(size);
  timerSizePx = next;
  document.documentElement.style.setProperty("--timer-size", `${next}px`);
}

function currentTimerSize() {
  if (timerSizePx) return timerSizePx;
  const style = getComputedStyle(document.documentElement).getPropertyValue("--timer-size");
  const parsed = Number.parseInt(style, 10);
  if (Number.isFinite(parsed) && parsed > 0) return parsed;
  return clampTimerSize(visorConfig?.cuentaAtras?.cronoSize ?? 64);
}

let timerSizeSaveTimer = 0;
function persistTimerSize(size) {
  clearTimeout(timerSizeSaveTimer);
  timerSizeSaveTimer = setTimeout(() => {
    if (!IS_TAURI) return;
    TAURI.core.invoke("crono_set_size", { size }).catch(() => {});
  }, 160);
}

function applyPayload(payload) {
  if (!payload || !payload.kind) return;
  switch (payload.kind) {
    case "blank":
      setMode("blank");
      break;
    case "idle":
      setMode("idle");
      enter($("#idle"));
      break;
    case "image":
      setMode("image");
      if (payload.background) {
        $("#bg").src = assetUrl(payload.background);
        $("#bg").classList.add("visible");
      }
      if (payload.path) {
        $("#bg").src = assetUrl(payload.path);
        $("#bg").classList.add("visible");
      }
      break;
    case "video": {
      const video = $("#video");
      if (typeof payload.volume === "number" && !isNaN(payload.volume)) {
        video.volume = Math.max(0, Math.min(1, payload.volume));
      }
      video.muted = mirrorShowing() && !MIRROR_PRIMARY;

      // If this exact video is already loaded and active, ensure playing and avoid restarting
      if (body.classList.contains("mode-video") && lastVideoPath === payload.path && video.src) {
        if (video.paused) {
          video.play().catch(() => {});
        }
        break;
      }

      setMode("video");
      video.muted = mirrorShowing() && !MIRROR_PRIMARY;
      lastVideoPath = payload.path || "";
      let finished = false;
      const finish = () => {
        if (finished) return;
        finished = true;
        reportTime(true);
        if (IS_TAURI && primaryPlayback()) TAURI.core.invoke("video_ended").catch(() => {});
      };
      video.onended = finish;
      video.ontimeupdate = () => {
        reportTime();
        if (video.duration && video.currentTime >= video.duration - 0.2) finish();
      };
      video.onplay = () => reportTime(true);
      video.onpause = () => reportTime(true);
      video.onseeked = () => {
        reportTime(true);
        hideFreeze();
      };
      video.onplaying = () => hideFreeze();
      video.onerror = () => {
        if (!lastVideoPath || !primaryPlayback()) return;
        body.classList.add("video-error");
        if (IS_TAURI && lastVideoPath) {
          TAURI.core.invoke("video_failed", { path: lastVideoPath }).catch(() => {});
        }
      };
      video.src = assetUrl(payload.path);
      video.autoplay = true;
      video.controls = false;
      video.play().catch((err) => {
        console.warn("Visor video autoplay error:", err);
      });
      break;
    }
    case "song":
      setMode("lyrics");
      lyricsKickerKey = payload.title && /^\d/.test(payload.title) ? "Canción" : "Lectura";
      $("#kicker").textContent = T(lyricsKickerKey);
      $("#song-title").textContent = payload.title || "";
      $("#song-body").textContent = payload.body || "";
      $("#kicker").style.color = payload.accent || "#9db8e8";
      fitLyrics($("#song-body"));
      applyTextStyle(payload.style);
      enter($("#lyrics"));
      break;
    case "text":
      setMode("lyrics");
      lyricsKickerKey = "Texto";
      $("#kicker").textContent = T(lyricsKickerKey);
      $("#song-title").textContent = payload.title || "";
      $("#song-body").textContent = payload.body || "";
      fitLyrics($("#song-body"));
      applyTextStyle(payload.style);
      enter($("#lyrics"));
      break;
    case "countdown":
      if (mirrorActive()) {
        if (payload.cronoSize) {
          setTimerSize(payload.cronoSize);
        }
        refreshSnapshot();
        syncMirrorMedia(true);
        break;
      }
      setMode("timer");
      if (payload.cronoSize) {
        setTimerSize(payload.cronoSize);
      }
      if (lastSnap) renderTimer(lastSnap);
      enter($("#timer"));
      refreshSnapshot();
      break;
  }
}

let lastSnap = null;
async function refreshSnapshot() {
  if (!IS_TAURI) return;
  try {
    const snap = await TAURI.core.invoke("crono_snapshot");
    lastSnap = snap;
    if (body.classList.contains("mode-timer") || mirrorActive()) renderTimer(snap);
  } catch {
    /* keep the last frame */
  }
}

function renderTimer(snap) {
  const key = `${snap.CS}:${snap.currentName}`;
  if (key !== lastTimerKey) {
    lastTimerKey = key;
    enter($("#timer"));
  }
  $("#timer-value").textContent = snap.C;
  $("#timer-name").textContent = snap.currentName ? T(snap.currentName) : "";
  const off = $("#timer-offset");
  off.textContent = snap.D;
  off.className = "timer-offset " + (snap.D.startsWith("-") ? "green" : "red");
  const idle = snap.CS < 0;
  const remaining = Number(snap.remainingSeconds ?? 0);
  const alertSeconds = Math.max(0, Number(visorConfig?.alertaSegundos ?? 60));
  const alertColor = visorConfig?.alertaColor || "#ffb020";
  const alerting =
    Boolean(snap.running) && !idle && remaining > 0 && remaining <= alertSeconds;
  const over = !idle && remaining < 0;
  const timer = $("#timer");
  timer.classList.toggle("alert", alerting);
  timer.classList.toggle("over", over);
  timer.style.setProperty("--alert-color", alertColor);
  body.classList.toggle("timer-over", over && !mirrorShowing());
  const hue = over
    ? "#ffffff"
    : alerting
    ? alertColor
    : snap.D.startsWith("-")
    ? "rgba(255,255,255,.95)"
    : "#ff8fa3";
  $("#timer-value").style.color = hue;
}

/* ------------------------------------------------- smooth seek freeze */
function freezeCurrentFrame() {
  const video = $("#video");
  const canvas = $("#freeze");
  if (!video || !canvas) return;
  // Invalidate pending hides scheduled by previous seeks.
  freezeToken++;
  // Keep the frame already frozen while a previous seek is still settling.
  if (canvas.classList.contains("show") && video.seeking) return;
  try {
    if (video.videoWidth && video.videoHeight) {
      const rect = video.getBoundingClientRect();
      const dpr = window.devicePixelRatio || 1;
      const width = Math.max(1, Math.round(rect.width * dpr));
      const height = Math.max(1, Math.round(rect.height * dpr));
      if (canvas.width !== width) canvas.width = width;
      if (canvas.height !== height) canvas.height = height;
      const ctx = canvas.getContext("2d");
      ctx.fillStyle = "#000";
      ctx.fillRect(0, 0, width, height);
      const scale = Math.min(width / video.videoWidth, height / video.videoHeight);
      const drawWidth = video.videoWidth * scale;
      const drawHeight = video.videoHeight * scale;
      ctx.drawImage(video, (width - drawWidth) / 2, (height - drawHeight) / 2, drawWidth, drawHeight);
    }
    canvas.classList.add("show");
  } catch {
    /* frame capture unsupported: the seek still works, only the mask is lost */
  }
}

function hideFreeze(delay = 80) {
  const canvas = $("#freeze");
  if (!canvas) return;
  // Timers are more reliable than requestAnimationFrame when the output
  // window is not focused; the token ignores timers from older seeks.
  const token = freezeToken;
  setTimeout(() => {
    if (token === freezeToken) canvas.classList.remove("show");
  }, delay);
}

document.addEventListener("keydown", (event) => {
  if (event.key === "Escape" && IS_TAURI && !PREVIEW) {
    const command = ROLE === "crono" ? "crono_hide" : "media_hide";
    TAURI.core.invoke(command).catch(() => {});
  }
});

async function syncCurrent() {
  if (!IS_TAURI) return;
  try {
    const payload = await TAURI.core.invoke("visor_current", { label: WINDOW_LABEL });
    if (payload) {
      if (payload.kind === "video" && payload.path === lastVideoPath && body.classList.contains("mode-video") && !$("#video").paused) {
        return;
      }
      show(payload);
    }
  } catch {
    /* no projection yet */
  }
  if (mirrorActive()) syncMirrorMedia(true);
}

if (!PREVIEW) {
  window.addEventListener("focus", syncCurrent);
  document.addEventListener("visibilitychange", () => {
    if (!document.hidden) syncCurrent();
  });
  syncCurrent();
}

if (IS_TAURI && !PREVIEW) {
  const listen = (event, handler) =>
    TAURI.event.listen(event, handler, {
      target: { kind: "WebviewWindow", label: WINDOW_LABEL },
    });
  listen("visor-payload", (event) => show(event.payload));
  listen("visor-command", (event) => {
    const cmd = event.payload;
    if (!cmd || !cmd.action) return;
    const video = $("#video");
    if (!lastVideoPath && !video.src) return;
    switch (cmd.action) {
      case "play":
        video.play().catch(() => {});
        break;
      case "pause":
        video.pause();
        break;
      case "toggle":
        if (video.paused) video.play().catch(() => {});
        else video.pause();
        break;
      case "seek":
        if (typeof cmd.time === "number" && !isNaN(cmd.time)) {
          freezeCurrentFrame();
          try {
            video.currentTime = cmd.time;
          } catch {
            /* not seekable yet */
          }
          reportTime(true);
          // GStreamer may settle the seek a few frames later: re-report so
          // the operator slider never lags behind the output.
          setTimeout(() => reportTime(true), 120);
          setTimeout(() => reportTime(true), 350);
          // Safety net: never leave the freeze frame on screen.
          setTimeout(hideFreeze, 1200);
        }
        break;
      case "volume":
        if (typeof cmd.volume === "number" && !isNaN(cmd.volume)) {
          video.volume = Math.max(0, Math.min(1, cmd.volume));
        }
        break;
      case "mute":
        video.muted = Boolean(cmd.muted);
        break;
    }
  });
  listen("visor-stop", () => {
    hideFreeze(0);
    setMode("blank");
    currentPayloadKey = "";
    pendingPayloadKey = "";
  });
  listen("crono-media", (event) => {
    const payload = event.payload;
    if (!payload) return;
    if (IS_CRONO && MIRROR_MEDIA) {
      if (isIdlePayload(payload)) {
        clearMirrorContent();
        return;
      }
      if (typeof payload.mirrorAudio === "boolean") {
        MIRROR_PRIMARY = payload.mirrorAudio;
      }
      MIRROR_SHOWING = true;
      applyMirrorClasses();
      if (typeof payload.mirrorAudio === "boolean") {
        setMirrorPrimary(payload.mirrorAudio);
      }
      show(payload);
    } else {
      showCronoMedia(payload);
    }
  });
  listen("crono-mirror-state", (event) => {
    const state = event.payload;
    if (IS_CRONO && MIRROR_MEDIA && state && typeof state.primary === "boolean") {
      setMirrorPrimary(state.primary);
    }
  });
  listen("visor-time-sync", (event) => {
    if (!IS_CRONO || !mirrorShowing() || MIRROR_PRIMARY) return;
    const report = event.payload;
    const video = $("#video");
    if (!report || !lastVideoPath || !video.src) return;
    if (report.path !== lastVideoPath) return;
    if (
      video.readyState >= 1 &&
      typeof report.currentTime === "number" &&
      Math.abs(video.currentTime - report.currentTime) > 0.35
    ) {
      try {
        video.currentTime = report.currentTime;
      } catch {
        /* not seekable yet */
      }
    }
    if (report.paused && !video.paused) video.pause();
    else if (!report.paused && video.paused) video.play().catch(() => {});
  });
  listen("config-updated", (event) => {
    const cfg = event.payload;
    if (!cfg) return;
    visorConfig = cfg;
    if (typeof cfg.idiomaInterfaz === "string") {
      applyVisorLanguage(cfg.idiomaInterfaz);
    }
    if (typeof cfg.cuentaAtras?.cronoSize === "number") {
      setTimerSize(cfg.cuentaAtras.cronoSize);
    }
    if (IS_CRONO) setMirror(Boolean(cfg.verMultimediaEnCrono));
  });
  listen("crono-tick", (event) => {
    lastSnap = event.payload;
    if (body.classList.contains("mode-timer") || mirrorActive()) renderTimer(lastSnap);
  });
  TAURI.core.invoke("get_config")
    .then((cfg) => {
      visorConfig = cfg || null;
      applyVisorLanguage(cfg?.idiomaInterfaz ?? "es");
      if (typeof cfg?.cuentaAtras?.cronoSize === "number") {
        setTimerSize(cfg.cuentaAtras.cronoSize);
      }
      if (IS_CRONO) setMirror(Boolean(cfg?.verMultimediaEnCrono));
    })
    .catch(() => {});
}

/* Mouse wheel over the countdown output resizes the timer digits. */
if (IS_CRONO && !PREVIEW) {
  let wheelAccum = 0;
  let toastTimer = 0;
  const sizeToast = document.createElement("div");
  sizeToast.className = "size-toast";
  document.body.appendChild(sizeToast);
  window.addEventListener(
    "wheel",
    (event) => {
      event.preventDefault();
      wheelAccum += event.deltaY;
      if (Math.abs(wheelAccum) < 24) return;
      const direction = wheelAccum < 0 ? 1 : -1;
      wheelAccum = 0;
      const current = currentTimerSize();
      const next = clampTimerSize(current + direction * 4);
      if (next === current) return;
      setTimerSize(next);
      persistTimerSize(next);
      sizeToast.textContent = `${next} px`;
      sizeToast.classList.add("show");
      clearTimeout(toastTimer);
      toastTimer = setTimeout(() => sizeToast.classList.remove("show"), 1100);
    },
    { passive: false }
  );
}

if (PREVIEW) {
  window.previewShow = (payload) => show(payload);
  window.addEventListener("message", (event) => {
    const data = event.data;
    if (!data) return;
    if (data.type === "language") {
      applyVisorLanguage(data.lang);
      return;
    }
    if (data.type === "preview" && data.payload) show(data.payload);
  });
}
