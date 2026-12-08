# Design v3

- Removed the settings shortcut from the main launch screen. Settings are available only in the left navigation.
- Added the Mods page, with a filterable list of `mods/*.jar` files declared by the selected build manifest.
- Added a read-only `get_build_mods` Rust/Tauri command. It uses the launcher's existing catalog, signed-manifest loading and manifest validation path.
- The frontend receives display names and filenames only. It does not receive mod download URLs or SHA-256 values.
- Retained Minecraft RAM, resolution and fullscreen controls, updater checks, launch progress, errors and activity log.
- Matched the UI accent color to the gold/orange A-Project icon.
- Set the initial window to 820x520 with a 700x460 minimum.
