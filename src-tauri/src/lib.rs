use std::collections::HashMap;
use std::fs;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering};
use std::sync::{Mutex, MutexGuard};
use std::time::{Duration, Instant};

use chrono::Datelike;
use jwm_core::bible::{self, EpubBook, EpubInfo, Section};
use jwm_core::countdown::{Assignment, CountdownEngine, CountdownSnapshot};
use jwm_core::jworg::{self, JwItem, JwResult};
use jwm_core::library::{self, Library, MediaKind};
use jwm_core::lists::{self, ParsedList};
use jwm_core::meeting;
use jwm_core::scriptures::{ScriptureGroup, ScriptureRef};
use jwm_core::profiles::{self, Profile};
use jwm_core::remote::{self, RemoteHandle, RemoteState};
use jwm_core::Config;
use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Emitter, EventTarget, Manager, State};

struct AppState {
    config: Mutex<Config>,
    library: Mutex<Library>,
    crono: Mutex<CountdownEngine>,
    bible: Mutex<Option<EpubBook>>,
    projections: Mutex<HashMap<String, Projection>>,
    external_player: Mutex<Option<ExternalPlayer>>,
    video_generation: AtomicU64,
    remote: Mutex<Option<RemoteHandle>>,
    remote_state: RemoteState,
    updater_status: Mutex<UpdateStatus>,
    base_dir: PathBuf,
}

fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

fn app_dir(app: &AppHandle) -> PathBuf {
    let dir = app
        .path()
        .app_config_dir()
        .unwrap_or_else(|_| PathBuf::from("."));
    let _ = fs::create_dir_all(&dir);
    dir
}

fn config_file(app: &AppHandle) -> PathBuf {
    app_dir(app).join("config.json")
}

fn bible_storage_dir(app: &AppHandle) -> PathBuf {
    let dir = app
        .path()
        .app_data_dir()
        .unwrap_or_else(|_| app_dir(app).join("datos"))
        .join("biblia");
    let _ = fs::create_dir_all(&dir);
    dir
}

fn installer_language_marker(app: &AppHandle) -> PathBuf {
    app_dir(app).join("installer-language.txt")
}

/// Apply the language selected in the Windows installer to a fresh config.
/// English switches both the interface and all jw.org content (videos, Bible,
/// images and publications) to English; Spanish does the same for Spanish.
fn apply_installer_language(cfg: &mut Config, value: &str) {
    match normalized_ui_language(value).as_str() {
        "en" => {
            cfg.idioma_interfaz = "en".into();
            cfg.jw_language = "E".into();
        }
        _ => {
            cfg.idioma_interfaz = "es".into();
            cfg.jw_language = "S".into();
        }
    }
}

fn load_config(app: &AppHandle) -> Config {
    let config_path = config_file(app);
    let loaded: Option<Config> = fs::read_to_string(&config_path)
        .ok()
        .and_then(|text| serde_json::from_str(&text).ok());
    let mut dirty = loaded.is_none();
    let mut cfg = match loaded {
        Some(config) => config,
        None => {
            let mut defaults = Config::default();
            let marker = installer_language_marker(app);
            if let Ok(value) = fs::read_to_string(&marker) {
                apply_installer_language(&mut defaults, value.trim());
            }
            defaults
        }
    };
    let marker = installer_language_marker(app);
    if marker.is_file() {
        let _ = fs::remove_file(marker);
    }
    // v2: the old default countdown size (96 px) was too large; shrink only
    // configs that still carry that legacy default.
    if cfg.schema_version < 2 {
        if cfg.cuenta_atras.crono_size == 96 {
            cfg.cuenta_atras.crono_size = 64;
        }
        cfg.schema_version = 2;
        dirty = true;
    }
    let scale = normalized_ui_scale(cfg.escala_interfaz);
    if scale != cfg.escala_interfaz {
        cfg.escala_interfaz = scale;
        dirty = true;
    }
    let language = normalized_ui_language(&cfg.idioma_interfaz);
    if language != cfg.idioma_interfaz {
        cfg.idioma_interfaz = language;
        dirty = true;
    }
    if dirty {
        let _ = persist_config(app, &cfg);
    }
    cfg
}

/// Interface language: Spanish is the default and fallback; English is the
/// other bundled translation.
fn normalized_ui_language(value: &str) -> String {
    let normalized = value.trim().to_ascii_lowercase();
    if normalized == "en" || normalized.starts_with("en-") || normalized.starts_with("en_") {
        "en".into()
    } else {
        "es".into()
    }
}

/// Interface zoom is offered as a percentage between 90 and 150, in steps of
/// five. Invalid values fall back to the neutral 100 %.
fn normalized_ui_scale(percent: i32) -> i32 {
    if (90..=150).contains(&percent) {
        ((percent + 2) / 5 * 5).clamp(90, 150)
    } else {
        100
    }
}

fn persist_config(app: &AppHandle, cfg: &Config) -> Result<(), String> {
    let text = serde_json::to_string_pretty(cfg).map_err(|e| e.to_string())?;
    fs::write(config_file(app), text).map_err(|e| e.to_string())
}

const GITHUB_RELEASES_LATEST: &str = "https://api.github.com/repos/JaredZavv/JW-Multimedia-/releases/latest";
const GITHUB_COMMITS_MAIN: &str = "https://api.github.com/repos/JaredZavv/JW-Multimedia-/commits/main";

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
struct UpdateStatus {
    current_version: String,
    latest_version: String,
    available: bool,
    checking: bool,
    downloading: bool,
    installing: bool,
    progress: f64,
    message: String,
    release_url: String,
    asset_name: String,
    asset_url: String,
    asset_size: u64,
    asset_digest: String,
    latest_commit: String,
    current_commit: String,
    commit_changed: bool,
    error: String,
}

impl Default for UpdateStatus {
    fn default() -> Self {
        Self {
            current_version: env!("CARGO_PKG_VERSION").to_string(),
            latest_version: String::new(),
            available: false,
            checking: false,
            downloading: false,
            installing: false,
            progress: 0.0,
            message: String::new(),
            release_url: String::new(),
            asset_name: String::new(),
            asset_url: String::new(),
            asset_size: 0,
            asset_digest: String::new(),
            latest_commit: String::new(),
            current_commit: env!("JWM_BUILD_COMMIT").to_string(),
            commit_changed: false,
            error: String::new(),
        }
    }
}

#[derive(Debug, Clone)]
struct UpdateAsset {
    name: String,
    url: String,
    size: u64,
    digest: String,
}

fn parse_version_parts(value: &str) -> (u32, u32, u32) {
    let cleaned = value.trim().trim_start_matches(['v', 'V']);
    let core = cleaned.split(['-', '+']).next().unwrap_or(cleaned);
    let mut parts = core.split('.').map(|part| {
        part.chars()
            .take_while(|character| character.is_ascii_digit())
            .collect::<String>()
            .parse::<u32>()
            .unwrap_or(0)
    });
    (
        parts.next().unwrap_or(0),
        parts.next().unwrap_or(0),
        parts.next().unwrap_or(0),
    )
}

fn version_is_newer(latest: &str, current: &str) -> bool {
    parse_version_parts(latest) > parse_version_parts(current)
}

fn github_get_json(client: &reqwest::blocking::Client, url: &str) -> Result<serde_json::Value, String> {
    let response = client
        .get(url)
        .header(reqwest::header::ACCEPT, "application/vnd.github+json")
        .send()
        .map_err(|e| format!("No se pudo conectar con GitHub: {e}"))?;
    let status = response.status();
    let text = response.text().map_err(|e| e.to_string())?;
    if !status.is_success() {
        return Err(format!("GitHub respondió HTTP {status}"));
    }
    serde_json::from_str(&text).map_err(|e| format!("Respuesta de GitHub no válida: {e}"))
}

fn select_update_asset(release: &serde_json::Value) -> Result<UpdateAsset, String> {
    let assets = release
        .get("assets")
        .and_then(|value| value.as_array())
        .cloned()
        .unwrap_or_default();
    let choose = |predicate: &dyn Fn(&str) -> bool| -> Option<UpdateAsset> {
        assets.iter().find_map(|asset| {
            let name = asset.get("name")?.as_str()?.to_string();
            if !predicate(&name.to_ascii_lowercase()) {
                return None;
            }
            Some(UpdateAsset {
                name,
                url: asset.get("browser_download_url")?.as_str()?.to_string(),
                size: asset.get("size").and_then(|v| v.as_u64()).unwrap_or(0),
                digest: asset
                    .get("digest")
                    .and_then(|v| v.as_str())
                    .unwrap_or_default()
                    .to_string(),
            })
        })
    };

    #[cfg(target_os = "windows")]
    {
        let exe_name = std::env::current_exe()
            .ok()
            .and_then(|path| path.file_name().map(|name| name.to_string_lossy().to_ascii_lowercase()))
            .unwrap_or_default();
        let portable = exe_name.contains("portable");
        if portable {
            return choose(&|name| {
                name.contains("windows") && name.contains("portable") && name.ends_with(".exe")
            })
            .ok_or_else(|| "La release no incluye el ejecutable portable de Windows".to_string());
        }
        return choose(&|name| name.contains("windows") && name.contains("setup") && name.ends_with(".exe"))
            .ok_or_else(|| "La release no incluye el instalador de Windows".to_string());
    }

    #[cfg(not(target_os = "windows"))]
    {
        if let Some(asset) = choose(&|name| name.ends_with(".appimage")) {
            return Ok(asset);
        }
        if let Some(asset) = choose(&|name| name.ends_with(".tar.gz") && name.contains("linux")) {
            return Ok(asset);
        }
        Err("La release no incluye un paquete para esta plataforma".into())
    }
}

fn check_updates_blocking(current_version: String, current_commit: String) -> UpdateStatus {
    let client = match reqwest::blocking::Client::builder()
        .user_agent(JW_USER_AGENT)
        .timeout(Duration::from_secs(30))
        .build()
    {
        Ok(client) => client,
        Err(error) => {
            return UpdateStatus {
                current_version,
                current_commit,
                error: format!("No se pudo iniciar la consulta: {error}"),
                message: format!("No se pudo iniciar la consulta: {error}"),
                ..UpdateStatus::default()
            }
        }
    };
    let mut status = UpdateStatus {
        current_version: current_version.clone(),
        current_commit: current_commit.clone(),
        ..UpdateStatus::default()
    };
    let release = match github_get_json(&client, GITHUB_RELEASES_LATEST) {
        Ok(value) => value,
        Err(error) => {
            status.error = error.clone();
            status.message = error;
            return status;
        }
    };
    let tag = release
        .get("tag_name")
        .and_then(|value| value.as_str())
        .unwrap_or("")
        .to_string();
    status.latest_version = tag.clone();
    status.release_url = release
        .get("html_url")
        .and_then(|value| value.as_str())
        .unwrap_or("")
        .to_string();
    status.available = version_is_newer(&tag, &current_version);
    if status.available {
        match select_update_asset(&release) {
            Ok(asset) => {
                status.asset_name = asset.name;
                status.asset_url = asset.url;
                status.asset_size = asset.size;
                status.asset_digest = asset.digest;
            }
            Err(error) => {
                status.available = false;
                status.error = error.clone();
                status.message = error;
            }
        }
    }
    if let Ok(value) = github_get_json(&client, GITHUB_COMMITS_MAIN) {
        if let Some(sha) = value.get("sha").and_then(|v| v.as_str()) {
            status.latest_commit = sha.to_string();
            status.commit_changed = current_commit != "unknown"
                && !current_commit.is_empty()
                && !sha.starts_with(&current_commit[..current_commit.len().min(7)])
                && !current_commit.starts_with(&sha[..sha.len().min(7)]);
        }
    }
    if status.available {
        status.message = format!("Actualización disponible: {tag}");
    } else if status.commit_changed {
        status.message = "Hay cambios nuevos en GitHub; aún no hay una release para instalar.".into();
    } else if status.error.is_empty() {
        status.message = format!("La aplicación está actualizada (v{current_version}).");
    }
    status
}

fn emit_updater_status(app: &AppHandle, status: &UpdateStatus) {
    if app.try_state::<AppState>().is_some() {
        let state = app.state::<AppState>();
        *lock(&state.updater_status) = status.clone();
    }
    let _ = app.emit("updater-status", status);
}

#[tauri::command]
async fn updater_status(state: State<'_, AppState>) -> Result<UpdateStatus, String> {
    Ok(lock(&state.updater_status).clone())
}

#[tauri::command]
async fn updater_check(app: AppHandle, state: State<'_, AppState>) -> Result<UpdateStatus, String> {
    let current_version = env!("CARGO_PKG_VERSION").to_string();
    let current_commit = env!("JWM_BUILD_COMMIT").to_string();
    {
        let mut status = lock(&state.updater_status);
        status.checking = true;
        status.error.clear();
        status.message = "Buscando actualizaciones…".into();
        let snapshot = status.clone();
        drop(status);
        let _ = app.emit("updater-status", snapshot);
    }
    let result = tauri::async_runtime::spawn_blocking(move || {
        check_updates_blocking(current_version, current_commit)
    })
    .await
    .map_err(|e| e.to_string())?;
    let mut status = result;
    status.checking = false;
    emit_updater_status(&app, &status);
    Ok(status)
}

fn hex_digest(bytes: &[u8]) -> String {
    bytes.iter().map(|byte| format!("{byte:02x}")).collect()
}

fn download_update_asset(
    app: &AppHandle,
    status: &mut UpdateStatus,
    asset_path: &Path,
) -> Result<(), String> {
    let client = reqwest::blocking::Client::builder()
        .user_agent(JW_USER_AGENT)
        .timeout(Duration::from_secs(900))
        .build()
        .map_err(|e| e.to_string())?;
    let response = client
        .get(&status.asset_url)
        .header(reqwest::header::ACCEPT, "application/octet-stream")
        .send()
        .map_err(|e| format!("No se pudo descargar la actualización: {e}"))?;
    let http_status = response.status();
    if !http_status.is_success() {
        return Err(format!("GitHub respondió HTTP {http_status} al descargar la actualización"));
    }
    let total = response.content_length().unwrap_or(status.asset_size);
    let part_path = asset_path.with_extension("part");
    let mut file = fs::File::create(&part_path)
        .map_err(|e| format!("No se pudo crear el archivo de actualización: {e}"))?;
    let mut response = response;
    let mut buffer = vec![0u8; 128 * 1024];
    let mut received = 0u64;
    let mut hasher = sha2::Sha256::new();
    use sha2::Digest;
    let mut last_emit = Instant::now();
    loop {
        let read = response
            .read(&mut buffer)
            .map_err(|e| format!("Error descargando la actualización: {e}"))?;
        if read == 0 {
            break;
        }
        file.write_all(&buffer[..read])
            .map_err(|e| format!("Error guardando la actualización: {e}"))?;
        hasher.update(&buffer[..read]);
        received += read as u64;
        if last_emit.elapsed() >= Duration::from_millis(180) {
            status.progress = if total > 0 {
                (received as f64 / total as f64 * 100.0).min(100.0)
            } else {
                0.0
            };
            status.message = format!("Descargando actualización… {:.0} %", status.progress);
            emit_updater_status(app, status);
            last_emit = Instant::now();
        }
    }
    file.flush().map_err(|e| e.to_string())?;
    drop(file);
    if let Some(expected) = status
        .asset_digest
        .strip_prefix("sha256:")
        .or_else(|| status.asset_digest.strip_prefix("SHA256:"))
    {
        let actual = hex_digest(&hasher.finalize());
        if !actual.eq_ignore_ascii_case(expected.trim()) {
            let _ = fs::remove_file(&part_path);
            return Err("La actualización descargada no coincide con el SHA-256 publicado".into());
        }
    }
    fs::rename(&part_path, asset_path)
        .map_err(|e| format!("No se pudo finalizar la descarga de la actualización: {e}"))?;
    status.progress = 100.0;
    Ok(())
}

#[cfg(target_os = "windows")]
fn launch_windows_update(asset_path: &Path, asset_name: &str) -> Result<(), String> {
    use std::os::windows::process::CommandExt;
    let exe = std::env::current_exe().map_err(|e| e.to_string())?;
    let script = asset_path
        .parent()
        .unwrap_or_else(|| Path::new("."))
        .join("apply-update.cmd");
    let portable = asset_name.to_ascii_lowercase().contains("portable");
    let body = if portable {
        format!(
            "@echo off\r\nping -n 3 127.0.0.1 >nul\r\ncopy /Y \"{}\" \"{}\" >nul\r\nstart \"\" \"{}\"\r\ndel \"%~f0\"\r\n",
            asset_path.display(),
            exe.display(),
            exe.display()
        )
    } else {
        format!(
            "@echo off\r\nping -n 3 127.0.0.1 >nul\r\n\"{}\" /S\r\nstart \"\" \"{}\"\r\ndel \"%~f0\"\r\n",
            asset_path.display(),
            exe.display()
        )
    };
    fs::write(&script, body).map_err(|e| format!("No se pudo preparar la actualización: {e}"))?;
    let mut command = Command::new("cmd");
    command
        .arg("/C")
        .arg(&script)
        .current_dir(script.parent().unwrap_or_else(|| Path::new(".")))
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .creation_flags(0x08000000);
    command
        .spawn()
        .map_err(|e| format!("No se pudo iniciar la instalación automática: {e}"))?;
    Ok(())
}

#[cfg(not(target_os = "windows"))]
fn launch_windows_update(asset_path: &Path, _asset_name: &str) -> Result<(), String> {
    use std::os::unix::fs::PermissionsExt;
    let target = std::env::var_os("APPIMAGE")
        .map(PathBuf::from)
        .filter(|path| path.is_file())
        .or_else(|| std::env::current_exe().ok())
        .ok_or_else(|| "No se pudo determinar la ruta del ejecutable".to_string())?;
    let parent = target
        .parent()
        .ok_or_else(|| "No se pudo determinar la carpeta del ejecutable".to_string())?;
    let temp = parent.join(format!(
        ".{}.update",
        target
            .file_name()
            .and_then(|name| name.to_str())
            .unwrap_or("jwmultimedia")
    ));
    fs::copy(asset_path, &temp)
        .map_err(|e| format!("No se pudo copiar la actualización: {e}"))?;
    fs::set_permissions(&temp, fs::Permissions::from_mode(0o755))
        .map_err(|e| format!("No se pudo marcar la actualización como ejecutable: {e}"))?;
    fs::rename(&temp, &target)
        .map_err(|e| format!("No se pudo reemplazar el ejecutable: {e}"))?;
    Command::new(&target)
        .spawn()
        .map_err(|e| format!("No se pudo reiniciar la aplicación actualizada: {e}"))?;
    Ok(())
}

#[tauri::command]
async fn updater_install(app: AppHandle, state: State<'_, AppState>) -> Result<UpdateStatus, String> {
    let mut status = lock(&state.updater_status).clone();
    if !status.available || status.asset_url.is_empty() {
        return Err("No hay una actualización disponible".into());
    }
    if status.downloading || status.installing {
        return Ok(status);
    }
    status.downloading = true;
    status.installing = false;
    status.progress = 0.0;
    status.error.clear();
    status.message = "Descargando actualización…".into();
    emit_updater_status(&app, &status);

    let updates_dir = app
        .path()
        .app_cache_dir()
        .unwrap_or_else(|_| std::env::temp_dir())
        .join("updates");
    fs::create_dir_all(&updates_dir)
        .map_err(|e| format!("No se pudo crear la carpeta de actualizaciones: {e}"))?;
    let asset_path = updates_dir.join(&status.asset_name);
    let app_download = app.clone();
    let mut download_status = status.clone();
    let download_path = asset_path.clone();
    let download_result = tauri::async_runtime::spawn_blocking(move || {
        let result = download_update_asset(&app_download, &mut download_status, &download_path);
        (result, download_status)
    })
    .await
    .map_err(|e| e.to_string())?;
    let (download_result, updated_status) = download_result;
    status = updated_status;
    status.downloading = false;
    if let Err(error) = download_result {
        status.available = true;
        status.error = error.clone();
        status.message = error;
        emit_updater_status(&app, &status);
        return Err(status.error.clone());
    }
    status.installing = true;
    status.message = "Instalando actualización en segundo plano…".into();
    emit_updater_status(&app, &status);
    let launch_result = launch_windows_update(&asset_path, &status.asset_name);
    if let Err(error) = launch_result {
        status.installing = false;
        status.error = error.clone();
        status.message = error;
        emit_updater_status(&app, &status);
        return Err(status.error.clone());
    }
    status.message = "Reiniciando para aplicar la actualización…".into();
    emit_updater_status(&app, &status);
    let app_exit = app.clone();
    std::thread::spawn(move || {
        std::thread::sleep(Duration::from_millis(700));
        app_exit.exit(0);
    });
    Ok(status)
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RemoteStatus {
    pub running: bool,
    pub port: u16,
    pub url: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Song {
    pub path: String,
    pub number: Option<String>,
    pub title: String,
    pub body: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct TextStyle {
    #[serde(default)]
    pub font_family: Option<String>,
    #[serde(default)]
    pub font_size: Option<i32>,
    #[serde(default)]
    pub color: Option<String>,
    #[serde(default)]
    pub align: Option<String>,
    #[serde(default)]
    pub background: Option<String>,
    #[serde(default)]
    pub background_image: Option<String>,
    #[serde(default)]
    pub bold: Option<bool>,
    #[serde(default)]
    pub italic: Option<bool>,
    #[serde(default)]
    pub show_title: Option<bool>,
    #[serde(default)]
    pub show_kicker: Option<bool>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Projection {
    pub kind: String,
    pub title: Option<String>,
    pub body: Option<String>,
    pub path: Option<String>,
    pub background: Option<String>,
    pub accent: Option<String>,
    /// Countdown font size in CSS pixels (selected in Settings).
    #[serde(default)]
    pub crono_size: Option<i32>,
    /// Optional poster frame for the countdown output.
    #[serde(default)]
    pub poster: Option<String>,
    /// Optional initial volume (0.0 to 1.0)
    #[serde(default)]
    pub volume: Option<f64>,
    /// Optional text style for the Texto templates and Bible slides.
    #[serde(default)]
    pub style: Option<TextStyle>,
    /// Set on mirrored payloads sent to the countdown output: true when that
    /// output owns audio/playback because the multimedia window is hidden.
    #[serde(default)]
    pub mirror_audio: Option<bool>,
    /// Marks the idle screen (year text / blank) so the countdown mirror can
    /// keep the full-screen clock instead of mirroring it.
    #[serde(default)]
    pub idle: Option<bool>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct VisorCommand {
    pub action: String,
    #[serde(default)]
    pub time: Option<f64>,
    #[serde(default)]
    pub volume: Option<f64>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct VisorTimeReport {
    pub path: String,
    pub current_time: f64,
    pub duration: f64,
    pub paused: bool,
    pub ended: bool,
    /// Window that produced the report ("visor" or "visor-crono").
    #[serde(default)]
    pub source: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct SongCatalog {
    #[serde(default)]
    pub updated: u64,
    #[serde(default)]
    pub titles: HashMap<String, String>,
}

fn now_secs() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

/// Download the jw.org songbook index and map track number -> song title.
fn fetch_song_titles(language: &str) -> Result<HashMap<String, String>, String> {
    let url = jworg::query_url("sjjm", language, &["MP4".to_string()], "");
    let client = reqwest::blocking::Client::builder()
        .user_agent(JW_USER_AGENT)
        .timeout(Duration::from_secs(90))
        .build()
        .map_err(|e| e.to_string())?;
    let response = client
        .get(&url)
        .send()
        .map_err(|e| format!("No se pudo conectar con jw.org: {e}"))?;
    let status = response.status();
    let text = response.text().map_err(|e| e.to_string())?;
    if !status.is_success() {
        return Err(jworg::parse_error(&text)
            .unwrap_or_else(|| format!("jw.org respondió HTTP {status}")));
    }
    let result = jworg::parse_response(&text)?;
    let mut titles: HashMap<String, String> = HashMap::new();
    for item in result.items {
        // Regular songs are tracks 1..599; 600+ are audio-description variants.
        if item.track <= 0 || item.track >= 600 {
            continue;
        }
        let title = item.title.trim().to_string();
        if title.is_empty() {
            continue;
        }
        let key = item.track.to_string();
        let replace = match titles.get(&key) {
            None => true,
            Some(existing) => !existing.contains("audiodescrip") && title.contains("audiodescrip"),
        };
        if replace {
            titles.insert(key, title);
        }
    }
    Ok(titles)
}

#[tauri::command]
async fn song_catalog(app: AppHandle, language: String) -> Result<HashMap<String, String>, String> {
    let language = {
        let trimmed = language.trim().to_ascii_uppercase();
        if trimmed.is_empty() {
            "S".to_string()
        } else {
            trimmed
        }
    };
    let cache_path = app_dir(&app).join(format!("songs_{language}.json"));
    if let Ok(text) = fs::read_to_string(&cache_path) {
        if let Ok(catalog) = serde_json::from_str::<SongCatalog>(&text) {
            if !catalog.titles.is_empty()
                && now_secs().saturating_sub(catalog.updated) < 30 * 24 * 3600
            {
                return Ok(catalog.titles);
            }
        }
    }
    let lang = language.clone();
    let titles = tauri::async_runtime::spawn_blocking(move || fetch_song_titles(&lang))
        .await
        .map_err(|e| e.to_string())??;
    let catalog = SongCatalog {
        updated: now_secs(),
        titles: titles.clone(),
    };
    if let Ok(text) = serde_json::to_string_pretty(&catalog) {
        let _ = fs::write(&cache_path, text);
    }
    Ok(titles)
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MeetingItem {
    pub kind: String,
    pub title: String,
    pub path: Option<String>,
    pub downloaded: bool,
    pub reused: bool,
    pub publication: Option<String>,
    pub track: Option<i32>,
    pub label: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MeetingManifest {
    pub issue: String,
    #[serde(default)]
    pub week: String,
    #[serde(default)]
    pub week_start: String,
    #[serde(default)]
    pub week_end: String,
    pub language: String,
    pub updated: u64,
    pub items: Vec<MeetingItem>,
    #[serde(default)]
    pub parts: Vec<meeting::TimerPart>,
    #[serde(default)]
    pub scripture_groups: Vec<ScriptureGroup>,
    /// Version of the scripture suggestion data; bumped when the extractor
    /// changes so existing manifests refresh on startup.
    #[serde(default)]
    pub scripture_version: u32,
}

fn fetch_items(
    client: &reqwest::blocking::Client,
    url: &str,
) -> Result<Vec<JwItem>, String> {
    let response = client
        .get(url)
        .send()
        .map_err(|e| format!("No se pudo conectar con jw.org: {e}"))?;
    let status = response.status();
    let text = response.text().map_err(|e| e.to_string())?;
    if !status.is_success() {
        return Err(jworg::parse_error(&text)
            .unwrap_or_else(|| format!("jw.org respondió HTTP {status}")));
    }
    Ok(jworg::parse_response(&text)?.items)
}

fn download_xl_image(
    client: &reqwest::blocking::Client,
    images_dir: &Path,
    name: &str,
) -> bool {
    let target = images_dir.join(name);
    if !target.is_file() {
        return false;
    }
    let Some(url) = meeting::xl_image_url(name) else {
        return false;
    };
    let response = match client.get(&url).send() {
        Ok(response) => response,
        Err(error) => {
            eprintln!("No se pudo descargar la imagen XL {name}: {error}");
            return false;
        }
    };
    if !response.status().is_success() {
        eprintln!(
            "jw.org respondió HTTP {} para la imagen XL {name}",
            response.status()
        );
        return false;
    }
    let is_image = response
        .headers()
        .get(reqwest::header::CONTENT_TYPE)
        .and_then(|value| value.to_str().ok())
        .is_some_and(|value| value.to_ascii_lowercase().starts_with("image/"));
    if !is_image {
        eprintln!("La respuesta XL de {name} no es una imagen");
        return false;
    }
    let bytes = match response.bytes() {
        Ok(bytes) if !bytes.is_empty() => bytes,
        Ok(_) => return false,
        Err(error) => {
            eprintln!("No se pudo leer la imagen XL {name}: {error}");
            return false;
        }
    };
    let temporary = images_dir.join(format!(".{name}.xl.part"));
    if let Err(error) = fs::write(&temporary, &bytes) {
        eprintln!("No se pudo guardar la imagen XL {name}: {error}");
        return false;
    }
    if let Err(error) = fs::rename(&temporary, &target) {
        let _ = fs::remove_file(&temporary);
        eprintln!("No se pudo reemplazar la imagen {name} por su versión XL: {error}");
        return false;
    }
    true
}

/// Replace EPUB preview images with their high-resolution jw.org versions.
/// If an XL image cannot be downloaded, the EPUB image already on disk stays.
fn upgrade_images_to_xl(
    client: &reqwest::blocking::Client,
    images_dir: &Path,
    names: &[String],
) {
    if names.is_empty() {
        return;
    }
    let next = AtomicUsize::new(0);
    let workers = names.len().min(4);
    std::thread::scope(|scope| {
        for _ in 0..workers {
            let next = &next;
            let names = names;
            let client = client;
            let images_dir = images_dir;
            scope.spawn(move || loop {
                let index = next.fetch_add(1, Ordering::Relaxed);
                let Some(name) = names.get(index) else {
                    break;
                };
                download_xl_image(client, images_dir, name);
            });
        }
    });
}

fn media_url(publication: &str, language: &str, track: i32, issue: Option<&str>) -> String {
    let mut url = format!(
        "{}?pub={}&langwritten={}&fileformat=MP4&track={}&output=json",
        jworg::API_URL,
        publication,
        language,
        track
    );
    if let Some(issue) = issue {
        if !issue.trim().is_empty() {
            url.push_str("&issue=");
            url.push_str(issue.trim());
        }
    }
    url
}

fn is_audio_description(title: &str) -> bool {
    let title = title.to_lowercase();
    title.contains("audiodescrip")
        || title.contains("audio description")
        || title.contains("audio-descrip")
}

fn quality_rank(label: &str) -> u32 {
    label
        .trim()
        .trim_end_matches(['p', 'P'])
        .parse::<u32>()
        .unwrap_or(0)
}

fn choose_media(
    items: &[JwItem],
    quality: &str,
    allow_audio_descriptions: bool,
) -> Option<JwItem> {
    let mut candidates: Vec<&JwItem> = items
        .iter()
        .filter(|item| item.format.eq_ignore_ascii_case("MP4"))
        .filter(|item| allow_audio_descriptions || !is_audio_description(&item.title))
        .collect();
    if candidates.is_empty() {
        return None;
    }
    let wanted = quality.trim().to_ascii_lowercase();
    if !wanted.is_empty() && wanted != "todas" && wanted != "auto" {
        if let Some(exact) = candidates
            .iter()
            .find(|item| item.label.eq_ignore_ascii_case(&wanted))
        {
            return Some((*exact).clone());
        }
    }
    candidates.sort_by_key(|item| quality_rank(&item.label));
    candidates.last().map(|item| (*item).clone())
}

fn meeting_filename(item: &JwItem) -> String {
    let from_url = item
        .url
        .rsplit('/')
        .next()
        .unwrap_or("")
        .split('?')
        .next()
        .unwrap_or("");
    let candidate = if from_url.to_ascii_lowercase().ends_with(".mp4") {
        from_url
    } else {
        item.filename.as_str()
    };
    let name = safe_filename(candidate);
    if name.to_ascii_lowercase().ends_with(".mp4") {
        name
    } else {
        format!("{name}.mp4")
    }
}

fn is_song_publication(publication: &str) -> bool {
    matches!(publication, "osg" | "sjjm" | "sjj")
}

/// Reorder the current week's items to follow the activity guide sequence:
/// opening song, workbook images/videos, middle song, remaining guide media
/// and closing song. Study-publication images and imported files keep their
/// place at the end.
fn reorder_items_by_guide(
    items: Vec<MeetingItem>,
    guide: &[meeting::GuideMedia],
) -> Vec<MeetingItem> {
    if guide.is_empty() {
        return items;
    }
    let mut used = vec![false; items.len()];
    let mut ordered = Vec::with_capacity(items.len());
    for media in guide {
        let found = items.iter().enumerate().position(|(index, item)| {
            if used[index] {
                return false;
            }
            match media {
                meeting::GuideMedia::Image(name) => {
                    item.kind == "image"
                        && item.publication.is_none()
                        && item
                            .path
                            .as_deref()
                            .and_then(|path| Path::new(path).file_name())
                            .and_then(|name| name.to_str())
                            == Some(name.as_str())
                }
                meeting::GuideMedia::Song(number) => {
                    item.kind == "song"
                        && item.publication.as_deref() == Some("sjjm")
                        && item.track == Some(*number)
                }
                meeting::GuideMedia::Video(reference) => {
                    item.publication.as_deref() == Some(reference.publication.as_str())
                        && item.track == Some(reference.track)
                }
            }
        });
        if let Some(index) = found {
            used[index] = true;
            ordered.push(items[index].clone());
        }
    }
    for (index, item) in items.into_iter().enumerate() {
        if !used[index] {
            ordered.push(item);
        }
    }
    ordered
}

/// True when a stored title is empty or just the media filename/jw.org code
/// (for example `osg_S_016_r720P`), so the real jw.org title should be used.
fn title_looks_like_file(title: &str, path: &Path) -> bool {
    let title = title.trim();
    if title.is_empty() {
        return true;
    }
    let stem = path
        .file_stem()
        .and_then(|value| value.to_str())
        .unwrap_or("");
    let name = path
        .file_name()
        .and_then(|value| value.to_str())
        .unwrap_or("");
    if title.eq_ignore_ascii_case(stem) || title.eq_ignore_ascii_case(name) {
        return true;
    }
    let tokens: Vec<&str> = title.split('_').collect();
    if tokens.len() < 3 || !tokens[0].chars().all(|c| c.is_ascii_alphanumeric()) {
        return false;
    }
    if !tokens[1].chars().all(|c| c.is_ascii_alphabetic()) || tokens[1].len() > 4 {
        return false;
    }
    tokens.iter().skip(2).all(|token| {
        let value = token.to_ascii_lowercase();
        let value = value
            .trim_end_matches(".mp4")
            .trim_end_matches(".webm")
            .trim_end_matches(".mkv");
        value.chars().all(|c| c.is_ascii_digit())
            || (value.len() >= 3
                && value.starts_with('r')
                && value.ends_with('p')
                && value[1..value.len() - 1].chars().all(|c| c.is_ascii_digit()))
    })
}

fn meeting_songs_dir(cfg: &Config, base: &Path, root: &Path) -> PathBuf {
    if !cfg.carpeta_canciones.trim().is_empty() {
        library::resolve(base, &cfg.carpeta_canciones)
            .unwrap_or_else(|| root.join("Canciones"))
    } else {
        root.join("Canciones")
    }
}

fn cleanup_old_meeting_files(cfg: &Config, base: &Path) {
    let report = meeting::cleanup_old_meetings(cfg, base);
    if report.removed_files > 0 || report.removed_dirs > 0 {
        eprintln!(
            "Limpieza de reuniones antiguas: {} archivo(s), {} carpeta(s), {} bytes liberados",
            report.removed_files, report.removed_dirs, report.removed_bytes
        );
    }
}

fn migrate_meeting_layout(cfg: &Config, base: &Path) {
    // Move the old `Reunión/<issue>` layout into `Reunión/Entre semana`.
    let parent = meeting::meeting_dir(cfg, base);
    let midweek = meeting::midweek_dir(cfg, base);
    if fs::create_dir_all(&midweek).is_err() {
        return;
    }
    if let Ok(entries) = fs::read_dir(&parent) {
        for entry in entries.flatten() {
            let name = entry.file_name();
            let name_text = name.to_string_lossy();
            if name_text.len() == 6 && name_text.chars().all(|c| c.is_ascii_digit()) {
                let path = entry.path();
                if path.is_dir() {
                    let destination = midweek.join(&name);
                    if !destination.exists() {
                        let _ = fs::rename(&path, destination);
                    }
                }
            }
        }
    }
    let old_manifest = parent.join(".reunion.json");
    if old_manifest.is_file() && !midweek.join(".reunion.json").exists() {
        let _ = fs::rename(old_manifest, midweek.join(".reunion.json"));
    }
}

fn sync_meeting_impl(
    app: &AppHandle,
    cfg: &Config,
    base: &Path,
) -> Result<MeetingManifest, String> {
    let language = {
        let trimmed = cfg.jw_language.trim().to_ascii_uppercase();
        if trimmed.is_empty() {
            "S".to_string()
        } else {
            trimmed
        }
    };
    let issue = meeting::current_mwb_issue();
    migrate_meeting_layout(cfg, base);
    let root = meeting::midweek_dir(cfg, base);
    let issue_dir = root.join(&issue);
    fs::create_dir_all(&issue_dir)
        .map_err(|e| format!("No se pudo crear la carpeta de la reunión: {e}"))?;

    let client = reqwest::blocking::Client::builder()
        .user_agent(JW_USER_AGENT)
        .timeout(Duration::from_secs(180))
        .build()
        .map_err(|e| e.to_string())?;

    // 1. Meeting workbook EPUB: part images + exact media references.
    let epub_url = jworg::query_url("mwb", &language, &["EPUB".to_string()], &issue);
    let epub_items = fetch_items(&client, &epub_url)
        .map_err(|e| format!("No se pudo consultar el cuaderno de la reunión: {e}"))?;
    let epub = epub_items
        .iter()
        .find(|item| item.format.eq_ignore_ascii_case("EPUB"))
        .ok_or_else(|| "El cuaderno no tiene versión EPUB para este idioma".to_string())?;
    let response = client
        .get(&epub.url)
        .send()
        .map_err(|e| format!("No se pudo descargar el cuaderno: {e}"))?;
    if !response.status().is_success() {
        return Err(format!(
            "jw.org respondió HTTP {} al descargar el cuaderno",
            response.status()
        ));
    }
    let epub_bytes = response
        .bytes()
        .map_err(|e| format!("No se pudo leer el cuaderno: {e}"))?
        .to_vec();
    let cache_dir = root.join(".cache");
    let _ = fs::create_dir_all(&cache_dir);
    let _ = fs::write(cache_dir.join(format!("mwb_{language}_{issue}.epub")), &epub_bytes);

    let weeks = meeting::weeks_from_epub(&epub_bytes, &issue)
        .map_err(|e| format!("No se pudieron separar las semanas del cuaderno: {e}"))?;
    let week = meeting::current_week(&weeks)
        .ok_or_else(|| "No se pudo determinar la semana actual".to_string())?;
    let week_dir = issue_dir.join(week.start.to_string());
    let images_dir = week_dir.join("Imagenes");
    let videos_dir = week_dir.join("Videos");
    fs::create_dir_all(&images_dir)
        .map_err(|e| format!("No se pudo crear Imagenes: {e}"))?;
    fs::create_dir_all(&videos_dir)
        .map_err(|e| format!("No se pudo crear Videos: {e}"))?;

    let mut items: Vec<MeetingItem> = Vec::new();

    // Images used by the current week only.
    let image_names = meeting::extract_images_named(&epub_bytes, &images_dir, &week.images)
        .map_err(|e| format!("No se pudieron extraer las imágenes de la semana: {e}"))?;
    upgrade_images_to_xl(&client, &images_dir, &image_names);
    for name in image_names {
        let path = images_dir.join(&name);
        items.push(MeetingItem {
            kind: "image".into(),
            title: name,
            path: Some(path.to_string_lossy().into_owned()),
            downloaded: true,
            reused: false,
            publication: None,
            track: None,
            label: None,
        });
    }

    let mut scripture_groups: Vec<ScriptureGroup> = Vec::new();
    if let Ok(references) = meeting::extract_page_scriptures(&epub_bytes, &week.page) {
        if !references.is_empty() {
            scripture_groups.push(ScriptureGroup {
                key: "activity".into(),
                references,
            });
        }
    }
    let mut study_scriptures: Vec<ScriptureRef> = Vec::new();

    // Images used by the Congregation Bible Study. The publication symbol and
    // page references come from this week's workbook citations, so a different
    // book or a revised edition is picked up without code changes.
    let mut study_publications: Vec<String> = Vec::new();
    for reference in &week.study_refs {
        if !study_publications.contains(&reference.publication) {
            study_publications.push(reference.publication.clone());
        }
    }
    let publications_cache = cache_dir.join("publicaciones");
    for publication in study_publications {
        let citations: Vec<meeting::StudyPublicationRef> = week
            .study_refs
            .iter()
            .filter(|reference| reference.publication == publication)
            .cloned()
            .collect();
        let publication_epub =
            match cached_publication_epub(&client, &publication, &language, &publications_cache) {
                Ok(bytes) => bytes,
                Err(error) => {
                    eprintln!(
                        "No se pudo obtener la publicación {publication} del Estudio bíblico: {error}"
                    );
                    continue;
                }
            };
        if let Ok(references) =
            meeting::extract_publication_scriptures(&publication_epub, &citations)
        {
            for reference in references {
                if !study_scriptures.contains(&reference) {
                    study_scriptures.push(reference);
                }
            }
        }
        match meeting::extract_publication_images(&publication_epub, &images_dir, &citations) {
            Ok(images) => {
                let image_names: Vec<String> =
                    images.iter().map(|image| image.name.clone()).collect();
                upgrade_images_to_xl(&client, &images_dir, &image_names);
                for image in images {
                    let path = images_dir.join(&image.name);
                    if !path.is_file() {
                        continue;
                    }
                    let path_text = path.to_string_lossy().into_owned();
                    if items
                        .iter()
                        .any(|item| item.path.as_deref() == Some(path_text.as_str()))
                    {
                        continue;
                    }
                    items.push(MeetingItem {
                        kind: "image".into(),
                        title: image.title,
                        path: Some(path_text),
                        downloaded: true,
                        reused: false,
                        publication: Some(publication.clone()),
                        track: None,
                        label: None,
                    });
                }
            }
            Err(error) => {
                eprintln!(
                    "No se pudieron extraer las imágenes de {publication} para el Estudio bíblico: {error}"
                );
            }
        }
    }
    if !study_scriptures.is_empty() {
        scripture_groups.push(ScriptureGroup {
            key: "study".into(),
            references: study_scriptures,
        });
    }
    let quality = cfg.calidad_descarga_multimedia.trim().to_ascii_lowercase();
    let allow_audio = cfg.mostrar_audiodescripciones;
    let songs_dir = meeting_songs_dir(cfg, base, &root);
    let previous_manifest: Option<MeetingManifest> = fs::read_to_string(root.join(".reunion.json"))
        .ok()
        .and_then(|text| serde_json::from_str(&text).ok());
    // Keep the titles from the previous manifest so reused files do not lose
    // their friendly names.
    let previous_titles: HashMap<String, String> = previous_manifest
        .as_ref()
        .map(|manifest| {
            manifest
                .items
                .iter()
                .filter_map(|item| {
                    item.path
                        .clone()
                        .map(|path| (path, item.title.clone()))
                })
                .collect()
        })
        .unwrap_or_default();
    // Manually imported files must survive weekly syncs.
    let previous_imported: Vec<MeetingItem> = previous_manifest
        .map(|manifest| {
            manifest
                .items
                .into_iter()
                .filter(|item| {
                    item.path.as_deref().is_some_and(|path| {
                        Path::new(path)
                            .components()
                            .any(|component| component.as_os_str() == "Importados")
                    })
                })
                .collect()
        })
        .unwrap_or_default();

    // Recorded songs used in the current week (songbook sjjm).
    for number in &week.songs {
        let url = media_url("sjjm", &language, *number, None);
        let chosen = fetch_items(&client, &url)
            .ok()
            .and_then(|media| choose_media(&media, &quality, allow_audio));
        let title = chosen
            .as_ref()
            .map(|item| item.title.clone())
            .unwrap_or_else(|| format!("Canción {number}"));
        if let Some(existing) =
            meeting::find_existing_media(&songs_dir, "sjjm", &language, None, *number)
        {
            items.push(MeetingItem {
                kind: "song".into(),
                title,
                path: Some(existing.to_string_lossy().into_owned()),
                downloaded: true,
                reused: true,
                publication: Some("sjjm".into()),
                track: Some(*number),
                label: None,
            });
            continue;
        }
        let Some(chosen) = chosen else {
            items.push(MeetingItem {
                kind: "song".into(),
                title,
                path: None,
                downloaded: false,
                reused: false,
                publication: Some("sjjm".into()),
                track: Some(*number),
                label: None,
            });
            continue;
        };
        let filename = meeting_filename(&chosen);
        let exact_path = songs_dir.join(&filename);
        if exact_path.exists() {
            items.push(MeetingItem {
                kind: "song".into(),
                title: chosen.title,
                path: Some(exact_path.to_string_lossy().into_owned()),
                downloaded: true,
                reused: true,
                publication: Some("sjjm".into()),
                track: Some(*number),
                label: Some(chosen.label),
            });
            continue;
        }
        let folder = songs_dir.to_string_lossy().into_owned();
        let id = format!("meeting-sjjm-{number}");
        match download_to_file(app, &chosen.url, &folder, &filename, chosen.size, &id) {
            Ok(path) => items.push(MeetingItem {
                kind: "song".into(),
                title: chosen.title,
                path: Some(path),
                downloaded: true,
                reused: false,
                publication: Some("sjjm".into()),
                track: Some(*number),
                label: Some(chosen.label),
            }),
            Err(_error) => items.push(MeetingItem {
                kind: "song".into(),
                title: chosen.title,
                path: None,
                downloaded: false,
                reused: false,
                publication: Some("sjjm".into()),
                track: Some(*number),
                label: Some(chosen.label),
            }),
        }
    }

    for reference in &week.videos {
        let is_song = is_song_publication(&reference.publication);
        let kind = if is_song { "song" } else { "video" };
        let target_dir = if is_song { &songs_dir } else { &videos_dir };
        let _ = fs::create_dir_all(target_dir);

        // Reuse an already downloaded copy (any quality). Videos are searched
        // across the whole meeting folder so an identical clip referenced by
        // a later workbook is not downloaded twice.
        let search_root = if is_song { &songs_dir } else { &root };
        if let Some(existing) = meeting::find_existing_media(
            search_root,
            &reference.publication,
            &language,
            reference.issue.as_deref(),
            reference.track,
        ) {
            let existing_path = existing.to_string_lossy().into_owned();
            let mut title = previous_titles
                .get(&existing_path)
                .filter(|title| !title_looks_like_file(title, &existing))
                .cloned()
                .unwrap_or_default();
            if title.is_empty() {
                // Reused files might come from an older manifest whose title
                // was just the raw file code (for example osg_S_016_r720P).
                // Ask jw.org for the real title without downloading the file
                // again.
                let url = media_url(
                    &reference.publication,
                    &language,
                    reference.track,
                    reference.issue.as_deref(),
                );
                title = fetch_items(&client, &url)
                    .ok()
                    .and_then(|media| choose_media(&media, &quality, allow_audio))
                    .map(|chosen| chosen.title.trim().to_string())
                    .filter(|candidate| {
                        !candidate.is_empty() && !title_looks_like_file(candidate, &existing)
                    })
                    .unwrap_or_default();
            }
            if title.is_empty() {
                title = existing
                    .file_stem()
                    .map(|s| s.to_string_lossy().into_owned())
                    .unwrap_or_else(|| format!("{} {}", reference.publication, reference.track));
            }
            items.push(MeetingItem {
                kind: kind.into(),
                title,
                path: Some(existing_path),
                downloaded: true,
                reused: true,
                publication: Some(reference.publication.clone()),
                track: Some(reference.track),
                label: None,
            });
            continue;
        }

        let url = media_url(
            &reference.publication,
            &language,
            reference.track,
            reference.issue.as_deref(),
        );
        let media_items = match fetch_items(&client, &url) {
            Ok(items) => items,
            Err(_) => {
                items.push(MeetingItem {
                    kind: kind.into(),
                    title: format!("{} {}", reference.publication, reference.track),
                    path: None,
                    downloaded: false,
                    reused: false,
                    publication: Some(reference.publication.clone()),
                    track: Some(reference.track),
                    label: None,
                });
                continue;
            }
        };
        let Some(chosen) = choose_media(&media_items, &quality, allow_audio) else {
            items.push(MeetingItem {
                kind: kind.into(),
                title: format!("{} {}", reference.publication, reference.track),
                path: None,
                downloaded: false,
                reused: false,
                publication: Some(reference.publication.clone()),
                track: Some(reference.track),
                label: None,
            });
            continue;
        };

        let filename = meeting_filename(&chosen);
        // Guard against a duplicated download when the exact file already
        // exists but the track search did not recognize it.
        let exact_path = target_dir.join(&filename);
        if exact_path.exists() {
            let path = exact_path.to_string_lossy().into_owned();
            let title = previous_titles
                .get(&path)
                .filter(|title| !title_looks_like_file(title, Path::new(&path)))
                .cloned()
                .unwrap_or_else(|| chosen.title.clone());
            items.push(MeetingItem {
                kind: kind.into(),
                title,
                path: Some(path),
                downloaded: true,
                reused: true,
                publication: Some(reference.publication.clone()),
                track: Some(reference.track),
                label: Some(chosen.label),
            });
            continue;
        }
        let folder = target_dir.to_string_lossy().into_owned();
        let id = format!("meeting-{}-{}", reference.publication, reference.track);
        match download_to_file(app, &chosen.url, &folder, &filename, chosen.size, &id) {
            Ok(path) => items.push(MeetingItem {
                kind: kind.into(),
                title: chosen.title,
                path: Some(path),
                downloaded: true,
                reused: false,
                publication: Some(reference.publication.clone()),
                track: Some(reference.track),
                label: Some(chosen.label),
            }),
            Err(_error) => items.push(MeetingItem {
                kind: kind.into(),
                title: chosen.title,
                path: None,
                downloaded: false,
                reused: false,
                publication: Some(reference.publication.clone()),
                track: Some(reference.track),
                label: Some(chosen.label),
            }),
        }
    }

    for imported in previous_imported {
        let exists = imported
            .path
            .as_deref()
            .is_some_and(|path| Path::new(path).is_file());
        if !exists {
            continue;
        }
        if let Some(path) = imported.path.as_deref() {
            if items.iter().any(|item| item.path.as_deref() == Some(path)) {
                continue;
            }
        }
        items.push(imported);
    }

    let items = reorder_items_by_guide(items, &week.guide_items);

    let manifest = MeetingManifest {
        issue,
        week: week.label.clone(),
        week_start: week.start.to_string(),
        week_end: week.end.to_string(),
        language,
        updated: now_secs(),
        items,
        parts: week.parts.clone(),
        scripture_groups,
        scripture_version: 1,
    };
    let text = serde_json::to_string_pretty(&manifest).map_err(|e| e.to_string())?;
    fs::write(root.join(".reunion.json"), text)
        .map_err(|e| format!("No se pudo guardar el manifiesto: {e}"))?;
    cleanup_old_meeting_files(cfg, base);
    Ok(manifest)
}

#[tauri::command]
async fn meeting_sync(app: AppHandle, state: State<'_, AppState>) -> Result<MeetingManifest, String> {
    let cfg = lock(&state.config).clone();
    let base = state.base_dir.clone();
    let app_sync = app.clone();
    let manifest = tauri::async_runtime::spawn_blocking(move || {
        sync_meeting_impl(&app_sync, &cfg, &base)
    })
    .await
    .map_err(|e| e.to_string())??;
    {
        let mut current = lock(&state.config);
        current.ultima_actualizacion_reunion = now_secs();
        let _ = persist_config(&app, &current);
    }
    Ok(manifest)
}

#[tauri::command]
fn meeting_manifest(state: State<AppState>) -> Option<MeetingManifest> {
    let cfg = lock(&state.config).clone();
    let path = meeting::midweek_dir(&cfg, &state.base_dir).join(".reunion.json");
    fs::read_to_string(path)
        .ok()
        .and_then(|text| serde_json::from_str(&text).ok())
}

fn shift_month(year: i32, month: u32, delta: i32) -> (i32, u32) {
    let total = year * 12 + (month as i32 - 1) + delta;
    (total.div_euclid(12), (total.rem_euclid(12) + 1) as u32)
}

fn study_issue_candidates(target: chrono::NaiveDate) -> Vec<String> {
    // The study edition normally goes on sale about two months before its
    // meeting dates; try nearby issues in case the schedule shifts.
    [-2, -1, -3, 0, -4]
        .iter()
        .map(|offset| {
            let (year, month) = shift_month(target.year(), target.month(), *offset);
            format!("{year}{month:02}")
        })
        .collect()
}

/// Fetch (or reuse the cached copy of) a full publication EPUB such as the
/// book currently used for the Congregation Bible Study. The API is queried on
/// every sync so an updated or replaced publication is picked up, but the
/// large EPUB is only downloaded again when jw.org points to a different file.
fn cached_publication_epub(
    client: &reqwest::blocking::Client,
    publication: &str,
    language: &str,
    cache_dir: &Path,
) -> Result<Vec<u8>, String> {
    let safe: String = publication
        .chars()
        .filter(|character| character.is_ascii_alphanumeric() || *character == '-')
        .collect();
    let safe_language: String = language
        .chars()
        .filter(|character| character.is_ascii_alphanumeric() || *character == '-')
        .collect();
    let key = format!(
        "{}_{}",
        if safe.is_empty() { "pub" } else { safe.as_str() },
        if safe_language.is_empty() { "S" } else { safe_language.as_str() }
    );
    fs::create_dir_all(cache_dir).map_err(|e| format!("No se pudo crear la caché: {e}"))?;
    let epub_path = cache_dir.join(format!("{key}.epub"));
    let url_path = cache_dir.join(format!("{key}.url"));

    let url = jworg::query_url(publication, language, &["EPUB".to_string()], "");
    let items = fetch_items(client, &url)?;
    let item = items
        .iter()
        .find(|item| item.format.eq_ignore_ascii_case("EPUB"))
        .ok_or_else(|| "La publicación no tiene versión EPUB".to_string())?;
    let cached_url = fs::read_to_string(&url_path)
        .ok()
        .map(|value| value.trim().to_string());
    if epub_path.is_file() && cached_url.as_deref() == Some(item.url.as_str()) {
        if let Ok(bytes) = fs::read(&epub_path) {
            if item.size == 0 || bytes.len() as u64 == item.size {
                return Ok(bytes);
            }
        }
    }
    let download = (|| -> Result<Vec<u8>, String> {
        let response = client
            .get(&item.url)
            .send()
            .map_err(|e| format!("No se pudo descargar la publicación: {e}"))?;
        if !response.status().is_success() {
            return Err(format!(
                "jw.org respondió HTTP {} al descargar la publicación",
                response.status()
            ));
        }
        Ok(response
            .bytes()
            .map_err(|e| format!("No se pudo leer la publicación: {e}"))?
            .to_vec())
    })();
    match download {
        Ok(bytes) => {
            let _ = fs::write(&epub_path, &bytes);
            let _ = fs::write(&url_path, &item.url);
            Ok(bytes)
        }
        Err(error) => {
            // A network hiccup should not remove already extracted images when
            // an older cached copy is still available.
            fs::read(&epub_path).map_err(|_| error)
        }
    }
}

fn fetch_publication_epub(
    client: &reqwest::blocking::Client,
    publication: &str,
    language: &str,
    issue: &str,
) -> Result<Vec<u8>, String> {
    let url = jworg::query_url(publication, language, &["EPUB".to_string()], issue);
    let items = fetch_items(client, &url)?;
    let item = items
        .iter()
        .find(|item| item.format.eq_ignore_ascii_case("EPUB"))
        .ok_or_else(|| "La publicación no tiene versión EPUB".to_string())?;
    let response = client
        .get(&item.url)
        .send()
        .map_err(|e| format!("No se pudo descargar la publicación: {e}"))?;
    if !response.status().is_success() {
        return Err(format!(
            "jw.org respondió HTTP {} al descargar la publicación",
            response.status()
        ));
    }
    Ok(response
        .bytes()
        .map_err(|e| format!("No se pudo leer la publicación: {e}"))?
        .to_vec())
}

fn sync_weekend_impl(
    app: &AppHandle,
    cfg: &Config,
    base: &Path,
) -> Result<MeetingManifest, String> {
    let language = {
        let trimmed = cfg.jw_language.trim().to_ascii_uppercase();
        if trimmed.is_empty() {
            "S".to_string()
        } else {
            trimmed
        }
    };
    let target = meeting::weekend_target_date();
    let root = meeting::weekend_dir(cfg, base);
    fs::create_dir_all(&root)
        .map_err(|e| format!("No se pudo crear la carpeta de fin de semana: {e}"))?;
    let cache_dir = root.join(".cache");
    let _ = fs::create_dir_all(&cache_dir);

    let client = reqwest::blocking::Client::builder()
        .user_agent(JW_USER_AGENT)
        .timeout(Duration::from_secs(180))
        .build()
        .map_err(|e| e.to_string())?;

    let mut chosen: Option<(String, meeting::StudyWeek)> = None;
    let mut last_error = String::new();
    for issue in study_issue_candidates(target) {
        let cache_path = cache_dir.join(format!("w_{language}_{issue}.epub"));
        let bytes = if cache_path.is_file() {
            match fs::read(&cache_path) {
                Ok(bytes) => bytes,
                Err(error) => {
                    last_error = format!("No se pudo leer la caché {issue}: {error}");
                    continue;
                }
            }
        } else {
            match fetch_publication_epub(&client, "w", &language, &issue) {
                Ok(bytes) => {
                    let _ = fs::write(&cache_path, &bytes);
                    bytes
                }
                Err(error) => {
                    last_error = format!("{issue}: {error}");
                    continue;
                }
            }
        };
        let weeks = match meeting::study_weeks_from_epub(&bytes, &issue) {
            Ok(weeks) => weeks,
            Err(error) => {
                last_error = format!("{issue}: {error}");
                continue;
            }
        };
        if let Some(week) = weeks
            .iter()
            .find(|week| target >= week.start && target <= week.end)
        {
            chosen = Some((issue, week.clone()));
            break;
        }
    }

    let Some((issue, week)) = chosen else {
        return Err(format!(
            "No se encontró el artículo de fin de semana para {}: {}",
            target, last_error
        ));
    };

    let issue_dir = root.join(&issue);
    let week_dir = issue_dir.join(week.start.to_string());
    let images_dir = week_dir.join("Imagenes");
    fs::create_dir_all(&images_dir)
        .map_err(|e| format!("No se pudo crear Imagenes: {e}"))?;

    let quality = cfg.calidad_descarga_multimedia.trim().to_ascii_lowercase();
    let allow_audio = cfg.mostrar_audiodescripciones;
    let songs_dir = meeting_songs_dir(cfg, base, &root);
    let mut items: Vec<MeetingItem> = Vec::new();

    // The EPUB must still be available for image extraction. Reuse the cached
    // copy from the selected issue.
    let cache_path = cache_dir.join(format!("w_{language}_{issue}.epub"));
    let bytes = fs::read(&cache_path)
        .map_err(|e| format!("No se pudo leer el EPUB de fin de semana: {e}"))?;
    let scripture_groups = match meeting::extract_page_scriptures(&bytes, &week.page) {
        Ok(references) if !references.is_empty() => vec![ScriptureGroup {
            key: "watchtower".into(),
            references,
        }],
        _ => Vec::new(),
    };
    let image_names = meeting::extract_images_named(&bytes, &images_dir, &week.images)
        .map_err(|e| format!("No se pudieron extraer las imágenes: {e}"))?;
    upgrade_images_to_xl(&client, &images_dir, &image_names);
    for name in image_names {
        let path = images_dir.join(&name);
        items.push(MeetingItem {
            kind: "image".into(),
            title: name,
            path: Some(path.to_string_lossy().into_owned()),
            downloaded: true,
            reused: false,
            publication: None,
            track: None,
            label: None,
        });
    }

    for number in &week.songs {
        let url = media_url("sjjm", &language, *number, None);
        let chosen_media = fetch_items(&client, &url)
            .ok()
            .and_then(|media| choose_media(&media, &quality, allow_audio));
        let title = chosen_media
            .as_ref()
            .map(|item| item.title.clone())
            .unwrap_or_else(|| format!("Canción {number}"));
        if let Some(existing) =
            meeting::find_existing_media(&songs_dir, "sjjm", &language, None, *number)
        {
            items.push(MeetingItem {
                kind: "song".into(),
                title,
                path: Some(existing.to_string_lossy().into_owned()),
                downloaded: true,
                reused: true,
                publication: Some("sjjm".into()),
                track: Some(*number),
                label: None,
            });
            continue;
        }
        let Some(chosen_media) = chosen_media else {
            items.push(MeetingItem {
                kind: "song".into(),
                title,
                path: None,
                downloaded: false,
                reused: false,
                publication: Some("sjjm".into()),
                track: Some(*number),
                label: None,
            });
            continue;
        };
        let filename = meeting_filename(&chosen_media);
        let exact_path = songs_dir.join(&filename);
        if exact_path.exists() {
            items.push(MeetingItem {
                kind: "song".into(),
                title: chosen_media.title,
                path: Some(exact_path.to_string_lossy().into_owned()),
                downloaded: true,
                reused: true,
                publication: Some("sjjm".into()),
                track: Some(*number),
                label: Some(chosen_media.label),
            });
            continue;
        }
        let folder = songs_dir.to_string_lossy().into_owned();
        let id = format!("weekend-sjjm-{number}");
        match download_to_file(app, &chosen_media.url, &folder, &filename, chosen_media.size, &id) {
            Ok(path) => items.push(MeetingItem {
                kind: "song".into(),
                title: chosen_media.title,
                path: Some(path),
                downloaded: true,
                reused: false,
                publication: Some("sjjm".into()),
                track: Some(*number),
                label: Some(chosen_media.label),
            }),
            Err(_error) => items.push(MeetingItem {
                kind: "song".into(),
                title: chosen_media.title,
                path: None,
                downloaded: false,
                reused: false,
                publication: Some("sjjm".into()),
                track: Some(*number),
                label: Some(chosen_media.label),
            }),
        }
    }

    items.sort_by_key(|item| match item.kind.as_str() {
        "image" => 0,
        "song" => 1,
        _ => 2,
    });
    let manifest = MeetingManifest {
        issue,
        week: week.label.clone(),
        week_start: week.start.to_string(),
        week_end: week.end.to_string(),
        language,
        updated: now_secs(),
        items,
        parts: week.parts.clone(),
        scripture_groups,
        scripture_version: 1,
    };
    let text = serde_json::to_string_pretty(&manifest).map_err(|e| e.to_string())?;
    fs::write(root.join(".reunion.json"), text)
        .map_err(|e| format!("No se pudo guardar el manifiesto de fin de semana: {e}"))?;
    cleanup_old_meeting_files(cfg, base);
    Ok(manifest)
}

#[tauri::command]
async fn weekend_sync(
    app: AppHandle,
    state: State<'_, AppState>,
) -> Result<MeetingManifest, String> {
    let cfg = lock(&state.config).clone();
    let base = state.base_dir.clone();
    let app_sync = app.clone();
    tauri::async_runtime::spawn_blocking(move || sync_weekend_impl(&app_sync, &cfg, &base))
        .await
        .map_err(|e| e.to_string())?
}

#[tauri::command]
fn weekend_manifest(state: State<AppState>) -> Option<MeetingManifest> {
    let cfg = lock(&state.config).clone();
    let path = meeting::weekend_dir(&cfg, &state.base_dir).join(".reunion.json");
    fs::read_to_string(path)
        .ok()
        .and_then(|text| serde_json::from_str(&text).ok())
}

fn import_files_impl(
    cfg: &Config,
    base: &Path,
    paths: Vec<String>,
) -> Result<MeetingManifest, String> {
    if paths.is_empty() {
        return Err("No se seleccionaron archivos".into());
    }
    let root = meeting::midweek_dir(cfg, base);
    let manifest_path = root.join(".reunion.json");
    let mut manifest: MeetingManifest = fs::read_to_string(&manifest_path)
        .ok()
        .and_then(|text| serde_json::from_str(&text).ok())
        .unwrap_or_else(|| MeetingManifest {
            issue: meeting::current_mwb_issue(),
            week: "Importados".into(),
            week_start: String::new(),
            week_end: String::new(),
            language: cfg.jw_language.clone(),
            updated: now_secs(),
            items: Vec::new(),
            parts: Vec::new(),
            scripture_groups: Vec::new(),
            scripture_version: 1,
        });
    if manifest.issue.trim().is_empty() {
        manifest.issue = meeting::current_mwb_issue();
    }

    // Import into the current week's folder when the manifest knows it;
    // otherwise keep a stable Importados folder for the issue.
    let target_dir = if manifest.week_start.trim().is_empty() {
        root.join(&manifest.issue).join("Importados")
    } else {
        root.join(&manifest.issue)
            .join(manifest.week_start.trim())
            .join("Importados")
    };
    fs::create_dir_all(&target_dir)
        .map_err(|e| format!("No se pudo crear la carpeta de importados: {e}"))?;

    let mut imported = 0usize;
    for source in paths {
        let source = PathBuf::from(source);
        if !source.is_file() {
            continue;
        }
        let Some(file_name) = source.file_name() else {
            continue;
        };
        let destination = target_dir.join(file_name);
        fs::copy(&source, &destination)
            .map_err(|e| format!("No se pudo importar {:?}: {e}", source))?;
        let extension = destination
            .extension()
            .and_then(|ext| ext.to_str())
            .unwrap_or_default()
            .to_ascii_lowercase();
        let kind = match MediaKind::from_extension(&extension) {
            MediaKind::Video => "video",
            MediaKind::Image => "image",
            MediaKind::Audio => "audio",
            _ => "video",
        };
        let destination_text = destination.to_string_lossy().into_owned();
        if manifest
            .items
            .iter()
            .any(|item| item.path.as_deref() == Some(destination_text.as_str()))
        {
            continue;
        }
        let title = source
            .file_stem()
            .map(|stem| stem.to_string_lossy().into_owned())
            .unwrap_or_else(|| "Archivo importado".into());
        manifest.items.push(MeetingItem {
            kind: kind.into(),
            title,
            path: Some(destination_text),
            downloaded: true,
            reused: false,
            publication: None,
            track: None,
            label: None,
        });
        imported += 1;
    }

    if imported == 0 {
        return Err("No se pudo importar ningún archivo válido".into());
    }
    manifest.updated = now_secs();
    let text = serde_json::to_string_pretty(&manifest).map_err(|e| e.to_string())?;
    fs::write(&manifest_path, text)
        .map_err(|e| format!("No se pudo guardar el manifiesto: {e}"))?;
    Ok(manifest)
}

#[tauri::command]
async fn import_files(
    state: State<'_, AppState>,
    paths: Vec<String>,
) -> Result<MeetingManifest, String> {
    let cfg = lock(&state.config).clone();
    let base = state.base_dir.clone();
    tauri::async_runtime::spawn_blocking(move || import_files_impl(&cfg, &base, paths))
        .await
        .map_err(|e| e.to_string())?
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct YearText {
    pub year: i32,
    pub text: String,
    pub source: String,
}

fn plain_html_text(html: &str) -> String {
    let mut out = String::new();
    let mut inside = false;
    for character in html.chars() {
        match character {
            '<' => inside = true,
            '>' => inside = false,
            _ if !inside => out.push(character),
            _ => {}
        }
    }
    out.replace("&nbsp;", " ")
        .replace("&#160;", " ")
        .replace("&amp;", "&")
        .replace("&quot;", "\"")
        .replace("&#39;", "'")
        .replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&mdash;", "—")
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
}

fn parse_year_text(html: &str, year: i32) -> Option<String> {
    let plain = plain_html_text(html);
    let needle = format!("{year},");
    let start = plain.find(&needle)?;
    let after = &plain[start + needle.len()..];
    let end = after
        .find("Publicaciones en español")
        .or_else(|| after.find("Cerrar sesión"))
        .unwrap_or_else(|| {
            after
                .char_indices()
                .nth(500)
                .map(|(index, _)| index)
                .unwrap_or(after.len())
        });
    let row = &after[..end];

    let open = row.find('“')?;
    let close = row[open..].find('”')? + open;
    let close_end = close + '”'.len_utf8();
    let quote = row[open..close_end].trim().to_string();
    let rest = &row[close_end..];
    let reference = rest
        .find('(')
        .and_then(|open_ref| rest[open_ref..].find(')').map(|close_ref| open_ref + close_ref))
        .map(|close_ref| {
            let open_ref = rest.find('(').unwrap_or(0);
            rest[open_ref..=close_ref]
                .replace("( ", "(")
                .replace(" )", ")")
                .replace(" :", ":")
                .trim()
                .to_string()
        });
    Some(match reference {
        Some(reference) if !reference.is_empty() => format!("{quote} {reference}"),
        _ => quote,
    })
}

/// Parse a Watchtower study article that states the yeartext for the year.
fn parse_yeartext_article(html: &str, year: i32, language: &str) -> Option<String> {
    let plain = plain_html_text(html)
        .replace('\u{200b}', " ")
        .replace('\u{200c}', " ");
    let markers: Vec<String> = if language == "E" {
        vec![
            format!("OUR YEARTEXT FOR {year}:"),
            format!("YEAR TEXT {year}:"),
            format!("YEARTEXT FOR {year}:"),
        ]
    } else {
        vec![
            format!("TEXTO DEL AÑO {year}:"),
            format!("TEXTO DEL ANO {year}:"),
        ]
    };
    let marker = markers.iter().find_map(|marker| {
        plain
            .find(marker.as_str())
            .map(|start| (start, marker.len()))
    })?;
    let after_marker = &plain[marker.0 + marker.1..];
    let open_quote = after_marker.find(['“', '"'])?;
    let open_len = after_marker[open_quote..].chars().next()?.len_utf8();
    let quote_body = &after_marker[open_quote + open_len..];
    let close_quote = quote_body.find(['”', '"'])?;
    let close_len = quote_body[close_quote..].chars().next()?.len_utf8();
    let quote = quote_body[..close_quote]
        .trim()
        .trim_end_matches(['.', ';'])
        .trim();
    if quote.is_empty() {
        return None;
    }
    let rest = &quote_body[close_quote + close_len..];
    let reference = if let Some(open) = rest.find('(') {
        rest[open + 1..]
            .find(')')
            .map(|close| rest[open + 1..open + 1 + close].trim().to_string())
    } else {
        let trimmed = rest
            .trim_start()
            .trim_start_matches(['—', '–', '-', '.', ' '])
            .trim_start();
        let mut parts: Vec<&str> = Vec::new();
        for token in trimmed.split_whitespace().take(8) {
            if token == "." || token == "|" {
                break;
            }
            parts.push(token);
            if token.contains(':') {
                break;
            }
        }
        if parts.is_empty() {
            None
        } else {
            Some(parts.join(" "))
        }
    }
    .filter(|value| !value.is_empty())
    .map(|value| {
        let collapsed = value.split_whitespace().collect::<Vec<_>>().join(" ");
        let mut split = collapsed.splitn(2, ' ');
        let first = split.next().unwrap_or("");
        let tail = split.next().unwrap_or("");
        let normalized_first = if !first.is_empty()
            && first.chars().filter(|c| c.is_alphabetic()).all(|c| c.is_uppercase())
        {
            let mut chars = first.chars();
            match chars.next() {
                Some(ch) => format!("{}{}", ch.to_ascii_uppercase(), chars.as_str().to_lowercase()),
                None => String::new(),
            }
        } else {
            first.to_string()
        };
        if tail.is_empty() {
            normalized_first
        } else {
            format!("{normalized_first} {tail}")
        }
    });
    Some(match reference {
        Some(reference) => format!("“{quote}” ({reference})"),
        None => format!("“{quote}”"),
    })
}

fn year_text_blocking(
    year: i32,
    language: String,
    cache_path: PathBuf,
) -> Result<YearText, String> {
    if let Ok(text) = fs::read_to_string(&cache_path) {
        if let Ok(cached) = serde_json::from_str::<YearText>(&text) {
            if cached.year == year {
                return Ok(cached);
            }
        }
    }
    let source = if language == "E" {
        "https://wol.jw.org/en/wol/d/r1/lp-e/1200276311"
    } else {
        "https://wol.jw.org/es/wol/d/r4/lp-s/1200276311"
    }
    .to_string();
    let client = reqwest::blocking::Client::builder()
        .user_agent(JW_USER_AGENT)
        .timeout(Duration::from_secs(60))
        .build()
        .map_err(|e| e.to_string())?;

    let mut result: Option<YearText> = None;
    if let Ok(response) = client.get(&source).send() {
        let status = response.status();
        if status.is_success() {
            if let Ok(html) = response.text() {
                if let Some(text) = parse_year_text(&html, year) {
                    result = Some(YearText {
                        year,
                        text,
                        source: source.clone(),
                    });
                }
            }
        }
    }

    if result.is_none() {
        // The WOL yeartext index is updated yearly. If the new year is not
        // listed there yet, read it from the January study Watchtower.
        let issue = format!("{year}01");
        if let Ok(bytes) = fetch_publication_epub(&client, "w", &language, &issue) {
            if let Ok(docs) = meeting::read_epub_xhtml(&bytes) {
                if let Some((name, text)) = docs
                    .into_iter()
                    .filter_map(|(name, html)| {
                        parse_yeartext_article(&html, year, &language)
                            .map(|text| (name, text))
                    })
                    .next()
                {
                    result = Some(YearText {
                        year,
                        text,
                        source: format!("jw.org w {issue} ({name})"),
                    });
                }
            }
        }
    }

    let result = result.ok_or_else(|| format!("No se encontró el texto del año {year}"))?;
    if let Ok(text) = serde_json::to_string_pretty(&result) {
        let _ = fs::write(&cache_path, text);
    }
    Ok(result)
}

#[tauri::command]
async fn year_text(
    app: AppHandle,
    year: Option<i32>,
    language: String,
) -> Result<YearText, String> {
    let year = year.unwrap_or_else(|| chrono::Local::now().year());
    let language = language.trim().to_ascii_uppercase();
    let language = if language.is_empty() {
        "S".to_string()
    } else {
        language
    };
    let cache_path = app_dir(&app).join(format!("year_text_{language}.json"));
    tauri::async_runtime::spawn_blocking(move || year_text_blocking(year, language, cache_path))
        .await
        .map_err(|e| e.to_string())?
}

#[tauri::command]
fn get_config(state: State<AppState>) -> Config {
    lock(&state.config).clone()
}

#[tauri::command]
fn get_base_dir(state: State<AppState>) -> String {
    state.base_dir.to_string_lossy().into_owned()
}

#[tauri::command]
fn save_config(app: AppHandle, state: State<AppState>, mut config: Config) -> Result<Config, String> {
    config.escala_interfaz = normalized_ui_scale(config.escala_interfaz);
    config.idioma_interfaz = normalized_ui_language(&config.idioma_interfaz);
    let mut current = lock(&state.config);
    *current = config.clone();
    drop(current);
    persist_config(&app, &config)?;
    let _ = app.emit("config-updated", &config);
    Ok(config)
}

/// Preview or restore the main-interface zoom while the settings slider is
/// being adjusted. The chosen percentage is persisted through `save_config`.
#[tauri::command]
fn set_ui_scale(app: AppHandle, percent: i32) -> Result<i32, String> {
    let percent = normalized_ui_scale(percent);
    if let Some(window) = app.get_webview_window("main") {
        window
            .set_zoom(percent as f64 / 100.0)
            .map_err(|e| e.to_string())?;
    }
    Ok(percent)
}

/// Adjust the countdown font size from the output window (mouse wheel) and
/// keep the main window/settings in sync. Persists the change.
#[tauri::command]
fn crono_set_size(app: AppHandle, state: State<AppState>, size: i32) -> Result<i32, String> {
    let size = size.clamp(32, 400);
    let snapshot = {
        let mut cfg = lock(&state.config);
        cfg.cuenta_atras.crono_size = size;
        cfg.clone()
    };
    persist_config(&app, &snapshot)?;
    let _ = app.emit("config-updated", &snapshot);
    Ok(size)
}

#[tauri::command]
fn scan_library(state: State<AppState>, base_dir: Option<String>) -> Library {
    let cfg = lock(&state.config).clone();
    let base = base_dir
        .map(PathBuf::from)
        .unwrap_or_else(|| state.base_dir.clone());
    let lib = library::scan(&cfg, &base, 10);
    *lock(&state.library) = lib.clone();
    lib
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct AmbientTrack {
    path: String,
    title: String,
}

fn collect_sjjm_videos(dir: &Path, depth: usize, out: &mut Vec<PathBuf>) {
    if depth > 6 {
        return;
    }
    let Ok(entries) = fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let name = entry.file_name();
        let name_text = name.to_string_lossy();
        if name_text.starts_with('.') {
            continue;
        }
        let Ok(file_type) = entry.file_type() else {
            continue;
        };
        let path = entry.path();
        if file_type.is_dir() {
            if !file_type.is_symlink() {
                collect_sjjm_videos(&path, depth + 1, out);
            }
        } else if file_type.is_file() {
            if !name_text.to_ascii_lowercase().starts_with("sjjm") {
                continue;
            }
            let extension = path
                .extension()
                .and_then(|value| value.to_str())
                .unwrap_or_default()
                .to_ascii_lowercase();
            if matches!(
                extension.as_str(),
                "mp4" | "mkv" | "webm" | "avi" | "mov" | "m4v" | "wmv" | "flv" | "mpg"
                    | "mpeg" | "ts" | "m2ts" | "mts" | "3gp" | "ogv"
            ) {
                out.push(path);
            }
        }
    }
}

#[tauri::command]
fn random_ambient_track(
    state: State<AppState>,
    exclude: Option<String>,
) -> Result<AmbientTrack, String> {
    let cfg = lock(&state.config).clone();
    let base = state.base_dir.clone();
    let mut roots: Vec<PathBuf> = Vec::new();
    for configured in [&cfg.carpeta_musica, &cfg.carpeta_canciones] {
        if !configured.trim().is_empty() {
            roots.push(crate::resolve_path(&base, configured));
        }
    }
    let mut seen_roots: std::collections::HashSet<String> = std::collections::HashSet::new();
    let mut files: Vec<PathBuf> = Vec::new();
    for root in roots {
        if !root.is_dir() {
            continue;
        }
        let key = root.to_string_lossy().into_owned();
        if !seen_roots.insert(key) {
            continue;
        }
        collect_sjjm_videos(&root, 0, &mut files);
    }
    {
        let library = lock(&state.library);
        for item in &library.items {
            if matches!(item.kind, MediaKind::Video)
                && item.name.to_ascii_lowercase().starts_with("sjjm")
            {
                files.push(PathBuf::from(&item.path));
            }
        }
    }
    let mut seen_files: std::collections::HashSet<String> = std::collections::HashSet::new();
    files.retain(|path| seen_files.insert(path.to_string_lossy().into_owned()));
    if files.is_empty() {
        return Err("No se encontraron canciones en la computadora".into());
    }
    let excluded = exclude.unwrap_or_default();
    let filtered: Vec<PathBuf> = if files.len() > 1 {
        files
            .iter()
            .filter(|path| path.to_string_lossy() != excluded)
            .cloned()
            .collect()
    } else {
        Vec::new()
    };
    let pool = if filtered.is_empty() { &files } else { &filtered };
    let seed = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|duration| duration.as_nanos() as usize)
        .unwrap_or(0);
    let chosen = &pool[seed % pool.len()];
    let title = chosen
        .file_stem()
        .and_then(|value| value.to_str())
        .unwrap_or("Música ambiente")
        .to_string();
    Ok(AmbientTrack {
        path: chosen.to_string_lossy().into_owned(),
        title,
    })
}

#[tauri::command]
fn load_profiles(app: AppHandle, state: State<AppState>) -> Vec<Profile> {
    let imported = app_dir(&app).join("perfiles.txt");
    let path = if imported.exists() {
        imported
    } else {
        state.base_dir.join("perfiles.txt")
    };
    profiles::load_profiles(&path).unwrap_or_default()
}

#[tauri::command]
fn read_song(path: String) -> Result<Song, String> {
    let bytes = fs::read(&path).map_err(|e| e.to_string())?;
    let body = library::decode_text(&bytes);
    let stem = PathBuf::from(&path)
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("Cancion")
        .to_string();
    let digits: String = stem.chars().take_while(|c| c.is_ascii_digit()).collect();
    let number = if digits.is_empty() {
        None
    } else {
        Some(digits.trim_start_matches('0').to_string())
    };
    let title = stem
        .trim_start_matches(|c: char| c.is_ascii_digit())
        .trim_start_matches(['-', '.', ' ', '_'])
        .trim()
        .to_string();
    Ok(Song {
        path,
        number,
        title: if title.is_empty() { stem } else { title },
        body,
    })
}

#[tauri::command]
fn open_list(path: String) -> Result<ParsedList, String> {
    lists::parse_list_file(std::path::Path::new(&path)).map_err(|e| e.to_string())
}

#[tauri::command]
fn open_bible(app: AppHandle, state: State<AppState>, path: String) -> Result<EpubInfo, String> {
    let book = bible::open_epub(Path::new(&path))?;
    let info = book.info();
    *lock(&state.bible) = Some(book);
    {
        let mut cfg = lock(&state.config);
        cfg.biblia.epub_path = path;
        let snapshot = cfg.clone();
        drop(cfg);
        // Losing the path on disk should not prevent reading the EPUB now.
        let _ = persist_config(&app, &snapshot);
    }
    Ok(info)
}

/// Download (or reuse) the Bible EPUB automatically. The file lives inside
/// the application data folder, so the user never has to pick a path.
#[tauri::command]
async fn ensure_bible(app: AppHandle, state: State<'_, AppState>) -> Result<EpubInfo, String> {
    let cfg = lock(&state.config).clone();
    let language = {
        let trimmed = cfg.jw_language.trim().to_ascii_uppercase();
        if trimmed.is_empty() {
            "S".to_string()
        } else {
            trimmed
        }
    };
    let safe_language: String = language
        .chars()
        .filter(|character| character.is_ascii_alphanumeric())
        .collect();
    let language = if safe_language.is_empty() {
        "S".to_string()
    } else {
        safe_language
    };
    let directory = bible_storage_dir(&app);
    let path = directory.join(format!("nwt_{language}.epub"));
    let app_for_download = app.clone();
    let (book, path_text) = tauri::async_runtime::spawn_blocking(move || {
        let _ = app_for_download.emit("bible-download", true);
        let result = (|| -> Result<(EpubBook, String), String> {
            if path.is_file() {
                if let Ok(book) = bible::open_epub(&path) {
                    return Ok((book, path.to_string_lossy().into_owned()));
                }
            }
            let client = reqwest::blocking::Client::builder()
                .user_agent(JW_USER_AGENT)
                .timeout(Duration::from_secs(900))
                .build()
                .map_err(|e| e.to_string())?;
            let url = jworg::query_url("nwt", &language, &["EPUB".to_string()], "");
            let items = fetch_items(&client, &url)?;
            let item = items
                .iter()
                .find(|item| item.format.eq_ignore_ascii_case("EPUB"))
                .ok_or_else(|| "La Biblia no tiene versión EPUB para ese idioma".to_string())?;
            let response = client
                .get(&item.url)
                .send()
                .map_err(|e| format!("No se pudo descargar la Biblia: {e}"))?;
            if !response.status().is_success() {
                return Err(format!(
                    "jw.org respondió HTTP {} al descargar la Biblia",
                    response.status()
                ));
            }
            let bytes = response
                .bytes()
                .map_err(|e| format!("No se pudo leer la Biblia: {e}"))?;
            if bytes.is_empty() {
                return Err("La descarga de la Biblia está vacía".into());
            }
            let part = path.with_extension("epub.part");
            fs::write(&part, &bytes).map_err(|e| format!("No se pudo guardar la Biblia: {e}"))?;
            if let Err(error) = bible::open_epub(&part) {
                let _ = fs::remove_file(&part);
                return Err(format!("El EPUB de la Biblia no es válido: {error}"));
            }
            if path.exists() {
                let _ = fs::remove_file(&path);
            }
            fs::rename(&part, &path)
                .map_err(|e| format!("No se pudo finalizar la Biblia: {e}"))?;
            let book = bible::open_epub(&path)?;
            Ok((book, path.to_string_lossy().into_owned()))
        })();
        let _ = app_for_download.emit("bible-download", false);
        result
    })
    .await
    .map_err(|e| e.to_string())??;
    let info = book.info();
    *lock(&state.bible) = Some(book);
    {
        let mut current = lock(&state.config);
        current.biblia.epub_path = path_text;
        let snapshot = current.clone();
        drop(current);
        let _ = persist_config(&app, &snapshot);
    }
    Ok(info)
}

#[tauri::command]
fn bible_info(state: State<AppState>) -> Option<EpubInfo> {
    lock(&state.bible).as_ref().map(|book| book.info())
}

#[tauri::command]
fn bible_read(state: State<AppState>, href: String) -> Result<Section, String> {
    let guard = lock(&state.bible);
    let book = guard
        .as_ref()
        .ok_or_else(|| "No hay ningún EPUB abierto".to_string())?;
    bible::read_section(book, &href)
}

#[tauri::command]
fn close_bible(state: State<AppState>) {
    *lock(&state.bible) = None;
}

#[tauri::command]
fn import_legacy_profiles(app: AppHandle, dir: String) -> Result<Vec<Profile>, String> {
    let base = PathBuf::from(dir.trim());
    let candidate = if base.is_file() {
        base
    } else {
        let direct = base.join("perfiles.txt");
        let nested = base.join("JMultimedia").join("perfiles.txt");
        if direct.is_file() {
            direct
        } else if nested.is_file() {
            nested
        } else {
            return Err(format!("No se encontró perfiles.txt en {}", base.display()));
        }
    };
    let list = profiles::load_profiles(&candidate).map_err(|e| e.to_string())?;
    if list.is_empty() {
        return Err("El perfiles.txt no contiene perfiles válidos".into());
    }
    let dest = app_dir(&app).join("perfiles.txt");
    fs::copy(&candidate, &dest).map_err(|e| format!("No se pudo copiar: {e}"))?;
    Ok(list)
}

#[tauri::command]
fn crono_load(state: State<AppState>, assignments: Vec<Assignment>) -> CountdownSnapshot {
    let mut engine = lock(&state.crono);
    engine.load(assignments);
    let views = engine.views();
    drop(engine);
    *lock(&state.remote_state.list) = views;
    snapshot_of(&state)
}

#[tauri::command]
fn crono_update(state: State<AppState>, assignments: Vec<Assignment>) -> CountdownSnapshot {
    let mut engine = lock(&state.crono);
    engine.update_assignments(assignments);
    let views = engine.views();
    drop(engine);
    *lock(&state.remote_state.list) = views;
    snapshot_of(&state)
}

fn snapshot_of(state: &AppState) -> CountdownSnapshot {
    let (c1, c2) = {
        let cfg = lock(&state.config);
        (
            cfg.cuenta_atras.crono_color_fuente.0.clone(),
            cfg.cuenta_atras.crono_color_fondo.0.clone(),
        )
    };
    let snap = lock(&state.crono).snapshot(&c1, &c2);
    *lock(&state.remote_state.snapshot) = snap.clone();
    snap
}

#[tauri::command]
fn crono_start(state: State<AppState>) -> CountdownSnapshot {
    lock(&state.crono).start();
    snapshot_of(&state)
}

#[tauri::command]
fn crono_stop(state: State<AppState>) -> CountdownSnapshot {
    // "Detener" ends the current part and selects the next one (paused).
    lock(&state.crono).next();
    snapshot_of(&state)
}

#[tauri::command]
fn crono_reset(state: State<AppState>) -> CountdownSnapshot {
    lock(&state.crono).reset();
    snapshot_of(&state)
}

#[tauri::command]
fn crono_next(state: State<AppState>) -> CountdownSnapshot {
    lock(&state.crono).next();
    snapshot_of(&state)
}

#[tauri::command]
fn crono_prev(state: State<AppState>) -> CountdownSnapshot {
    lock(&state.crono).prev();
    snapshot_of(&state)
}

#[tauri::command]
fn crono_set_index(state: State<AppState>, index: usize) -> CountdownSnapshot {
    lock(&state.crono).set_index(index);
    snapshot_of(&state)
}

#[tauri::command]
fn crono_snapshot(state: State<AppState>) -> CountdownSnapshot {
    snapshot_of(&state)
}

const JW_USER_AGENT: &str = "Mozilla/5.0 (X11; Linux x86_64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/131 Safari/537.36";

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DownloadProgress {
    pub id: String,
    pub received: u64,
    pub total: u64,
    pub done: bool,
    pub error: Option<String>,
    pub path: Option<String>,
}

#[tauri::command]
async fn jw_query(
    publication: String,
    language: String,
    formats: Vec<String>,
    issue: String,
) -> Result<JwResult, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let url = jworg::query_url(&publication, &language, &formats, &issue);
        let client = reqwest::blocking::Client::builder()
            .user_agent(JW_USER_AGENT)
            .timeout(Duration::from_secs(60))
            .build()
            .map_err(|e| e.to_string())?;
        let response = client
            .get(&url)
            .send()
            .map_err(|e| format!("No se pudo conectar con jw.org: {e}"))?;
        let status = response.status();
        let text = response.text().map_err(|e| e.to_string())?;
        if !status.is_success() {
            return Err(jworg::parse_error(&text)
                .unwrap_or_else(|| format!("jw.org respondió HTTP {status}")));
        }
        jworg::parse_response(&text)
    })
    .await
    .map_err(|e| e.to_string())?
}

fn safe_filename(name: &str) -> String {
    let base = name
        .rsplit(['/', '\\'])
        .next()
        .unwrap_or("archivo")
        .trim_matches([' ', '.']);
    let cleaned: String = base
        .chars()
        .map(|c| {
            if c.is_control() || matches!(c, '/' | '\\' | ':' | '*' | '?' | '"' | '<' | '>' | '|') {
                '_'
            } else {
                c
            }
        })
        .collect();
    if cleaned.is_empty() {
        "archivo".into()
    } else {
        cleaned
    }
}

fn unique_download_path(dir: &Path, filename: &str) -> PathBuf {
    let filename = safe_filename(filename);
    let candidate = dir.join(&filename);
    if !candidate.exists() {
        return candidate;
    }
    let path = Path::new(&filename);
    let stem = path
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("archivo");
    let extension = path.extension().and_then(|s| s.to_str()).unwrap_or("");
    for index in 2..10_000 {
        let name = if extension.is_empty() {
            format!("{stem} ({index})")
        } else {
            format!("{stem} ({index}).{extension}")
        };
        let candidate = dir.join(name);
        if !candidate.exists() {
            return candidate;
        }
    }
    dir.join(filename)
}

fn emit_download(
    app: &AppHandle,
    id: &str,
    received: u64,
    total: u64,
    done: bool,
    error: Option<String>,
    path: Option<String>,
) {
    let _ = app.emit(
        "jw-download",
        DownloadProgress {
            id: id.to_string(),
            received,
            total,
            done,
            error,
            path,
        },
    );
}

fn download_to_file(
    app: &AppHandle,
    url: &str,
    folder: &str,
    filename: &str,
    expected_size: u64,
    id: &str,
) -> Result<String, String> {
    if !(url.starts_with("https://") || url.starts_with("http://")) {
        return Err("URL de descarga no válida".into());
    }
    let folder = if folder.trim().is_empty() {
        PathBuf::from(".")
    } else {
        PathBuf::from(folder)
    };
    fs::create_dir_all(&folder).map_err(|e| format!("No se pudo crear la carpeta: {e}"))?;

    let final_path = unique_download_path(&folder, filename);
    let part_name = format!(
        ".{}.part",
        final_path
            .file_name()
            .and_then(|s| s.to_str())
            .unwrap_or("descarga")
    );
    let part_path = folder.join(part_name);

    let client = reqwest::blocking::Client::builder()
        .user_agent(JW_USER_AGENT)
        .timeout(Duration::from_secs(900))
        .build()
        .map_err(|e| e.to_string())?;

    let result = (|| -> Result<u64, String> {
        let mut response = client
            .get(url)
            .send()
            .map_err(|e| format!("No se pudo descargar: {e}"))?;
        let status = response.status();
        if !status.is_success() {
            return Err(format!("jw.org respondió HTTP {status}"));
        }
        let total = response.content_length().unwrap_or(expected_size);
        emit_download(app, id, 0, total, false, None, None);
        let mut file = fs::File::create(&part_path)
            .map_err(|e| format!("No se pudo crear el archivo: {e}"))?;
        let mut buffer = vec![0u8; 64 * 1024];
        let mut received = 0u64;
        let mut last_emit = Instant::now();
        loop {
            let read = response
                .read(&mut buffer)
                .map_err(|e| format!("Error de red: {e}"))?;
            if read == 0 {
                break;
            }
            file.write_all(&buffer[..read])
                .map_err(|e| format!("Error de escritura: {e}"))?;
            received += read as u64;
            if last_emit.elapsed() >= Duration::from_millis(150) {
                emit_download(app, id, received, total, false, None, None);
                last_emit = Instant::now();
            }
        }
        file.flush().map_err(|e| e.to_string())?;
        drop(file);
        fs::rename(&part_path, &final_path)
            .map_err(|e| format!("No se pudo finalizar el archivo: {e}"))?;
        Ok(received)
    })();

    match result {
        Ok(received) => {
            let path = final_path.to_string_lossy().into_owned();
            emit_download(app, id, received, received, true, None, Some(path.clone()));
            Ok(path)
        }
        Err(error) => {
            let _ = fs::remove_file(&part_path);
            emit_download(app, id, 0, 0, true, Some(error.clone()), None);
            Err(error)
        }
    }
}

#[tauri::command]
async fn jw_download(
    app: AppHandle,
    url: String,
    folder: String,
    filename: String,
    expected_size: u64,
    id: String,
) -> Result<String, String> {
    tauri::async_runtime::spawn_blocking(move || {
        download_to_file(&app, &url, &folder, &filename, expected_size, &id)
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
fn default_download_dir(app: AppHandle, state: State<AppState>) -> String {
    let configured = lock(&state.config).carpeta_descargas.clone();
    if !configured.trim().is_empty() {
        return crate::resolve_path(&state.base_dir, &configured)
            .to_string_lossy()
            .into_owned();
    }
    let home = state.base_dir.clone();
    let local = [home.join("Descargas"), home.join("Downloads")]
        .into_iter()
        .find(|path| path.is_dir());
    let base = local
        .or_else(|| app.path().download_dir().ok().filter(|path| path != &home))
        .unwrap_or(home);
    base.join("JW Multimedia").to_string_lossy().into_owned()
}

fn resolve_path(base: &Path, value: &str) -> PathBuf {
    let value = value.trim();
    if let Some(rest) = value.strip_prefix("~/") {
        return base.join(rest);
    }
    let path = PathBuf::from(value);
    if path.is_absolute() {
        path
    } else {
        base.join(path)
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MonitorInfo {
    pub index: usize,
    pub name: String,
    pub width: u32,
    pub height: u32,
}

#[tauri::command]
fn list_monitors(app: AppHandle) -> Vec<MonitorInfo> {
    let monitors = app.available_monitors().unwrap_or_default();
    monitors
        .into_iter()
        .enumerate()
        .map(|(index, monitor)| MonitorInfo {
            index: index + 1,
            name: monitor
                .name()
                .cloned()
                .unwrap_or_else(|| format!("Pantalla {}", index + 1)),
            width: monitor.size().width,
            height: monitor.size().height,
        })
        .collect()
}

fn find_ffmpeg() -> Option<PathBuf> {
    if let Ok(path) = std::env::var("JWM_FFMPEG") {
        let path = PathBuf::from(path);
        if path.is_file() {
            return Some(path);
        }
    }
    if let Some(path) = std::env::var_os("PATH") {
        for dir in std::env::split_paths(&path) {
            for name in ["ffmpeg", "ffmpeg.exe"] {
                let candidate = dir.join(name);
                if candidate.is_file() {
                    return Some(candidate);
                }
            }
        }
    }
    let fallback = PathBuf::from("/usr/bin/ffmpeg");
    fallback.is_file().then_some(fallback)
}

/// Extract a representative frame from a local video with ffmpeg and keep it
/// in the app cache. Every video in the library can use this as a thumbnail
/// fallback when jw.org has no official image for that publication.
fn local_video_poster(app: &AppHandle, path: &str) -> Option<String> {
    use std::hash::{Hash, Hasher};
    let ffmpeg = find_ffmpeg()?;
    let cache = app.path().app_cache_dir().ok()?.join("posters");
    fs::create_dir_all(&cache).ok()?;
    // The default `**` scope skips dot-directories on Unix, so the cache
    // under ~/.cache needs to be allowed explicitly for the poster <img>.
    let _ = app.asset_protocol_scope().allow_directory(&cache, true);
    let metadata = fs::metadata(path).ok()?;
    let mut hasher = std::collections::hash_map::DefaultHasher::new();
    // Bump when the poster extraction changes so stale black frames are
    // not reused from the cache.
    "poster-v2".hash(&mut hasher);
    path.hash(&mut hasher);
    metadata.len().hash(&mut hasher);
    metadata
        .modified()
        .ok()
        .and_then(|time| time.duration_since(std::time::UNIX_EPOCH).ok())
        .map(|duration| duration.as_secs())
        .hash(&mut hasher);
    let output = cache.join(format!("{:016x}.jpg", hasher.finish()));
    if output.is_file() && fs::metadata(&output).map(|m| m.len() > 0).unwrap_or(false) {
        return Some(output.to_string_lossy().into_owned());
    }
    // `thumbnail` picks a representative (non-black) frame instead of
    // blindly taking the first second, which is often a fade-in.
    let render = |seek: Option<&str>| -> bool {
        let mut command = std::process::Command::new(&ffmpeg);
        command.args(["-y", "-loglevel", "error"]);
        if let Some(seek) = seek {
            command.args(["-ss", seek]);
        }
        command
            .arg("-i")
            .arg(path)
            .args([
                "-vf",
                "thumbnail=100,scale=1280:-2",
                "-frames:v",
                "1",
                "-q:v",
                "3",
            ])
            .arg(&output)
            .status()
            .map(|status| status.success())
            .unwrap_or(false)
    };
    if !render(None) && !render(Some("2")) {
        let _ = fs::remove_file(&output);
        return None;
    }
    if output.is_file() {
        Some(output.to_string_lossy().into_owned())
    } else {
        None
    }
}

#[tauri::command]
async fn video_poster(app: AppHandle, path: String) -> Result<Option<String>, String> {
    tauri::async_runtime::spawn_blocking(move || Ok(local_video_poster(&app, &path)))
        .await
        .map_err(|e| e.to_string())?
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct VideoMeta {
    pub title: String,
    #[serde(default)]
    pub thumbnail: Option<String>,
    #[serde(default)]
    pub duration: Option<f64>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct VideoTrackCacheEntry {
    #[serde(default)]
    updated: u64,
    #[serde(default)]
    title: String,
    #[serde(default)]
    thumbnail: Option<String>,
    #[serde(default)]
    duration: Option<f64>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct VideoMetaCache {
    #[serde(default)]
    tracks: HashMap<String, VideoTrackCacheEntry>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct VideoCode {
    publication: String,
    language: String,
    issue: Option<String>,
    track: i32,
}

/// Parse jw.org media filenames such as `jwb_S_201903_03_r720P`,
/// `jwb_S_201903_03` or `sjjm_S_164_r720P`.
fn parse_video_code(stem: &str) -> Option<VideoCode> {
    let parts: Vec<&str> = stem.split('_').filter(|part| !part.is_empty()).collect();
    if parts.len() < 3 {
        return None;
    }
    let publication = parts[0].trim();
    if publication.is_empty() || !publication.chars().all(|c| c.is_ascii_alphanumeric()) {
        return None;
    }
    let language = parts[1].trim();
    if language.is_empty()
        || language.len() > 4
        || !language.chars().all(|c| c.is_ascii_alphabetic())
    {
        return None;
    }
    let mut resolution_idx = None;
    for (index, part) in parts.iter().enumerate().skip(2) {
        let lower = part.to_ascii_lowercase();
        if lower.starts_with('r') && lower.ends_with('p') && lower.len() >= 3 {
            let digits = &lower[1..lower.len() - 1];
            if !digits.is_empty() && digits.chars().all(|c| c.is_ascii_digit()) {
                resolution_idx = Some(index);
                break;
            }
        }
    }
    let track_idx = match resolution_idx {
        Some(index) if index > 2 => index - 1,
        Some(_) => return None,
        None => (2..parts.len())
            .rev()
            .find(|&index| {
                !parts[index].is_empty() && parts[index].chars().all(|c| c.is_ascii_digit())
            })?,
    };
    let track = parts[track_idx].parse::<i32>().ok()?;
    if track <= 0 {
        return None;
    }
    let issue = if track_idx >= 3 {
        let candidate = parts[track_idx - 1];
        if candidate.len() == 6 && candidate.chars().all(|c| c.is_ascii_digit()) {
            Some(candidate.to_string())
        } else {
            None
        }
    } else {
        None
    };
    Some(VideoCode {
        publication: publication.to_string(),
        language: language.to_ascii_uppercase(),
        issue,
        track,
    })
}

fn fetch_video_track_group(
    client: &reqwest::blocking::Client,
    code: &VideoCode,
) -> Result<Vec<JwItem>, String> {
    let url = match code.issue.as_deref() {
        Some(issue) if !issue.is_empty() => {
            jworg::query_url(&code.publication, &code.language, &["MP4".to_string()], issue)
        }
        _ => media_url(&code.publication, &code.language, code.track, None),
    };
    fetch_items(client, &url)
}

fn cache_video_tracks(
    cache: &mut VideoMetaCache,
    code: &VideoCode,
    items: &[JwItem],
    now: u64,
) -> bool {
    let mut changed = false;
    for item in items {
        if item.track <= 0 || item.title.trim().is_empty() {
            continue;
        }
        let key = format!(
            "{}|{}|{}|{}",
            code.publication,
            code.language,
            code.issue.as_deref().unwrap_or(""),
            item.track
        );
        let entry = cache.tracks.entry(key).or_default();
        if entry.title.trim().is_empty() || entry.updated < now {
            entry.updated = now;
            changed = true;
        }
        if entry.title != item.title {
            entry.title = item.title.clone();
            changed = true;
        }
        if entry.thumbnail.is_none() && item.thumbnail.is_some() {
            entry.thumbnail = item.thumbnail.clone();
            changed = true;
        }
        if entry.duration.is_none() && item.duration > 0.0 {
            entry.duration = Some(item.duration);
            changed = true;
        }
    }
    changed
}

fn cache_video_thumbnail(
    client: &reqwest::blocking::Client,
    app: &AppHandle,
    url: &str,
) -> Option<String> {
    use std::hash::{Hash, Hasher};
    let trimmed = url.trim();
    if trimmed.is_empty() {
        return None;
    }
    let cache_dir = app.path().app_cache_dir().ok()?.join("video_thumbs");
    fs::create_dir_all(&cache_dir).ok()?;
    let _ = app.asset_protocol_scope().allow_directory(&cache_dir, true);
    let mut hasher = std::collections::hash_map::DefaultHasher::new();
    "video-thumb-v1".hash(&mut hasher);
    trimmed.hash(&mut hasher);
    let output = cache_dir.join(format!("{:016x}.jpg", hasher.finish()));
    if output.is_file() && fs::metadata(&output).map(|m| m.len() > 0).unwrap_or(false) {
        return Some(output.to_string_lossy().into_owned());
    }
    let response = client.get(trimmed).send().ok()?;
    if !response.status().is_success() {
        return None;
    }
    let bytes = response.bytes().ok()?;
    if bytes.is_empty() {
        return None;
    }
    fs::write(&output, &bytes).ok()?;
    Some(output.to_string_lossy().into_owned())
}

/// Resolve original jw.org titles and official thumbnails for local video
/// files based on their media code in the filename. Results are cached on
/// disk so titles and thumbnails keep working offline. When jw.org has no
/// thumbnail (or the filename is not a jw.org code), a frame extracted from
/// the local video is returned so every video card has a real thumbnail.
#[tauri::command]
async fn video_metadata(
    app: AppHandle,
    paths: Vec<String>,
) -> Result<HashMap<String, VideoMeta>, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let cache_path = app_dir(&app).join("video_meta.json");
        let mut cache: VideoMetaCache = fs::read_to_string(&cache_path)
            .ok()
            .and_then(|text| serde_json::from_str(&text).ok())
            .unwrap_or_default();
        let client = reqwest::blocking::Client::builder()
            .user_agent(JW_USER_AGENT)
            .timeout(Duration::from_secs(20))
            .build()
            .map_err(|e| e.to_string())?;
        let now = now_secs();
        let fresh_window = 30 * 24 * 3600;
        let retry_window = 15 * 60;
        let mut dirty = false;
        let mut out = HashMap::new();
        for path in paths {
            let mut title = String::new();
            let mut duration = None;
            let mut thumbnail = None;
            if let Some(code) = Path::new(&path)
                .file_stem()
                .and_then(|stem| stem.to_str())
                .and_then(parse_video_code)
            {
                let key = format!(
                    "{}|{}|{}|{}",
                    code.publication,
                    code.language,
                    code.issue.as_deref().unwrap_or(""),
                    code.track
                );
                let should_fetch = match cache.tracks.get(&key) {
                    Some(entry) if !entry.title.trim().is_empty() => {
                        now.saturating_sub(entry.updated) >= fresh_window
                    }
                    Some(entry) => now.saturating_sub(entry.updated) >= retry_window,
                    None => true,
                };
                if should_fetch {
                    match fetch_video_track_group(&client, &code) {
                        Ok(items) => {
                            if cache_video_tracks(&mut cache, &code, &items, now) {
                                dirty = true;
                            }
                            if !cache.tracks.contains_key(&key) {
                                let entry = cache.tracks.entry(key.clone()).or_default();
                                entry.updated = now;
                                dirty = true;
                            }
                        }
                        Err(_) => {
                            let entry = cache.tracks.entry(key.clone()).or_default();
                            entry.updated = now;
                            dirty = true;
                        }
                    }
                }
                if let Some(entry) = cache.tracks.get(&key).cloned() {
                    title = entry.title;
                    duration = entry.duration;
                    thumbnail = entry
                        .thumbnail
                        .as_deref()
                        .and_then(|url| cache_video_thumbnail(&client, &app, url));
                }
            }
            if thumbnail.is_none() {
                thumbnail = local_video_poster(&app, &path);
            }
            out.insert(
                path,
                VideoMeta {
                    title,
                    thumbnail,
                    duration,
                },
            );
        }
        if dirty {
            if let Ok(text) = serde_json::to_string_pretty(&cache) {
                let _ = fs::write(&cache_path, text);
            }
        }
        Ok(out)
    })
    .await
    .map_err(|e| e.to_string())?
}

struct ExternalPlayer(std::process::Child);

impl Drop for ExternalPlayer {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

fn stop_external(state: &AppState) {
    state.video_generation.fetch_add(1, Ordering::SeqCst);
    if let Some(mut player) = lock(&state.external_player).take() {
        let _ = player.0.kill();
        let _ = player.0.wait();
    }
}

fn find_ffplay() -> Option<PathBuf> {
    if let Ok(path) = std::env::var("JWM_FFPLAY") {
        let path = PathBuf::from(path);
        if path.is_file() {
            return Some(path);
        }
    }
    let path = std::env::var_os("PATH")?;
    for dir in std::env::split_paths(&path) {
        let candidate = dir.join("ffplay");
        if candidate.is_file() {
            return Some(candidate);
        }
    }
    let fallback = PathBuf::from("/usr/bin/ffplay");
    fallback.is_file().then_some(fallback)
}

#[cfg(target_os = "linux")]
fn spawn_external_video(app: &AppHandle, state: &AppState, path: &str) -> bool {
    let Some(ffplay) = find_ffplay() else {
        return false;
    };
    let monitor = {
        let cfg = lock(&state.config);
        cfg.monitor_multimedia
    };
    let volume = lock(&state.config).volumen.clamp(0, 100);
    let monitors = app.available_monitors().unwrap_or_default();
    let (left, top, width, height, display_index) = if monitors.is_empty() {
        (0, 0, 1920, 1080, 0usize)
    } else {
        let index = ((monitor.max(1) - 1) as usize).min(monitors.len() - 1);
        let screen = &monitors[index];
        let position = screen.position();
        let size = screen.size();
        (position.x, position.y, size.width, size.height, index)
    };

    stop_external(state);
    let mut command = std::process::Command::new(ffplay);
    command
        .arg("-autoexit")
        .arg("-noborder")
        .arg("-alwaysontop")
        .arg("-loglevel")
        .arg("error")
        .arg("-window_title")
        .arg("Salida multimedia")
        .arg("-left")
        .arg(left.to_string())
        .arg("-top")
        .arg(top.to_string())
        .arg("-x")
        .arg(width.to_string())
        .arg("-y")
        .arg(height.to_string())
        .arg("-volume")
        .arg(volume.to_string())
        .arg(path)
        .env("SDL_VIDEODRIVER", "x11")
        .env("SDL_VIDEO_FULLSCREEN_DISPLAY", display_index.to_string());
    match command.spawn() {
        Ok(child) => {
            let generation = state.video_generation.fetch_add(1, Ordering::SeqCst) + 1;
            *lock(&state.external_player) = Some(ExternalPlayer(child));
            // The external player is its own window. Hide the webview output so
            // the two never fight over stacking (especially under Wayland,
            // where an XWayland ffplay window cannot be raised above a native
            // fullscreen webview). The idle screen comes back when playback ends.
            if let Some(window) = app.get_webview_window("visor") {
                let _ = window.hide();
            }
            let app_watch = app.clone();
            std::thread::spawn(move || loop {
                std::thread::sleep(Duration::from_millis(350));
                let state = app_watch.state::<AppState>();
                if state.video_generation.load(Ordering::SeqCst) != generation {
                    return;
                }
                let mut guard = lock(&state.external_player);
                let Some(player) = guard.as_mut() else {
                    return;
                };
                let exited = match player.0.try_wait() {
                    Ok(None) => false,
                    _ => true,
                };
                if !exited {
                    continue;
                }
                guard.take();
                drop(guard);
                let (always_on, monitor) = {
                    let cfg = lock(&state.config);
                    (cfg.multimedia_always_on, cfg.monitor_multimedia)
                };
                if always_on {
                    let idle = idle_projection();
                    let _ = show_visor(&app_watch, &state, "visor", monitor, idle);
                }
                return;
            });
            true
        }
        Err(error) => {
            eprintln!("no se pudo iniciar ffplay: {error}");
            false
        }
    }
}

#[cfg(not(target_os = "linux"))]
fn spawn_external_video(_app: &AppHandle, _state: &AppState, _path: &str) -> bool {
    false
}

fn place_window(app: &AppHandle, label: &str, monitor: i32) -> Result<(), String> {
    let Some(window) = app.get_webview_window(label) else {
        return Ok(());
    };
    let monitors = app.available_monitors().unwrap_or_default();
    if monitors.len() <= 1 {
        return window.set_fullscreen(true).map_err(|e| e.to_string());
    }
    let index = ((monitor.max(1) - 1) as usize).min(monitors.len() - 1);
    let target = &monitors[index];
    // Already fullscreen on the requested monitor: nothing to move, so a new
    // projection does not flash through a windowed state.
    if window.is_fullscreen().unwrap_or(false) {
        if let Ok(Some(current)) = window.current_monitor() {
            if current.name() == target.name() {
                return Ok(());
            }
        }
    }
    let position = target.position();
    let x = position.x;
    let y = position.y;
    let app_late = app.clone();
    let label_late = label.to_string();
    // Leave fullscreen first: some window managers ignore a monitor change
    // while the window is already fullscreen.
    let _ = window.set_fullscreen(false);
    std::thread::spawn(move || {
        std::thread::sleep(Duration::from_millis(280));
        if let Some(window) = app_late.get_webview_window(&label_late) {
            let _ = window.show();
            let _ = window.set_fullscreen(false);
            std::thread::sleep(Duration::from_millis(140));
            let position = tauri::PhysicalPosition::new(x as f64, y as f64);
            let _ = window.set_position(position);
            let _ = window.set_fullscreen_on_monitor(position);
            // Retry once: the shell can still be applying the first request.
            std::thread::sleep(Duration::from_millis(360));
            let _ = window.set_fullscreen_on_monitor(position);
        }
    });
    Ok(())
}

#[tauri::command]
fn visor_move(app: AppHandle, label: String, monitor: i32) -> Result<(), String> {
    place_window(&app, &label, monitor)
}

fn media_is_visible(app: &AppHandle) -> bool {
    app.get_webview_window("visor")
        .and_then(|window| window.is_visible().ok())
        .unwrap_or(false)
}

fn crono_is_visible(app: &AppHandle) -> bool {
    app.get_webview_window("visor-crono")
        .and_then(|window| window.is_visible().ok())
        .unwrap_or(false)
}

fn emit_crono_media(app: &AppHandle, payload: &Projection) {
    let _ = app.emit_to(
        EventTarget::webview_window("visor-crono"),
        "crono-media",
        payload.clone(),
    );
}

/// Tells the countdown output whether it owns video audio because the
/// multimedia output is hidden.
fn notify_mirror_state(app: &AppHandle, crono_primary: bool) {
    let _ = app.emit_to(
        EventTarget::webview_window("visor-crono"),
        "crono-mirror-state",
        serde_json::json!({ "primary": crono_primary }),
    );
}

fn show_crono_for_mirror(
    app: &AppHandle,
    monitor: i32,
    payload: &Projection,
) -> Result<(), String> {
    let Some(window) = app.get_webview_window("visor-crono") else {
        return Ok(());
    };
    window.show().map_err(|e| e.to_string())?;
    place_window(app, "visor-crono", monitor)?;
    emit_crono_media(app, payload);
    notify_mirror_state(app, true);
    let app_late = app.clone();
    let payload_late = payload.clone();
    std::thread::spawn(move || {
        std::thread::sleep(Duration::from_millis(180));
        emit_crono_media(&app_late, &payload_late);
        notify_mirror_state(&app_late, true);
    });
    if let Some(main) = app.get_webview_window("main") {
        let _ = main.set_focus();
    }
    let _ = app.emit_to(
        EventTarget::webview_window("main"),
        "visor-shown",
        "visor-crono".to_string(),
    );
    Ok(())
}

fn show_visor(
    app: &AppHandle,
    state: &AppState,
    label: &str,
    monitor: i32,
    mut payload: Projection,
) -> Result<(), String> {
    let Some(window) = app.get_webview_window(label) else {
        return Ok(());
    };
    if label == "visor" {
        payload.mirror_audio = Some(false);
    }
    lock(&state.projections).insert(label.to_string(), payload.clone());
    if label == "visor" && payload.kind != "countdown" && crono_is_visible(app) {
        emit_crono_media(app, &payload);
    }
    let mirror_payload = if label == "visor-crono" && payload.kind == "countdown" {
        lock(&state.projections)
            .get("visor")
            .filter(|media| media.kind != "countdown")
            .cloned()
            .map(|mut media| {
                media.mirror_audio = Some(!media_is_visible(app));
                media
            })
    } else {
        None
    };
    window.show().map_err(|e| e.to_string())?;

    place_window(app, label, monitor)?;
    if app.available_monitors().map(|m| m.len()).unwrap_or(0) > 1 {
        if let Some(main) = app.get_webview_window("main") {
            let _ = main.set_focus();
        }
    }

    app.emit_to(
        EventTarget::webview_window(label),
        "visor-payload",
        payload.clone(),
    )
    .map_err(|e| e.to_string())?;
    if label == "visor" {
        notify_mirror_state(app, false);
    }
    if let Some(media) = &mirror_payload {
        emit_crono_media(app, media);
        notify_mirror_state(app, media.mirror_audio.unwrap_or(false));
    }
    // The webview can still be resuming when the first event is sent; repeat
    // it once so a freshly shown output never stays black.
    let app_late = app.clone();
    let label_late = label.to_string();
    std::thread::spawn(move || {
        std::thread::sleep(Duration::from_millis(180));
        let _ = app_late.emit_to(
            EventTarget::webview_window(&label_late),
            "visor-payload",
            payload,
        );
        if let Some(media) = mirror_payload {
            emit_crono_media(&app_late, &media);
            notify_mirror_state(&app_late, media.mirror_audio.unwrap_or(false));
        }
    });
    let _ = app.emit_to(
        EventTarget::webview_window("main"),
        "visor-shown",
        label.to_string(),
    );
    Ok(())
}

fn idle_projection() -> Projection {
    Projection {
        kind: "idle".into(),
        title: None,
        body: None,
        path: None,
        background: None,
        accent: None,
        crono_size: None,
        poster: None,
        volume: None,
        style: None,
        mirror_audio: None,
        idle: Some(true),
    }
}

fn output_locked(app: &AppHandle, config: &Config, kind: &str) -> bool {
    let count = app.available_monitors().map(|m| m.len()).unwrap_or(0);
    if count == 0 || count > 2 {
        return false;
    }
    let preferred = config.salida_con_dos_monitores.as_str();
    if kind == "crono" {
        preferred != "crono"
    } else {
        preferred != "multimedia"
    }
}

#[tauri::command]
fn visor_show(app: AppHandle, state: State<AppState>, payload: Projection) -> Result<(), String> {
    let (multimedia_locked, crono_locked, mirror_enabled, monitor_multimedia, monitor_crono) = {
        let config = lock(&state.config);
        (
            output_locked(&app, &config, "multimedia"),
            output_locked(&app, &config, "crono"),
            config.ver_multimedia_en_crono,
            config.monitor_multimedia,
            config.monitor_crono,
        )
    };

    if payload.kind == "countdown" {
        if crono_locked {
            // With only two screens the operator picks one output; the other
            // one stays hidden until a third monitor is connected.
            pause_visor(&app, "visor-crono");
            if let Some(window) = app.get_webview_window("visor-crono") {
                let _ = window.hide();
                let _ = app.emit_to(
                    EventTarget::webview_window("main"),
                    "visor-hidden",
                    "visor-crono".to_string(),
                );
            }
            return Ok(());
        }
        return show_visor(&app, &state, "visor-crono", monitor_crono, payload);
    }

    let mut media_payload = payload;
    if multimedia_locked {
        media_payload.mirror_audio = Some(true);
        lock(&state.projections).insert("visor".to_string(), media_payload.clone());
        stop_external(&state);
        pause_visor(&app, "visor");
        let is_idle =
            media_payload.idle == Some(true) || media_payload.kind == "idle";
        let mirroring = mirror_enabled && !crono_locked && !is_idle;
        if let Some(window) = app.get_webview_window("visor") {
            let _ = window.hide();
            // When media is mirrored on the countdown output it is still on
            // screen: do not report the unused physical window as hidden, or
            // the operator panel would show "En espera" while actually live.
            if !mirroring {
                let _ = app.emit_to(
                    EventTarget::webview_window("main"),
                    "visor-hidden",
                    "visor".to_string(),
                );
            }
        }
        if mirroring {
            // The countdown output is the only available screen: show the
            // mirrored multimedia there automatically.
            show_crono_for_mirror(&app, monitor_crono, &media_payload)?;
        } else if crono_is_visible(&app) {
            emit_crono_media(&app, &media_payload);
            notify_mirror_state(&app, !is_idle);
        }
        return Ok(());
    }

    if media_payload.kind == "video" {
        // Play the video inside the output webview itself, so the exact same
        // window stays visible (and the countdown can borrow its poster).
        return show_visor(&app, &state, "visor", monitor_multimedia, media_payload);
    }
    // Projecting something else must not stop a video on the other output.
    stop_external(&state);
    show_visor(&app, &state, "visor", monitor_multimedia, media_payload)
}

#[tauri::command]
fn video_ended(app: AppHandle) -> Result<(), String> {
    // The operator decides what to show next: the configured idle text or a
    // clean black screen.
    app.emit_to(
        EventTarget::webview_window("main"),
        "visor-video-ended",
        (),
    )
    .map_err(|e| e.to_string())
}

#[tauri::command]
fn visor_command(app: AppHandle, command: VisorCommand) -> Result<(), String> {
    for label in ["visor", "visor-crono"] {
        let _ = app.emit_to(
            EventTarget::webview_window(label),
            "visor-command",
            command.clone(),
        );
    }
    Ok(())
}

#[tauri::command]
fn visor_report_time(app: AppHandle, report: VisorTimeReport) -> Result<(), String> {
    // Keep a mirrored video on the countdown output aligned with the main
    // multimedia output.
    if report.source.as_deref() == Some("visor") {
        let _ = app.emit_to(
            EventTarget::webview_window("visor-crono"),
            "visor-time-sync",
            &report,
        );
    }
    app.emit_to(
        EventTarget::webview_window("main"),
        "visor-timeupdate",
        report,
    )
    .map_err(|e| e.to_string())
}

#[tauri::command]
fn video_failed(app: AppHandle, state: State<AppState>, path: String) -> Result<(), String> {
    // The webview could not decode the file (missing codecs). Fall back to
    // ffplay on Linux, which ships its own decoders.
    if spawn_external_video(&app, &state, &path) {
        let _ = app.emit_to(
            EventTarget::webview_window("main"),
            "visor-shown",
            "visor".to_string(),
        );
        return Ok(());
    }
    Err("No se pudo reproducir el video".into())
}

#[tauri::command]
fn visor_current(state: State<AppState>, label: String) -> Option<Projection> {
    if label != "visor" && label != "visor-crono" {
        return None;
    }
    lock(&state.projections).get(&label).cloned()
}

fn pause_visor(app: &AppHandle, label: &str) {
    let _ = app.emit_to(EventTarget::webview_window(label), "visor-stop", ());
}

#[tauri::command]
fn visor_hide(app: AppHandle, state: State<AppState>) -> Result<(), String> {
    stop_external(&state);
    if let Some(media) = lock(&state.projections).get_mut("visor") {
        media.mirror_audio = Some(true);
    }
    notify_mirror_state(&app, true);
    for label in ["visor", "visor-crono"] {
        pause_visor(&app, label);
        if let Some(window) = app.get_webview_window(label) {
            window.hide().map_err(|e| e.to_string())?;
            let _ = app.emit_to(
                EventTarget::webview_window("main"),
                "visor-hidden",
                label.to_string(),
            );
        }
    }
    Ok(())
}

#[tauri::command]
fn media_hide(app: AppHandle, state: State<AppState>) -> Result<(), String> {
    stop_external(&state);
    pause_visor(&app, "visor");
    if let Some(media) = lock(&state.projections).get_mut("visor") {
        media.mirror_audio = Some(true);
    }
    if let Some(window) = app.get_webview_window("visor") {
        window.hide().map_err(|e| e.to_string())?;
        let _ = app.emit_to(
            EventTarget::webview_window("main"),
            "visor-hidden",
            "visor".to_string(),
        );
    }
    // If the countdown output is mirroring the media, it takes over audio.
    notify_mirror_state(&app, true);
    Ok(())
}

#[tauri::command]
fn crono_hide(app: AppHandle) -> Result<(), String> {
    pause_visor(&app, "visor-crono");
    if let Some(window) = app.get_webview_window("visor-crono") {
        window.hide().map_err(|e| e.to_string())?;
        let _ = app.emit_to(
            EventTarget::webview_window("main"),
            "visor-hidden",
            "visor-crono".to_string(),
        );
    }
    Ok(())
}

#[tauri::command]
fn remote_status(state: State<AppState>) -> RemoteStatus {
    let handle = lock(&state.remote);
    match handle.as_ref() {
        Some(h) => RemoteStatus {
            running: true,
            port: h.port,
            url: remote::local_url(h.port),
        },
        None => RemoteStatus {
            running: false,
            port: lock(&state.config).server_puerto,
            url: String::new(),
        },
    }
}

#[cfg(target_os = "linux")]
fn configure_gstreamer() {
    let mut candidates: Vec<PathBuf> = Vec::new();
    if let Ok(exe) = std::env::current_exe() {
        if let Some(dir) = exe.parent() {
            candidates.push(dir.join("gstreamer-1.0"));
        }
    }
    // Source-tree fallback: works for `cargo run` and for a plain local
    // `cargo build --release`; on user machines this path simply won't exist.
    candidates.push(PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("gstreamer-1.0"));
    // Pick exactly one directory. Loading the same plugin twice (for example
    // from the installed folder and from the source tree) can crash GStreamer.
    let Some(plugin_dir) = candidates
        .into_iter()
        .find(|dir| dir.join("libgsttauriasset.so").is_file())
    else {
        return;
    };
    let mut dirs: Vec<PathBuf> = vec![plugin_dir.clone()];
    if let Some(current) = std::env::var_os("GST_PLUGIN_PATH") {
        for path in std::env::split_paths(&current) {
            if path != plugin_dir {
                dirs.push(path);
            }
        }
    }
    let mut seen = std::collections::HashSet::new();
    dirs.retain(|path| {
        let key = std::fs::canonicalize(path).unwrap_or_else(|_| path.clone());
        seen.insert(key)
    });
    if let Ok(paths) = std::env::join_paths(dirs) {
        // SAFETY: called before Tauri/WebKit creates any thread.
        unsafe { std::env::set_var("GST_PLUGIN_PATH", paths) };
    }
}

#[cfg(not(target_os = "linux"))]
fn configure_gstreamer() {}

#[tauri::command]
fn open_external(path: String) -> Result<(), String> {
    let path = PathBuf::from(path);
    if !path.exists() {
        return Err("El archivo ya no existe".into());
    }
    #[cfg(target_os = "linux")]
    let mut command = std::process::Command::new("xdg-open");
    #[cfg(target_os = "macos")]
    let mut command = std::process::Command::new("open");
    #[cfg(target_os = "windows")]
    let mut command = {
        let mut command = std::process::Command::new("cmd");
        command.args(["/C", "start", ""]);
        command
    };
    command
        .arg(&path)
        .spawn()
        .map(|_| ())
        .map_err(|e| format!("No se pudo abrir con la aplicación del sistema: {e}"))
}

pub fn run() {
    configure_gstreamer();
    tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .setup(|app| {
            let base_dir = app.path().home_dir().unwrap_or_else(|_| PathBuf::from("."));
            let config = load_config(app.handle());
            let initial_scale = config.escala_interfaz as f64 / 100.0;
            let remote_state = RemoteState::new();
            let cleanup_config = config.clone();
            let cleanup_base = base_dir.clone();

            // Register the application state first so webviews cannot call
            // commands such as get_config before state is managed.
            app.manage(AppState {
                config: Mutex::new(config),
                library: Mutex::new(Library::default()),
                crono: Mutex::new(CountdownEngine::default()),
                bible: Mutex::new(None),
                projections: Mutex::new(HashMap::new()),
                external_player: Mutex::new(None),
                video_generation: AtomicU64::new(0),
                remote: Mutex::new(None),
                remote_state: remote_state.clone(),
                updater_status: Mutex::new(UpdateStatus::default()),
                base_dir,
            });

            // Filesystem cleanup can take longer on slow disks; keep it off
            // the startup path so the first get_config call is always served.
            std::thread::spawn(move || {
                cleanup_old_meeting_files(&cleanup_config, &cleanup_base);
            });

            // Closing the control window must close every output window and
            // terminate the app (including external playback).
            if let Some(main) = app.get_webview_window("main") {
                let _ = main.set_zoom(initial_scale);
                let handle = app.handle().clone();
                let closing = std::sync::Arc::new(AtomicBool::new(false));
                main.on_window_event(move |event| {
                    if !matches!(
                        event,
                        tauri::WindowEvent::CloseRequested { .. }
                            | tauri::WindowEvent::Destroyed
                    ) {
                        return;
                    }
                    if closing.swap(true, Ordering::SeqCst) {
                        return;
                    }
                    stop_external(&handle.state::<AppState>());
                    for output in ["visor", "visor-crono"] {
                        if let Some(window) = handle.get_webview_window(output) {
                            let _ = window.close();
                        }
                    }
                    handle.exit(0);
                });
            }

            // Broadcast a snapshot twice a second to the main UI and the visor.
            let handle = app.handle().clone();
            std::thread::spawn(move || loop {
                std::thread::sleep(Duration::from_millis(500));
                let state = handle.state::<AppState>();
                let snap = snapshot_of(&state);
                let _ = handle.emit("crono-tick", &snap);
            });

            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            get_config,
            get_base_dir,
            save_config,
            updater_status,
            updater_check,
            updater_install,
            set_ui_scale,
            crono_set_size,
            year_text,
            scan_library,
            random_ambient_track,
            load_profiles,
            read_song,
            open_list,
            open_bible,
            ensure_bible,
            bible_info,
            bible_read,
            close_bible,
            import_legacy_profiles,
            crono_load,
            crono_update,
            crono_start,
            crono_stop,
            crono_reset,
            crono_next,
            crono_prev,
            crono_set_index,
            crono_snapshot,
            jw_query,
            jw_download,
            song_catalog,
            meeting_sync,
            meeting_manifest,
            weekend_sync,
            weekend_manifest,
            import_files,
            video_poster,
            video_metadata,
            video_ended,
            video_failed,
            default_download_dir,
            open_external,
            list_monitors,
            visor_show,
            visor_current,
            visor_move,
            visor_command,
            visor_report_time,
            visor_hide,
            media_hide,
            crono_hide,
            remote_status
        ])
        .build(tauri::generate_context!())
        .expect("error while building JW Multimedia +")
        .run(|app_handle, event| match event {
            tauri::RunEvent::Exit => {
                let state = app_handle.state::<AppState>();
                stop_external(&state);
                let remote = lock(&state.remote).take();
                if let Some(mut handle) = remote {
                    handle.stop();
                }
            }
            _ => {}
        });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reorders_week_items_by_guide_sequence() {
        let item = |kind: &str, publication: Option<&str>, track: Option<i32>, title: &str, path: &str| {
            MeetingItem {
                kind: kind.into(),
                title: title.into(),
                path: Some(path.into()),
                downloaded: true,
                reused: false,
                publication: publication.map(str::to_string),
                track,
                label: None,
            }
        };
        let items = vec![
            item("image", None, None, "guide image", "/tmp/Imagenes/a.jpg"),
            item("image", Some("wcg"), None, "study image", "/tmp/Imagenes/b.jpg"),
            item("song", Some("sjjm"), Some(128), "opening", "/tmp/sjjm_S_128.mp4"),
            item("song", Some("osg"), Some(16), "guide video", "/tmp/osg_S_016.mp4"),
            item("song", Some("sjjm"), Some(154), "closing", "/tmp/sjjm_S_154.mp4"),
        ];
        let guide = vec![
            meeting::GuideMedia::Song(128),
            meeting::GuideMedia::Image("a.jpg".into()),
            meeting::GuideMedia::Video(meeting::VideoRef {
                publication: "osg".into(),
                issue: None,
                track: 16,
            }),
            meeting::GuideMedia::Song(154),
        ];
        let ordered = reorder_items_by_guide(items, &guide);
        let titles: Vec<&str> = ordered.iter().map(|item| item.title.as_str()).collect();
        assert_eq!(
            titles,
            vec!["opening", "guide image", "guide video", "closing", "study image"]
        );
    }

    #[test]
    fn fetches_2027_year_text_when_requested() {
        let Ok(year) = std::env::var("YEAR_TEXT_TEST") else {
            return;
        };
        let year: i32 = year.parse().expect("valid year");
        let cache = std::env::temp_dir().join(format!("jwm-year-text-test-{year}.json"));
        let _ = fs::remove_file(&cache);
        let result = year_text_blocking(year, "S".into(), cache.clone()).expect("yeartext");
        assert_eq!(result.year, year);
        if year == 2027 {
            assert!(result.text.contains("Confíen en Jehová"), "{}", result.text);
            assert!(result.text.contains("115:11"), "{}", result.text);
        }
        let _ = fs::remove_file(cache);
    }

    #[test]
    fn checks_public_github_updater_when_requested() {
        let Ok(flag) = std::env::var("UPDATER_TEST") else {
            return;
        };
        if flag.trim().is_empty() {
            return;
        }
        let status = check_updates_blocking("0.1.0".into(), "unknown".into());
        assert!(status.error.is_empty(), "{}", status.error);
        assert!(status.available, "latest={} current={}", status.latest_version, status.current_version);
        assert!(!status.asset_name.is_empty());
        assert!(status.asset_url.starts_with("https://"));
        assert!(!status.latest_commit.is_empty());
    }

    #[test]
    fn compares_update_versions() {
        assert!(version_is_newer("v0.1.2", "0.1.1"));
        assert!(version_is_newer("0.2.0", "0.1.9"));
        assert!(!version_is_newer("v0.1.1", "0.1.1"));
        assert!(!version_is_newer("v0.1.0", "0.1.1"));
    }

    #[test]
    fn installer_language_sets_interface_and_content_language() {
        let mut english = Config::default();
        apply_installer_language(&mut english, "en");
        assert_eq!(english.idioma_interfaz, "en");
        assert_eq!(english.jw_language, "E");
        assert!(english.actualizacion_semanal);

        let mut spanish = Config::default();
        apply_installer_language(&mut spanish, "es");
        assert_eq!(spanish.idioma_interfaz, "es");
        assert_eq!(spanish.jw_language, "S");
        assert!(spanish.actualizacion_semanal);
    }

    #[test]
    fn parses_year_text_from_wol_markup() {
        let sample = "2026, “Felices los que reconocen sus necesidades espirituales” ( Mt 5:3 ): w26.01 2, 7 Publicaciones en español";
        assert_eq!(
            parse_year_text(sample, 2026).as_deref(),
            Some("“Felices los que reconocen sus necesidades espirituales” (Mt 5:3)")
        );
    }

    #[test]
    fn parses_real_wol_year_text_when_provided() {
        let Ok(path) = std::env::var("WOL_HTML_TEST") else {
            return;
        };
        let html = fs::read_to_string(path).expect("read WOL page");
        let text = parse_year_text(&html, 2026).expect("year text");
        assert!(text.contains("necesidades espirituales"), "{text}");
    }

    #[test]
    fn imports_extra_files_into_current_week() {
        let base = std::env::temp_dir().join(format!("jwm-import-test-{}", now_secs()));
        let root = base
            .join("Descargas")
            .join("JW Multimedia")
            .join("Reunión")
            .join("Entre semana");
        let week = root.join("202611").join("2026-12-07");
        fs::create_dir_all(&week).unwrap();
        let manifest = MeetingManifest {
            issue: "202611".into(),
            week: "7-13 DE DICIEMBRE".into(),
            week_start: "2026-12-07".into(),
            week_end: "2026-12-13".into(),
            language: "S".into(),
            updated: 0,
            items: Vec::new(),
            parts: Vec::new(),
            scripture_groups: Vec::new(),
            scripture_version: 1,
        };
        fs::write(
            root.join(".reunion.json"),
            serde_json::to_string(&manifest).unwrap(),
        )
        .unwrap();
        let source = base.join("extra.mp4");
        fs::write(&source, b"video").unwrap();

        let result = import_files_impl(
            &Config::default(),
            &base,
            vec![source.to_string_lossy().into_owned()],
        )
        .unwrap();
        assert_eq!(result.items.len(), 1);
        let path = result.items[0].path.clone().unwrap();
        assert!(path.contains("2026-12-07"));
        assert!(path.contains("Importados"));
        assert!(Path::new(&path).is_file());
        let _ = fs::remove_dir_all(&base);
    }
}
