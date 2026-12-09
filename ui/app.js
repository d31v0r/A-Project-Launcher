const previewListeners = Object.create(null);
const previewState = {
  memory_mb: 6144,
  custom_resolution: false,
  resolution_width: 1280,
  resolution_height: 720,
  fullscreen: false,
  close_to_tray: true,
  hide_on_game_launch: true,
  launcher_version: "0.5.10",
  data_directory: "%LOCALAPPDATA%\\A-Project Launcher"
};

const previewBuilds = [
  {
    id: "main",
    name: "Основная сборка",
    description: "A-Project",
    version: "1.0.0",
    minecraft_version: "1.20.1",
    forge_version: "47.4.29",
    recommended: true
  },
  {
    id: "technical",
    name: "Техническая сборка",
    description: "A-Project",
    version: "1.0.0",
    minecraft_version: "1.20.1",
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
const buildSelect = $("build-select");
const buildSelectValue = $("build-select-value");
const buildSelectMenu = $("build-select-menu");
const buildDropdown = $("build-dropdown");
const playButton = $("play-button");
const activityLog = $("activity-log");
const memoryRange = $("memory-range");
const memoryInput = $("memory-input");

let builds = [];
let selectedBuildId = "";
let catalogSource = "";
let busy = false;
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

function syncActivityCount() {
  const total = activityLog.children.length;
  $("activity-count").textContent = total === 0 ? "пусто" : `${total}`;
  $("clear-log").hidden = total === 0;
}

function setActivityOpen(open) {
  const panel = $("activity-panel");
  const toggle = $("activity-toggle");
  const body = $("activity-body");
  panel.classList.toggle("is-open", open);
  body.hidden = !open;
  toggle.setAttribute("aria-expanded", open ? "true" : "false");
}

function addLog(message, status = "info") {
  const entryStatus = ["success", "error"].includes(status) ? status : "info";
  const row = document.createElement("article");
  row.className = `log-entry log-${entryStatus}`;

  const mark = document.createElement("span");
  mark.className = "log-mark";
  mark.setAttribute("aria-hidden", "true");

  const meta = document.createElement("div");
  meta.className = "log-meta";

  const time = document.createElement("time");
  time.className = "log-time";
  time.dateTime = new Date().toISOString();
  time.textContent = new Date().toLocaleTimeString("ru-RU", { hour: "2-digit", minute: "2-digit", second: "2-digit" });

  const badge = document.createElement("span");
  badge.className = "log-badge";
  badge.textContent = entryStatus === "error" ? "ошибка" : entryStatus === "success" ? "готово" : "инфо";

  const text = document.createElement("p");
  text.className = "log-message";
  text.textContent = message;

  meta.append(time, badge);
  row.append(mark, meta, text);
  activityLog.prepend(row);
  while (activityLog.children.length > 60) activityLog.lastElementChild.remove();
  syncActivityCount();
}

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
  usernameInput.disabled = value;
  setBuildSelectDisabled(value || builds.length === 0);
  $("refresh-builds").disabled = value;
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

  const details = [
    build.minecraft_version ? `Minecraft ${build.minecraft_version}` : "",
    build.forge_version ? `Forge ${build.forge_version}` : ""
  ].filter(Boolean);

  $("main-title").textContent = build.name;
  $("main-subtitle").textContent = details.join(" · ");
  $("build-description").textContent = build.description || "";
  playButton.disabled = busy || !selectedBuildId;
  syncBuildSelectValue();
  renderBuildOptions();
  if (animateHero) replayClass(document.querySelector(".hero-column"), "is-refreshing");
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
    if (builds.length > 0 && forceRemote) {
      renderBuild();
      addLog(`Не удалось обновить каталог. ${error}`, "error");
      if (showMessage) showToast("Не удалось обновить список. Оставлена предыдущая версия.", true);
    } else {
      builds = [];
      selectedBuildId = "";
      renderBuildOptions();
      setBuildSelectDisabled(true);
      renderBuild();
      addLog(`Не удалось загрузить каталог. ${error}`, "error");
      if (showMessage) showToast(String(error), true);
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
  $("launcher-version").textContent = `v${settings.launcher_version || "0.5.10"}`;
  setMemoryGb(Math.round((settings.memory_mb || 6144) / 1024), "both");
  $("custom-resolution").checked = Boolean(settings.custom_resolution);
  $("resolution-width").value = settings.resolution_width || 1280;
  $("resolution-height").value = settings.resolution_height || 720;
  $("fullscreen").checked = Boolean(settings.fullscreen);
  $("close-to-tray").checked = settings.close_to_tray !== false;
  $("hide-on-game-launch").checked = settings.hide_on_game_launch !== false;
  renderResolutionState();
  syncCloseButtonTitle();
}

function syncCloseButtonTitle() {
  const closeToTray = $("close-to-tray").checked;
  const closeButton = $("win-close");
  closeButton.title = closeToTray ? "Свернуть в трей" : "Закрыть";
  closeButton.setAttribute("aria-label", closeButton.title);
}

async function saveSettings() {
  const button = $("save-settings");
  const memoryGb = setMemoryGb(memoryInput.value, "both");
  const memoryMb = memoryGb * 1024;
  const customResolution = $("custom-resolution").checked;
  const resolutionWidth = Number($("resolution-width").value);
  const resolutionHeight = Number($("resolution-height").value);

  if (customResolution && (!Number.isInteger(resolutionWidth) || !Number.isInteger(resolutionHeight)
      || resolutionWidth < 800 || resolutionWidth > 7680
      || resolutionHeight < 600 || resolutionHeight > 4320)) {
    showToast("Разрешение должно быть от 800×600 до 7680×4320.", true);
    return;
  }

  button.disabled = true;
  button.textContent = "Сохранение…";
  try {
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

async function startGame() {
  if (busy) return;
  const username = usernameInput.value.trim();
  if (!/^[A-Za-z0-9_]{3,16}$/.test(username)) {
    showToast("Ник должен содержать от 3 до 16 символов.", true);
    usernameInput.focus();
    return;
  }
  if (!selectedBuildId) {
    showToast("Сначала выбери сборку.", true);
    return;
  }

  try {
    setBusy(true);
    $("error-box").hidden = true;
    $("error-message").textContent = "";
    $("error-detail-text").textContent = "";
    $("progress-track").hidden = false;
    $("progress-fill").style.width = "1%";
    $("progress-message").textContent = "Подготовка Minecraft…";
    addLog(`Запуск сборки ${selectedBuildId} под ником ${username}.`);
    await invoke("start_game", { username, buildId: selectedBuildId });
    localStorage.setItem("a-project-username", username);
  } catch (error) {
    setBusy(false);
    $("error-message").textContent = String(error);
    const errorBox = $("error-box");
    errorBox.hidden = false;
    replayClass(errorBox, "is-entering");
    showToast(String(error), true);
    addLog(`Не удалось начать запуск. ${error}`, "error");
  }
}

function handleProgress(payload) {
  if (typeof payload.percent === "number") {
    $("progress-track").hidden = false;
    $("progress-fill").style.width = `${Math.max(0, Math.min(100, payload.percent))}%`;
  }
  $("progress-message").textContent = payload.message || "";

  if (payload.stage === "game-exited") {
    setBusy(false);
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
    setBusy(false);
    $("error-message").textContent = payload.message || "Не удалось запустить Minecraft.";
    const errorBox = $("error-box");
    errorBox.hidden = false;
    replayClass(errorBox, "is-entering");
    setActivityOpen(true);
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

async function checkLauncherUpdate(silent = false) {
  const button = $("check-updates");
  updateAvailable = false;
  button.disabled = true;
  button.textContent = "Проверка…";
  $("update-box").hidden = true;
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
  $("win-close").addEventListener("click", () => appWindow?.close());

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

  try {
    await loadSettings();
    await loadBuildCatalog(false);
    void loadBuildCatalog(false, true).catch(() => undefined);
  } catch (error) {
    addLog(`Ошибка инициализации. ${error}`, "error");
  }

  try {
    if (await invoke("get_launcher_status")) setBusy(true);
  } catch (error) {
    console.warn("Could not read launcher status", error);
  }

  $("nav-play").addEventListener("click", () => setPage("play"));
  $("nav-settings").addEventListener("click", () => setPage("settings"));
  $("refresh-builds").addEventListener("click", () => loadBuildCatalog(true));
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
  memoryRange.addEventListener("input", () => setMemoryGb(memoryRange.value, "range"));
  memoryInput.addEventListener("input", () => {
    if (memoryInput.value === "") return;
    setMemoryGb(memoryInput.value, "input");
  });
  memoryInput.addEventListener("change", () => setMemoryGb(memoryInput.value || MEMORY_MIN_GB, "both"));
  $("custom-resolution").addEventListener("change", renderResolutionState);
  $("save-settings").addEventListener("click", saveSettings);
  $("check-updates").addEventListener("click", () => checkLauncherUpdate(false));
  $("install-update").addEventListener("click", installLauncherUpdate);
  $("activity-toggle").addEventListener("click", () => {
    setActivityOpen(!$("activity-panel").classList.contains("is-open"));
  });
  $("clear-log").addEventListener("click", (event) => {
    event.stopPropagation();
    activityLog.replaceChildren();
    syncActivityCount();
    addLog("Журнал очищен.");
  });
  $("close-to-tray").addEventListener("change", syncCloseButtonTitle);
  syncActivityCount();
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
