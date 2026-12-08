# Changelog

## 0.5.1

- Главный экран: обзор выбранной сборки вместо пустого блока новостей.
- Страница «Сервис»: локальные статусы сборок, диагностика установки, открытие папок и журналов, копирование отчёта.
- Навигация: раздел Сервис и горячие клавиши 1–4.
- В настройках снова отображается путь к папке данных.
- Журнал запуска автоматически раскрывается при ошибке.
- Подписанный updater продолжается с ключами 0.5.0.

## 0.5.0

- Runtime hardening: проверка Forge installer, Java runtime, атомарная запись и quarantine повреждённого managed-files.json.
- Обязательные Ed25519-подписи Distribution-каталога и манифестов.
- Design v3 UI: Игра / Моды / Настройки, список модов без URL/хэшей.
- Signed NSIS + Tauri updater (`latest.json`).

## Design v3

- Removed the settings shortcut from the main launch screen. Settings are available only in the left navigation.
- Added the Mods page, with a filterable list of `mods/*.jar` files declared by the selected build manifest.
- Added a read-only `get_build_mods` Rust/Tauri command. It uses the launcher's existing catalog, signed-manifest loading and manifest validation path.
- The frontend receives display names and filenames only. It does not receive mod download URLs or SHA-256 values.
- Retained Minecraft RAM, resolution and fullscreen controls, updater checks, launch progress, errors and activity log.
- Matched the UI accent color to the gold/orange A-Project icon.
- Set the initial window to 820x520 with a 700x460 minimum.
