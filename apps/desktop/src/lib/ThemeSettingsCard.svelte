<script lang="ts">
	import { _ } from "svelte-i18n";
	import ThemeModeSwitch from "./ThemeModeSwitch.svelte";
	import type { ThemeMode } from "./runtime";

	export let disabled: boolean;
	export let inherited: boolean;
	export let mode: ThemeMode;
	export let onSetThemeMode: (mode: ThemeMode) => void;
</script>

<article class="un-panel settings-card appearance-card" data-hint={$_("settings.hints.theme")}>
	<h3>{$_("settings.theme.title")}</h3>
	<p class="hint">
		{#if mode === "lunar-eclipse"}{$_("theme.compat")}
		{:else if inherited}{$_("theme.inherit")}
		{/if}{$_("settings.theme.note")}
	</p>
	<ThemeModeSwitch {mode} {disabled} onChange={onSetThemeMode} />
</article>
