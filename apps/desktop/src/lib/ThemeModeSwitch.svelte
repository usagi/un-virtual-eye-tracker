<script lang="ts">
  import { _ } from "svelte-i18n";
  import { Monitor, Moon, Sun } from "@lucide/svelte";
  import type { ThemeMode } from "./runtime";

  export let mode: ThemeMode;
  export let className = "segmented-control";
  export let title: string | undefined = undefined;
  export let ariaLabel = "";
  export let onChange: (mode: ThemeMode) => void;
</script>

<div class={className} {title} aria-label={ariaLabel || $_("settings.theme.label")}>
  <button
    type="button"
    class:active={mode === "system"}
    on:click={() => onChange("system")}
  >
    <Monitor size={15} aria-hidden="true" />
    {$_("theme.system")}
  </button>
  <button
    type="button"
    class:active={mode === "light"}
    on:click={() => onChange("light")}
  >
    <Sun size={15} aria-hidden="true" />
    {$_("theme.light")}
  </button>
  <button
    type="button"
    class:active={mode === "dark"}
    on:click={() => onChange("dark")}
  >
    <Moon size={15} aria-hidden="true" />
    {$_("theme.dark")}
  </button>
</div>
