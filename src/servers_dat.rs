use anyhow::{anyhow, bail, Context, Result};
use serde::{Deserialize, Serialize};
use std::fs;
use std::path::Path;

pub const MAX_MANIFEST_SERVERS: usize = 16;
pub const MAX_SERVER_NAME_CHARS: usize = 64;
pub const MAX_SERVER_ADDRESS_CHARS: usize = 253;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ManifestServer {
    pub name: String,
    pub address: String,
    #[serde(default = "default_server_port")]
    pub port: u16,
}

fn default_server_port() -> u16 {
    25565
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
struct ServersRoot {
    #[serde(default)]
    servers: Vec<ServerNbt>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct ServerNbt {
    name: String,
    ip: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    icon: Option<String>,
    #[serde(
        rename = "acceptTextures",
        default,
        skip_serializing_if = "Option::is_none"
    )]
    accept_textures: Option<i8>,
}

pub fn validate_manifest_servers(servers: &[ManifestServer]) -> Result<()> {
    if servers.len() > MAX_MANIFEST_SERVERS {
        bail!("В манифесте слишком много серверов (максимум {MAX_MANIFEST_SERVERS}).");
    }
    let mut names = std::collections::HashSet::new();
    for server in servers {
        let name = server.name.trim();
        let address = server.address.trim();
        let name_chars = name.chars().count();
        if name.is_empty() || name_chars > MAX_SERVER_NAME_CHARS {
            bail!("Некорректное имя сервера в манифесте: {}", server.name);
        }
        if address.is_empty()
            || address.chars().count() > MAX_SERVER_ADDRESS_CHARS
            || address.chars().any(char::is_whitespace)
        {
            bail!("Некорректный адрес сервера в манифесте: {}", server.address);
        }
        if server.port == 0 {
            bail!("Некорректный порт сервера {}: {}", name, server.port);
        }
        if !names.insert(name.to_ascii_lowercase()) {
            bail!("В манифесте повторяется сервер {name}.");
        }
    }
    Ok(())
}

pub fn format_server_ip(address: &str, port: u16) -> String {
    let address = address.trim();
    if port == 25565 {
        address.to_string()
    } else {
        format!("{address}:{port}")
    }
}

pub fn merge_preset_servers(existing: &[ServerNbt], presets: &[ManifestServer]) -> Vec<ServerNbt> {
    let mut merged = existing.to_vec();
    for preset in presets {
        let name = preset.name.trim();
        let ip = format_server_ip(&preset.address, preset.port);
        if let Some(slot) = merged
            .iter_mut()
            .find(|entry| entry.name.trim().eq_ignore_ascii_case(name))
        {
            slot.name = name.to_string();
            slot.ip = ip;
        } else {
            merged.push(ServerNbt {
                name: name.to_string(),
                ip,
                icon: None,
                accept_textures: None,
            });
        }
    }
    merged
}

pub fn read_servers_dat(path: &Path) -> Result<Vec<ServerNbt>> {
    if !path.is_file() {
        return Ok(Vec::new());
    }
    let bytes = fs::read(path).with_context(|| format!("Не удалось прочитать {}", path.display()))?;
    if bytes.is_empty() {
        return Ok(Vec::new());
    }
    let root: ServersRoot = fastnbt::from_bytes(&bytes)
        .with_context(|| format!("Некорректный servers.dat: {}", path.display()))?;
    Ok(root.servers)
}

pub fn write_servers_dat(path: &Path, servers: &[ServerNbt]) -> Result<()> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)
            .with_context(|| format!("Не удалось создать {}", parent.display()))?;
    }
    let root = ServersRoot {
        servers: servers.to_vec(),
    };
    let bytes = fastnbt::to_bytes(&root).map_err(|error| anyhow!("Не удалось сериализовать servers.dat: {error}"))?;
    let temp = path.with_extension("dat.tmp");
    fs::write(&temp, &bytes).with_context(|| format!("Не удалось записать {}", temp.display()))?;
    fs::rename(&temp, path).with_context(|| format!("Не удалось сохранить {}", path.display()))?;
    Ok(())
}

pub fn apply_manifest_servers(game_dir: &Path, presets: &[ManifestServer]) -> Result<()> {
    if presets.is_empty() {
        return Ok(());
    }
    validate_manifest_servers(presets)?;
    let path = game_dir.join("servers.dat");
    let existing = match read_servers_dat(&path) {
        Ok(servers) => servers,
        Err(_) => Vec::new(),
    };
    let merged = merge_preset_servers(&existing, presets);
    write_servers_dat(&path, &merged)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{SystemTime, UNIX_EPOCH};

    fn sample_presets() -> Vec<ManifestServer> {
        vec![
            ManifestServer {
                name: "A-Project".into(),
                address: "play.example.com".into(),
                port: 25565,
            },
            ManifestServer {
                name: "A-Project Tech".into(),
                address: "tech.example.com".into(),
                port: 25566,
            },
        ]
    }

    #[test]
    fn format_ip_omits_default_port() {
        assert_eq!(format_server_ip("play.example.com", 25565), "play.example.com");
        assert_eq!(
            format_server_ip("tech.example.com", 25566),
            "tech.example.com:25566"
        );
    }

    #[test]
    fn merge_updates_presets_and_keeps_user_servers() {
        let existing = vec![
            ServerNbt {
                name: "A-Project".into(),
                ip: "old.example.com".into(),
                icon: None,
                accept_textures: None,
            },
            ServerNbt {
                name: "My SMP".into(),
                ip: "smp.local".into(),
                icon: None,
                accept_textures: None,
            },
        ];
        let merged = merge_preset_servers(&existing, &sample_presets());
        assert_eq!(merged.len(), 3);
        assert_eq!(merged[0].ip, "play.example.com");
        assert_eq!(merged[1].name, "My SMP");
        assert_eq!(merged[2].ip, "tech.example.com:25566");
    }

    #[test]
    fn servers_dat_roundtrip_on_disk() {
        let root = std::env::temp_dir().join(format!(
            "aproject-servers-{}",
            SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        fs::create_dir_all(&root).unwrap();
        let path = root.join("servers.dat");
        let presets = sample_presets();
        apply_manifest_servers(&root, &presets).unwrap();
        let loaded = read_servers_dat(&path).unwrap();
        assert_eq!(loaded.len(), 2);
        assert_eq!(loaded[0].name, "A-Project");
        assert_eq!(loaded[0].ip, "play.example.com");
        assert_eq!(loaded[1].ip, "tech.example.com:25566");

        let user_extra = vec![
            loaded[0].clone(),
            loaded[1].clone(),
            ServerNbt {
                name: "Friends".into(),
                ip: "friends.test".into(),
                icon: None,
                accept_textures: None,
            },
        ];
        write_servers_dat(&path, &user_extra).unwrap();
        apply_manifest_servers(
            &root,
            &[ManifestServer {
                name: "A-Project".into(),
                address: "new.example.com".into(),
                port: 25565,
            }],
        )
        .unwrap();
        let again = read_servers_dat(&path).unwrap();
        assert_eq!(again.len(), 3);
        assert_eq!(again[0].ip, "new.example.com");
        assert_eq!(again[2].name, "Friends");
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn validation_rejects_bad_entries() {
        assert!(validate_manifest_servers(&[ManifestServer {
            name: "".into(),
            address: "play.example.com".into(),
            port: 25565,
        }])
        .is_err());
        assert!(validate_manifest_servers(&[ManifestServer {
            name: "A".into(),
            address: "bad host".into(),
            port: 25565,
        }])
        .is_err());
        assert!(validate_manifest_servers(&[ManifestServer {
            name: "A".into(),
            address: "play.example.com".into(),
            port: 0,
        }])
        .is_err());
    }
}
