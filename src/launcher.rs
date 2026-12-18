use anyhow::{anyhow, bail, Context, Result};
use ed25519_dalek::{Signature, Verifier, VerifyingKey};
use mc_launcher_core::core::version::VersionJson;
use mc_launcher_core::install::client::install_version_files;
use mc_launcher_core::prelude::*;
use reqwest::blocking::Client;
use serde::{de::DeserializeOwned, Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::collections::{BTreeMap, HashSet, VecDeque};
use std::fs::{self, File, OpenOptions};
use std::io::{self, BufReader, Cursor, Read, Write};
use std::path::{Component, Path, PathBuf};
use std::process::{Child, Command};
use std::sync::{
    atomic::{AtomicBool, AtomicU8, AtomicUsize, Ordering},
    Arc, Mutex, OnceLock,
};
use std::thread;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};
#[cfg(windows)]
use std::os::windows::process::CommandExt;
use tauri::{AppHandle, Emitter, Manager};
use url::Url;
use walkdir::WalkDir;
use zip::ZipArchive;

#[cfg(windows)]
const CREATE_NO_WINDOW: u32 = 0x0800_0000;

fn hide_console(command: &mut Command) -> &mut Command {
    #[cfg(windows)]
    {
        command.creation_flags(CREATE_NO_WINDOW);
    }
    command
}

const APP_NAME: &str = "A-Project Launcher";
const DEFAULT_MINECRAFT_VERSION: &str = env!("APROJECT_DEFAULT_MINECRAFT_VERSION");
const DEFAULT_FORGE_VERSION: &str = env!("APROJECT_DEFAULT_FORGE_VERSION");
const DEFAULT_CATALOG_URL: &str = env!("APROJECT_CATALOG_URL");
const DEFAULT_NEWS_URL: &str = env!("APROJECT_NEWS_URL");
const DISCORD_INVITE_URL: &str = env!("APROJECT_DISCORD_INVITE_URL");
const DEVELOPER_URL: &str = env!("APROJECT_DEVELOPER_URL");
// Public Ed25519 key used to verify the exact bytes of the catalog and build manifests.
// This key is public and is embedded from the GitHub Actions repository variable.
const DISTRIBUTION_PUBLIC_KEY_HEX: &str = env!("APROJECT_DISTRIBUTION_PUBLIC_KEY");
const DEFAULT_UPDATER_ENDPOINT: &str = env!("TAURI_UPDATER_ENDPOINT");
const MAX_CATALOG_BUILDS: usize = 100;
const MAX_MANIFEST_FILES: usize = 2_000;
const MAX_MANIFEST_SERVERS: usize = crate::servers_dat::MAX_MANIFEST_SERVERS;
const MAX_NEWS_ITEMS: usize = 50;
const MAX_NEWS_ID_CHARS: usize = 64;
const MAX_NEWS_TITLE_CHARS: usize = 160;
const MAX_NEWS_BODY_CHARS: usize = 4_000;
const MAX_NEWS_AUTHOR_CHARS: usize = 64;
const MAX_METADATA_BYTES: usize = 4 * 1024 * 1024;
const MAX_DOWNLOAD_BYTES: usize = 512 * 1024 * 1024;
const SYNC_DOWNLOAD_WORKERS: usize = 6;
const SHA256_READ_BUFFER: usize = 256 * 1024;
static PROGRESS_HIGH_WATER: AtomicU8 = AtomicU8::new(0);
const ADOPTIUM_JRE_URL_TEMPLATE: &str = "https://api.adoptium.net/v3/binary/latest/{major}/ga/windows/x64/jre/hotspot/normal/eclipse?project=jdk";

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
struct LauncherConfig {
    // Publisher-controlled endpoints are deliberately not persisted in user config.
    forge_version: String,
    selected_build_id: String,
    memory_mb: u32,
    custom_resolution: bool,
    resolution_width: u32,
    resolution_height: u32,
    fullscreen: bool,
    close_to_tray: bool,
    hide_on_game_launch: bool,
}

impl Default for LauncherConfig {
    fn default() -> Self {
        Self {
            forge_version: DEFAULT_FORGE_VERSION.to_string(),
            selected_build_id: "main".to_string(),
            memory_mb: 6144,
            custom_resolution: false,
            resolution_width: 1280,
            resolution_height: 720,
            fullscreen: false,
            close_to_tray: true,
            hide_on_game_launch: true,
        }
    }
}

#[derive(Debug, Clone, Serialize)]
pub struct SettingsData {
    pub memory_mb: u32,
    pub custom_resolution: bool,
    pub resolution_width: u32,
    pub resolution_height: u32,
    pub fullscreen: bool,
    pub close_to_tray: bool,
    pub hide_on_game_launch: bool,
    pub launcher_version: String,
    pub data_directory: String,
    pub discord_invite_url: String,
    pub developer_url: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct BuildCatalogResponse {
    pub builds: Vec<BuildSummary>,
    pub selected_build_id: String,
    pub source: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct BuildSummary {
    pub id: String,
    pub name: String,
    pub description: String,
    pub version: String,
    pub minecraft_version: String,
    pub loader_type: String,
    pub loader_version: String,
    pub forge_version: String,
    pub recommended: bool,
}

#[derive(Debug, Clone, Serialize)]
pub struct ModFileSummary {
    pub name: String,
    pub filename: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct BuildModsResponse {
    pub build: BuildSummary,
    pub mods: Vec<ModFileSummary>,
}

#[derive(Debug, Clone, Serialize)]
pub struct LocalBuildStatus {
    pub id: String,
    pub name: String,
    pub version: String,
    pub minecraft_version: String,
    pub loader_type: String,
    pub loader_version: String,
    pub forge_version: String,
    pub recommended: bool,
    pub selected: bool,
    pub instance_present: bool,
    pub game_present: bool,
    pub managed_file_count: usize,
}

#[derive(Debug, Clone, Serialize)]
pub struct DiagnosticCheck {
    pub name: String,
    pub path: String,
    pub present: bool,
}

#[derive(Debug, Clone, Serialize)]
pub struct InstallDiagnostics {
    pub build_id: String,
    pub build_name: String,
    pub data_directory: String,
    pub checks: Vec<DiagnosticCheck>,
    pub forge_installer_log: Option<String>,
    pub forge_debug_log: Option<String>,
    pub ok_count: usize,
    pub missing_count: usize,
}

#[derive(Debug, Clone, Serialize)]
pub struct NewsItem {
    pub id: String,
    pub title: String,
    pub body: String,
    pub author: String,
    pub published_at: String,
    pub url: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct NewsFeedResponse {
    pub items: Vec<NewsItem>,
    pub source: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
struct NewsFeedDocument {
    schema_version: u32,
    source: String,
    items: Vec<NewsFeedEntry>,
}

impl Default for NewsFeedDocument {
    fn default() -> Self {
        Self {
            schema_version: 1,
            source: String::new(),
            items: Vec::new(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(default)]
struct NewsFeedEntry {
    id: String,
    title: String,
    body: String,
    author: String,
    published_at: String,
    url: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct NewsCache {
    source_url: String,
    raw_json: String,
    signature_hex: String,
}

#[derive(Debug, Clone, Serialize)]
struct ProgressPayload {
    stage: String,
    message: String,
    percent: u8,
    status: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
struct BuildCatalog {
    schema_version: u32,
    builds: Vec<BuildEntry>,
}

impl Default for BuildCatalog {
    fn default() -> Self {
        Self {
            schema_version: 1,
            builds: Vec::new(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct BuildEntry {
    id: String,
    name: String,
    #[serde(default)]
    description: String,
    #[serde(default, alias = "manifest")]
    manifest_url: String,
    #[serde(default)]
    version: String,
    #[serde(default)]
    minecraft_version: String,
    #[serde(default)]
    loader: LoaderManifest,
    #[serde(default)]
    forge_version: String,
    #[serde(default)]
    recommended: bool,
}

// Cache the original signed JSON bytes and detached signature, not just the parsed
// structure. Offline fallback verifies the signature again before parsing or use.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
struct CatalogCache {
    source_url: String,
    raw_json: String,
    signature_hex: String,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
struct ManifestCache {
    source_url: String,
    raw_json: String,
    signature_hex: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
struct BuildManifest {
    schema_version: u32,
    id: String,
    name: String,
    version: String,
    minecraft_version: String,
    loader: LoaderManifest,
    java_major: u8,
    files: Vec<ManagedFile>,
    #[serde(default)]
    servers: Vec<crate::servers_dat::ManifestServer>,
}

impl Default for BuildManifest {
    fn default() -> Self {
        Self {
            schema_version: 1,
            id: String::new(),
            name: String::new(),
            version: String::new(),
            minecraft_version: String::new(),
            loader: LoaderManifest::default(),
            java_major: 0,
            files: Vec::new(),
            servers: Vec::new(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
struct LoaderManifest {
    #[serde(rename = "type")]
    kind: String,
    version: String,
}

impl Default for LoaderManifest {
    fn default() -> Self {
        Self {
            kind: String::new(),
            version: String::new(),
        }
    }
}

fn normalize_loader_kind(kind: &str) -> String {
    kind.trim().to_ascii_lowercase()
}

fn is_known_loader(kind: &str) -> bool {
    matches!(
        normalize_loader_kind(kind).as_str(),
        "forge" | "neoforge" | "fabric"
    )
}

fn loader_display_name(kind: &str) -> &'static str {
    match normalize_loader_kind(kind).as_str() {
        "forge" => "Forge",
        "neoforge" => "NeoForge",
        "fabric" => "Fabric",
        _ => "Loader",
    }
}

fn normalize_build_entry(entry: &mut BuildEntry) {
    if entry.loader.kind.trim().is_empty() {
        entry.loader.kind = "forge".to_string();
    } else {
        entry.loader.kind = normalize_loader_kind(&entry.loader.kind);
    }
    if entry.loader.version.trim().is_empty() && !entry.forge_version.trim().is_empty() {
        entry.loader.version = entry.forge_version.trim().to_string();
    }
    if entry.forge_version.trim().is_empty()
        && entry.loader.kind == "forge"
        && !entry.loader.version.trim().is_empty()
    {
        entry.forge_version = entry.loader.version.clone();
    }
}

fn normalize_catalog(catalog: &mut BuildCatalog) {
    for entry in &mut catalog.builds {
        normalize_build_entry(entry);
    }
}

fn entry_loader_version(entry: &BuildEntry) -> &str {
    if !entry.loader.version.trim().is_empty() {
        entry.loader.version.trim()
    } else {
        entry.forge_version.trim()
    }
}

fn entry_loader_kind(entry: &BuildEntry) -> String {
    let kind = normalize_loader_kind(&entry.loader.kind);
    if kind.is_empty() {
        "forge".to_string()
    } else {
        kind
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct ManagedFile {
    #[serde(alias = "file")]
    path: String,
    url: String,
    sha256: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct ManagedFileEntry {
    path: String,
    sha256: String,
}

#[derive(Debug, Default, Serialize, Deserialize)]
struct ManagedFilesState {
    #[serde(default)]
    files: Vec<ManagedFileEntry>,
}

struct AppPaths {
    root: PathBuf,
    config: PathBuf,
    java_root: PathBuf,
    cache: PathBuf,
    instances: PathBuf,
    shared_minecraft: PathBuf,
}

struct InstancePaths {
    base: PathBuf,
    minecraft: PathBuf,
    game: PathBuf,
    managed_files: PathBuf,
}

pub fn get_settings() -> Result<SettingsData> {
    let paths = app_paths()?;
    fs::create_dir_all(&paths.root).context("Не удалось создать папку лаунчера")?;
    let config = load_or_create_config(&paths.config)?;
    Ok(settings_data(&config, &paths))
}

pub fn update_game_settings(
    memory_mb: u32,
    custom_resolution: bool,
    resolution_width: u32,
    resolution_height: u32,
    fullscreen: bool,
    close_to_tray: bool,
    hide_on_game_launch: bool,
) -> Result<SettingsData> {
    if !(2048..=12288).contains(&memory_mb) || memory_mb % 1024 != 0 {
        bail!("Выделенная память должна быть от 2 до 12 ГБ с шагом 1 ГБ.");
    }
    if custom_resolution
        && (!(800..=7680).contains(&resolution_width) || !(600..=4320).contains(&resolution_height))
    {
        bail!("Разрешение должно находиться в диапазоне от 800×600 до 7680×4320.");
    }

    let paths = app_paths()?;
    fs::create_dir_all(&paths.root).context("Не удалось создать папку лаунчера")?;
    let mut config = load_or_create_config(&paths.config)?;
    config.memory_mb = memory_mb;
    config.custom_resolution = custom_resolution;
    config.resolution_width = resolution_width;
    config.resolution_height = resolution_height;
    config.fullscreen = fullscreen;
    config.close_to_tray = close_to_tray;
    config.hide_on_game_launch = hide_on_game_launch;
    write_json_atomic(&paths.config, &config)?;
    Ok(settings_data(&config, &paths))
}

pub fn close_to_tray_enabled() -> bool {
    match app_paths().and_then(|paths| load_or_create_config(&paths.config)) {
        Ok(config) => config.close_to_tray,
        Err(_) => LauncherConfig::default().close_to_tray,
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CloseRequestAction {
    HideToTray,
    ExitApp,
}

pub fn close_request_action(close_to_tray: bool) -> CloseRequestAction {
    if close_to_tray {
        CloseRequestAction::HideToTray
    } else {
        CloseRequestAction::ExitApp
    }
}

pub fn apply_close_request_action(
    window: &tauri::WebviewWindow,
    close_to_tray: bool,
) {
    match close_request_action(close_to_tray) {
        CloseRequestAction::HideToTray => {
            let _ = window.hide();
        }
        CloseRequestAction::ExitApp => {
            window.app_handle().exit(0);
        }
    }
}

pub fn updater_endpoint() -> Result<String> {
    let endpoint = DEFAULT_UPDATER_ENDPOINT.trim();
    if is_placeholder_url(endpoint) {
        return Ok(String::new());
    }
    validate_https_url(endpoint, "Ссылка обновлений лаунчера")?;
    Ok(endpoint.to_string())
}

fn settings_data(config: &LauncherConfig, paths: &AppPaths) -> SettingsData {
    SettingsData {
        memory_mb: config.memory_mb,
        custom_resolution: config.custom_resolution,
        resolution_width: config.resolution_width,
        resolution_height: config.resolution_height,
        fullscreen: config.fullscreen,
        close_to_tray: config.close_to_tray,
        hide_on_game_launch: config.hide_on_game_launch,
        launcher_version: env!("CARGO_PKG_VERSION").to_string(),
        data_directory: paths.root.display().to_string(),
        discord_invite_url: DISCORD_INVITE_URL.to_string(),
        developer_url: DEVELOPER_URL.to_string(),
    }
}

pub fn valid_username(username: &str) -> bool {
    (3..=16).contains(&username.len())
        && username
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || byte == b'_')
}

pub fn get_build_catalog(force_refresh: bool) -> Result<BuildCatalogResponse> {
    let paths = app_paths()?;
    fs::create_dir_all(&paths.root)?;
    let mut config = load_or_create_config(&paths.config)?;
    let (catalog, source) = load_catalog(&paths, &config, !force_refresh)?;
    validate_catalog(&catalog)?;
    if force_refresh && source.starts_with("GitHub") {
        clear_manifest_caches(&paths);
    }

    let selected_exists = catalog
        .builds
        .iter()
        .any(|build| build.id == config.selected_build_id);
    if !selected_exists {
        config.selected_build_id = catalog
            .builds
            .iter()
            .find(|build| build.recommended)
            .or_else(|| catalog.builds.first())
            .map(|build| build.id.clone())
            .unwrap_or_else(|| "main".to_string());
        write_json_atomic(&paths.config, &config)?;
    }

    let builds = catalog
        .builds
        .iter()
        .map(|entry| summarize_build(entry, &config))
        .collect();
    Ok(BuildCatalogResponse {
        builds,
        selected_build_id: config.selected_build_id,
        source,
    })
}

pub fn select_build(build_id: &str) -> Result<BuildCatalogResponse> {
    let build_id = build_id.trim();
    validate_build_id(build_id)?;

    let paths = app_paths()?;
    fs::create_dir_all(&paths.root)?;
    let mut config = load_or_create_config(&paths.config)?;
    let (catalog, source) = load_catalog(&paths, &config, true)?;
    if !catalog.builds.iter().any(|entry| entry.id == build_id) {
        bail!("Сборка {build_id} отсутствует в текущем каталоге.");
    }
    config.selected_build_id = build_id.to_string();
    write_json_atomic(&paths.config, &config)?;

    let builds = catalog
        .builds
        .iter()
        .map(|entry| summarize_build(entry, &config))
        .collect();
    Ok(BuildCatalogResponse {
        builds,
        selected_build_id: config.selected_build_id,
        source,
    })
}

fn display_mod_name(filename: &str) -> String {
    let stem = filename
        .rsplit_once('.')
        .filter(|(_, extension)| extension.eq_ignore_ascii_case("jar"))
        .map(|(name, _)| name)
        .unwrap_or(filename);
    stem.replace('_', " ").replace('-', " ")
}

pub fn get_build_mods(build_id: &str) -> Result<BuildModsResponse> {
    let build_id = build_id.trim();
    validate_build_id(build_id)?;

    let paths = app_paths()?;
    fs::create_dir_all(&paths.root).context("Не удалось создать папку лаунчера")?;
    let config = load_or_create_config(&paths.config)?;
    let (catalog, _) = load_catalog(&paths, &config, true)?;
    validate_catalog(&catalog)?;
    let entry = catalog
        .builds
        .iter()
        .find(|entry| entry.id == build_id)
        .cloned()
        .ok_or_else(|| anyhow!("Сборка {build_id} не найдена в каталоге"))?;

    let manifest = load_build_manifest(&paths, &config, &entry)?;
    validate_build_manifest(&entry, &manifest)?;

    let mut mods: Vec<ModFileSummary> = manifest
        .files
        .iter()
        .filter_map(|file| {
            let normalized = file.path.replace('\\', "/");
            let lower = normalized.to_ascii_lowercase();
            if !lower.starts_with("mods/") || !lower.ends_with(".jar") {
                return None;
            }
            let filename = normalized.rsplit('/').next()?.to_string();
            Some(ModFileSummary {
                name: display_mod_name(&filename),
                filename,
            })
        })
        .collect();
    mods.sort_by(|left, right| {
        left.name
            .to_ascii_lowercase()
            .cmp(&right.name.to_ascii_lowercase())
    });

    Ok(BuildModsResponse {
        build: summarize_build(&entry, &config),
        mods,
    })
}

pub fn get_news_feed(force_refresh: bool) -> Result<NewsFeedResponse> {
    let paths = app_paths()?;
    fs::create_dir_all(&paths.cache).context("Не удалось создать папку кэша")?;
    let cache_path = paths.cache.join("news-cache.json");
    let (document, source) = load_news_feed(&cache_path, !force_refresh)?;
    validate_news_feed(&document)?;

    let items = document
        .items
        .into_iter()
        .take(MAX_NEWS_ITEMS)
        .map(|entry| NewsItem {
            id: entry.id,
            title: entry.title,
            body: entry.body,
            author: entry.author,
            published_at: entry.published_at,
            url: entry.url.filter(|value| !value.trim().is_empty()),
        })
        .collect();

    Ok(NewsFeedResponse {
        items,
        source: if document.source.trim().is_empty() {
            source
        } else {
            document.source
        },
    })
}

pub fn get_local_build_statuses() -> Result<Vec<LocalBuildStatus>> {
    let paths = app_paths()?;
    fs::create_dir_all(&paths.root).context("Не удалось создать папку лаунчера")?;
    let config = load_or_create_config(&paths.config)?;
    let (catalog, _) = load_catalog(&paths, &config, true)?;
    validate_catalog(&catalog)?;

    let mut statuses = Vec::with_capacity(catalog.builds.len());
    for entry in &catalog.builds {
        let instance = instance_paths(&paths, &entry.id)?;
        let managed_file_count = match load_managed_files_state(&instance.managed_files) {
            Ok((state, _)) => state.files.len(),
            Err(_) => 0,
        };
        let loader_type = entry_loader_kind(entry);
        let loader_version = entry_loader_version(entry).to_string();
        statuses.push(LocalBuildStatus {
            id: entry.id.clone(),
            name: entry.name.clone(),
            version: entry.version.clone(),
            minecraft_version: entry.minecraft_version.clone(),
            loader_type: loader_type.clone(),
            loader_version: loader_version.clone(),
            forge_version: if loader_type == "forge" {
                loader_version
            } else {
                entry.forge_version.clone()
            },
            recommended: entry.recommended,
            selected: entry.id == config.selected_build_id,
            instance_present: instance.base.is_dir(),
            game_present: instance.game.is_dir(),
            managed_file_count,
        });
    }
    Ok(statuses)
}

pub fn get_install_diagnostics(build_id: &str) -> Result<InstallDiagnostics> {
    let build_id = build_id.trim();
    validate_build_id(build_id)?;

    let paths = app_paths()?;
    fs::create_dir_all(&paths.root).context("Не удалось создать папку лаунчера")?;
    let config = load_or_create_config(&paths.config)?;
    let (catalog, _) = load_catalog(&paths, &config, true)?;
    validate_catalog(&catalog)?;
    let entry = catalog
        .builds
        .iter()
        .find(|entry| entry.id == build_id)
        .cloned()
        .ok_or_else(|| anyhow!("Сборка {build_id} не найдена в каталоге"))?;

    let instance = instance_paths(&paths, build_id)?;
    let java_major = match load_build_manifest(&paths, &config, &entry) {
        Ok(manifest) if manifest.java_major >= 8 => manifest.java_major,
        _ => 17,
    };
    let java_root = paths.root.join(format!("runtime-java{java_major}"));
    let java_exe = find_java_exe(&java_root);
    let loader_version = entry_loader_version(&entry);
    let forge_coordinate = forge_maven_version(&entry.minecraft_version, loader_version);
    let forge_version_id = format!("{}-forge-{}", entry.minecraft_version, loader_version);
    let vanilla_json = instance
        .minecraft
        .join("versions")
        .join(&entry.minecraft_version)
        .join(format!("{}.json", entry.minecraft_version));
    let forge_json = instance
        .minecraft
        .join("versions")
        .join(&forge_version_id)
        .join(format!("{forge_version_id}.json"));
    let forge_installer = instance.minecraft.join("versions").join(".installers").join(format!(
        "forge-{forge_coordinate}-installer.jar"
    ));
    let launcher_profiles = instance.minecraft.join("launcher_profiles.json");
    let libraries = instance.minecraft.join("libraries");
    let logs_dir = paths.root.join("logs");
    let forge_installer_log = logs_dir.join("forge-installer.log");
    let forge_debug_log = logs_dir.join("forge-installer-debug.log");

    let checks = vec![
        DiagnosticCheck {
            name: format!("Java {java_major}"),
            path: java_exe
                .as_ref()
                .map(|path| path.display().to_string())
                .unwrap_or_else(|| java_root.join("<java.exe>").display().to_string()),
            present: java_exe
                .as_ref()
                .map(|path| verify_java_runtime(path, java_major).is_ok())
                .unwrap_or(false),
        },
        DiagnosticCheck {
            name: "Vanilla Minecraft JSON".into(),
            path: vanilla_json.display().to_string(),
            present: vanilla_json.is_file(),
        },
        DiagnosticCheck {
            name: "Forge launcher profile".into(),
            path: forge_json.display().to_string(),
            present: forge_json.is_file(),
        },
        DiagnosticCheck {
            name: "Forge installer JAR".into(),
            path: forge_installer.display().to_string(),
            present: forge_installer.is_file()
                && validate_forge_installer_archive(&forge_installer).is_ok(),
        },
        DiagnosticCheck {
            name: "Launcher profiles file".into(),
            path: launcher_profiles.display().to_string(),
            present: launcher_profiles.is_file(),
        },
        DiagnosticCheck {
            name: "Game directory".into(),
            path: instance.game.display().to_string(),
            present: instance.game.is_dir(),
        },
        DiagnosticCheck {
            name: "Forge libraries directory".into(),
            path: libraries.display().to_string(),
            present: libraries.is_dir(),
        },
    ];

    let ok_count = checks.iter().filter(|check| check.present).count();
    let missing_count = checks.len() - ok_count;

    Ok(InstallDiagnostics {
        build_id: entry.id,
        build_name: entry.name,
        data_directory: paths.root.display().to_string(),
        checks,
        forge_installer_log: forge_installer_log
            .is_file()
            .then(|| forge_installer_log.display().to_string()),
        forge_debug_log: forge_debug_log
            .is_file()
            .then(|| forge_debug_log.display().to_string()),
        ok_count,
        missing_count,
    })
}

pub fn open_launcher_target(target: &str, build_id: Option<&str>) -> Result<()> {
    let paths = app_paths()?;
    let resolved = match target {
        "data" => paths.root.clone(),
        "logs" => {
            let logs = paths.root.join("logs");
            fs::create_dir_all(&logs).context("Не удалось создать папку журналов")?;
            logs
        }
        "cache" => {
            fs::create_dir_all(&paths.cache).context("Не удалось создать папку кэша")?;
            paths.cache.clone()
        }
        "instance" | "game" => {
            let build_id = build_id
                .map(str::trim)
                .filter(|value| !value.is_empty())
                .ok_or_else(|| anyhow!("Для этой цели нужен идентификатор сборки"))?;
            validate_build_id(build_id)?;
            let instance = instance_paths(&paths, build_id)?;
            if target == "game" {
                fs::create_dir_all(&instance.game)
                    .context("Не удалось создать игровую папку сборки")?;
                instance.game
            } else {
                fs::create_dir_all(&instance.base)
                    .context("Не удалось создать папку инстанса")?;
                instance.base
            }
        }
        "forge-log" => {
            let logs = paths.root.join("logs");
            fs::create_dir_all(&logs).context("Не удалось создать папку журналов")?;
            let forge_log = logs.join("forge-installer.log");
            // Never create the log path as a directory: that breaks later Forge installs.
            if forge_log.is_file() {
                forge_log
            } else {
                logs
            }
        }
        _ => bail!("Неизвестная цель открытия: {target}"),
    };

    open_path_in_explorer(&resolved)
}

pub fn open_https_url(raw_url: &str) -> Result<()> {
    let url = raw_url.trim();
    validate_https_url(url, "Внешняя ссылка")?;
    if url.bytes().any(|byte| matches!(byte, b'"' | b'\n' | b'\r' | 0)) {
        bail!("Внешняя ссылка содержит недопустимые символы.");
    }
    // rundll32 avoids cmd.exe metacharacter splitting on &, |, etc.
    // Do not use CREATE_NO_WINDOW here: it can prevent the URL handler from opening.
    Command::new("rundll32")
        .args(["url.dll,FileProtocolHandler", url])
        .spawn()
        .with_context(|| format!("Не удалось открыть ссылку {url}"))?;
    Ok(())
}

fn open_path_in_explorer(path: &Path) -> Result<()> {
    if path.is_file() {
        let mut select_file = Command::new("explorer");
        select_file.arg(format!("/select,{}", path.display()));
        hide_console(&mut select_file)
            .spawn()
            .with_context(|| format!("Не удалось открыть {}", path.display()))?;
        return Ok(());
    }

    // If a stale mistaken directory exists where a log file should be, open the parent.
    if path
        .extension()
        .is_some_and(|ext| ext.eq_ignore_ascii_case("log"))
        && path.is_dir()
    {
        let parent = path
            .parent()
            .ok_or_else(|| anyhow!("Некорректный путь журнала {}", path.display()))?;
        let mut open_parent = Command::new("explorer");
        open_parent.arg(parent);
        hide_console(&mut open_parent)
            .spawn()
            .with_context(|| format!("Не удалось открыть {}", parent.display()))?;
        return Ok(());
    }

    if !path.exists() {
        fs::create_dir_all(path)
            .with_context(|| format!("Не удалось создать {}", path.display()))?;
    } else if !path.is_dir() {
        bail!("{} существует и не является папкой.", path.display());
    }
    let mut open_dir = Command::new("explorer");
    open_dir.arg(path);
    hide_console(&mut open_dir)
        .spawn()
        .with_context(|| format!("Не удалось открыть {}", path.display()))?;
    Ok(())
}

pub fn run_launch_pipeline(
    username: String,
    requested_build_id: String,
    app: AppHandle,
    busy: Arc<AtomicBool>,
) -> Result<()> {
    reset_progress_high_water();
    let username = username.trim().to_string();
    if !valid_username(&username) {
        bail!("Ник должен содержать от 3 до 16 символов: латиница, цифры и _.");
    }

    let paths = app_paths()?;
    fs::create_dir_all(&paths.root).context("Не удалось создать папку лаунчера")?;
    let mut config = load_or_create_config(&paths.config)?;
    emit_progress(
        &app,
        "catalog",
        "Обновляем каталог и манифест сборки…",
        1,
        "running",
    );
    clear_manifest_caches(&paths);
    let (catalog, catalog_source) = match load_catalog(&paths, &config, false) {
        Ok(remote) => remote,
        Err(remote_error) => load_catalog(&paths, &config, true).map_err(|cache_error| {
            remote_error.context(format!(
                "Не удалось обновить каталог сборок перед запуском; локальный кэш тоже недоступен: {cache_error}"
            ))
        })?,
    };
    let build_id = if requested_build_id.trim().is_empty() {
        config.selected_build_id.clone()
    } else {
        requested_build_id.trim().to_string()
    };
    validate_build_id(&build_id)?;
    let build_entry = catalog
        .builds
        .iter()
        .find(|entry| entry.id == build_id)
        .cloned()
        .ok_or_else(|| anyhow!("Сборка {build_id} отсутствует в каталоге."))?;

    if config.selected_build_id != build_id {
        config.selected_build_id = build_id.clone();
        write_json_atomic(&paths.config, &config)?;
    }

    if catalog_source.starts_with("Локальный") {
        emit_progress(
            &app,
            "catalog",
            "Каталог из локального кэша — онлайн-обновление не удалось",
            2,
            "running",
        );
    }

    let manifest = load_build_manifest(&paths, &config, &build_entry)?;
    validate_build_manifest(&build_entry, &manifest)?;
    let instance = instance_paths(&paths, &build_id)?;
    fs::create_dir_all(&instance.base)?;
    migrate_legacy_main_instance(&paths, &instance, &build_id)?;
    fs::create_dir_all(&instance.minecraft)?;
    fs::create_dir_all(&instance.game)?;

    // Assets and Maven libraries are immutable/shared Minecraft data. Keep each
    // profile's versions and game directory isolated, but map these two folders
    // to the common store with NTFS junctions. Existing per-profile files are
    // merged before the junction is installed.
    let assets_shared = ensure_shared_minecraft_directory(
        &paths.shared_minecraft.join("assets"),
        &instance.minecraft.join("assets"),
        "assets",
    )?;
    let libraries_shared = ensure_shared_minecraft_directory(
        &paths.shared_minecraft.join("libraries"),
        &instance.minecraft.join("libraries"),
        "libraries",
    )?;
    if !assets_shared || !libraries_shared {
        let mut local_folders = Vec::new();
        if !assets_shared {
            local_folders.push("assets");
        }
        if !libraries_shared {
            local_folders.push("libraries");
        }
        emit_progress(
            &app,
            "storage",
            &format!(
                "Не удалось безопасно объединить {}. Для этой сборки оставляем отдельные папки; установка продолжится без потери файлов.",
                local_folders.join(" и ")
            ),
            3,
            "running",
        );
    }

    emit_progress(
        &app,
        "java",
        &format!("Проверяем Java {}…", manifest.java_major),
        4,
        "running",
    );
    let java_root = paths
        .java_root
        .join(format!("runtime-java{}", manifest.java_major));
    let java_exe = ensure_java(&java_root, manifest.java_major, &app)?;
    emit_progress(&app, "java", "Java готова", 14, "running");

    let launcher = Launcher::new(instance.minecraft.clone());
    let mut progress_count = 0u8;
    let app_for_progress = app.clone();
    let mut progress = move |_event: ProgressEvent| {
        progress_count = progress_count.saturating_add(1);
        let percent = (18 + progress_count.min(35)).min(55);
        emit_progress(
            &app_for_progress,
            "install",
            "Проверяем файлы Minecraft…",
            percent,
            "running",
        );
    };

    emit_progress(
        &app,
        "install",
        &format!("Устанавливаем Minecraft {}…", manifest.minecraft_version),
        18,
        "running",
    );
    launcher
        .install_with_progress(
            InstallRequest::vanilla(manifest.minecraft_version.clone()),
            &mut progress,
        )
        .context("Не удалось установить базовые файлы Minecraft")?;

    // Verify the exact vanilla profile in the same Minecraft directory that the loader will use.
    let vanilla_json = instance
        .minecraft
        .join("versions")
        .join(&manifest.minecraft_version)
        .join(format!("{}.json", manifest.minecraft_version));
    if !vanilla_json.is_file() {
        bail!(
            "Minecraft {} не установлен в целевую папку профиля. Ожидался файл {}. Установщик модлоадера не запускался.",
            manifest.minecraft_version,
            vanilla_json.display()
        );
    }
    launcher
        .load_version(&manifest.minecraft_version)
        .with_context(|| {
            format!(
                "Не удалось прочитать установленный vanilla-профиль Minecraft {} из {}",
                manifest.minecraft_version,
                instance.minecraft.display()
            )
        })?;

    let version = ensure_loader(
        &launcher,
        &manifest,
        &instance,
        &paths,
        &java_exe,
        &app,
        &mut progress,
    )?;

    emit_progress(
        &app,
        "mods",
        &format!("Проверяем сборку {} · {}…", manifest.name, manifest.version),
        80,
        "running",
    );
    sync_manifest_files(&manifest.files, &instance, &app)?;
    crate::servers_dat::apply_manifest_servers(&instance.game, &manifest.servers)
        .context("Не удалось записать список серверов сборки")?;
    let resource_packs = crate::options_txt::resource_pack_file_names_from_paths(
        manifest.files.iter().map(|file| file.path.as_str()),
    );
    crate::options_txt::apply_enabled_resource_packs(&instance.game, &resource_packs)
        .context("Не удалось включить текстурпаки сборки")?;

    emit_progress(&app, "launch", "Подготавливаем запуск игры…", 96, "running");
    let mut launch = launcher
        .build_launch_command_from_version(
            &version,
            LaunchOptions {
                account: Account::offline(&username),
                java_executable: Some(java_exe),
                game_directory: Some(instance.game.clone()),
                custom_resolution: if config.custom_resolution {
                    Some((config.resolution_width, config.resolution_height))
                } else {
                    None
                },
                ..Default::default()
            },
        )
        .context("Не удалось подготовить команду запуска Minecraft")?;

    // Add JVM memory limits before the main class and Minecraft arguments.
    launch.args.insert(0, format!("-Xmx{}M", config.memory_mb));
    launch.args.insert(0, "-Xms1024M".to_string());
    if config.fullscreen
        && !launch
            .args
            .iter()
            .any(|argument| argument == "--fullscreen")
    {
        launch.args.push("--fullscreen".to_string());
    }

    let mut game = Command::new(&launch.executable);
    game.args(&launch.args).current_dir(&launch.working_dir);
    let child = hide_console(&mut game)
        .spawn()
        .context("Не удалось запустить Java/Minecraft")?;

    emit_progress(
        &app,
        "launched",
        &format!("{} запущена под ником {username}.", build_entry.name),
        100,
        "success",
    );
    crate::discord_presence::set_playing(&build_entry.name);
    if config.hide_on_game_launch {
        hide_main_window(&app);
    }
    monitor_game_process(child, app, busy);
    Ok(())
}

fn summarize_build(entry: &BuildEntry, config: &LauncherConfig) -> BuildSummary {
    let loader_type = entry_loader_kind(entry);
    let mut loader_version = entry_loader_version(entry).to_string();
    if loader_version.is_empty() && loader_type == "forge" && entry.id == "main" {
        loader_version = config.forge_version.clone();
    }
    let forge_version = if loader_type == "forge" {
        loader_version.clone()
    } else {
        String::new()
    };
    BuildSummary {
        id: entry.id.clone(),
        name: entry.name.clone(),
        description: if entry.description.is_empty() {
            "Серверная сборка Minecraft".to_string()
        } else {
            entry.description.clone()
        },
        version: if entry.version.is_empty() {
            "".to_string()
        } else {
            entry.version.clone()
        },
        minecraft_version: if entry.minecraft_version.is_empty() {
            DEFAULT_MINECRAFT_VERSION.to_string()
        } else {
            entry.minecraft_version.clone()
        },
        loader_type,
        loader_version,
        forge_version,
        recommended: entry.recommended,
    }
}

fn load_catalog(
    paths: &AppPaths,
    config: &LauncherConfig,
    allow_cache_fallback: bool,
) -> Result<(BuildCatalog, String)> {
    if is_placeholder_url(DEFAULT_CATALOG_URL) {
        let mut default = BuildEntry {
            id: "main".to_string(),
            name: "Основная сборка".to_string(),
            description: "Minecraft 1.20.1 · Forge".to_string(),
            manifest_url: String::new(),
            version: "local".to_string(),
            minecraft_version: DEFAULT_MINECRAFT_VERSION.to_string(),
            loader: LoaderManifest {
                kind: "forge".to_string(),
                version: config.forge_version.clone(),
            },
            forge_version: config.forge_version.clone(),
            recommended: true,
        };
        normalize_build_entry(&mut default);
        return Ok((
            BuildCatalog {
                schema_version: 2,
                builds: vec![default],
            },
            "Локальная конфигурация".to_string(),
        ));
    }

    validate_https_url(DEFAULT_CATALOG_URL, "Каталог сборок")?;
    let cache_path = paths.cache.join("catalog-cache.json");

    let client = http_client()?;
    let remote_result =
        fetch_signed_json::<BuildCatalog>(client, DEFAULT_CATALOG_URL, "каталог сборок").and_then(
            |(mut catalog, raw_json, signature_hex)| {
                normalize_catalog(&mut catalog);
                validate_remote_catalog(&catalog)?;
                let cache = CatalogCache {
                    source_url: DEFAULT_CATALOG_URL.to_string(),
                    raw_json,
                    signature_hex,
                };
                write_json_atomic(&cache_path, &cache)?;
                Ok(catalog)
            },
        );

    match remote_result {
        Ok(catalog) => Ok((catalog, "GitHub / HTTPS".to_string())),
        Err(remote_error) => {
            if allow_cache_fallback {
                if let Some(mut cached_catalog) = read_verified_catalog_cache(&cache_path) {
                    normalize_catalog(&mut cached_catalog);
                    return Ok((
                        cached_catalog,
                        "Локальный кэш · подпись проверена".to_string(),
                    ));
                }
            }
            Err(remote_error).context(if allow_cache_fallback {
                "Не удалось получить каталог сборок; локального кэша для этого URL нет"
            } else {
                "Не удалось обновить каталог с GitHub. Старая версия не подставлялась; проверьте соединение и URL"
            })
        }
    }
}

fn read_verified_catalog_cache(cache_path: &Path) -> Option<BuildCatalog> {
    if !cache_path.is_file() {
        return None;
    }
    let cache = read_json::<CatalogCache>(cache_path).ok()?;
    if cache.source_url != DEFAULT_CATALOG_URL {
        return None;
    }
    let cached_catalog = parse_verified_json::<BuildCatalog>(
        &cache.raw_json,
        &cache.signature_hex,
        "локальный кэш каталога",
    )
    .ok()?;
    validate_remote_catalog(&cached_catalog).ok()?;
    Some(cached_catalog)
}

fn load_news_feed(
    cache_path: &Path,
    allow_cache_fallback: bool,
) -> Result<(NewsFeedDocument, String)> {
    if is_placeholder_url(DEFAULT_NEWS_URL) {
        return Ok((
            NewsFeedDocument {
                schema_version: 1,
                source: "Локальный пример".to_string(),
                items: vec![NewsFeedEntry {
                    id: "welcome".to_string(),
                    title: "Добро пожаловать в A-Project".to_string(),
                    body: "Новости сервера появятся здесь после синхронизации канала Discord.".to_string(),
                    author: "A-Project".to_string(),
                    published_at: "2026-01-01T00:00:00Z".to_string(),
                    url: None,
                }],
            },
            "Локальный пример".to_string(),
        ));
    }

    validate_https_url(DEFAULT_NEWS_URL, "Лента новостей")?;

    let client = http_client()?;
    let remote_result =
        fetch_signed_json::<NewsFeedDocument>(client, DEFAULT_NEWS_URL, "лента новостей").and_then(
            |(document, raw_json, signature_hex)| {
                validate_news_feed(&document)?;
                let cache = NewsCache {
                    source_url: DEFAULT_NEWS_URL.to_string(),
                    raw_json,
                    signature_hex,
                };
                write_json_atomic(cache_path, &cache)?;
                Ok(document)
            },
        );

    match remote_result {
        Ok(document) => Ok((document, "Discord · Distribution".to_string())),
        Err(remote_error) => {
            if allow_cache_fallback {
                if let Some(cached) = read_verified_news_cache(cache_path) {
                    return Ok((
                        cached,
                        "Локальный кэш · подпись проверена".to_string(),
                    ));
                }
                let detail = format!("{remote_error:#}");
                let detail_lower = detail.to_ascii_lowercase();
                let signature_problem = detail_lower.contains("подпись")
                    || detail_lower.contains("signature")
                    || detail_lower.contains("недействительн")
                    || detail_lower.contains("ed25519")
                    || detail_lower.contains("публичн")
                    || detail_lower.contains("public key");
                let missing_or_network = detail.contains("404")
                    || detail_lower.contains("not found")
                    || detail_lower.contains("error sending request")
                    || detail_lower.contains("timed out")
                    || detail_lower.contains("timeout")
                    || detail_lower.contains("connection")
                    || detail_lower.contains("dns")
                    || detail.contains("HTTP-ошибку")
                    || detail.contains("Не удалось скачать");
                if missing_or_network && !signature_problem {
                    return Ok((
                        NewsFeedDocument {
                            schema_version: 1,
                            source: "Лента временно недоступна".to_string(),
                            items: Vec::new(),
                        },
                        "Лента недоступна".to_string(),
                    ));
                }
            }
            Err(remote_error).context(if allow_cache_fallback {
                "Не удалось получить новости; локального кэша нет"
            } else {
                "Не удалось обновить новости. Старая лента не подставлялась"
            })
        }
    }
}

fn read_verified_news_cache(cache_path: &Path) -> Option<NewsFeedDocument> {
    if !cache_path.is_file() {
        return None;
    }
    let cache = read_json::<NewsCache>(cache_path).ok()?;
    if cache.source_url != DEFAULT_NEWS_URL {
        return None;
    }
    let cached = parse_verified_json::<NewsFeedDocument>(
        &cache.raw_json,
        &cache.signature_hex,
        "локальный кэш новостей",
    )
    .ok()?;
    validate_news_feed(&cached).ok()?;
    Some(cached)
}

fn validate_news_feed(document: &NewsFeedDocument) -> Result<()> {
    if document.schema_version != 1 {
        bail!(
            "Неподдерживаемая версия ленты новостей: {}. Ожидалась 1.",
            document.schema_version
        );
    }
    if document.items.len() > MAX_NEWS_ITEMS {
        bail!(
            "В ленте новостей слишком много записей ({}). Лимит — {}.",
            document.items.len(),
            MAX_NEWS_ITEMS
        );
    }
    let mut seen_ids = HashSet::new();
    for entry in &document.items {
        let id = entry.id.trim();
        if id.is_empty() {
            bail!("У новости не задан id.");
        }
        if id.chars().count() > MAX_NEWS_ID_CHARS {
            bail!("У новости слишком длинный id (лимит {MAX_NEWS_ID_CHARS}).");
        }
        if !seen_ids.insert(id.to_string()) {
            bail!("В ленте новостей повторяется id {id}.");
        }
        if entry.title.trim().is_empty() {
            bail!("У новости {id} пустой заголовок.");
        }
        if entry.title.chars().count() > MAX_NEWS_TITLE_CHARS {
            bail!("У новости {id} слишком длинный заголовок (лимит {MAX_NEWS_TITLE_CHARS}).");
        }
        if entry.body.trim().is_empty() {
            bail!("У новости {id} пустой текст.");
        }
        if entry.body.chars().count() > MAX_NEWS_BODY_CHARS {
            bail!("У новости {id} слишком длинный текст (лимит {MAX_NEWS_BODY_CHARS}).");
        }
        if entry.author.chars().count() > MAX_NEWS_AUTHOR_CHARS {
            bail!("У новости {id} слишком длинный автор (лимит {MAX_NEWS_AUTHOR_CHARS}).");
        }
        if let Some(url) = &entry.url {
            if !url.trim().is_empty() {
                validate_https_url(url, &format!("Ссылка новости {id}"))?;
            }
        }
    }
    Ok(())
}

fn clear_manifest_caches(paths: &AppPaths) {
    let manifests_cache = paths.cache.join("manifests");
    let Ok(entries) = fs::read_dir(&manifests_cache) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if path
            .extension()
            .and_then(|ext| ext.to_str())
            .is_some_and(|ext| ext.eq_ignore_ascii_case("json"))
        {
            let _ = fs::remove_file(path);
        }
    }
}

fn load_build_manifest(
    paths: &AppPaths,
    config: &LauncherConfig,
    entry: &BuildEntry,
) -> Result<BuildManifest> {
    if entry.manifest_url.trim().is_empty() {
        bail!(
            "Для сборки {} не задан манифест. Обратитесь к администратору A-Project.",
            entry.id
        );
    }

    validate_https_url(&entry.manifest_url, "Манифест сборки")?;
    let cache_path = paths
        .cache
        .join("manifests")
        .join(format!("{}.json", entry.id));

    // Always prefer a fresh signed remote manifest. Cache is only a network fallback.
    // Matching catalog version alone is not enough: admins often keep version 1.0.0
    // while adding dependency jars (e.g. JEI + mezz_config).
    let client = http_client()?;
    let remote_result = fetch_signed_json::<BuildManifest>(
        client,
        &entry.manifest_url,
        &format!("манифест сборки {}", entry.id),
    )
    .and_then(|(manifest, raw_json, signature_hex)| {
        let manifest = normalize_build_manifest(entry, config, manifest);
        validate_build_manifest(entry, &manifest)?;
        let cache = ManifestCache {
            source_url: entry.manifest_url.clone(),
            raw_json,
            signature_hex,
        };
        let _ = fs::create_dir_all(paths.cache.join("manifests"));
        write_json_atomic(&cache_path, &cache)?;
        Ok(manifest)
    });
    match remote_result {
        Ok(manifest) => Ok(manifest),
        Err(remote_error) => {
            if let Some(manifest) = read_verified_manifest_cache(entry, config, &cache_path) {
                return Ok(manifest);
            }
            Err(remote_error).context(format!("Не удалось загрузить манифест сборки {}", entry.id))
        }
    }
}

fn read_verified_manifest_cache(
    entry: &BuildEntry,
    config: &LauncherConfig,
    cache_path: &Path,
) -> Option<BuildManifest> {
    if !cache_path.is_file() {
        return None;
    }
    let cache = read_json::<ManifestCache>(cache_path).ok()?;
    if cache.source_url != entry.manifest_url {
        return None;
    }
    let cached_manifest = parse_verified_json::<BuildManifest>(
        &cache.raw_json,
        &cache.signature_hex,
        &format!("локальный кэш манифеста {}", entry.id),
    )
    .ok()?;
    let manifest = normalize_build_manifest(entry, config, cached_manifest);
    validate_build_manifest(entry, &manifest).ok()?;
    Some(manifest)
}

fn normalize_build_manifest(
    entry: &BuildEntry,
    config: &LauncherConfig,
    mut manifest: BuildManifest,
) -> BuildManifest {
    if manifest.id.trim().is_empty() {
        manifest.id = entry.id.clone();
    }
    if manifest.name.trim().is_empty() {
        manifest.name = entry.name.clone();
    }
    if manifest.version.trim().is_empty() {
        manifest.version = entry.version.clone().if_empty("1.0.0");
    }
    if manifest.minecraft_version.trim().is_empty() {
        manifest.minecraft_version = entry
            .minecraft_version
            .clone()
            .if_empty(DEFAULT_MINECRAFT_VERSION);
    }
    if manifest.loader.kind.trim().is_empty() {
        manifest.loader.kind = entry_loader_kind(entry);
    } else {
        manifest.loader.kind = normalize_loader_kind(&manifest.loader.kind);
    }
    if manifest.loader.version.trim().is_empty() {
        let from_entry = entry_loader_version(entry);
        manifest.loader.version = if from_entry.is_empty() {
            if manifest.loader.kind == "forge" {
                config.forge_version.clone()
            } else {
                String::new()
            }
        } else {
            from_entry.to_string()
        };
    }
    if manifest.java_major == 0 {
        manifest.java_major = 17;
    }
    manifest
}

fn validate_remote_catalog(catalog: &BuildCatalog) -> Result<()> {
    validate_catalog(catalog)?;
    for entry in &catalog.builds {
        if entry.manifest_url.trim().is_empty() {
            bail!("У удалённой сборки {} не задан manifest_url. Для каждой сборки нужен отдельный манифест.", entry.id);
        }
        if entry.version.trim().is_empty() {
            bail!("У удалённой сборки {} не указана версия сборки.", entry.id);
        }
        validate_version_component(&entry.minecraft_version, "Minecraft в каталоге")?;
        let loader_kind = entry_loader_kind(entry);
        if !is_known_loader(&loader_kind) {
            bail!(
                "Сборка {} использует неизвестный загрузчик {}.",
                entry.id,
                loader_kind
            );
        }
        validate_version_component(
            entry_loader_version(entry),
            &format!("{} в каталоге", loader_display_name(&loader_kind)),
        )?;
    }
    Ok(())
}

fn validate_catalog(catalog: &BuildCatalog) -> Result<()> {
    if catalog.schema_version != 1 && catalog.schema_version != 2 {
        bail!(
            "Неподдерживаемая версия каталога: {}. Ожидалась 1 или 2.",
            catalog.schema_version
        );
    }
    if catalog.builds.is_empty() || catalog.builds.len() > MAX_CATALOG_BUILDS {
        bail!("Каталог должен содержать от 1 до {MAX_CATALOG_BUILDS} сборок.");
    }
    let mut ids = HashSet::new();
    for entry in &catalog.builds {
        validate_build_id(&entry.id)?;
        if entry.name.trim().is_empty() || entry.name.len() > 80 {
            bail!("У сборки {} некорректное название.", entry.id);
        }
        if !entry.manifest_url.is_empty() {
            validate_https_url(&entry.manifest_url, "URL манифеста")?;
        }
        if !ids.insert(entry.id.to_ascii_lowercase()) {
            bail!("В каталоге повторяется ID сборки {}.", entry.id);
        }
    }
    Ok(())
}

fn validate_build_manifest(entry: &BuildEntry, manifest: &BuildManifest) -> Result<()> {
    if manifest.schema_version != 1 {
        bail!(
            "Неподдерживаемая версия манифеста {}: {}.",
            entry.id,
            manifest.schema_version
        );
    }
    if manifest.id != entry.id {
        bail!(
            "ID в манифесте ({}) не совпадает с ID каталога ({}).",
            manifest.id,
            entry.id
        );
    }
    if !entry.version.is_empty() && manifest.version != entry.version {
        bail!(
            "Версия сборки в каталоге ({}) не совпадает с манифестом ({}).",
            entry.version,
            manifest.version
        );
    }
    if !entry.minecraft_version.is_empty() && manifest.minecraft_version != entry.minecraft_version
    {
        bail!(
            "Версия Minecraft в каталоге ({}) не совпадает с манифестом ({}).",
            entry.minecraft_version,
            manifest.minecraft_version
        );
    }
    let catalog_loader_kind = entry_loader_kind(entry);
    let catalog_loader_version = entry_loader_version(entry);
    let manifest_loader_kind = normalize_loader_kind(&manifest.loader.kind);
    if !catalog_loader_version.is_empty() && manifest.loader.version != catalog_loader_version {
        bail!(
            "Версия {} в каталоге ({}) не совпадает с манифестом ({}).",
            loader_display_name(&catalog_loader_kind),
            catalog_loader_version,
            manifest.loader.version
        );
    }
    if !catalog_loader_kind.is_empty() && manifest_loader_kind != catalog_loader_kind {
        bail!(
            "Загрузчик в каталоге ({}) не совпадает с манифестом ({}).",
            catalog_loader_kind,
            manifest_loader_kind
        );
    }
    validate_version_component(&manifest.minecraft_version, "Minecraft")?;
    if !is_known_loader(&manifest_loader_kind) {
        bail!(
            "Сборка {} использует неизвестный загрузчик {}.",
            entry.id,
            manifest.loader.kind
        );
    }
    validate_version_component(
        &manifest.loader.version,
        loader_display_name(&manifest_loader_kind),
    )?;
    if manifest.java_major < 8 || manifest.java_major > 99 {
        bail!(
            "Некорректная версия Java {} в манифесте.",
            manifest.java_major
        );
    }
    if manifest.files.len() > MAX_MANIFEST_FILES {
        bail!("В манифесте слишком много файлов (максимум {MAX_MANIFEST_FILES}).");
    }
    let mut paths = HashSet::new();
    for file in &manifest.files {
        validate_managed_path(&file.path)?;
        validate_https_url(&file.url, "URL файла сборки")?;
        validate_sha256(&file.sha256)?;
        if !paths.insert(file.path.to_ascii_lowercase()) {
            bail!("В манифесте повторяется путь {}.", file.path);
        }
    }
    if manifest.servers.len() > MAX_MANIFEST_SERVERS {
        bail!("В манифесте слишком много серверов (максимум {MAX_MANIFEST_SERVERS}).");
    }
    crate::servers_dat::validate_manifest_servers(&manifest.servers)?;
    Ok(())
}

fn validate_build_id(id: &str) -> Result<()> {
    if id.is_empty()
        || id.len() > 48
        || !id
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || byte == b'-' || byte == b'_')
    {
        bail!("Недопустимый ID сборки: {id}");
    }
    Ok(())
}

fn validate_version_component(value: &str, label: &str) -> Result<()> {
    if value.is_empty()
        || value.len() > 32
        || !value
            .bytes()
            .all(|byte| byte.is_ascii_digit() || byte == b'.' || byte == b'-' || byte == b'+')
    {
        bail!("Некорректная версия {label}: {value}");
    }
    Ok(())
}

fn is_placeholder_url(value: &str) -> bool {
    value.trim().is_empty() || value.contains("OWNER/") || value.contains("REPLACE_")
}

fn validate_https_url(value: &str, label: &str) -> Result<()> {
    let value = value.trim();
    if value.len() > 2048 {
        bail!("{label}: слишком длинный URL.");
    }
    if !value.starts_with("https://") {
        bail!("{label}: разрешены только HTTPS-ссылки.");
    }
    let parsed =
        reqwest::Url::parse(value).with_context(|| format!("Некорректный URL ({label})"))?;
    if parsed.scheme() != "https" {
        bail!("{label}: разрешены только HTTPS-ссылки.");
    }
    let host = parsed
        .host_str()
        .filter(|host| !host.is_empty())
        .ok_or_else(|| anyhow!("Некорректный URL ({label})."))?;
    if host.eq_ignore_ascii_case("localhost") || host == "127.0.0.1" || host == "::1" {
        bail!("{label}: локальные адреса запрещены.");
    }
    if !parsed.username().is_empty() || parsed.password().is_some() {
        bail!("{label}: URL с логином/паролем запрещены.");
    }
    Ok(())
}

fn validate_sha256(value: &str) -> Result<()> {
    if value.len() != 64 || !value.bytes().all(|byte| byte.is_ascii_hexdigit()) {
        bail!("Некорректный SHA-256: {value}");
    }
    Ok(())
}

fn validate_managed_path(value: &str) -> Result<PathBuf> {
    if value.is_empty() || value.contains('\\') || value.contains(':') || value.starts_with('/') {
        bail!("Недопустимый путь файла сборки: {value}");
    }
    let path = Path::new(value);
    if path.is_absolute()
        || path.components().count() < 2
        || path
            .components()
            .any(|component| !matches!(component, Component::Normal(_)))
    {
        bail!("Путь файла сборки должен указывать на файл внутри разрешённой папки: {value}");
    }
    let mut components = path.components();
    let Some(Component::Normal(first)) = components.next() else {
        bail!("Недопустимый путь файла сборки: {value}");
    };
    let root = first.to_string_lossy().to_ascii_lowercase();
    let allowed_roots = [
        "mods",
        "config",
        "resourcepacks",
        "shaderpacks",
        "defaultconfigs",
        "scripts",
    ];
    if !allowed_roots.contains(&root.as_str()) {
        bail!("Файлы сборки разрешено размещать только в mods/, config/, resourcepacks/, shaderpacks/, defaultconfigs/ и scripts/: {value}");
    }
    if root == "mods" && !value.to_ascii_lowercase().ends_with(".jar") {
        bail!("Файлы в mods/ должны иметь расширение .jar: {value}");
    }
    if root == "resourcepacks" && !value.to_ascii_lowercase().ends_with(".zip") {
        bail!("Файлы в resourcepacks/ должны иметь расширение .zip: {value}");
    }
    Ok(path.to_path_buf())
}

fn ensure_loader(
    launcher: &Launcher,
    manifest: &BuildManifest,
    instance: &InstancePaths,
    paths: &AppPaths,
    java_exe: &Path,
    app: &AppHandle,
    progress: &mut dyn ProgressReporter,
) -> Result<VersionJson> {
    let kind = normalize_loader_kind(&manifest.loader.kind);
    match kind.as_str() {
        "forge" => ensure_forge_loader(launcher, manifest, instance, paths, java_exe, app, progress),
        "neoforge" => {
            bail!("Загрузчик NeoForge пока не поддерживается. Выбери Forge-сборку или дождись обновления лаунчера.")
        }
        "fabric" => {
            bail!("Загрузчик Fabric пока не поддерживается. Выбери Forge-сборку или дождись обновления лаунчера.")
        }
        other => bail!("Неизвестный загрузчик модов: {other}."),
    }
}

fn ensure_forge_loader(
    launcher: &Launcher,
    manifest: &BuildManifest,
    instance: &InstancePaths,
    paths: &AppPaths,
    java_exe: &Path,
    app: &AppHandle,
    progress: &mut dyn ProgressReporter,
) -> Result<VersionJson> {
    ensure_launcher_profiles(&instance.minecraft)?;

    let forge_coordinate =
        forge_maven_version(&manifest.minecraft_version, &manifest.loader.version);
    let installed_version_id = format!(
        "{}-forge-{}",
        manifest.minecraft_version, manifest.loader.version
    );
    let version = match launcher.load_version(&installed_version_id) {
        Ok(existing) => existing,
        Err(_) => {
            emit_progress(app, "forge", "Устанавливаем Forge…", 62, "running");
            let installer = ensure_forge_installer(&instance.minecraft, &forge_coordinate, app)?;
            run_forge_installer(
                java_exe,
                &installer,
                &instance.minecraft,
                &paths.root,
                &forge_coordinate,
            )?;
            launcher.load_version(&installed_version_id).with_context(|| {
                format!(
                    "Forge завершил установку, но профиль {installed_version_id} не найден или повреждён"
                )
            })?
        }
    };

    emit_progress(app, "forge", "Проверяем библиотеки Forge…", 72, "running");
    install_version_files(&version, &instance.minecraft, progress)
        .context("Не удалось загрузить библиотеки и файлы Forge")?;
    Ok(version)
}

fn forge_maven_version(minecraft_version: &str, forge_version: &str) -> String {
    format!("{minecraft_version}-{forge_version}")
}

fn instance_paths(paths: &AppPaths, build_id: &str) -> Result<InstancePaths> {
    validate_build_id(build_id)?;
    let base = paths.instances.join(build_id);
    Ok(InstancePaths {
        minecraft: base.join("minecraft"),
        game: base.join("game"),
        managed_files: base.join("managed-files.json"),
        base,
    })
}

/// Returns true when the profile folder is linked to the shared Minecraft store.
/// Returns false when a conflict or filesystem limitation requires keeping a
/// fully local copy for this profile. In either case, existing files stay usable.
// Treat an ordinary directory as "not a junction". The junction crate reports
// Windows ERROR_NOT_A_REPARSE_POINT (4390) for ordinary directories.
fn is_junction_path(path: &Path) -> Result<bool> {
    match junction::exists(path) {
        Ok(is_junction) => Ok(is_junction),
        Err(error) if error.raw_os_error() == Some(4390) => Ok(false),
        Err(error) => Err(error)
            .with_context(|| format!("Could not inspect reparse point {}", path.display())),
    }
}
fn ensure_shared_minecraft_directory(
    shared_directory: &Path,
    profile_directory: &Path,
    label: &str,
) -> Result<bool> {
    fs::create_dir_all(shared_directory).with_context(|| {
        format!(
            "Не удалось создать общую папку Minecraft {}",
            shared_directory.display()
        )
    })?;

    if is_junction_path(profile_directory).with_context(|| {
        format!(
            "Не удалось проверить junction {}",
            profile_directory.display()
        )
    })? {
        let existing_target = junction::get_target(profile_directory).with_context(|| {
            format!(
                "Не удалось прочитать цель junction {}",
                profile_directory.display()
            )
        })?;
        if same_windows_path(&existing_target, shared_directory) {
            return Ok(true);
        }
        bail!(
            "Папка {} уже является junction на неожиданный путь {}. Автоматически менять его небезопасно.",
            profile_directory.display(),
            existing_target.display()
        );
    }

    let profile_metadata = match fs::symlink_metadata(profile_directory) {
        Ok(metadata) => Some(metadata),
        Err(error) if error.kind() == io::ErrorKind::NotFound => None,
        Err(error) => {
            return Err(error).with_context(|| {
                format!(
                    "Не удалось проверить папку профиля {}",
                    profile_directory.display()
                )
            })
        }
    };

    let has_local_directory = if let Some(metadata) = profile_metadata {
        if metadata.file_type().is_symlink() || !metadata.is_dir() {
            bail!(
                "Ожидалась обычная папка {}. Символические ссылки и файлы автоматически не заменяются.",
                profile_directory.display()
            );
        }

        // A different file at the same Maven path cannot safely be combined in
        // one shared directory. Keep this profile local instead of overwriting it.
        if !merge_directory_without_overwrite(profile_directory, shared_directory)? {
            return Ok(false);
        }
        true
    } else {
        false
    };

    let parent = profile_directory.parent().ok_or_else(|| {
        anyhow!(
            "У папки профиля {} отсутствует родительский каталог",
            profile_directory.display()
        )
    })?;
    fs::create_dir_all(parent)?;

    let stamp = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_nanos();
    let temp_junction = parent.join(format!(".{label}.a-project-link-{stamp}"));
    if junction::create(shared_directory, &temp_junction).is_err() {
        let _ = junction::delete(&temp_junction);
        if !has_local_directory {
            fs::create_dir_all(profile_directory)?;
        }
        return Ok(false);
    }

    if has_local_directory {
        let backup = parent.join(format!(".{label}.a-project-backup-{stamp}"));
        if fs::rename(profile_directory, &backup).is_err() {
            let _ = junction::delete(&temp_junction);
            return Ok(false);
        }

        if fs::rename(&temp_junction, profile_directory).is_err() {
            let _ = fs::rename(&backup, profile_directory);
            let _ = junction::delete(&temp_junction);
            return Ok(false);
        }

        // The content has already been copied and verified in the shared store.
        // If cleanup fails, the junction is still valid; keep the backup rather
        // than rolling back a successful migration.
        let _ = fs::remove_dir_all(backup);
    } else if fs::rename(&temp_junction, profile_directory).is_err() {
        let _ = junction::delete(&temp_junction);
        fs::create_dir_all(profile_directory)?;
        return Ok(false);
    }

    Ok(true)
}

fn same_windows_path(left: &Path, right: &Path) -> bool {
    let left = fs::canonicalize(left).unwrap_or_else(|_| left.to_path_buf());
    let right = fs::canonicalize(right).unwrap_or_else(|_| right.to_path_buf());
    left.to_string_lossy()
        .eq_ignore_ascii_case(&right.to_string_lossy())
}

/// Copies files from an existing profile folder into the shared store without
/// replacing anything. A byte-different collision returns false and leaves the
/// source directory in place so that the profile can keep using its own files.
fn merge_directory_without_overwrite(source: &Path, destination: &Path) -> Result<bool> {
    for entry in WalkDir::new(source).follow_links(false) {
        let entry = entry?;
        let relative = entry.path().strip_prefix(source)?;
        if relative.as_os_str().is_empty() {
            continue;
        }
        if entry.file_type().is_symlink() {
            return Ok(false);
        }

        let target = destination.join(relative);
        if entry.file_type().is_dir() {
            if target.exists() && !target.is_dir() {
                return Ok(false);
            }
            fs::create_dir_all(&target)?;
        } else if entry.file_type().is_file() {
            if target.exists() {
                if !target.is_file() || !same_file_bytes(entry.path(), &target)? {
                    return Ok(false);
                }
            } else {
                if let Some(parent) = target.parent() {
                    fs::create_dir_all(parent)?;
                }
                fs::copy(entry.path(), &target).with_context(|| {
                    format!(
                        "Не удалось перенести {} в общую папку",
                        entry.path().display()
                    )
                })?;
            }
        } else {
            return Ok(false);
        }
    }
    Ok(true)
}

fn migrate_legacy_main_instance(
    paths: &AppPaths,
    instance: &InstancePaths,
    build_id: &str,
) -> Result<()> {
    if build_id != "main" {
        return Ok(());
    }
    fs::create_dir_all(&instance.base)?;
    let legacy_minecraft = paths.root.join("minecraft");
    let legacy_game = paths.root.join("instance");
    if !instance.minecraft.exists() && legacy_minecraft.exists() {
        move_or_copy_directory(&legacy_minecraft, &instance.minecraft)?;
    }
    if !instance.game.exists() && legacy_game.exists() {
        move_or_copy_directory(&legacy_game, &instance.game)?;
    }

    // 0.3.x stored only filenames, not hashes. It is impossible to know whether a file
    // was edited by the player after the last launcher update. Do not silently adopt these
    // files as managed: the first 0.4.x sync will back up any existing file it replaces, and
    // files absent from the new manifest will be left untouched.
    Ok(())
}

fn move_or_copy_directory(source: &Path, destination: &Path) -> Result<()> {
    if destination.exists() {
        return Ok(());
    }
    if let Some(parent) = destination.parent() {
        fs::create_dir_all(parent)?;
    }
    match fs::rename(source, destination) {
        Ok(()) => Ok(()),
        Err(_) => {
            fs::create_dir_all(destination)?;
            for entry in WalkDir::new(source).follow_links(false) {
                let entry = entry?;
                let relative = entry.path().strip_prefix(source)?;
                if relative.as_os_str().is_empty() {
                    continue;
                }
                let target = destination.join(relative);
                if entry.file_type().is_dir() {
                    fs::create_dir_all(&target)?;
                } else if entry.file_type().is_file() {
                    if let Some(parent) = target.parent() {
                        fs::create_dir_all(parent)?;
                    }
                    fs::copy(entry.path(), &target)?;
                }
            }
            fs::remove_dir_all(source).ok();
            Ok(())
        }
    }
}

fn ensure_launcher_profiles(minecraft_dir: &Path) -> Result<PathBuf> {
    fs::create_dir_all(minecraft_dir)
        .with_context(|| format!("Не удалось создать папку игры {}", minecraft_dir.display()))?;

    let regular = minecraft_dir.join("launcher_profiles.json");
    let microsoft_store = minecraft_dir.join("launcher_profiles_microsoft_store.json");

    // Forge's installer checks the standard launcher_profiles.json path.
    // If the Microsoft Store variant is the only one present, copy it rather
    // than passing its alternate filename to the installer.
    if !regular.is_file() {
        if microsoft_store.is_file() {
            let raw = fs::read(&microsoft_store)
                .with_context(|| format!("Не удалось прочитать {}", microsoft_store.display()))?;
            let parsed: serde_json::Value = serde_json::from_slice(&raw).with_context(|| {
                format!(
                    "Файл {} содержит некорректный JSON",
                    microsoft_store.display()
                )
            })?;
            if !parsed.is_object() {
                bail!(
                    "Файл {} должен содержать JSON-объект",
                    microsoft_store.display()
                );
            }
            atomic_write(&regular, &raw)
                .with_context(|| format!("Не удалось создать {}", regular.display()))?;
        } else {
            let initial = serde_json::json!({"profiles": {}, "settings": {}, "version": 3});
            write_json_atomic(&regular, &initial).with_context(|| {
                format!("Не удалось создать профиль Forge: {}", regular.display())
            })?;
        }
    }

    let raw = fs::read_to_string(&regular)
        .with_context(|| format!("Не удалось прочитать {}", regular.display()))?;
    let parsed: serde_json::Value = serde_json::from_str(&raw)
        .with_context(|| format!("Файл {} содержит некорректный JSON", regular.display()))?;
    if !parsed.is_object() {
        bail!("Файл {} должен содержать JSON-объект", regular.display());
    }
    Ok(regular)
}

fn validate_forge_installer_archive(path: &Path) -> Result<()> {
    let file = File::open(path)?;
    let mut archive = ZipArchive::new(file)
        .context("Файл Forge installer не является корректным ZIP/JAR архивом")?;
    archive
        .by_name("install_profile.json")
        .context("В архиве Forge отсутствует install_profile.json")?;
    Ok(())
}

fn validate_forge_installer_bytes(bytes: &[u8]) -> Result<()> {
    let cursor = Cursor::new(bytes);
    let mut archive = ZipArchive::new(cursor)
        .context("Файл Forge installer не является корректным ZIP/JAR архивом")?;
    archive
        .by_name("install_profile.json")
        .context("В архиве Forge отсутствует install_profile.json")?;
    Ok(())
}
fn ensure_forge_installer(
    minecraft_dir: &Path,
    forge_maven_version: &str,
    app: &AppHandle,
) -> Result<PathBuf> {
    let installer_dir = minecraft_dir.join("versions").join(".installers");
    fs::create_dir_all(&installer_dir).context("Не удалось создать папку для установщика Forge")?;
    let filename = format!("forge-{forge_maven_version}-installer.jar");
    let installer_path = installer_dir.join(&filename);
    if installer_path.is_file() && validate_forge_installer_archive(&installer_path).is_ok() {
        return Ok(installer_path);
    }

    let url = format!(
        "https://maven.minecraftforge.net/net/minecraftforge/forge/{forge_maven_version}/{filename}"
    );
    emit_progress(app, "forge", "Скачиваем установщик Forge…", 64, "running");
    let client = http_client()?;
    let app_forge = app.clone();
    let mut on_progress = |downloaded: u64, total: Option<u64>| {
        if let Some(file_percent) = download_progress_percent(downloaded, total) {
            let percent = map_download_percent(file_percent, 64, 70);
            emit_progress(
                &app_forge,
                "forge",
                &format!("Скачиваем установщик Forge… · {file_percent}%"),
                percent,
                "running",
            );
        }
    };
    let (temp, _) = stream_download_to_temp(
        client,
        &url,
        MAX_DOWNLOAD_BYTES,
        "Forge installer",
        &installer_path,
        Some(&mut on_progress),
    )?;
    if let Err(error) = validate_forge_installer_archive(&temp)
        .context("Forge Maven вернул архив без обязательного install_profile.json")
    {
        let _ = fs::remove_file(&temp);
        return Err(error);
    }
    commit_temp_file(&temp, &installer_path)
        .context("Не удалось безопасно сохранить установщик Forge")?;
    Ok(installer_path)
}

fn run_forge_installer(
    java_exe: &Path,
    installer_path: &Path,
    minecraft_dir: &Path,
    app_root: &Path,
    forge_maven_version: &str,
) -> Result<()> {
    // Forge 1.20.1 client installer checks for one of the standard launcher profile files.
    // Create the regular file if absent and fail before spawning Java if the target is invalid.
    let launcher_profiles = ensure_launcher_profiles(minecraft_dir)?;
    if !launcher_profiles.is_file() {
        bail!(
            "Перед запуском Forge отсутствует {}.",
            launcher_profiles.display()
        );
    }

    let logs_dir = app_root.join("logs");
    fs::create_dir_all(&logs_dir).context("Не удалось создать папку журналов")?;
    let launcher_log_path = logs_dir.join("forge-installer.log");
    let mut forge_install = Command::new(java_exe);
    forge_install
        .arg("-jar")
        .arg(installer_path)
        .arg("--debug")
        .arg("--installClient")
        .arg(minecraft_dir)
        .current_dir(minecraft_dir);
    let output = hide_console(&mut forge_install)
        .output()
        .with_context(|| {
            format!(
                "Не удалось запустить Forge installer через {}",
                java_exe.display()
            )
        })?;

    let stdout = String::from_utf8_lossy(&output.stdout);
    let stderr = String::from_utf8_lossy(&output.stderr);
    let mut persisted_log = format!(
        "A-Project Launcher — Forge installer diagnostics\nForge: {forge_maven_version}\nJava: {}\nInstaller: {}\nWorking directory: {}\nExit status: {}\n\n--- stdout ---\n{}\n\n--- stderr ---\n{}\n",
        java_exe.display(), installer_path.display(), minecraft_dir.display(), output.status,
        tail_lines(&stdout, 100, 16_000), tail_lines(&stderr, 100, 16_000),
    );

    let installer_filename = installer_path
        .file_name()
        .and_then(|name| name.to_str())
        .unwrap_or("forge-installer.jar");
    let sidecar_candidates = [
        installer_path.with_file_name(format!("{installer_filename}.log")),
        minecraft_dir.join("installer.log"),
        installer_path
            .parent()
            .unwrap_or(minecraft_dir)
            .join("installer.log"),
    ];
    let mut copied_sidecar = false;
    for candidate in sidecar_candidates {
        if candidate.is_file() {
            if let Ok(contents) = fs::read_to_string(&candidate) {
                persisted_log.push_str(&format!(
                    "\n--- Forge installer log: {} ---\n{}\n",
                    candidate.display(),
                    tail_lines(&contents, 160, 24_000),
                ));
                let _ = fs::copy(&candidate, logs_dir.join("forge-installer-debug.log"));
                copied_sidecar = true;
                break;
            }
        }
    }
    fs::write(&launcher_log_path, &persisted_log).with_context(|| {
        format!(
            "Не удалось сохранить журнал Forge: {}",
            launcher_log_path.display()
        )
    })?;

    if !output.status.success() {
        let status = output
            .status
            .code()
            .map(|code| code.to_string())
            .unwrap_or_else(|| "неизвестен".to_string());
        let mut details = format!(
            "Версия Forge: {forge_maven_version}\nКод завершения: {status}\nJava: {}\nУстановщик: {}\n\nЖурнал лаунчера: {}\n",
            java_exe.display(), installer_path.display(), launcher_log_path.display(),
        );
        if copied_sidecar {
            details.push_str(&format!(
                "Журнал Forge: {}\n",
                logs_dir.join("forge-installer-debug.log").display()
            ));
        } else {
            details.push_str("Отдельный журнал Forge рядом с установщиком не найден.\n");
        }
        details.push_str("\n");
        details.push_str(&persisted_log);
        bail!("Не удалось установить Forge (код завершения {status}). Откройте подробности или отправьте файл журнала.\n\n[DETAILS]\n{details}");
    }
    Ok(())
}

#[derive(Clone)]
struct PendingManagedDownload {
    path: String,
    url: String,
    expected: String,
    relative: PathBuf,
    destination: PathBuf,
    current_hash: Option<String>,
    path_key: String,
}

fn on_disk_managed_hash(destination: &Path) -> Result<Option<String>> {
    if !destination.is_file() {
        Ok(None)
    } else {
        Ok(Some(sha256_file(destination)?))
    }
}

fn needs_managed_redownload(current_hash: Option<&str>, expected_sha256: &str) -> bool {
    current_hash != Some(expected_sha256)
}

fn sync_manifest_files(
    files: &[ManagedFile],
    instance: &InstancePaths,
    app: &AppHandle,
) -> Result<()> {
    let mut unique = HashSet::new();
    let mut new_state = Vec::with_capacity(files.len());
    for file in files {
        validate_managed_path(&file.path)?;
        validate_https_url(&file.url, "URL файла сборки")?;
        validate_sha256(&file.sha256)?;
        if !unique.insert(file.path.to_ascii_lowercase()) {
            bail!("В манифесте повторяется файл {}", file.path);
        }
        new_state.push(ManagedFileEntry {
            path: file.path.clone(),
            sha256: file.sha256.to_ascii_lowercase(),
        });
    }

    // A damaged local state file must not make recovery impossible. Quarantine it
    // and continue with an empty state: unknown existing files are treated as
    // unmanaged and backed up before replacement; obsolete files are not deleted.
    let (old_state, quarantined_state) = load_managed_files_state(&instance.managed_files)?;
    if let Some(quarantined_path) = quarantined_state {
        emit_progress(
            app,
            "recovery",
            &format!(
                "Файл состояния повреждён. Исходная копия сохранена: {}. Продолжаем безопасную синхронизацию.",
                quarantined_path.display()
            ),
            80,
            "running",
        );
    }
    let old_map: BTreeMap<String, String> = old_state
        .files
        .into_iter()
        .map(|entry| {
            (
                entry.path.to_ascii_lowercase(),
                entry.sha256.to_ascii_lowercase(),
            )
        })
        .collect();

    let mut pending = Vec::new();
    for file in files {
        let relative = validate_managed_path(&file.path)?;
        let destination = instance.game.join(&relative);
        let expected = file.sha256.to_ascii_lowercase();
        let path_key = file.path.to_ascii_lowercase();
        let current_hash = on_disk_managed_hash(&destination)?;
        if !needs_managed_redownload(current_hash.as_deref(), &expected) {
            continue;
        }
        pending.push(PendingManagedDownload {
            path: file.path.clone(),
            url: file.url.clone(),
            expected,
            relative,
            destination,
            current_hash,
            path_key,
        });
    }

    if !pending.is_empty() {
        emit_progress(
            app,
            "sync",
            &format!("Скачиваем {} файлов сборки…", pending.len()),
            81,
            "running",
        );
        for job in &pending {
            if job.destination.is_file() {
                let tracked_hash = old_map.get(&job.path_key);
                let was_locally_modified = tracked_hash
                    .is_some_and(|old| job.current_hash.as_deref() != Some(old.as_str()));
                let was_unmanaged = tracked_hash.is_none();
                if was_locally_modified || was_unmanaged {
                    backup_local_file(&instance.base, &job.destination, &job.relative)?;
                }
            }
        }
        download_managed_files_parallel(app, &pending)?;
    }

    // Remove files that were managed by the previous manifest but are no longer
    // listed. Do not delete a local edit: compare it with the old managed hash.
    let new_paths: HashSet<String> = new_state
        .iter()
        .map(|entry| entry.path.to_ascii_lowercase())
        .collect();
    for old in old_map.iter() {
        if new_paths.contains(old.0) {
            continue;
        }
        let relative = match validate_managed_path(old.0) {
            Ok(path) => path,
            Err(_) => continue,
        };
        let path = instance.game.join(relative);
        if path.is_file() && sha256_file(&path).ok().as_deref() == Some(old.1.as_str()) {
            fs::remove_file(&path).with_context(|| {
                format!("Не удалось удалить устаревший файл {}", path.display())
            })?;
        }
    }

    write_json_atomic(
        &instance.managed_files,
        &ManagedFilesState { files: new_state },
    )?;
    emit_progress(app, "sync", "Сборка синхронизирована.", 94, "running");
    Ok(())
}

fn download_managed_files_parallel(
    app: &AppHandle,
    pending: &[PendingManagedDownload],
) -> Result<()> {
    if pending.is_empty() {
        return Ok(());
    }

    let total = pending.len();
    let queue = Arc::new(Mutex::new(pending.iter().cloned().collect::<VecDeque<_>>()));
    let completed = Arc::new(AtomicUsize::new(0));
    let first_error = Arc::new(Mutex::new(None::<anyhow::Error>));
    let workers = SYNC_DOWNLOAD_WORKERS.min(total);

    thread::scope(|scope| {
        for _ in 0..workers {
            let queue = Arc::clone(&queue);
            let completed = Arc::clone(&completed);
            let first_error = Arc::clone(&first_error);
            let app = app.clone();
            scope.spawn(move || {
                let Ok(client) = http_client() else {
                    let mut slot = first_error.lock().expect("download error mutex");
                    if slot.is_none() {
                        *slot = Some(anyhow!("Не удалось создать HTTP-клиент"));
                    }
                    return;
                };
                loop {
                    if first_error.lock().expect("download error mutex").is_some() {
                        break;
                    }
                    let job = {
                        let mut guard = queue.lock().expect("download queue mutex");
                        guard.pop_front()
                    };
                    let Some(job) = job else { break };
                    let download = (|| -> Result<()> {
                        let app_job = app.clone();
                        let job_path = job.path.clone();
                        let done_before = completed.load(Ordering::SeqCst);
                        let mut on_progress = move |downloaded: u64, content_length: Option<u64>| {
                            if let Some(file_percent) =
                                download_progress_percent(downloaded, content_length)
                            {
                                let base = 81
                                    + (((done_before as u16) * 12) / total.max(1) as u16).min(12)
                                        as u8;
                                let next = 81
                                    + ((((done_before + 1) as u16) * 12) / total.max(1) as u16)
                                        .min(12) as u8;
                                let percent = map_download_percent(
                                    file_percent,
                                    base.min(93),
                                    next.max(base).min(93),
                                );
                                emit_progress(
                                    &app_job,
                                    "sync",
                                    &format!(
                                        "Обновляем файлы сборки ({}/{total}) · {file_percent}% — {job_path}",
                                        done_before + 1
                                    ),
                                    percent,
                                    "running",
                                );
                            }
                        };
                        let (temp, actual_hash) = stream_download_to_temp(
                            client,
                            &job.url,
                            MAX_DOWNLOAD_BYTES,
                            &job.path,
                            &job.destination,
                            Some(&mut on_progress),
                        )?;
                        if actual_hash != job.expected {
                            let _ = fs::remove_file(&temp);
                            bail!(
                                "SHA-256 не совпадает для {}. Ожидался {}, получен {}",
                                job.path,
                                job.expected,
                                actual_hash
                            );
                        }
                        commit_temp_file(&temp, &job.destination)
                            .with_context(|| format!("Не удалось сохранить {}", job.path))?;
                        Ok(())
                    })();
                    match download {
                        Ok(()) => {
                            let done = completed.fetch_add(1, Ordering::SeqCst) + 1;
                            let percent =
                                81 + (((done as u16) * 12) / total.max(1) as u16).min(12) as u8;
                            emit_progress(
                                &app,
                                "sync",
                                &format!("Обновляем файлы сборки ({done}/{total}) · {percent}%"),
                                percent,
                                "running",
                            );
                        }
                        Err(error) => {
                            let mut slot = first_error.lock().expect("download error mutex");
                            if slot.is_none() {
                                *slot = Some(error);
                            }
                            break;
                        }
                    }
                }
            });
        }
    });

    if let Some(error) = first_error.lock().expect("download error mutex").take() {
        return Err(error);
    }
    Ok(())
}

fn backup_local_file(instance_root: &Path, source: &Path, relative: &Path) -> Result<()> {
    let stamp = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_nanos();
    let backup_root = instance_root
        .join("backups")
        .join(format!("local-changes-{stamp}"));
    let backup = backup_root.join(relative);
    if let Some(parent) = backup.parent() {
        fs::create_dir_all(parent)?;
    }
    fs::copy(source, &backup)
        .with_context(|| format!("Не удалось сохранить локальную копию {}", source.display()))?;
    Ok(())
}

fn monitor_game_process(mut child: Child, app: AppHandle, busy: Arc<AtomicBool>) {
    thread::spawn(move || {
        let result = child.wait();
        match result {
            Ok(status) if status.success() => emit_progress(&app, "game-exited", "Minecraft был закрыт.", 100, "info"),
            Ok(status) => emit_progress(&app, "game-exited", &format!("Minecraft завершился с кодом {status}. Подробности можно посмотреть в логах игры."), 100, "error"),
            Err(error) => emit_progress(&app, "game-exited", &format!("Не удалось отследить завершение Minecraft: {error}"), 100, "error"),
        }
        busy.store(false, Ordering::SeqCst);
        crate::discord_presence::set_idle();
        show_main_window(&app);
    });
}

fn hide_main_window(app: &AppHandle) {
    if let Some(window) = app.get_webview_window("main") {
        let _ = window.hide();
    }
}

pub fn show_main_window(app: &AppHandle) {
    if let Some(window) = app.get_webview_window("main") {
        let _ = window.show();
        let _ = window.unminimize();
        let _ = window.set_focus();
    }
}

pub fn report_error(app: &AppHandle, message: &str) {
    let (summary, details) = message
        .split_once("\n\n[DETAILS]\n")
        .map(|(summary, details)| (summary, details))
        .unwrap_or_else(|| {
            (
                message.lines().next().unwrap_or("Неизвестная ошибка"),
                message,
            )
        });
    let _ = app.emit("launcher-error-details", details.to_string());
    emit_progress(app, "error", summary, 0, "error");
}

fn reset_progress_high_water() {
    PROGRESS_HIGH_WATER.store(0, Ordering::SeqCst);
}

fn clamp_progress_percent(percent: u8, status: &str) -> u8 {
    let percent = percent.min(100);
    if status == "running" || status == "success" {
        loop {
            let previous = PROGRESS_HIGH_WATER.load(Ordering::SeqCst);
            let next = percent.max(previous);
            if PROGRESS_HIGH_WATER
                .compare_exchange(previous, next, Ordering::SeqCst, Ordering::SeqCst)
                .is_ok()
            {
                return next;
            }
        }
    }
    if status == "error" || status == "info" {
        reset_progress_high_water();
    }
    percent
}

fn emit_progress(app: &AppHandle, stage: &str, message: &str, percent: u8, status: &str) {
    let percent = if stage == "game-exited" {
        reset_progress_high_water();
        percent.min(100)
    } else {
        clamp_progress_percent(percent, status)
    };
    let payload = ProgressPayload {
        stage: stage.to_string(),
        message: message.to_string(),
        percent,
        status: status.to_string(),
    };
    let _ = app.emit("launcher-progress", payload);
}

fn app_paths() -> Result<AppPaths> {
    let local_app_data = std::env::var_os("LOCALAPPDATA")
        .map(PathBuf::from)
        .or_else(|| {
            std::env::var_os("USERPROFILE")
                .map(PathBuf::from)
                .map(|p| p.join("AppData").join("Local"))
        })
        .unwrap_or(std::env::current_dir().context("Не удалось определить текущую папку")?);
    let root = local_app_data.join(APP_NAME);
    Ok(AppPaths {
        config: root.join("config.json"),
        java_root: root.clone(),
        cache: root.join("cache"),
        instances: root.join("instances"),
        shared_minecraft: root.join("shared").join("minecraft"),
        root,
    })
}

fn load_or_create_config(path: &Path) -> Result<LauncherConfig> {
    if path.exists() {
        let content = fs::read_to_string(path)
            .with_context(|| format!("Не удалось прочитать {}", path.display()))?;
        let raw_config: serde_json::Value = serde_json::from_str(&content)
            .with_context(|| format!("Некорректный JSON в {}", path.display()))?;
        let has_legacy_urls = ["catalog_url", "updater_endpoint", "mod_manifest_url"]
            .iter()
            .any(|key| raw_config.get(*key).is_some());
        let mut config: LauncherConfig = serde_json::from_value(raw_config)
            .with_context(|| format!("Некорректный JSON в {}", path.display()))?;
        let sanitized = sanitize_launcher_config(&mut config);
        if has_legacy_urls || sanitized {
            write_json_atomic(path, &config)?;
        }
        return Ok(config);
    }
    let config = LauncherConfig::default();
    write_json_atomic(path, &config)?;
    Ok(config)
}

fn sanitize_launcher_config(config: &mut LauncherConfig) -> bool {
    let defaults = LauncherConfig::default();
    let mut changed = false;

    if !(2048..=12288).contains(&config.memory_mb) || config.memory_mb % 1024 != 0 {
        config.memory_mb = defaults.memory_mb;
        changed = true;
    }
    if !(800..=7680).contains(&config.resolution_width) {
        config.resolution_width = defaults.resolution_width;
        changed = true;
    }
    if !(600..=4320).contains(&config.resolution_height) {
        config.resolution_height = defaults.resolution_height;
        changed = true;
    }
    if config.selected_build_id.trim().is_empty()
        || validate_build_id(&config.selected_build_id).is_err()
    {
        config.selected_build_id = defaults.selected_build_id;
        changed = true;
    }
    if config.forge_version.trim().is_empty() {
        config.forge_version = defaults.forge_version;
        changed = true;
    }
    changed
}

fn ensure_java(java_root: &Path, major: u8, app: &AppHandle) -> Result<PathBuf> {
    if let Some(java) = find_java_exe(java_root) {
        if verify_java_runtime(&java, major).is_ok() {
            emit_progress(
                app,
                "java",
                &format!("Найдена и проверена Java {major}"),
                12,
                "running",
            );
            return Ok(java);
        }
        emit_progress(
            app,
            "recovery",
            &format!("Обнаружена повреждённая Java {major}. Подготавливаем чистую установку…"),
            5,
            "running",
        );
    }

    emit_progress(
        app,
        "java",
        &format!("Скачиваем Temurin JRE {major} для Windows x64…"),
        6,
        "running",
    );
    let url = ADOPTIUM_JRE_URL_TEMPLATE.replace("{major}", &major.to_string());
    let client = http_client()?;
    let parent = java_root
        .parent()
        .ok_or_else(|| anyhow!("У папки Java отсутствует родительский каталог"))?;
    fs::create_dir_all(parent)?;
    let stamp = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_nanos();
    let archive_path = parent.join(format!(".runtime-java{major}.download-{stamp}.zip"));
    let staging = parent.join(format!(".runtime-java{major}.staging-{stamp}"));
    let backup = parent.join(format!(".runtime-java{major}.backup-{stamp}"));

    let app_java = app.clone();
    let major_label = major;
    let mut on_progress = move |downloaded: u64, total: Option<u64>| {
        if let Some(file_percent) = download_progress_percent(downloaded, total) {
            let percent = map_download_percent(file_percent, 6, 10);
            emit_progress(
                &app_java,
                "java",
                &format!("Скачиваем Temurin JRE {major_label}… · {file_percent}%"),
                percent,
                "running",
            );
        }
    };
    let (temp_archive, _) = stream_download_to_temp(
        client,
        &url,
        MAX_DOWNLOAD_BYTES,
        "архив Java",
        &archive_path,
        Some(&mut on_progress),
    )?;
    if let Err(error) = commit_temp_file(&temp_archive, &archive_path) {
        let _ = fs::remove_file(&temp_archive);
        return Err(error).context("Не удалось сохранить архив Java");
    }

    let install_result = (|| -> Result<PathBuf> {
        fs::create_dir(&staging)?;
        emit_progress(
            app,
            "java",
            &format!("Распаковываем Java {major} во временную папку…"),
            10,
            "running",
        );
        extract_java_archive(&archive_path, &staging)?;
        let staged_java = find_java_exe(&staging)
            .ok_or_else(|| anyhow!("В архиве Temurin не найден java.exe"))?;
        verify_java_runtime(&staged_java, major)
            .context("Распакованная Java не прошла проверку версии и запуска")?;

        let had_previous = java_root.exists();
        if had_previous {
            fs::rename(java_root, &backup).with_context(|| {
                format!("Не удалось сохранить прежнюю Java в {}", backup.display())
            })?;
        }
        if let Err(error) = fs::rename(&staging, java_root) {
            if had_previous {
                let _ = fs::rename(&backup, java_root);
            }
            return Err(error).context("Не удалось активировать новую установку Java");
        }

        let active_java = find_java_exe(java_root)
            .ok_or_else(|| anyhow!("После активации Java не найден java.exe"))?;
        if let Err(error) = verify_java_runtime(&active_java, major) {
            let failed = parent.join(format!(".runtime-java{major}.failed-{stamp}"));
            let _ = fs::rename(java_root, &failed);
            if had_previous {
                let _ = fs::rename(&backup, java_root);
            }
            return Err(error).context("Активированная Java не прошла повторную проверку");
        }
        if had_previous {
            let _ = fs::remove_dir_all(&backup);
        }
        Ok(active_java)
    })();

    let _ = fs::remove_file(&archive_path);
    if staging.exists() {
        let _ = fs::remove_dir_all(&staging);
    }
    install_result
}

fn extract_java_archive(archive_path: &Path, destination: &Path) -> Result<()> {
    const MAX_ENTRIES: usize = 100_000;
    const MAX_UNPACKED_BYTES: u64 = 2 * 1024 * 1024 * 1024;

    let archive_file = File::open(archive_path)
        .with_context(|| format!("Не удалось открыть архив Java {}", archive_path.display()))?;
    let mut archive =
        ZipArchive::new(archive_file).context("Скачанный файл Java не является ZIP-архивом")?;
    if archive.len() > MAX_ENTRIES {
        bail!("Архив Java содержит слишком много элементов.");
    }

    let mut unpacked_bytes = 0_u64;
    for index in 0..archive.len() {
        let mut entry = archive.by_index(index)?;
        let Some(relative_path) = entry.enclosed_name() else {
            bail!("Архив Java содержит небезопасный путь.");
        };
        if entry
            .unix_mode()
            .is_some_and(|mode| (mode & 0o170000) == 0o120000)
        {
            bail!("Архив Java содержит символическую ссылку; распаковка отменена.");
        }
        if entry.is_dir() {
            fs::create_dir_all(destination.join(relative_path))?;
            continue;
        }
        unpacked_bytes = unpacked_bytes
            .checked_add(entry.size())
            .ok_or_else(|| anyhow!("Размер распакованного архива Java переполнен"))?;
        if unpacked_bytes > MAX_UNPACKED_BYTES {
            bail!("Распакованный архив Java превышает лимит 2 ГБ.");
        }
        let output_path = destination.join(relative_path);
        if let Some(parent) = output_path.parent() {
            fs::create_dir_all(parent)?;
        }
        let mut output = OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&output_path)?;
        io::copy(&mut entry, &mut output)?;
        output.sync_all()?;
    }
    Ok(())
}

fn parse_java_major(output: &str) -> Option<u8> {
    for line in output.lines() {
        let line = line.trim();
        if !line.to_ascii_lowercase().contains("version") && !line.starts_with("openjdk") {
            continue;
        }
        let version = line.split('"').nth(1).or_else(|| {
            line.split_whitespace()
                .find(|part| part.chars().next().is_some_and(|c| c.is_ascii_digit()))
        })?;
        let mut parts = version.split('.');
        let first = parts.next()?.parse::<u8>().ok()?;
        if first == 1 {
            return parts.next()?.parse::<u8>().ok();
        }
        return Some(first);
    }
    None
}

fn verify_java_runtime(java_exe: &Path, expected_major: u8) -> Result<()> {
    if !java_exe.is_file() {
        bail!("Исполняемый файл Java не найден: {}", java_exe.display());
    }
    let mut java_version = Command::new(java_exe);
    java_version.arg("-version");
    let output = hide_console(&mut java_version)
        .output()
        .with_context(|| format!("Не удалось выполнить {}", java_exe.display()))?;
    if !output.status.success() {
        bail!(
            "Команда Java -version завершилась с ошибкой: {}",
            output.status
        );
    }
    let combined = format!(
        "{}\n{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
    let actual_major = parse_java_major(&combined)
        .ok_or_else(|| anyhow!("Не удалось определить версию Java из вывода -version"))?;
    if actual_major != expected_major {
        bail!("Ожидалась Java {expected_major}, но обнаружена Java {actual_major}.");
    }
    Ok(())
}

fn find_java_exe(root: &Path) -> Option<PathBuf> {
    WalkDir::new(root)
        .follow_links(false)
        .max_depth(8)
        .into_iter()
        .filter_map(std::result::Result::ok)
        .find(|entry| {
            entry.file_type().is_file()
                && entry
                    .file_name()
                    .to_string_lossy()
                    .eq_ignore_ascii_case("java.exe")
                && entry.path().parent().is_some_and(|parent| {
                    parent
                        .file_name()
                        .is_some_and(|name| name.to_string_lossy().eq_ignore_ascii_case("bin"))
                })
        })
        .map(|entry| entry.into_path())
}

fn encode_hex(bytes: &[u8]) -> String {
    const HEX: &[u8; 16] = b"0123456789abcdef";
    let mut encoded = String::with_capacity(bytes.len() * 2);
    for &byte in bytes {
        encoded.push(HEX[(byte >> 4) as usize] as char);
        encoded.push(HEX[(byte & 0x0f) as usize] as char);
    }
    encoded
}

fn sha256_file(path: &Path) -> Result<String> {
    let file = File::open(path)?;
    let mut reader = BufReader::with_capacity(SHA256_READ_BUFFER, file);
    let mut hasher = Sha256::new();
    let mut buffer = vec![0_u8; SHA256_READ_BUFFER];
    loop {
        let count = reader.read(&mut buffer)?;
        if count == 0 {
            break;
        }
        hasher.update(&buffer[..count]);
    }
    let digest = hasher.finalize();
    Ok(encode_hex(&digest[..]))
}

fn http_client() -> Result<&'static Client> {
    static CLIENT: OnceLock<Client> = OnceLock::new();
    if let Some(client) = CLIENT.get() {
        return Ok(client);
    }
    let built = Client::builder()
        .user_agent(concat!("A-Project-Launcher/", env!("CARGO_PKG_VERSION")))
        .connect_timeout(Duration::from_secs(20))
        .timeout(Duration::from_secs(600))
        .pool_idle_timeout(Duration::from_secs(90))
        .pool_max_idle_per_host(8)
        .tcp_nodelay(true)
        .redirect(reqwest::redirect::Policy::custom(|attempt| {
            if attempt.previous().len() >= 5 {
                return attempt.error(anyhow!("Слишком много HTTP-редиректов"));
            }
            if attempt.url().scheme() != "https" {
                return attempt.error(anyhow!("Редирект на не-HTTPS запрещён"));
            }
            attempt.follow()
        }))
        .build()
        .map_err(|error| anyhow!("Не удалось создать HTTP-клиент: {error}"))?;
    Ok(CLIENT.get_or_init(|| built))
}

fn same_file_bytes(left: &Path, right: &Path) -> Result<bool> {
    let left_meta = fs::metadata(left)?;
    let right_meta = fs::metadata(right)?;
    if left_meta.len() != right_meta.len() {
        return Ok(false);
    }
    Ok(sha256_file(left)? == sha256_file(right)?)
}

fn download_bytes_limited(
    client: &Client,
    url: &str,
    max_bytes: usize,
    label: &str,
) -> Result<Vec<u8>> {
    let response = client
        .get(url)
        .send()
        .with_context(|| format!("Не удалось скачать {label}: {url}"))?
        .error_for_status()
        .with_context(|| format!("Сервер вернул HTTP-ошибку при скачивании {label}"))?;
    if response.url().scheme() != "https" {
        bail!("Ссылка {label} перенаправила на небезопасный HTTP-адрес. Разрешён только HTTPS.");
    }
    if response
        .content_length()
        .is_some_and(|size| size > max_bytes as u64)
    {
        bail!(
            "Размер {label} превышает допустимый лимит {} МБ.",
            max_bytes / (1024 * 1024)
        );
    }
    let mut bytes = match response.content_length() {
        Some(size) if size <= max_bytes as u64 => Vec::with_capacity(size as usize),
        _ => Vec::new(),
    };
    response
        .take(max_bytes as u64 + 1)
        .read_to_end(&mut bytes)
        .with_context(|| format!("Не удалось прочитать {label}"))?;
    if bytes.len() > max_bytes {
        bail!(
            "Размер {label} превышает допустимый лимит {} МБ.",
            max_bytes / (1024 * 1024)
        );
    }
    Ok(bytes)
}

fn download_progress_percent(downloaded: u64, content_length: Option<u64>) -> Option<u8> {
    let total = content_length.filter(|size| *size > 0)?;
    Some(((downloaded.saturating_mul(100)) / total).min(100) as u8)
}

fn map_download_percent(file_percent: u8, stage_start: u8, stage_end: u8) -> u8 {
    let span = stage_end.saturating_sub(stage_start) as u16;
    (stage_start as u16 + (span * file_percent as u16) / 100).min(u8::MAX as u16) as u8
}

fn stream_download_to_temp(
    client: &Client,
    url: &str,
    max_bytes: usize,
    label: &str,
    destination: &Path,
    mut on_progress: Option<&mut dyn FnMut(u64, Option<u64>)>,
) -> Result<(PathBuf, String)> {
    let response = client
        .get(url)
        .send()
        .with_context(|| format!("Не удалось скачать {label}: {url}"))?
        .error_for_status()
        .with_context(|| format!("Сервер вернул HTTP-ошибку при скачивании {label}"))?;
    if response.url().scheme() != "https" {
        bail!("Ссылка {label} перенаправила на небезопасный HTTP-адрес. Разрешён только HTTPS.");
    }
    let content_length = response.content_length();
    if content_length.is_some_and(|size| size > max_bytes as u64) {
        bail!(
            "Размер {label} превышает допустимый лимит {} МБ.",
            max_bytes / (1024 * 1024)
        );
    }

    if let Some(parent) = destination.parent() {
        fs::create_dir_all(parent)?;
    }
    let stamp = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_nanos();
    let filename = destination
        .file_name()
        .and_then(|name| name.to_str())
        .unwrap_or("file");
    let temp = destination.with_file_name(format!(".{filename}.{stamp}.download"));

    let write_result = (|| -> Result<String> {
        let mut temporary = OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&temp)
            .with_context(|| format!("Не удалось создать временный файл {}", temp.display()))?;
        let mut hasher = Sha256::new();
        let mut total = 0_usize;
        let mut buffer = vec![0_u8; SHA256_READ_BUFFER];
        let mut body = response;
        let mut last_emit = Instant::now()
            .checked_sub(Duration::from_secs(1))
            .unwrap_or_else(Instant::now);
        loop {
            let count = body
                .read(&mut buffer)
                .with_context(|| format!("Не удалось прочитать {label}"))?;
            if count == 0 {
                break;
            }
            total = total
                .checked_add(count)
                .ok_or_else(|| anyhow!("Размер {label} переполнен"))?;
            if total > max_bytes {
                bail!(
                    "Размер {label} превышает допустимый лимит {} МБ.",
                    max_bytes / (1024 * 1024)
                );
            }
            hasher.update(&buffer[..count]);
            temporary
                .write_all(&buffer[..count])
                .with_context(|| format!("Не удалось записать {label}"))?;
            if let Some(callback) = on_progress.as_mut() {
                let force = content_length.is_some_and(|size| total as u64 >= size);
                if force || last_emit.elapsed() >= Duration::from_millis(200) {
                    callback(total as u64, content_length);
                    last_emit = Instant::now();
                }
            }
        }
        if let Some(callback) = on_progress.as_mut() {
            callback(total as u64, content_length.or(Some(total as u64)));
        }
        temporary.sync_all()?;
        Ok(encode_hex(&hasher.finalize()[..]))
    })();

    match write_result {
        Ok(hash) => Ok((temp, hash)),
        Err(error) => {
            let _ = fs::remove_file(&temp);
            Err(error)
        }
    }
}

fn commit_temp_file(temp: &Path, path: &Path) -> Result<()> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }
    let stamp = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_nanos();
    let filename = path
        .file_name()
        .and_then(|name| name.to_str())
        .unwrap_or("file");

    if path.exists() {
        let backup = path.with_file_name(format!(".{filename}.{stamp}.bak"));
        fs::rename(path, &backup).with_context(|| {
            let _ = fs::remove_file(temp);
            format!(
                "Не удалось временно сохранить старый файл {}",
                path.display()
            )
        })?;
        match fs::rename(temp, path) {
            Ok(()) => {
                let _ = fs::remove_file(backup);
                Ok(())
            }
            Err(error) => {
                let restore = fs::rename(&backup, path);
                let _ = fs::remove_file(temp);
                match restore {
                    Ok(()) => Err(error).with_context(|| {
                        format!("Не удалось заменить файл {}", path.display())
                    }),
                    Err(restore_error) => Err(error).with_context(|| {
                        format!(
                            "Не удалось заменить файл {} и восстановить резервную копию: {restore_error}",
                            path.display()
                        )
                    }),
                }
            }
        }
    } else {
        fs::rename(temp, path).with_context(|| {
            let _ = fs::remove_file(temp);
            format!("Не удалось сохранить файл {}", path.display())
        })
    }
}

fn cache_busted_metadata_url(raw_url: &str) -> Result<Url> {
    let mut url = Url::parse(raw_url).context("Некорректный URL каталога или манифеста")?;
    let refresh_token = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_nanos()
        .to_string();
    url.query_pairs_mut()
        .append_pair("_a_project_refresh", &refresh_token);
    Ok(url)
}

fn detached_signature_url(raw_url: &str) -> Result<Url> {
    let mut url = Url::parse(raw_url).context("Некорректный URL подписываемого JSON")?;
    let signature_path = format!("{}.sig", url.path());
    url.set_path(&signature_path);
    Ok(url)
}

fn decode_hex<const N: usize>(value: &str, label: &str) -> Result<[u8; N]> {
    let value = value.trim();
    if value.len() != N * 2 || !value.bytes().all(|byte| byte.is_ascii_hexdigit()) {
        bail!(
            "{label}: ожидалось ровно {} шестнадцатеричных символов.",
            N * 2
        );
    }

    let mut decoded = [0_u8; N];
    for (index, slot) in decoded.iter_mut().enumerate() {
        let offset = index * 2;
        *slot = u8::from_str_radix(&value[offset..offset + 2], 16)
            .with_context(|| format!("{label}: некорректная hex-последовательность"))?;
    }
    Ok(decoded)
}

fn verify_ed25519_payload(
    public_key_hex: &str,
    payload: &[u8],
    signature_hex: &str,
    label: &str,
) -> Result<()> {
    if public_key_hex.trim().is_empty() {
        bail!(
            "В этой сборке не встроен публичный ключ Distribution. Добавьте GitHub repository variable APROJECT_DISTRIBUTION_PUBLIC_KEY и пересоберите лаунчер."
        );
    }

    let public_key_bytes = decode_hex::<32>(public_key_hex, "Публичный Ed25519-ключ")?;
    let public_key = VerifyingKey::from_bytes(&public_key_bytes)
        .context("Встроенный публичный Ed25519-ключ некорректен")?;
    let signature_bytes = decode_hex::<64>(signature_hex, &format!("Подпись {label}"))?;
    let signature = Signature::from_bytes(&signature_bytes);

    public_key.verify(payload, &signature).map_err(|_| {
        anyhow!(
            "Криптографическая подпись {label} недействительна. Файл JSON мог быть изменён, повреждён или подписан другим ключом. Синхронизация отменена."
        )
    })
}

fn parse_verified_json_with_key<T: DeserializeOwned>(
    raw_json: &str,
    signature_hex: &str,
    public_key_hex: &str,
    label: &str,
) -> Result<T> {
    verify_ed25519_payload(public_key_hex, raw_json.as_bytes(), signature_hex, label)?;
    serde_json::from_str(raw_json)
        .with_context(|| format!("Подписанный файл {label} содержит некорректный JSON"))
}

fn parse_verified_json<T: DeserializeOwned>(
    raw_json: &str,
    signature_hex: &str,
    label: &str,
) -> Result<T> {
    parse_verified_json_with_key(raw_json, signature_hex, DISTRIBUTION_PUBLIC_KEY_HEX, label)
}

fn fetch_signed_json<T: DeserializeOwned>(
    client: &Client,
    url: &str,
    label: &str,
) -> Result<(T, String, String)> {
    validate_https_url(url, label)?;

    // Signatures are detached sidecars. Fetch JSON and .sig in parallel.
    let json_url = cache_busted_metadata_url(url)?;
    let signature_base_url = detached_signature_url(url)?;
    let signature_url = cache_busted_metadata_url(signature_base_url.as_str())?;
    let json_url_owned = json_url.as_str().to_string();
    let signature_url_owned = signature_url.as_str().to_string();
    let label_owned = label.to_string();
    let sig_label = format!("подпись {label}");

    let (json_result, signature_result) = thread::scope(|scope| {
        let json_handle = scope.spawn(|| {
            download_bytes_limited(client, &json_url_owned, MAX_METADATA_BYTES, &label_owned)
        });
        let signature_handle = scope.spawn(|| {
            download_bytes_limited(client, &signature_url_owned, 4 * 1024, &sig_label)
        });
        (
            json_handle.join().unwrap_or_else(|_| Err(anyhow!("Поток загрузки JSON завершился аварийно"))),
            signature_handle
                .join()
                .unwrap_or_else(|_| Err(anyhow!("Поток загрузки подписи завершился аварийно"))),
        )
    });

    let json_bytes = json_result?;
    let signature_bytes = signature_result?;
    let raw_json = String::from_utf8(json_bytes)
        .with_context(|| format!("Подписанный файл {label} не является UTF-8 текстом"))?;
    let signature_hex = String::from_utf8(signature_bytes)
        .with_context(|| format!("Подпись {label} не является UTF-8 текстом"))?
        .trim()
        .to_string();

    let parsed = parse_verified_json::<T>(&raw_json, &signature_hex, label)?;
    Ok((parsed, raw_json, signature_hex))
}

fn read_json<T: DeserializeOwned>(path: &Path) -> Result<T> {
    let raw = fs::read(path).with_context(|| format!("Не удалось прочитать {}", path.display()))?;
    serde_json::from_slice(&raw).with_context(|| format!("Некорректный JSON в {}", path.display()))
}

pub(crate) fn write_json_atomic<T: Serialize>(path: &Path, value: &T) -> Result<()> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }
    let bytes = serde_json::to_vec_pretty(value)?;
    atomic_write(path, &bytes)
}

fn atomic_write(path: &Path, bytes: &[u8]) -> Result<()> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }
    let stamp = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_nanos();
    let filename = path
        .file_name()
        .and_then(|name| name.to_str())
        .unwrap_or("file");
    let temp = path.with_file_name(format!(".{filename}.{stamp}.tmp"));

    // Create a unique temporary file, flush its contents, and remove it on every
    // failed write/rename path so an interrupted operation cannot accumulate junk.
    let mut temporary = OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&temp)
        .with_context(|| format!("Не удалось создать временный файл {}", temp.display()))?;
    if let Err(error) = temporary
        .write_all(bytes)
        .and_then(|_| temporary.sync_all())
    {
        drop(temporary);
        let _ = fs::remove_file(&temp);
        return Err(error)
            .with_context(|| format!("Не удалось записать временный файл {}", temp.display()));
    }
    drop(temporary);

    if path.exists() {
        let backup = path.with_file_name(format!(".{filename}.{stamp}.bak"));
        fs::rename(path, &backup).with_context(|| {
            let _ = fs::remove_file(&temp);
            format!(
                "Не удалось временно сохранить старый файл {}",
                path.display()
            )
        })?;
        match fs::rename(&temp, path) {
            Ok(()) => {
                let _ = fs::remove_file(backup);
                Ok(())
            }
            Err(error) => {
                let restore = fs::rename(&backup, path);
                let _ = fs::remove_file(&temp);
                match restore {
                    Ok(()) => Err(error).with_context(|| {
                        format!("Не удалось атомарно заменить {}", path.display())
                    }),
                    Err(restore_error) => {
                        // Keep the .bak file: it may be the only remaining good copy.
                        bail!(
                            "Не удалось заменить {}: {}. Также не удалось вернуть исходный файл: {}. Резервная копия сохранена: {}",
                            path.display(),
                            error,
                            restore_error,
                            backup.display()
                        )
                    }
                }
            }
        }
    } else {
        if let Err(error) = fs::rename(&temp, path) {
            let _ = fs::remove_file(&temp);
            return Err(error).with_context(|| format!("Не удалось сохранить {}", path.display()));
        }
        Ok(())
    }
}

// Returns a valid managed-files state. If the JSON is malformed or has an
// incompatible shape, preserve the original bytes under a quarantine filename
// and return an empty state. I/O errors other than NotFound remain fatal.
fn load_managed_files_state(path: &Path) -> Result<(ManagedFilesState, Option<PathBuf>)> {
    let raw = match fs::read(path) {
        Ok(raw) => raw,
        Err(error) if error.kind() == io::ErrorKind::NotFound => {
            return Ok((ManagedFilesState::default(), None));
        }
        Err(error) => {
            return Err(error).with_context(|| format!("Не удалось прочитать {}", path.display()));
        }
    };

    match serde_json::from_slice::<ManagedFilesState>(&raw) {
        Ok(state) => Ok((state, None)),
        Err(_) => {
            let stamp = SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .unwrap_or_default()
                .as_nanos();
            let quarantine = path.with_file_name(format!("managed-files.corrupt-{stamp}.json"));
            fs::rename(path, &quarantine).with_context(|| {
                format!(
                    "Не удалось сохранить повреждённое состояние {}. Синхронизация остановлена, чтобы не потерять данные.",
                    path.display()
                )
            })?;
            Ok((ManagedFilesState::default(), Some(quarantine)))
        }
    }
}

trait EmptyStringFallback {
    fn if_empty(self, fallback: &str) -> String;
}

impl EmptyStringFallback for String {
    fn if_empty(self, fallback: &str) -> String {
        if self.trim().is_empty() {
            fallback.to_string()
        } else {
            self
        }
    }
}

fn tail_lines(input: &str, max_lines: usize, max_chars: usize) -> String {
    let lines: Vec<&str> = input.lines().collect();
    let start = lines.len().saturating_sub(max_lines);
    let joined = lines[start..].join("\n");
    if joined.len() > max_chars {
        let minimum_start = joined.len().saturating_sub(max_chars);
        let safe_start = joined
            .char_indices()
            .find(|(index, _)| *index >= minimum_start)
            .map(|(index, _)| index)
            .unwrap_or(0);
        format!("…\n{}", &joined[safe_start..])
    } else {
        joined
    }
}

#[cfg(test)]
mod tests {
    use super::{
        atomic_write, cache_busted_metadata_url, decode_hex, detached_signature_url,
        ensure_launcher_profiles, ensure_shared_minecraft_directory, forge_maven_version,
        load_managed_files_state, normalize_build_manifest, parse_verified_json_with_key,
        normalize_build_entry, normalize_catalog, valid_username, validate_build_id,
        validate_build_manifest, validate_https_url, validate_managed_path, validate_news_feed,
        validate_remote_catalog, verify_ed25519_payload, write_json_atomic, BuildCatalog,
        BuildEntry, BuildManifest, LauncherConfig, LoaderManifest, NewsFeedDocument, NewsFeedEntry,
        MAX_NEWS_TITLE_CHARS,
    };
    use ed25519_dalek::{Signer, SigningKey};
    use std::fs;
    use std::time::{SystemTime, UNIX_EPOCH};

    #[test]
    fn metadata_refresh_url_preserves_existing_query_and_adds_cache_buster() {
        let url = cache_busted_metadata_url(
            "https://raw.githubusercontent.com/user/repo/main/catalog/index.json?raw=1",
        )
        .unwrap();
        assert_eq!(url.scheme(), "https");
        assert_eq!(
            url.query_pairs().find(|(key, _)| key == "raw").unwrap().1,
            "1"
        );
        assert!(url
            .query_pairs()
            .any(|(key, value)| { key == "_a_project_refresh" && !value.is_empty() }));
    }

    #[test]
    fn signature_url_uses_json_sig_sidecar_and_preserves_query() {
        let url = detached_signature_url(
            "https://raw.githubusercontent.com/user/repo/main/manifests/main.json?raw=1",
        )
        .unwrap();
        assert_eq!(url.path(), "/user/repo/main/manifests/main.json.sig");
        assert_eq!(
            url.query_pairs().find(|(key, _)| key == "raw").unwrap().1,
            "1"
        );
    }

    #[test]
    fn signed_json_verifies_exact_bytes_and_rejects_tampering() {
        let signing_key = SigningKey::from_bytes(&[7_u8; 32]);
        let public_key_hex = super::encode_hex(&signing_key.verifying_key().to_bytes());
        let raw_json = r#"{"schema_version":1,"builds":[]}"#;
        let signature = signing_key.sign(raw_json.as_bytes());
        let signature_hex = super::encode_hex(&signature.to_bytes());

        verify_ed25519_payload(
            &public_key_hex,
            raw_json.as_bytes(),
            &signature_hex,
            "test catalog",
        )
        .unwrap();

        let parsed: serde_json::Value =
            parse_verified_json_with_key(raw_json, &signature_hex, &public_key_hex, "test catalog")
                .unwrap();
        assert_eq!(parsed["schema_version"], 1);

        let tampered = raw_json.replace("builds", "files");
        assert!(verify_ed25519_payload(
            &public_key_hex,
            tampered.as_bytes(),
            &signature_hex,
            "tampered catalog",
        )
        .is_err());
    }

    #[test]
    fn hex_decoder_requires_exact_length() {
        assert!(decode_hex::<32>(&"ab".repeat(32), "test key").is_ok());
        assert!(decode_hex::<32>(&"ab".repeat(31), "test key").is_err());
        assert!(decode_hex::<32>(&format!("{}zz", "ab".repeat(31)), "test key").is_err());
    }

    #[test]
    fn news_feed_rejects_duplicates_and_oversized_fields() {
        let ok = NewsFeedDocument {
            schema_version: 1,
            source: "test".to_string(),
            items: vec![NewsFeedEntry {
                id: "one".to_string(),
                title: "Title".to_string(),
                body: "Body".to_string(),
                author: "Author".to_string(),
                published_at: "2026-12-09T00:00:00Z".to_string(),
                url: Some("https://discord.com/channels/1/2/3".to_string()),
            }],
        };
        assert!(validate_news_feed(&ok).is_ok());

        let mut duplicate = ok.clone();
        duplicate.items.push(ok.items[0].clone());
        assert!(validate_news_feed(&duplicate).is_err());

        let oversized = NewsFeedDocument {
            schema_version: 1,
            source: "test".to_string(),
            items: vec![NewsFeedEntry {
                id: "two".to_string(),
                title: "x".repeat(MAX_NEWS_TITLE_CHARS + 1),
                body: "Body".to_string(),
                author: "Author".to_string(),
                published_at: "2026-12-09T00:00:00Z".to_string(),
                url: None,
            }],
        };
        assert!(validate_news_feed(&oversized).is_err());
    }

    #[test]
    fn username_rules_match_minecraft_offline_constraints() {
        assert!(valid_username("Player_01"));
        assert!(!valid_username("ab"));
        assert!(!valid_username("bad name"));
        assert!(!valid_username("имя"));
    }

    #[test]
    fn https_urls_reject_local_and_credentialed_targets() {
        assert!(validate_https_url("https://example.com/a", "test").is_ok());
        assert!(validate_https_url("http://example.com/a", "test").is_err());
        assert!(validate_https_url("https://localhost/a", "test").is_err());
        assert!(validate_https_url("https://127.0.0.1/a", "test").is_err());
        assert!(validate_https_url("https://user:pass@example.com/a", "test").is_err());
    }

    #[test]
    fn forge_coordinate_includes_minecraft_version() {
        assert_eq!(forge_maven_version("1.20.1", "47.4.29"), "1.20.1-47.4.29");
    }

    #[test]
    fn build_ids_reject_path_traversal() {
        assert!(validate_build_id("main").is_ok());
        assert!(validate_build_id("../outside").is_err());
        assert!(validate_build_id("my_build-2").is_ok());
    }

    #[test]
    fn managed_paths_are_limited_to_files_in_allowed_folders() {
        assert!(validate_managed_path("mods/example.jar").is_ok());
        assert!(validate_managed_path("config/example.toml").is_ok());
        assert!(validate_managed_path("resourcepacks/pack.zip").is_ok());
        assert!(validate_managed_path("resourcepacks/pack.txt").is_err());
        assert!(validate_managed_path("../../launcher.exe").is_err());
        assert!(validate_managed_path("versions/mod.jar").is_err());
        assert!(validate_managed_path("mods").is_err());
    }

    #[test]
    fn remote_catalog_requires_one_manifest_per_build() {
        let mut catalog = BuildCatalog {
            schema_version: 1,
            builds: vec![BuildEntry {
                id: "main".to_string(),
                name: "Main".to_string(),
                description: String::new(),
                manifest_url: String::new(),
                version: "1.0.0".to_string(),
                minecraft_version: "1.20.1".to_string(),
                loader: LoaderManifest::default(),
                forge_version: "47.4.29".to_string(),
                recommended: true,
            }],
        };
        normalize_catalog(&mut catalog);
        assert!(validate_remote_catalog(&catalog).is_err());
    }

    #[test]
    fn default_config_has_safe_minecraft_settings() {
        let config = LauncherConfig::default();
        assert_eq!(config.memory_mb, 6144);
        assert!(!config.custom_resolution);
        assert_eq!(config.resolution_width, 1280);
        assert_eq!(config.resolution_height, 720);
        assert!(!config.fullscreen);
        assert!(config.close_to_tray);
        assert!(config.hide_on_game_launch);
    }

    #[test]
    fn download_progress_helpers_clamp_and_map_ranges() {
        assert_eq!(super::download_progress_percent(50, Some(100)), Some(50));
        assert_eq!(super::download_progress_percent(100, Some(100)), Some(100));
        assert_eq!(super::download_progress_percent(10, None), None);
        assert_eq!(super::download_progress_percent(10, Some(0)), None);
        assert_eq!(super::map_download_percent(0, 64, 70), 64);
        assert_eq!(super::map_download_percent(100, 64, 70), 70);
        assert_eq!(super::map_download_percent(50, 6, 10), 8);
    }

    #[test]
    fn progress_high_water_never_moves_backward_while_running() {
        super::reset_progress_high_water();
        assert_eq!(super::clamp_progress_percent(40, "running"), 40);
        assert_eq!(super::clamp_progress_percent(55, "running"), 55);
        assert_eq!(super::clamp_progress_percent(42, "running"), 55);
        assert_eq!(super::clamp_progress_percent(90, "success"), 90);
        assert_eq!(super::clamp_progress_percent(10, "error"), 10);
        assert_eq!(super::clamp_progress_percent(5, "running"), 5);
    }

    #[test]
    fn close_request_covers_both_tray_toggle_positions() {
        assert_eq!(
            super::close_request_action(true),
            super::CloseRequestAction::HideToTray
        );
        assert_eq!(
            super::close_request_action(false),
            super::CloseRequestAction::ExitApp
        );
        assert_ne!(
            super::close_request_action(true),
            super::close_request_action(false)
        );
    }

    #[test]
    fn close_to_tray_false_survives_config_roundtrip() {
        let root = std::env::temp_dir().join(format!(
            "aproject-tray-{}",
            SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        fs::create_dir_all(&root).unwrap();
        let config_path = root.join("config.json");
        let mut config = LauncherConfig::default();
        config.close_to_tray = false;
        config.hide_on_game_launch = true;
        write_json_atomic(&config_path, &config).unwrap();
        let loaded: LauncherConfig = serde_json::from_str(&fs::read_to_string(&config_path).unwrap()).unwrap();
        assert!(!loaded.close_to_tray);
        assert_eq!(
            super::close_request_action(loaded.close_to_tray),
            super::CloseRequestAction::ExitApp
        );
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn remote_catalog_requires_explicit_minecraft_and_forge_versions() {
        let mut catalog = BuildCatalog {
            schema_version: 1,
            builds: vec![BuildEntry {
                id: "main".to_string(),
                name: "Main".to_string(),
                description: String::new(),
                manifest_url: "https://example.com/main.json".to_string(),
                version: "1.0.0".to_string(),
                minecraft_version: String::new(),
                loader: LoaderManifest::default(),
                forge_version: "47.4.29".to_string(),
                recommended: true,
            }],
        };
        normalize_catalog(&mut catalog);
        assert!(validate_remote_catalog(&catalog).is_err());
    }

    #[test]
    fn catalog_v1_forge_version_normalizes_to_loader_object() {
        let mut entry = BuildEntry {
            id: "main".to_string(),
            name: "Main".to_string(),
            description: String::new(),
            manifest_url: "https://example.com/main.json".to_string(),
            version: "1.0.0".to_string(),
            minecraft_version: "1.20.1".to_string(),
            loader: LoaderManifest::default(),
            forge_version: "47.4.29".to_string(),
            recommended: true,
        };
        normalize_build_entry(&mut entry);
        assert_eq!(entry.loader.kind, "forge");
        assert_eq!(entry.loader.version, "47.4.29");
    }

    #[test]
    fn catalog_v2_accepts_known_non_forge_loaders_in_validation() {
        let mut catalog = BuildCatalog {
            schema_version: 2,
            builds: vec![BuildEntry {
                id: "fabric-test".to_string(),
                name: "Fabric test".to_string(),
                description: String::new(),
                manifest_url: "https://example.com/fabric.json".to_string(),
                version: "1.0.0".to_string(),
                minecraft_version: "1.20.1".to_string(),
                loader: LoaderManifest {
                    kind: "fabric".to_string(),
                    version: "0.15.0".to_string(),
                },
                forge_version: String::new(),
                recommended: false,
            }],
        };
        normalize_catalog(&mut catalog);
        assert!(validate_remote_catalog(&catalog).is_ok());
    }

    #[test]
    fn omitted_manifest_versions_are_inherited_from_catalog() {
        let mut entry = BuildEntry {
            id: "technical".to_string(),
            name: "Technical".to_string(),
            description: String::new(),
            manifest_url: "https://example.com/technical.json".to_string(),
            version: "2.0.0".to_string(),
            minecraft_version: "1.20.1".to_string(),
            loader: LoaderManifest::default(),
            forge_version: "47.4.29".to_string(),
            recommended: false,
        };
        normalize_build_entry(&mut entry);
        let normalized =
            normalize_build_manifest(&entry, &LauncherConfig::default(), BuildManifest::default());
        assert_eq!(normalized.id, "technical");
        assert_eq!(normalized.name, "Technical");
        assert_eq!(normalized.version, "2.0.0");
        assert_eq!(normalized.minecraft_version, "1.20.1");
        assert_eq!(normalized.loader.kind, "forge");
        assert_eq!(normalized.loader.version, "47.4.29");
        assert_eq!(normalized.java_major, 17);
        assert!(validate_build_manifest(&entry, &normalized).is_ok());
    }

    #[test]
    fn manifest_cannot_silently_disagree_with_catalog_version() {
        let mut entry = BuildEntry {
            id: "main".to_string(),
            name: "Main".to_string(),
            description: String::new(),
            manifest_url: "https://example.com/main.json".to_string(),
            version: "1.0.0".to_string(),
            minecraft_version: "1.20.1".to_string(),
            loader: LoaderManifest::default(),
            forge_version: "47.4.29".to_string(),
            recommended: true,
        };
        normalize_build_entry(&mut entry);
        let mut manifest = BuildManifest::default();
        manifest.id = "main".to_string();
        manifest.name = "Main".to_string();
        manifest.version = "1.1.0".to_string();
        manifest.minecraft_version = "1.20.1".to_string();
        manifest.loader.kind = "forge".to_string();
        manifest.loader.version = "47.4.29".to_string();
        manifest.java_major = 17;
        assert!(validate_build_manifest(&entry, &manifest).is_err());
    }

    #[test]
    fn shared_directory_migrates_existing_files_and_creates_a_junction() {
        let stamp = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let root = std::env::temp_dir().join(format!("a-project-shared-storage-test-{stamp}"));
        let shared = root.join("shared").join("assets");
        let profile = root
            .join("instances")
            .join("main")
            .join("minecraft")
            .join("assets");
        fs::create_dir_all(profile.join("indexes")).unwrap();
        fs::write(profile.join("indexes").join("1.json"), b"asset-index").unwrap();

        assert!(ensure_shared_minecraft_directory(&shared, &profile, "assets").unwrap());
        assert!(junction::exists(&profile).unwrap());
        assert_eq!(
            fs::read(shared.join("indexes").join("1.json")).unwrap(),
            b"asset-index"
        );

        fs::write(profile.join("shared-write-test"), b"visible-in-shared").unwrap();
        assert_eq!(
            fs::read(shared.join("shared-write-test")).unwrap(),
            b"visible-in-shared"
        );

        junction::delete(&profile).unwrap();
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn shared_directory_conflict_keeps_the_profile_copy_untouched() {
        let stamp = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let root = std::env::temp_dir().join(format!("a-project-shared-conflict-test-{stamp}"));
        let shared = root.join("shared").join("libraries");
        let profile = root
            .join("instances")
            .join("technical")
            .join("minecraft")
            .join("libraries");
        fs::create_dir_all(&shared).unwrap();
        fs::create_dir_all(&profile).unwrap();
        fs::write(shared.join("same.jar"), b"shared-version").unwrap();
        fs::write(profile.join("same.jar"), b"profile-version").unwrap();

        assert!(!ensure_shared_minecraft_directory(&shared, &profile, "libraries").unwrap());
        assert!(!super::is_junction_path(&profile).unwrap());
        assert_eq!(
            fs::read(profile.join("same.jar")).unwrap(),
            b"profile-version"
        );
        assert_eq!(
            fs::read(shared.join("same.jar")).unwrap(),
            b"shared-version"
        );

        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn forge_profile_file_is_created_at_the_standard_path() {
        let stamp = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let root = std::env::temp_dir().join(format!("a-project-forge-profile-test-{stamp}"));
        fs::create_dir_all(&root).unwrap();
        let path = ensure_launcher_profiles(&root).unwrap();
        assert_eq!(
            path.file_name().unwrap().to_string_lossy(),
            "launcher_profiles.json"
        );
        let json: serde_json::Value = serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
        assert!(json.is_object());
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn existing_launcher_profiles_are_preserved() {
        let stamp = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let root = std::env::temp_dir().join(format!("a-project-existing-profile-test-{stamp}"));
        fs::create_dir_all(&root).unwrap();
        let path = root.join("launcher_profiles.json");
        let original = br#"{"profiles":{"player":{}},"settings":{},"version":3}"#;
        fs::write(&path, original).unwrap();
        ensure_launcher_profiles(&root).unwrap();
        assert_eq!(fs::read(&path).unwrap().as_slice(), original);
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn microsoft_store_profile_is_copied_to_standard_forge_path() {
        let stamp = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let root = std::env::temp_dir().join(format!("a-project-store-profile-test-{stamp}"));
        fs::create_dir_all(&root).unwrap();
        let store = root.join("launcher_profiles_microsoft_store.json");
        let original = br#"{"profiles":{},"settings":{},"version":3}"#;
        fs::write(&store, original).unwrap();
        let standard = ensure_launcher_profiles(&root).unwrap();
        assert_eq!(
            standard.file_name().unwrap().to_string_lossy(),
            "launcher_profiles.json"
        );
        assert_eq!(fs::read(&standard).unwrap().as_slice(), original);
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn corrupt_managed_state_is_quarantined_without_losing_original_bytes() {
        let stamp = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let root = std::env::temp_dir().join(format!("a-project-corrupt-state-test-{stamp}"));
        fs::create_dir_all(&root).unwrap();
        let state_path = root.join("managed-files.json");
        let corrupt_bytes = b"{ this is not valid json";
        fs::write(&state_path, corrupt_bytes).unwrap();

        let (state, quarantine) = load_managed_files_state(&state_path).unwrap();
        assert!(state.files.is_empty());
        assert!(!state_path.exists());
        let quarantine = quarantine.expect("corrupt state must be quarantined");
        assert_eq!(fs::read(&quarantine).unwrap(), corrupt_bytes);

        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn atomic_write_replaces_file_and_cleans_temporary_files() {
        let stamp = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let root = std::env::temp_dir().join(format!("a-project-atomic-write-test-{stamp}"));
        fs::create_dir_all(&root).unwrap();
        let path = root.join("managed-files.json");
        fs::write(&path, b"old-state").unwrap();

        atomic_write(&path, b"new-state").unwrap();

        assert_eq!(fs::read(&path).unwrap(), b"new-state");
        assert_eq!(fs::read_dir(&root).unwrap().count(), 1);
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn java_version_parser_handles_modern_and_legacy_versions() {
        assert_eq!(
            super::parse_java_major(r#"openjdk version "17.0.12" 2024-07-16"#),
            Some(17)
        );
        assert_eq!(
            super::parse_java_major(r#"java version "1.8.0_402""#),
            Some(8)
        );
        assert_eq!(super::parse_java_major("not a java version"), None);
    }

    #[test]
    fn forge_installer_requires_install_profile() {
        use std::io::{Cursor, Write};
        let mut valid = Cursor::new(Vec::new());
        {
            let mut archive = zip::ZipWriter::new(&mut valid);
            archive
                .start_file(
                    "install_profile.json",
                    zip::write::FileOptions::<()>::default(),
                )
                .unwrap();
            archive.write_all(br#"{"install":{}}"#).unwrap();
            archive.finish().unwrap();
        }
        assert!(super::validate_forge_installer_bytes(valid.get_ref()).is_ok());

        let mut invalid = Cursor::new(Vec::new());
        {
            let mut archive = zip::ZipWriter::new(&mut invalid);
            archive
                .start_file("readme.txt", zip::write::FileOptions::<()>::default())
                .unwrap();
            archive.write_all(b"not an installer").unwrap();
            archive.finish().unwrap();
        }
        assert!(super::validate_forge_installer_bytes(invalid.get_ref()).is_err());
    }
    #[test]
    fn mod_display_name_formats_filename() {
        assert_eq!(
            super::display_mod_name("AppleSkin-forge_1.20.1.jar"),
            "AppleSkin forge 1.20.1"
        );
        assert_eq!(super::display_mod_name("example_mod.JAR"), "example mod");
    }

    #[test]
    fn on_disk_hash_detects_tampered_file_even_when_state_matches() {
        let root = std::env::temp_dir().join(format!(
            "aproject-hash-{}",
            SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        fs::create_dir_all(&root).unwrap();
        let jar = root.join("mods").join("jei.jar");
        fs::create_dir_all(jar.parent().unwrap()).unwrap();
        fs::write(&jar, b"tampered-bytes").unwrap();

        let expected = "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa";
        let current = super::on_disk_managed_hash(&jar).unwrap();
        assert!(super::needs_managed_redownload(
            current.as_deref(),
            expected
        ));
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn needs_managed_redownload_skips_only_exact_hash_match() {
        let hash = "bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb";
        assert!(!super::needs_managed_redownload(Some(hash), hash));
        assert!(super::needs_managed_redownload(None, hash));
        assert!(super::needs_managed_redownload(Some("cc"), hash));
    }

    #[test]
    fn sanitize_resets_invalid_memory_resolution_and_build_id() {
        let mut config = LauncherConfig::default();
        config.memory_mb = 3000;
        config.resolution_width = 100;
        config.resolution_height = 50;
        config.selected_build_id = "../evil".to_string();
        config.forge_version = String::new();
        assert!(super::sanitize_launcher_config(&mut config));
        assert_eq!(config.memory_mb, 6144);
        assert_eq!(config.resolution_width, 1280);
        assert_eq!(config.resolution_height, 720);
        assert_eq!(config.selected_build_id, LauncherConfig::default().selected_build_id);
        assert!(!config.forge_version.is_empty());
        assert!(!super::sanitize_launcher_config(&mut config));
    }

    #[test]
    fn known_loaders_and_display_names() {
        assert!(super::is_known_loader("Forge"));
        assert!(super::is_known_loader("neoforge"));
        assert!(super::is_known_loader("FABRIC"));
        assert!(!super::is_known_loader("quilt"));
        assert_eq!(super::loader_display_name("forge"), "Forge");
        assert_eq!(super::loader_display_name("neoforge"), "NeoForge");
        assert_eq!(super::loader_display_name("fabric"), "Fabric");
        assert_eq!(super::loader_display_name("other"), "Loader");
    }

    #[test]
    fn sha256_and_version_and_placeholder_rules() {
        let ok = "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa";
        assert!(super::validate_sha256(ok).is_ok());
        assert!(super::validate_sha256("abc").is_err());
        assert!(super::validate_version_component("1.20.1", "mc").is_ok());
        assert!(super::validate_version_component("47.4.29", "forge").is_ok());
        assert!(super::validate_version_component("../x", "mc").is_err());
        assert!(super::is_placeholder_url(""));
        assert!(super::is_placeholder_url("https://raw.githubusercontent.com/OWNER/repo/main/x"));
        assert!(super::is_placeholder_url("https://example.com/REPLACE_ME"));
        assert!(!super::is_placeholder_url("https://example.com/catalog.json"));
    }

    #[test]
    fn encode_hex_roundtrips_with_decode() {
        let bytes = [0x0a_u8, 0xff, 0x10, 0x00];
        let hex = super::encode_hex(&bytes);
        assert_eq!(hex, "0aff1000");
        let decoded = decode_hex::<4>(&hex, "roundtrip").unwrap();
        assert_eq!(decoded, bytes);
    }

    #[test]
    fn tail_lines_keeps_last_lines_and_truncates_chars() {
        let input = "a\nb\nc\nd\ne";
        assert_eq!(super::tail_lines(input, 2, 100), "d\ne");
        let long = "x".repeat(50);
        let trimmed = super::tail_lines(&long, 10, 10);
        assert!(trimmed.starts_with('…'));
        assert!(trimmed.contains('x'));
        assert!(trimmed.len() < long.len());
    }

    #[test]
    fn news_feed_rejects_empty_title_and_non_https_url() {
        let mut feed = NewsFeedDocument {
            schema_version: 1,
            source: "test".to_string(),
            items: vec![NewsFeedEntry {
                id: "one".to_string(),
                title: "   ".to_string(),
                body: "Body".to_string(),
                author: "Author".to_string(),
                published_at: "2026-12-09T00:00:00Z".to_string(),
                url: None,
            }],
        };
        assert!(validate_news_feed(&feed).is_err());

        feed.items[0].title = "Title".to_string();
        feed.items[0].url = Some("http://example.com/news".to_string());
        assert!(validate_news_feed(&feed).is_err());

        feed.items[0].url = Some("https://example.com/news".to_string());
        assert!(validate_news_feed(&feed).is_ok());
    }

    #[test]
    fn build_id_rejects_empty_and_oversized() {
        assert!(validate_build_id("").is_err());
        assert!(validate_build_id(&"a".repeat(49)).is_err());
        assert!(validate_build_id("ok_build-1").is_ok());
    }

    #[test]
    fn managed_path_allows_config_and_rejects_backslash() {
        assert!(validate_managed_path("config/mezz.toml").is_ok());
        assert!(validate_managed_path(r"mods\evil.jar").is_err());
        assert!(validate_managed_path("mods/nested/mod.jar").is_ok());
    }

    #[test]
    fn validate_catalog_rejects_duplicates_and_bad_schema() {
        let mut catalog = BuildCatalog {
            schema_version: 99,
            builds: vec![BuildEntry {
                id: "main".to_string(),
                name: "Main".to_string(),
                description: String::new(),
                manifest_url: String::new(),
                version: "1.0.0".to_string(),
                minecraft_version: "1.20.1".to_string(),
                loader: LoaderManifest::default(),
                forge_version: "47.4.29".to_string(),
                recommended: true,
            }],
        };
        assert!(super::validate_catalog(&catalog).is_err());

        catalog.schema_version = 2;
        catalog.builds.push(BuildEntry {
            id: "MAIN".to_string(),
            name: "Dup".to_string(),
            description: String::new(),
            manifest_url: String::new(),
            version: "1.0.0".to_string(),
            minecraft_version: "1.20.1".to_string(),
            loader: LoaderManifest::default(),
            forge_version: "47.4.29".to_string(),
            recommended: false,
        });
        assert!(super::validate_catalog(&catalog).is_err());
    }

    #[test]
    fn open_https_url_rejects_quotes_and_newlines_before_spawn() {
        assert!(super::open_https_url("https://example.com/a\"b").is_err());
        assert!(super::open_https_url("https://example.com/a\nb").is_err());
    }

    #[test]
    fn settings_data_includes_version_and_tray_flags() {
        let root = std::env::temp_dir().join(format!(
            "aproject-settings-{}",
            SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        let paths = super::AppPaths {
            root: root.clone(),
            config: root.join("config.json"),
            java_root: root.join("java"),
            cache: root.join("cache"),
            instances: root.join("instances"),
            shared_minecraft: root.join("shared"),
        };
        let mut config = LauncherConfig::default();
        config.close_to_tray = false;
        config.hide_on_game_launch = false;
        let settings = super::settings_data(&config, &paths);
        assert_eq!(settings.launcher_version, env!("CARGO_PKG_VERSION"));
        assert!(!settings.close_to_tray);
        assert!(!settings.hide_on_game_launch);
        assert!(settings.data_directory.contains("aproject-settings-"));
        assert_eq!(settings.discord_invite_url, env!("APROJECT_DISCORD_INVITE_URL"));
        assert_eq!(settings.developer_url, env!("APROJECT_DEVELOPER_URL"));
    }
}
