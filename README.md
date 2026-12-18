# A-Project Launcher

Windows x64 Minecraft launcher for the A-Project network. Built with **Rust** and **Tauri 2**. UI stays minimal on purpose.

**Current version:** `0.5.30`  
**License:** [MIT](LICENSE)  
**Homepage:** [codexdev.ru](https://codexdev.ru)  
**Related repos:** [A-Project-Distribution](https://github.com/d31v0r/A-Project-Distribution) · [A-Project-Admin](https://github.com/d31v0r/A-Project-Admin)

## What it does

- Pulls a remote **build catalog** (`catalog/index.json`) with multiple named profiles.
- Shows a signed **news** feed (`news/index.json`) on the home screen.
- Installs and launches curated Minecraft + modloader builds from signed manifests.
- Syncs managed files (mods, configs, packs, scripts) by **SHA-256**.
- Shares Minecraft `assets/` and `libraries/` across builds via NTFS junctions; each build keeps its own versions, mods, configs, worlds, and saves.
- Authenticates players with **Discord OAuth2** (Public Client + PKCE) when `APROJECT_DISCORD_CLIENT_ID` is baked in at build time.
- Self-updates through Tauri’s signed updater (NSIS + `.sig` + `latest.json`).

## Ecosystem

| Repository | Role |
|---|---|
| **A-Project-Launcher** (this repo) | Desktop app, signing tools, CI release workflow |
| **A-Project-Distribution** | Public catalog, manifests, news JSON + Ed25519 `.sig` sidecars + Release assets |
| **A-Project-Admin** | Static browser editor that packs JSON + files into a ZIP (does not publish) |

Trust model:

1. **Launcher updates** are verified with the Tauri updater public key (`TAURI_UPDATER_PUBLIC_KEY`).
2. **Game metadata** (catalog / manifests / news) is verified with a separate Ed25519 public key (`APROJECT_DISTRIBUTION_PUBLIC_KEY`).
3. **Mod/config blobs** are downloaded over HTTPS and checked against SHA-256 in the signed manifest.
4. **Server access** for subscribers is enforced by **Discord2FA** on the game server — not by the EXE alone.

## Features in detail

### Builds and loaders

Catalog schema **v2** describes each build with:

```json
"loader": { "type": "forge", "version": "47.4.29" }
```

Schema **v1** catalogs that still use `forge_version` are accepted and normalized to `loader.type = forge`.  
Known loader types: `forge`, `neoforge`, `fabric`. **Install is implemented for Forge only today**; NeoForge/Fabric entries are recognized and rejected cleanly at Play time until installers land.

### Discord login

When Discord is configured at compile time:

- Login uses OAuth2 **Public Client + PKCE**.
- Callback deep link: `a-project-launcher://callback`.
- Avatar and display name come from Discord; Minecraft username is derived for offline-mode servers.
- Logout revokes the token where possible and clears the local session.
- Without Discord configuration the launcher can still run in a developer-oriented username mode (not for production gatekeeping).

Operational notes for Discord2FA live in `docs/discord-auth-arclight.txt`.

### Safe file sync

- Only previously managed files whose on-disk hash still matches the recorded hash are removed when dropped from a newer manifest.
- If a managed file was edited locally and must be replaced, a copy is saved under the build’s `backups/` folder.
- Catalog / manifest / news responses are cached for temporary outages. Manual refresh bypasses stale-cache fallback and surfaces remote errors.

### Diagnostics

- Install checks: `diagnostics/verify-install.ps1`.
- Admin runbook: `docs/admin-runbook.txt`.

## Requirements (local build)

- Windows 10/11 x64
- Rust stable **1.94+**
- Microsoft C++ Build Tools (Desktop development with C++)
- WebView2 Runtime

```powershell
rustup update stable
rustup default stable
rustc --version

cargo test --all-targets
cargo build --release
```

Output: `target\release\a-project-launcher.exe`

### Signed NSIS / updater bundle

```powershell
cargo install tauri-cli --version "^2" --locked
$env:TAURI_SIGNING_PRIVATE_KEY = Get-Content "$HOME\.tauri\a-project.key" -Raw
$env:TAURI_SIGNING_PRIVATE_KEY_PASSWORD = "YOUR_KEY_PASSWORD"
cargo tauri build --bundles nsis
```

Do **not** ship unsigned `cargo build` EXEs as auto-update packages.

## Data layout

```text
%LOCALAPPDATA%\A-Project Launcher\
├── shared\minecraft\
│   ├── assets\
│   └── libraries\
├── instances\<build-id>\
│   ├── minecraft\          # versions + junctions to shared assets/libraries
│   ├── game\               # mods, config, saves, resourcepacks, …
│   ├── backups\
│   └── managed-files.json
├── runtime-java17\
├── discord-session.json    # when Discord auth is enabled
├── config.json
└── logs\
```

## Player settings

- Memory: 2–12 GB (1 GB steps) → Java `-Xmx`
- Optional window width/height
- Fullscreen toggle
- Selected build ID + settings persist in `config.json`

Catalog and updater endpoints are **publisher-controlled** (compiled / CI-embedded). Players cannot point the client at an arbitrary catalog URL.

## Distribution metadata (catalog & manifests)

Live examples and signing rules: see [A-Project-Distribution](https://github.com/d31v0r/A-Project-Distribution). Templates also exist under `distribution/` in this repo.

### Catalog entry (schema 2)

```json
{
  "id": "main",
  "name": "Main build",
  "description": "Primary A-Project profile",
  "version": "1.0.0",
  "minecraft_version": "1.20.1",
  "loader": {
    "type": "forge",
    "version": "47.4.29"
  },
  "manifest_url": "https://raw.githubusercontent.com/OWNER/A-Project-Distribution/main/manifests/main.json",
  "recommended": true
}
```

IDs: unique, ASCII letters/digits/`_`/`-`, max 48 characters.

### Manifest

```json
{
  "schema_version": 1,
  "id": "main",
  "name": "Main build",
  "version": "1.0.0",
  "minecraft_version": "1.20.1",
  "loader": { "type": "forge", "version": "47.4.29" },
  "java_major": 17,
  "servers": [
    { "name": "A-Project", "address": "play.example.com", "port": 25565 }
  ],
  "files": [
    {
      "path": "mods/example-mod.jar",
      "url": "https://github.com/OWNER/A-Project-Distribution/releases/download/main-1.0.0/example-mod.jar",
      "sha256": "64_HEX_CHARACTERS"
    }
  ]
}
```

Optional `servers` (max 16) are merged into the instance `servers.dat` by name on each launch sync; user-added servers are kept.  
Allowed managed roots: `mods/`, `config/`, `resourcepacks/`, `shaderpacks/`, `defaultconfigs/`, `scripts/`.  
`mods/` entries must be `.jar`. Paths cannot be absolute or contain `..`, drive letters, or backslashes. URLs must be HTTPS.

```powershell
(Get-FileHash .\example-mod.jar -Algorithm SHA256).Hash.ToLower()
```

### Ed25519 signatures (required since 0.5.0)

Every remote JSON must have a sibling `.sig` (128 hex characters = 64-byte Ed25519 signature) over the **exact** JSON bytes:

```text
catalog/index.json       → catalog/index.json.sig
news/index.json          → news/index.json.sig
manifests/main.json      → manifests/main.json.sig
```

Generate a **Distribution** key pair (separate from the Tauri updater key):

```powershell
.\tools\new-distribution-key.ps1
```

Keys land in `%USERPROFILE%\.aproject\`. Put the 64-char public hex into the launcher repo Actions variable `APROJECT_DISTRIBUTION_PUBLIC_KEY`. Never commit the private key.

Sign a local Distribution clone:

```powershell
.\tools\sign-distribution.ps1 -DistributionPath "C:\path\to\A-Project-Distribution"
```

Verify:

```powershell
cargo build --release --bin aproject-distribution-sign --features distribution-tools
.\target\release\aproject-distribution-sign.exe verify "$HOME\.aproject\distribution-ed25519.public" "C:\path\to\A-Project-Distribution\catalog\index.json"
```

Copy `distribution/.gitattributes` into the Distribution repo root so JSON/`.sig` stay LF — signatures are byte-exact.

## GitHub Actions release (updater)

Tag `v*` → workflow builds signed NSIS, uploads installer + `.sig`, publishes `latest.json`.

Repository **variables**:

| Name | Purpose |
|---|---|
| `TAURI_UPDATER_PUBLIC_KEY` | Embedded updater pubkey |
| `APROJECT_DISTRIBUTION_PUBLIC_KEY` | Embedded Distribution Ed25519 pubkey |
| `APROJECT_DISCORD_CLIENT_ID` | Discord OAuth2 Public Client ID. Required on tag releases; PR builds still pass if it is empty. |
| `APROJECT_CATALOG_URL` | Signed builds catalog HTTPS URL (fallback: Distribution `catalog/index.json`) |
| `APROJECT_NEWS_URL` | Signed news feed HTTPS URL (fallback: Distribution `news/index.json`) |
| `APROJECT_DISCORD_INVITE_URL` | Rich Presence / branding Discord invite |
| `APROJECT_DEVELOPER_URL` | Developer site URL for sidebar / Presence |
| `APROJECT_DEFAULT_MINECRAFT_VERSION` | Fallback Minecraft version when catalog omits it |
| `APROJECT_DEFAULT_FORGE_VERSION` | Fallback Forge version when catalog omits it |

Repository **secrets**:

| Name | Purpose |
|---|---|
| `TAURI_SIGNING_PRIVATE_KEY` | Tauri signer private key |
| `TAURI_SIGNING_PRIVATE_KEY_PASSWORD` | Key password (empty if none) |

Release checklist:

1. Bump the same SemVer in `Cargo.toml` and `tauri.conf.json`.
2. Update `CHANGELOG.md`.
3. Commit, push, tag (`v0.5.30`), push the tag.
4. Confirm the Release has NSIS + `.sig` + `latest.json`.
5. In an already-signed install: **Settings → Check for updates**.

First-time installs that predate the updater key cannot auto-update; install that first signed NSIS manually.

## Compatibility and limits

- Windows x64 only.
- Forge install path is the only fully supported loader today.
- Default profile target remains Minecraft **1.20.1** / Forge **47.4.29** / Java **17**.
- Catalog, manifests, and news must be public HTTPS; no private-repo token flow in the client.
- HTTPS→HTTP redirects are rejected.
- Replacing either signing key pair without a migration plan bricks existing clients for that trust domain.
- Server-side Discord2FA (`forceLink`) is required for a real subscriber gate; the launcher alone is not enough.

## Diagnostics

```powershell
.\diagnostics\verify-install.ps1 -BuildId main -MinecraftVersion 1.20.1 -ForgeVersion 47.4.29 -JavaMajor 17
```

Include that output plus `%LOCALAPPDATA%\A-Project Launcher\logs\forge-installer.log` when reporting install failures.

## Tools worth knowing

| Path | Purpose |
|---|---|
| `tools/new-distribution-key.ps1` | Create Distribution Ed25519 keypair |
| `tools/sign-distribution.ps1` | Sign catalog / manifests / news |
| `tools/sync-discord-news.ps1` | Pull Discord channel → signed `news/index.json` |
| `src/bin/aproject-distribution-sign.rs` | `keygen` / `sign` / `verify` CLI (`distribution-tools` feature) |

## License

MIT — see [LICENSE](LICENSE). Copyright (c) 2026 codexdev.ru.
