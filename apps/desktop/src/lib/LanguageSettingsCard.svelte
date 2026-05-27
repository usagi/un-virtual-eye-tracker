<script lang="ts">
  import { _ } from "svelte-i18n";
  import type { AppSettings } from "./runtime";

  export let appSettings: AppSettings;
  export let availableLocales: string[];
  export let onSetLocale: (locale: string) => void | Promise<void>;

  function localeLabel(locale: string): string {
    if (locale === "ja-JP") return "日本語 (ja-JP)";
    if (locale === "en-US") return "English (en-US)";
    return locale;
  }
</script>

<article class="settings-card" data-hint={$_("settings.hints.language")}>
  <h3>{$_("settings.language.title")}</h3>
  <p class="hint">{$_("settings.language.note")}</p>
  <label class="setting-row" for="ui-locale">
    <span>{$_("language.label")}</span>
    <select
      id="ui-locale"
      value={appSettings.locale}
      on:change={(event) =>
        onSetLocale((event.currentTarget as HTMLSelectElement).value)}
    >
      <option value="">{$_("language.system_option")}</option>
      {#each availableLocales as tag (tag)}
        <option value={tag}>{localeLabel(tag)}</option>
      {/each}
    </select>
  </label>
</article>
