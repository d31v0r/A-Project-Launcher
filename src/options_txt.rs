use anyhow::{Context, Result};
use std::fs;
use std::path::Path;

pub fn resource_pack_file_names_from_paths<'a>(
    paths: impl IntoIterator<Item = &'a str>,
) -> Vec<String> {
    let mut names = Vec::new();
    for path in paths {
        let normalized = path.replace('\\', "/");
        let Some(name) = normalized.strip_prefix("resourcepacks/") else {
            continue;
        };
        if name.is_empty() || name.contains('/') {
            continue;
        }
        if !names.iter().any(|entry| entry == name) {
            names.push(name.to_string());
        }
    }
    names
}

pub fn apply_enabled_resource_packs(game_dir: &Path, pack_file_names: &[String]) -> Result<()> {
    if pack_file_names.is_empty() {
        return Ok(());
    }
    fs::create_dir_all(game_dir).with_context(|| {
        format!(
            "Не удалось создать игровую папку {}",
            game_dir.display()
        )
    })?;
    let options_path = game_dir.join("options.txt");
    let existing = if options_path.is_file() {
        fs::read_to_string(&options_path).with_context(|| {
            format!("Не удалось прочитать {}", options_path.display())
        })?
    } else {
        String::new()
    };
    let next = with_enabled_resource_packs(&existing, pack_file_names);
    if next == existing {
        return Ok(());
    }
    write_options_atomic(&options_path, &next)
}

fn write_options_atomic(path: &Path, text: &str) -> Result<()> {
    let temp = path.with_extension("txt.tmp");
    fs::write(&temp, text.as_bytes())
        .with_context(|| format!("Не удалось записать {}", temp.display()))?;
    fs::rename(&temp, path)
        .with_context(|| format!("Не удалось сохранить {}", path.display()))?;
    Ok(())
}

pub(crate) fn with_enabled_resource_packs(options_text: &str, pack_file_names: &[String]) -> String {
    let mut packs = parse_resource_packs(options_text);
    if !packs.iter().any(|entry| entry == "vanilla") {
        packs.insert(0, "vanilla".to_string());
    }
    for name in pack_file_names {
        let id = format!("file/{name}");
        packs.retain(|entry| entry != &id);
        packs.push(id);
    }
    let value = serde_json::to_string(&packs).unwrap_or_else(|_| "[]".to_string());
    upsert_options_line(options_text, "resourcePacks", &value)
}

fn parse_resource_packs(options_text: &str) -> Vec<String> {
    options_line_value(options_text, "resourcePacks")
        .and_then(|raw| serde_json::from_str::<Vec<String>>(raw).ok())
        .unwrap_or_default()
}

fn options_line_value<'a>(options_text: &'a str, key: &str) -> Option<&'a str> {
    let prefix = format!("{key}:");
    options_text.lines().find_map(|line| {
        let trimmed = line.trim();
        trimmed.strip_prefix(&prefix)
    })
}

fn upsert_options_line(options_text: &str, key: &str, value: &str) -> String {
    let prefix = format!("{key}:");
    let replacement = format!("{key}:{value}");
    let mut replaced = false;
    let mut lines = Vec::new();
    for line in options_text.lines() {
        if line.trim().starts_with(&prefix) {
            lines.push(replacement.clone());
            replaced = true;
        } else {
            lines.push(line.to_string());
        }
    }
    if !replaced {
        if !lines.is_empty() && !lines.last().map(|line| line.is_empty()).unwrap_or(true) {
            // keep file shape
        }
        lines.push(replacement);
    }
    let mut body = lines.join("\n");
    if options_text.ends_with('\n') || body.is_empty() {
        if !body.ends_with('\n') {
            body.push('\n');
        }
    }
    body
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn extracts_resourcepack_file_names() {
        assert_eq!(
            resource_pack_file_names_from_paths([
                "mods/foo.jar",
                "resourcepacks/A-Project.zip",
                "resourcepacks/nested/bad.zip",
                "resourcepacks/A-Project.zip",
            ]),
            vec!["A-Project.zip".to_string()]
        );
    }

    #[test]
    fn enables_packs_on_top_of_vanilla() {
        let next = with_enabled_resource_packs("", &["pack.zip".into()]);
        assert!(next.contains(r#"resourcePacks:["vanilla","file/pack.zip"]"#));
    }

    #[test]
    fn reenables_disabled_managed_pack_and_keeps_user_pack() {
        let existing =
            "lang:ru_ru\nresourcePacks:[\"vanilla\",\"file/user.zip\"]\nfov:1.0\n";
        let next = with_enabled_resource_packs(existing, &["pack.zip".into()]);
        assert!(next.contains(r#"resourcePacks:["vanilla","file/user.zip","file/pack.zip"]"#));
        assert!(next.contains("lang:ru_ru"));
        assert!(next.contains("fov:1.0"));
    }

    #[test]
    fn moves_managed_pack_to_top_when_already_listed() {
        let existing = r#"resourcePacks:["vanilla","file/pack.zip","file/user.zip"]"#;
        let next = with_enabled_resource_packs(existing, &["pack.zip".into()]);
        assert_eq!(
            parse_resource_packs(&next),
            vec![
                "vanilla".to_string(),
                "file/user.zip".to_string(),
                "file/pack.zip".to_string()
            ]
        );
    }
}
