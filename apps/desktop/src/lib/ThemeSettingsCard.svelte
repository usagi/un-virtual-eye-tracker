<script lang="ts">
  import { _ } from "svelte-i18n";
  import ThemeModeSwitch from "./ThemeModeSwitch.svelte";
  import type { ThemeMode } from "./runtime";

  export let mode: ThemeMode;
  export let onSetThemeMode: (mode: ThemeMode) => void;
</script>

<article class="settings-card" data-hint={$_("settings.hints.theme")}>
  <h3>{$_("settings.theme.title")}</h3>
  <p class="hint">{$_("settings.theme.note")}</p>
  <ThemeModeSwitch {mode} onChange={onSetThemeMode} />
</article>
