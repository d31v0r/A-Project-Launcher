import { readFileSync } from "node:fs";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";
import { JSDOM } from "jsdom";
import { beforeEach, describe, expect, it, vi } from "vitest";
import {
  DEVELOPER_URL,
  DISCORD_INVITE_URL,
  DISCORD_LOGIN_BUTTON_LABEL,
  DISCORD_LOGIN_PENDING_LABEL,
  FORBIDDEN_UNDEFINED_CALLS,
  NAV_BUTTON_IDS,
  openExternalLinkInvoke,
  PRESENCE_DEVELOPER_BUTTON_LABEL,
  PRESENCE_IDLE_STATE,
  PRESENCE_JOIN_BUTTON_LABEL,
  PRESENCE_LARGE_IMAGE,
  SIDEBAR_DEVELOPER_LINK_ID,
  PLAY_CONTROL_IDS,
  REQUIRED_EVENT_BINDINGS,
  REQUIRED_INVOKE_COMMANDS,
  SETTINGS_CONTROL_IDS,
  WINDOW_CONTROL_IDS,
  assertCloseWorksForBothTrayPositions,
  authGateHintText,
  buildSaveGameSettingsPayload,
  closeButtonInvoke,
  closeButtonTitle,
  closeWindowAction,
  discordLoginButtonLabel,
  formatBuildSubtitle,
  isAuthGateLocked,
  NEWS_EMPTY_TEXT,
  NEWS_LINK_LABEL,
  NEWS_LOADING_TEXT,
  NEWS_UPDATED_TOAST,
  httpsNewsUrl,
  loadCatalogInvoke,
  loadNewsInvoke,
  newsFeedView,
  renderNewsItems,
  progressShowsErrorPanel,
  resolvePlayUsername,
  selectBuildInvoke,
  startGameFailureToast,
  startGameInvoke,
  trayToggleMustPersistImmediately,
  updaterInstallHint,
  validateStartGame
} from "./app-logic.js";

const uiDir = dirname(fileURLToPath(import.meta.url));
const rootDir = join(uiDir, "..");
const indexHtml = readFileSync(join(uiDir, "index.html"), "utf8");
const appJsSource = readFileSync(join(uiDir, "app.js"), "utf8");
const mainRs = readFileSync(join(rootDir, "src", "main.rs"), "utf8");
const capabilities = readFileSync(join(rootDir, "capabilities", "default.json"), "utf8");
const stylesCss = readFileSync(join(uiDir, "styles.css"), "utf8");

function closeHandlerSource() {
  const start = appJsSource.indexOf('$("win-close").addEventListener');
  const end = appJsSource.indexOf("const titlebar", start);
  return appJsSource.slice(start, end);
}

describe("static UI contracts", () => {
  it("login button label is Войти", () => {
    expect(indexHtml).toContain(`>${DISCORD_LOGIN_BUTTON_LABEL}<`);
    expect(indexHtml).not.toContain("Войти через Discord");
    expect(discordLoginButtonLabel(false)).toBe("Войти");
    expect(discordLoginButtonLabel(true)).toBe("Ожидание браузера…");
  });

  it("shows version 0.5.28 in the shell and app fallbacks", () => {
    const document = new JSDOM(indexHtml).window.document;
    expect(document.getElementById("launcher-version").textContent.trim()).toBe("v0.5.28");
    expect(appJsSource).toContain('launcher_version: "0.5.28"');
    expect(appJsSource).toContain('settings.launcher_version || "0.5.28"');
  });

  it("keeps Discord login labels in the running script", () => {
    expect(appJsSource).toContain(
      `return pending ? "${DISCORD_LOGIN_PENDING_LABEL}" : "${DISCORD_LOGIN_BUTTON_LABEL}"`
    );
    expect(appJsSource).toContain(
      "discordLoginLabel.textContent = discordLoginButtonLabel(discordLoginPending)"
    );
  });

  it("loads app.js as classic script, not ES module", () => {
    expect(indexHtml).toMatch(/<script\s+src="app\.js"\s+defer>/);
    expect(indexHtml).not.toMatch(/type=["']module["'][^>]*app\.js/);
    expect(appJsSource.startsWith("import ")).toBe(false);
  });

  it("close button always goes through Rust handle_window_close", () => {
    const handler = closeHandlerSource();
    expect(handler).toContain('invoke("handle_window_close"');
    expect(handler).toContain("closeToTray");
    expect(handler).not.toMatch(/appWindow\?\.hide\(\)/);
    expect(mainRs).toContain("fn handle_window_close");
    expect(mainRs).toContain("handle_window_close,");
    expect(mainRs).toContain("apply_close_request_action");
  });

  it("clamps launch progress so the bar never moves backward", () => {
    expect(appJsSource).toContain("function nextMonotonicProgress");
    expect(appJsSource).toContain("progressHighWater = 0");
    expect(appJsSource).toContain("nextMonotonicProgress(");
  });

  it("keeps network IPC off the UI thread via async spawn_blocking", () => {
    const offMain = [
      "get_discord_auth_status",
      "logout_discord",
      "load_build_catalog",
      "get_news_feed",
      "load_settings",
      "save_game_settings",
      "select_build",
      "start_game"
    ];
    for (const name of offMain) {
      expect(mainRs).toMatch(new RegExp(`async fn ${name}\\b`));
    }
    expect(mainRs).toContain("async fn run_blocking");
    expect(mainRs).toContain("spawn_blocking(work)");
    expect(mainRs).toContain("run_blocking(discord_auth::get_discord_auth_status)");
    expect(mainRs).toContain("run_blocking(move || launcher::get_build_catalog");
    expect(appJsSource).toContain("scheduleFocusTick");
    expect(appJsSource).toMatch(/15000/);
  });

  it("tray toggles must persist without Save button", () => {
    expect(trayToggleMustPersistImmediately()).toBe(true);
    expect(appJsSource).toContain("persistTraySettingsFromToggle");
    expect(appJsSource).toContain('$("close-to-tray").addEventListener("change"');
    expect(appJsSource).toContain('$("hide-on-game-launch").addEventListener("change"');
  });

  it("capabilities allow hide/show for tray restore paths", () => {
    expect(capabilities).toContain("core:window:allow-hide");
    expect(capabilities).toContain("core:window:allow-show");
    expect(capabilities).toContain("core:window:allow-set-focus");
    expect(capabilities).toContain("core:window:allow-unminimize");
  });

  it("does not hide Discord browser launch behind CREATE_NO_WINDOW", () => {
    const discordAuth = readFileSync(join(rootDir, "src", "discord_auth.rs"), "utf8");
    const openBrowser = discordAuth.slice(
      discordAuth.indexOf("fn open_browser"),
      discordAuth.indexOf("fn minecraft_username_from_discord")
    );
    expect(openBrowser).toContain('Command::new("rundll32")');
    expect(openBrowser).not.toContain("hide_console");
    expect(openBrowser).not.toContain("CREATE_NO_WINDOW");
  });

  it("hides scrollbars in CSS", () => {
    expect(stylesCss).toMatch(/scrollbar-width:\s*none/);
  });

  it("keeps Project titles on Golos with room for j descenders", () => {
    const authTitle = stylesCss.slice(
      stylesCss.indexOf(".auth-gate-title"),
      stylesCss.indexOf(".auth-gate-copy")
    );
    expect(authTitle).toMatch(/font-family:\s*var\(--font-ui\)/);
    expect(authTitle).toMatch(/line-height:\s*1\.4/);
    expect(authTitle).toMatch(/overflow:\s*visible/);
    expect(authTitle).toMatch(/flex-shrink:\s*0/);

    const buildTitle = stylesCss.slice(
      stylesCss.indexOf("\nh1 {"),
      stylesCss.indexOf(".build-description")
    );
    expect(buildTitle).toMatch(/font-family:\s*var\(--font-ui\)/);
    expect(buildTitle).toMatch(/line-height:\s*1\.4/);
    expect(buildTitle).toMatch(/overflow:\s*visible/);

    const titlebarTitle = stylesCss.slice(
      stylesCss.indexOf(".titlebar-title"),
      stylesCss.indexOf(".titlebar-controls")
    );
    expect(titlebarTitle).toMatch(/line-height:\s*1\.25/);
    expect(titlebarTitle).toMatch(/overflow:\s*visible/);
  });

  it("does not call removed helpers that would throw at runtime", () => {
    for (const call of FORBIDDEN_UNDEFINED_CALLS) {
      expect(appJsSource).not.toContain(call);
    }
  });

  it("boots with silent update check and forced catalog refresh", () => {
    expect(appJsSource).toContain("checkLauncherUpdate(true)");
    expect(appJsSource).toContain("loadBuildCatalog(false, true)");
    expect(appJsSource).toContain("loadNews(true, false)");
    expect(appJsSource).toContain("Обновляем каталог перед запуском");
    expect(appJsSource).toContain("showUpdateModal(");
    expect(indexHtml).toContain('id="update-modal"');
  });

  it("wires window minimize maximize and titlebar dblclick", () => {
    expect(appJsSource).toContain('$("win-minimize").addEventListener("click"');
    expect(appJsSource).toContain('$("win-maximize").addEventListener("click"');
    expect(appJsSource).toContain("titlebar?.addEventListener(\"dblclick\"");
  });
});

describe("every required control exists in HTML", () => {
  let document;

  beforeEach(() => {
    document = new JSDOM(indexHtml).window.document;
  });

  it("has window controls", () => {
    for (const id of WINDOW_CONTROL_IDS) {
      expect(document.getElementById(id), id).not.toBeNull();
    }
  });

  it("has navigation buttons", () => {
    for (const id of NAV_BUTTON_IDS) {
      expect(document.getElementById(id), id).not.toBeNull();
    }
  });

  it("has play controls", () => {
    for (const id of PLAY_CONTROL_IDS) {
      expect(document.getElementById(id), id).not.toBeNull();
    }
  });

  it("has settings controls", () => {
    for (const id of SETTINGS_CONTROL_IDS) {
      expect(document.getElementById(id), id).not.toBeNull();
    }
  });

  it("has developer sidebar link only", () => {
    expect(document.getElementById(SIDEBAR_DEVELOPER_LINK_ID).textContent.trim()).toBe(
      "Разработчик"
    );
    expect(document.getElementById("discord-community-link")).toBeNull();
  });
});

describe("every required event binding exists in app.js", () => {
  it("wires each user action", () => {
    for (const binding of REQUIRED_EVENT_BINDINGS) {
      expect(appJsSource, binding.needle).toContain(binding.needle);
      expect(appJsSource, `${binding.needle} -> ${binding.mustContain}`).toContain(
        binding.mustContain
      );
    }
  });

  it("mentions every invoke command used by UI", () => {
    for (const command of REQUIRED_INVOKE_COMMANDS) {
      expect(appJsSource, command).toContain(`"${command}"`);
    }
  });
});

describe("close button actions for every tray position", () => {
  it("maps ON -> hide-to-tray and OFF -> quit-app", () => {
    expect(closeWindowAction(true)).toBe("hide-to-tray");
    expect(closeWindowAction(false)).toBe("quit-app");
    expect(closeButtonTitle(true)).toBe("Свернуть в трей");
    expect(closeButtonTitle(false)).toBe("Закрыть");
  });

  it("builds invoke payload for tray ON", () => {
    expect(closeButtonInvoke(true)).toEqual({
      command: "handle_window_close",
      args: { closeToTray: true }
    });
  });

  it("builds invoke payload for tray OFF", () => {
    expect(closeButtonInvoke(false)).toEqual({
      command: "handle_window_close",
      args: { closeToTray: false }
    });
  });

  it("both tray positions produce a working close action", () => {
    const calls = [];
    assertCloseWorksForBothTrayPositions((closeToTray) => {
      const request = closeButtonInvoke(closeToTray);
      const action = closeWindowAction(request.args.closeToTray);
      calls.push({ request, action });
      return { action };
    });
    expect(calls).toEqual([
      {
        request: { command: "handle_window_close", args: { closeToTray: true } },
        action: "hide-to-tray"
      },
      {
        request: { command: "handle_window_close", args: { closeToTray: false } },
        action: "quit-app"
      }
    ]);
  });
});

describe("settings tray user flow (jsdom)", () => {
  let document;

  beforeEach(() => {
    const dom = new JSDOM(indexHtml, {
      url: "https://launcher.local/",
      pretendToBeVisual: true
    });
    document = dom.window.document;
    globalThis.document = document;
    globalThis.window = dom.window;

    document.getElementById("close-to-tray").checked = true;
    document.getElementById("hide-on-game-launch").checked = true;
    document.getElementById("memory-input").value = "6";
    document.getElementById("memory-range").value = "6";
    document.getElementById("custom-resolution").checked = false;
    document.getElementById("resolution-width").value = "1280";
    document.getElementById("resolution-height").value = "720";
    document.getElementById("fullscreen").checked = false;
  });

  it("shows Войти on the auth gate button", () => {
    expect(document.getElementById("discord-login-label").textContent.trim()).toBe("Войти");
    expect(document.getElementById("auth-gate-hint").textContent).toBe(authGateHintText(false));
  });

  it("persists and updates title when tray toggle flips OFF then ON", async () => {
    const checkbox = document.getElementById("close-to-tray");
    const closeButton = document.getElementById("win-close");
    const saved = [];

    const persist = vi.fn(async () => {
      saved.push(checkbox.checked);
      closeButton.title = closeButtonTitle(checkbox.checked);
      closeButton.setAttribute("aria-label", closeButton.title);
    });
    checkbox.addEventListener("change", () => {
      void persist();
    });

    checkbox.checked = false;
    checkbox.dispatchEvent(new document.defaultView.Event("change", { bubbles: true }));
    await Promise.resolve();
    expect(saved).toEqual([false]);
    expect(closeButton.title).toBe("Закрыть");
    expect(closeButtonInvoke(checkbox.checked).args.closeToTray).toBe(false);

    checkbox.checked = true;
    checkbox.dispatchEvent(new document.defaultView.Event("change", { bubbles: true }));
    await Promise.resolve();
    expect(saved).toEqual([false, true]);
    expect(closeButton.title).toBe("Свернуть в трей");
    expect(closeButtonInvoke(checkbox.checked).args.closeToTray).toBe(true);
  });

  it("close click invokes handle_window_close for tray ON", async () => {
    const invoke = vi.fn(async (command, args) => ({ command, args }));
    document.getElementById("close-to-tray").checked = true;
    const request = closeButtonInvoke(document.getElementById("close-to-tray").checked);
    await invoke(request.command, request.args);
    expect(invoke).toHaveBeenCalledWith("handle_window_close", { closeToTray: true });
  });

  it("close click invokes handle_window_close for tray OFF", async () => {
    const invoke = vi.fn(async (command, args) => ({ command, args }));
    document.getElementById("close-to-tray").checked = false;
    const request = closeButtonInvoke(document.getElementById("close-to-tray").checked);
    await invoke(request.command, request.args);
    expect(invoke).toHaveBeenCalledWith("handle_window_close", { closeToTray: false });
  });

  it("save settings payload follows current tray and memory controls", () => {
    document.getElementById("close-to-tray").checked = false;
    document.getElementById("hide-on-game-launch").checked = false;
    document.getElementById("memory-input").value = "8";
    const payload = buildSaveGameSettingsPayload({
      memoryGb: document.getElementById("memory-input").value,
      customResolution: document.getElementById("custom-resolution").checked,
      resolutionWidth: document.getElementById("resolution-width").value,
      resolutionHeight: document.getElementById("resolution-height").value,
      fullscreen: document.getElementById("fullscreen").checked,
      closeToTray: document.getElementById("close-to-tray").checked,
      hideOnGameLaunch: document.getElementById("hide-on-game-launch").checked
    });
    expect(payload.ok).toBe(true);
    expect(payload.args).toEqual({
      memoryMb: 8192,
      customResolution: false,
      resolutionWidth: 1280,
      resolutionHeight: 720,
      fullscreen: false,
      closeToTray: false,
      hideOnGameLaunch: false
    });
  });

  it("navigation buttons switch pages by data-page", () => {
    expect(document.getElementById("nav-play").dataset.page).toBe("play");
    expect(document.getElementById("nav-settings").dataset.page).toBe("settings");
    expect(document.getElementById("page-play")).not.toBeNull();
    expect(document.getElementById("page-settings")).not.toBeNull();
  });
});

describe("play / discord / catalog user decisions", () => {
  it("blocks play until Discord login when gate is locked", () => {
    const status = { configured: true, logged_in: false };
    expect(isAuthGateLocked(status)).toBe(true);
    const gate = validateStartGame({
      busy: false,
      discordStatus: status,
      username: "Player",
      selectedBuildId: "main"
    });
    expect(gate.ok).toBe(false);
    expect(startGameFailureToast(gate.reason)).toContain("Discord");
  });

  it("allows play after Discord login with valid nick and build", () => {
    const gate = validateStartGame({
      busy: false,
      discordStatus: { configured: true, logged_in: true },
      username: "PreviewPlayer",
      selectedBuildId: "main"
    });
    expect(gate).toEqual({ ok: true, username: "PreviewPlayer" });
    expect(startGameInvoke(gate.username, "main").command).toBe("start_game");
  });

  it("refresh builds forces remote catalog", () => {
    expect(loadCatalogInvoke(true).args.forceRefresh).toBe(true);
  });

  it("select build uses buildId arg", () => {
    expect(selectBuildInvoke("technical").args.buildId).toBe("technical");
  });

  it("updater signature errors become manual install hint", () => {
    expect(updaterInstallHint("different key used")).toContain("вручную");
  });

  it("resolves play username from Discord when configured", () => {
    expect(
      resolvePlayUsername(
        { configured: true, minecraft_username: "FromDiscord" },
        "FromInput"
      )
    ).toBe("FromDiscord");
    expect(
      resolvePlayUsername({ configured: false }, "FromInput")
    ).toBe("FromInput");
  });

  it("formats build subtitle and shows error panel only for launch errors", () => {
    expect(
      formatBuildSubtitle({
        minecraft_version: "1.20.1",
        loader_type: "forge",
        loader_version: "47.4.29"
      })
    ).toBe("Minecraft 1.20.1 · Forge 47.4.29");
    expect(progressShowsErrorPanel({ status: "error", stage: "java" })).toBe(true);
    expect(progressShowsErrorPanel({ status: "error", stage: "game-exited" })).toBe(false);
  });

  it("persists hide-on-game-launch independently of close-to-tray", () => {
    const hideOff = buildSaveGameSettingsPayload({
      memoryGb: 6,
      customResolution: false,
      resolutionWidth: 1280,
      resolutionHeight: 720,
      fullscreen: false,
      closeToTray: true,
      hideOnGameLaunch: false
    });
    expect(hideOff.args.closeToTray).toBe(true);
    expect(hideOff.args.hideOnGameLaunch).toBe(false);
  });
});

describe("rich presence and public links", () => {
  it("keeps UI and Rust presence buttons plus icon asset key", () => {
    const presenceRs = readFileSync(join(rootDir, "src", "discord_presence.rs"), "utf8");
    expect(presenceRs).toContain('env!("APROJECT_DEVELOPER_URL")');
    expect(presenceRs).toContain('env!("APROJECT_DISCORD_INVITE_URL")');
    expect(presenceRs).toContain(`"${PRESENCE_JOIN_BUTTON_LABEL}"`);
    expect(presenceRs).toContain(`"${PRESENCE_DEVELOPER_BUTTON_LABEL}"`);
    expect(presenceRs).toContain(`"${PRESENCE_IDLE_STATE}"`);
    expect(presenceRs).toContain(`PRESENCE_LARGE_IMAGE: &str = "${PRESENCE_LARGE_IMAGE}"`);
    expect(presenceRs).toContain("append_buttons");
    expect(mainRs).toContain("discord_presence::start()");
    expect(appJsSource).toContain("branding.developerUrl");
    expect(indexHtml).not.toContain("discord-community-link");
  });

  it("loads Discord invite and developer URL from settings branding", () => {
    expect(DISCORD_INVITE_URL).toBe("https://discord.gg/89zsuepPN");
    expect(DEVELOPER_URL).toBe("https://codexdev.ru");
    expect(appJsSource).toContain("settings.discord_invite_url");
    expect(appJsSource).toContain("settings.developer_url");
    expect(appJsSource).toContain("branding.discordInviteUrl");
    expect(appJsSource).toContain("scheduleMemoryPersist");
  });

  it("opens developer site through open_https_url", async () => {
    const invoke = vi.fn(async () => null);
    const request = openExternalLinkInvoke(DEVELOPER_URL);
    await invoke(request.command, request.args);
    expect(invoke).toHaveBeenCalledWith("open_https_url", { url: "https://codexdev.ru" });
  });
});

describe("news column", () => {
  const sample = {
    id: "post-1",
    title: "Открытие сезона",
    body: "Сервер снова онлайн.",
    author: "",
    published_at: "2026-03-09T12:00:00Z",
    url: "https://discord.com/channels/1/2/3"
  };

  it("keeps an accessible news column in the play layout", () => {
    const document = new JSDOM(indexHtml).window.document;
    const column = document.querySelector(".news-column");
    expect(column.getAttribute("aria-hidden")).toBeNull();
    expect(column.getAttribute("aria-label")).toBe("Новости");
    expect(document.getElementById("news-list")).not.toBeNull();
    expect(document.getElementById("news-state").textContent).toBe(NEWS_LOADING_TEXT);
    expect(document.getElementById("refresh-news").textContent.trim()).toBe("Обновить");
    expect(indexHtml).not.toMatch(/class="news-column"[^>]*aria-hidden/);
  });

  it("loads news with the catalog and forces refresh from both buttons", () => {
    expect(appJsSource).toContain("void loadNews(true, false)");
    expect(appJsSource).not.toContain("Promise.all([loadBuildCatalog(false), loadNews(false)]");
    expect(appJsSource).toContain('invoke("get_news_feed"');
    expect(appJsSource).toContain(NEWS_EMPTY_TEXT);
    expect(appJsSource).toContain(NEWS_LINK_LABEL);
    expect(appJsSource).not.toContain("window.open");
    const catalogRefresh = appJsSource.slice(
      appJsSource.indexOf('$("refresh-builds").addEventListener'),
      appJsSource.indexOf('$("refresh-news").addEventListener')
    );
    expect(catalogRefresh).toContain("loadBuildCatalog(true)");
    expect(catalogRefresh).toContain("loadNews(true, false)");
    expect(appJsSource).toContain("loadNews(true, true)");
    expect(loadNewsInvoke(true).args.forceRefresh).toBe(true);
    expect(loadNewsInvoke(false).args.forceRefresh).toBe(false);
  });

  it("refresh-builds reloads news quietly and refresh-news announces", () => {
    const buildsHandler = appJsSource.slice(
      appJsSource.indexOf('$("refresh-builds").addEventListener'),
      appJsSource.indexOf('$("refresh-news").addEventListener')
    );
    const newsHandler = appJsSource.slice(
      appJsSource.indexOf('$("refresh-news").addEventListener'),
      appJsSource.indexOf("buildSelect.addEventListener")
    );
    expect(buildsHandler).toContain("loadNews(true, false)");
    expect(buildsHandler).not.toContain("loadNews(true, true)");
    expect(newsHandler).toContain("loadNews(true, true)");
    expect(newsHandler).not.toContain("loadNews(true, false)");
    expect(appJsSource).toContain(`if (announce) showToast("${NEWS_UPDATED_TOAST}")`);
  });

  it("renders items and opens only https links through open_https_url", async () => {
    const document = new JSDOM("<ul id='news-list'></ul>").window.document;
    const list = document.getElementById("news-list");
    const view = newsFeedView({ items: [sample, { ...sample, id: "plain", url: "http://insecure.example" }], source: "Discord", error: null });
    expect(view.kind).toBe("ready");
    renderNewsItems(document, list, view.items);
    expect(list.querySelectorAll(".news-item")).toHaveLength(2);
    expect(list.querySelector(".news-author").textContent).toBe("A-Project");
    expect(list.querySelector(".news-title").textContent).toBe("Открытие сезона");
    expect(list.querySelectorAll(".news-link")).toHaveLength(1);
    const invoke = vi.fn(async () => null);
    const link = list.querySelector(".news-link");
    const request = openExternalLinkInvoke(link.dataset.url);
    expect(httpsNewsUrl(link.dataset.url)).toBe("https://discord.com/channels/1/2/3");
    await invoke(request.command, request.args);
    expect(invoke).toHaveBeenCalledWith("open_https_url", { url: "https://discord.com/channels/1/2/3" });
  });

  it("shows empty and error copy without dropping a stale list", () => {
    expect(newsFeedView({ items: [], source: "", error: null }).message).toBe(NEWS_EMPTY_TEXT);
    const failed = newsFeedView({ items: [], source: "", error: "404 Not Found" });
    expect(failed.kind).toBe("error");
    expect(failed.message).toContain("не опубликована");
    const kept = newsFeedView({
      items: [sample],
      source: "Локальный кэш · подпись проверена",
      error: "connection reset"
    });
    expect(kept.kind).toBe("stale");
    expect(kept.items).toEqual([sample]);
    expect(kept.toast).toContain("Нет связи");
  });

  it("paints empty, error and ready states in the news column", () => {
    const document = new JSDOM(indexHtml).window.document;
    const state = document.getElementById("news-state");
    const list = document.getElementById("news-list");

    function paint(feed) {
      const view = newsFeedView(feed);
      state.classList.toggle("is-error", view.kind === "error");
      state.textContent = view.message;
      if (view.items.length === 0) list.replaceChildren();
      else renderNewsItems(document, list, view.items);
      return view;
    }

    const empty = paint({ items: [], source: "", error: null });
    expect(empty.kind).toBe("empty");
    expect(state.textContent).toBe(NEWS_EMPTY_TEXT);
    expect(state.classList.contains("is-error")).toBe(false);
    expect(list.querySelector(".news-item")).toBeNull();

    const failed = paint({ items: [], source: "", error: "404 Not Found" });
    expect(failed.kind).toBe("error");
    expect(state.classList.contains("is-error")).toBe(true);
    expect(state.textContent).toContain("не опубликована");
    expect(list.querySelector(".news-item")).toBeNull();

    const ready = paint({ items: [sample], source: "Discord", error: null });
    expect(ready.kind).toBe("ready");
    expect(state.classList.contains("is-error")).toBe(false);
    expect(state.textContent).toBe("Discord");
    expect(list.querySelector(".news-title").textContent).toBe("Открытие сезона");
    expect(list.querySelector(".news-link").textContent).toBe(NEWS_LINK_LABEL);

    expect(appJsSource).toContain("Пока нет новостей · ${newsSource}");
    expect(appJsSource).toContain('newsSource || "Discord"');
    expect(appJsSource).toContain('state.classList.add("is-error")');
  });
});
