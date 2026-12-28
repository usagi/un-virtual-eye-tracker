<script lang="ts">
	import unuitLicense from "../vendor/unuit/LICENSE?raw";
	import { invoke } from "@tauri-apps/api/core";
	import { onMount } from "svelte";
	import { _ } from "svelte-i18n";

	export let appVersion: string;
	let available = false;
	let failure = "";
	async function manager(launch: boolean) {
		try {
			failure = "";
			available = await invoke<boolean>("package_manager", { launch });
			if (launch && !available) failure = $_("settings.about.manager_missing");
		} catch (err) {
			failure = String(err);
		}
	}
	onMount(() => {
		void manager(false);
	});
</script>

<article class="un-panel settings-card settings-card--wide" data-hint={$_("settings.hints.about")}>
	<h3>{$_("settings.about.title")}</h3>
	<dl class="about-grid">
		<dt>{$_("settings.about.app")}</dt>
		<dd>{$_("settings.about.app_value")}</dd>
		<dt>{$_("settings.about.version")}</dt>
		<dd>{appVersion || $_("app.version_unknown")}</dd>
		<dt>{$_("settings.about.repository")}</dt>
		<dd>
			<a href={$_("settings.about.repository_url")} target="_blank" rel="noreferrer">
				{$_("settings.about.repository_label")}
			</a>
		</dd>
		<dt>{$_("settings.about.license")}</dt>
		<dd>{$_("settings.about.license_value")}</dd>
	</dl>
	<details>
		<summary>UNUIT · MIT License</summary>
		<pre style="white-space: pre-wrap; overflow-wrap: anywhere">{unuitLicense}</pre>
	</details>
	{#if available}
		<button type="button" onclick={() => manager(true)}>{$_("settings.about.manager")}</button>
		<p>{$_("settings.about.manager_note")}</p>
	{/if}
	{#if failure}<p role="alert">{failure}</p>{/if}
</article>
