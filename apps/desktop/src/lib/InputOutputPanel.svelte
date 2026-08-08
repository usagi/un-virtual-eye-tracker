<script lang="ts">
	import { _ } from "svelte-i18n";
	import type {
		ClutchHotkeyMode,
		InputSource,
		OutputBackendKind,
		RuntimeSnapshot,
		UnmfZTopicMode,
		VmcOscPassthroughMode,
	} from "./runtime";

	type Option<T> = {
		value: T;
		label: string;
	};

	type I18nOption<T> = {
		value: T;
		labelKey: string;
	};

	export let snapshot: RuntimeSnapshot;
	export let inputSources: Array<Option<InputSource>>;
	export let outputBackends: Array<Option<OutputBackendKind>>;
	export let unmfZTopicModes: Array<Option<UnmfZTopicMode>>;
	export let vmcOscPassthroughModes: Array<Option<VmcOscPassthroughMode>>;
	export let clutchHotkeyModes: Array<I18nOption<ClutchHotkeyMode>>;
	export let vmcOscPortMin: number;
	export let vmcOscPortMax: number;
	export let clutchHotkeyDraft: string;
	export let clutchHotkeyDirty: boolean;
	export let unmfZKeyDraft: string;
	export let unmfZKeyDirty: boolean;
	export let unmfZTopicModeDraft: UnmfZTopicMode;
	export let unmfZConnectDraft: string;
	export let unmfZConnectDirty: boolean;
	export let vmcOscPortDraft: number;
	export let vmcOscPortDirty: boolean;
	export let vmcOscPassthroughEnabledDraft: boolean;
	export let vmcOscPassthroughModeDraft: VmcOscPassthroughMode;
	export let vmcOscPassthroughTargetsDraft: string;
	export let vmcOscPassthroughTargetsDirty: boolean;
	export let onInputSourceChange: (event: Event) => void;
	export let onOutputBackendChange: (event: Event) => void;
	export let onUnmfZKeyInput: (event: Event) => void;
	export let onApplyUnmfZKey: () => void;
	export let onUnmfZTopicModeChange: (event: Event) => void;
	export let onUnmfZConnectionModeChange: (mode: "auto" | "address") => void;
	export let onUnmfZConnectInput: (event: Event) => void;
	export let onApplyUnmfZConnect: () => void;
	export let onVmcOscPortInput: (event: Event) => void;
	export let onApplyVmcOscPort: () => void;
	export let onVmcOscPassthroughEnabledToggle: (event: Event) => void;
	export let onVmcOscPassthroughModeChange: (event: Event) => void;
	export let onVmcOscPassthroughTargetsInput: (event: Event) => void;
	export let onApplyVmcOscPassthroughTargets: () => void;
	export let onClutchHotkeyInput: (event: Event) => void;
	export let onApplyClutchHotkey: () => void;
	export let onClutchHotkeyModeChange: (event: Event) => void;

	let observedUnmfZConnect = snapshot.unmfZConnect;
	let unmfZDirectModeSelected = Boolean(snapshot.unmfZConnect);

	$: if (snapshot.unmfZConnect !== observedUnmfZConnect) {
		observedUnmfZConnect = snapshot.unmfZConnect;
		unmfZDirectModeSelected = Boolean(snapshot.unmfZConnect);
	}

	function selectUnmfZConnectionMode(mode: "auto" | "address") {
		unmfZDirectModeSelected = mode === "address";
		onUnmfZConnectionModeChange(mode);
	}
</script>

<section id="section-runtime" class="deck-section runtime-panel">
	<h2>{$_("runtime.title")}</h2>

	<div class="field-grid">
		<div class="control">
			<label for="input-source">{$_("runtime.input_source")}</label>
			<select id="input-source" value={snapshot.inputSource} on:change={onInputSourceChange}>
				{#each inputSources as option}
					<option value={option.value}>{option.label}</option>
				{/each}
			</select>
		</div>

		<div class="control">
			<label for="output-backend">{$_("runtime.output_backend")}</label>
			<select id="output-backend" value={snapshot.outputBackend} on:change={onOutputBackendChange}>
				{#each outputBackends as option}
					<option value={option.value}>{option.label}</option>
				{/each}
			</select>
		</div>
	</div>

	<div
		class={`runtime-source-settings ${
			snapshot.inputSource === "unmf_z" || snapshot.inputSource === "vmc_osc" ? "runtime-source-settings--stable" : ""
		}`}
	>
		{#if snapshot.inputSource === "unmf_z"}
			<div class="control compact unmf-z-connection">
				<span class="field-label">{$_("runtime.unmf_z_connection")}</span>
				<div class="segmented-control unmf-z-connection-mode" aria-label={$_("runtime.unmf_z_connection")}>
					<button
						type="button"
						class:active={!unmfZDirectModeSelected}
						aria-pressed={!unmfZDirectModeSelected}
						on:click={() => selectUnmfZConnectionMode("auto")}>{$_("runtime.unmf_z_auto")}</button
					>
					<button
						type="button"
						class:active={unmfZDirectModeSelected}
						aria-pressed={unmfZDirectModeSelected}
						on:click={() => selectUnmfZConnectionMode("address")}>{$_("runtime.unmf_z_address")}</button
					>
				</div>
				<p class="hint">
					{$_(unmfZDirectModeSelected ? "runtime.unmf_z_address_hint" : "runtime.unmf_z_auto_hint")}
				</p>
			</div>

			{#if unmfZDirectModeSelected}
				<div class="control compact">
					<label for="unmf-z-connect-input">{$_("runtime.unmf_z_connect")}</label>
					<div class="row-inline">
						<input
							id="unmf-z-connect-input"
							type="text"
							placeholder="192.168.1.20:39542"
							value={unmfZConnectDraft}
							on:input={onUnmfZConnectInput}
						/>
						<button type="button" class="action" disabled={!unmfZConnectDirty} on:click={onApplyUnmfZConnect}> Apply </button>
					</div>
				</div>
			{/if}

			<details class="unmf-z-advanced">
				<summary>{$_("runtime.advanced_settings")}</summary>
				<div class="control compact">
					<label for="unmf-z-key-input">{$_("runtime.unmf_z_key")}</label>
					<div class="row-inline">
						<input
							id="unmf-z-key-input"
							type="text"
							placeholder="un-motion/frame"
							value={unmfZKeyDraft}
							on:input={onUnmfZKeyInput}
						/>
						<button type="button" class="action" disabled={!unmfZKeyDirty} on:click={onApplyUnmfZKey}> Apply </button>
					</div>
					<p class="hint">
						Subscribe key: {snapshot.unmfZKey}/v1{snapshot.unmfZTopicMode === "frame" ? "" : "/**"}
					</p>
				</div>

				<div class="control compact">
					<label for="unmf-z-topic-mode">{$_("runtime.unmf_z_topic_mode")}</label>
					<select id="unmf-z-topic-mode" value={unmfZTopicModeDraft} on:change={onUnmfZTopicModeChange}>
						{#each unmfZTopicModes as option}
							<option value={option.value}>{option.label}</option>
						{/each}
					</select>
				</div>
			</details>
		{/if}

		{#if snapshot.inputSource === "vmc_osc"}
			<div class="control compact">
				<label for="vmc-osc-port-input">{$_("runtime.vmc_osc_udp_port")}</label>
				<div class="row-inline">
					<input
						id="vmc-osc-port-input"
						type="number"
						min={vmcOscPortMin}
						max={vmcOscPortMax}
						step="1"
						value={vmcOscPortDraft}
						on:input={onVmcOscPortInput}
					/>
					<button type="button" class="action" disabled={!vmcOscPortDirty} on:click={onApplyVmcOscPort}> Apply </button>
				</div>
				<p class="hint">Current runtime port: {snapshot.vmcOscPort}</p>
			</div>

			<div class="control compact">
				<label class="switch">
					<input type="checkbox" checked={vmcOscPassthroughEnabledDraft} on:change={onVmcOscPassthroughEnabledToggle} />
					<span>{$_("runtime.vmc_osc_passthrough")}</span>
				</label>
				<p class="hint">受信したVMC/OSC UDP datagramを複数ターゲットへそのまま転送</p>
			</div>

			<div class="control compact">
				<label for="vmc-osc-passthrough-mode">
					{$_("runtime.vmc_osc_passthrough_mode")}
				</label>
				<select id="vmc-osc-passthrough-mode" value={vmcOscPassthroughModeDraft} on:change={onVmcOscPassthroughModeChange}>
					{#each vmcOscPassthroughModes as option}
						<option value={option.value}>{option.label}</option>
					{/each}
				</select>
			</div>

			<div class="control compact">
				<label for="vmc-osc-passthrough-targets">
					{$_("runtime.vmc_osc_passthrough_targets")}
				</label>
				<textarea
					id="vmc-osc-passthrough-targets"
					rows="3"
					placeholder="127.0.0.1:39539&#10;127.0.0.1:39541"
					value={vmcOscPassthroughTargetsDraft}
					on:input={onVmcOscPassthroughTargetsInput}
				></textarea>
				<div class="row-inline">
					<p class="hint">Current targets: {snapshot.vmcOscPassthroughTargets.length}</p>
					<button
						type="button"
						class="action"
						disabled={!vmcOscPassthroughTargetsDirty}
						on:click={onApplyVmcOscPassthroughTargets}
					>
						Apply
					</button>
				</div>
			</div>
		{/if}
	</div>

	<div class="field-grid clutch-settings">
		<div class="control compact">
			<label for="clutch-hotkey-input">{$_("runtime.clutch_shortcut")}</label>
			<div class="row-inline">
				<input
					id="clutch-hotkey-input"
					type="text"
					placeholder="Ctrl+Shift+F12"
					value={clutchHotkeyDraft}
					on:input={onClutchHotkeyInput}
				/>
				<button type="button" class="action" disabled={!clutchHotkeyDirty} on:click={onApplyClutchHotkey}> Apply </button>
			</div>
		</div>

		<div class="control compact">
			<label for="clutch-hotkey-mode">{$_("runtime.clutch_shortcut_mode")}</label>
			<select id="clutch-hotkey-mode" value={snapshot.outputClutchHotkeyMode} on:change={onClutchHotkeyModeChange}>
				{#each clutchHotkeyModes as option}
					<option value={option.value}>{$_(option.labelKey)}</option>
				{/each}
			</select>
		</div>
	</div>
</section>
