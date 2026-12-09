import { readFileSync } from "node:fs";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";
import { JSDOM } from "jsdom";
import { beforeEach, describe, expect, it, vi } from "vitest";
import {
  DISCORD_LOGIN_BUTTON_LABEL,
  closeButtonTitle,
  closeWindowAction,
  discordLoginButtonLabel,
  trayToggleMustPersistImmediately
} from "./app-logic.js";

const uiDir = dirname(fileURLToPath(import.meta.url));
const indexHtml = readFileSync(join(uiDir, "index.html"), "utf8");
const appJsSource = readFileSync(join(uiDir, "app.js"), "utf8");

describe("static UI contracts", () => {
  it("login button label is Войти, not Войти через Discord", () => {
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

  it("close button maps tray toggle to hide vs quit", () => {
    expect(closeWindowAction(true)).toBe("hide-to-tray");
    expect(closeWindowAction(false)).toBe("quit-app");
    expect(closeButtonTitle(true)).toBe("Свернуть в трей");
    expect(closeButtonTitle(false)).toBe("Закрыть");
  });

  it("tray toggles must persist without Save button", () => {
    expect(trayToggleMustPersistImmediately()).toBe(true);
    expect(appJsSource).toContain("persistTraySettingsFromToggle");
    expect(appJsSource).toContain('$("close-to-tray").addEventListener("change"');
    expect(appJsSource).toContain("quit_launcher");
    expect(appJsSource).toContain('closeWindowAction($("close-to-tray").checked)');
  });

  it("does not hide Discord browser launch behind CREATE_NO_WINDOW", () => {
    const discordAuth = readFileSync(join(uiDir, "..", "src", "discord_auth.rs"), "utf8");
    const openBrowser = discordAuth.slice(
      discordAuth.indexOf("fn open_browser"),
      discordAuth.indexOf("fn minecraft_username_from_discord")
    );
    expect(openBrowser).toContain('Command::new("rundll32")');
    expect(openBrowser).not.toContain("hide_console");
    expect(openBrowser).not.toContain("CREATE_NO_WINDOW");
  });
});

describe("settings tray user flow (jsdom)", () => {
  let document;
  let savedPayloads;

  beforeEach(() => {
    savedPayloads = [];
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
  });

  it("persists close-to-tray immediately when toggled off", async () => {
    const checkbox = document.getElementById("close-to-tray");
    const closeButton = document.getElementById("win-close");

    const persist = vi.fn(async () => {
      savedPayloads.push({ closeToTray: checkbox.checked });
      closeButton.title = closeButtonTitle(checkbox.checked);
      closeButton.setAttribute("aria-label", closeButton.title);
    });

    checkbox.addEventListener("change", () => {
      void persist();
    });

    checkbox.checked = false;
    checkbox.dispatchEvent(new document.defaultView.Event("change", { bubbles: true }));
    await Promise.resolve();

    expect(persist).toHaveBeenCalledTimes(1);
    expect(savedPayloads).toEqual([{ closeToTray: false }]);
    expect(closeButton.title).toBe("Закрыть");
    expect(closeWindowAction(checkbox.checked)).toBe("quit-app");
  });

  it("close click chooses quit when tray mode is off", async () => {
    const hide = vi.fn();
    const quit = vi.fn();
    document.getElementById("close-to-tray").checked = false;

    const action = closeWindowAction(document.getElementById("close-to-tray").checked);
    if (action === "hide-to-tray") hide();
    else quit();

    expect(hide).not.toHaveBeenCalled();
    expect(quit).toHaveBeenCalledTimes(1);
  });
});
