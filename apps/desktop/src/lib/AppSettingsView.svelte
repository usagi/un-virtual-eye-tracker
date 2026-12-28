<script lang="ts">
	import StartupChoice from "./StartupChoice.svelte";
	import { _ } from "svelte-i18n";
	import AboutSettingsCard from "./AboutSettingsCard.svelte";
	import LanguageSettingsCard from "./LanguageSettingsCard.svelte";
	import ThemeSettingsCard from "./ThemeSettingsCard.svelte";
	import type { AppSettings, ThemeMode } from "./runtime";

	export let appSettings: AppSettings;
	export let disabled: boolean;
	export let inherited: boolean;
	export let mode: ThemeMode;
	export let availableLocales: string[];
	export let appVersion: string;
	export let onSetThemeMode: (mode: ThemeMode) => void;
	export let onSetLocale: (locale: string) => void | Promise<void>;
</script>

<section class="view app-settings-view" aria-label={$_("settings.title")}>
	<div class="settings-page-head">
		<div>
			<h2>{$_("settings.title")}</h2>
			<p>{$_("settings.subtitle")}</p>
		</div>
	</div>
	<div class="settings-scroll">
		<div class="settings-grid">
			<ThemeSettingsCard {inherited} {mode} {disabled} {onSetThemeMode} />
			<LanguageSettingsCard {appSettings} {availableLocales} {onSetLocale} />
			<StartupChoice />
			<AboutSettingsCard {appVersion} />
		</div>
	</div>
</section>
