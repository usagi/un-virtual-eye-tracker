import { defaultBlend, type Blend } from "./lib/runtime";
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

let appSettings = {
	themeMode: null as string | null,
	locale: "",
};

const runtimeSnapshot = {
	blend: defaultBlend,
	blendReading: null,
	inputConnected: false,
	outputEnabled: false,
	outputClutchEngaged: false,
	outputClutchHotkey: "Ctrl+Shift+F12",
	outputClutchHotkeyMode: "toggle",
	persistSessionSettings: false,
	paused: false,
	inputSource: "vmc_osc",
	vmcOscPort: 39539,
	unmfZKey: "un-motion/frame/v1",
	unmfZTopicMode: "frame",
	unmfZConnect: null,
	vmcOscPassthroughEnabled: false,
	vmcOscPassthroughMode: "raw_udp_forward",
	vmcOscPassthroughTargets: [],
	outputBackend: "ets2",
	outputSendFilterMode: "unrestricted",
	outputSendFilterProcessNames: [],
	outputSendFilterAllowed: true,
	outputSendFilterActiveProcess: null,
	yawPosOutputMultiplier: 1,
	yawNegOutputMultiplier: 1,
	pitchPosOutputMultiplier: 1,
	pitchNegOutputMultiplier: 1,
	yawPosInputDeadzone: 0.05,
	yawNegInputDeadzone: 0.05,
	pitchPosInputDeadzone: 0,
	pitchNegInputDeadzone: 0,
	yawPosInputRangeEnd: 1,
	yawNegInputRangeEnd: 1,
	pitchPosInputRangeEnd: 1,
	pitchNegInputRangeEnd: 1,
	yawPosOutputRangeStart: 0,
	yawNegOutputRangeStart: 0,
	pitchPosOutputRangeStart: 0,
	pitchNegOutputRangeStart: 0,
	ets2RelativeAngularVelocityDegPerSec: 45,
	ets2RelativeAccumulationResetEnabled: true,
	ets2RelativeAccumulationResetTimeoutSecs: 1.5,
	ets2RelativeAutoReturnAngularVelocityDegPerSec: 90,
	invertOutputYaw: false,
	invertOutputPitch: false,
	spikeRejectionEnabled: true,
	outputEasingEnabled: false,
	outputEasingAlpha: 0.35,
	lookYawNorm: 0,
	lookPitchNorm: 0,
	lookYawNormRaw: 0,
	lookPitchNormRaw: 0,
	confidence: 0,
	active: false,
	lastError: null,
	updatedAtMs: Date.now(),
	configUpgradePending: false,
};

export function installDevIpcMock(): void {
	if (hasTauriRuntime()) {
		return;
	}

	mockIPC((cmd, payload) => {
		const args = (payload ?? {}) as Record<string, unknown>;
		switch (cmd) {
			case "package_manager":
				return false;
			case "i18n_available_locales":
				return Object.keys(localeBundles);
			case "i18n_get_svelte_bundle": {
				const tag = String(args.locale ?? "ja-JP");
				return localeBundles[tag] ?? localeBundles["ja-JP"];
			}
			case "i18n_resolve_default_locale":
				return "ja-JP";
			case "set_blend":
				runtimeSnapshot.blend = args.blend as Blend;
				return;
			case "guide_action":
				// Leaving the guide cancels any pending measurement. The preview has no live input.
				if (args.action === "cancel") return;
				throw new Error("dev IPC mock: calibration requires native input");
			case "get_runtime_snapshot":
				return {
					...runtimeSnapshot,
					updatedAtMs: Date.now(),
				};
			case "list_running_processes":
				return ["eurotrucks2.exe", "notepad.exe"];
			case "get_app_settings":
				return appSettings;
			case "sync_app_settings":
				appSettings = {
					...appSettings,
					...((args.settings as Record<string, string>) ?? {}),
				};
				return appSettings;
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
		const pairMatch = line.match(/^([A-Za-z0-9_-]+)\s*=\s*("(?:\\.|[^"\\])*")\s*$/);
		if (!pairMatch) {
			continue;
		}
		const key = pairMatch[1];
		const value = JSON.parse(pairMatch[2]) as string;
		messages[section ? `${section}.${key}` : key] = value.replaceAll("%{", "{");
	}

	return messages;
}
