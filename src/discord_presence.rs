use discord_presence::{models::Activity, Client};
use std::sync::mpsc::{self, SyncSender};
use std::sync::{Mutex, OnceLock};
use std::thread;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

pub const DEVELOPER_URL: &str = "https://codexdev.ru";
pub const PRESENCE_LARGE_IMAGE: &str =
    "https://raw.githubusercontent.com/d31v0r/A-Project-Launcher/main/icons/icon.png";
pub const PRESENCE_LARGE_TEXT: &str = "A-Project Launcher";
pub const IDLE_DETAILS: &str = "В лаунчере A-Project";
pub const IDLE_STATE: &str = "codexdev.ru";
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
pub struct PresenceText {
    pub details: String,
    pub state: String,
}

static COMMAND_TX: OnceLock<SyncSender<PresenceMode>> = OnceLock::new();
static SESSION_START: OnceLock<u64> = OnceLock::new();
static LAST_MODE: Mutex<PresenceMode> = Mutex::new(PresenceMode::Idle);

pub fn presence_text(mode: &PresenceMode) -> PresenceText {
    match mode {
        PresenceMode::Idle => PresenceText {
            details: IDLE_DETAILS.to_string(),
            state: IDLE_STATE.to_string(),
        },
        PresenceMode::Playing { build_name } => PresenceText {
            details: PLAYING_DETAILS.to_string(),
            state: format!("Сборка: {build_name} · {DEVELOPER_URL}"),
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

pub fn validate_presence_image(image: &str) -> Result<(), String> {
    let len = image.len();
    if !(1..=300).contains(&len) {
        return Err(format!("Длина large_image должна быть 1–300, сейчас {len}"));
    }
    if image.starts_with("https://") || image.bytes().all(|byte| {
        byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_' | b'.')
    }) {
        return Ok(());
    }
    Err("large_image должен быть HTTPS URL или asset key".to_string())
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
    activity
}

pub fn start() {
    let Some(client_id) = parse_discord_client_id(DISCORD_CLIENT_ID) else {
        return;
    };
    if validate_presence_image(PRESENCE_LARGE_IMAGE).is_err() {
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
    fn presence_has_no_buttons_and_shows_developer() {
        let idle = presence_text(&PresenceMode::Idle);
        assert_eq!(idle.state, "codexdev.ru");
        assert!(!idle.details.to_lowercase().contains("discord.gg"));

        let playing = presence_text(&PresenceMode::Playing {
            build_name: "Основная".into(),
        });
        assert!(playing.state.contains("Основная"));
        assert!(playing.state.contains(DEVELOPER_URL));
        assert!(validate_presence_image(PRESENCE_LARGE_IMAGE).is_ok());
        assert!(PRESENCE_LARGE_IMAGE.starts_with("https://"));
        assert!(PRESENCE_LARGE_IMAGE.ends_with("/icons/icon.png"));
    }

    #[test]
    fn client_id_parser_rejects_empty_and_non_numeric() {
        assert_eq!(parse_discord_client_id(""), None);
        assert_eq!(parse_discord_client_id("  "), None);
        assert_eq!(parse_discord_client_id("abc"), None);
        assert_eq!(
            parse_discord_client_id("1580216563737428080"),
            Some(1580216563737428080)
        );
    }

    #[test]
    fn presence_image_validation() {
        assert!(validate_presence_image("logo").is_ok());
        assert!(validate_presence_image("https://example.com/a.png").is_ok());
        assert!(validate_presence_image("").is_err());
        assert!(validate_presence_image(&"a".repeat(301)).is_err());
        assert!(validate_presence_image("http://bad.example/a.png").is_err());
    }
}
