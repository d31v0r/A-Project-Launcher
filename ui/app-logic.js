export const DISCORD_LOGIN_BUTTON_LABEL = "Войти";
export const DISCORD_LOGIN_PENDING_LABEL = "Ожидание браузера…";

export function isAuthGateLocked(discordStatus) {
  return Boolean(discordStatus?.configured && !discordStatus?.logged_in);
}

export function discordLoginButtonLabel(pending) {
  return pending ? DISCORD_LOGIN_PENDING_LABEL : DISCORD_LOGIN_BUTTON_LABEL;
}

export function closeWindowAction(closeToTrayEnabled) {
  return closeToTrayEnabled ? "hide-to-tray" : "quit-app";
}

export function closeButtonTitle(closeToTrayEnabled) {
  return closeToTrayEnabled ? "Свернуть в трей" : "Закрыть";
}

export function trayToggleMustPersistImmediately() {
  return true;
}

export function catalogErrorKeepsBuilds(buildsLength, forceRemote) {
  return buildsLength > 0 && forceRemote === true;
}

export function catalogRefreshErrorToast(detail) {
  return `Не удалось обновить список: ${String(detail || "неизвестная ошибка")}`;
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
