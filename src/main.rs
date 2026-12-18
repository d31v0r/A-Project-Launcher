#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod discord_auth;
mod discord_presence;
mod launcher;
mod options_txt;
mod servers_dat;

use serde::Serialize;
use std::sync::{
    atomic::{AtomicBool, Ordering},
    Arc, Mutex,
};
use tauri::{
    menu::{Menu, MenuItem},
    tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent},
    AppHandle, Emitter, Manager, State, WindowEvent,
};
use tauri_plugin_deep_link::DeepLinkExt;
use tauri_plugin_updater::UpdaterExt;
use url::Url;

// The public key is embedded at compile time from the GitHub Actions repository
// variable TAURI_UPDATER_PUBLIC_KEY. It is not secret. The matching private key
// must remain in GitHub Actions secrets and must never be shipped in the app.
const TAURI_UPDATER_PUBLIC_KEY: &str = env!("TAURI_UPDATER_PUBLIC_KEY");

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

async fn run_blocking<T, E, F>(work: F) -> Result<T, String>
where
    T: Send + 'static,
    E: std::fmt::Display + Send + 'static,
    F: FnOnce() -> Result<T, E> + Send + 'static,
{
    tauri::async_runtime::spawn_blocking(work)
        .await
        .map_err(|error| format!("Фоновая задача лаунчера упала: {error}"))?
        .map_err(|error| format!("{error:#}"))
}

#[tauri::command]
async fn load_settings() -> Result<launcher::SettingsData, String> {
    run_blocking(launcher::get_settings).await
}

#[tauri::command]
fn quit_launcher(app: AppHandle) {
    app.exit(0);
}

#[tauri::command]
fn handle_window_close(window: tauri::WebviewWindow, close_to_tray: bool) {
    launcher::apply_close_request_action(&window, close_to_tray);
}

#[tauri::command]
async fn save_game_settings(
    memory_mb: u32,
    custom_resolution: bool,
    resolution_width: u32,
    resolution_height: u32,
    fullscreen: bool,
    close_to_tray: bool,
    hide_on_game_launch: bool,
) -> Result<launcher::SettingsData, String> {
    run_blocking(move || {
        launcher::update_game_settings(
            memory_mb,
            custom_resolution,
            resolution_width,
            resolution_height,
            fullscreen,
            close_to_tray,
            hide_on_game_launch,
        )
    })
    .await
}

#[tauri::command]
async fn load_build_catalog(force_refresh: bool) -> Result<launcher::BuildCatalogResponse, String> {
    run_blocking(move || launcher::get_build_catalog(force_refresh)).await
}

#[tauri::command]
async fn select_build(build_id: String) -> Result<launcher::BuildCatalogResponse, String> {
    run_blocking(move || launcher::select_build(&build_id)).await
}

#[tauri::command]
async fn get_build_mods(build_id: String) -> Result<launcher::BuildModsResponse, String> {
    run_blocking(move || launcher::get_build_mods(&build_id)).await
}

#[tauri::command]
async fn get_local_build_statuses() -> Result<Vec<launcher::LocalBuildStatus>, String> {
    run_blocking(launcher::get_local_build_statuses).await
}

#[tauri::command]
async fn get_news_feed(force_refresh: bool) -> Result<launcher::NewsFeedResponse, String> {
    run_blocking(move || launcher::get_news_feed(force_refresh)).await
}

#[tauri::command]
async fn get_install_diagnostics(build_id: String) -> Result<launcher::InstallDiagnostics, String> {
    run_blocking(move || launcher::get_install_diagnostics(&build_id)).await
}

#[tauri::command]
async fn open_launcher_target(target: String, build_id: Option<String>) -> Result<(), String> {
    run_blocking(move || launcher::open_launcher_target(&target, build_id.as_deref())).await
}

#[tauri::command]
async fn open_https_url(url: String) -> Result<(), String> {
    run_blocking(move || launcher::open_https_url(&url)).await
}

#[tauri::command]
fn get_launcher_status(state: State<'_, LauncherState>) -> bool {
    state.busy.load(Ordering::SeqCst)
}

#[tauri::command]
async fn get_discord_auth_status() -> Result<discord_auth::DiscordAuthStatus, String> {
    run_blocking(discord_auth::get_discord_auth_status).await
}

#[tauri::command]
async fn start_discord_login() -> Result<discord_auth::DiscordAuthStatus, String> {
    run_blocking(discord_auth::start_discord_login).await
}

#[tauri::command]
async fn logout_discord() -> Result<discord_auth::DiscordAuthStatus, String> {
    run_blocking(discord_auth::logout_discord).await
}

#[tauri::command]
async fn start_game(
    app: AppHandle,
    state: State<'_, LauncherState>,
    username: String,
    build_id: String,
) -> Result<(), String> {
    let username = if discord_auth::discord_configured() {
        run_blocking(discord_auth::require_discord_minecraft_username).await?
    } else {
        let username = username.trim().to_string();
        if !launcher::valid_username(&username) {
            return Err("Ник должен содержать 3–16 символов: латинские буквы, цифры или _".into());
        }
        username
    };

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

fn emit_discord_auth(app: &AppHandle, status: &discord_auth::DiscordAuthStatus) {
    let _ = app.emit("discord-auth-changed", status);
}

fn handle_discord_deep_links(app: &AppHandle, urls: &[Url]) {
    if let Some(outcome) = discord_auth::handle_deep_link_urls(urls) {
        match outcome {
            Ok(status) => {
                emit_discord_auth(app, &status);
                launcher::show_main_window(app);
            }
            Err(error) => {
                let _ = app.emit(
                    "discord-auth-error",
                    serde_json::json!({ "message": format!("{error:#}") }),
                );
                launcher::show_main_window(app);
            }
        }
    }
}

fn main() {
    tauri::Builder::default()
        .plugin(tauri_plugin_single_instance::init(|app, _args, _cwd| {
            launcher::show_main_window(app);
        }))
        .plugin(tauri_plugin_deep_link::init())
        .plugin(tauri_plugin_updater::Builder::new().build())
        .manage(LauncherState::default())
        .manage(PendingUpdateState::default())
        .setup(|app| {
            #[cfg(any(windows, target_os = "linux"))]
            {
                let _ = app.deep_link().register_all();
            }

            let startup_urls = app.deep_link().get_current().ok().flatten();
            if let Some(urls) = startup_urls {
                handle_discord_deep_links(app.handle(), &urls);
            }

            let deep_app = app.handle().clone();
            app.deep_link().on_open_url(move |event| {
                handle_discord_deep_links(&deep_app, &event.urls());
            });

            let show_item = MenuItem::with_id(app, "tray-show", "Открыть лаунчер", true, None::<&str>)?;
            let quit_item = MenuItem::with_id(app, "tray-quit", "Выйти", true, None::<&str>)?;
            let menu = Menu::with_items(app, &[&show_item, &quit_item])?;

            let mut tray = TrayIconBuilder::with_id("main-tray")
                .menu(&menu)
                .tooltip("A-Project Launcher")
                .show_menu_on_left_click(false)
                .on_menu_event(|app, event| match event.id.as_ref() {
                    "tray-show" => launcher::show_main_window(app),
                    "tray-quit" => app.exit(0),
                    _ => {}
                })
                .on_tray_icon_event(|tray, event| {
                    if let TrayIconEvent::Click {
                        button: MouseButton::Left,
                        button_state: MouseButtonState::Up,
                        ..
                    } = event
                    {
                        launcher::show_main_window(tray.app_handle());
                    }
                });

            if let Some(icon) = app.default_window_icon() {
                tray = tray.icon(icon.clone());
            }

            tray.build(app)?;
            discord_presence::start();
            Ok(())
        })
        .on_window_event(|window, event| {
            if window.label() != "main" {
                return;
            }
            if let WindowEvent::CloseRequested { api, .. } = event {
                api.prevent_close();
                if let Some(main) = window.app_handle().get_webview_window("main") {
                    launcher::apply_close_request_action(
                        &main,
                        launcher::close_to_tray_enabled(),
                    );
                }
            }
        })
        .invoke_handler(tauri::generate_handler![
            load_settings,
            save_game_settings,
            quit_launcher,
            handle_window_close,
            load_build_catalog,
            select_build,
            get_build_mods,
            get_local_build_statuses,
            get_news_feed,
            get_install_diagnostics,
            open_launcher_target,
            open_https_url,
            get_launcher_status,
            get_discord_auth_status,
            start_discord_login,
            logout_discord,
            start_game,
            check_launcher_update,
            install_launcher_update
        ])
        .run(tauri::generate_context!())
        .expect("Не удалось запустить A-Project Launcher");
}
