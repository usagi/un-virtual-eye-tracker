import { parsePreference, type Preference } from "../vendor/unuit/theme";

// Scoped to the UNVET WebView. Never write the resolved OS color or mutate the legacy TOML.
const key = "unvet.appearance.v1";
type Appearance = {
	mode: Preference;
	legacy: string | null;
	raw: string | null;
	inherited: boolean;
	error: boolean;
};

export function readAppearance(legacy: string | null): Appearance {
	const mode =
		legacy === "dark"
			? "annular-eclipse"
			: legacy === "light"
				? "midnight-sun"
				: legacy === "system" || legacy === null
					? "system"
					: "lunar-eclipse";
	const previous: Appearance = { mode, legacy, raw: null, inherited: legacy === "system", error: false };
	try {
		const raw = localStorage.getItem(key);
		if (raw === null) return { ...previous, error: legacy !== null && !["dark", "light", "system"].includes(legacy) };
		const saved = JSON.parse(raw);
		const choice = parsePreference(saved?.mode);
		if (choice && saved.legacy === legacy) return { mode: choice, legacy, raw, inherited: false, error: false };
	} catch {
		// Keep both originals on corruption, access failure or a change made in an older version.
	}
	return { ...previous, error: true };
}

export function saveAppearance(current: Appearance, mode: Preference): Appearance {
	if (mode === "lunar-eclipse" || current.error || (current.raw !== null && current.mode === mode)) return current;
	try {
		if (localStorage.getItem(key) !== current.raw) return { ...current, error: true };
		const raw = JSON.stringify({ mode, legacy: current.legacy });
		localStorage.setItem(key, raw);
		if (localStorage.getItem(key) === raw) return { ...current, mode, raw, inherited: false };
	} catch {
		// Storage may be unavailable or full. Do not indicate success.
	}
	return { ...current, error: true };
}
