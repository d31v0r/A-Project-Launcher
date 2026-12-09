import { readFileSync } from "node:fs";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";
import { JSDOM } from "jsdom";
import { beforeEach, describe, expect, it, vi } from "vitest";
import {
  DEVELOPER_URL,
  DISCORD_INVITE_URL,
  DISCORD_LOGIN_BUTTON_LABEL,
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
  loadCatalogInvoke,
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

  it("does not call removed helpers that would throw at runtime", () => {
    for (const call of FORBIDDEN_UNDEFINED_CALLS) {
      expect(appJsSource).not.toContain(call);
    }
  });

  it("boots with silent update check and background catalog refresh", () => {
    expect(appJsSource).toContain("checkLauncherUpdate(true)");
    expect(appJsSource).toContain("loadBuildCatalog(false, true)");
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
    expect(presenceRs).toContain(`"${DEVELOPER_URL}"`);
    expect(presenceRs).toContain(`"${DISCORD_INVITE_URL}"`);
    expect(presenceRs).toContain(`"${PRESENCE_JOIN_BUTTON_LABEL}"`);
    expect(presenceRs).toContain(`"${PRESENCE_DEVELOPER_BUTTON_LABEL}"`);
    expect(presenceRs).toContain(`"${PRESENCE_IDLE_STATE}"`);
    expect(presenceRs).toContain(`PRESENCE_LARGE_IMAGE: &str = "${PRESENCE_LARGE_IMAGE}"`);
    expect(presenceRs).toContain("append_buttons");
    expect(mainRs).toContain("discord_presence::start()");
    expect(appJsSource).toContain(`url: "${DEVELOPER_URL}"`);
    expect(indexHtml).not.toContain("discord-community-link");
  });

  it("opens developer site through open_https_url", async () => {
    const invoke = vi.fn(async () => null);
    const request = openExternalLinkInvoke(DEVELOPER_URL);
    await invoke(request.command, request.args);
    expect(invoke).toHaveBeenCalledWith("open_https_url", { url: "https://codexdev.ru" });
  });
});
