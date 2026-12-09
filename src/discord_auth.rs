use anyhow::{anyhow, bail, Context, Result};
use rand_core::{OsRng, RngCore};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::fs;
use std::path::PathBuf;
use std::process::Command;
use std::sync::mpsc::{self, Receiver, SyncSender};
use std::sync::Mutex;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};
use url::Url;

const DISCORD_CLIENT_ID: &str = match option_env!("APROJECT_DISCORD_CLIENT_ID") {
    Some(value) => value,
    None => "",
};
pub const DEEP_LINK_SCHEME: &str = "a-project-launcher";
pub const REDIRECT_URI: &str = "a-project-launcher://callback";
const AUTHORIZE_URL: &str = "https://discord.com/api/oauth2/authorize";
const TOKEN_URL: &str = "https://discord.com/api/oauth2/token";
const REVOKE_URL: &str = "https://discord.com/api/oauth2/token/revoke";
const USER_URL: &str = "https://discord.com/api/users/@me";
const LOGIN_TIMEOUT: Duration = Duration::from_secs(180);

static LOGIN_LOCK: Mutex<()> = Mutex::new(());
static PENDING_LOGIN: Mutex<Option<PendingLogin>> = Mutex::new(None);

struct PendingLogin {
    verifier: String,
    state: String,
    started: Instant,
    result_tx: SyncSender<Result<DiscordAuthStatus>>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct DiscordSessionFile {
    access_token: String,
    refresh_token: String,
    expires_at: u64,
    discord_id: String,
    username: String,
    global_name: Option<String>,
    avatar: Option<String>,
    minecraft_username: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct DiscordAuthStatus {
    pub configured: bool,
    pub logged_in: bool,
    pub discord_id: Option<String>,
    pub username: Option<String>,
    pub global_name: Option<String>,
    pub avatar_url: Option<String>,
    pub minecraft_username: Option<String>,
}

#[derive(Debug, Deserialize)]
struct TokenResponse {
    access_token: String,
    refresh_token: Option<String>,
    expires_in: u64,
    #[serde(default)]
    error: Option<String>,
    #[serde(default)]
    error_description: Option<String>,
}

#[derive(Debug, Deserialize)]
struct DiscordUser {
    id: String,
    username: String,
    global_name: Option<String>,
    avatar: Option<String>,
}

pub fn discord_configured() -> bool {
    !DISCORD_CLIENT_ID.trim().is_empty()
}

pub fn get_discord_auth_status() -> Result<DiscordAuthStatus> {
    if !discord_configured() {
        return Ok(empty_status(false));
    }

    let Some(session) = load_session_refreshed()? else {
        return Ok(empty_status(true));
    };

    Ok(status_from_session(&session))
}

pub fn logout_discord() -> Result<DiscordAuthStatus> {
    let path = session_path()?;
    if let Ok(Some(session)) = load_session() {
        let _ = revoke_discord_token(&session.access_token, "access_token");
        if !session.refresh_token.trim().is_empty() {
            let _ = revoke_discord_token(&session.refresh_token, "refresh_token");
        }
    }
    if path.exists() {
        fs::remove_file(&path)
            .with_context(|| format!("Не удалось удалить {}", path.display()))?;
    }
    clear_pending_login();
    get_discord_auth_status()
}

pub fn start_discord_login() -> Result<DiscordAuthStatus> {
    if !discord_configured() {
        bail!("Discord-вход не настроен: задай APROJECT_DISCORD_CLIENT_ID при сборке.");
    }

    let _guard = LOGIN_LOCK
        .lock()
        .map_err(|_| anyhow!("Не удалось начать Discord-вход"))?;

    clear_pending_login();

    let verifier = generate_code_verifier();
    let challenge = code_challenge_s256(&verifier);
    let state = generate_state();
    let (result_tx, result_rx) = mpsc::sync_channel(1);

    {
        let mut pending = PENDING_LOGIN
            .lock()
            .map_err(|_| anyhow!("Не удалось сохранить состояние Discord-входа"))?;
        *pending = Some(PendingLogin {
            verifier,
            state: state.clone(),
            started: Instant::now(),
            result_tx,
        });
    }

    let mut authorize = Url::parse(AUTHORIZE_URL).context("Некорректный Discord authorize URL")?;
    {
        let mut query = authorize.query_pairs_mut();
        query.append_pair("client_id", DISCORD_CLIENT_ID.trim());
        query.append_pair("response_type", "code");
        query.append_pair("redirect_uri", REDIRECT_URI);
        query.append_pair("scope", "identify");
        query.append_pair("code_challenge", &challenge);
        query.append_pair("code_challenge_method", "S256");
        query.append_pair("state", &state);
    }

    if let Err(error) = open_browser(authorize.as_str()) {
        clear_pending_login();
        return Err(error);
    }

    wait_for_login_result(result_rx)
}

pub fn handle_deep_link_urls(urls: &[Url]) -> Option<Result<DiscordAuthStatus>> {
    for url in urls {
        if let Some(outcome) = try_handle_oauth_callback(url) {
            return Some(outcome);
        }
    }
    None
}

pub fn require_discord_minecraft_username() -> Result<String> {
    if !discord_configured() {
        bail!("Discord-вход не настроен в этой сборке лаунчера.");
    }
    let session = load_session_refreshed()?
        .ok_or_else(|| anyhow!("Сначала войди через Discord."))?;
    if !crate::launcher::valid_username(&session.minecraft_username) {
        bail!("Ник из Discord не подходит для Minecraft. Выйди и войди снова или смени display name.");
    }
    Ok(session.minecraft_username)
}

#[derive(Debug, PartialEq, Eq)]
enum OAuthCallbackKind {
    Denied { description: String },
    Authorized { code: String, state: String },
    Malformed,
}

fn classify_oauth_callback(url: &Url) -> Option<OAuthCallbackKind> {
    if url.scheme() != DEEP_LINK_SCHEME {
        return None;
    }
    if url.host_str() != Some("callback") {
        return None;
    }

    let params: std::collections::HashMap<_, _> = url.query_pairs().collect();
    if let Some(error) = params.get("error") {
        let description = params
            .get("error_description")
            .map(|value| value.as_ref())
            .unwrap_or(error.as_ref())
            .to_string();
        return Some(OAuthCallbackKind::Denied { description });
    }

    match (
        params.get("code").map(|value| value.as_ref().to_string()),
        params.get("state").map(|value| value.as_ref().to_string()),
    ) {
        (Some(code), Some(state)) if !code.is_empty() && !state.is_empty() => {
            Some(OAuthCallbackKind::Authorized { code, state })
        }
        _ => Some(OAuthCallbackKind::Malformed),
    }
}

fn try_handle_oauth_callback(url: &Url) -> Option<Result<DiscordAuthStatus>> {
    match classify_oauth_callback(url)? {
        OAuthCallbackKind::Denied { description } => {
            Some(finish_pending(Err(anyhow!("Discord отклонил вход: {description}"))))
        }
        OAuthCallbackKind::Authorized { code, state } => {
            Some(complete_oauth_exchange(code, state))
        }
        OAuthCallbackKind::Malformed => Some(finish_pending(Err(anyhow!(
            "Discord callback без code/state. Повтори вход."
        )))),
    }
}

fn complete_oauth_exchange(code: String, returned_state: String) -> Result<DiscordAuthStatus> {
    let pending = {
        let mut slot = PENDING_LOGIN
            .lock()
            .map_err(|_| anyhow!("Не удалось прочитать состояние Discord-входа"))?;
        slot.take()
    };
    let Some(pending) = pending else {
        bail!("Нет активного Discord-входа. Нажми «Войти» в лаунчере ещё раз.");
    };
    let outcome = if pending.started.elapsed() > LOGIN_TIMEOUT {
        Err(anyhow!("Время ожидания Discord-входа истекло. Повтори попытку."))
    } else if returned_state != pending.state {
        Err(anyhow!("Discord вернул неверный state. Повтори вход."))
    } else {
        finalize_login(&code, &pending.verifier)
    };
    match &outcome {
        Ok(status) => {
            let _ = pending.result_tx.send(Ok(status.clone()));
        }
        Err(error) => {
            let _ = pending.result_tx.send(Err(anyhow!("{error:#}")));
        }
    }
    outcome
}

fn finish_pending(result: Result<DiscordAuthStatus>) -> Result<DiscordAuthStatus> {
    let pending = {
        let mut slot = PENDING_LOGIN.lock().ok();
        slot.as_mut().and_then(|guard| guard.take())
    };
    if let Some(pending) = pending {
        match &result {
            Ok(status) => {
                let _ = pending.result_tx.send(Ok(status.clone()));
            }
            Err(error) => {
                let _ = pending.result_tx.send(Err(anyhow!("{error:#}")));
            }
        }
    }
    result
}

fn wait_for_login_result(result_rx: Receiver<Result<DiscordAuthStatus>>) -> Result<DiscordAuthStatus> {
    let deadline = Instant::now() + LOGIN_TIMEOUT;
    loop {
        let remaining = deadline.saturating_duration_since(Instant::now());
        if remaining.is_zero() {
            clear_pending_login();
            bail!("Время ожидания Discord-входа истекло. Повтори попытку.");
        }
        match result_rx.recv_timeout(remaining.min(Duration::from_millis(250))) {
            Ok(result) => {
                clear_pending_login();
                return result;
            }
            Err(mpsc::RecvTimeoutError::Timeout) => continue,
            Err(mpsc::RecvTimeoutError::Disconnected) => {
                clear_pending_login();
                bail!("Discord-вход прерван.");
            }
        }
    }
}

fn clear_pending_login() {
    if let Ok(mut pending) = PENDING_LOGIN.lock() {
        *pending = None;
    }
}

fn finalize_login(code: &str, verifier: &str) -> Result<DiscordAuthStatus> {
    let tokens = exchange_code(code, verifier)?;
    let user = fetch_discord_user(&tokens.access_token)?;
    let minecraft_username = minecraft_username_from_discord(&user);
    let expires_at = now_unix().saturating_add(tokens.expires_in.saturating_sub(60).max(60));

    let session = DiscordSessionFile {
        access_token: tokens.access_token,
        refresh_token: tokens.refresh_token.unwrap_or_default(),
        expires_at,
        discord_id: user.id,
        username: user.username,
        global_name: user.global_name,
        avatar: user.avatar,
        minecraft_username,
    };
    save_session(&session)?;
    Ok(status_from_session(&session))
}

fn empty_status(configured: bool) -> DiscordAuthStatus {
    DiscordAuthStatus {
        configured,
        logged_in: false,
        discord_id: None,
        username: None,
        global_name: None,
        avatar_url: None,
        minecraft_username: None,
    }
}

fn status_from_session(session: &DiscordSessionFile) -> DiscordAuthStatus {
    DiscordAuthStatus {
        configured: true,
        logged_in: true,
        discord_id: Some(session.discord_id.clone()),
        username: Some(session.username.clone()),
        global_name: session.global_name.clone(),
        avatar_url: Some(avatar_url(&session.discord_id, session.avatar.as_deref())),
        minecraft_username: Some(session.minecraft_username.clone()),
    }
}

fn avatar_url(discord_id: &str, avatar: Option<&str>) -> String {
    if let Some(hash) = avatar {
        let ext = if hash.starts_with("a_") { "gif" } else { "png" };
        return format!(
            "https://cdn.discordapp.com/avatars/{discord_id}/{hash}.{ext}?size=64"
        );
    }
    let index = discord_id
        .parse::<u64>()
        .map(|id| ((id >> 22) % 6) as u8)
        .unwrap_or(0);
    format!("https://cdn.discordapp.com/embed/avatars/{index}.png")
}

fn session_path() -> Result<PathBuf> {
    let local = std::env::var_os("LOCALAPPDATA")
        .map(PathBuf::from)
        .or_else(|| {
            std::env::var_os("USERPROFILE")
                .map(PathBuf::from)
                .map(|home| home.join("AppData").join("Local"))
        })
        .ok_or_else(|| anyhow!("Не удалось определить LOCALAPPDATA"))?;
    Ok(local.join("A-Project Launcher").join("discord-session.json"))
}

fn save_session(session: &DiscordSessionFile) -> Result<()> {
    let path = session_path()?;
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)
            .with_context(|| format!("Не удалось создать {}", parent.display()))?;
    }
    crate::launcher::write_json_atomic(&path, session)
}

fn load_session() -> Result<Option<DiscordSessionFile>> {
    let path = session_path()?;
    if !path.exists() {
        return Ok(None);
    }
    let raw = fs::read_to_string(&path)
        .with_context(|| format!("Не удалось прочитать {}", path.display()))?;
    let session = serde_json::from_str(&raw)
        .with_context(|| format!("Повреждена Discord-сессия {}", path.display()))?;
    Ok(Some(session))
}

fn load_session_refreshed() -> Result<Option<DiscordSessionFile>> {
    let Some(mut session) = load_session()? else {
        return Ok(None);
    };

    if session.expires_at <= now_unix() + 30 {
        if !try_refresh_session(&mut session)? {
            return Ok(None);
        }
    }

    match probe_discord_user(&session.access_token) {
        UserProbe::Valid(user) => {
            apply_user_to_session(&mut session, user);
            save_session(&session)?;
            Ok(Some(session))
        }
        UserProbe::Revoked => {
            if try_refresh_session(&mut session)? {
                let probe = probe_discord_user(&session.access_token);
                match post_refresh_probe_action(&probe) {
                    PostRefreshProbeAction::ApplyUser => {
                        if let UserProbe::Valid(user) = probe {
                            apply_user_to_session(&mut session, user);
                        }
                        save_session(&session)?;
                        Ok(Some(session))
                    }
                    PostRefreshProbeAction::KeepSession => {
                        save_session(&session)?;
                        Ok(Some(session))
                    }
                    PostRefreshProbeAction::Logout => {
                        let _ = logout_discord();
                        Ok(None)
                    }
                }
            } else {
                Ok(None)
            }
        }
        UserProbe::Transient(_) => Ok(Some(session)),
    }
}

fn try_refresh_session(session: &mut DiscordSessionFile) -> Result<bool> {
    if session.refresh_token.trim().is_empty() {
        let _ = logout_discord();
        return Ok(false);
    }
    match refresh_tokens(&session.refresh_token) {
        Ok(tokens) => {
            session.access_token = tokens.access_token;
            if let Some(refresh) = tokens.refresh_token {
                if !refresh.is_empty() {
                    session.refresh_token = refresh;
                }
            }
            session.expires_at =
                now_unix().saturating_add(tokens.expires_in.saturating_sub(60).max(60));
            save_session(session)?;
            Ok(true)
        }
        Err(_) => {
            let _ = logout_discord();
            Ok(false)
        }
    }
}

fn apply_user_to_session(session: &mut DiscordSessionFile, user: DiscordUser) {
    session.minecraft_username = minecraft_username_from_discord(&user);
    session.discord_id = user.id;
    session.username = user.username;
    session.global_name = user.global_name;
    session.avatar = user.avatar;
}

enum UserProbe {
    Valid(DiscordUser),
    Revoked,
    Transient(anyhow::Error),
}

fn probe_discord_user(access_token: &str) -> UserProbe {
    let client = match reqwest::blocking::Client::builder()
        .timeout(Duration::from_secs(15))
        .build()
    {
        Ok(client) => client,
        Err(error) => return UserProbe::Transient(error.into()),
    };
    let response = match client.get(USER_URL).bearer_auth(access_token).send() {
        Ok(response) => response,
        Err(error) => return UserProbe::Transient(error.into()),
    };
    let status = response.status();
    if status.as_u16() == 401 || status.as_u16() == 403 {
        return UserProbe::Revoked;
    }
    if !status.is_success() {
        return UserProbe::Transient(anyhow!("Discord /users/@me вернул HTTP {status}"));
    }
    match response.json::<DiscordUser>() {
        Ok(user) => UserProbe::Valid(user),
        Err(error) => UserProbe::Transient(error.into()),
    }
}

fn exchange_code(code: &str, verifier: &str) -> Result<TokenResponse> {
    let client = reqwest::blocking::Client::builder()
        .timeout(Duration::from_secs(30))
        .build()
        .context("Не удалось создать HTTP-клиент Discord")?;
    let response = client
        .post(TOKEN_URL)
        .header("Content-Type", "application/x-www-form-urlencoded")
        .form(&[
            ("client_id", DISCORD_CLIENT_ID.trim()),
            ("grant_type", "authorization_code"),
            ("code", code),
            ("redirect_uri", REDIRECT_URI),
            ("code_verifier", verifier),
        ])
        .send()
        .context("Не удалось обменять Discord code на token")?;
    parse_token_response(response)
}

fn refresh_tokens(refresh_token: &str) -> Result<TokenResponse> {
    let client = reqwest::blocking::Client::builder()
        .timeout(Duration::from_secs(30))
        .build()
        .context("Не удалось создать HTTP-клиент Discord")?;
    let response = client
        .post(TOKEN_URL)
        .header("Content-Type", "application/x-www-form-urlencoded")
        .form(&[
            ("client_id", DISCORD_CLIENT_ID.trim()),
            ("grant_type", "refresh_token"),
            ("refresh_token", refresh_token),
        ])
        .send()
        .context("Не удалось обновить Discord token")?;
    parse_token_response(response)
}

fn revoke_discord_token(token: &str, token_type_hint: &str) -> Result<()> {
    if token.trim().is_empty() || DISCORD_CLIENT_ID.trim().is_empty() {
        return Ok(());
    }
    let client = reqwest::blocking::Client::builder()
        .timeout(Duration::from_secs(15))
        .build()
        .context("Не удалось создать HTTP-клиент Discord revoke")?;
    let response = client
        .post(REVOKE_URL)
        .header("Content-Type", "application/x-www-form-urlencoded")
        .form(&[
            ("client_id", DISCORD_CLIENT_ID.trim()),
            ("token", token),
            ("token_type_hint", token_type_hint),
        ])
        .send()
        .context("Не удалось отозвать Discord token")?;
    let status = response.status();
    if !(status.is_success() || status.as_u16() == 401) {
        bail!("Discord revoke вернул HTTP {status}");
    }
    Ok(())
}

#[derive(Debug, PartialEq, Eq)]
enum PostRefreshProbeAction {
    ApplyUser,
    KeepSession,
    Logout,
}

fn post_refresh_probe_action(probe: &UserProbe) -> PostRefreshProbeAction {
    match probe {
        UserProbe::Valid(_) => PostRefreshProbeAction::ApplyUser,
        UserProbe::Transient(_) => PostRefreshProbeAction::KeepSession,
        UserProbe::Revoked => PostRefreshProbeAction::Logout,
    }
}

fn parse_token_response(response: reqwest::blocking::Response) -> Result<TokenResponse> {
    let status = response.status();
    let tokens = response
        .json::<TokenResponse>()
        .context("Некорректный ответ Discord token endpoint")?;
    if let Some(error) = tokens.error.as_deref() {
        let details = tokens
            .error_description
            .unwrap_or_else(|| error.to_string());
        bail!("Discord OAuth: {details}");
    }
    if !status.is_success() {
        bail!("Discord OAuth вернул HTTP {status}");
    }
    if tokens.access_token.trim().is_empty() {
        bail!("Discord не вернул access_token. Включи Public Client в настройках приложения.");
    }
    Ok(tokens)
}

fn fetch_discord_user(access_token: &str) -> Result<DiscordUser> {
    match probe_discord_user(access_token) {
        UserProbe::Valid(user) => Ok(user),
        UserProbe::Revoked => bail!("Доступ Discord отозван. Войди снова."),
        UserProbe::Transient(error) => Err(error).context("Не удалось запросить профиль Discord"),
    }
}

fn open_browser(url: &str) -> Result<()> {
    if !(url.starts_with("https://discord.com/") || url.starts_with("https://discordapp.com/")) {
        bail!("Разрешён только Discord OAuth URL");
    }
    if url.bytes().any(|byte| matches!(byte, b'"' | b'\n' | b'\r' | 0)) {
        bail!("OAuth URL содержит недопустимые символы");
    }
    Command::new("rundll32")
        .args(["url.dll,FileProtocolHandler", url])
        .spawn()
        .context("Не удалось открыть браузер для Discord")?;
    Ok(())
}

fn minecraft_username_from_discord(user: &DiscordUser) -> String {
    let source = user
        .global_name
        .as_deref()
        .filter(|value| !value.trim().is_empty())
        .unwrap_or(user.username.as_str());
    let mut cleaned: String = source
        .chars()
        .map(|ch| {
            if ch.is_ascii_alphanumeric() || ch == '_' {
                ch
            } else {
                '_'
            }
        })
        .collect();
    while cleaned.contains("__") {
        cleaned = cleaned.replace("__", "_");
    }
    let cleaned = cleaned.trim_matches('_').to_string();
    let mut nick = if cleaned.is_empty() {
        format!("User{}", &user.id[user.id.len().saturating_sub(4)..])
    } else {
        cleaned
    };
    if nick.len() > 16 {
        nick.truncate(16);
        nick = nick.trim_end_matches('_').to_string();
    }
    if nick.len() < 3 {
        let suffix = user
            .id
            .chars()
            .rev()
            .take(3)
            .collect::<String>()
            .chars()
            .rev()
            .collect::<String>();
        nick = format!("P{suffix}");
        if nick.len() > 16 {
            nick.truncate(16);
        }
    }
    nick
}

fn generate_code_verifier() -> String {
    let mut bytes = [0_u8; 32];
    OsRng.fill_bytes(&mut bytes);
    base64url_nopad(&bytes)
}

fn generate_state() -> String {
    let mut bytes = [0_u8; 16];
    OsRng.fill_bytes(&mut bytes);
    base64url_nopad(&bytes)
}

fn code_challenge_s256(verifier: &str) -> String {
    let digest = Sha256::digest(verifier.as_bytes());
    base64url_nopad(&digest)
}

fn base64url_nopad(data: &[u8]) -> String {
    const TABLE: &[u8] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789-_";
    let mut out = String::new();
    let mut index = 0;
    while index + 3 <= data.len() {
        let n = ((data[index] as u32) << 16)
            | ((data[index + 1] as u32) << 8)
            | (data[index + 2] as u32);
        out.push(TABLE[((n >> 18) & 63) as usize] as char);
        out.push(TABLE[((n >> 12) & 63) as usize] as char);
        out.push(TABLE[((n >> 6) & 63) as usize] as char);
        out.push(TABLE[(n & 63) as usize] as char);
        index += 3;
    }
    match data.len() - index {
        1 => {
            let n = (data[index] as u32) << 16;
            out.push(TABLE[((n >> 18) & 63) as usize] as char);
            out.push(TABLE[((n >> 12) & 63) as usize] as char);
        }
        2 => {
            let n = ((data[index] as u32) << 16) | ((data[index + 1] as u32) << 8);
            out.push(TABLE[((n >> 18) & 63) as usize] as char);
            out.push(TABLE[((n >> 12) & 63) as usize] as char);
            out.push(TABLE[((n >> 6) & 63) as usize] as char);
        }
        _ => {}
    }
    out
}

fn now_unix() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs()
}

#[cfg(test)]
mod tests {
    use super::*;
    use sha2::{Digest, Sha256};

    #[test]
    fn base64url_and_pkce_challenge_match_known_vector() {
        let verifier = "dBjftJeZ4CVP-mB92K27uhbUJU1p1r_wW1gFWFOEjXk";
        let challenge = code_challenge_s256(verifier);
        assert_eq!(challenge, "E9Melhoa2OwvFrEMTJguCHaoeK1t8URWbuGJSstw-cM");
        assert_eq!(base64url_nopad(&[0xfb, 0xff, 0xbf]), "-_-_");
    }

    #[test]
    fn minecraft_username_sanitizes_unicode_and_length() {
        let long = DiscordUser {
            id: "123456789012345678".to_string(),
            username: "short".to_string(),
            global_name: Some("Игрок Name!! With Spaces And Extra".to_string()),
            avatar: None,
        };
        let nick = minecraft_username_from_discord(&long);
        assert!(nick.len() <= 16);
        assert!(nick.chars().all(|ch| ch.is_ascii_alphanumeric() || ch == '_'));

        let empty_global = DiscordUser {
            id: "9999".to_string(),
            username: "ab".to_string(),
            global_name: Some("   ".to_string()),
            avatar: None,
        };
        let short_nick = minecraft_username_from_discord(&empty_global);
        assert!(short_nick.len() >= 3);
        assert!(short_nick.len() <= 16);
    }

    #[test]
    fn oauth_callback_classification_matrix() {
        assert!(classify_oauth_callback(&Url::parse("https://example.com/x").unwrap()).is_none());
        assert!(classify_oauth_callback(
            &Url::parse("a-project-launcher://other?code=1&state=2").unwrap()
        )
        .is_none());

        assert_eq!(
            classify_oauth_callback(
                &Url::parse("a-project-launcher://callback?error=access_denied&error_description=nope")
                    .unwrap()
            ),
            Some(OAuthCallbackKind::Denied {
                description: "nope".to_string()
            })
        );
        assert_eq!(
            classify_oauth_callback(
                &Url::parse("a-project-launcher://callback?code=abc&state=xyz").unwrap()
            ),
            Some(OAuthCallbackKind::Authorized {
                code: "abc".to_string(),
                state: "xyz".to_string()
            })
        );
        assert_eq!(
            classify_oauth_callback(&Url::parse("a-project-launcher://callback?code=abc").unwrap()),
            Some(OAuthCallbackKind::Malformed)
        );
    }

    #[test]
    fn post_refresh_transient_keeps_session_revoked_logs_out() {
        assert_eq!(
            post_refresh_probe_action(&UserProbe::Transient(anyhow!("network"))),
            PostRefreshProbeAction::KeepSession
        );
        assert_eq!(
            post_refresh_probe_action(&UserProbe::Revoked),
            PostRefreshProbeAction::Logout
        );
        assert_eq!(
            post_refresh_probe_action(&UserProbe::Valid(DiscordUser {
                id: "1".to_string(),
                username: "a".to_string(),
                global_name: None,
                avatar: None,
            })),
            PostRefreshProbeAction::ApplyUser
        );
    }

    #[test]
    fn pkce_digest_uses_sha256_bytes() {
        let verifier = "test-verifier";
        let digest = Sha256::digest(verifier.as_bytes());
        assert_eq!(code_challenge_s256(verifier), base64url_nopad(&digest));
    }

    #[test]
    fn avatar_url_uses_gif_for_animated_hash_and_default_index() {
        let animated = avatar_url("123", Some("a_deadbeef"));
        assert!(animated.contains("/avatars/123/a_deadbeef.gif"));
        let still = avatar_url("123", Some("deadbeef"));
        assert!(still.contains("/avatars/123/deadbeef.png"));
        let fallback = avatar_url("123456789012345678", None);
        assert!(fallback.contains("/embed/avatars/"));
        assert!(fallback.ends_with(".png"));
    }

    #[test]
    fn empty_status_and_session_status_shape() {
        let empty = empty_status(true);
        assert!(empty.configured);
        assert!(!empty.logged_in);
        assert!(empty.discord_id.is_none());

        let session = DiscordSessionFile {
            access_token: "a".into(),
            refresh_token: "r".into(),
            expires_at: 1,
            discord_id: "42".into(),
            username: "user".into(),
            global_name: Some("Display".into()),
            avatar: Some("hash".into()),
            minecraft_username: "User_Nick".into(),
        };
        let status = status_from_session(&session);
        assert!(status.logged_in);
        assert_eq!(status.discord_id.as_deref(), Some("42"));
        assert_eq!(status.minecraft_username.as_deref(), Some("User_Nick"));
        assert!(status.avatar_url.as_ref().unwrap().contains("/avatars/42/hash.png"));
    }

    #[test]
    fn minecraft_username_falls_back_to_id_suffix_when_empty() {
        let user = DiscordUser {
            id: "123456789".to_string(),
            username: "!!!".to_string(),
            global_name: Some("***".to_string()),
            avatar: None,
        };
        let nick = minecraft_username_from_discord(&user);
        assert!(nick.len() >= 3);
        assert!(nick.len() <= 16);
        assert!(nick.chars().all(|ch| ch.is_ascii_alphanumeric() || ch == '_'));
    }

    #[test]
    fn oauth_callback_ignores_wrong_scheme_host() {
        assert!(classify_oauth_callback(
            &Url::parse("http://a-project-launcher/callback?code=1&state=2").unwrap()
        )
        .is_none());
        assert_eq!(
            classify_oauth_callback(
                &Url::parse("a-project-launcher://callback?error=access_denied").unwrap()
            ),
            Some(OAuthCallbackKind::Denied {
                description: "access_denied".to_string()
            })
        );
    }

    #[test]
    fn deep_link_constants_match_protocol() {
        assert_eq!(DEEP_LINK_SCHEME, "a-project-launcher");
        assert_eq!(REDIRECT_URI, "a-project-launcher://callback");
    }

    #[test]
    fn open_browser_rejects_non_discord_and_unsafe_chars() {
        assert!(open_browser("https://evil.com/oauth").is_err());
        assert!(open_browser("http://discord.com/oauth").is_err());
        assert!(open_browser("https://discord.com/oauth\n").is_err());
    }

    #[test]
    fn generate_verifier_and_state_have_safe_charset() {
        let verifier = generate_code_verifier();
        let state = generate_state();
        assert!(verifier.len() >= 40);
        assert!(state.len() >= 20);
        assert!(verifier
            .chars()
            .all(|ch| ch.is_ascii_alphanumeric() || matches!(ch, '-' | '_')));
        assert!(state
            .chars()
            .all(|ch| ch.is_ascii_alphanumeric() || matches!(ch, '-' | '_')));
    }

    #[test]
    fn apply_user_to_session_refreshes_minecraft_username() {
        let mut session = DiscordSessionFile {
            access_token: "a".into(),
            refresh_token: "r".into(),
            expires_at: 1,
            discord_id: "1".into(),
            username: "old".into(),
            global_name: Some("Old Name".into()),
            avatar: None,
            minecraft_username: "Old_Name".into(),
        };
        apply_user_to_session(
            &mut session,
            DiscordUser {
                id: "1".into(),
                username: "newuser".into(),
                global_name: Some("New Nick!!".into()),
                avatar: Some("hash".into()),
            },
        );
        assert_eq!(session.username, "newuser");
        assert_eq!(session.global_name.as_deref(), Some("New Nick!!"));
        assert_eq!(session.avatar.as_deref(), Some("hash"));
        assert!(session
            .minecraft_username
            .chars()
            .all(|ch| ch.is_ascii_alphanumeric() || ch == '_'));
        assert_ne!(session.minecraft_username, "Old_Name");
    }
}
