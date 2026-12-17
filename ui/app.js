function isAuthGateLocked(discordStatus) {
  return Boolean(discordStatus?.configured && !discordStatus?.logged_in);
}

function catalogErrorKeepsBuilds(buildsLength, forceRemote) {
  return buildsLength > 0 && forceRemote === true;
}

function catalogRefreshErrorToast(detail) {
  return `Не удалось обновить список: ${String(detail || "неизвестная ошибка")}`;
}

function validateStartGame({
  busy,
  discordStatus,
  username,
  selectedBuildId
}) {
  if (busy) {
    return { ok: false, reason: "busy" };
  }
  if (discordStatus?.configured && !discordStatus?.logged_in) {
    return { ok: false, reason: "discord-login-required" };
  }
  const nick = String(username || "").trim();
  if (!/^[A-Za-z0-9_]{3,16}$/.test(nick)) {
    return {
      ok: false,
      reason: discordStatus?.configured ? "discord-nick-invalid" : "nick-invalid"
    };
  }
  if (!selectedBuildId) {
    return { ok: false, reason: "build-required" };
  }
  return { ok: true, username: nick };
}

const UI_BOOT_SEQUENCE = [
  "launcher-listeners",
  "discord-listeners",
  "loadSettings",
  "loadCatalog",
  "refreshDiscordAuth"
];

async function runUiBootSequence(steps) {
  const completed = [];
  for (const step of UI_BOOT_SEQUENCE) {
    const runner = steps[step];
    if (typeof runner !== "function") {
      throw new Error(`Missing boot step: ${step}`);
    }
    await runner();
    completed.push(step);
  }
  return completed;
}

const previewListeners = Object.create(null);
const previewState = {
  memory_mb: 6144,
  custom_resolution: false,
  resolution_width: 1280,
  resolution_height: 720,
  fullscreen: false,
  close_to_tray: true,
  hide_on_game_launch: true,
  launcher_version: "0.5.27",
  data_directory: "%LOCALAPPDATA%\\A-Project Launcher",
  discord_invite_url: "https://discord.gg/89zsuepPN",
  developer_url: "https://codexdev.ru"
};
let branding = {
  discordInviteUrl: previewState.discord_invite_url,
  developerUrl: previewState.developer_url
};
let previewDiscord = {
  configured: true,
  logged_in: false,
  discord_id: null,
  username: null,
  global_name: null,
  avatar_url: null,
  minecraft_username: null
};

const previewBuilds = [
  {
    id: "main",
    name: "Основная сборка",
    description: "A-Project",
    version: "1.0.0",
    minecraft_version: "1.20.1",
    loader_type: "forge",
    loader_version: "47.4.29",
    forge_version: "47.4.29",
    recommended: true
  },
  {
    id: "technical",
    name: "Техническая сборка",
    description: "A-Project",
    version: "1.0.0",
    minecraft_version: "1.20.1",
    loader_type: "forge",
    loader_version: "47.4.29",
    forge_version: "47.4.29",
    recommended: false
  }
];
let previewBuildId = "main";

async function previewInvoke(command, args = {}) {
  switch (command) {
    case "load_settings":
      return { ...previewState };
    case "load_build_catalog":
      return { builds: previewBuilds, selected_build_id: previewBuildId, source: "Предпросмотр" };
    case "select_build":
      previewBuildId = args.buildId;
      return { builds: previewBuilds, selected_build_id: args.buildId, source: "Предпросмотр" };
    case "save_game_settings":
      Object.assign(previewState, {
        memory_mb: args.memoryMb,
        custom_resolution: args.customResolution,
        resolution_width: args.resolutionWidth,
        resolution_height: args.resolutionHeight,
        fullscreen: args.fullscreen,
        close_to_tray: args.closeToTray,
        hide_on_game_launch: args.hideOnGameLaunch
      });
      return { ...previewState };
    case "get_launcher_status":
      return false;
    case "get_discord_auth_status":
      return { ...previewDiscord };
    case "start_discord_login":
      previewDiscord = {
        configured: true,
        logged_in: true,
        discord_id: "123456789012345678",
        username: "preview_user",
        global_name: "Preview Player",
        avatar_url: null,
        minecraft_username: "PreviewPlayer"
      };
      return { ...previewDiscord };
    case "logout_discord":
      previewDiscord = {
        configured: true,
        logged_in: false,
        discord_id: null,
        username: null,
        global_name: null,
        avatar_url: null,
        minecraft_username: null
      };
      return { ...previewDiscord };
    case "start_game":
      setTimeout(() => {
        previewListeners["launcher-progress"]?.({
          payload: { stage: "java", message: "Предпросмотр подготовки Minecraft", percent: 35, status: "running" }
        });
        setTimeout(() => previewListeners["launcher-progress"]?.({
          payload: { stage: "launched", message: "Демонстрация интерфейса. Игра не запускалась.", percent: 100, status: "success" }
        }), 600);
        setTimeout(() => previewListeners["launcher-progress"]?.({
          payload: { stage: "game-exited", message: "Предпросмотр завершён", percent: 0, status: "success" }
        }), 2100);
      }, 400);
      return null;
    case "check_launcher_update":
      return { configured: false, update: null };
    case "install_launcher_update":
      return null;
    case "quit_launcher":
      return null;
    case "handle_window_close":
      previewState.close_to_tray = Boolean(args.closeToTray);
      return { action: args.closeToTray ? "hide-to-tray" : "quit-app" };
    case "get_news_feed":
      return {
        source: "Предпросмотр",
        items: [
          {
            id: "preview-1",
            title: "Открытие сезона",
            body: "Сервер A-Project снова онлайн. Заходите через лаунчер и следите за обновлениями в Discord.",
            author: "A-Project",
            published_at: "2026-03-09T12:00:00Z",
            url: previewState.discord_invite_url
          },
          {
            id: "preview-2",
            title: "Сборка обновлена",
            body: "Основная сборка получила новые моды и фиксы.",
            author: "Админ",
            published_at: "2026-03-08T18:30:00Z",
            url: null
          }
        ]
      };
    case "open_https_url":
      return null;
    default:
      throw new Error(`Команда ${command} доступна только в приложении.`);
  }
}

const hasTauri = Boolean(window.__TAURI__?.core?.invoke);
const invoke = hasTauri ? window.__TAURI__.core.invoke : previewInvoke;
const listen = hasTauri
  ? window.__TAURI__.event.listen
  : async (eventName, handler) => {
      previewListeners[eventName] = handler;
      return () => { delete previewListeners[eventName]; };
    };

const $ = (id) => {
  const node = document.getElementById(id);
  if (!node) throw new Error(`В интерфейсе отсутствует элемент #${id}`);
  return node;
};
const usernameInput = $("username");
const usernameField = $("username-field");
const usernameLabel = $("username-label");
const appShell = document.querySelector(".app-shell");
const authGate = $("auth-gate");
const authGateHint = $("auth-gate-hint");
const discordAuth = $("discord-auth");
const discordAuthUser = $("discord-auth-user");
const discordLoginButton = $("discord-login");
const discordLoginLabel = $("discord-login-label");
const discordLogoutButton = $("discord-logout");
const discordAvatar = $("discord-avatar");
const discordDisplayName = $("discord-display-name");
const discordMinecraftNick = $("discord-minecraft-nick");
let discordStatus = {
  configured: false,
  logged_in: false,
  discord_id: null,
  username: null,
  global_name: null,
  avatar_url: null,
  minecraft_username: null
};
let discordLoginPending = false;
const buildSelect = $("build-select");
const buildSelectValue = $("build-select-value");
const buildSelectMenu = $("build-select-menu");
const buildDropdown = $("build-dropdown");
const playButton = $("play-button");
const memoryRange = $("memory-range");
const memoryInput = $("memory-input");

let builds = [];
let selectedBuildId = "";
let catalogSource = "";
let newsItems = [];
let newsSource = "";
let busy = false;
let progressHighWater = 0;
let updateAvailable = false;
let downloadedUpdateBytes = 0;
let toastTimer;
let buildMenuFocusIndex = -1;

const MEMORY_MIN_GB = 2;
const MEMORY_MAX_GB = 12;

function replayClass(node, className) {
  if (!node) return;
  node.classList.remove(className);
  void node.offsetWidth;
  node.classList.add(className);
}

function showToast(message, isError = false) {
  const toast = $("toast");
  toast.textContent = message;
  toast.classList.toggle("error", isError);
  toast.classList.remove("show");
  void toast.offsetWidth;
  toast.classList.add("show");
  clearTimeout(toastTimer);
  toastTimer = setTimeout(() => toast.classList.remove("show"), 3300);
}

function addLog() {}

function setPage(name) {
  const pages = ["play", "settings"];
  if (!pages.includes(name)) return;

  for (const page of pages) {
    const panel = $(`page-${page}`);
    const visible = page === name;
    panel.hidden = !visible;
    panel.classList.remove("is-entering");
    const nav = $(`nav-${page}`);
    nav.classList.toggle("active", visible);
    if (visible) {
      nav.setAttribute("aria-current", "page");
      replayClass(panel, "is-entering");
      replayClass(nav, "active");
    } else {
      nav.removeAttribute("aria-current");
    }
  }

  $("refresh-builds").hidden = name !== "play";
  $("topbar-context").textContent = name === "settings" ? "Настройки" : "A-Project";
  if (name !== "play") closeBuildDropdown();
}

function setBusy(value) {
  busy = value;
  playButton.disabled = value || !selectedBuildId;
  playButton.classList.toggle("is-busy", value);
  document.querySelector(".app-shell")?.classList.toggle("is-launching", value);
  usernameInput.disabled = value || !!discordStatus.configured;
  discordLoginButton.disabled = value || discordLoginPending;
  discordLogoutButton.disabled = value;
  setBuildSelectDisabled(value || builds.length === 0);
  $("refresh-builds").disabled = value;
  $("refresh-news").disabled = value;
  memoryRange.disabled = value;
  memoryInput.disabled = value;
  $("custom-resolution").disabled = value;
  $("resolution-width").disabled = value;
  $("resolution-height").disabled = value;
  $("fullscreen").disabled = value;
  $("close-to-tray").disabled = value;
  $("hide-on-game-launch").disabled = value;
  $("save-settings").disabled = value;
  $("check-updates").disabled = value;
  $("install-update").disabled = value || !updateAvailable;
  $("update-modal-install").disabled = value || !updateAvailable;
  $("play-button-label").textContent = value ? "Подготовка…" : "Играть";
}

function clampMemoryGb(value) {
  const parsed = Number(value);
  if (!Number.isFinite(parsed)) return MEMORY_MIN_GB;
  return Math.max(MEMORY_MIN_GB, Math.min(MEMORY_MAX_GB, Math.round(parsed)));
}

function setMemoryGb(valueGb, source) {
  const nextGb = clampMemoryGb(valueGb);
  if (source !== "range") memoryRange.value = String(nextGb);
  if (source !== "input") memoryInput.value = String(nextGb);
  updateMemoryRangeFill();
  return nextGb;
}

function updateMemoryRangeFill() {
  const min = Number(memoryRange.min);
  const max = Number(memoryRange.max);
  const value = Number(memoryRange.value);
  const percent = ((value - min) / (max - min)) * 100;
  memoryRange.style.setProperty("--memory-fill", `${percent}%`);
}

function buildOptionLabel(build) {
  return build.recommended ? `${build.name} · рекоменд.` : build.name;
}

function isBuildDropdownOpen() {
  return buildDropdown.classList.contains("is-open");
}

function closeBuildDropdown() {
  buildDropdown.classList.remove("is-open");
  buildSelectMenu.hidden = true;
  buildSelect.setAttribute("aria-expanded", "false");
  buildMenuFocusIndex = -1;
}

function openBuildDropdown() {
  if (buildSelect.disabled || builds.length === 0) return;
  buildDropdown.classList.add("is-open");
  buildSelectMenu.hidden = false;
  buildSelect.setAttribute("aria-expanded", "true");
  const options = [...buildSelectMenu.querySelectorAll(".dropdown-option")];
  buildMenuFocusIndex = Math.max(0, options.findIndex((option) => option.dataset.value === selectedBuildId));
  options[buildMenuFocusIndex]?.focus();
}

function toggleBuildDropdown() {
  if (isBuildDropdownOpen()) closeBuildDropdown();
  else openBuildDropdown();
}

function setBuildSelectDisabled(disabled) {
  buildSelect.disabled = disabled;
  if (disabled) closeBuildDropdown();
}

function syncBuildSelectValue(fallbackLabel = "Сборки недоступны") {
  const build = builds.find((entry) => entry.id === selectedBuildId);
  buildSelectValue.textContent = build ? buildOptionLabel(build) : fallbackLabel;
}

function renderBuildOptions() {
  buildSelectMenu.replaceChildren();
  for (const build of builds) {
    const option = document.createElement("button");
    option.type = "button";
    option.className = "dropdown-option";
    option.role = "option";
    option.dataset.value = build.id;
    option.id = `build-option-${build.id}`;
    option.textContent = buildOptionLabel(build);
    const selected = build.id === selectedBuildId;
    option.classList.toggle("is-selected", selected);
    option.setAttribute("aria-selected", selected ? "true" : "false");
    option.tabIndex = -1;
    buildSelectMenu.append(option);
  }
  buildSelect.setAttribute("aria-activedescendant", selectedBuildId ? `build-option-${selectedBuildId}` : "");
}

function renderBuild(animateHero = false) {
  const build = builds.find((entry) => entry.id === selectedBuildId);
  if (!build) {
    $("main-title").textContent = "Сборки недоступны";
    $("main-subtitle").textContent = "";
    $("build-description").textContent = "Проверь подключение и обнови список сборок.";
    playButton.disabled = true;
    syncBuildSelectValue(builds.length === 0 ? "Сборки недоступны" : "Выбери сборку");
    return;
  }

  const loaderType = build.loader_type || (build.forge_version ? "forge" : "");
  const loaderVersion = build.loader_version || build.forge_version || "";
  const loaderName = ({ forge: "Forge", neoforge: "NeoForge", fabric: "Fabric" })[String(loaderType).toLowerCase()] || loaderType;
  const details = [
    build.minecraft_version ? `Minecraft ${build.minecraft_version}` : "",
    loaderType && loaderVersion ? `${loaderName} ${loaderVersion}` : ""
  ].filter(Boolean);

  $("main-title").textContent = build.name;
  $("main-subtitle").textContent = details.join(" · ");
  $("build-description").textContent = build.description || "";
  playButton.disabled = busy || !selectedBuildId;
  syncBuildSelectValue();
  renderBuildOptions();
  if (animateHero) replayClass(document.querySelector(".hero-column"), "is-refreshing");
}

function formatNewsDate(value) {
  const parsed = Date.parse(value);
  if (Number.isNaN(parsed)) return value || "";
  return new Date(parsed).toLocaleString("ru-RU", {
    day: "2-digit",
    month: "short",
    hour: "2-digit",
    minute: "2-digit"
  });
}

function friendlyNewsError(error) {
  const text = String(error || "");
  if (/подпись|signature|недействительн/i.test(text)) {
    return "Лента новостей повреждена или подписана другим ключом. Попробуй позже.";
  }
  if (/публичн(ый|ого) ключ|APROJECT_DISTRIBUTION/i.test(text)) {
    return "В этой сборке лаунчера не настроен ключ Distribution. Нужен подписанный релиз.";
  }
  if (/404|Not Found|нет такого|локального кэша нет/i.test(text)) {
    return "Лента новостей ещё не опубликована. Обнови позже.";
  }
  if (/timed out|timeout|connection|сети|resolve|DNS|подключен/i.test(text)) {
    return "Нет связи с сервером новостей. Попробуй позже.";
  }
  return "Не удалось загрузить новости. Попробуй обновить ленту.";
}

function httpsNewsUrl(url) {
  const value = String(url || "").trim();
  return value.startsWith("https://") ? value : "";
}

function renderNews() {
  const list = $("news-list");
  const state = $("news-state");
  list.replaceChildren();
  state.classList.remove("is-error");

  if (newsItems.length === 0) {
    state.textContent = newsSource
      ? `Пока нет новостей · ${newsSource}`
      : "Пока нет опубликованных новостей";
    return;
  }

  state.textContent = newsSource || "Discord";
  const fragment = document.createDocumentFragment();
  for (const entry of newsItems) {
    const row = document.createElement("li");
    row.className = "news-item";

    const meta = document.createElement("div");
    meta.className = "news-meta";
    const author = document.createElement("span");
    author.className = "news-author";
    author.textContent = String(entry.author || "").trim() || "A-Project";
    const published = document.createElement("time");
    published.dateTime = entry.published_at || "";
    published.textContent = formatNewsDate(entry.published_at);
    meta.append(author, published);

    const title = document.createElement("h3");
    title.className = "news-title";
    title.textContent = entry.title || "";

    const body = document.createElement("p");
    body.className = "news-body";
    body.textContent = entry.body || "";

    row.append(meta, title, body);
    const url = httpsNewsUrl(entry.url);
    if (url) {
      const link = document.createElement("button");
      link.type = "button";
      link.className = "news-link";
      link.textContent = "Открыть в Discord";
      link.addEventListener("click", () => {
        void invoke("open_https_url", { url }).catch((error) => {
          showToast(friendlyNewsError(error), true);
          addLog(`Не удалось открыть ссылку. ${error}`, "error");
        });
      });
      row.append(link);
    }
    fragment.append(row);
  }
  list.append(fragment);
}

function showNewsError(message) {
  const state = $("news-state");
  $("news-list").replaceChildren();
  state.textContent = message;
  state.classList.add("is-error");
}

async function loadNews(forceRefresh = false, announce = forceRefresh) {
  const button = $("refresh-news");
  button.disabled = true;
  if (newsItems.length === 0) {
    $("news-state").classList.remove("is-error");
    $("news-state").textContent = "Загружаем новости…";
  }

  try {
    const response = await invoke("get_news_feed", { forceRefresh });
    newsItems = Array.isArray(response?.items) ? response.items : [];
    newsSource = response?.source || "";
    renderNews();
    if (announce) showToast("Новости обновлены");
  } catch (error) {
    const message = friendlyNewsError(error);
    if (newsItems.length === 0) {
      showNewsError(message);
    } else {
      renderNews();
      showToast(message, true);
    }
    addLog(`Новости: ${String(error)}`, "error");
  } finally {
    button.disabled = busy;
  }
}

async function loadBuildCatalog(showMessage = false, forceRemote = showMessage) {
  const button = $("refresh-builds");
  const label = button.querySelector("span");
  button.disabled = true;
  button.classList.add("is-spinning");
  if (showMessage || builds.length === 0) {
    label.textContent = "Загрузка…";
    buildSelectValue.textContent = "Загрузка сборок…";
  }

  try {
    const response = await invoke("load_build_catalog", { forceRefresh: forceRemote });
    builds = response.builds || [];
    selectedBuildId = response.selected_build_id || builds[0]?.id || "";
    catalogSource = response.source || "";
    renderBuildOptions();
    setBuildSelectDisabled(busy || builds.length === 0);
    renderBuild(showMessage);
    addLog(`Каталог загружен (${catalogSource || "источник неизвестен"}). Сборок: ${builds.length}.`);
    if (showMessage) showToast("Список сборок обновлён");
    return true;
  } catch (error) {
    const detail = String(error || "неизвестная ошибка");
    if (catalogErrorKeepsBuilds(builds.length, forceRemote)) {
      renderBuild();
      addLog(`Не удалось обновить каталог. ${detail}`, "error");
      if (showMessage) {
        showToast(catalogRefreshErrorToast(detail), true);
      }
    } else {
      builds = [];
      selectedBuildId = "";
      renderBuildOptions();
      setBuildSelectDisabled(true);
      renderBuild();
      addLog(`Не удалось загрузить каталог. ${detail}`, "error");
      if (showMessage) showToast(detail, true);
    }
    return false;
  } finally {
    button.disabled = busy;
    button.classList.remove("is-spinning");
    label.textContent = "Обновить сборки";
  }
}

async function chooseBuild(nextId) {
  closeBuildDropdown();
  if (!nextId || nextId === selectedBuildId) {
    renderBuildOptions();
    return;
  }

  const previousId = selectedBuildId;
  selectedBuildId = nextId;
  renderBuildOptions();
  syncBuildSelectValue();

  try {
    const response = await invoke("select_build", { buildId: nextId });
    selectedBuildId = response.selected_build_id;
    builds = response.builds || builds;
    if (response.source) catalogSource = response.source;
    renderBuild(true);
    addLog(`Выбрана сборка ${nextId}.`);
  } catch (error) {
    selectedBuildId = previousId;
    renderBuildOptions();
    syncBuildSelectValue();
    showToast(String(error), true);
  }
}

function moveBuildMenuFocus(delta) {
  const options = [...buildSelectMenu.querySelectorAll(".dropdown-option")];
  if (options.length === 0) return;
  buildMenuFocusIndex = (buildMenuFocusIndex + delta + options.length) % options.length;
  options[buildMenuFocusIndex].focus();
  buildSelect.setAttribute("aria-activedescendant", options[buildMenuFocusIndex].id);
}

function renderResolutionState() {
  $("resolution-fields").hidden = !$("custom-resolution").checked;
}

async function loadSettings() {
  const settings = await invoke("load_settings");
  $("launcher-version").textContent = `v${settings.launcher_version || "0.5.27"}`;
  setMemoryGb(Math.round((settings.memory_mb || 6144) / 1024), "both");
  $("custom-resolution").checked = Boolean(settings.custom_resolution);
  $("resolution-width").value = settings.resolution_width || 1280;
  $("resolution-height").value = settings.resolution_height || 720;
  $("fullscreen").checked = Boolean(settings.fullscreen);
  $("close-to-tray").checked = settings.close_to_tray !== false;
  $("hide-on-game-launch").checked = settings.hide_on_game_launch !== false;
  branding.discordInviteUrl = String(settings.discord_invite_url || branding.discordInviteUrl || "");
  branding.developerUrl = String(settings.developer_url || branding.developerUrl || "");
  renderResolutionState();
  syncCloseButtonTitle();
}

function closeWindowAction(closeToTrayEnabled) {
  return closeToTrayEnabled ? "hide-to-tray" : "quit-app";
}

function closeButtonTitle(closeToTrayEnabled) {
  return closeToTrayEnabled ? "Свернуть в трей" : "Закрыть";
}

function discordLoginButtonLabel(pending) {
  return pending ? "Ожидание браузера…" : "Войти";
}

function syncCloseButtonTitle() {
  const closeToTray = $("close-to-tray").checked;
  const closeButton = $("win-close");
  closeButton.title = closeButtonTitle(closeToTray);
  closeButton.setAttribute("aria-label", closeButton.title);
}

async function persistGameSettings() {
  const memoryGb = setMemoryGb(memoryInput.value || MEMORY_MIN_GB, "both");
  const memoryMb = memoryGb * 1024;
  const customResolution = $("custom-resolution").checked;
  const resolutionWidth = Number($("resolution-width").value);
  const resolutionHeight = Number($("resolution-height").value);

  if (customResolution && (!Number.isInteger(resolutionWidth) || !Number.isInteger(resolutionHeight)
      || resolutionWidth < 800 || resolutionWidth > 7680
      || resolutionHeight < 600 || resolutionHeight > 4320)) {
    throw new Error("Разрешение должно быть от 800×600 до 7680×4320.");
  }

  const settings = await invoke("save_game_settings", {
    memoryMb,
    customResolution,
    resolutionWidth,
    resolutionHeight,
    fullscreen: $("fullscreen").checked,
    closeToTray: $("close-to-tray").checked,
    hideOnGameLaunch: $("hide-on-game-launch").checked
  });
  setMemoryGb(Math.round((settings.memory_mb || memoryMb) / 1024), "both");
  $("close-to-tray").checked = settings.close_to_tray !== false;
  $("hide-on-game-launch").checked = settings.hide_on_game_launch !== false;
  syncCloseButtonTitle();
  return settings;
}

async function saveSettings() {
  const button = $("save-settings");
  button.disabled = true;
  button.textContent = "Сохранение…";
  try {
    await persistGameSettings();
    button.textContent = "Сохранено";
    replayClass(button, "is-saved");
    showToast("Настройки сохранены");
    addLog("Настройки сохранены.", "success");
    setTimeout(() => {
      button.textContent = "Сохранить настройки";
      button.classList.remove("is-saved");
    }, 1400);
  } catch (error) {
    button.textContent = "Сохранить настройки";
    showToast(String(error), true);
  } finally {
    button.disabled = busy;
  }
}

async function persistTraySettingsFromToggle() {
  syncCloseButtonTitle();
  try {
    await persistGameSettings();
  } catch (error) {
    showToast(String(error), true);
  }
}

let memoryPersistTimer = null;
const MEMORY_PERSIST_DEBOUNCE_MS = 400;

function scheduleMemoryPersist() {
  clearTimeout(memoryPersistTimer);
  memoryPersistTimer = setTimeout(() => {
    void persistGameSettings().catch((error) => {
      showToast(String(error), true);
    });
  }, MEMORY_PERSIST_DEBOUNCE_MS);
}

function applyDiscordStatus(status) {
  discordStatus = status || {
    configured: false,
    logged_in: false,
    discord_id: null,
    username: null,
    global_name: null,
    avatar_url: null,
    minecraft_username: null
  };

  const configured = !!discordStatus.configured;
  const loggedIn = configured && !!discordStatus.logged_in;
  const gateLocked = isAuthGateLocked(discordStatus);

  authGate.hidden = !gateLocked;
  appShell?.classList.toggle("is-auth-locked", gateLocked);
  discordAuth.hidden = !loggedIn;
  discordAuthUser.hidden = !loggedIn;
  usernameField.hidden = configured;
  usernameInput.disabled = busy || configured;
  usernameLabel.textContent = configured ? "Игровой ник из Discord" : "Игровой ник";
  discordLoginButton.disabled = busy || discordLoginPending;
  discordLoginLabel.textContent = discordLoginButtonLabel(discordLoginPending);
  authGateHint.textContent = discordLoginPending
    ? "Подтверди вход в Discord, затем разреши открыть A-Project Launcher."
    : "Войди через Discord, чтобы открыть лаунчер.";

  if (!loggedIn) return;

  const displayName = discordStatus.global_name || discordStatus.username || "Discord";
  const minecraftNick = discordStatus.minecraft_username || "";
  discordDisplayName.textContent = displayName;
  discordMinecraftNick.textContent = minecraftNick ? `ник · ${minecraftNick}` : "ник недоступен";
  usernameInput.value = minecraftNick;
  if (/^[A-Za-z0-9_]{3,16}$/.test(minecraftNick)) {
    localStorage.setItem("a-project-username", minecraftNick);
  }

  if (discordStatus.avatar_url) {
    discordAvatar.hidden = false;
    discordAvatar.src = discordStatus.avatar_url;
    discordAvatar.alt = displayName;
  } else {
    discordAvatar.hidden = true;
    discordAvatar.removeAttribute("src");
    discordAvatar.alt = "";
  }
}

async function refreshDiscordAuth(options = {}) {
  const notifyRevoked = options.notifyRevoked === true;
  const wasLoggedIn = !!discordStatus.logged_in;
  const status = await invoke("get_discord_auth_status");
  applyDiscordStatus(status);
  if (notifyRevoked && wasLoggedIn && status?.configured && !status.logged_in) {
    showToast("Доступ Discord отозван. Войди снова.", true);
  }
  return status;
}

function startDiscordSessionWatch() {
  let lastFocusRefreshAt = 0;
  let focusRefreshTimer = null;
  const tick = () => {
    if (!discordStatus.configured || !discordStatus.logged_in || discordLoginPending || busy) return;
    void refreshDiscordAuth({ notifyRevoked: true }).catch(() => undefined);
  };
  const scheduleFocusTick = () => {
    const now = Date.now();
    if (now - lastFocusRefreshAt < 15000) return;
    if (focusRefreshTimer) return;
    focusRefreshTimer = setTimeout(() => {
      focusRefreshTimer = null;
      lastFocusRefreshAt = Date.now();
      tick();
    }, 400);
  };
  setInterval(tick, 30000);
  document.addEventListener("visibilitychange", () => {
    if (document.visibilityState === "visible") scheduleFocusTick();
  });
  window.addEventListener("focus", scheduleFocusTick);
}

async function startDiscordLogin() {
  if (busy || discordLoginPending) return;
  try {
    discordLoginPending = true;
    applyDiscordStatus(discordStatus);
    addLog("Ожидание Discord OAuth…");
    const status = await invoke("start_discord_login");
    discordLoginPending = false;
    applyDiscordStatus(status);
    showToast("Вход через Discord выполнен.");
    addLog(`Discord: ${status.minecraft_username || status.username || "ok"}`);
  } catch (error) {
    discordLoginPending = false;
    showToast(String(error), true);
    addLog(`Discord-вход не удался. ${error}`, "error");
    try {
      await refreshDiscordAuth();
    } catch (_) {
      applyDiscordStatus({ ...discordStatus, logged_in: false });
    }
  }
}

async function logoutDiscord() {
  if (busy) return;
  try {
    const status = await invoke("logout_discord");
    applyDiscordStatus(status);
    showToast("Discord-сессия удалена.");
    addLog("Выход из Discord.");
  } catch (error) {
    showToast(String(error), true);
    addLog(`Не удалось выйти из Discord. ${error}`, "error");
  }
}

async function startGame() {
  const usernameCandidate = discordStatus.configured
    ? (discordStatus.minecraft_username || "").trim()
    : usernameInput.value.trim();
  const gate = validateStartGame({
    busy,
    discordStatus,
    username: usernameCandidate,
    selectedBuildId
  });
  if (!gate.ok) {
    if (gate.reason === "discord-login-required") {
      showToast("Сначала войди через Discord.", true);
      discordLoginButton.focus();
    } else if (gate.reason === "discord-nick-invalid") {
      showToast("Ник из Discord не подходит для Minecraft. Выйди и войди снова.", true);
    } else if (gate.reason === "nick-invalid") {
      showToast("Ник должен содержать от 3 до 16 символов.", true);
      usernameInput.focus();
    } else if (gate.reason === "build-required") {
      showToast("Сначала выбери сборку.", true);
    }
    return;
  }
  const username = gate.username;

  try {
    setBusy(true);
    progressHighWater = 0;
    $("error-box").hidden = true;
    $("error-message").textContent = "";
    $("error-detail-text").textContent = "";
    $("progress-track").hidden = false;
    $("progress-fill").style.width = "1%";
    $("progress-message").textContent = "Обновляем сборку…";
    addLog(`Обновляем каталог перед запуском ${selectedBuildId}.`);
    await loadBuildCatalog(false, true);
    $("progress-message").textContent = "Подготовка Minecraft…";
    addLog(`Запуск сборки ${selectedBuildId} под ником ${username}.`);
    await invoke("start_game", { username, buildId: selectedBuildId });
    localStorage.setItem("a-project-username", username);
  } catch (error) {
    setBusy(false);
    progressHighWater = 0;
    $("error-message").textContent = String(error);
    const errorBox = $("error-box");
    errorBox.hidden = false;
    replayClass(errorBox, "is-entering");
    showToast(String(error), true);
    addLog(`Не удалось начать запуск. ${error}`, "error");
  }
}

function formatProgressMessage(message, percent) {
  const text = String(message || "").trim();
  if (!Number.isFinite(percent)) {
    return text;
  }
  const clamped = Math.max(0, Math.min(100, Math.round(Number(percent))));
  if (!text) {
    return `${clamped}%`;
  }
  if (/(^|\s)\d{1,3}%(\s|$)/.test(text)) {
    return text;
  }
  return `${text} · ${clamped}%`;
}

function nextMonotonicProgress(highWater, percent, status, stage) {
  if (stage === "game-exited" || status === "error") {
    return { shown: stage === "game-exited" ? 0 : Math.max(0, Math.min(100, Number(percent) || 0)), highWater: 0 };
  }
  const clamped = Math.max(0, Math.min(100, Number(percent) || 0));
  if (status === "running" || status === "success") {
    const shown = Math.max(Number(highWater) || 0, clamped);
    return { shown, highWater: shown };
  }
  return { shown: clamped, highWater: Number(highWater) || 0 };
}

function handleProgress(payload) {
  let displayPercent = payload.percent;
  if (typeof payload.percent === "number") {
    const next = nextMonotonicProgress(
      progressHighWater,
      payload.percent,
      payload.status,
      payload.stage
    );
    progressHighWater = next.highWater;
    displayPercent = next.shown;
    $("progress-track").hidden = false;
    $("progress-fill").style.width = `${displayPercent}%`;
  }
  $("progress-message").textContent = formatProgressMessage(
    payload.message || "",
    displayPercent
  );

  if (payload.stage === "game-exited") {
    setBusy(false);
    progressHighWater = 0;
    $("play-button-label").textContent = "Играть";
    $("progress-message").textContent = payload.message || "Игровая сессия завершена";
    $("progress-fill").style.width = "0%";
    if (payload.status === "error") {
      addLog(payload.message || "Minecraft завершился с ошибкой", "error");
      showToast(payload.message || "Minecraft завершился с ошибкой", true);
    } else {
      addLog(payload.message || "Minecraft был закрыт.");
    }
    return;
  }

  if (payload.status === "error") {
    progressHighWater = 0;
    setBusy(false);
    $("error-message").textContent = payload.message || "Не удалось запустить Minecraft.";
    const errorBox = $("error-box");
    errorBox.hidden = false;
    replayClass(errorBox, "is-entering");
    showToast("Не удалось запустить Minecraft", true);
    addLog(payload.message || "Ошибка запуска", "error");
    return;
  }

  if (payload.status === "success") {
    $("play-button-label").textContent = "Minecraft запущен";
    $("progress-fill").style.width = "100%";
    playButton.classList.remove("is-busy");
    addLog(payload.message || "Minecraft запущен.", "success");
  } else if (payload.status === "running") {
    $("error-box").hidden = true;
  }
}

function hideUpdateModal() {
  $("update-modal").hidden = true;
}

function showUpdateModal(version, notes) {
  $("update-modal-title").textContent = `Вышла версия ${version}`;
  $("update-modal-notes").textContent = notes
    || "Можно обновить сейчас или позже в настройках.";
  $("update-modal").hidden = false;
  $("update-modal-install").focus();
}

async function checkLauncherUpdate(silent = false) {
  const button = $("check-updates");
  updateAvailable = false;
  button.disabled = true;
  button.textContent = "Проверка…";
  $("update-box").hidden = true;
  hideUpdateModal();
  $("updater-status").textContent = "Проверяем наличие новой версии…";

  try {
    const response = await invoke("check_launcher_update");
    if (!response.configured) {
      $("updater-status").textContent = "Автообновление не настроено в этой сборке.";
      if (!silent) showToast("Автообновление недоступно в этой сборке.");
      return;
    }
    if (!response.update) {
      $("updater-status").textContent = "Установлена последняя версия.";
      if (!silent) showToast("Обновлений нет.");
      return;
    }

    updateAvailable = true;
    $("install-update").disabled = busy;
    downloadedUpdateBytes = 0;
    $("update-title").textContent = `Доступна версия ${response.update.version}`;
    $("update-notes").textContent = response.update.notes || "";
    $("update-box").hidden = false;
    $("updater-status").textContent = `Текущая версия ${response.update.current_version || ""}`.trim();
    showUpdateModal(response.update.version, response.update.notes || "");
    if (!silent) showToast(`Доступна версия ${response.update.version}`);
    addLog(`Доступно обновление лаунчера ${response.update.version}.`);
  } catch (error) {
    $("updater-status").textContent = "Не удалось проверить обновления.";
    if (!silent) showToast(String(error), true);
    addLog(`Ошибка проверки обновлений. ${error}`, "error");
  } finally {
    button.disabled = busy;
    button.textContent = "Проверить";
  }
}

async function installLauncherUpdate() {
  if (!updateAvailable) return;
  const button = $("install-update");
  button.disabled = true;
  button.textContent = "Установка…";
  try {
    await invoke("install_launcher_update");
  } catch (error) {
    button.disabled = false;
    button.textContent = "Установить";
    const text = String(error);
    const hint = /different key|другой ключ|signature/i.test(text)
      ? "Ключ обновления не совпадает. Установи новую версию вручную с GitHub Releases."
      : text;
    showToast(hint, true);
    addLog(`Не удалось установить обновление. ${error}`, "error");
  }
}

function getAppWindow() {
  return window.__TAURI__?.window?.getCurrentWindow?.() || null;
}

async function syncMaximizedState(appWindow) {
  if (!appWindow) return;
  try {
    const maximized = await appWindow.isMaximized();
    document.querySelector(".app-shell")?.classList.toggle("is-maximized", maximized);
    const maximizeButton = $("win-maximize");
    maximizeButton.title = maximized ? "Свернуть в окно" : "Развернуть";
    maximizeButton.setAttribute("aria-label", maximizeButton.title);
  } catch (_) {
    /* ignore preview / permission gaps */
  }
}

function bindWindowControls() {
  const appWindow = getAppWindow();
  $("win-minimize").addEventListener("click", () => appWindow?.minimize());
  $("win-maximize").addEventListener("click", async () => {
    await appWindow?.toggleMaximize();
    await syncMaximizedState(appWindow);
  });
  $("win-close").addEventListener("click", async () => {
    const closeToTray = $("close-to-tray").checked;
    try {
      await invoke("handle_window_close", { closeToTray });
    } catch (_) {
      await appWindow?.close();
    }
  });

  const titlebar = document.querySelector(".titlebar-drag");
  titlebar?.addEventListener("dblclick", async () => {
    await appWindow?.toggleMaximize();
    await syncMaximizedState(appWindow);
  });

  if (!appWindow) return;
  void syncMaximizedState(appWindow);
  void appWindow.onResized?.(() => { void syncMaximizedState(appWindow); });
}

function lockBrowserChrome() {
  document.addEventListener("contextmenu", (event) => event.preventDefault());
  document.addEventListener("dragstart", (event) => {
    if (event.target.closest("input, textarea")) return;
    event.preventDefault();
  });
  document.addEventListener("dragover", (event) => event.preventDefault());
  document.addEventListener("drop", (event) => event.preventDefault());
  document.addEventListener("auxclick", (event) => {
    if (event.button === 1) event.preventDefault();
  });
  document.addEventListener("wheel", (event) => {
    if (event.ctrlKey) event.preventDefault();
  }, { passive: false });
  document.addEventListener("keydown", (event) => {
    const key = event.key.toLowerCase();
    if ((event.ctrlKey || event.metaKey) && ["+", "-", "=", "_", "0"].includes(event.key)) {
      event.preventDefault();
      return;
    }
    if (!hasTauri) return;
    if (key === "f5" || ((event.ctrlKey || event.metaKey) && key === "r")) {
      event.preventDefault();
    }
  });
}

async function init() {
  lockBrowserChrome();
  if (!hasTauri) $("preview-indicator").hidden = false;
  bindWindowControls();

  const savedUsername = localStorage.getItem("a-project-username") || "";
  if (/^[A-Za-z0-9_]{3,16}$/.test(savedUsername)) {
    usernameInput.value = savedUsername;
  } else if (savedUsername) {
    localStorage.removeItem("a-project-username");
  }

  discordLoginButton.addEventListener("click", () => void startDiscordLogin());
  discordLogoutButton.addEventListener("click", () => void logoutDiscord());

  await runUiBootSequence({
    "launcher-listeners": async () => {
      await Promise.all([
        listen("launcher-progress", (event) => handleProgress(event.payload)),
        listen("launcher-error-details", (event) => {
          $("error-detail-text").textContent = event.payload || "Дополнительная информация отсутствует.";
        }),
        listen("launcher-update-progress", (event) => {
          const data = event.payload || {};
          downloadedUpdateBytes += Number(data.chunk_length || 0);
          if (data.content_length) {
            const percent = Math.min(100, Math.round(downloadedUpdateBytes / data.content_length * 100));
            $("update-title").textContent = `Загрузка обновления… ${percent}%`;
          }
        })
      ]);
    },
    "discord-listeners": async () => {
      await listen("discord-auth-changed", (event) => {
        discordLoginPending = false;
        applyDiscordStatus(event.payload);
        showToast("Вход через Discord выполнен.");
        addLog(`Discord: ${event.payload?.minecraft_username || event.payload?.username || "ok"}`);
      });
      await listen("discord-auth-error", (event) => {
        discordLoginPending = false;
        applyDiscordStatus({ ...discordStatus, logged_in: false });
        const message = event.payload?.message || "Discord-вход не удался.";
        showToast(String(message), true);
        addLog(`Discord-вход не удался. ${message}`, "error");
      });
    },
    loadSettings: async () => {
      try {
        await loadSettings();
      } catch (error) {
        addLog(`Ошибка инициализации. ${error}`, "error");
      }
    },
    loadCatalog: async () => {
      try {
        const remoteOk = await loadBuildCatalog(false, true);
        if (!remoteOk) await loadBuildCatalog(false);
        void loadNews(true, false);
      } catch (error) {
        addLog(`Ошибка инициализации. ${error}`, "error");
      }
    },
    refreshDiscordAuth: async () => {
      try {
        await refreshDiscordAuth();
      } catch (error) {
        applyDiscordStatus({
          configured: false,
          logged_in: false,
          discord_id: null,
          username: null,
          global_name: null,
          avatar_url: null,
          minecraft_username: null
        });
        console.warn("Could not read Discord auth status", error);
      }
    }
  });

  startDiscordSessionWatch();

  try {
    if (await invoke("get_launcher_status")) setBusy(true);
  } catch (error) {
    console.warn("Could not read launcher status", error);
  }

  $("nav-play").addEventListener("click", () => setPage("play"));
  $("nav-settings").addEventListener("click", () => setPage("settings"));
  $("developer-link").addEventListener("click", () => {
    const developerUrl = branding.developerUrl;
    if (!developerUrl) {
      showToast("Ссылка на разработчика не настроена.", true);
      return;
    }
    void invoke("open_https_url", { url: developerUrl }).catch((error) => {
      showToast(String(error), true);
    });
  });
  $("refresh-builds").addEventListener("click", () => {
    void loadBuildCatalog(true);
    void loadNews(true, false);
  });
  $("refresh-news").addEventListener("click", () => {
    void loadNews(true, true);
  });
  buildSelect.addEventListener("click", (event) => {
    event.stopPropagation();
    toggleBuildDropdown();
  });
  buildSelect.addEventListener("keydown", (event) => {
    if (event.key === "ArrowDown" || event.key === "Enter" || event.key === " ") {
      event.preventDefault();
      if (!isBuildDropdownOpen()) openBuildDropdown();
      else if (event.key === "ArrowDown") moveBuildMenuFocus(1);
      else if (event.key === "Enter" || event.key === " ") {
        const focused = buildSelectMenu.querySelectorAll(".dropdown-option")[buildMenuFocusIndex];
        if (focused) void chooseBuild(focused.dataset.value);
      }
    } else if (event.key === "Escape") {
      closeBuildDropdown();
    }
  });
  buildSelectMenu.addEventListener("click", (event) => {
    const option = event.target.closest(".dropdown-option");
    if (!option) return;
    event.preventDefault();
    void chooseBuild(option.dataset.value);
  });
  buildSelectMenu.addEventListener("keydown", (event) => {
    if (event.key === "ArrowDown") {
      event.preventDefault();
      moveBuildMenuFocus(1);
    } else if (event.key === "ArrowUp") {
      event.preventDefault();
      moveBuildMenuFocus(-1);
    } else if (event.key === "Enter" || event.key === " ") {
      event.preventDefault();
      const focused = buildSelectMenu.querySelectorAll(".dropdown-option")[buildMenuFocusIndex];
      if (focused) void chooseBuild(focused.dataset.value);
    } else if (event.key === "Escape") {
      event.preventDefault();
      closeBuildDropdown();
      buildSelect.focus();
    }
  });
  document.addEventListener("click", (event) => {
    if (!buildDropdown.contains(event.target)) closeBuildDropdown();
  });
  playButton.addEventListener("click", startGame);
  usernameInput.addEventListener("keydown", (event) => { if (event.key === "Enter") startGame(); });
  memoryRange.addEventListener("input", () => {
    setMemoryGb(memoryRange.value, "range");
    scheduleMemoryPersist();
  });
  memoryInput.addEventListener("input", () => {
    if (memoryInput.value === "") return;
    setMemoryGb(memoryInput.value, "input");
    scheduleMemoryPersist();
  });
  memoryInput.addEventListener("change", () => {
    setMemoryGb(memoryInput.value || MEMORY_MIN_GB, "both");
    scheduleMemoryPersist();
  });
  $("custom-resolution").addEventListener("change", renderResolutionState);
  $("save-settings").addEventListener("click", saveSettings);
  $("check-updates").addEventListener("click", () => checkLauncherUpdate(false));
  $("install-update").addEventListener("click", installLauncherUpdate);
  $("update-modal-later").addEventListener("click", hideUpdateModal);
  $("update-modal-dismiss").addEventListener("click", hideUpdateModal);
  $("update-modal-install").addEventListener("click", () => {
    hideUpdateModal();
    void installLauncherUpdate();
  });
  document.addEventListener("keydown", (event) => {
    if (event.key === "Escape" && !$("update-modal").hidden) hideUpdateModal();
  });
  $("close-to-tray").addEventListener("change", () => {
    void persistTraySettingsFromToggle();
  });
  $("hide-on-game-launch").addEventListener("change", () => {
    void persistTraySettingsFromToggle();
  });
  syncCloseButtonTitle();
  document.addEventListener("keydown", (event) => {
    if (event.target.matches("input, textarea, select") || event.altKey || event.ctrlKey || event.metaKey) return;
    const pageByKey = { "1": "play", "2": "settings" };
    if (pageByKey[event.key]) setPage(pageByKey[event.key]);
  });

  setPage("play");
  void checkLauncherUpdate(true);
}

init();
