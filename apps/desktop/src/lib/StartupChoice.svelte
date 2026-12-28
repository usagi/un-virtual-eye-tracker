<script lang="ts">
 import { invoke, isTauri } from "@tauri-apps/api/core";
 import { onMount } from "svelte";
 import { _ } from "svelte-i18n";
 type Choice = { available: boolean; native: boolean; fallback: boolean };
 let choice: Choice | undefined;
 let busy = false;
 let error = "";
 async function select(native: boolean | null) {
  busy = true;
  error = "";
  try {
   choice = await invoke<Choice>("startup_ui", { native });
  } catch (e) {
   error = String(e);
  } finally {
   busy = false;
  }
 }
 onMount(() => { if (isTauri()) void select(null); });
</script>

{#if choice || error}
 <article class="un-panel settings-card settings-card--wide">
  <h3>{$_("startup.title")}</h3>
  {#if choice}
   {#if choice.fallback}<p role="alert">{$_("startup.fallback")}</p>{/if}
   <p>{$_("startup.note")}</p>
   <div class="un-segmented" role="group" aria-label={$_("startup.title")}>
    <button type="button" class:active={!choice.native} aria-pressed={!choice.native} disabled={busy} onclick={() => select(false)}>Web</button>
    <button type="button" class:active={choice.native} aria-pressed={choice.native} disabled={busy || !choice.available} onclick={() => select(true)}>{$_("startup.native")}</button>
   </div>
   <p role="status">{!choice.available ? $_("startup.missing") : choice.native ? $_("startup.next_native") : $_("startup.next_web")}</p>
  {/if}
  {#if error}<p role="alert">{error}</p>{/if}
 </article>
{/if}
