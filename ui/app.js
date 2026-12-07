const { invoke } = window.__TAURI__.core;
const { listen } = window.__TAURI__.event;

const $ = (id) => document.getElementById(id);
const usernameInput = $('username');
const buildSelect = $('build-select');
const playButton = $('play-button');
const playButtonLabel = $('play-button-label');
const progressFill = $('progress-fill');
const progressMessage = $('progress-message');
const stageLabel = $('stage-label');
const statusPill = $('status-pill');
const activityLog = $('activity-log');
const settingsPanel = $('settings-panel');
const errorBox = $('error-box');
const errorMessage = $('error-message');
const errorDetailText = $('error-detail-text');
const toast = $('toast');

let busy = false;
let toastTimeout;
let builds = [];
let selectedBuildId = '';
let updateAvailable = false;
let updateBytesDownloaded = 0;

function showToast(message, isError = false) {
  toast.textContent = message;
  toast.classList.toggle('error', isError);
  toast.classList.add('show');
  clearTimeout(toastTimeout);
  toastTimeout = setTimeout(() => toast.classList.remove('show'), 3600);
}

function addLog(message, status = 'info') {
  const row = document.createElement('div');
  row.className = `log-entry ${status}`;
  row.textContent = `${new Date().toLocaleTimeString('ru-RU', { hour: '2-digit', minute: '2-digit' })}  ${message}`;
  activityLog.prepend(row);
  while (activityLog.children.length > 60) activityLog.lastElementChild.remove();
}

function setBusy(value) {
  busy = value;
  playButton.disabled = value || !selectedBuildId;
  usernameInput.disabled = value;
  buildSelect.disabled = value || builds.length === 0;
  $('refresh-builds').disabled = value;
  playButtonLabel.textContent = value ? 'Подготавливаем игру…' : 'Играть';
  const icon = playButton.querySelector('.play-icon');
  if (icon) icon.hidden = value;
  statusPill.textContent = value ? 'ЗАПУСК' : 'ГОТОВ';
}

function setProgress(payload) {
  if (typeof payload.percent === 'number') {
    progressFill.style.width = `${Math.max(0, Math.min(100, payload.percent))}%`;
  }
  progressMessage.textContent = payload.message || '';
  const stageNames = {
    java: 'Подготовка Java', install: 'Установка Minecraft', forge: 'Установка Forge',
    mods: 'Синхронизация сборки', sync: 'Синхронизация сборки', launch: 'Подготовка запуска',
    launched: 'Minecraft запущен', 'game-exited': 'Игровая сессия завершена', error: 'Ошибка'
  };
  stageLabel.textContent = stageNames[payload.stage] || 'Выполняется';
  if (payload.status === 'error') {
    setBusy(false);
    statusPill.textContent = 'ОШИБКА';
    errorMessage.textContent = payload.message || 'Не удалось запустить игру.';
    errorBox.hidden = false;
    showToast('Не удалось запустить игру. Подробности доступны ниже.', true);
    addLog(payload.message || 'Неизвестная ошибка', 'error');
  } else {
    if (payload.status === 'running') errorBox.hidden = true;
    if (payload.status === 'success') {
      statusPill.textContent = 'В ИГРЕ';
      playButtonLabel.textContent = 'Minecraft запущен';
      addLog(payload.message, 'success');
    } else if (payload.stage === 'game-exited') {
      setBusy(false);
      statusPill.textContent = 'ГОТОВО';
    } else if (payload.message) addLog(payload.message, 'info');
  }
}

function renderSelectedBuild() {
  const build = builds.find((item) => item.id === selectedBuildId);
  if (!build) {
    $('main-title').textContent = 'Выберите сборку';
    $('main-subtitle').textContent = 'Каталог пока пуст';
    $('build-description').textContent = 'Добавьте URL каталога в настройках или проверьте соединение.';
    playButton.disabled = true;
    return;
  }
  $('main-title').textContent = build.name;
  const details = [build.minecraft_version ? `Minecraft ${build.minecraft_version}` : '', build.forge_version ? `Forge ${build.forge_version}` : ''].filter(Boolean);
  $('main-subtitle').textContent = details.join(' · ') || 'Серверная сборка';
  const version = build.version ? ` · версия сборки ${build.version}` : '';
  $('build-description').textContent = `${build.description || 'Серверная сборка'}${version}${build.recommended ? ' · Рекомендуемая' : ''}`;
  playButton.disabled = busy || !selectedBuildId;
}

async function loadSettings() {
  const settings = await invoke('load_settings');
  $('catalog-url').value = settings.catalog_url || '';
  $('updater-endpoint').value = settings.updater_endpoint || '';
  $('settings-path').textContent = `Данные лаунчера: ${settings.data_directory}`;
  $('launcher-version').textContent = `Версия ${settings.launcher_version} · Windows`;
  if (!settings.updater_endpoint) $('updater-hint').textContent = 'Автообновление пока не настроено. Для релизной сборки нужны GitHub Releases и ключ подписи Tauri. Инструкция — в README.';
}

async function loadBuildCatalog(showMessage = false, forceRemote = showMessage) {
  const refreshButton = $('refresh-builds');
  refreshButton.disabled = true;
  refreshButton.textContent = 'Загрузка…';
  try {
    const response = await invoke('load_build_catalog', { forceRefresh: forceRemote });
    builds = response.builds || [];
    selectedBuildId = response.selected_build_id || (builds[0] && builds[0].id) || '';
    buildSelect.replaceChildren();
    for (const build of builds) {
      const option = document.createElement('option');
      option.value = build.id;
      option.textContent = build.name;
      buildSelect.append(option);
    }
    buildSelect.value = selectedBuildId;
    buildSelect.disabled = busy || builds.length === 0;
    renderSelectedBuild();
    if (showMessage) {
      const selected = builds.find((item) => item.id === selectedBuildId);
      showToast(selected?.version ? `Каталог обновлён · версия ${selected.version}` : `Список сборок обновлён (${builds.length})`);
    }
    addLog(`Загружен каталог: ${response.source}. Сборок: ${builds.length}.`);
    return true;
  } catch (error) {
    // Do not wipe a valid in-memory catalog when a forced network refresh fails.
    // More importantly, do not claim that a cached response is a fresh update.
    if (builds.length > 0 && forceRemote) {
      buildSelect.disabled = busy;
      renderSelectedBuild();
      addLog(`Свежий каталог не получен; оставлена предыдущая версия. Причина: ${error}`, 'error');
      if (showMessage) showToast('Не удалось обновить каталог. Оставлена предыдущая версия; подробности в журнале.', true);
    } else {
      builds = [];
      selectedBuildId = '';
      buildSelect.replaceChildren(new Option('Не удалось загрузить сборки', ''));
      renderSelectedBuild();
      addLog(`Не удалось загрузить каталог: ${error}`, 'error');
      if (showMessage) showToast(String(error), true);
    }
    return false;
  } finally {
    refreshButton.disabled = false;
    refreshButton.textContent = 'Обновить список';
  }
}

async function chooseBuild() {
  const nextId = buildSelect.value;
  if (!nextId || nextId === selectedBuildId) return;
  try {
    const response = await invoke('select_build', { buildId: nextId });
    selectedBuildId = response.selected_build_id;
    builds = response.builds || builds;
    renderSelectedBuild();
    addLog(`Выбрана сборка: ${buildSelect.selectedOptions[0]?.textContent || selectedBuildId}.`);
  } catch (error) {
    buildSelect.value = selectedBuildId;
    showToast(String(error), true);
  }
}

async function saveSettings() {
  const button = $('save-settings');
  button.disabled = true;
  button.textContent = 'Сохранение…';
  try {
    await invoke('save_settings', {
      catalogUrl: $('catalog-url').value.trim(),
      updaterEndpoint: $('updater-endpoint').value.trim()
    });
    const catalogLoaded = await loadBuildCatalog(false, true);
    if (catalogLoaded) {
      showToast('Настройки сохранены');
      addLog('Настройки сохранены.', 'success');
    } else {
      showToast('Настройки сохранены, но свежий каталог получить не удалось. Подробности в журнале.', true);
      addLog('Настройки сохранены; каталог пока не обновлён.', 'error');
    }
    settingsPanel.hidden = true;
  } catch (error) {
    showToast(String(error), true);
    addLog(`Ошибка сохранения настроек: ${error}`, 'error');
  } finally {
    button.disabled = false;
    button.textContent = 'Сохранить';
  }
}

async function startGame() {
  if (busy) return;
  const username = usernameInput.value.trim();
  if (!/^[A-Za-z0-9_]{3,16}$/.test(username)) {
    showToast('Введите ник от 3 до 16 символов.', true);
    usernameInput.focus();
    return;
  }
  if (!selectedBuildId) {
    showToast('Сначала выберите сборку.', true);
    return;
  }
  try {
    setBusy(true);
    errorBox.hidden = true;
    errorDetailText.textContent = '';
    progressFill.style.width = '1%';
    progressMessage.textContent = 'Подготавливаем Minecraft…';
    addLog(`Запуск сборки ${selectedBuildId} под ником ${username}.`);
    await invoke('start_game', { username, buildId: selectedBuildId });
    localStorage.setItem('a-project-username', username);
  } catch (error) {
    setBusy(false);
    errorMessage.textContent = String(error);
    errorBox.hidden = false;
    showToast(String(error), true);
    addLog(`Не удалось начать запуск: ${error}`, 'error');
  }
}

async function checkLauncherUpdate(silent = false) {
  updateAvailable = false;
  const button = $('check-updates');
  button.disabled = true;
  button.textContent = 'Проверяем…';
  $('update-box').hidden = true;
  try {
    const response = await invoke('check_launcher_update');
    if (!response.configured) {
      $('update-box').hidden = true;
      if (!silent) showToast('Автообновление ещё не настроено.');
      if (!silent) addLog('Автообновление отключено: не задан URL и/или публичный ключ.');
      return;
    }
    const update = response.update;
    if (!update) {
      $('update-box').hidden = true;
      if (!silent) showToast('Установлена последняя версия лаунчера.');
      if (!silent) addLog('Обновлений лаунчера нет.');
      return;
    }
    updateAvailable = true;
    updateBytesDownloaded = 0;
    $('update-title').textContent = `Доступна версия ${update.version}`;
    $('update-notes').textContent = update.notes || 'Доступно обновление лаунчера.';
    $('update-box').hidden = false;
    if (!silent) showToast(`Найдена версия ${update.version}`);
    addLog(`Доступна версия лаунчера ${update.version}.`);
  } catch (error) {
    if (!silent) showToast(String(error), true);
    addLog(`Проверка обновлений: ${error}`, 'error');
  } finally {
    button.disabled = false;
    button.textContent = 'Проверить обновления';
  }
}

async function installLauncherUpdate() {
  if (!updateAvailable) return;
  const button = $('install-update');
  button.disabled = true;
  button.textContent = 'Установка…';
  try {
    await invoke('install_launcher_update');
  } catch (error) {
    button.disabled = false;
    button.textContent = 'Обновить';
    showToast(String(error), true);
    addLog(`Не удалось установить обновление: ${error}`, 'error');
  }
}

function toggleSettings() {
  settingsPanel.hidden = !settingsPanel.hidden;
  if (!settingsPanel.hidden) {
    settingsPanel.scrollIntoView({ behavior: 'smooth', block: 'nearest' });
    $('catalog-url').focus();
  }
}

async function init() {
  const savedUsername = localStorage.getItem('a-project-username');
  if (savedUsername) usernameInput.value = savedUsername;
  await listen('launcher-progress', (event) => setProgress(event.payload));
  await listen('launcher-error-details', (event) => {
    errorDetailText.textContent = event.payload || 'Дополнительная информация отсутствует.';
  });
  await listen('launcher-update-progress', (event) => {
    const data = event.payload || {};
    updateBytesDownloaded += Number(data.chunk_length || 0);
    if (data.content_length) {
      const percent = Math.min(100, Math.round((updateBytesDownloaded / data.content_length) * 100));
      $('update-title').textContent = `Загрузка обновления… ${percent}%`;
    }
  });
  try {
    await loadSettings();
    await loadBuildCatalog(false);
  } catch (error) {
    addLog(`Ошибка инициализации: ${error}`, 'error');
  }
  try {
    if (await invoke('get_launcher_status')) setBusy(true);
  } catch (error) {
    console.warn('Could not read launcher status', error);
  }

  playButton.addEventListener('click', startGame);
  usernameInput.addEventListener('keydown', (event) => { if (event.key === 'Enter') startGame(); });
  buildSelect.addEventListener('change', chooseBuild);
  $('refresh-builds').addEventListener('click', () => loadBuildCatalog(true));
  $('settings-button').addEventListener('click', toggleSettings);
  $('close-settings').addEventListener('click', () => { settingsPanel.hidden = true; });
  $('save-settings').addEventListener('click', saveSettings);
  $('check-updates').addEventListener('click', () => checkLauncherUpdate(false));
  $('install-update').addEventListener('click', installLauncherUpdate);
  $('clear-log').addEventListener('click', () => {
    activityLog.replaceChildren();
    addLog('Журнал очищен.');
  });
  // When the feed and signing key are configured, check silently at startup.
  void checkLauncherUpdate(true);
}

init();
