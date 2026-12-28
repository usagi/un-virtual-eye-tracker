<script lang="ts">
	import { _ } from "svelte-i18n";
	import { CarFront, SlidersHorizontal } from "@lucide/svelte";
	import DriveControls from "./DriveControls.svelte";
	import { drivingDefaults, setBlend, type Blend, type RuntimeSnapshot } from "./runtime";
	export let snapshot: RuntimeSnapshot;
	let draft = { ...snapshot.blend };
	const rows = ["head", "eye", "mixed"] as const;
	const gains = ["head_yaw", "head_pitch", "eye_yaw", "eye_pitch"] as const;
	const inversions = ["invert_head_yaw", "invert_head_pitch", "invert_eye_yaw", "invert_eye_pitch"] as const;
	const presets = [
		{ name: "headOnly", values: [100, 100, 0, 0] },
		{ name: "headMore", values: [55, 75, 45, 25] },
		{ name: "balanced", values: [30, 60, 70, 40] },
		{ name: "eyeMore", values: [15, 30, 85, 70] },
		{ name: "eyeOnly", values: [0, 0, 100, 100] },
	];
	$: driving = draft.driving ?? { ...drivingDefaults, enabled: false };
	let error = "";
	let queue = Promise.resolve();
	function apply(next: Blend) {
		draft = next;
		queue = queue.then(async () => {
			try {
				await setBlend(next);
				error = "";
			} catch (e) {
				if (draft === next) draft = { ...snapshot.blend };
				error = String(e);
			}
		});
	}
	function choose(values: number[]) {
		const next = { ...draft };
		gains.forEach((key, i) => (next[key] = values[i] / 100));
		apply(next);
	}
	function clearInversions() {
		const next = { ...draft };
		inversions.forEach((k) => (next[k] = false));
		apply(next);
	}
	$: selected = presets.find((p) => gains.every((k, i) => Math.abs(draft[k] * 100 - p.values[i]) < 0.001))?.name;
	$: live = snapshot.inputConnected && snapshot.active && !snapshot.paused ? snapshot.blendReading : null;
	const signed = (value: number) => (value > 0 ? "+" : "") + value.toFixed(1) + "°";
</script>

<section class="un-panel deck-section mix-panel">
	<header>
		<h2>{$_("blend.title")}</h2>
		{#if !snapshot.persistSessionSettings}<em>{$_("blend.session")}</em>{/if}
	</header>
	<div class="un-segmented modes" role="group" aria-label={$_("drive.mode")}>
		<button aria-pressed={!driving.enabled} on:click={() => apply({ ...draft, driving: { ...driving, enabled: false } })}
			><SlidersHorizontal size={18} />{$_("drive.standard")}</button
		>
		<button aria-pressed={driving.enabled} on:click={() => apply({ ...draft, driving: { ...driving, enabled: true } })}
			><CarFront size={20} />{$_("drive.name")}</button
		>
	</div>
	{#if driving.enabled}
		<DriveControls value={driving} save={(next) => apply({ ...draft, driving: next })} />
	{:else}
		<p>{$_("blend.hint")}</p>
		<div class="choices" role="group" aria-label={$_("blend.preset")}>
			{#each presets as preset}
				<button class="un-button" type="button" aria-pressed={selected === preset.name} on:click={() => choose(preset.values)}
					>{$_("blend." + preset.name)}</button
				>
			{/each}
			<span class:custom={!selected}>{$_("blend.custom")}</span>
		</div>
		<div class="controls">
			{#each ["head", "eye"] as part, p}
				<div class="group">
					<strong>{$_("blend." + part)}</strong>
					{#each ["yaw", "pitch"] as axis, i}
						{@const gain = gains[2 * p + i]}
						{@const flip = inversions[2 * p + i]}
						{@const name = $_("blend." + part) + " / " + $_("blend." + axis)}
						<div class="gain">
							<span>{$_("blend." + axis)}</span>
							<input
								class="un-range"
								aria-label={name}
								type="range"
								min="0"
								max="200"
								step="1"
								value={Math.round(draft[gain] * 100)}
								on:input={(e) => (draft = { ...draft, [gain]: e.currentTarget.valueAsNumber / 100 })}
								on:change={(e) => apply({ ...draft, [gain]: e.currentTarget.valueAsNumber / 100 })}
							/>
							<div class="number">
								<input
									class="un-field"
									type="number"
									aria-label={name + " %"}
									min="0"
									max="200"
									step="1"
									value={Math.round(draft[gain] * 100)}
									on:change={(e) => {
										const n = e.currentTarget;
										if (n.value && n.validity.valid) apply({ ...draft, [gain]: n.valueAsNumber / 100 });
										else n.value = String(Math.round(draft[gain] * 100));
									}}
								/>%
							</div>
							<label
								><input
									class="un-switch un-glow un-slide"
									aria-label={name + " " + $_("blend.invert")}
									type="checkbox"
									checked={draft[flip]}
									on:change={(e) => apply({ ...draft, [flip]: e.currentTarget.checked })}
								/>{$_("blend.invert")}</label
							>
						</div>
					{/each}
				</div>
			{/each}
		</div>
		{#if inversions.some((k) => draft[k])}<button class="un-button clear" on:click={clearInversions}>{$_("blend.reset")}</button>{/if}
	{/if}
	{#if error}<div role="alert">{$_("blend.saveError")} · {error}</div>{/if}
</section>
{#if !driving.enabled}
	<section class="un-panel deck-section mix-panel">
		<header>
			<h2>{$_("blend.live")}</h2>
			<em class:live>{$_(live ? "blend.now" : "blend.wait")}</em>
		</header>
		<p>{$_("blend.info")}</p>
		<div class="monitor">
			<span></span><span>{$_("blend.yaw")}</span><span>{$_("blend.pitch")}</span>
			{#each rows as row}
				<strong>{$_("blend." + row)}</strong>
				{#each [0, 1] as i}
					{@const angle = (row === "head" && live?.missing_head) || (row === "eye" && live?.missing_eyes) ? null : live?.[row][i]}
					<div class="reading" class:sum={row === "mixed"}>
						<div class="track">
							{#if angle != null}<i style:left={50 + Math.max(-50, Math.min(50, angle)) + "%"}></i>{/if}
						</div>
						<output>{angle == null ? "—" : signed(angle)}</output>
					</div>
				{/each}
			{/each}
		</div>
	</section>
{/if}

<style>
	.modes {
		display: grid;
		grid-template-columns: 1fr 1fr;
		margin-bottom: 4px;
	}
	.modes button {
		display: flex;
		align-items: center;
		justify-content: center;
		gap: 8px;
		padding: 8px 4px;
		font-weight: 600;
	}
	.mix-panel {
		padding: 16px;
		gap: 12px;
		font-size: 14px;
	}
	header,
	.choices,
	.gain,
	label,
	.reading {
		display: flex;
		align-items: center;
		gap: 10px;
	}
	p {
		margin: -6px 0 0;
		line-height: 1.5;
	}
	p,
	.choices span,
	.monitor span {
		color: var(--ink-soft);
		font-size: 13px;
	}
	em {
		margin-left: auto;
		font-style: normal;
		font-size: 12px;
		color: var(--warn);
	}
	.live,
	.choices .custom,
	.sum output {
		color: var(--accent-strong);
	}
	.choices {
		gap: 6px;
	}
	.choices button,
	.choices span {
		flex: 1;
		text-align: center;
		padding: 8px 4px;
	}
	button:hover {
		border-color: var(--accent);
	}
	.choices button[aria-pressed="true"] {
		border-color: var(--accent);
		color: var(--accent-strong);
		background: color-mix(in srgb, var(--accent) 14%, var(--panel));
	}
	.controls {
		display: grid;
		grid-template-columns: 1fr;
		gap: 10px;
	}
	.group {
		padding: 12px;
		display: grid;
		grid-template-columns: 46px 1fr;
		gap: 8px;
		background: var(--panel);
		border-radius: 8px;
		border: 1px solid var(--line);
	}
	.group strong {
		grid-row: span 2;
		align-self: center;
	}
	.gain span {
		width: 38px;
	}
	.number {
		display: flex;
		align-items: center;
		gap: 3px;
		color: var(--ink-soft);
	}
	input[type="number"] {
		--un-button-height: 26px;
		width: 60px;
		color: var(--ink);
		background: var(--panel-elevated);
		border: 1px solid var(--line-strong);
		border-radius: 5px;
		padding: 4px;
		text-align: right;
		font: 14px var(--mono);
	}
	.gain label {
		min-width: 65px;
	}
	.clear {
		padding: 4px 10px;
	}
	input[type="range"] {
		flex: 1;
		min-width: 60px;
		width: 0;
	}
	label {
		gap: 5px;
		cursor: pointer;
	}
	output {
		font: 14px var(--mono);
		min-width: 50px;
		text-align: right;
	}
	.monitor {
		display: grid;
		grid-template-columns: 65px 1fr 1fr;
		align-items: center;
		gap: 13px 18px;
		padding: 4px;
	}
	.track {
		flex: 1;
		position: relative;
		background: var(--line);
		height: 6px;
		border-radius: 3px;
	}
	.track:before,
	.track i {
		position: absolute;
		left: 50%;
		top: 50%;
		transform: translate(-50%, -50%);
		width: 1px;
		height: 16px;
		background: var(--ink-soft);
		content: "";
	}
	.track i {
		border-radius: 50%;
		width: 12px;
		height: 12px;
		background: var(--ink);
	}
	.sum i {
		background: var(--accent);
	}
	.reading output {
		min-width: 70px;
	}
	.clear {
		justify-self: end;
	}
	[role="alert"] {
		color: var(--danger);
	}
</style>
