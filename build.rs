fn main() {
    println!("cargo:rerun-if-changed=tauri.conf.json");

    let conf_pubkey = read_updater_pubkey_from_conf().unwrap_or_default();

    for name in [
        "APROJECT_DISTRIBUTION_PUBLIC_KEY",
        "TAURI_UPDATER_PUBLIC_KEY",
        "TAURI_UPDATER_ENDPOINT",
        "APROJECT_DISCORD_CLIENT_ID",
        "APROJECT_CATALOG_URL",
        "APROJECT_NEWS_URL",
        "APROJECT_DISCORD_INVITE_URL",
        "APROJECT_DEVELOPER_URL",
        "APROJECT_DEFAULT_MINECRAFT_VERSION",
        "APROJECT_DEFAULT_FORGE_VERSION",
    ] {
        println!("cargo:rerun-if-env-changed={name}");

        let mut value = std::env::var(name).unwrap_or_default();
        if name == "TAURI_UPDATER_PUBLIC_KEY" {
            let trimmed = value.trim();
            if trimmed.is_empty() {
                value = conf_pubkey.clone();
            } else if !conf_pubkey.is_empty() && trimmed != conf_pubkey.trim() {
                panic!(
                    "TAURI_UPDATER_PUBLIC_KEY env does not match tauri.conf.json plugins.updater.pubkey"
                );
            }
        }
        if name == "APROJECT_DISTRIBUTION_PUBLIC_KEY" {
            let trimmed = value.trim();
            if !trimmed.is_empty()
                && (trimmed.len() != 64 || !trimmed.bytes().all(|byte| byte.is_ascii_hexdigit()))
            {
                panic!(
                    "APROJECT_DISTRIBUTION_PUBLIC_KEY must be exactly 64 hex characters when set"
                );
            }
            value = trimmed.to_string();
        }
        value = embed_or_default(name, value.trim());
        println!("cargo:rustc-env={name}={value}");
    }

    tauri_build::build()
}

fn embed_or_default(name: &str, value: &str) -> String {
    if !value.is_empty() {
        return value.to_string();
    }
    match name {
        "APROJECT_CATALOG_URL" => {
            "https://raw.githubusercontent.com/d31v0r/A-Project-Distribution/main/catalog/index.json"
                .to_string()
        }
        "APROJECT_NEWS_URL" => {
            "https://raw.githubusercontent.com/d31v0r/A-Project-Distribution/main/news/index.json"
                .to_string()
        }
        "APROJECT_DISCORD_INVITE_URL" => "https://discord.gg/89zsuepPN".to_string(),
        "APROJECT_DEVELOPER_URL" => "https://codexdev.ru".to_string(),
        "APROJECT_DEFAULT_MINECRAFT_VERSION" => "1.20.1".to_string(),
        "APROJECT_DEFAULT_FORGE_VERSION" => "47.4.29".to_string(),
        _ => String::new(),
    }
}

fn read_updater_pubkey_from_conf() -> Option<String> {
    let raw = std::fs::read_to_string("tauri.conf.json").ok()?;
    let marker = "\"pubkey\"";
    let start = raw.find(marker)? + marker.len();
    let after = raw.get(start..)?;
    let value_start = after.find('"')? + 1;
    let value = after.get(value_start..)?;
    let value_end = value.find('"')?;
    Some(value[..value_end].to_string())
}
