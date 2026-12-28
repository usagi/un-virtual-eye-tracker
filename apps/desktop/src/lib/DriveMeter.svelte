<script lang="ts">
	import { _ } from "svelte-i18n";
	import type { RuntimeSnapshot } from "./runtime";
	export let snapshot: RuntimeSnapshot;
	export let preview = false;
	$: input = snapshot.inputConnected && !snapshot.paused && snapshot.blendReading?.input_valid ? snapshot.blendReading : null;
	$: live = snapshot.active ? input : null;
	$: x = live ? snapshot.lookYawNorm : 0;
	$: y = live ? snapshot.lookPitchNorm : 0;
	const signed = (v: number) => (v > 0 ? "+" : "") + v.toFixed(1);
</script>

<section data-un-surface="shadow" class="un-panel deck-section scope">
	<header>
		<h2>{$_("drive.monitor")}</h2>
		<span class:on={!!live}>{live ? $_("drive." + live.phase) : $_("blend.wait")}</span>
	</header>
	<svg viewBox="0 0 360 124" role="img" aria-label={$_("drive.output")}>
		<defs
			><linearGradient id="sky" x2="0" y2="1"><stop stop-color="#08172e" /><stop offset="1" stop-color="#1b5167" /></linearGradient
			></defs
		>
		<rect width="360" height="124" fill="url(#sky)" />
		<path d="M0 52L38 44L51 45L85 38L130 53L167 58L221 45L237 47L268 35L315 48L339 43L360 49V75H0Z" fill="#1b3d51" />
		<path d="M0 51L58 57L75 52L121 57L163 59L235 56L279 47L326 54L360 52V70H0Z" fill="#112f42" />
		<rect y="62" width="360" height="62" fill="#0b2634" />
		<g transform={"translate(" + -x * 147 + " " + y * 42 + ")"}>
			<path d="M170 62H190L372 169H-12Z" fill="#243c50" />
			<path d="M170 62L-12 169M190 62L372 169" stroke="#9cbece" stroke-width="1.2" />
			<path d="M180 65V68 M180 73V80 M180 90V106 M180 122V158" stroke="#dbe6ef" stroke-width="3" />
		</g>
		<g stroke="#b1cbd8" opacity=".85">
			{#each Array(21) as _, i}
				<path d={"M" + (20 + i * 16) + " 5v" + (i % 5 === 0 ? 10 : 4)} />
			{/each}
		</g>
		<path d="M174 18L180 25L186 18Z" fill="#62ead4" />
		<path d="M161 62H174M186 62H199M180 50V56M180 68V74" stroke="#62ead4" stroke-width="2" />
		{#if live}<circle cx={180 + x * 160} cy="10" r="4" fill="#62ead4" />{/if}
	</svg>
	<div class="values">
		<span></span><span>{$_("blend.yaw")}</span><span>{$_("blend.pitch")}</span>
		{#each ["head", "eye", "output"] as k, i}
			<strong>{$_(i === 2 ? "drive.output" : "blend." + k)}</strong>
			{#each [0, 1] as j}
				<output class:result={i === 2}
					>{!input || (i === 0 && input.missing_head) || (i === 1 && input.missing_eyes) || (i === 2 && !live)
						? "—"
						: i === 2
							? signed((j ? y : x) * 100) + "%"
							: signed((i === 0 ? input.head : input.eye)[j]) + "°"}</output
				>
			{/each}
		{/each}
	</div>
	{#if !preview}<p>
			{$_(
				snapshot.paused
					? "guide.pause"
					: live
						? "drive.hint"
						: !snapshot.inputConnected
							? "drive.idle"
							: input?.missing_head
								? "guide.no_head"
								: "guide.no_pose"
			)}
		</p>{/if}
</section>

<style>
	.scope {
		min-width: 0;
		padding: 14px;
		gap: 11px;
	}
	header {
		display: flex;
		align-items: center;
		justify-content: space-between;
	}
	header span {
		color: var(--warn);
		font-size: 13px;
	}
	.on,
	.result {
		color: var(--accent-strong);
	}
	svg {
		width: 100%;
		border-radius: 9px;
		display: block;
	}
	.values {
		display: grid;
		align-items: center;
		grid-template-columns: 1.2fr 1fr 1fr;
		gap: 8px;
		font-size: 14px;
	}
	.values span,
	p {
		font-size: 13px;
		color: var(--ink-soft);
		margin: 0;
	}
	output,
	.values span {
		text-align: right;
	}
	output {
		font-family: var(--mono);
	}
</style>
