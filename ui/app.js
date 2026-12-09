const previewListeners = Object.create(null);
const previewState = {
  memory_mb: 6144,
  custom_resolution: false,
  resolution_width: 1280,
  resolution_height: 720,
  fullscreen: false,
  launcher_version: "0.5.4",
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

const previewMods = {
  main: [
    { name: "AppleSkin", filename: "appleskin-example.jar" },
    { name: "Example Mod", filename: "example-mod.jar" },
    { name: "JEI", filename: "jei-example.jar" }
  ],
  technical: [
    { name: "Example Core", filename: "example-core.jar" },
    { name: "Example Tools", filename: "example-tools.jar" }
  ]
};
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
    case "get_build_mods":
      return {
        build: previewBuilds.find((item) => item.id === args.buildId) || previewBuilds[0],
        mods: previewMods[args.buildId] || []
      };
    case "get_local_build_statuses":
      return previewBuilds.map((build) => ({
        id: build.id,
        name: build.name,
        version: build.version,
        minecraft_version: build.minecraft_version,
        forge_version: build.forge_version,
        recommended: build.recommended,
        selected: build.id === previewBuildId,
        instance_present: build.id === "main",
        game_present: build.id === "main",
        managed_file_count: build.id === "main" ? 1 : 0
      }));
    case "get_install_diagnostics": {
      const build = previewBuilds.find((item) => item.id === args.buildId) || previewBuilds[0];
      return {
        build_id: build.id,
        build_name: build.name,
        data_directory: previewState.data_directory,
        checks: [
          { name: "Java 17", path: "runtime-java17/java.exe", present: true },
          { name: "Game directory", path: `instances/${build.id}/game`, present: build.id === "main" }
        ],
        forge_installer_log: null,
        forge_debug_log: null,
        ok_count: build.id === "main" ? 2 : 1,
        missing_count: build.id === "main" ? 0 : 1
      };
    }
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
            url: null
          },
          {
            id: "preview-2",
            title: "Сборка обновлена",
            body: "Основная сборка получила новые моды и фиксы. Список доступен в разделе «Моды».",
            author: "Админ",
            published_at: "2026-03-08T18:30:00Z",
            url: null
          }
        ]
      };
    case "open_launcher_target":
      return null;
    case "open_https_url":
      if (args.url) window.open(args.url, "_blank", "noopener,noreferrer");
      return null;
    case "save_game_settings":
      Object.assign(previewState, {
        memory_mb: args.memoryMb,
        custom_resolution: args.customResolution,
        resolution_width: args.resolutionWidth,
        resolution_height: args.resolutionHeight,
        fullscreen: args.fullscreen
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
const playButton = $("play-button");
const activityLog = $("activity-log");

let builds = [];
let selectedBuildId = "";
let catalogSource = "";
let modsCache = [];
let newsItems = [];
let newsSource = "";
let localBuildStatuses = [];
let diagnosticsReport = null;
let serviceSelectedBuildId = "";
let busy = false;
let updateAvailable = false;
let downloadedUpdateBytes = 0;
let toastTimer;

function showToast(message, isError = false) {
  const toast = $("toast");
  toast.textContent = message;
  toast.classList.toggle("error", isError);
  toast.classList.add("show");
  clearTimeout(toastTimer);
  toastTimer = setTimeout(() => toast.classList.remove("show"), 3300);
}

function addLog(message, status = "info") {
  const row = document.createElement("div");
  row.className = `log-entry ${status}`;
  row.textContent = `${new Date().toLocaleTimeString("ru-RU", { hour: "2-digit", minute: "2-digit" })}  ${message}`;
  activityLog.prepend(row);
  while (activityLog.children.length > 60) activityLog.lastElementChild.remove();
}

function setPage(name) {
  const pages = ["play", "mods", "service", "settings"];
  if (!pages.includes(name)) return;

  for (const page of pages) {
    $(`page-${page}`).hidden = page !== name;
    const nav = $(`nav-${page}`);
    nav.classList.toggle("active", page === name);
    if (page === name) nav.setAttribute("aria-current", "page");
    else nav.removeAttribute("aria-current");
  }

  $("refresh-builds").hidden = name !== "play";
  $("refresh-mods").hidden = name !== "mods";
  $("refresh-service").hidden = name !== "service";
  $("topbar-context").textContent = ({
    play: "A-Project",
    mods: "Моды",
    service: "Сервис",
    settings: "Настройки"
  })[name];

  if (name === "mods" && selectedBuildId) void loadMods(false);
  if (name === "service") void refreshServicePanel(false);
}

function setBusy(value) {
  busy = value;
  playButton.disabled = value || !selectedBuildId;
  usernameInput.disabled = value;
  buildSelect.disabled = value || builds.length === 0;
  $("mods-button").disabled = value;
  $("refresh-builds").disabled = value;
  $("refresh-mods").disabled = value;
  $("refresh-news").disabled = value;
  $("refresh-service").disabled = value;
  $("run-diagnostics").disabled = value;
  $("select-service-build").disabled = value;
  $("copy-diagnostics").disabled = value;
  $("open-data").disabled = value;
  $("open-logs").disabled = value;
  $("open-instance").disabled = value;
  $("open-game").disabled = value;
  $("open-forge-log").disabled = value;
  $("memory-range").disabled = value;
  $("custom-resolution").disabled = value;
  $("resolution-width").disabled = value;
  $("resolution-height").disabled = value;
  $("fullscreen").disabled = value;
  $("save-settings").disabled = value;
  $("check-updates").disabled = value;
  $("install-update").disabled = value || !updateAvailable;
  $("play-button-label").textContent = value ? "Подготовка…" : "Играть";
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

function renderNews() {
  const list = $("news-list");
  const state = $("news-state");
  list.replaceChildren();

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
    author.textContent = entry.author || "A-Project";
    const published = document.createElement("span");
    published.textContent = formatNewsDate(entry.published_at);
    meta.append(author, published);

    const title = document.createElement("h3");
    title.className = "news-title";
    title.textContent = entry.title;

    const body = document.createElement("p");
    body.className = "news-body";
    body.textContent = entry.body;

    row.append(meta, title, body);
    if (entry.url) {
      const link = document.createElement("button");
      link.type = "button";
      link.className = "news-link";
      link.textContent = "Открыть в Discord";
      link.addEventListener("click", () => {
        void openHttpsUrl(entry.url);
      });
      row.append(link);
    }
    fragment.append(row);
  }
  list.append(fragment);
}

async function openHttpsUrl(url) {
  try {
    await invoke("open_https_url", { url });
  } catch (error) {
    showToast(friendlyNewsError(error), true);
    addLog(`Не удалось открыть ссылку. ${error}`, "error");
  }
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

async function loadNews(forceRefresh = false) {
  const button = $("refresh-news");
  button.disabled = true;
  $("news-state").textContent = "Загружаем новости…";

  try {
    const response = await invoke("get_news_feed", { forceRefresh });
    newsItems = Array.isArray(response.items) ? response.items : [];
    newsSource = response.source || "";
    renderNews();
    if (forceRefresh) showToast("Новости обновлены");
  } catch (error) {
    const message = friendlyNewsError(error);
    if (newsItems.length === 0) {
      $("news-list").replaceChildren();
      $("news-state").textContent = message;
    } else {
      renderNews();
      showToast(message, true);
    }
    addLog(`Новости: ${String(error)}`, "error");
  } finally {
    button.disabled = busy;
  }
}

function renderBuild() {
  const build = builds.find((item) => item.id === selectedBuildId);
  if (!build) {
    $("main-title").textContent = "Сборки недоступны";
    $("main-subtitle").textContent = "";
    $("build-description").textContent = "Проверь подключение и обнови список сборок.";
    playButton.disabled = true;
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
  if ($("page-mods").hidden === false) {
    $("mods-build-context").textContent = `${build.name}${build.version ? ` · ${build.version}` : ""}`;
  }
}

async function loadBuildCatalog(showMessage = false, forceRemote = showMessage) {
  const button = $("refresh-builds");
  button.disabled = true;
  button.querySelector("span").textContent = "Загрузка…";

  try {
    const response = await invoke("load_build_catalog", { forceRefresh: forceRemote });
    builds = response.builds || [];
    selectedBuildId = response.selected_build_id || builds[0]?.id || "";
    catalogSource = response.source || "";
    if (!serviceSelectedBuildId) serviceSelectedBuildId = selectedBuildId;
    buildSelect.replaceChildren();

    for (const build of builds) {
      const option = document.createElement("option");
      option.value = build.id;
      option.textContent = build.recommended ? `${build.name} · рекоменд.` : build.name;
      buildSelect.append(option);
    }

    buildSelect.value = selectedBuildId;
    buildSelect.disabled = busy || builds.length === 0;
    renderBuild();
    addLog(`Каталог загружен (${catalogSource || "источник неизвестен"}). Сборок: ${builds.length}.`);
    if (showMessage) showToast("Список сборок обновлён");

    if (!$("page-mods").hidden) await loadMods(false);
    if (!$("page-service").hidden) await refreshServicePanel(false);
    return true;
  } catch (error) {
    if (builds.length > 0 && forceRemote) {
      renderBuild();
      addLog(`Не удалось обновить каталог. ${error}`, "error");
      if (showMessage) showToast("Не удалось обновить список. Оставлена предыдущая версия.", true);
    } else {
      builds = [];
      selectedBuildId = "";
      buildSelect.replaceChildren(new Option("Сборки недоступны", ""));
      renderBuild();
      addLog(`Не удалось загрузить каталог. ${error}`, "error");
      if (showMessage) showToast(String(error), true);
    }
    return false;
  } finally {
    button.disabled = busy;
    button.querySelector("span").textContent = "Обновить сборки";
  }
}

async function chooseBuild() {
  const nextId = buildSelect.value;
  if (!nextId || nextId === selectedBuildId) return;

  try {
    const response = await invoke("select_build", { buildId: nextId });
    selectedBuildId = response.selected_build_id;
    builds = response.builds || builds;
    if (response.source) catalogSource = response.source;
    serviceSelectedBuildId = selectedBuildId;
    modsCache = [];
    renderBuild();
    if (!$("page-mods").hidden) await loadMods(false);
    if (!$("page-service").hidden) await refreshServicePanel(false);
    addLog(`Выбрана сборка ${nextId}.`);
  } catch (error) {
    buildSelect.value = selectedBuildId;
    showToast(String(error), true);
  }
}

function pluralMods(count) {
  const mod10 = count % 10;
  const mod100 = count % 100;
  if (mod10 === 1 && mod100 !== 11) return `${count} мод`;
  if (mod10 >= 2 && mod10 <= 4 && (mod100 < 12 || mod100 > 14)) return `${count} мода`;
  return `${count} модов`;
}

function renderMods() {
  const query = $("mod-search").value.trim().toLocaleLowerCase("ru-RU");
  const list = $("mod-list");
  const filtered = modsCache.filter((item) =>
    `${item.name || ""} ${item.filename || ""}`.toLocaleLowerCase("ru-RU").includes(query)
  );
  list.replaceChildren();
  $("mods-count").textContent = modsCache.length ? pluralMods(modsCache.length) : "";

  const fragment = document.createDocumentFragment();
  for (const mod of filtered) {
    const row = document.createElement("li");
    row.className = "mod-row";

    const name = document.createElement("span");
    name.className = "mod-name";
    name.textContent = mod.name || mod.filename || "Без названия";

    const filename = document.createElement("span");
    filename.className = "mod-file";
    filename.textContent = mod.filename || "";

    row.append(name, filename);
    fragment.append(row);
  }
  list.append(fragment);

  if (modsCache.length === 0) {
    $("mods-state").textContent = "В манифесте этой сборки нет файлов в mods/.";
  } else if (filtered.length === 0) {
    $("mods-state").textContent = "По этому запросу ничего не найдено.";
  } else {
    $("mods-state").textContent = `${pluralMods(modsCache.length)} в манифесте выбранной сборки`;
  }
}

async function loadMods(showMessage = false) {
  const button = $("refresh-mods");
  button.disabled = true;
  button.querySelector("span").textContent = "Загрузка…";
  $("mods-state").textContent = "Загружаем манифест сборки…";
  $("mod-list").replaceChildren();
  $("mods-count").textContent = "";

  try {
    if (!selectedBuildId) throw new Error("Сначала загрузи каталог сборок.");
    const response = await invoke("get_build_mods", { buildId: selectedBuildId });
    modsCache = Array.isArray(response.mods) ? response.mods : [];
    const build = response.build;
    if (build?.name) {
      $("mods-build-context").textContent = `${build.name}${build.version ? ` · ${build.version}` : ""}`;
    }
    renderMods();
    if (showMessage) showToast("Список модов обновлён");
    return true;
  } catch (error) {
    modsCache = [];
    $("mods-state").textContent = `Не удалось получить список модов. ${String(error)}`;
    addLog(`Не удалось загрузить список модов. ${error}`, "error");
    if (showMessage) showToast("Не удалось загрузить список модов", true);
    return false;
  } finally {
    button.disabled = busy;
    button.querySelector("span").textContent = "Обновить список";
  }
}

function renderMemoryValue() {
  $("memory-value").textContent = `${$("memory-range").value} ГБ`;
}

function renderResolutionState() {
  $("resolution-fields").hidden = !$("custom-resolution").checked;
}

async function loadSettings() {
  const settings = await invoke("load_settings");
  $("launcher-version").textContent = `v${settings.launcher_version || "0.5.4"}`;
  $("memory-range").value = Math.max(2, Math.min(12, Math.round((settings.memory_mb || 6144) / 1024)));
  $("custom-resolution").checked = Boolean(settings.custom_resolution);
  $("resolution-width").value = settings.resolution_width || 1280;
  $("resolution-height").value = settings.resolution_height || 720;
  $("fullscreen").checked = Boolean(settings.fullscreen);
  if (settings.data_directory) $("settings-path").textContent = settings.data_directory;
  renderMemoryValue();
  renderResolutionState();
}

async function saveSettings() {
  const button = $("save-settings");
  const memoryMb = Number($("memory-range").value) * 1024;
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
      fullscreen: $("fullscreen").checked
    });
    $("memory-range").value = Math.round((settings.memory_mb || memoryMb) / 1024);
    renderMemoryValue();
    button.textContent = "Сохранено";
    showToast("Настройки Minecraft сохранены");
    addLog("Настройки Minecraft сохранены.", "success");
    setTimeout(() => { button.textContent = "Сохранить настройки"; }, 1400);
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
    $("error-box").hidden = false;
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
    $("error-box").hidden = false;
    $("page-play").querySelector(".activity-panel")?.setAttribute("open", "");
    showToast("Не удалось запустить Minecraft", true);
    addLog(payload.message || "Ошибка запуска", "error");
    return;
  }

  if (payload.status === "success") {
    $("play-button-label").textContent = "Minecraft запущен";
    $("progress-fill").style.width = "100%";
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

async function selectServiceBuildForPlay() {
  if (!serviceSelectedBuildId) {
    showToast("Сначала выбери сборку в списке.", true);
    return;
  }
  try {
    buildSelect.value = serviceSelectedBuildId;
    await chooseBuild();
    setPage("play");
    showToast(`Выбрана сборка ${serviceSelectedBuildId}`);
  } catch (error) {
    showToast(String(error), true);
  }
}

function renderServiceBuilds() {
  const list = $("service-build-list");
  list.replaceChildren();
  $("service-build-count").textContent = localBuildStatuses.length
    ? `${localBuildStatuses.length}`
    : "";

  const fragment = document.createDocumentFragment();
  for (const build of localBuildStatuses) {
    const row = document.createElement("button");
    row.type = "button";
    row.className = `service-build-row${build.id === serviceSelectedBuildId ? " active" : ""}`;
    row.dataset.buildId = build.id;

    const title = document.createElement("div");
    title.className = "service-build-title";
    const name = document.createElement("span");
    name.textContent = build.name;
    const pill = document.createElement("span");
    pill.className = `service-pill${build.instance_present ? " ok" : " missing"}`;
    pill.textContent = build.instance_present ? "локально" : "нет данных";
    title.append(name, pill);

    const meta = document.createElement("div");
    meta.className = "service-build-meta";
    meta.textContent = [
      build.version ? `v${build.version}` : null,
      build.minecraft_version ? `MC ${build.minecraft_version}` : null,
      build.forge_version ? `Forge ${build.forge_version}` : null,
      build.selected ? "выбрана" : null,
      `${build.managed_file_count} упр. файлов`
    ].filter(Boolean).join(" · ");

    row.append(title, meta);
    row.addEventListener("click", () => {
      serviceSelectedBuildId = build.id;
      renderServiceBuilds();
      void runDiagnostics(false);
    });
    fragment.append(row);
  }
  list.append(fragment);

  if (localBuildStatuses.length === 0) {
    $("diagnostics-note").textContent = "Каталог пуст или недоступен. Сначала обнови сборки на экране Игра.";
  }
}

function renderDiagnostics(report) {
  diagnosticsReport = report;
  const list = $("diagnostics-list");
  list.replaceChildren();

  if (!report) {
    $("diagnostics-summary").textContent = "";
    $("diagnostics-note").textContent = "Выбери сборку слева, чтобы проверить установку.";
    return;
  }

  $("diagnostics-summary").textContent = `${report.ok_count}/${report.ok_count + report.missing_count}`;
  $("diagnostics-note").textContent = report.missing_count
    ? `${report.build_name}: не хватает ${report.missing_count} пунктов. Открой журналы или перезапусти установку через Играть.`
    : `${report.build_name}: все ключевые файлы на месте.`;

  for (const check of report.checks || []) {
    const row = document.createElement("li");
    row.className = "diagnostics-row";

    const status = document.createElement("span");
    status.className = `diagnostics-status${check.present ? " ok" : " missing"}`;
    status.textContent = check.present ? "OK" : "НЕТ";

    const copy = document.createElement("div");
    copy.className = "diagnostics-copy";
    const title = document.createElement("strong");
    title.textContent = check.name;
    const path = document.createElement("span");
    path.textContent = check.path;
    copy.append(title, path);
    row.append(status, copy);
    list.append(row);
  }
}

async function refreshServicePanel(showMessage = false) {
  const button = $("refresh-service");
  button.disabled = true;
  button.querySelector("span").textContent = "Загрузка…";
  try {
    localBuildStatuses = await invoke("get_local_build_statuses");
    if (!serviceSelectedBuildId) {
      serviceSelectedBuildId = localBuildStatuses.find((item) => item.selected)?.id
        || localBuildStatuses[0]?.id
        || selectedBuildId
        || "";
    }
    renderServiceBuilds();
    if (serviceSelectedBuildId) await runDiagnostics(false);
    if (showMessage) showToast("Статус сборок обновлён");
  } catch (error) {
    localBuildStatuses = [];
    renderServiceBuilds();
    renderDiagnostics(null);
    addLog(`Не удалось обновить сервисный статус. ${error}`, "error");
    if (showMessage) showToast(String(error), true);
  } finally {
    button.disabled = busy;
    button.querySelector("span").textContent = "Обновить статус";
  }
}

async function runDiagnostics(showMessage = true) {
  if (!serviceSelectedBuildId) {
    renderDiagnostics(null);
    if (showMessage) showToast("Сначала выбери сборку.", true);
    return;
  }
  $("run-diagnostics").disabled = true;
  try {
    const report = await invoke("get_install_diagnostics", { buildId: serviceSelectedBuildId });
    renderDiagnostics(report);
    addLog(`Диагностика ${report.build_id}: OK ${report.ok_count}, нет ${report.missing_count}.`);
    if (showMessage) {
      showToast(report.missing_count ? "Есть отсутствующие файлы" : "Установка выглядит целой", Boolean(report.missing_count));
    }
  } catch (error) {
    renderDiagnostics(null);
    addLog(`Ошибка диагностики. ${error}`, "error");
    if (showMessage) showToast(String(error), true);
  } finally {
    $("run-diagnostics").disabled = busy;
  }
}

async function openLauncherTarget(target) {
  try {
    await invoke("open_launcher_target", {
      target,
      buildId: ["instance", "game"].includes(target) ? serviceSelectedBuildId || selectedBuildId : null
    });
  } catch (error) {
    showToast(String(error), true);
    addLog(`Не удалось открыть ${target}. ${error}`, "error");
  }
}

async function copyDiagnosticsReport() {
  if (!diagnosticsReport) {
    showToast("Сначала выполни диагностику.", true);
    return;
  }
  const lines = [
    `A-Project Launcher diagnostics`,
    `Build: ${diagnosticsReport.build_id} (${diagnosticsReport.build_name})`,
    `Data: ${diagnosticsReport.data_directory}`,
    `OK: ${diagnosticsReport.ok_count}, missing: ${diagnosticsReport.missing_count}`,
    "",
    ...diagnosticsReport.checks.map((check) => `[${check.present ? "OK" : "MISSING"}] ${check.name}\n  ${check.path}`),
  ];
  if (diagnosticsReport.forge_installer_log) lines.push("", `Forge installer log: ${diagnosticsReport.forge_installer_log}`);
  if (diagnosticsReport.forge_debug_log) lines.push(`Forge debug log: ${diagnosticsReport.forge_debug_log}`);
  try {
    await navigator.clipboard.writeText(lines.join("\n"));
    showToast("Отчёт скопирован");
  } catch (error) {
    showToast(`Не удалось скопировать: ${error}`, true);
  }
}

async function init() {
  if (!hasTauri) $("preview-indicator").hidden = false;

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
    await Promise.all([loadBuildCatalog(false), loadNews(false)]);
  } catch (error) {
    addLog(`Ошибка инициализации. ${error}`, "error");
  }

  try {
    if (await invoke("get_launcher_status")) setBusy(true);
  } catch (error) {
    console.warn("Could not read launcher status", error);
  }

  $("nav-play").addEventListener("click", () => setPage("play"));
  $("nav-mods").addEventListener("click", () => setPage("mods"));
  $("nav-service").addEventListener("click", () => setPage("service"));
  $("nav-settings").addEventListener("click", () => setPage("settings"));
  $("mods-button").addEventListener("click", () => setPage("mods"));
  $("refresh-builds").addEventListener("click", () => loadBuildCatalog(true));
  $("refresh-news").addEventListener("click", () => loadNews(true));
  $("refresh-mods").addEventListener("click", () => loadMods(true));
  $("refresh-service").addEventListener("click", () => refreshServicePanel(true));
  $("select-service-build").addEventListener("click", () => selectServiceBuildForPlay());
  $("run-diagnostics").addEventListener("click", () => runDiagnostics(true));
  $("copy-diagnostics").addEventListener("click", () => copyDiagnosticsReport());
  $("open-data").addEventListener("click", () => openLauncherTarget("data"));
  $("open-logs").addEventListener("click", () => openLauncherTarget("logs"));
  $("open-instance").addEventListener("click", () => openLauncherTarget("instance"));
  $("open-game").addEventListener("click", () => openLauncherTarget("game"));
  $("open-forge-log").addEventListener("click", () => openLauncherTarget("forge-log"));
  buildSelect.addEventListener("change", chooseBuild);
  playButton.addEventListener("click", startGame);
  usernameInput.addEventListener("keydown", (event) => { if (event.key === "Enter") startGame(); });
  let modSearchTimer = 0;
  $("mod-search").addEventListener("input", () => {
    window.clearTimeout(modSearchTimer);
    modSearchTimer = window.setTimeout(renderMods, 80);
  });
  $("memory-range").addEventListener("input", renderMemoryValue);
  $("custom-resolution").addEventListener("change", renderResolutionState);
  $("save-settings").addEventListener("click", saveSettings);
  $("check-updates").addEventListener("click", () => checkLauncherUpdate(false));
  $("install-update").addEventListener("click", installLauncherUpdate);
  $("clear-log").addEventListener("click", () => {
    activityLog.replaceChildren();
    addLog("Журнал очищен.");
  });
  document.addEventListener("keydown", (event) => {
    if (event.target.matches("input, textarea, select") || event.altKey || event.ctrlKey || event.metaKey) return;
    const pageByKey = { "1": "play", "2": "mods", "3": "service", "4": "settings" };
    if (pageByKey[event.key]) setPage(pageByKey[event.key]);
  });

  setPage("play");
  void checkLauncherUpdate(true);
}

init();
