# Changelog

## Unreleased

## 0.5.28

- UI: убрана дублирующая строка `ник · …` под Discord-именем на главном экране.

## 0.5.27

- UI: при старте модалка «Вышла новая версия» с кнопками Обновить / Позже (не блокирует игру).

## 0.5.26

- Сборки: при старте лаунчера и перед запуском игры принудительно обновляются каталог/манифест (кэш только если сеть недоступна).

## 0.5.25

- UI: новогодний логотип (иконка окна / tray / auth).
- UI: новый фон главного экрана (`minecraft-mods-back.webp`).
- Сборки: пресеты серверов из манифеста → `servers.dat` (merge по имени, пользовательские записи сохраняются); в examples — заглушки.
- Прогресс: полоса загрузки модов/файлов только вперёд (high-water в Rust и UI).

## 0.5.24

- UI: IPC с сетью/диском уведён с main thread (`async` + `spawn_blocking`) — окно больше не «Не отвечает» при фокусе/перетаскивании.
- Discord: refresh сессии на focus с debounce 15 с.

## 0.5.23

- UI: заголовки «A-Project» на Golos Text — `j` читается как `j`, не как `i`.

## 0.5.22

- UI: хвост буквы `j` в заголовках Unbounded больше не обрезается.
- Прогресс: в сообщении установки показывается процент; байтовый прогресс при скачивании Java/Forge/модов.
- Настройки: выделенная память автосохраняется (debounce), как тумблеры трея.
- Дехардкод: catalog/news/invite/developer/MC/Forge через build-time env (`APROJECT_*`) с fallback; UI берёт ссылки из `load_settings`.

## 0.5.21

- UI: снова лента новостей на экране «Игра» (`get_news_feed`, кнопка «Обновить»).
- Discord: прод-invite `https://discord.gg/89zsuepPN`; док серверного gate — Discord2FA (не DiscordSRV).
- Release CI: пустой `APROJECT_DISCORD_CLIENT_ID` валит теговый релиз.
- Документы: runbook / roadmap под 0.5.21.

## 0.5.20

- Updater: CI переписывает `latest.json` на публичные `github.com/.../releases/download/...` URL (фикс 403 от api.github.com).
- Правовые страницы для Discord: https://codexdev.ru/legal/ (условия и конфиденциальность).

## 0.5.19

- Rich Presence: кнопки «Присоединиться» / «Разработчик»; large_image asset key `icon`.
- Обновлены иконки приложения (`icons/icon.png`, `icons/icon.ico`).

## 0.5.18

- Rich Presence без кнопок: иконка лаунчера + текст `codexdev.ru` (без Discord invite).
- В сайдбаре только ссылка «Разработчик».

## 0.5.17

- Discord Rich Presence: статус лаунчера/игры.
- Крестик всегда через Rust `handle_window_close` (оба положения трея); убран мёртвый `setActivityOpen`.
- Расширены Vitest/Rust регрессии на UI-действия и Presence.

## 0.5.16

- Discord login: classic script вместо ES module; rundll32 без CREATE_NO_WINDOW; кнопка «Войти».
- Трей: тумблер сохраняется сразу; при выключении крестик полностью закрывает лаунчер.
- Скрыт scrollbar; user-flow регрессии на login/tray.

## 0.5.15

- Каталог и новости: кэш только после ошибки сети (не bypass).
- Sync модов всегда пересчитывает SHA-256 на диске.
- Discord logout revoke’ит токены; Transient после refresh больше не сносит сессию.
- UI: Discord-listeners до init; Vitest user-flow тесты.
- hide_console для rundll32/explorer.

## 0.5.14

- Манифест сборки всегда сначала с GitHub; кэш только при сбое сети. Обновление каталога сбрасывает кэш манифестов (новые моды при той же версии сборки).
- На Windows скрыты консольные окна Java / Forge installer / Minecraft.
- Toast при ошибке обновления каталога показывает текст ошибки.

## 0.5.13

- Catalog schema v2: `loader { type, version }` с совместимостью v1 `forge_version`; UI показывает тип/версию загрузчика.
- Готовность к multi-loader: известные `forge` / `neoforge` / `fabric`, установка пока только Forge.
- MIT LICENSE; подробный English README.

## 0.5.12

- При отзыве Discord OAuth сессия сбрасывается: повторная проверка токена, экран входа и уведомление.

## 0.5.11

- Discord OAuth2 Public Client + PKCE: deep link `a-project-launcher://callback`, экран входа до основного UI, ник и аватар из Discord.
- CI: опциональный `APROJECT_DISCORD_CLIENT_ID`; док `docs/discord-auth-arclight.txt` (DiscordSRV Link-to-Join + роль).
- Убран журнал запуска с главного экрана.

## 0.5.10

- Системный трей: крестик скрывает окно, выход только из меню трея; скрытие при запуске Minecraft и возврат после выхода из игры.
- Настройки трея: «Закрытие в трей» и «Скрывать при запуске игры».
- Блокировка контекстного меню, выделения текста вне полей ввода, zoom и лишних жестов webview.

## 0.5.9

- Кастомный dropdown выбора сборки вместо системного select.
- Полировка UI-контролов: scrollbar, number без стрелок, focus/hover, caret.
- Журнал запуска переработан под общий дизайн; убран путь данных из настроек и разделитель пустого news-блока.

## 0.5.8

- Кастомный title bar вместо системной рамки Windows: drag, свернуть / развернуть / закрыть.
- Анимации на действия UI: страницы, навбар, запуск, toast, прогресс, настройки; учтён `prefers-reduced-motion`.

## 0.5.7

- Фон главного экрана: `minecraft-mods-back.webp` вместо `scene.svg`.

## 0.5.6

- Single-instance: повторный запуск поднимает уже открытое окно вместо второго.
- Publisher / copyright: `codexdev.ru`.

## 0.5.5

- Cache-first для каталога/новостей и version-aware кэш манифеста; фоновый silent refresh после старта UI.
- Пропуск SHA-256, если managed-state уже совпадает; параллельная загрузка JSON + `.sig`.
- Stream-to-disk для модов/Forge/Java; до 6 потоков sync; size→hash для shared assets; UI-кэш модов по buildId.
- Шрифты: Unbounded (заголовки) + Golos Text (UI), локально в `ui/fonts`.
- Лента новостей убрана из UI; правый блок на экране Игра оставлен пустым.
- Убраны вкладки «Моды» и «Сервис»; навбар только Игра / Настройки, переходы без лишних загрузок.
- ОЗУ: ручной ввод в ГБ + стилизованный ползунок.

## 0.5.4

- Общий HTTP-клиент с keep-alive / gzip / brotli; параллельная загрузка файлов сборки (до 4 потоков).
- Быстрее SHA-256 (буфер 256 KiB) и поиск Java (ограничение глубины WalkDir).
- UI: DocumentFragment для списков, debounce поиска модов, параллельная подписка на события при старте.

## 0.5.3

- Главный экран: лента новостей из подписанного `news/index.json` (синхронизация Discord: `tools/sync-discord-news.ps1`).
- Убраны нижние подписи «A-Project Launcher» / «Windows»; исправлена иконка «Список модов».
- Понятные ошибки ленты новостей; ник помечен как временный режим до Discord-login.
- Документация: `docs/admin-runbook.txt`, `docs/roadmap-plan.txt`, `docs/discord-auth-arclight.txt`.
- Устаревший `payload/ui` убран; пример cron: `tools/sync-discord-news.workflow.example.yml`.
- Исправления: проверка ника на стороне Rust; кэш каталога для Сервиса/диагностики; битый кэш не маскирует remote-ошибку; лимиты полей новостей; Discord-ссылки через `open_https_url`; мягкий пустой feed если лента ещё не опубликована.
- Аудит 0.5.3: безопасный open URL (rundll32), запрет localhost/credentials в HTTPS URL, HTTPS-only redirects, санитизация битого config.json, валидация Distribution pubkey в build.rs/CI, корректный UX при выходе Minecraft с ошибкой, блокировка сервис-кнопок во время запуска.

## 0.5.2

- Сервис: кнопка «Выбрать для игры» переносит сборку на экран запуска.
- Понятное сообщение, если автообновление отклонено из‑за смены ключа подписи.
- CI/build: релиз падает, если `TAURI_UPDATER_PUBLIC_KEY` не совпадает с `tauri.conf.json`.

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
