export const DISCORD_LOGIN_BUTTON_LABEL = "Войти";
export const DISCORD_LOGIN_PENDING_LABEL = "Ожидание браузера…";
export const FALLBACK_DISCORD_INVITE_URL = "https://discord.gg/89zsuepPN";
export const FALLBACK_DEVELOPER_URL = "https://codexdev.ru";
export const DISCORD_INVITE_URL = FALLBACK_DISCORD_INVITE_URL;
export const DEVELOPER_URL = FALLBACK_DEVELOPER_URL;
export const PRESENCE_JOIN_BUTTON_LABEL = "Присоединиться";
export const PRESENCE_DEVELOPER_BUTTON_LABEL = "Разработчик";
export const PRESENCE_LARGE_IMAGE = "icon";
export const PRESENCE_IDLE_STATE = "Готов к запуску";
export const SIDEBAR_DEVELOPER_LINK_ID = "developer-link";

export function openExternalLinkInvoke(url) {
  return {
    command: "open_https_url",
    args: { url }
  };
}

export function presenceContract(branding = {}) {
  const discordInviteUrl = branding.discordInviteUrl || FALLBACK_DISCORD_INVITE_URL;
  const developerUrl = branding.developerUrl || FALLBACK_DEVELOPER_URL;
  return {
    buttons: [
      { label: PRESENCE_JOIN_BUTTON_LABEL, url: discordInviteUrl },
      { label: PRESENCE_DEVELOPER_BUTTON_LABEL, url: developerUrl }
    ],
    developerUrl,
    idleState: PRESENCE_IDLE_STATE,
    largeImage: PRESENCE_LARGE_IMAGE
  };
}
export const MEMORY_MIN_GB = 2;
export const MEMORY_MAX_GB = 12;
export const RESOLUTION_MIN_WIDTH = 800;
export const RESOLUTION_MAX_WIDTH = 7680;
export const RESOLUTION_MIN_HEIGHT = 600;
export const RESOLUTION_MAX_HEIGHT = 4320;
export const PAGES = ["play", "settings"];
export const NAV_BUTTON_IDS = ["nav-play", "nav-settings"];
export const WINDOW_CONTROL_IDS = ["win-minimize", "win-maximize", "win-close"];
export const TRAY_TOGGLE_IDS = ["close-to-tray", "hide-on-game-launch"];
export const SETTINGS_CONTROL_IDS = [
  "memory-range",
  "memory-input",
  "custom-resolution",
  "resolution-width",
  "resolution-height",
  "fullscreen",
  "close-to-tray",
  "hide-on-game-launch",
  "save-settings",
  "check-updates",
  "install-update",
  "update-modal",
  "update-modal-title",
  "update-modal-notes",
  "update-modal-later",
  "update-modal-install",
  "update-modal-dismiss"
];
export const PLAY_CONTROL_IDS = [
  "play-button",
  "build-select",
  "refresh-builds",
  "refresh-news",
  "username",
  "discord-login",
  "discord-logout"
];
export const NEWS_EMPTY_TEXT = "Пока нет опубликованных новостей";
export const NEWS_LOADING_TEXT = "Загружаем новости…";
export const NEWS_LINK_LABEL = "Открыть в Discord";
export const NEWS_UPDATED_TOAST = "Новости обновлены";

export function isAuthGateLocked(discordStatus) {
  return Boolean(discordStatus?.configured && !discordStatus?.logged_in);
}

export function discordLoginButtonLabel(pending) {
  return pending ? DISCORD_LOGIN_PENDING_LABEL : DISCORD_LOGIN_BUTTON_LABEL;
}

export function authGateHintText(pending) {
  return pending
    ? "Подтверди вход в Discord, затем разреши открыть A-Project Launcher."
    : "Войди через Discord, чтобы открыть лаунчер.";
}

export function closeWindowAction(closeToTrayEnabled) {
  return closeToTrayEnabled ? "hide-to-tray" : "quit-app";
}

export function closeButtonTitle(closeToTrayEnabled) {
  return closeToTrayEnabled ? "Свернуть в трей" : "Закрыть";
}

export function closeButtonInvoke(closeToTrayEnabled) {
  return {
    command: "handle_window_close",
    args: { closeToTray: Boolean(closeToTrayEnabled) }
  };
}

export function trayToggleMustPersistImmediately() {
  return true;
}

export function assertCloseWorksForBothTrayPositions(invokeClose) {
  const trayOn = invokeClose(true);
  const trayOff = invokeClose(false);
  if (!trayOn || trayOn.action !== "hide-to-tray") {
    throw new Error("Close with tray ON must hide to tray");
  }
  if (!trayOff || trayOff.action !== "quit-app") {
    throw new Error("Close with tray OFF must quit app");
  }
  return true;
}

export function catalogErrorKeepsBuilds(buildsLength, forceRemote) {
  return buildsLength > 0 && forceRemote === true;
}

export function catalogRefreshErrorToast(detail) {
  return `Не удалось обновить список: ${String(detail || "неизвестная ошибка")}`;
}

export function nextMonotonicProgress(highWater, percent, status, stage) {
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

export function formatProgressMessage(message, percent) {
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

export function memoryChangeMustPersistImmediately() {
  return true;
}

export const MEMORY_PERSIST_DEBOUNCE_MS = 400;

export function clampMemoryGb(value) {
  const parsed = Number(value);
  if (!Number.isFinite(parsed)) return MEMORY_MIN_GB;
  return Math.max(MEMORY_MIN_GB, Math.min(MEMORY_MAX_GB, Math.round(parsed)));
}

export function memoryGbToMb(gb) {
  return clampMemoryGb(gb) * 1024;
}

export function memoryMbToGb(mb) {
  return clampMemoryGb(Math.round(Number(mb || 0) / 1024));
}

export function validateCustomResolution(customResolution, width, height) {
  if (!customResolution) {
    return { ok: true };
  }
  const resolutionWidth = Number(width);
  const resolutionHeight = Number(height);
  if (
    !Number.isInteger(resolutionWidth) ||
    !Number.isInteger(resolutionHeight) ||
    resolutionWidth < RESOLUTION_MIN_WIDTH ||
    resolutionWidth > RESOLUTION_MAX_WIDTH ||
    resolutionHeight < RESOLUTION_MIN_HEIGHT ||
    resolutionHeight > RESOLUTION_MAX_HEIGHT
  ) {
    return {
      ok: false,
      message: "Разрешение должно быть от 800×600 до 7680×4320."
    };
  }
  return { ok: true, width: resolutionWidth, height: resolutionHeight };
}

export function buildSaveGameSettingsPayload({
  memoryGb,
  customResolution,
  resolutionWidth,
  resolutionHeight,
  fullscreen,
  closeToTray,
  hideOnGameLaunch
}) {
  const resolution = validateCustomResolution(
    customResolution,
    resolutionWidth,
    resolutionHeight
  );
  if (!resolution.ok) {
    return { ok: false, message: resolution.message };
  }
  return {
    ok: true,
    command: "save_game_settings",
    args: {
      memoryMb: memoryGbToMb(memoryGb),
      customResolution: Boolean(customResolution),
      resolutionWidth: Number(resolutionWidth),
      resolutionHeight: Number(resolutionHeight),
      fullscreen: Boolean(fullscreen),
      closeToTray: Boolean(closeToTray),
      hideOnGameLaunch: Boolean(hideOnGameLaunch)
    }
  };
}

export function validateStartGame({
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

export function startGameFailureToast(reason) {
  switch (reason) {
    case "discord-login-required":
      return "Сначала войди через Discord.";
    case "discord-nick-invalid":
      return "Ник из Discord не подходит для Minecraft. Выйди и войди снова.";
    case "nick-invalid":
      return "Ник должен содержать от 3 до 16 символов.";
    case "build-required":
      return "Сначала выбери сборку.";
    case "busy":
      return null;
    default:
      return null;
  }
}

export function startGameInvoke(username, buildId) {
  return {
    command: "start_game",
    args: { username, buildId }
  };
}

export function buildOptionLabel(build) {
  return build.recommended ? `${build.name} · рекоменд.` : build.name;
}

export function selectBuildInvoke(buildId) {
  return {
    command: "select_build",
    args: { buildId }
  };
}

export function loadCatalogInvoke(forceRemote) {
  return {
    command: "load_build_catalog",
    args: { forceRefresh: Boolean(forceRemote) }
  };
}

export function loadNewsInvoke(forceRefresh) {
  return {
    command: "get_news_feed",
    args: { forceRefresh: Boolean(forceRefresh) }
  };
}

export function friendlyNewsError(error) {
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

export function httpsNewsUrl(url) {
  const value = String(url || "").trim();
  return value.startsWith("https://") ? value : null;
}

export function formatNewsDate(value) {
  const parsed = Date.parse(value);
  if (Number.isNaN(parsed)) return value || "";
  return new Date(parsed).toLocaleString("ru-RU", {
    day: "2-digit",
    month: "short",
    hour: "2-digit",
    minute: "2-digit"
  });
}

export function newsEmptyMessage(source) {
  const label = String(source || "").trim();
  return label ? `Пока нет новостей · ${label}` : NEWS_EMPTY_TEXT;
}

export function newsFeedView({ items, source, error }) {
  const list = Array.isArray(items) ? items : [];
  if (error) {
    const message = friendlyNewsError(error);
    if (list.length === 0) {
      return { kind: "error", message, items: [], toast: null };
    }
    return {
      kind: "stale",
      message: String(source || "").trim() || "Discord",
      items: list,
      toast: message
    };
  }
  if (list.length === 0) {
    return { kind: "empty", message: newsEmptyMessage(source), items: [], toast: null };
  }
  return {
    kind: "ready",
    message: String(source || "").trim() || "Discord",
    items: list,
    toast: null
  };
}

export function renderNewsItems(document, list, items) {
  list.replaceChildren();
  const fragment = document.createDocumentFragment();
  for (const entry of items) {
    const row = document.createElement("li");
    row.className = "news-item";
    const meta = document.createElement("div");
    meta.className = "news-meta";
    const author = document.createElement("span");
    author.className = "news-author";
    author.textContent = String(entry?.author || "").trim() || "A-Project";
    const published = document.createElement("time");
    published.dateTime = entry?.published_at || "";
    published.textContent = formatNewsDate(entry?.published_at);
    meta.append(author, published);
    const title = document.createElement("h3");
    title.className = "news-title";
    title.textContent = entry?.title || "";
    const body = document.createElement("p");
    body.className = "news-body";
    body.textContent = entry?.body || "";
    row.append(meta, title, body);
    const url = httpsNewsUrl(entry?.url);
    if (url) {
      const link = document.createElement("button");
      link.type = "button";
      link.className = "news-link";
      link.dataset.url = url;
      link.textContent = NEWS_LINK_LABEL;
      row.append(link);
    }
    fragment.append(row);
  }
  list.append(fragment);
}

export function discordStatusInvoke(command) {
  return { command, args: {} };
}

export function progressPercentWidth(percent) {
  if (typeof percent !== "number" || !Number.isFinite(percent)) {
    return null;
  }
  return `${Math.max(0, Math.min(100, percent))}%`;
}

export function progressEndsBusy(payload) {
  if (!payload) return false;
  if (payload.stage === "game-exited") return true;
  return payload.status === "error";
}

export function progressMarksLaunched(payload) {
  return payload?.status === "success" && payload?.stage !== "game-exited";
}

export function progressShowsErrorPanel(payload) {
  return Boolean(payload && payload.status === "error" && payload.stage !== "game-exited");
}

export function resolvePlayUsername(discordStatus, usernameInputValue) {
  if (discordStatus?.configured) {
    return String(discordStatus.minecraft_username || "").trim();
  }
  return String(usernameInputValue || "").trim();
}

export function formatBuildSubtitle(build) {
  if (!build) return "";
  const loaderName =
    build.loader_type === "neoforge"
      ? "NeoForge"
      : build.loader_type === "fabric"
        ? "Fabric"
        : "Forge";
  const loaderVersion = build.loader_version || build.forge_version || "";
  return `Minecraft ${build.minecraft_version || "?"} · ${loaderName} ${loaderVersion}`.trim();
}

export const FORBIDDEN_UNDEFINED_CALLS = ["setActivityOpen("];

export function updaterNotConfiguredToast(silent) {
  return silent ? null : "Автообновление недоступно в этой сборке.";
}

export function updaterNoUpdateToast(silent) {
  return silent ? null : "Обновлений нет.";
}

export function updaterAvailableToast(version) {
  return `Доступна версия ${version}`;
}

export function updaterInstallHint(errorText) {
  const text = String(errorText || "");
  if (/different key|другой ключ|signature/i.test(text)) {
    return "Ключ обновления не совпадает. Установи новую версию вручную с GitHub Releases.";
  }
  return text;
}

export function discordRevokedToast() {
  return "Доступ Discord отозван. Войди снова.";
}

export function isValidMinecraftNick(value) {
  return /^[A-Za-z0-9_]{3,16}$/.test(String(value || "").trim());
}

export function shouldKeepSavedUsername(value) {
  return isValidMinecraftNick(value);
}

export function pageIsValid(name) {
  return PAGES.includes(name);
}

export function navButtonForPage(name) {
  if (name === "play") return "nav-play";
  if (name === "settings") return "nav-settings";
  return null;
}

export function maximizeButtonTitle(maximized) {
  return maximized ? "Свернуть в окно" : "Развернуть";
}

export function busyDisablesControls(controlIds = SETTINGS_CONTROL_IDS) {
  return controlIds.slice();
}

export const UI_BOOT_SEQUENCE = [
  "launcher-listeners",
  "discord-listeners",
  "loadSettings",
  "loadCatalog",
  "refreshDiscordAuth"
];

export async function runUiBootSequence(steps) {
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

export const REQUIRED_INVOKE_COMMANDS = [
  "load_settings",
  "save_game_settings",
  "load_build_catalog",
  "select_build",
  "get_launcher_status",
  "get_discord_auth_status",
  "start_discord_login",
  "logout_discord",
  "start_game",
  "check_launcher_update",
  "install_launcher_update",
  "quit_launcher",
  "handle_window_close",
  "open_https_url",
  "get_news_feed"
];

export const REQUIRED_EVENT_BINDINGS = [
  { needle: '$("win-close").addEventListener("click"', mustContain: "handle_window_close" },
  { needle: '$("win-minimize").addEventListener("click"', mustContain: "minimize" },
  { needle: '$("win-maximize").addEventListener("click"', mustContain: "toggleMaximize" },
  {
    needle: '$("close-to-tray").addEventListener("change"',
    mustContain: "persistTraySettingsFromToggle"
  },
  {
    needle: '$("hide-on-game-launch").addEventListener("change"',
    mustContain: "persistTraySettingsFromToggle"
  },
  { needle: '$("nav-play").addEventListener("click"', mustContain: 'setPage("play")' },
  { needle: '$("nav-settings").addEventListener("click"', mustContain: 'setPage("settings")' },
  {
    needle: '$("refresh-builds").addEventListener("click"',
    mustContain: "loadNews(true, false)"
  },
  {
    needle: '$("refresh-news").addEventListener("click"',
    mustContain: "loadNews(true, true)"
  },
  { needle: "playButton.addEventListener(\"click\", startGame)", mustContain: "startGame" },
  { needle: '$("save-settings").addEventListener("click"', mustContain: "saveSettings" },
  {
    needle: '$("check-updates").addEventListener("click"',
    mustContain: "checkLauncherUpdate(false)"
  },
  {
    needle: '$("install-update").addEventListener("click"',
    mustContain: "installLauncherUpdate"
  },
  {
    needle: '$("update-modal-later").addEventListener("click"',
    mustContain: "hideUpdateModal"
  },
  {
    needle: '$("update-modal-install").addEventListener("click"',
    mustContain: "installLauncherUpdate"
  },

  {
    needle: "discordLoginButton.addEventListener(\"click\"",
    mustContain: "startDiscordLogin"
  },
  {
    needle: "discordLogoutButton.addEventListener(\"click\"",
    mustContain: "logoutDiscord"
  },
  {
    needle: "usernameInput.addEventListener(\"keydown\"",
    mustContain: "startGame"
  },
  {
    needle: "memoryRange.addEventListener(\"input\"",
    mustContain: "scheduleMemoryPersist"
  },
  {
    needle: "memoryInput.addEventListener(\"change\"",
    mustContain: "scheduleMemoryPersist"
  },
  {
    needle: '$("custom-resolution").addEventListener("change"',
    mustContain: "renderResolutionState"
  },
  {
    needle: '$("developer-link").addEventListener("click"',
    mustContain: "developerUrl"
  }
];
