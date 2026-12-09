fn main() {
    println!("cargo:rerun-if-changed=tauri.conf.json");

    let conf_pubkey = read_updater_pubkey_from_conf().unwrap_or_default();

    for name in [
        "APROJECT_DISTRIBUTION_PUBLIC_KEY",
        "TAURI_UPDATER_PUBLIC_KEY",
        "TAURI_UPDATER_ENDPOINT",
        "APROJECT_DISCORD_CLIENT_ID",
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
        println!("cargo:rustc-env={name}={value}");
    }

    tauri_build::build()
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
