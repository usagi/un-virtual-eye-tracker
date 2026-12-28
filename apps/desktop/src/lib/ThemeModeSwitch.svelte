<script lang="ts">
	import { _ } from "svelte-i18n";
	import { Monitor, Sun, Eclipse } from "@lucide/svelte";
	import type { ThemeMode } from "./runtime";

	const choices = [
		["system", Monitor],
		["annular-eclipse", Eclipse],
		["midnight-sun", Sun],
	] as const;
	export let disabled = false;
	export let mode: ThemeMode;
	export let className = "segmented-control";
	export let title: string | undefined = undefined;
	export let ariaLabel = "";
	// A pointer theme change must not blur an unfinished edit or commit its value.
	function preserveEdit(event: MouseEvent) {
		if (document.activeElement?.matches("input,textarea,[contenteditable=true]")) event.preventDefault();
	}
	export let onChange: (mode: ThemeMode) => void;
</script>

<div class={"un-segmented " + className} {title} aria-label={ariaLabel || $_("settings.theme.label")}>
	{#each choices as [value, icon]}
		<button
			type="button"
			{disabled}
			data-mode={value}
			class:active={mode === value}
			aria-pressed={mode === value}
			on:mousedown={preserveEdit}
			on:click={() => onChange(value)}
		>
			<svelte:component this={icon} size={15} aria-hidden="true" />
			{$_("theme." + value)}
		</button>
	{/each}
</div>
