# A-Project Launcher 0.5.3

Windows x64 Minecraft launcher built with Rust + Tauri 2. UI is intentionally minimal.

Authentication is still **offline username-only** (temporary). Discord OAuth + ArcLight join-ticket is planned — see `docs/discord-auth-arclight.txt` and `docs/roadmap-plan.txt`. Until then the game server must allow offline-mode connections.

Admin operations (keys, news sync, release checklist): `docs/admin-runbook.txt`.

## What's included

- A remote build catalog (`catalog/index.json`) with multiple named profiles.
- Signed news feed (`news/index.json`) on the main screen; Discord → JSON via `tools/sync-discord-news.ps1` (bot token never ships in the client).
- Separate Minecraft version profiles and game directories for each build ID.
- Shared Minecraft `assets/` and `libraries/` storage across builds using Windows NTFS junctions; profile `versions/`, mods, configs, worlds and saves remain isolated.
- Per-build manifests defining Minecraft, Forge, Java and managed files.
- Incremental file synchronization by SHA-256.
- Safe cleanup: only previously managed files that still match their recorded hash are removed.
- Local modifications to files that need replacing are backed up under the build's `backups/` directory.
- Catalog, manifest and news caching for temporary network failures during startup/game launch. Manual refresh bypasses stale-cache fallback and reports remote errors clearly.
- Service page: local install status, diagnostics, open data/logs folders.
- Tauri updater integration with mandatory signed updates.
- Migration of the previous 0.3.x `minecraft/` and `instance/` folders into the `main` profile when possible. The old 0.3.x managed-mod list stored filenames but not hashes, so those legacy files are treated as unmanaged on first 0.4.x launch: this deliberately avoids deleting a file the player may have edited.
- The Forge installer compatibility fix: verify the vanilla version JSON is installed in the target instance, then create/validate `launcher_profiles.json` before running the Forge client installer. The same preflight is repeated immediately before the installer process starts.

## Build locally

Requirements:

- Windows 10/11 x64
- Rust stable **1.94 or newer** (required by the current Tauri updater documentation/dependency line)
- Microsoft C++ Build Tools, workload "Desktop development with C++"
- WebView2 Runtime

Install/update Rust:

```powershell
rustup update stable
rustup default stable
rustc --version
```

Build the development executable:

```powershell
cargo test --all-targets
cargo build --release
```

Output:

```text
target\release\a-project-launcher.exe
```

For a distributable, signed NSIS installer and updater bundle, install Tauri CLI and set the signing key environment variable:

```powershell
cargo install tauri-cli --version "^2" --locked
$env:TAURI_SIGNING_PRIVATE_KEY = Get-Content "$HOME\.tauri\a-project.key" -Raw
$env:TAURI_SIGNING_PRIVATE_KEY_PASSWORD = "YOUR_KEY_PASSWORD"
cargo tauri build --bundles nsis
```

The updater bundle and `.sig` are produced under `target\release\bundle\nsis\`. Do not distribute unsigned `cargo build` executables as automatic-update packages.

## First launch and settings

The launcher creates its data directory under:

```text
%LOCALAPPDATA%\A-Project Launcher\
```

The player interface contains the build selector, offline player name and Play button. Distribution and updater endpoints are publisher-controlled: the catalog URL is compiled into the launcher, while the updater endpoint is embedded by GitHub Actions. Neither address is editable in the player interface or read from legacy URL fields in `config.json`.

The Minecraft settings screen exposes the options that affect game startup:

- **Memory** — choose 2–12 GB in 1 GB steps. The launcher passes the selected maximum heap size to Java.
- **Window resolution** — optionally set a custom width and height. When disabled, Minecraft uses its normal window size.
- **Fullscreen** — start Minecraft in fullscreen mode.

The selected build ID and Minecraft settings are saved in `config.json` and restored at next launch.

## Distribution repository layout

The archive contains examples in `distribution/`. Create a separate public repository for game distribution, for example:

```text
A-Project-Distribution/
├── catalog/
│   └── index.json
├── news/
│   └── index.json
└── manifests/
    ├── main.json
    ├── technical.json
    └── experimental.json
```

Copy `distribution/catalog/index.example.json` to `catalog/index.json`, `distribution/news/index.example.json` to `news/index.json`, and the manifest examples to real JSON files. Replace `OWNER` and all placeholder hashes/URLs. The example manifests are templates only and will fail validation until every URL and SHA-256 is real. Sign every JSON (including news) with `tools/sign-distribution.ps1`.

Example catalog entry:

```json
{
  "id": "main",
  "name": "Основная сборка",
  "description": "Основной игровой профиль A-Project",
  "version": "1.0.0",
  "minecraft_version": "1.20.1",
  "forge_version": "47.4.29",
  "manifest_url": "https://raw.githubusercontent.com/OWNER/A-Project-Distribution/main/manifests/main.json",
  "recommended": true
}
```

The IDs must be unique and contain only ASCII letters, numbers, `_` or `-` (maximum 48 characters). The catalog schema version is currently `1`.

## Build manifest schema

Every build has its own manifest. Example:

```json
{
  "schema_version": 1,
  "id": "main",
  "name": "Основная сборка",
  "version": "1.0.0",
  "minecraft_version": "1.20.1",
  "loader": {
    "type": "forge",
    "version": "47.4.29"
  },
  "java_major": 17,
  "files": [
    {
      "path": "mods/example-mod.jar",
      "url": "https://github.com/OWNER/A-Project-Distribution/releases/download/main-1.0.0/example-mod.jar",
      "sha256": "64_HEX_CHARACTERS"
    },
    {
      "path": "config/example-mod.toml",
      "url": "https://github.com/OWNER/A-Project-Distribution/releases/download/main-1.0.0/example-mod.toml",
      "sha256": "64_HEX_CHARACTERS"
    }
  ]
}
```

Allowed managed roots are `mods/`, `config/`, `resourcepacks/`, `shaderpacks/`, `defaultconfigs/` and `scripts/`. `mods/` entries must be `.jar` files. Paths cannot be absolute or contain `..`, drive letters or backslashes. URLs must use HTTPS. Every SHA-256 must match the downloaded file.

Calculate a hash in PowerShell:

```powershell
(Get-FileHash .\example-mod.jar -Algorithm SHA256).Hash.ToLower()
```

The launcher skips files that already match. Files removed from a newer manifest are deleted only if their current hash still matches the previous launcher-managed hash. If a managed file was edited locally and the manifest now needs to replace it, a copy is saved under:

```text
%LOCALAPPDATA%\A-Project Launcher\instances\<build-id>\backups\local-changes-<timestamp>\
```

Each build has its own version profiles and game directory. Large immutable Minecraft data is shared:

```text
%LOCALAPPDATA%\A-Project Launcher\
├── shared\minecraft\
│   ├── assets\       # common asset indexes and objects
│   └── libraries\    # common Maven libraries and natives
├── instances\<build-id>\
│   ├── minecraft\
│   │   ├── assets\      # NTFS junction to shared\minecraft\assets
│   │   ├── libraries\   # NTFS junction to shared\minecraft\libraries
│   │   └── versions\    # isolated vanilla/Forge profiles
│   ├── game\            # isolated mods, config, saves and resourcepacks
│   ├── backups\         # local files backed up before replacement
│   └── managed-files.json
└── runtime-java17\      # Java runtimes shared by Java major version
```

On first use, existing per-build assets and libraries are copied into the shared store. Existing files are never overwritten if their contents differ: in that case, or when NTFS junctions are unavailable, that particular folder remains local to the build. This fallback preserves launchability and user data rather than risking a broken library or destructive migration.

## Distribution metadata signatures (0.5.0)

Starting with 0.5.0, remote catalogs and build manifests are **required** to have detached Ed25519 signatures. The launcher checks the signature over the exact downloaded JSON bytes before parsing the JSON and before using any manifest URL to download mods/configuration files. A modified JSON file, missing signature, wrong public key, or malformed signature stops synchronization.

The sidecar file names are derived from the JSON URL:

```text
catalog/index.json          -> catalog/index.json.sig
news/index.json             -> news/index.json.sig
manifests/main.json         -> manifests/main.json.sig
manifests/technical.json    -> manifests/technical.json.sig
```

The `.sig` file contains exactly 128 hexadecimal characters (64-byte Ed25519 signature) and an optional final newline. Do not reformat or re-save the JSON after signing: even harmless whitespace changes require a new signature.

### Generate a separate Distribution key pair

This is a **different key pair** from the Tauri updater signing key:

- `TAURI_UPDATER_PUBLIC_KEY` verifies signed launcher installers and updater metadata.
- `APROJECT_DISTRIBUTION_PUBLIC_KEY` verifies the game's catalog and manifests.
- `APROJECT_DISCORD_CLIENT_ID` enables Discord OAuth2 Public Client + PKCE login via deep link `a-project-launcher://callback` (optional; see `docs/discord-auth-arclight.txt`).

Generate the Distribution key once, locally, from the launcher source repository:

```powershell
.\tools\new-distribution-key.ps1
```

The helper creates:

```text
%USERPROFILE%\.aproject\distribution-ed25519.private
%USERPROFILE%\.aproject\distribution-ed25519.public
```

It prints the public key in hex. Add that 64-character value to the **launcher repository** (`d31v0r/A-Project-Launcher`) under **Settings → Secrets and variables → Actions → Variables**:

- Name: `APROJECT_DISTRIBUTION_PUBLIC_KEY`
- Value: the 64-character public key in hex

Do not put the private key in GitHub, any repository, a release asset, or chat. Keep it outside repositories and make a protected backup. Do not regenerate it after signing metadata; replacing the key requires a new launcher build containing the replacement public key and re-signing all Distribution JSON.

### Sign the current Distribution repository

Clone or update the game distribution repository locally so the files are current. First copy `distribution/.gitattributes` from this launcher source project into the root of the Distribution repository and commit it. It forces LF endings for JSON and `.sig` files; this is important because signatures are calculated over exact bytes and Windows Git line-ending conversion would otherwise invalidate them.

```powershell
git clone https://github.com/d31v0r/A-Project-Distribution.git
cd A-Project-Distribution
git pull origin main
# Copy distribution/.gitattributes from the launcher project into this repository root,
# then commit and push that file once before signing metadata.
```

From the launcher source repository, run the signing helper and point it at the local Distribution clone:

```powershell
.\tools\sign-distribution.ps1 -DistributionPath "C:\path\to\A-Project-Distribution"
```

The script signs `catalog/index.json`, every `manifests/*.json`, and `news/index.json` (required since 0.5.3; use `-AllowMissingNews` only for legacy Dist checkouts). It creates a `.sig` sidecar next to each JSON. Commit and push the JSON files with their matching `.sig` files together. The private key remains in `%USERPROFILE%\.aproject\`.

You can verify a signature locally with the helper executable:

```powershell
cargo build --release --bin aproject-distribution-sign
.\target\release\aproject-distribution-sign.exe verify "$HOME\.aproject\distribution-ed25519.public" "C:\path\to\A-Project-Distribution\catalog\index.json"
```

Repeat the verification command for every manifest JSON. The verifier derives the adjacent `.sig` path automatically.

### Update the signed Distribution later

Whenever you change any catalog, manifest, or news JSON:

1. Pull the latest Distribution repository.
2. Edit the JSON.
3. Run `tools/sign-distribution.ps1` again against the Distribution clone.
4. Commit both the changed `.json` and its new `.json.sig` sidecar.
5. Push both files together.

If you commit JSON without its matching signature, 0.5.0 launchers will reject that catalog/manifest and will not sync mods. During offline fallback, a previously cached signed document is accepted only after its signature is verified again.

The signing utility is a separate Rust binary (`aproject-distribution-sign`) and is not included in the Tauri launcher installer. It provides `keygen`, `sign` and `verify` commands; the private key is read from the path supplied to the command and is never compiled into the launcher.

## Launcher self-updater setup

The updater is wired into the UI and Rust backend. It uses Tauri's signed updater bundles. The public key is embedded at compile time from `TAURI_UPDATER_PUBLIC_KEY`; the release endpoint is embedded from `TAURI_UPDATER_ENDPOINT`. The GitHub release workflow sets the endpoint automatically to:

`https://github.com/<owner>/<repo>/releases/latest/download/latest.json`

The public key is not secret. The private signing key must never be committed, uploaded as a normal repository file, or sent in chat. Tauri checks update bundle signatures against the embedded public key; the Rust `UpdaterBuilder` overrides the empty static `pubkey` and `endpoints` values in `tauri.conf.json` at runtime.

### 1. Create the launcher source repository

Create a GitHub repository named `A-Project-Launcher` under the publisher account (for this setup, `d31v0r/A-Project-Launcher`). Upload the contents of this project archive to the repository root, including `.github/workflows/release.yml`. The repository can be public; no GitHub token is embedded in the application. Public repositories allow the app to download `latest.json` and release assets without authentication.

### 2. Generate a Tauri signing key pair once

Run in PowerShell from any folder after installing Tauri CLI:

```powershell
cargo install tauri-cli --version "^2" --locked
New-Item -ItemType Directory -Force "$HOME\.tauri" | Out-Null
cargo tauri signer generate -w "$HOME\.tauri\a-project.key"
```

The command creates a private key and a public key file (normally `a-project.key.pub`). Keep a secure offline backup of the private key. Do not regenerate the key for every release. If the private key is lost, existing installations cannot verify packages signed with a replacement key.

### 3. Add the public key as a repository variable

In the launcher repository open **Settings → Secrets and variables → Actions → Variables → New repository variable**:

- Name: `TAURI_UPDATER_PUBLIC_KEY`
- Value: the full contents of `$HOME\.tauri\a-project.key.pub` (public key only)

The public key is intentionally a repository variable, not a secret. The release workflow embeds it into the compiled launcher.

### 4. Add private signing material as Actions secrets

In **Settings → Secrets and variables → Actions → Secrets → New repository secret**, add:

- `TAURI_SIGNING_PRIVATE_KEY` — the full contents of `$HOME\.tauri\a-project.key` (private key).
- `TAURI_SIGNING_PRIVATE_KEY_PASSWORD` — the password used when generating the key. If the key has no password, add an empty value if GitHub allows it; otherwise omit this secret.

Never put either private value in `Cargo.toml`, `tauri.conf.json`, source code, the Distribution repository, or this chat.

### 5. Publish the first updater-enabled release

An installation that predates the Tauri updater public key cannot update itself to the first signed build. If the signed `v0.4.5` setup has not been installed yet, install the first successful signed NSIS release manually from GitHub Releases. Once a signed updater-enabled build is installed, subsequent signed releases can be installed in-app.

The `.github/workflows/release.yml` workflow runs on tags matching `v*`. It validates the public key and private signing secret, runs `cargo test --all-targets`, builds the signed NSIS bundle, uploads the installer and signature, and asks `tauri-apps/tauri-action` to publish `latest.json`. `TAURI_UPDATER_ENDPOINT` is set automatically from `github.repository`; there is no need to type a placeholder URL into the app.

For each future release:

1. Update the version in both `Cargo.toml` and `tauri.conf.json` to the same SemVer.
2. Update `CHANGELOG.md`.
3. Commit and push the changes.
4. Create and push a matching tag, for example:

```powershell
git tag v0.5.3
git push origin v0.5.3
```

5. Wait for the **Publish signed A-Project Launcher** workflow to complete. Confirm the GitHub Release contains the NSIS installer, its `.sig`, and `latest.json`.
6. Launch the currently installed signed version and use **Settings → Проверить обновления**. The app should offer the newer release.

Do not distribute a loose EXE produced by `cargo build --release` as the auto-update bootstrap. Install the NSIS setup generated by the signed release workflow.

## Compatibility and limitations in 0.5.3

- Windows x64 only.
- Offline username authentication only (temporary until Discord + ArcLight gate).
- Forge is currently the only supported loader.
- The default profile remains Minecraft 1.20.1 / Forge 47.4.29.
- Remote catalog, manifest and news URLs must be public HTTPS endpoints; this version does not implement GitHub token/private repository access.
- Catalogs, manifests and news are fetched over HTTPS and must have valid Ed25519 detached signatures (`.sig` sidecars). The launcher verifies the signature over the exact downloaded JSON bytes before parsing, using the embedded `APROJECT_DISTRIBUTION_PUBLIC_KEY`. Signed raw JSON and signatures are cached and re-verified during offline fallback. HTTPS-to-HTTP redirects are rejected; downloaded game files are SHA-256 checked against the manifest.
- App self-update is integrated in signed release builds. Do not change the updater key pair without a migration plan — mismatched keys break in-app updates.
- «Лаунчер-only» сервер без ArcLight join-ticket пока не обеспечен: offline-вход на сервере остаётся дырой до auth MVP.

## Forge installation preflight in 0.4.1

Before running the Forge installer, the launcher now verifies that the exact vanilla version JSON exists at `instances/<build-id>/minecraft/versions/<minecraft-version>/<minecraft-version>.json` and that `mc-launcher-core` can load it. It then ensures the standard `launcher_profiles.json` file exists in that same target directory. This matches the Forge client installer's preflight check, which accepts `launcher_profiles.json` or `launcher_profiles_microsoft_store.json`. If the vanilla profile is missing, Forge is not started and the error shows the exact expected path.

The previous 0.3.x managed-mod state recorded only filenames, not their hashes. During migration those files are therefore not automatically adopted as managed files. This is intentional: the launcher cannot reliably distinguish the original JAR from a player-edited JAR. Existing files are backed up if a new manifest later needs to replace them; old files absent from the first new manifest are left in place for manual review.


## Installation diagnostics

After attempting to install or launch a build, you can run the included PowerShell check from the project folder:

```powershell
.\diagnostics\verify-install.ps1 -BuildId main -MinecraftVersion 1.20.1 -ForgeVersion 47.4.29 -JavaMajor 17
```

It checks the Java executable, vanilla and Forge version JSON files, installer JAR, launcher profile file, Forge libraries directory, and instance game directory. It does not modify or delete game files. If a check fails, include the output and `%LOCALAPPDATA%\A-Project Launcher\logs\forge-installer.log` when reporting the issue.


## Обновление каталога и манифестов в 0.4.2

Кнопка «Обновить список» выполняет новый HTTPS-запрос каталога с уникальным `_a_project_refresh` query-параметром и заголовками `Cache-Control: no-cache, no-store` / `Pragma: no-cache`. Аналогичный механизм используется для манифестов сборок. Это помогает получать свежие данные GitHub Raw вместо промежуточной CDN-копии.

## Принудительное обновление каталога в 0.4.3

При ручном нажатии «Обновить список» лаунчер запрещает fallback на `catalog-cache.json`. Если GitHub недоступен, приложение сохраняет последний отображённый каталог, показывает ошибку и не сообщает об успешном обновлении. При успешном запросе уведомление показывает версию выбранной сборки. При старте и запуске игры локальный кэш по-прежнему может использоваться при временном отсутствии сети.


## 0.4.2: обновление каталога и манифестов

При загрузке каталога и манифеста лаунчер добавляет уникальный `_a_project_refresh` query-параметр и отправляет заголовки `Cache-Control: no-cache, no-store` и `Pragma: no-cache`. Это снижает вероятность получить устаревшее содержимое из CDN-кэша GitHub Raw при ручном обновлении списка сборок.
