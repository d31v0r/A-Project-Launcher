# Changelog

## 0.5.0

- Share Minecraft assets and Maven libraries between build profiles through Windows NTFS junctions while keeping version profiles and game data isolated.
- Migrate existing per-profile assets/libraries without overwriting byte-different files; keep a profile-local folder when a safe merge or junction is not possible.
- Require detached Ed25519 signatures for remote build catalogs and manifests.
- Verify exact JSON bytes before parsing metadata or downloading any managed files.
- Cache signed raw metadata and re-verify signatures before offline fallback.
- Add a separate Distribution key-generation/sign/verify utility; private signing keys stay outside the launcher and repositories.
- Add GitHub Actions injection and validation for the Distribution public key.
- Keep Tauri updater signing keys separate from Distribution metadata signing keys.

## 0.4.4

- Embed the Tauri updater public key at compile time from the `TAURI_UPDATER_PUBLIC_KEY` GitHub Actions variable.
- Embed the GitHub Releases `latest.json` endpoint at compile time from `TAURI_UPDATER_ENDPOINT`.
- Make an existing installation with an empty updater setting fall back to the compiled publisher endpoint.
- Validate updater public/private signing configuration before creating a release.
- Keep private signing material exclusively in GitHub Actions secrets.
- Document the one-time 0.4.4 bootstrap install for existing 0.4.3 users.



## 0.4.3
- Manual “Обновить список” now forces a fresh remote catalog request and does not silently fall back to stale disk cache.
- If remote refresh fails, the last loaded catalog remains visible and the actual fetch error is written to the journal.
- Successful refresh toast displays the selected build version, making catalog version changes obvious.
- Saving settings performs a strict catalog refresh so invalid URLs are not silently masked by cache.

# Changelog

## 0.4.2
- Каталог сборок и манифесты запрашиваются с cache-busting query-параметром.
- Для обновления метаданных добавлены HTTP-заголовки Cache-Control и Pragma no-cache.
- Исправлено поведение, при котором CDN-кэш мог вернуть старое описание сборки после нажатия «Обновить список».

# Changelog

## 0.4.1

- Verify the vanilla Minecraft version JSON exists in the selected instance and can be loaded before invoking Forge.
- Re-check/create `launcher_profiles.json` at the Forge installer boundary, before spawning Java.
- Add tests for default Forge launcher-profile creation, preserving existing profiles, and copying the Microsoft Store profile file.
- Preserve legacy 0.3.x mod JARs as unmanaged on migration because the old state stored filenames but no hashes; this avoids treating a user-edited file as pristine launcher-managed content.
- Require remote catalog entries to specify a build version, Minecraft version, Forge version, and dedicated manifest URL.
- Reject catalog/manifest version disagreements.
- Reject HTTPS downloads that redirect to plain HTTP.
- Leave publisher-specific GitHub URLs and updater keys empty by default instead of storing placeholder endpoints in user config.
- Add a Windows install-diagnostics PowerShell script.
- Run Rust tests in GitHub Actions before building executables or release bundles.
