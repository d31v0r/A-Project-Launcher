import { describe, expect, it } from "vitest";
import {
  DEVELOPER_URL,
  DISCORD_LOGIN_BUTTON_LABEL,
  MEMORY_MAX_GB,
  MEMORY_MIN_GB,
  NAV_BUTTON_IDS,
  PAGES,
  PLAY_CONTROL_IDS,
  REQUIRED_INVOKE_COMMANDS,
  SETTINGS_CONTROL_IDS,
  TRAY_TOGGLE_IDS,
  UI_BOOT_SEQUENCE,
  WINDOW_CONTROL_IDS,
  assertCloseWorksForBothTrayPositions,
  authGateHintText,
  buildOptionLabel,
  buildSaveGameSettingsPayload,
  busyDisablesControls,
  catalogErrorKeepsBuilds,
  catalogRefreshErrorToast,
  clampMemoryGb,
  closeButtonInvoke,
  closeButtonTitle,
  closeWindowAction,
  discordLoginButtonLabel,
  discordRevokedToast,
  discordStatusInvoke,
  isAuthGateLocked,
  isValidMinecraftNick,
  NEWS_EMPTY_TEXT,
  NEWS_LINK_LABEL,
  formatNewsDate,
  friendlyNewsError,
  httpsNewsUrl,
  loadCatalogInvoke,
  loadNewsInvoke,
  newsEmptyMessage,
  newsFeedView,
  maximizeButtonTitle,
  formatProgressMessage,
  nextMonotonicProgress,
  MEMORY_PERSIST_DEBOUNCE_MS,
  memoryChangeMustPersistImmediately,
  memoryGbToMb,
  memoryMbToGb,
  navButtonForPage,
  openExternalLinkInvoke,
  pageIsValid,
  presenceContract,
  PRESENCE_IDLE_STATE,
  PRESENCE_LARGE_IMAGE,
  progressEndsBusy,
  progressMarksLaunched,
  progressPercentWidth,
  runUiBootSequence,
  selectBuildInvoke,
  shouldKeepSavedUsername,
  startGameFailureToast,
  startGameInvoke,
  trayToggleMustPersistImmediately,
  updaterAvailableToast,
  updaterInstallHint,
  updaterNoUpdateToast,
  updaterNotConfiguredToast,
  validateCustomResolution,
  validateStartGame
} from "./app-logic.js";

describe("auth gate", () => {
  it("locks only when Discord is configured and user is logged out", () => {
    expect(isAuthGateLocked({ configured: true, logged_in: false })).toBe(true);
    expect(isAuthGateLocked({ configured: true, logged_in: true })).toBe(false);
    expect(isAuthGateLocked({ configured: false, logged_in: false })).toBe(false);
  });

  it("switches gate hint for pending login", () => {
    expect(authGateHintText(false)).toContain("Войдите через Discord");
    expect(authGateHintText(true)).toContain("Подтвердите вход");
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
      "Не удалось обновить список сборок. Попробуйте позже."
    );
    expect(catalogRefreshErrorToast("")).toContain("Попробуйте позже");
  });

  it("builds catalog invoke payload", () => {
    expect(loadCatalogInvoke(true)).toEqual({
      command: "load_build_catalog",
      args: { forceRefresh: true }
    });
    expect(loadCatalogInvoke(false).args.forceRefresh).toBe(false);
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
    expect(startGameFailureToast("discord-login-required")).toContain("Discord");
  });

  it("rejects busy, bad nick and missing build", () => {
    expect(
      validateStartGame({
        busy: true,
        discordStatus: { configured: false, logged_in: false },
        username: "GoodNick",
        selectedBuildId: "main"
      }).reason
    ).toBe("busy");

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
        discordStatus: { configured: true, logged_in: true, minecraft_username: "xx" },
        username: "xx",
        selectedBuildId: "main"
      }).reason
    ).toBe("discord-nick-invalid");

    expect(
      validateStartGame({
        busy: false,
        discordStatus: { configured: true, logged_in: true, minecraft_username: "GoodNick" },
        username: "GoodNick",
        selectedBuildId: ""
      }).reason
    ).toBe("build-required");

    expect(startGameFailureToast("nick-invalid")).toContain("3 до 16");
    expect(startGameFailureToast("build-required")).toContain("сборку");
    expect(startGameFailureToast("busy")).toBeNull();
  });

  it("accepts valid play request and builds invoke", () => {
    expect(
      validateStartGame({
        busy: false,
        discordStatus: { configured: true, logged_in: true },
        username: "Good_Nick",
        selectedBuildId: "main"
      })
    ).toEqual({ ok: true, username: "Good_Nick" });
    expect(startGameInvoke("Good_Nick", "main")).toEqual({
      command: "start_game",
      args: { username: "Good_Nick", buildId: "main" }
    });
  });
});

describe("memory and resolution", () => {
  it("clamps memory to 2..12 GB", () => {
    expect(clampMemoryGb(1)).toBe(MEMORY_MIN_GB);
    expect(clampMemoryGb(99)).toBe(MEMORY_MAX_GB);
    expect(clampMemoryGb("7.4")).toBe(7);
    expect(clampMemoryGb("nope")).toBe(MEMORY_MIN_GB);
    expect(memoryGbToMb(6)).toBe(6144);
    expect(memoryMbToGb(8192)).toBe(8);
  });

  it("requires immediate memory persist with debounce", () => {
    expect(memoryChangeMustPersistImmediately()).toBe(true);
    expect(MEMORY_PERSIST_DEBOUNCE_MS).toBe(400);
    expect(formatProgressMessage("Скачиваем Java", 42)).toBe("Скачиваем Java · 42%");
    expect(formatProgressMessage("Уже 10%", 10)).toBe("Уже 10%");
  });

  it("keeps launch progress monotonic", () => {
    const first = nextMonotonicProgress(0, 40, "running", "sync");
    expect(first.shown).toBe(40);
    const back = nextMonotonicProgress(first.highWater, 28, "running", "sync");
    expect(back.shown).toBe(40);
    const forward = nextMonotonicProgress(back.highWater, 81, "running", "sync");
    expect(forward.shown).toBe(81);
    const done = nextMonotonicProgress(forward.highWater, 100, "success", "launched");
    expect(done.shown).toBe(100);
    const exited = nextMonotonicProgress(done.highWater, 100, "info", "game-exited");
    expect(exited.shown).toBe(0);
    expect(exited.highWater).toBe(0);
  });

  it("validates custom resolution bounds", () => {
    expect(validateCustomResolution(false, 100, 100).ok).toBe(true);
    expect(validateCustomResolution(true, 1280, 720).ok).toBe(true);
    expect(validateCustomResolution(true, 100, 720).ok).toBe(false);
    expect(validateCustomResolution(true, 1280, 100).ok).toBe(false);
  });

  it("builds save_game_settings payload for tray and memory", () => {
    const payload = buildSaveGameSettingsPayload({
      memoryGb: 6,
      customResolution: false,
      resolutionWidth: 1280,
      resolutionHeight: 720,
      fullscreen: false,
      closeToTray: false,
      hideOnGameLaunch: true
    });
    expect(payload.ok).toBe(true);
    expect(payload.command).toBe("save_game_settings");
    expect(payload.args.closeToTray).toBe(false);
    expect(payload.args.hideOnGameLaunch).toBe(true);
    expect(payload.args.memoryMb).toBe(6144);

    const bad = buildSaveGameSettingsPayload({
      memoryGb: 4,
      customResolution: true,
      resolutionWidth: 10,
      resolutionHeight: 10,
      fullscreen: false,
      closeToTray: true,
      hideOnGameLaunch: true
    });
    expect(bad.ok).toBe(false);
  });
});

describe("login and tray UX contracts", () => {
  it("keeps short login label", () => {
    expect(DISCORD_LOGIN_BUTTON_LABEL).toBe("Войти");
    expect(discordLoginButtonLabel(false)).toBe("Войти");
    expect(discordLoginButtonLabel(true)).toBe("Ожидание браузера…");
  });

  it("maps tray toggle to hide or quit for both positions", () => {
    expect(closeWindowAction(true)).toBe("hide-to-tray");
    expect(closeWindowAction(false)).toBe("quit-app");
    expect(closeButtonTitle(false)).toBe("Закрыть");
    expect(closeButtonInvoke(true).command).toBe("handle_window_close");
    expect(closeButtonInvoke(false).args.closeToTray).toBe(false);
    expect(trayToggleMustPersistImmediately()).toBe(true);
    expect(
      assertCloseWorksForBothTrayPositions((enabled) => ({
        action: closeWindowAction(enabled)
      }))
    ).toBe(true);
  });
});

describe("navigation and build select", () => {
  it("knows only play and settings pages", () => {
    expect(PAGES).toEqual(["play", "settings"]);
    expect(pageIsValid("play")).toBe(true);
    expect(pageIsValid("mods")).toBe(false);
    expect(navButtonForPage("settings")).toBe("nav-settings");
    expect(NAV_BUTTON_IDS).toEqual(["nav-play", "nav-settings"]);
  });

  it("labels recommended builds and selects by id", () => {
    expect(buildOptionLabel({ name: "Main", recommended: true })).toContain("рекоменд");
    expect(buildOptionLabel({ name: "Tech", recommended: false })).toBe("Tech");
    expect(selectBuildInvoke("technical")).toEqual({
      command: "select_build",
      args: { buildId: "technical" }
    });
  });
});

describe("progress and updater", () => {
  it("clamps progress width and ends busy on exit/error", () => {
    expect(progressPercentWidth(150)).toBe("100%");
    expect(progressPercentWidth(-5)).toBe("0%");
    expect(progressPercentWidth("x")).toBeNull();
    expect(progressEndsBusy({ stage: "game-exited" })).toBe(true);
    expect(progressEndsBusy({ status: "error" })).toBe(true);
    expect(progressEndsBusy({ status: "running" })).toBe(false);
    expect(progressMarksLaunched({ status: "success", stage: "launched" })).toBe(true);
    expect(progressMarksLaunched({ status: "success", stage: "game-exited" })).toBe(false);
  });

  it("maps updater toasts and install key mismatch hint", () => {
    expect(updaterNotConfiguredToast(false)).toContain("недоступно");
    expect(updaterNotConfiguredToast(true)).toBeNull();
    expect(updaterNoUpdateToast(false)).toContain("актуальная");
    expect(updaterAvailableToast("0.5.17")).toBe("Доступна новая версия лаунчера.");
    expect(updaterInstallHint("signature failed")).toContain("Скачайте");
    expect(updaterInstallHint("network down")).toBe("network down");
  });
});

describe("discord helpers", () => {
  it("validates nick persistence and revoke toast", () => {
    expect(isValidMinecraftNick("Good_Nick")).toBe(true);
    expect(shouldKeepSavedUsername("ab")).toBe(false);
    expect(discordRevokedToast()).toContain("отозван");
    expect(discordStatusInvoke("logout_discord").command).toBe("logout_discord");
  });

  it("exposes presence buttons, icon key and developer link", () => {
    expect(presenceContract()).toEqual({
      buttons: [
        { label: "Присоединиться", url: "https://discord.gg/89zsuepPN" },
        { label: "Разработчик", url: "https://codexdev.ru" }
      ],
      developerUrl: DEVELOPER_URL,
      idleState: PRESENCE_IDLE_STATE,
      largeImage: "icon"
    });
    expect(openExternalLinkInvoke(DEVELOPER_URL)).toEqual({
      command: "open_https_url",
      args: { url: "https://codexdev.ru" }
    });
    expect(PRESENCE_LARGE_IMAGE).toBe("icon");
  });
});

describe("window and busy contracts", () => {
  it("lists window and tray controls", () => {
    expect(WINDOW_CONTROL_IDS).toEqual(["win-minimize", "win-maximize", "win-close"]);
    expect(TRAY_TOGGLE_IDS).toEqual(["close-to-tray", "hide-on-game-launch"]);
    expect(maximizeButtonTitle(true)).toBe("Свернуть в окно");
    expect(maximizeButtonTitle(false)).toBe("Развернуть");
    expect(busyDisablesControls()).toEqual(SETTINGS_CONTROL_IDS);
    expect(PLAY_CONTROL_IDS).toContain("play-button");
  });

  it("lists required invoke commands including handle_window_close", () => {
    expect(REQUIRED_INVOKE_COMMANDS).toContain("handle_window_close");
    expect(REQUIRED_INVOKE_COMMANDS).toContain("start_game");
    expect(REQUIRED_INVOKE_COMMANDS).toContain("save_game_settings");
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

describe("news feed", () => {
  const sample = {
    id: "1",
    title: "Патч",
    body: "Текст",
    author: "Админ",
    published_at: "2026-03-09T12:00:00Z",
    url: "https://discord.com/channels/1/2/3"
  };

  it("forces refresh only for a manual reload", () => {
    expect(loadNewsInvoke(true)).toEqual({
      command: "get_news_feed",
      args: { forceRefresh: true }
    });
    expect(loadNewsInvoke(false).args.forceRefresh).toBe(false);
  });

  it("renders empty, error and stale states", () => {
    expect(newsFeedView({ items: [], source: "", error: null })).toEqual({
      kind: "empty",
      message: NEWS_EMPTY_TEXT,
      items: [],
      toast: null
    });
    expect(newsEmptyMessage("Discord · Distribution")).toBe(
      "Пока нет новостей · Discord · Distribution"
    );
    const broken = newsFeedView({ items: [], source: "", error: "signature mismatch" });
    expect(broken.kind).toBe("error");
    expect(broken.message).toContain("временно недоступны");
    const stale = newsFeedView({ items: [sample], source: "кэш", error: "timed out" });
    expect(stale.kind).toBe("stale");
    expect(stale.items).toHaveLength(1);
    expect(stale.toast).toContain("Нет связи");
    expect(newsFeedView({ items: [sample], source: "", error: null }).message).toBe("Discord");
  });

  it("exposes empty, error and ready views", () => {
    expect(newsFeedView({ items: [], source: "Discord", error: null })).toEqual({
      kind: "empty",
      message: "Пока нет новостей · Discord",
      items: [],
      toast: null
    });
    expect(newsFeedView({ items: [], source: "", error: "404 Not Found" })).toEqual({
      kind: "error",
      message: "Новостей пока нет. Загляните позже.",
      items: [],
      toast: null
    });
    expect(newsFeedView({ items: [sample], source: "Локальный кэш", error: null })).toEqual({
      kind: "ready",
      message: "Локальный кэш",
      items: [sample],
      toast: null
    });
  });

  it("maps feed failures and accepts only https links", () => {
    expect(friendlyNewsError("404 Not Found")).toContain("Загляните позже");
    expect(friendlyNewsError("APROJECT_DISTRIBUTION_PUBLIC_KEY")).toContain("временно недоступны");
    expect(friendlyNewsError("что-то ещё")).toContain("Попробуйте позже");
    expect(httpsNewsUrl(" https://discord.com/channels/1 ")).toBe(
      "https://discord.com/channels/1"
    );
    expect(httpsNewsUrl("http://discord.com/channels/1")).toBeNull();
    expect(httpsNewsUrl("")).toBeNull();
    expect(formatNewsDate("")).toBe("");
    expect(formatNewsDate("не дата")).toBe("не дата");
    expect(formatNewsDate(sample.published_at)).not.toBe(sample.published_at);
    expect(NEWS_LINK_LABEL).toBe("Открыть в Discord");
  });
});
