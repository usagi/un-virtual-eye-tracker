import { mockIPC } from "@tauri-apps/api/mocks";
import enLocaleToml from "../src-tauri/locales/en-US.toml?raw";
import jaLocaleToml from "../src-tauri/locales/ja-JP.toml?raw";

type LocaleBundle = {
  locale: string;
  messages: Record<string, string>;
};

const localeBundles: Record<string, LocaleBundle> = {
  "ja-JP": { locale: "ja-JP", messages: parseFlatTomlMessages(jaLocaleToml) },
  "en-US": { locale: "en-US", messages: parseFlatTomlMessages(enLocaleToml) },
};

export function installDevIpcMock(): void {
  if (hasTauriRuntime()) {
    return;
  }

  mockIPC((cmd, payload) => {
    const args = (payload ?? {}) as Record<string, unknown>;
    switch (cmd) {
      case "i18n_available_locales":
        return Object.keys(localeBundles);
      case "i18n_get_svelte_bundle": {
        const tag = String(args.locale ?? "ja-JP");
        return localeBundles[tag] ?? localeBundles["ja-JP"];
      }
      case "i18n_resolve_default_locale":
        return "ja-JP";
      default:
        throw new Error(`dev IPC mock: unsupported command ${cmd}`);
    }
  });
}

function hasTauriRuntime(): boolean {
  return typeof window !== "undefined" && Boolean((window as any).__TAURI_INTERNALS__);
}

function parseFlatTomlMessages(text: string): Record<string, string> {
  const messages: Record<string, string> = {};
  let section = "";

  for (const rawLine of text.split(/\r?\n/)) {
    const line = rawLine.trim();
    if (!line || line.startsWith("#") || line.startsWith("_")) {
      continue;
    }
    const sectionMatch = line.match(/^\[([^\]]+)\]$/);
    if (sectionMatch) {
      section = sectionMatch[1] ?? "";
      continue;
    }
    const pairMatch = line.match(/^([A-Za-z0-9_]+)\s*=\s*("(?:\\.|[^"\\])*")\s*$/);
    if (!pairMatch) {
      continue;
    }
    const key = pairMatch[1];
    const value = JSON.parse(pairMatch[2]) as string;
    messages[section ? `${section}.${key}` : key] = value.replaceAll("%{", "{");
  }

  return messages;
}
