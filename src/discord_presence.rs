use discord_presence::{models::Activity, Client};
use std::sync::mpsc::{self, SyncSender};
use std::sync::{Mutex, OnceLock};
use std::thread;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

pub const DISCORD_INVITE_URL: &str = "https://discord.gg/ks2D7j7295";
pub const DEVELOPER_URL: &str = "https://codexdev.ru";
pub const BUTTON_JOIN_LABEL: &str = "Присоединиться";
pub const BUTTON_DEVELOPER_LABEL: &str = "Разработчик";
pub const PRESENCE_LARGE_IMAGE: &str = "icon";
pub const PRESENCE_LARGE_TEXT: &str = "A-Project Launcher";
pub const IDLE_DETAILS: &str = "В лаунчере A-Project";
pub const IDLE_STATE: &str = "Готов к запуску";
pub const PLAYING_DETAILS: &str = "Играет на A-Project";

const DISCORD_CLIENT_ID: &str = match option_env!("APROJECT_DISCORD_CLIENT_ID") {
    Some(value) => value,
    None => "",
};

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PresenceMode {
    Idle,
    Playing { build_name: String },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PresenceButton {
    pub label: &'static str,
    pub url: &'static str,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PresenceText {
    pub details: String,
    pub state: String,
}

static COMMAND_TX: OnceLock<SyncSender<PresenceMode>> = OnceLock::new();
static SESSION_START: OnceLock<u64> = OnceLock::new();
static LAST_MODE: Mutex<PresenceMode> = Mutex::new(PresenceMode::Idle);

pub fn presence_buttons() -> [PresenceButton; 2] {
    [
        PresenceButton {
            label: BUTTON_JOIN_LABEL,
            url: DISCORD_INVITE_URL,
        },
        PresenceButton {
            label: BUTTON_DEVELOPER_LABEL,
            url: DEVELOPER_URL,
        },
    ]
}

pub fn presence_text(mode: &PresenceMode) -> PresenceText {
    match mode {
        PresenceMode::Idle => PresenceText {
            details: IDLE_DETAILS.to_string(),
            state: IDLE_STATE.to_string(),
        },
        PresenceMode::Playing { build_name } => PresenceText {
            details: PLAYING_DETAILS.to_string(),
            state: format!("Сборка: {build_name}"),
        },
    }
}

pub fn parse_discord_client_id(raw: &str) -> Option<u64> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return None;
    }
    trimmed.parse::<u64>().ok()
}

pub fn validate_presence_button(label: &str, url: &str) -> Result<(), String> {
    let label_len = label.chars().count();
    if !(1..=32).contains(&label_len) {
        return Err(format!("Длина подписи кнопки должна быть 1–32, сейчас {label_len}"));
    }
    let url_len = url.len();
    if !(1..=512).contains(&url_len) {
        return Err(format!("Длина URL кнопки должна быть 1–512, сейчас {url_len}"));
    }
    if !url.starts_with("https://") {
        return Err("URL кнопки Rich Presence должен быть HTTPS".to_string());
    }
    Ok(())
}

pub fn validate_presence_image(image: &str) -> Result<(), String> {
    let len = image.len();
    if !(1..=300).contains(&len) {
        return Err(format!("Длина large_image должна быть 1–300, сейчас {len}"));
    }
    if image.starts_with("https://")
        || image
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_' | b'.'))
    {
        return Ok(());
    }
    Err("large_image должен быть HTTPS URL или asset key".to_string())
}

pub fn validate_configured_presence() -> Result<(), String> {
    validate_presence_image(PRESENCE_LARGE_IMAGE)?;
    for button in presence_buttons() {
        validate_presence_button(button.label, button.url)?;
    }
    Ok(())
}

fn session_start_unix() -> u64 {
    *SESSION_START.get_or_init(|| {
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|value| value.as_secs())
            .unwrap_or(0)
    })
}

fn apply_activity(activity: Activity, mode: &PresenceMode) -> Activity {
    let text = presence_text(mode);
    let started = session_start_unix();
    let mut activity = activity
        .details(text.details)
        .state(text.state)
        .assets(|assets| {
            assets
                .large_image(PRESENCE_LARGE_IMAGE)
                .large_text(PRESENCE_LARGE_TEXT)
        });
    if started > 0 {
        activity = activity.timestamps(|timestamps| timestamps.start(started));
    }
    for button in presence_buttons() {
        activity = activity.append_buttons(|item| item.label(button.label).url(button.url));
    }
    activity
}

pub fn start() {
    let Some(client_id) = parse_discord_client_id(DISCORD_CLIENT_ID) else {
        return;
    };
    if validate_configured_presence().is_err() {
        return;
    }

    let (tx, rx) = mpsc::sync_channel::<PresenceMode>(4);
    if COMMAND_TX.set(tx).is_err() {
        return;
    }
    let _ = session_start_unix();

    thread::Builder::new()
        .name("aproject-discord-presence".into())
        .spawn(move || {
            let mut client = Client::with_error_config(client_id, Duration::from_secs(5), Some(12));
            let _ready = client.on_ready(|_| {}).persist();
            client.start();

            for _ in 0..50 {
                if Client::is_ready() {
                    break;
                }
                thread::sleep(Duration::from_millis(100));
            }

            let mut mode = PresenceMode::Idle;
            let _ = client.set_activity(|activity| apply_activity(activity, &mode));

            while let Ok(next) = rx.recv() {
                mode = next;
                if let Ok(mut guard) = LAST_MODE.lock() {
                    *guard = mode.clone();
                }
                let _ = client.set_activity(|activity| apply_activity(activity, &mode));
            }
        })
        .ok();
}

pub fn set_idle() {
    publish(PresenceMode::Idle);
}

pub fn set_playing(build_name: &str) {
    let trimmed = build_name.trim();
    if trimmed.is_empty() {
        set_idle();
        return;
    }
    publish(PresenceMode::Playing {
        build_name: trimmed.to_string(),
    });
}

fn publish(mode: PresenceMode) {
    if let Ok(mut guard) = LAST_MODE.lock() {
        *guard = mode.clone();
    }
    if let Some(tx) = COMMAND_TX.get() {
        let _ = tx.try_send(mode);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn presence_buttons_and_icon_key() {
        let buttons = presence_buttons();
        assert_eq!(buttons[0].label, "Присоединиться");
        assert_eq!(buttons[0].url, DISCORD_INVITE_URL);
        assert_eq!(buttons[1].label, "Разработчик");
        assert_eq!(buttons[1].url, DEVELOPER_URL);
        assert_eq!(PRESENCE_LARGE_IMAGE, "icon");
        assert!(validate_configured_presence().is_ok());
    }

    #[test]
    fn presence_text_covers_idle_and_playing() {
        assert_eq!(presence_text(&PresenceMode::Idle).state, IDLE_STATE);
        assert_eq!(
            presence_text(&PresenceMode::Playing {
                build_name: "Основная".into()
            })
            .state,
            "Сборка: Основная"
        );
    }

    #[test]
    fn client_id_parser_rejects_empty_and_non_numeric() {
        assert_eq!(parse_discord_client_id(""), None);
        assert_eq!(parse_discord_client_id("abc"), None);
        assert_eq!(
            parse_discord_client_id("1580216563737428080"),
            Some(1580216563737428080)
        );
    }
}
