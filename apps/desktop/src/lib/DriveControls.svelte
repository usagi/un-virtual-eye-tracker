<script lang="ts">
	import { _ } from "svelte-i18n";
	import { RotateCcw, MoveHorizontal, CornerDownLeft } from "@lucide/svelte";
	import { drivingDefaults, type Driving } from "./runtime";
	export let value: Driving;
	export let save: (next: Driving) => void;
	function expand(v: Driving) {
		return { ...v, down_deg: v.down_deg ?? v.vertical_deg };
	}
	let d = expand(value);
	$: d = expand(value);
	$: groups = [
		[
			{ key: "start_deg", min: Math.max(12, d.release_deg + 1, d.gaze_assist ? d.early_deg : 12), max: 36 },
			{ key: "early_deg", min: Math.max(8, d.release_deg + 1), max: Math.min(30, d.start_deg, d.right_start_deg ?? 36) },
			{ key: "sensitivity", min: 50, max: 200 },
			{ key: "vertical_deg", min: 0, max: 20 },
			{ key: "down_deg", min: 0, max: 20 },
		],
		[
			{ key: "hold", min: 0, max: 100 },
			{ key: "release_deg", min: 2, max: Math.min(12, d.early_deg - 1) },
		],
	] as const;
	function update(next: Driving) {
		if (!next.gaze_assist) next.early_deg = Math.min(next.early_deg, next.start_deg, next.right_start_deg ?? 36);
		if (next.right_start_deg === next.start_deg) delete next.right_start_deg;
		if (next.right_sensitivity === next.sensitivity) delete next.right_sensitivity;
		d = expand(next);
		if (next.down_deg === next.vertical_deg) delete next.down_deg;
		save(next);
	}
</script>

<p>{$_("drive.intro")}</p>
{#if d.right_start_deg != null || d.right_sensitivity != null || d.up_sensitivity != null || d.down_sensitivity != null}
	<p>
		{$_("drive.directional")}
		{#if d.right_start_deg != null}{$_("drive.right_start_deg")} {d.right_start_deg}°　{/if}
		{#if d.right_sensitivity != null}{$_("drive.right_sensitivity")} {Math.round(d.right_sensitivity * 100)}%　{/if}
		{#if d.up_sensitivity != null}{$_("drive.up_sensitivity")} {Math.round(d.up_sensitivity * 100)}%　{/if}
		{#if d.down_sensitivity != null}{$_("drive.down_sensitivity")} {Math.round(d.down_sensitivity * 100)}%{/if}
	</p>
{/if}
{#each groups as group, i}
	<section>
		<h3>
			{#if i === 0}<MoveHorizontal size={17} />{$_("drive.timing")}{:else}<CornerDownLeft size={17} />{$_("drive.settle")}{/if}
		</h3>
		{#if i === 0}
			<label class="assist"
				><input
					class="un-switch un-glow un-slide"
					type="checkbox"
					checked={d.gaze_assist}
					on:change={(e) => update({ ...d, gaze_assist: e.currentTarget.checked })}
				/>{$_("drive.assist")}</label
			>
		{/if}
		{#each group as field}
			{@const key = field.key}
			{@const title = key === "start_deg" && d.right_start_deg != null ? "left_start_deg" : key === "sensitivity" && d.right_sensitivity != null ? "left_sensitivity" : key}
			{@const scale = key === "hold" || key === "sensitivity" ? 100 : 1}
			{@const off = (key === "early_deg" && !d.gaze_assist) || (key === "release_deg" && !d.hold)}
			<label class="axis" class:off>
				<span>{$_("drive." + title)}</span>
				<input
					class="un-range"
					type="range"
					aria-label={$_("drive." + title)}
					disabled={off}
					min={field.min}
					max={field.max}
					step="1"
					value={Math.round(d[key] * scale)}
					on:input={(e) => (d = { ...d, [key]: e.currentTarget.valueAsNumber / scale })}
					on:change={(e) => update({ ...d, [key]: e.currentTarget.valueAsNumber / scale })}
				/>
				<output>{Math.round(d[key] * scale)}{scale === 100 ? "%" : "°"}</output></label
			>
		{/each}
		{#if i === 1}<p>{$_("drive.help")}</p>{/if}
	</section>
{/each}
<footer>
	<span>{$_("drive.note")}</span><button class="un-button" on:click={() => update({ ...drivingDefaults })}
		><RotateCcw size={14} />{$_("drive.reset")}</button
	>
</footer>

<style>
	p,
	footer {
		margin: 0;
		color: var(--ink-soft);
		font-size: 13px;
		line-height: 1.5;
	}
	section {
		display: grid;
		gap: 6px;
		background: var(--panel);
		border-radius: 10px;
		border: 1px solid var(--line);
		padding: 12px 14px;
	}
	h3,
	.assist,
	button,
	footer {
		display: flex;
		align-items: center;
		gap: 8px;
	}
	h3 {
		color: var(--accent-strong);
		font-size: 14px;
		margin: 0 0 2px;
	}
	.assist {
		cursor: pointer;
		font-weight: 500;
		margin: 1px 0 4px;
	}
	.axis {
		display: grid;
		grid-template-columns: 155px minmax(60px, 1fr) 56px;
		align-items: center;
		gap: 10px;
		min-height: 28px;
	}
	.off {
		opacity: 0.52;
	}
	input[type="range"] {
		margin: 0;
	}
	output {
		font: 600 14px var(--mono);
		color: var(--ink);
		text-align: right;
	}
	footer {
		justify-content: space-between;
		gap: 16px;
	}
	footer span {
		max-width: 60%;
	}
	button {
		padding: 7px 9px;
	}
</style>
