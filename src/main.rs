#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod launcher;

use serde::Serialize;
use std::sync::{
    atomic::{AtomicBool, Ordering},
    Arc, Mutex,
};
use tauri::{AppHandle, Emitter, Manager, State};
use tauri_plugin_updater::UpdaterExt;
use url::Url;

// The public key is embedded at compile time from the GitHub Actions repository
// variable TAURI_UPDATER_PUBLIC_KEY. It is not secret. The matching private key
// must remain in GitHub Actions secrets and must never be shipped in the app.
const TAURI_UPDATER_PUBLIC_KEY: &str = match option_env!("TAURI_UPDATER_PUBLIC_KEY") {
    Some(value) => value,
    None => "",
};

#[derive(Default)]
struct LauncherState {
    busy: Arc<AtomicBool>,
}

#[derive(Default)]
struct PendingUpdateState {
    pending: Mutex<Option<tauri_plugin_updater::Update>>,
}

#[derive(Debug, Serialize)]
struct AppUpdateInfo {
    version: String,
    current_version: String,
    notes: Option<String>,
    date: Option<String>,
}

#[derive(Debug, Serialize)]
struct AppUpdateResponse {
    configured: bool,
    update: Option<AppUpdateInfo>,
}

#[tauri::command]
fn load_settings() -> Result<launcher::SettingsData, String> {
    launcher::get_settings().map_err(|error| format!("{error:#}"))
}

#[tauri::command]
fn save_game_settings(
    memory_mb: u32,
    custom_resolution: bool,
    resolution_width: u32,
    resolution_height: u32,
    fullscreen: bool,
) -> Result<launcher::SettingsData, String> {
    launcher::update_game_settings(
        memory_mb,
        custom_resolution,
        resolution_width,
        resolution_height,
        fullscreen,
    )
    .map_err(|error| format!("{error:#}"))
}

#[tauri::command]
fn load_build_catalog(force_refresh: bool) -> Result<launcher::BuildCatalogResponse, String> {
    launcher::get_build_catalog(force_refresh).map_err(|error| format!("{error:#}"))
}

#[tauri::command]
fn select_build(build_id: String) -> Result<launcher::BuildCatalogResponse, String> {
    launcher::select_build(&build_id).map_err(|error| format!("{error:#}"))
}

#[tauri::command]
fn get_build_mods(build_id: String) -> Result<launcher::BuildModsResponse, String> {
    launcher::get_build_mods(&build_id).map_err(|error| format!("{error:#}"))
}

#[tauri::command]
fn get_local_build_statuses() -> Result<Vec<launcher::LocalBuildStatus>, String> {
    launcher::get_local_build_statuses().map_err(|error| format!("{error:#}"))
}

#[tauri::command]
fn get_news_feed(force_refresh: bool) -> Result<launcher::NewsFeedResponse, String> {
    launcher::get_news_feed(force_refresh).map_err(|error| format!("{error:#}"))
}

#[tauri::command]
fn get_install_diagnostics(build_id: String) -> Result<launcher::InstallDiagnostics, String> {
    launcher::get_install_diagnostics(&build_id).map_err(|error| format!("{error:#}"))
}

#[tauri::command]
fn open_launcher_target(target: String, build_id: Option<String>) -> Result<(), String> {
    launcher::open_launcher_target(&target, build_id.as_deref())
        .map_err(|error| format!("{error:#}"))
}

#[tauri::command]
fn open_https_url(url: String) -> Result<(), String> {
    launcher::open_https_url(&url).map_err(|error| format!("{error:#}"))
}

#[tauri::command]
fn get_launcher_status(state: State<'_, LauncherState>) -> bool {
    state.busy.load(Ordering::SeqCst)
}

#[tauri::command]
fn start_game(
    app: AppHandle,
    state: State<'_, LauncherState>,
    username: String,
    build_id: String,
) -> Result<(), String> {
    let username = username.trim().to_string();
    if !launcher::valid_username(&username) {
        return Err("Ник должен содержать 3–16 символов: латинские буквы, цифры или _".into());
    }

    let busy = state.busy.clone();
    if busy
        .compare_exchange(false, true, Ordering::SeqCst, Ordering::SeqCst)
        .is_err()
    {
        return Err("Лаунчер уже выполняет задачу или Minecraft уже запущен.".into());
    }

    let worker_app = app.clone();
    tauri::async_runtime::spawn_blocking(move || {
        if let Err(error) =
            launcher::run_launch_pipeline(username, build_id, worker_app.clone(), busy.clone())
        {
            launcher::report_error(&worker_app, &format!("{error:#}"));
            busy.store(false, Ordering::SeqCst);
        }
    });
    Ok(())
}

#[tauri::command]
async fn check_launcher_update(
    app: AppHandle,
    state: State<'_, PendingUpdateState>,
) -> Result<AppUpdateResponse, String> {
    let endpoint = launcher::updater_endpoint().map_err(|error| format!("{error:#}"))?;
    if endpoint.trim().is_empty() {
        *state
            .pending
            .lock()
            .map_err(|_| "Не удалось получить состояние обновления".to_string())? = None;
        return Ok(AppUpdateResponse {
            configured: false,
            update: None,
        });
    }
    if TAURI_UPDATER_PUBLIC_KEY.trim().is_empty() {
        return Err(
            "Автообновление ещё не настроено: при сборке не был встроен публичный ключ Tauri. Настройте переменную репозитория TAURI_UPDATER_PUBLIC_KEY и выпустите подписанный релиз. См. README.md."
                .to_string(),
        );
    }

    let endpoint =
        Url::parse(&endpoint).map_err(|error| format!("Некорректный URL обновлений: {error}"))?;
    let updater = app
        .updater_builder()
        .pubkey(TAURI_UPDATER_PUBLIC_KEY.trim())
        .endpoints(vec![endpoint])
        .map_err(|error| format!("Не удалось настроить updater: {error}"))?
        .build()
        .map_err(|error| format!("Не удалось создать updater: {error}"))?;

    let update = updater
        .check()
        .await
        .map_err(|error| format!("Не удалось проверить обновления: {error}"))?;

    let info = update.as_ref().map(|update| AppUpdateInfo {
        version: update.version.clone(),
        current_version: update.current_version.clone(),
        notes: update.body.clone(),
        date: update.date.as_ref().map(|date| date.to_string()),
    });
    *state
        .pending
        .lock()
        .map_err(|_| "Не удалось сохранить состояние обновления".to_string())? = update;
    Ok(AppUpdateResponse {
        configured: true,
        update: info,
    })
}

#[tauri::command]
async fn install_launcher_update(
    app: AppHandle,
    state: State<'_, PendingUpdateState>,
) -> Result<(), String> {
    let update = state
        .pending
        .lock()
        .map_err(|_| "Не удалось получить состояние обновления".to_string())?
        .take()
        .ok_or_else(|| "Сначала проверьте наличие обновлений.".to_string())?;

    let progress_app = app.clone();
    if let Err(error) = update
        .download_and_install(
            move |chunk_length, content_length| {
                let _ = progress_app.emit(
                    "launcher-update-progress",
                    serde_json::json!({
                        "chunk_length": chunk_length,
                        "content_length": content_length
                    }),
                );
            },
            || {},
        )
        .await
    {
        // Update handle is consumed by download_and_install; force a fresh check.
        *state
            .pending
            .lock()
            .map_err(|_| "Не удалось сбросить состояние обновления".to_string())? = None;
        return Err(format!(
            "Не удалось установить обновление: {error}. Нажмите «Проверить» и повторите установку."
        ));
    }

    // On Windows the updater installer normally exits the app itself. This
    // restart path also covers platforms where a manual relaunch is required.
    app.restart()
}

fn main() {
    tauri::Builder::default()
        .plugin(tauri_plugin_single_instance::init(|app, _args, _cwd| {
            if let Some(window) = app.get_webview_window("main") {
                let _ = window.show();
                let _ = window.unminimize();
                let _ = window.set_focus();
            }
        }))
        .plugin(tauri_plugin_updater::Builder::new().build())
        .manage(LauncherState::default())
        .manage(PendingUpdateState::default())
        .invoke_handler(tauri::generate_handler![
            load_settings,
            save_game_settings,
            load_build_catalog,
            select_build,
            get_build_mods,
            get_local_build_statuses,
            get_news_feed,
            get_install_diagnostics,
            open_launcher_target,
            open_https_url,
            get_launcher_status,
            start_game,
            check_launcher_update,
            install_launcher_update
        ])
        .run(tauri::generate_context!())
        .expect("Не удалось запустить A-Project Launcher");
}
