import { describe, expect, it } from "vitest";
import {
  DISCORD_LOGIN_BUTTON_LABEL,
  UI_BOOT_SEQUENCE,
  catalogErrorKeepsBuilds,
  catalogRefreshErrorToast,
  closeButtonTitle,
  closeWindowAction,
  discordLoginButtonLabel,
  isAuthGateLocked,
  runUiBootSequence,
  trayToggleMustPersistImmediately,
  validateStartGame
} from "./app-logic.js";

describe("auth gate", () => {
  it("locks only when Discord is configured and user is logged out", () => {
    expect(isAuthGateLocked({ configured: true, logged_in: false })).toBe(true);
    expect(isAuthGateLocked({ configured: true, logged_in: true })).toBe(false);
    expect(isAuthGateLocked({ configured: false, logged_in: false })).toBe(false);
  });
});

describe("catalog refresh errors", () => {
  it("keeps previous builds on forced refresh failure", () => {
    expect(catalogErrorKeepsBuilds(2, true)).toBe(true);
    expect(catalogErrorKeepsBuilds(0, true)).toBe(false);
    expect(catalogErrorKeepsBuilds(2, false)).toBe(false);
  });

  it("builds toast with error detail", () => {
    expect(catalogRefreshErrorToast("timeout")).toBe(
      "Не удалось обновить список: timeout"
    );
  });
});

describe("start game validation", () => {
  it("requires Discord login when configured", () => {
    expect(
      validateStartGame({
        busy: false,
        discordStatus: { configured: true, logged_in: false },
        username: "PlayerOne",
        selectedBuildId: "main"
      }).reason
    ).toBe("discord-login-required");
  });

  it("rejects bad nick and missing build", () => {
    expect(
      validateStartGame({
        busy: false,
        discordStatus: { configured: false, logged_in: false },
        username: "ab",
        selectedBuildId: "main"
      }).reason
    ).toBe("nick-invalid");

    expect(
      validateStartGame({
        busy: false,
        discordStatus: { configured: true, logged_in: true, minecraft_username: "GoodNick" },
        username: "GoodNick",
        selectedBuildId: ""
      }).reason
    ).toBe("build-required");
  });

  it("accepts valid play request", () => {
    expect(
      validateStartGame({
        busy: false,
        discordStatus: { configured: true, logged_in: true },
        username: "Good_Nick",
        selectedBuildId: "main"
      })
    ).toEqual({ ok: true, username: "Good_Nick" });
  });
});

describe("login and tray UX contracts", () => {
  it("keeps short login label", () => {
    expect(DISCORD_LOGIN_BUTTON_LABEL).toBe("Войти");
    expect(discordLoginButtonLabel(false)).toBe("Войти");
  });

  it("maps tray toggle to hide or quit", () => {
    expect(closeWindowAction(true)).toBe("hide-to-tray");
    expect(closeWindowAction(false)).toBe("quit-app");
    expect(closeButtonTitle(false)).toBe("Закрыть");
    expect(trayToggleMustPersistImmediately()).toBe(true);
  });
});

describe("boot sequence", () => {
  it("runs discord listeners before catalog and auth refresh", async () => {
    const order = [];
    const completed = await runUiBootSequence({
      "launcher-listeners": async () => {
        order.push("launcher-listeners");
      },
      "discord-listeners": async () => {
        order.push("discord-listeners");
      },
      loadSettings: async () => {
        order.push("loadSettings");
      },
      loadCatalog: async () => {
        order.push("loadCatalog");
      },
      refreshDiscordAuth: async () => {
        order.push("refreshDiscordAuth");
      }
    });

    expect(completed).toEqual(UI_BOOT_SEQUENCE);
    expect(order.indexOf("discord-listeners")).toBeLessThan(order.indexOf("loadCatalog"));
    expect(order.indexOf("discord-listeners")).toBeLessThan(order.indexOf("refreshDiscordAuth"));
  });

  it("fails when a boot step is missing", async () => {
    await expect(runUiBootSequence({})).rejects.toThrow(/Missing boot step/);
  });
});
