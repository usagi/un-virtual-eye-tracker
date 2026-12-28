<script lang="ts">
	import { version as packageVersion } from "../../package.json";
	import { _ } from "svelte-i18n";
	import { CarFront, Crosshair, ArrowRight, Maximize2 } from "@lucide/svelte";
	import { guideAction, drivingDefaults, setBlend, type RuntimeSnapshot, type GuideAction } from "./runtime";
	import DriveMeter from "./DriveMeter.svelte";
	import monitor from "./driving-monitor.png";
	export let snapshot: RuntimeSnapshot;
	export let openInput: () => void;
	const key = "unvet.driving.intro";
	let seen = false;
	try {
		seen = localStorage.getItem(key) === "1";
	} catch {}
	let expanded = false,
		busy = false,
		error = "";
	let zoom: HTMLDialogElement;
	$: enabled = !!snapshot.blend.driving?.enabled;
	$: g = snapshot.guide;
	$: live = snapshot.inputConnected && snapshot.active && !snapshot.paused && !snapshot.blendReading?.missing_head;
	$: guidance = snapshot.paused
		? "guide.pause"
		: !snapshot.inputConnected
			? "guide.no_packets"
			: snapshot.blendReading?.missing_head
				? "guide.no_head"
				: !snapshot.active
					? "guide.no_pose"
					: snapshot.blendReading?.missing_eyes
						? "guide.head_only"
						: "";
	// A legacy profile can highlight the invitation, never move a live meter.
	$: suggested = snapshot.offerDriving && !seen && !snapshot.blend.driving;
	$: if (g || enabled) expanded = false;
	const pair = (a: number[]) => a.map((n) => n.toFixed(1) + "°").join(" / ");
	function dismiss() {
		seen = true;
		expanded = false;
		try {
			localStorage.setItem(key, "1");
		} catch {}
	}
	async function run(action: GuideAction | "standard" | "drive") {
		if (busy) return;
		busy = true;
		error = "";
		try {
			if (action === "drive" || action === "standard") {
				await setBlend({
					...snapshot.blend,
					driving: { ...(snapshot.blend.driving ?? drivingDefaults), enabled: action === "drive" },
				});
				await guideAction("cancel");
			} else await guideAction(action);
			if (action === "trial" || action === "drive") dismiss();
		} catch (e) {
			error = String(e);
		} finally {
			busy = false;
		}
	}
</script>

{#if g}
	<section data-un-surface="moon" class="un-panel deck-section guide" class:preview={g.stage === "trial" || g.stage === "review"}>
		<div>
			<small>ETS2 &nbsp; / &nbsp; ATS</small>
			<h2 aria-live="polite">{$_("guide." + g.stage)}</h2>
			{#if g.stage === "trial" || g.stage === "review"}
				<p>{$_(g.stage === "trial" ? "guide.test" : "guide.check")}</p>
				{#if g.stage === "review"}
					<p>{$_("guide.angle")}</p>
					<div class="compare">
						<div>{$_("guide.current")}<strong>{pair(g.before)}</strong></div>
						<ArrowRight size={17} />
						<div>{$_("guide.candidate")}<strong>{pair(g.after)}</strong></div>
					</div>
					<p>{$_("guide.eye")}　{pair(g.eye)}</p>
					{#if Math.abs(g.before[0] - g.after[0]) >= 5}<p class="warn">{$_("guide.change")}</p>{/if}
					<p>{$_("guide.keep")}</p>
				{:else}
					<p>{$_("guide.switch")}</p>
				{/if}
				{#if guidance}<p class:warn={!live}>{$_(guidance)}</p>{/if}
				{#if snapshot.outputEnabled}<p class="warn">{$_("guide.stop")}</p>{/if}
				<div class="row">
					{#if g.stage === "trial"}
						<button class="un-button un-primary un-gradient un-lift" disabled={busy} on:click={() => run("drive")}
							>{$_(snapshot.persistSessionSettings ? "guide.save" : "guide.session")}</button
						>
					{:else}
						<button class="un-button un-primary un-gradient un-lift" disabled={busy || !live} on:click={() => run("accept")}
							>{$_("guide.accept")}</button
						>
						<button class="un-button" disabled={busy} on:click={() => run("measure")}>{$_("guide.retry")}</button>
					{/if}
					<button class="un-button" disabled={busy} on:click={() => run("cancel")}>{$_("guide.cancel")}</button>
					{#if !live}<button class="un-button" on:click={openInput}>{$_("guide.connect")}</button>{/if}
				</div>
			{:else if g.stage === "applied"}
				<p>{pair(g.before)} → {pair(g.after)}　{$_("guide.keep")}</p>
				<div class="row">
					<button class="un-button un-primary un-gradient un-lift" on:click={() => run("cancel")}>{$_("guide.done")}</button
					><button class="un-button" on:click={() => run("undo")}>{$_("guide.undo")}</button>
				</div>
			{:else}
				{#if g.stage === "timeout"}<p>{$_(!live && guidance ? guidance : "guide.wait")}</p>
				{:else if g.stage === "prepare" || g.stage === "measuring"}<p>
						{$_(g.stage === "prepare" ? "guide.posture" : "guide.steady")}
					</p>
					<progress></progress>{/if}
				<div class="row">
					{#if g.stage === "timeout"}<button class="un-button un-primary un-gradient un-lift" on:click={() => run("measure")}
							>{$_("guide.retry")}</button
						><button class="un-button" on:click={openInput}>{$_("guide.connect")}</button>{/if}
					<button class="un-button" on:click={() => run("cancel")}>{$_("guide.cancel")}</button>
				</div>
			{/if}
		</div>
		{#if g.stage === "trial" || g.stage === "review"}
			<DriveMeter
				preview={true}
				snapshot={{ ...snapshot, blendReading: g.reading, lookYawNorm: g.output[0], lookPitchNorm: g.output[1] }}
			/>
		{/if}
	</section>
{:else if !enabled && expanded}
	<div data-un-theme="lunar-eclipse" data-un-bridge="controls" class="entry">
		<section data-un-surface="moon" class="un-panel deck-section guide intro">
			<div>
				<small>{$_("guide.new")}　v{import.meta.env.VITE_UNVET_VERSION || packageVersion}　 /　 ETS2 &amp; ATS</small>
				<h2>{$_("guide.welcome")}</h2>
				<p>{$_("guide.intro")}</p>
				<div class="row">
					<button
						class="un-button un-primary un-gradient un-lift"
						disabled={busy || snapshot.paused}
						on:click={() => run("trial")}><CarFront size={18} />{$_("guide.try")}<ArrowRight size={16} /></button
					>
					<button class="un-button" on:click={dismiss}>{$_("guide.later")}</button>
				</div>
				{#if snapshot.paused}<p>{$_("guide.pause")}</p>{/if}
			</div>
			<button class="picture" aria-label={$_("guide.zoom")} on:click={() => zoom.showModal()}
				><img src={monitor} alt={$_("drive.monitor")} /><Maximize2 size={16} /></button
			>
			<dialog bind:this={zoom}>
				<img src={monitor} alt={$_("drive.monitor")} /><button class="un-button" on:click={() => zoom.close()}
					>{$_("guide.close")}</button
				>
			</dialog>
		</section>
	</div>
{:else}
	{#if snapshot.inputSource === "unmf_z" && guidance}
		<div class="row input-note" class:warn={!live}>
			<span>{$_(guidance)}</span>
			{#if !live && !snapshot.paused}<button class="un-button" on:click={openInput}>{$_("guide.connect")}</button>{/if}
		</div>
	{/if}
	<div data-un-surface="moon" class="row compact">
		{#if enabled}
			<small><CarFront size={17} /> {$_("drive.name")}</small>
			<button
				class="un-button un-primary un-gradient un-lift"
				disabled={snapshot.paused || busy || (snapshot.inputSource === "unmf_z" && !live)}
				on:click={() => run("measure")}><Crosshair size={16} />{$_("guide.ready")}</button
			>
			<button class="un-button" disabled={busy} on:click={() => run("standard")}>{$_("guide.standard")}</button>
		{:else}
			<button class="un-button" class:suggested on:click={() => (expanded = true)}
				><CarFront size={17} />{$_("drive.name")}　{$_("guide.show")}</button
			>
		{/if}
	</div>
{/if}
{#if error}<p role="alert">{error}</p>{/if}

<style>
	.input-note {
		font-size: 13px;
		color: var(--ink-soft);
	}
	.input-note span {
		flex: 1 1 230px;
	}
	.guide {
		display: grid;
		align-items: center;
		gap: 18px;
		background: linear-gradient(115deg, color-mix(in srgb, var(--accent) 10%, var(--panel)), var(--panel) 80%);
		border-color: var(--line-strong);
		padding: 20px;
		container-type: inline-size;
	}
	.suggested {
		text-decoration: underline;
		text-underline-offset: 3px;
	}
	.entry {
		padding: 9px;
		border: 1px solid var(--un-boundary);
		border-radius: 14px;
		background: var(--un-surface);
	}
	.entry .intro {
		background: var(--un-surface);
		padding: 16px;
	}
	.intro small::before {
		content: "";
		width: 21px;
		height: 21px;
		border-radius: 50%;
		background: radial-gradient(circle at 68% 35%, var(--un-text) 0 52%, transparent 54%), var(--un-gold);
		box-shadow: 0 0 0 1px var(--un-text);
	}
	.intro {
		grid-template-columns: 1fr min(32%, 246px);
	}
	.preview {
		grid-template-columns: 1fr min(43%, 360px);
	}
	small,
	.row,
	button,
	.compare {
		display: flex;
		align-items: center;
		gap: 9px;
		flex-wrap: wrap;
	}
	small {
		color: var(--accent-strong);
		font: 600 13px var(--mono);
		letter-spacing: 0.04em;
	}
	.guide h2 {
		font-size: clamp(18px, 3cqw, 24px);
		margin: 9px 0;
	}
	p {
		font-size: 14px;
		line-height: 1.7;
		color: var(--ink-soft);
		margin: 7px 0;
	}
	.row {
		margin-top: 14px;
	}
	.compact {
		margin: 0;
	}
	button {
		font-size: 14px;
		padding: 9px 12px;
		justify-content: center;
	}
	.preview .row button {
		padding-inline: 9px;
	}
	.picture {
		color: var(--ink);
		padding: 0;
		overflow: hidden;
		position: relative;
	}
	.picture :global(svg) {
		position: absolute;
		right: 5px;
		bottom: 5px;
		background: var(--panel);
		padding: 4px;
		box-sizing: content-box;
		border-radius: 4px;
	}
	img {
		display: block;
		width: 100%;
	}
	dialog {
		width: min(86vw, 620px);
		background: var(--panel);
		border: 1px solid var(--line);
		border-radius: 14px;
	}
	dialog::backdrop {
		background: #020812aa;
	}
	dialog button {
		margin: 12px auto 0;
	}
	.compare {
		font-size: 13px;
		gap: 12px;
	}
	strong {
		display: block;
		font: 600 15px var(--mono);
		margin-bottom: 5px;
		color: var(--accent-strong);
	}
	.warn {
		color: var(--warn);
	}
	progress {
		accent-color: var(--accent);
		width: 100%;
	}
	@media (max-width: 1120px) {
		.preview,
		.intro {
			grid-template-columns: 1fr;
		}
		.picture {
			max-width: 220px;
		}
	}
</style>
