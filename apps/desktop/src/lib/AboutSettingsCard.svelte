<script lang="ts">
  import { _ } from "svelte-i18n";

  export let appVersion: string;
</script>

<article class="settings-card settings-card--wide" data-hint={$_("settings.hints.about")}>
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
</article>
