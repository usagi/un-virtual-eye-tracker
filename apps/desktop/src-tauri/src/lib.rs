use std::{
 collections::HashSet,
 path::PathBuf,
 str::FromStr,
 sync::{Arc, Mutex},
 thread,
 time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};

#[cfg(target_os = "windows")]
use std::process::{Child, Command, Stdio};

use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Manager, State};
use tauri_plugin_global_shortcut::{GlobalShortcutExt, Shortcut, ShortcutState};
use unvet_config::{
 AppConfig, ClutchHotkeyMode, InputConfig, InputSource, MappingBlendPreset, MappingConfig, MappingCurvePreset, OutputBackendKind,
 OutputSendFilterConfig, OutputSendFilterMode, UnmfZTopicMode, VmcOscPassthroughConfig, VmcOscPassthroughMode, CURRENT_CONFIG_VERSION,
};
use unvet_core::{
 calibration::NeutralPoseCalibration,
 filter::{OutputFrameSmoother, TrackingFrameStabilizer},
 mapping::{map_angle_to_normalized, mix_eye_and_head, resolve_head_eye_mix, AxisMappingSettings, HeadEyeBlendPreset, ResponseCurvePreset},
 model::{OutputFrame, TrackingFrame},
 ports::InputReceiver,
 AppResult,
};
use unvet_input_ifacialmocap::{IfacialMocapReceiver, ReceiverOptions};
use unvet_input_unmf_z::{ReceiverOptions as UnmfZReceiverOptions, UnmfZReceiver};
use unvet_input_vmc_osc::{
 PassthroughMode as VmcReceiverPassthroughMode, PassthroughOptions as VmcReceiverPassthroughOptions,
 ReceiverOptions as VmcOscReceiverOptions, VmcOscReceiver,
};
use unvet_output::{list_running_process_names, OutputBackendLayer, SendFilterStatus};

mod i18n;

rust_i18n::i18n!("locales", fallback = "ja-JP", backend = (*crate::i18n::UN_I18N_STORE).clone());

#[cfg(target_os = "windows")]
use winreg::{enums::HKEY_CURRENT_USER, RegKey};

const POLL_INTERVAL: Duration = Duration::from_millis(8);
const IDLE_TIMEOUT: Duration = Duration::from_millis(250);
const INPUT_LIVE_TIMEOUT: Duration = Duration::from_secs(1);
const RECONNECT_INTERVAL: Duration = Duration::from_secs(1);
const AXIS_OUTPUT_RANGE_MIN: f32 = 0.0;
const AXIS_OUTPUT_RANGE_MAX: f32 = 1.0;
const AXIS_INPUT_DEADZONE_MIN: f32 = 0.0;
const AXIS_INPUT_DEADZONE_MAX: f32 = 1.0;
const OUTPUT_EASING_ALPHA_MIN: f32 = 0.01;
const OUTPUT_EASING_ALPHA_MAX: f32 = 1.0;
const ETS2_RELATIVE_ANGULAR_VELOCITY_MIN: f32 = 1.0;
const ETS2_RELATIVE_ANGULAR_VELOCITY_MAX: f32 = 720.0;
const ETS2_RELATIVE_ACCUMULATION_RESET_TIMEOUT_MIN: f32 = 0.05;
const ETS2_RELATIVE_ACCUMULATION_RESET_TIMEOUT_MAX: f32 = 10.0;

#[cfg(target_os = "windows")]
const TRACKIR_DUMMY_PROCESS_NAME: &str = "TrackIR.exe";
#[cfg(target_os = "windows")]
const TRACKIR_INSTALLER_REG_VALUE: &str = "Path";

enum RuntimeInputReceiver {
 IfacialMocap(IfacialMocapReceiver),
 UnmfZ(UnmfZReceiver),
 VmcOsc(VmcOscReceiver),
}

impl RuntimeInputReceiver {
 fn from_input_config(config: &InputConfig, passthrough: &VmcOscPassthroughConfig, source: InputSource) -> Self {
  match source {
   InputSource::IfacialmocapUdp | InputSource::IfacialmocapTcp => {
    let mut options = ReceiverOptions::default();
    options.host = config.host.clone();
    options.udp_port = config.udp_port;
    options.tcp_port = config.tcp_port;
    options.use_tcp = matches!(source, InputSource::IfacialmocapTcp);
    Self::IfacialMocap(IfacialMocapReceiver::new(options))
   },
   InputSource::VmcOsc => {
    let mut options = VmcOscReceiverOptions::default();
    options.udp_port = config.vmc_osc_port;
    options.passthrough = to_vmc_receiver_passthrough_options(passthrough);
    Self::VmcOsc(VmcOscReceiver::new(options))
   },
   InputSource::UnmfZ => Self::UnmfZ(UnmfZReceiver::new(to_unmf_z_receiver_options(config))),
  }
 }

 fn connect(&mut self) -> AppResult<()> {
  match self {
   Self::IfacialMocap(receiver) => receiver.connect(),
   Self::UnmfZ(receiver) => receiver.connect(),
   Self::VmcOsc(receiver) => receiver.connect(),
  }
 }

 fn disconnect(&mut self) {
  match self {
   Self::IfacialMocap(receiver) => receiver.disconnect(),
   Self::UnmfZ(receiver) => receiver.disconnect(),
   Self::VmcOsc(receiver) => receiver.disconnect(),
  }
 }

 fn poll_frame(&mut self) -> Option<TrackingFrame> {
  match self {
   Self::IfacialMocap(receiver) => receiver.poll_frame(),
   Self::UnmfZ(receiver) => receiver.poll_frame(),
   Self::VmcOsc(receiver) => receiver.poll_frame(),
  }
 }

 fn is_active(&self) -> bool {
  match self {
   Self::IfacialMocap(receiver) => receiver.is_active(),
   Self::UnmfZ(receiver) => receiver.is_active(),
   Self::VmcOsc(receiver) => receiver.is_active(),
  }
 }

 fn idle_diagnostic_message(&self) -> Option<String> {
  match self {
   Self::IfacialMocap(receiver) => {
    let stats = receiver.stats();
    if stats.frames_parsed > 0 {
     return None;
    }

    if stats.frames_dropped > 0 {
     let parse_error = stats.last_error.clone().unwrap_or_else(|| "unknown parsing error".to_owned());
     return Some(format!("tracking packets could not be parsed: {parse_error}"));
    }

    let options = receiver.options();
    let loopback_hint = if options.host.eq_ignore_ascii_case("127.0.0.1") || options.host.eq_ignore_ascii_case("localhost") {
     "; current input.host is loopback, so set it to your iFacialMocap device IP"
    } else {
     ""
    };

    Some(format!(
     "no tracking packets received from {}:{} yet; verify iFacialMocap target IP/port and config input.host{}",
     options.host, options.udp_port, loopback_hint
    ))
   },
   Self::UnmfZ(receiver) => {
    let stats = receiver.stats();
    if stats.frames_emitted > 0 {
     return None;
    }

    if let Some(error) = stats.last_error.clone() {
     return Some(format!("UNMF/Z frames were received but ignored: {error}"));
    }

    let subscribe_key = stats
     .last_subscribe_key_expr
     .as_deref()
     .unwrap_or(receiver.options().base_key_expr.as_str());
    let connection = receiver
     .options()
     .connect_address
     .as_deref()
     .map(|address| format!("direct {address}"))
     .unwrap_or_else(|| "automatic discovery".to_owned());
    if stats.messages_received > 0 {
     return Some(format!(
      "UNMF/Z frames received on {subscribe_key}, waiting for a usable head pose to combine with partial tracking data"
     ));
    }

    Some(format!(
     "no UNMF/Z frames received yet on {subscribe_key} via {connection}; verify the connection, publisher key, and topic mode"
    ))
   },
   Self::VmcOsc(receiver) => {
    let stats = receiver.stats();
    if stats.frames_emitted > 0 {
     return None;
    }

    if stats.udp_packets_received == 0 {
     return Some(format!(
      "no VMC/OSC packets received yet on UDP port {}; verify sender target host/port",
      receiver.options().udp_port
     ));
    }

    if let Some(error) = stats.last_error.clone() {
     return Some(format!("VMC/OSC packets were received but ignored: {error}"));
    }

    Some(format!(
     "VMC/OSC packets were received on UDP port {} but no usable head pose was found; verify /VMC/Ext/Bone/Pos for Head",
     receiver.options().udp_port
    ))
   },
  }
 }
}

fn to_unmf_z_receiver_options(config: &InputConfig) -> UnmfZReceiverOptions {
 let mut options = UnmfZReceiverOptions::default();
 let key = config.input_unmf_z_key();
 options.base_key_expr = key;
 options.topic_mode = to_unmf_z_topic_mode(config.unmf_z_topic_mode);
 options.connect_address = config.input_unmf_z_connect();
 options
}

fn normalize_unmf_z_key(key: &str) -> String {
 let trimmed = key.trim().trim_end_matches('/');
 if trimmed.is_empty() {
  "un-motion/frame".to_owned()
 } else {
  trimmed.to_owned()
 }
}

fn normalize_unmf_z_connect(connect: Option<&str>) -> Result<Option<String>, String> {
 let Some(address) = connect.map(str::trim).filter(|value| !value.is_empty()) else {
  return Ok(None);
 };
 address
  .parse::<std::net::SocketAddr>()
  .map(|_| Some(address.to_owned()))
  .map_err(|_| "UNMF/Z connection must be an IP:port address".to_owned())
}

fn to_unmf_z_topic_mode(mode: UnmfZTopicMode) -> un_motion_frame_zenoh::TopicMode {
 match mode {
  UnmfZTopicMode::Frame => un_motion_frame_zenoh::TopicMode::Frame,
  UnmfZTopicMode::ByPrimarySource => un_motion_frame_zenoh::TopicMode::ByPrimarySource,
  UnmfZTopicMode::ByStreamId => un_motion_frame_zenoh::TopicMode::ByStreamId,
 }
}

fn to_vmc_receiver_passthrough_options(config: &VmcOscPassthroughConfig) -> VmcReceiverPassthroughOptions {
 VmcReceiverPassthroughOptions {
  enabled: config.enabled,
  targets: config.targets.clone(),
  mode: match config.mode {
   VmcOscPassthroughMode::RawUdpForward => VmcReceiverPassthroughMode::RawUdpForward,
  },
 }
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct RuntimeSnapshot {
 input_connected: bool,
 output_enabled: bool,
 output_clutch_engaged: bool,
 output_clutch_hotkey: String,
 output_clutch_hotkey_mode: ClutchHotkeyMode,
 persist_session_settings: bool,
 paused: bool,
 input_source: InputSource,
 vmc_osc_port: u16,
 unmf_z_key: String,
 unmf_z_topic_mode: UnmfZTopicMode,
 unmf_z_connect: Option<String>,
 vmc_osc_passthrough_enabled: bool,
 vmc_osc_passthrough_mode: VmcOscPassthroughMode,
 vmc_osc_passthrough_targets: Vec<String>,
 output_backend: OutputBackendKind,
 output_send_filter_mode: OutputSendFilterMode,
 output_send_filter_process_names: Vec<String>,
 output_send_filter_allowed: bool,
 output_send_filter_active_process: Option<String>,
 yaw_pos_output_multiplier: f32,
 yaw_neg_output_multiplier: f32,
 pitch_pos_output_multiplier: f32,
 pitch_neg_output_multiplier: f32,
 yaw_pos_input_deadzone: f32,
 yaw_neg_input_deadzone: f32,
 pitch_pos_input_deadzone: f32,
 pitch_neg_input_deadzone: f32,
 yaw_pos_input_range_end: f32,
 yaw_neg_input_range_end: f32,
 pitch_pos_input_range_end: f32,
 pitch_neg_input_range_end: f32,
 yaw_pos_output_range_start: f32,
 yaw_neg_output_range_start: f32,
 pitch_pos_output_range_start: f32,
 pitch_neg_output_range_start: f32,
 ets2_relative_angular_velocity_deg_per_sec: f32,
 ets2_relative_accumulation_reset_enabled: bool,
 ets2_relative_accumulation_reset_timeout_secs: f32,
 ets2_relative_auto_return_angular_velocity_deg_per_sec: f32,
 invert_output_yaw: bool,
 invert_output_pitch: bool,
 spike_rejection_enabled: bool,
 output_easing_enabled: bool,
 output_easing_alpha: f32,
 look_yaw_norm: f32,
 look_pitch_norm: f32,
 look_yaw_norm_raw: f32,
 look_pitch_norm_raw: f32,
 confidence: f32,
 active: bool,
 last_error: Option<String>,
 updated_at_ms: u64,
 config_upgrade_pending: bool,
}

#[derive(Debug, Clone, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
struct AppSettings {
 theme_mode: String,
 locale: String,
}

impl RuntimeSnapshot {
 fn from_config(config: &AppConfig, config_upgrade_pending: bool) -> Self {
  Self {
   input_connected: false,
   output_enabled: config.output.enabled,
   output_clutch_engaged: true,
   output_clutch_hotkey: config.runtime.hotkey_toggle.clone(),
   output_clutch_hotkey_mode: config.runtime.clutch_hotkey_mode,
   persist_session_settings: true,
   paused: false,
   input_source: config.input.source,
   vmc_osc_port: config.input.vmc_osc_port,
   unmf_z_key: config.input.input_unmf_z_key(),
   unmf_z_topic_mode: config.input.unmf_z_topic_mode,
   unmf_z_connect: config.input.input_unmf_z_connect(),
   vmc_osc_passthrough_enabled: config.vmc_osc_passthrough.enabled,
   vmc_osc_passthrough_mode: config.vmc_osc_passthrough.mode,
   vmc_osc_passthrough_targets: config.vmc_osc_passthrough.targets.clone(),
   output_backend: config.output.backend,
   output_send_filter_mode: config.output.send_filter.mode,
   output_send_filter_process_names: config.output.send_filter.process_names.clone(),
   output_send_filter_allowed: matches!(config.output.send_filter.mode, OutputSendFilterMode::Unrestricted),
   output_send_filter_active_process: None,
   yaw_pos_output_multiplier: config
    .mapping
    .yaw_pos_output_multiplier
    .clamp(AXIS_OUTPUT_RANGE_MIN, AXIS_OUTPUT_RANGE_MAX),
   yaw_neg_output_multiplier: config
    .mapping
    .yaw_neg_output_multiplier
    .clamp(AXIS_OUTPUT_RANGE_MIN, AXIS_OUTPUT_RANGE_MAX),
   pitch_pos_output_multiplier: config
    .mapping
    .pitch_pos_output_multiplier
    .clamp(AXIS_OUTPUT_RANGE_MIN, AXIS_OUTPUT_RANGE_MAX),
   pitch_neg_output_multiplier: config
    .mapping
    .pitch_neg_output_multiplier
    .clamp(AXIS_OUTPUT_RANGE_MIN, AXIS_OUTPUT_RANGE_MAX),
   yaw_pos_input_deadzone: config
    .mapping
    .yaw_pos_input_deadzone
    .clamp(AXIS_INPUT_DEADZONE_MIN, AXIS_INPUT_DEADZONE_MAX),
   yaw_neg_input_deadzone: config
    .mapping
    .yaw_neg_input_deadzone
    .clamp(AXIS_INPUT_DEADZONE_MIN, AXIS_INPUT_DEADZONE_MAX),
   pitch_pos_input_deadzone: config
    .mapping
    .pitch_pos_input_deadzone
    .clamp(AXIS_INPUT_DEADZONE_MIN, AXIS_INPUT_DEADZONE_MAX),
   pitch_neg_input_deadzone: config
    .mapping
    .pitch_neg_input_deadzone
    .clamp(AXIS_INPUT_DEADZONE_MIN, AXIS_INPUT_DEADZONE_MAX),
   yaw_pos_input_range_end: config
    .mapping
    .yaw_pos_input_range_end
    .clamp(AXIS_INPUT_DEADZONE_MIN, AXIS_INPUT_DEADZONE_MAX),
   yaw_neg_input_range_end: config
    .mapping
    .yaw_neg_input_range_end
    .clamp(AXIS_INPUT_DEADZONE_MIN, AXIS_INPUT_DEADZONE_MAX),
   pitch_pos_input_range_end: config
    .mapping
    .pitch_pos_input_range_end
    .clamp(AXIS_INPUT_DEADZONE_MIN, AXIS_INPUT_DEADZONE_MAX),
   pitch_neg_input_range_end: config
    .mapping
    .pitch_neg_input_range_end
    .clamp(AXIS_INPUT_DEADZONE_MIN, AXIS_INPUT_DEADZONE_MAX),
   yaw_pos_output_range_start: config
    .mapping
    .yaw_pos_output_range_start
    .clamp(AXIS_OUTPUT_RANGE_MIN, AXIS_OUTPUT_RANGE_MAX),
   yaw_neg_output_range_start: config
    .mapping
    .yaw_neg_output_range_start
    .clamp(AXIS_OUTPUT_RANGE_MIN, AXIS_OUTPUT_RANGE_MAX),
   pitch_pos_output_range_start: config
    .mapping
    .pitch_pos_output_range_start
    .clamp(AXIS_OUTPUT_RANGE_MIN, AXIS_OUTPUT_RANGE_MAX),
   pitch_neg_output_range_start: config
    .mapping
    .pitch_neg_output_range_start
    .clamp(AXIS_OUTPUT_RANGE_MIN, AXIS_OUTPUT_RANGE_MAX),
   ets2_relative_angular_velocity_deg_per_sec: config
    .mapping
    .ets2_relative_angular_velocity_deg_per_sec
    .clamp(ETS2_RELATIVE_ANGULAR_VELOCITY_MIN, ETS2_RELATIVE_ANGULAR_VELOCITY_MAX),
   ets2_relative_accumulation_reset_enabled: config.mapping.ets2_relative_accumulation_reset_enabled,
   ets2_relative_accumulation_reset_timeout_secs: config.mapping.ets2_relative_accumulation_reset_timeout_secs.clamp(
    ETS2_RELATIVE_ACCUMULATION_RESET_TIMEOUT_MIN,
    ETS2_RELATIVE_ACCUMULATION_RESET_TIMEOUT_MAX,
   ),
   ets2_relative_auto_return_angular_velocity_deg_per_sec: config
    .mapping
    .ets2_relative_auto_return_angular_velocity_deg_per_sec
    .clamp(ETS2_RELATIVE_ANGULAR_VELOCITY_MIN, ETS2_RELATIVE_ANGULAR_VELOCITY_MAX),
   spike_rejection_enabled: config.input_filter.spike_rejection_enabled,
   invert_output_yaw: config.mapping.invert_output_yaw,
   invert_output_pitch: config.mapping.invert_output_pitch,
   output_easing_enabled: config.mapping.output_easing_enabled,
   output_easing_alpha: config
    .mapping
    .smoothing_alpha
    .clamp(OUTPUT_EASING_ALPHA_MIN, OUTPUT_EASING_ALPHA_MAX),
   look_yaw_norm: 0.0,
   look_pitch_norm: 0.0,
   look_yaw_norm_raw: 0.0,
   look_pitch_norm_raw: 0.0,
   confidence: 0.0,
   active: false,
   last_error: None,
   updated_at_ms: now_millis(),
   config_upgrade_pending,
  }
 }
}

#[derive(Debug)]
struct RuntimeShared {
 config_path: PathBuf,
 desired_input_source: InputSource,
 desired_vmc_osc_port: u16,
 desired_unmf_z_key: String,
 desired_unmf_z_topic_mode: UnmfZTopicMode,
 desired_unmf_z_connect: Option<String>,
 desired_vmc_osc_passthrough_enabled: bool,
 desired_vmc_osc_passthrough_mode: VmcOscPassthroughMode,
 desired_vmc_osc_passthrough_targets: Vec<String>,
 desired_output_backend: OutputBackendKind,
 desired_output_send_filter: OutputSendFilterConfig,
 desired_output_enabled: bool,
 desired_output_clutch_engaged: bool,
 desired_yaw_pos_output_multiplier: f32,
 desired_yaw_neg_output_multiplier: f32,
 desired_pitch_pos_output_multiplier: f32,
 desired_pitch_neg_output_multiplier: f32,
 desired_yaw_pos_input_deadzone: f32,
 desired_yaw_neg_input_deadzone: f32,
 desired_pitch_pos_input_deadzone: f32,
 desired_pitch_neg_input_deadzone: f32,
 desired_yaw_pos_input_range_end: f32,
 desired_yaw_neg_input_range_end: f32,
 desired_pitch_pos_input_range_end: f32,
 desired_pitch_neg_input_range_end: f32,
 desired_yaw_pos_output_range_start: f32,
 desired_yaw_neg_output_range_start: f32,
 desired_pitch_pos_output_range_start: f32,
 desired_pitch_neg_output_range_start: f32,
 desired_ets2_relative_angular_velocity_deg_per_sec: f32,
 desired_ets2_relative_accumulation_reset_enabled: bool,
 desired_ets2_relative_accumulation_reset_timeout_secs: f32,
 desired_ets2_relative_auto_return_angular_velocity_deg_per_sec: f32,
 desired_invert_output_yaw: bool,
 desired_invert_output_pitch: bool,
 desired_spike_rejection_enabled: bool,
 desired_output_easing_enabled: bool,
 desired_output_easing_alpha: f32,
 desired_persist_session_settings: bool,
 desired_paused: bool,
 request_recalibration: bool,
 snapshot: RuntimeSnapshot,
}

#[derive(Clone)]
struct RuntimeState {
 shared: Arc<Mutex<RuntimeShared>>,
}

impl RuntimeState {
 fn new(config: &AppConfig, config_path: PathBuf, config_upgrade_pending: bool) -> Self {
  let snapshot = RuntimeSnapshot::from_config(config, config_upgrade_pending);
  Self {
   shared: Arc::new(Mutex::new(RuntimeShared {
    config_path,
    desired_input_source: snapshot.input_source,
    desired_vmc_osc_port: snapshot.vmc_osc_port,
    desired_unmf_z_key: snapshot.unmf_z_key.clone(),
    desired_unmf_z_topic_mode: snapshot.unmf_z_topic_mode,
    desired_unmf_z_connect: snapshot.unmf_z_connect.clone(),
    desired_vmc_osc_passthrough_enabled: snapshot.vmc_osc_passthrough_enabled,
    desired_vmc_osc_passthrough_mode: snapshot.vmc_osc_passthrough_mode,
    desired_vmc_osc_passthrough_targets: snapshot.vmc_osc_passthrough_targets.clone(),
    desired_output_backend: snapshot.output_backend,
    desired_output_send_filter: OutputSendFilterConfig {
     mode: snapshot.output_send_filter_mode,
     process_names: snapshot.output_send_filter_process_names.clone(),
    },
    desired_output_enabled: snapshot.output_enabled,
    desired_output_clutch_engaged: true,
    desired_yaw_pos_output_multiplier: snapshot.yaw_pos_output_multiplier,
    desired_yaw_neg_output_multiplier: snapshot.yaw_neg_output_multiplier,
    desired_pitch_pos_output_multiplier: snapshot.pitch_pos_output_multiplier,
    desired_pitch_neg_output_multiplier: snapshot.pitch_neg_output_multiplier,
    desired_yaw_pos_input_deadzone: snapshot.yaw_pos_input_deadzone,
    desired_yaw_neg_input_deadzone: snapshot.yaw_neg_input_deadzone,
    desired_pitch_pos_input_deadzone: snapshot.pitch_pos_input_deadzone,
    desired_pitch_neg_input_deadzone: snapshot.pitch_neg_input_deadzone,
    desired_yaw_pos_input_range_end: snapshot.yaw_pos_input_range_end,
    desired_yaw_neg_input_range_end: snapshot.yaw_neg_input_range_end,
    desired_pitch_pos_input_range_end: snapshot.pitch_pos_input_range_end,
    desired_pitch_neg_input_range_end: snapshot.pitch_neg_input_range_end,
    desired_yaw_pos_output_range_start: snapshot.yaw_pos_output_range_start,
    desired_yaw_neg_output_range_start: snapshot.yaw_neg_output_range_start,
    desired_pitch_pos_output_range_start: snapshot.pitch_pos_output_range_start,
    desired_pitch_neg_output_range_start: snapshot.pitch_neg_output_range_start,
    desired_ets2_relative_angular_velocity_deg_per_sec: snapshot.ets2_relative_angular_velocity_deg_per_sec,
    desired_ets2_relative_accumulation_reset_enabled: snapshot.ets2_relative_accumulation_reset_enabled,
    desired_ets2_relative_accumulation_reset_timeout_secs: snapshot.ets2_relative_accumulation_reset_timeout_secs,
    desired_ets2_relative_auto_return_angular_velocity_deg_per_sec: snapshot.ets2_relative_auto_return_angular_velocity_deg_per_sec,
    desired_invert_output_yaw: snapshot.invert_output_yaw,
    desired_invert_output_pitch: snapshot.invert_output_pitch,
    desired_spike_rejection_enabled: snapshot.spike_rejection_enabled,
    desired_output_easing_enabled: snapshot.output_easing_enabled,
    desired_output_easing_alpha: snapshot.output_easing_alpha,
    desired_persist_session_settings: snapshot.persist_session_settings,
    desired_paused: false,
    request_recalibration: false,
    snapshot,
   })),
  }
 }
}

#[derive(Debug, Clone)]
struct RuntimeDesired {
 input_source: InputSource,
 vmc_osc_port: u16,
 unmf_z_key: String,
 unmf_z_topic_mode: UnmfZTopicMode,
 unmf_z_connect: Option<String>,
 vmc_osc_passthrough_enabled: bool,
 vmc_osc_passthrough_mode: VmcOscPassthroughMode,
 vmc_osc_passthrough_targets: Vec<String>,
 output_backend: OutputBackendKind,
 output_send_filter: OutputSendFilterConfig,
 output_enabled: bool,
 output_clutch_engaged: bool,
 yaw_pos_output_multiplier: f32,
 yaw_neg_output_multiplier: f32,
 pitch_pos_output_multiplier: f32,
 pitch_neg_output_multiplier: f32,
 yaw_pos_input_deadzone: f32,
 yaw_neg_input_deadzone: f32,
 pitch_pos_input_deadzone: f32,
 pitch_neg_input_deadzone: f32,
 yaw_pos_input_range_end: f32,
 yaw_neg_input_range_end: f32,
 pitch_pos_input_range_end: f32,
 pitch_neg_input_range_end: f32,
 yaw_pos_output_range_start: f32,
 yaw_neg_output_range_start: f32,
 pitch_pos_output_range_start: f32,
 pitch_neg_output_range_start: f32,
 ets2_relative_angular_velocity_deg_per_sec: f32,
 ets2_relative_accumulation_reset_enabled: bool,
 ets2_relative_accumulation_reset_timeout_secs: f32,
 ets2_relative_auto_return_angular_velocity_deg_per_sec: f32,
 invert_output_yaw: bool,
 invert_output_pitch: bool,
 spike_rejection_enabled: bool,
 output_easing_enabled: bool,
 output_easing_alpha: f32,
 paused: bool,
 recalibration_requested: bool,
}

#[derive(Debug, Clone)]
struct OutputFilterSnapshot {
 mode: OutputSendFilterMode,
 process_names: Vec<String>,
 allowed: bool,
 active_process_name: Option<String>,
}

#[tauri::command]
fn get_runtime_snapshot(state: State<RuntimeState>) -> RuntimeSnapshot {
 let guard = state.shared.lock().expect("runtime state lock");
 guard.snapshot.clone()
}

#[tauri::command]
fn set_output_enabled(enabled: bool, state: State<RuntimeState>) {
 let mut guard = state.shared.lock().expect("runtime state lock");
 guard.desired_output_enabled = enabled;
 guard.snapshot.output_enabled = enabled;
 guard.snapshot.updated_at_ms = now_millis();
 drop(guard);
 persist_session_settings_if_enabled_or_set_error(state.inner());
}

#[tauri::command]
fn set_output_clutch(engaged: bool, state: State<RuntimeState>) {
 let mut guard = state.shared.lock().expect("runtime state lock");
 guard.desired_output_clutch_engaged = engaged;
 guard.snapshot.output_clutch_engaged = engaged;
 guard.snapshot.updated_at_ms = now_millis();
}

#[tauri::command]
fn set_output_clutch_hotkey(hotkey: String, app: AppHandle, state: State<RuntimeState>) -> Result<(), String> {
 let normalized = hotkey.trim();
 if normalized.is_empty() {
  return Err("hotkey must not be empty".to_owned());
 }
 register_clutch_global_shortcut(&app, normalized)?;

 let mut guard = state.shared.lock().expect("runtime state lock");
 guard.snapshot.output_clutch_hotkey = normalized.to_owned();
 guard.snapshot.updated_at_ms = now_millis();
 drop(guard);
 persist_runtime_preferences_or_set_error(state.inner());
 Ok(())
}

#[tauri::command]
fn set_output_clutch_hotkey_mode(mode: ClutchHotkeyMode, state: State<RuntimeState>) {
 let mut guard = state.shared.lock().expect("runtime state lock");
 guard.snapshot.output_clutch_hotkey_mode = mode;
 guard.snapshot.updated_at_ms = now_millis();
 drop(guard);
 persist_runtime_preferences_or_set_error(state.inner());
}

#[tauri::command]
fn set_persist_session_settings(enabled: bool, state: State<RuntimeState>) {
 let mut guard = state.shared.lock().expect("runtime state lock");
 guard.desired_persist_session_settings = enabled;
 guard.snapshot.persist_session_settings = enabled;
 guard.snapshot.updated_at_ms = now_millis();
 drop(guard);

 persist_runtime_preferences_or_set_error(state.inner());
 if enabled {
  persist_session_settings_if_enabled_or_set_error(state.inner());
 }
}

#[tauri::command]
fn set_output_axis_ranges(
 yaw_pos_input_start: f32,
 yaw_pos_input_end: f32,
 yaw_pos_output_start: f32,
 yaw_pos_output_end: f32,
 yaw_neg_input_start: f32,
 yaw_neg_input_end: f32,
 yaw_neg_output_start: f32,
 yaw_neg_output_end: f32,
 pitch_pos_input_start: f32,
 pitch_pos_input_end: f32,
 pitch_pos_output_start: f32,
 pitch_pos_output_end: f32,
 pitch_neg_input_start: f32,
 pitch_neg_input_end: f32,
 pitch_neg_output_start: f32,
 pitch_neg_output_end: f32,
 state: State<RuntimeState>,
) {
 let yaw_pos_input = sanitize_input_range(yaw_pos_input_start, yaw_pos_input_end);
 let yaw_neg_input = sanitize_input_range(yaw_neg_input_start, yaw_neg_input_end);
 let pitch_pos_input = sanitize_input_range(pitch_pos_input_start, pitch_pos_input_end);
 let pitch_neg_input = sanitize_input_range(pitch_neg_input_start, pitch_neg_input_end);
 let yaw_pos_output = sanitize_output_range(yaw_pos_output_start, yaw_pos_output_end);
 let yaw_neg_output = sanitize_output_range(yaw_neg_output_start, yaw_neg_output_end);
 let pitch_pos_output = sanitize_output_range(pitch_pos_output_start, pitch_pos_output_end);
 let pitch_neg_output = sanitize_output_range(pitch_neg_output_start, pitch_neg_output_end);

 let mut guard = state.shared.lock().expect("runtime state lock");
 guard.desired_yaw_pos_input_deadzone = yaw_pos_input.0;
 guard.desired_yaw_pos_input_range_end = yaw_pos_input.1;
 guard.desired_yaw_pos_output_range_start = yaw_pos_output.0;
 guard.desired_yaw_pos_output_multiplier = yaw_pos_output.1;
 guard.desired_yaw_neg_input_deadzone = yaw_neg_input.0;
 guard.desired_yaw_neg_input_range_end = yaw_neg_input.1;
 guard.desired_yaw_neg_output_range_start = yaw_neg_output.0;
 guard.desired_yaw_neg_output_multiplier = yaw_neg_output.1;
 guard.desired_pitch_pos_input_deadzone = pitch_pos_input.0;
 guard.desired_pitch_pos_input_range_end = pitch_pos_input.1;
 guard.desired_pitch_pos_output_range_start = pitch_pos_output.0;
 guard.desired_pitch_pos_output_multiplier = pitch_pos_output.1;
 guard.desired_pitch_neg_input_deadzone = pitch_neg_input.0;
 guard.desired_pitch_neg_input_range_end = pitch_neg_input.1;
 guard.desired_pitch_neg_output_range_start = pitch_neg_output.0;
 guard.desired_pitch_neg_output_multiplier = pitch_neg_output.1;

 guard.snapshot.yaw_pos_input_deadzone = yaw_pos_input.0;
 guard.snapshot.yaw_pos_input_range_end = yaw_pos_input.1;
 guard.snapshot.yaw_pos_output_range_start = yaw_pos_output.0;
 guard.snapshot.yaw_pos_output_multiplier = yaw_pos_output.1;
 guard.snapshot.yaw_neg_input_deadzone = yaw_neg_input.0;
 guard.snapshot.yaw_neg_input_range_end = yaw_neg_input.1;
 guard.snapshot.yaw_neg_output_range_start = yaw_neg_output.0;
 guard.snapshot.yaw_neg_output_multiplier = yaw_neg_output.1;
 guard.snapshot.pitch_pos_input_deadzone = pitch_pos_input.0;
 guard.snapshot.pitch_pos_input_range_end = pitch_pos_input.1;
 guard.snapshot.pitch_pos_output_range_start = pitch_pos_output.0;
 guard.snapshot.pitch_pos_output_multiplier = pitch_pos_output.1;
 guard.snapshot.pitch_neg_input_deadzone = pitch_neg_input.0;
 guard.snapshot.pitch_neg_input_range_end = pitch_neg_input.1;
 guard.snapshot.pitch_neg_output_range_start = pitch_neg_output.0;
 guard.snapshot.pitch_neg_output_multiplier = pitch_neg_output.1;
 guard.snapshot.updated_at_ms = now_millis();
 drop(guard);

 persist_session_settings_if_enabled_or_set_error(state.inner());
}

#[tauri::command]
fn set_ets2_relative_angular_velocity(angular_velocity_deg_per_sec: f32, state: State<RuntimeState>) {
 let clamped_velocity = angular_velocity_deg_per_sec.clamp(ETS2_RELATIVE_ANGULAR_VELOCITY_MIN, ETS2_RELATIVE_ANGULAR_VELOCITY_MAX);

 let mut guard = state.shared.lock().expect("runtime state lock");
 guard.desired_ets2_relative_angular_velocity_deg_per_sec = clamped_velocity;
 guard.snapshot.ets2_relative_angular_velocity_deg_per_sec = clamped_velocity;
 guard.snapshot.updated_at_ms = now_millis();
 drop(guard);

 persist_session_settings_if_enabled_or_set_error(state.inner());
}

#[tauri::command]
fn set_ets2_relative_auto_return_angular_velocity(angular_velocity_deg_per_sec: f32, state: State<RuntimeState>) {
 let clamped_velocity = angular_velocity_deg_per_sec.clamp(ETS2_RELATIVE_ANGULAR_VELOCITY_MIN, ETS2_RELATIVE_ANGULAR_VELOCITY_MAX);

 let mut guard = state.shared.lock().expect("runtime state lock");
 guard.desired_ets2_relative_auto_return_angular_velocity_deg_per_sec = clamped_velocity;
 guard.snapshot.ets2_relative_auto_return_angular_velocity_deg_per_sec = clamped_velocity;
 guard.snapshot.updated_at_ms = now_millis();
 drop(guard);

 persist_session_settings_if_enabled_or_set_error(state.inner());
}

#[tauri::command]
fn set_ets2_relative_accumulation_reset(enabled: bool, timeout_secs: f32, state: State<RuntimeState>) {
 let clamped_timeout = timeout_secs.clamp(
  ETS2_RELATIVE_ACCUMULATION_RESET_TIMEOUT_MIN,
  ETS2_RELATIVE_ACCUMULATION_RESET_TIMEOUT_MAX,
 );

 let mut guard = state.shared.lock().expect("runtime state lock");
 guard.desired_ets2_relative_accumulation_reset_enabled = enabled;
 guard.desired_ets2_relative_accumulation_reset_timeout_secs = clamped_timeout;
 guard.snapshot.ets2_relative_accumulation_reset_enabled = enabled;
 guard.snapshot.ets2_relative_accumulation_reset_timeout_secs = clamped_timeout;
 guard.snapshot.updated_at_ms = now_millis();
 drop(guard);

 persist_session_settings_if_enabled_or_set_error(state.inner());
}

#[tauri::command]
fn set_output_axis_inversion(invert_yaw: bool, invert_pitch: bool, state: State<RuntimeState>) {
 let mut guard = state.shared.lock().expect("runtime state lock");
 guard.desired_invert_output_yaw = invert_yaw;
 guard.desired_invert_output_pitch = invert_pitch;
 guard.snapshot.invert_output_yaw = invert_yaw;
 guard.snapshot.invert_output_pitch = invert_pitch;
 guard.snapshot.updated_at_ms = now_millis();
 drop(guard);

 persist_session_settings_if_enabled_or_set_error(state.inner());
}

#[tauri::command]
fn resolve_v2_pitch_migration(invert_existing_pitch: bool, state: State<RuntimeState>) {
 let (config_path, next_invert_pitch, was_pending) = {
  let mut guard = state.shared.lock().expect("runtime state lock");
  let was_pending = guard.snapshot.config_upgrade_pending;
  let next_invert_pitch = if invert_existing_pitch {
   !guard.snapshot.invert_output_pitch
  } else {
   guard.snapshot.invert_output_pitch
  };

  if was_pending {
   guard.desired_invert_output_pitch = next_invert_pitch;
   guard.snapshot.invert_output_pitch = next_invert_pitch;
   guard.snapshot.config_upgrade_pending = false;
   guard.snapshot.updated_at_ms = now_millis();
  }

  (guard.config_path.clone(), next_invert_pitch, was_pending)
 };

 if !was_pending {
  return;
 }

 let result = AppConfig::load_or_default(&config_path)
  .map(|mut config| {
   config.config_version = CURRENT_CONFIG_VERSION;
   if invert_existing_pitch {
    config.mapping.invert_output_pitch = next_invert_pitch;
   }
   config.save_to_path(&config_path)
  })
  .and_then(|result| result)
  .map_err(|error| format!("failed to save v2 migration decision: {error}"));

 if let Err(error) = result {
  let mut guard = state.shared.lock().expect("runtime state lock");
  guard.snapshot.config_upgrade_pending = true;
  guard.snapshot.last_error = Some(error);
  guard.snapshot.updated_at_ms = now_millis();
 }
}

#[tauri::command]
fn set_output_easing(enabled: bool, alpha: f32, state: State<RuntimeState>) {
 let clamped_alpha = alpha.clamp(OUTPUT_EASING_ALPHA_MIN, OUTPUT_EASING_ALPHA_MAX);

 let mut guard = state.shared.lock().expect("runtime state lock");
 guard.desired_output_easing_enabled = enabled;
 guard.desired_output_easing_alpha = clamped_alpha;
 guard.snapshot.output_easing_enabled = enabled;
 guard.snapshot.output_easing_alpha = clamped_alpha;
 guard.snapshot.updated_at_ms = now_millis();
 drop(guard);

 persist_session_settings_if_enabled_or_set_error(state.inner());
}

#[tauri::command]
fn set_spike_rejection_enabled(enabled: bool, state: State<RuntimeState>) {
 let mut guard = state.shared.lock().expect("runtime state lock");
 guard.desired_spike_rejection_enabled = enabled;
 guard.snapshot.spike_rejection_enabled = enabled;
 guard.snapshot.updated_at_ms = now_millis();
 drop(guard);

 persist_session_settings_if_enabled_or_set_error(state.inner());
}

#[tauri::command]
fn set_paused(paused: bool, state: State<RuntimeState>) {
 let mut guard = state.shared.lock().expect("runtime state lock");
 guard.desired_paused = paused;
 guard.snapshot.paused = paused;
 guard.snapshot.updated_at_ms = now_millis();
}

#[tauri::command]
fn set_input_source(source: InputSource, state: State<RuntimeState>) {
 let mut guard = state.shared.lock().expect("runtime state lock");
 guard.desired_input_source = source;
 guard.snapshot.input_source = source;
 guard.snapshot.updated_at_ms = now_millis();
 drop(guard);
 persist_session_settings_if_enabled_or_set_error(state.inner());
}

#[tauri::command]
fn set_vmc_osc_port(port: u16, state: State<RuntimeState>) -> Result<(), String> {
 if port == 0 {
  return Err("port must be in range 1-65535".to_owned());
 }

 let mut guard = state.shared.lock().expect("runtime state lock");
 guard.desired_vmc_osc_port = port;
 guard.snapshot.vmc_osc_port = port;
 guard.snapshot.updated_at_ms = now_millis();
 drop(guard);
 persist_session_settings_if_enabled_or_set_error(state.inner());
 Ok(())
}

#[tauri::command]
fn set_unmf_z_key(key: String, state: State<RuntimeState>) {
 let normalized_key = normalize_unmf_z_key(&key);

 let mut guard = state.shared.lock().expect("runtime state lock");
 guard.desired_unmf_z_key = normalized_key.clone();
 guard.snapshot.unmf_z_key = normalized_key;
 guard.snapshot.updated_at_ms = now_millis();
 drop(guard);
 persist_session_settings_if_enabled_or_set_error(state.inner());
}

#[tauri::command]
fn set_unmf_z_topic_mode(mode: UnmfZTopicMode, state: State<RuntimeState>) {
 let mut guard = state.shared.lock().expect("runtime state lock");
 guard.desired_unmf_z_topic_mode = mode;
 guard.snapshot.unmf_z_topic_mode = mode;
 guard.snapshot.updated_at_ms = now_millis();
 drop(guard);
 persist_session_settings_if_enabled_or_set_error(state.inner());
}

#[tauri::command]
fn set_unmf_z_connect(connect: Option<String>, state: State<RuntimeState>) -> Result<(), String> {
 let connect = normalize_unmf_z_connect(connect.as_deref())?;
 let mut guard = state.shared.lock().expect("runtime state lock");
 guard.desired_unmf_z_connect = connect.clone();
 guard.snapshot.unmf_z_connect = connect;
 guard.snapshot.updated_at_ms = now_millis();
 drop(guard);
 persist_session_settings_if_enabled_or_set_error(state.inner());
 Ok(())
}

#[tauri::command]
fn set_vmc_osc_passthrough_enabled(enabled: bool, state: State<RuntimeState>) {
 let mut guard = state.shared.lock().expect("runtime state lock");
 guard.desired_vmc_osc_passthrough_enabled = enabled;
 guard.snapshot.vmc_osc_passthrough_enabled = enabled;
 guard.snapshot.updated_at_ms = now_millis();
 drop(guard);
 persist_session_settings_if_enabled_or_set_error(state.inner());
}

#[tauri::command]
fn set_vmc_osc_passthrough_mode(mode: VmcOscPassthroughMode, state: State<RuntimeState>) {
 let mut guard = state.shared.lock().expect("runtime state lock");
 guard.desired_vmc_osc_passthrough_mode = mode;
 guard.snapshot.vmc_osc_passthrough_mode = mode;
 guard.snapshot.updated_at_ms = now_millis();
 drop(guard);
 persist_session_settings_if_enabled_or_set_error(state.inner());
}

#[tauri::command]
fn set_vmc_osc_passthrough_targets(targets: Vec<String>, state: State<RuntimeState>) -> Result<(), String> {
 let normalized_targets = sanitize_passthrough_targets(targets)?;

 let mut guard = state.shared.lock().expect("runtime state lock");
 guard.desired_vmc_osc_passthrough_targets = normalized_targets.clone();
 guard.snapshot.vmc_osc_passthrough_targets = normalized_targets;
 guard.snapshot.updated_at_ms = now_millis();
 drop(guard);
 persist_session_settings_if_enabled_or_set_error(state.inner());
 Ok(())
}

#[tauri::command]
fn set_output_backend(backend: OutputBackendKind, state: State<RuntimeState>) {
 let mut guard = state.shared.lock().expect("runtime state lock");
 guard.desired_output_backend = backend;
 guard.snapshot.output_backend = backend;
 guard.snapshot.updated_at_ms = now_millis();
 drop(guard);
 persist_session_settings_if_enabled_or_set_error(state.inner());
}

#[tauri::command]
fn set_output_send_filter(mode: OutputSendFilterMode, process_names: Vec<String>, state: State<RuntimeState>) {
 let normalized_process_names = sanitize_process_names(process_names);
 let send_filter = OutputSendFilterConfig {
  mode,
  process_names: normalized_process_names.clone(),
 };

 let mut guard = state.shared.lock().expect("runtime state lock");
 guard.desired_output_send_filter = send_filter;
 guard.snapshot.output_send_filter_mode = mode;
 guard.snapshot.output_send_filter_process_names = normalized_process_names;
 guard.snapshot.output_send_filter_allowed = matches!(mode, OutputSendFilterMode::Unrestricted);
 guard.snapshot.output_send_filter_active_process = None;
 guard.snapshot.updated_at_ms = now_millis();
 drop(guard);
 persist_session_settings_if_enabled_or_set_error(state.inner());
}

#[tauri::command]
fn list_running_processes() -> Result<Vec<String>, String> {
 list_running_process_names().map_err(|error| format!("failed to query process list: {error}"))
}

#[tauri::command]
fn request_recalibration(state: State<RuntimeState>) {
 let mut guard = state.shared.lock().expect("runtime state lock");
 guard.request_recalibration = true;
}

#[tauri::command]
fn get_app_settings(state: State<RuntimeState>) -> Result<AppSettings, String> {
 let config_path = {
  let guard = state.shared.lock().expect("runtime state lock");
  guard.config_path.clone()
 };
 let config = AppConfig::load_or_default(&config_path).map_err(|error| format!("failed to load app settings: {error}"))?;
 Ok(AppSettings {
  theme_mode: normalize_theme_mode(&config.runtime.theme_mode),
  locale: normalize_locale(&config.runtime.locale),
 })
}

#[tauri::command]
fn sync_app_settings(settings: AppSettings, state: State<RuntimeState>) -> Result<AppSettings, String> {
 let config_path = {
  let guard = state.shared.lock().expect("runtime state lock");
  guard.config_path.clone()
 };
 let mut config = AppConfig::load_or_default(&config_path).map_err(|error| format!("failed to load app settings: {error}"))?;
 config.runtime.theme_mode = normalize_theme_mode(&settings.theme_mode);
 config.runtime.locale = normalize_locale(&settings.locale);
 apply_runtime_locale(&config.runtime.locale);
 config
  .save_to_path(&config_path)
  .map_err(|error| format!("failed to save app settings: {error}"))?;
 Ok(AppSettings {
  theme_mode: config.runtime.theme_mode,
  locale: config.runtime.locale,
 })
}

fn normalize_theme_mode(raw: &str) -> String {
 match raw {
  "light" | "dark" | "system" => raw.to_owned(),
  _ => "system".to_owned(),
 }
}

fn normalize_locale(raw: &str) -> String {
 if raw.is_empty() || i18n::UN_I18N_STORE.has_locale(raw) {
  raw.to_owned()
 } else {
  String::new()
 }
}

fn apply_runtime_locale(locale: &str) {
 let normalized = normalize_locale(locale);
 if normalized.is_empty() {
  i18n::apply_locale(&i18n::resolve_default_locale(&i18n::UN_I18N_STORE));
 } else {
  i18n::apply_locale(&normalized);
 }
}

fn parse_global_shortcut(hotkey: &str) -> Result<Shortcut, String> {
 Shortcut::from_str(hotkey).map_err(|error| format!("invalid global shortcut `{hotkey}`: {error}"))
}

fn set_live_send_state(shared: &Arc<Mutex<RuntimeShared>>, enabled: bool) {
 let mut guard = shared.lock().expect("runtime state lock");
 guard.desired_output_enabled = enabled;
 guard.desired_output_clutch_engaged = enabled;
 guard.snapshot.output_enabled = enabled;
 guard.snapshot.output_clutch_engaged = enabled;
 guard.snapshot.updated_at_ms = now_millis();
}

fn handle_clutch_global_shortcut(app: &AppHandle, shortcut_state: ShortcutState) {
 let runtime_state = app.state::<RuntimeState>();
 let mode = {
  let guard = runtime_state.shared.lock().expect("runtime state lock");
  guard.snapshot.output_clutch_hotkey_mode
 };

 match (mode, shortcut_state) {
  (ClutchHotkeyMode::Toggle, ShortcutState::Pressed) => {
   let next = {
    let guard = runtime_state.shared.lock().expect("runtime state lock");
    !(guard.desired_output_enabled && guard.desired_output_clutch_engaged)
   };
   set_live_send_state(&runtime_state.shared, next);
   persist_session_settings_if_enabled_or_set_error(runtime_state.inner());
  },
  (ClutchHotkeyMode::PressOnReleaseOff, ShortcutState::Pressed) => {
   set_live_send_state(&runtime_state.shared, true);
   persist_session_settings_if_enabled_or_set_error(runtime_state.inner());
  },
  (ClutchHotkeyMode::PressOnReleaseOff, ShortcutState::Released) => {
   set_live_send_state(&runtime_state.shared, false);
   persist_session_settings_if_enabled_or_set_error(runtime_state.inner());
  },
  _ => {},
 }
}

fn register_clutch_global_shortcut(app: &AppHandle, hotkey: &str) -> Result<(), String> {
 let shortcut = parse_global_shortcut(hotkey)?;
 let global_shortcut = app.global_shortcut();
 global_shortcut
  .unregister_all()
  .map_err(|error| format!("failed to clear global shortcuts: {error}"))?;
 global_shortcut
  .register(shortcut)
  .map_err(|error| format!("failed to register global shortcut `{hotkey}`: {error}"))
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
 let (config, config_path, config_upgrade_pending) = load_config_or_default();
 apply_runtime_locale(&config.runtime.locale);
 let runtime_state = RuntimeState::new(&config, config_path, config_upgrade_pending);

 #[cfg(target_os = "windows")]
 let _trackir_dummy_process = {
  if let Err(error) = configure_trackir_compatibility_registry() {
   log::warn!("TrackIR registry setup failed: {error}");
  }

  match start_trackir_dummy_process() {
   Ok(process) => Some(process),
   Err(error) => {
    log::warn!("TrackIR dummy process startup failed: {error}");
    None
   },
  }
 };

 spawn_runtime_loop(runtime_state.shared.clone(), config);

 tauri::Builder::default()
  .plugin(
   tauri_plugin_global_shortcut::Builder::new()
    .with_handler(|app, _shortcut, event| {
     handle_clutch_global_shortcut(app, event.state());
    })
    .build(),
  )
  .manage(runtime_state)
  .invoke_handler(tauri::generate_handler![
   get_runtime_snapshot,
   set_output_enabled,
   set_output_clutch,
   set_output_clutch_hotkey,
   set_output_clutch_hotkey_mode,
   set_persist_session_settings,
   set_output_axis_ranges,
   set_ets2_relative_angular_velocity,
   set_ets2_relative_accumulation_reset,
   set_ets2_relative_auto_return_angular_velocity,
   set_output_axis_inversion,
   resolve_v2_pitch_migration,
   set_output_easing,
   set_paused,
   set_input_source,
   set_vmc_osc_port,
   set_unmf_z_key,
   set_unmf_z_topic_mode,
   set_unmf_z_connect,
   set_vmc_osc_passthrough_enabled,
   set_vmc_osc_passthrough_mode,
   set_vmc_osc_passthrough_targets,
   set_output_backend,
   set_output_send_filter,
   list_running_processes,
   request_recalibration,
   set_spike_rejection_enabled,
   get_app_settings,
   sync_app_settings,
   i18n::i18n_get_svelte_bundle,
   i18n::i18n_available_locales,
   i18n::i18n_resolve_default_locale,
  ])
  .setup(|app| {
   if cfg!(debug_assertions) {
    app
     .handle()
     .plugin(tauri_plugin_log::Builder::default().level(log::LevelFilter::Info).build())?;
   }
   let hotkey = {
    let runtime_state = app.state::<RuntimeState>();
    let guard = runtime_state.shared.lock().expect("runtime state lock");
    guard.snapshot.output_clutch_hotkey.clone()
   };
   if let Err(error) = register_clutch_global_shortcut(app.handle(), &hotkey) {
    log::warn!("Global clutch shortcut setup failed: {error}");
   }
   Ok(())
  })
  .run(tauri::generate_context!())
  .expect("error while running tauri application");
}

#[cfg(target_os = "windows")]
struct TrackIrDummyProcess(Child);

#[cfg(target_os = "windows")]
impl Drop for TrackIrDummyProcess {
 fn drop(&mut self) {
  let _ = self.0.kill();
  let _ = self.0.wait();
 }
}

#[cfg(target_os = "windows")]
fn configure_trackir_compatibility_registry() -> Result<(), String> {
 let binary_dir = std::env::current_exe()
  .map_err(|error| format!("failed to resolve current executable path: {error}"))?
  .parent()
  .ok_or_else(|| "failed to resolve executable directory".to_owned())?
  .to_path_buf();

 let npclient64_path = binary_dir.join("NPClient64.dll");
 if !npclient64_path.exists() {
  return Err(format!("NPClient64.dll not found at {}", npclient64_path.display()));
 }

 let npclient_path = binary_dir.join("NPClient.dll");
 if !npclient_path.exists() {
  std::fs::copy(&npclient64_path, &npclient_path).map_err(|error| {
   format!(
    "failed to materialize NPClient.dll from NPClient64.dll ({} -> {}): {error}",
    npclient64_path.display(),
    npclient_path.display()
   )
  })?;
 }

 let mut registry_dir_value = binary_dir.to_string_lossy().to_string();
 if !registry_dir_value.ends_with('\\') {
  registry_dir_value.push('\\');
 }
 let hkcu = RegKey::predef(HKEY_CURRENT_USER);

 write_trackir_registry_path(&hkcu, r"Software\NaturalPoint\NATURALPOINT\NPClient Location", &registry_dir_value)?;
 write_trackir_registry_path(
  &hkcu,
  r"Software\NaturalPoint\NATURALPOINT\NPClient64 Location",
  &registry_dir_value,
 )?;
 write_trackir_registry_path(&hkcu, r"Software\NaturalPoint\NaturalPoint\NPClient Location", &registry_dir_value)?;
 write_trackir_registry_path(
  &hkcu,
  r"Software\NaturalPoint\NaturalPoint\NPClient64 Location",
  &registry_dir_value,
 )?;
 write_trackir_registry_path(&hkcu, r"Software\Freetrack\FreeTrackClient", &registry_dir_value)?;
 write_trackir_registry_path(&hkcu, r"Software\Freetrack\FreetrackClient", &registry_dir_value)?;

 Ok(())
}

#[cfg(target_os = "windows")]
fn write_trackir_registry_path(hkcu: &RegKey, key_path: &str, value: &str) -> Result<(), String> {
 let (key, _) = hkcu
  .create_subkey(key_path)
  .map_err(|error| format!("failed to create registry key {key_path}: {error}"))?;
 key
  .set_value("", &value)
  .map_err(|error| format!("failed to write default value for {key_path}: {error}"))?;
 key
  .set_value(TRACKIR_INSTALLER_REG_VALUE, &value)
  .map_err(|error| format!("failed to write Path value for {key_path}: {error}"))?;

 let path_subkey = format!(r"{key_path}\{TRACKIR_INSTALLER_REG_VALUE}");
 let (path_key, _) = hkcu
  .create_subkey(&path_subkey)
  .map_err(|error| format!("failed to create registry key {path_subkey}: {error}"))?;
 path_key
  .set_value("", &value)
  .map_err(|error| format!("failed to write default value for {path_subkey}: {error}"))?;

 Ok(())
}

#[cfg(target_os = "windows")]
fn start_trackir_dummy_process() -> Result<TrackIrDummyProcess, String> {
 let binary_dir = std::env::current_exe()
  .map_err(|error| format!("failed to resolve current executable path: {error}"))?
  .parent()
  .ok_or_else(|| "failed to resolve executable directory".to_owned())?
  .to_path_buf();

 let trackir_dummy_path = binary_dir.join(TRACKIR_DUMMY_PROCESS_NAME);
 if !trackir_dummy_path.exists() {
  return Err(format!("TrackIR dummy process not found at {}", trackir_dummy_path.display()));
 }

 let child = Command::new(&trackir_dummy_path)
  .stdin(Stdio::null())
  .stdout(Stdio::null())
  .stderr(Stdio::null())
  .spawn()
  .map_err(|error| format!("failed to spawn TrackIR dummy process {}: {error}", trackir_dummy_path.display()))?;

 Ok(TrackIrDummyProcess(child))
}

fn load_config_or_default() -> (AppConfig, PathBuf, bool) {
 let local_path = PathBuf::from("config/unvet.toml");
 let workspace_path = PathBuf::from("../../config/unvet.toml");

 if local_path.exists() {
  if let Ok(config) = AppConfig::load_or_default(&local_path) {
   let upgrade_pending = config.config_version < CURRENT_CONFIG_VERSION;
   return (config, local_path, upgrade_pending);
  }
 }

 if workspace_path.exists() {
  if let Ok(config) = AppConfig::load_or_default(&workspace_path) {
   let upgrade_pending = config.config_version < CURRENT_CONFIG_VERSION;
   return (config, workspace_path, upgrade_pending);
  }
 }

 (AppConfig::default(), local_path, false)
}

fn spawn_runtime_loop(shared: Arc<Mutex<RuntimeShared>>, config: AppConfig) {
 thread::spawn(move || {
  let mut active_mapping = config.effective_mapping();
  active_mapping.yaw_pos_output_multiplier = active_mapping
   .yaw_pos_output_multiplier
   .clamp(AXIS_OUTPUT_RANGE_MIN, AXIS_OUTPUT_RANGE_MAX);
  active_mapping.yaw_neg_output_multiplier = active_mapping
   .yaw_neg_output_multiplier
   .clamp(AXIS_OUTPUT_RANGE_MIN, AXIS_OUTPUT_RANGE_MAX);
  active_mapping.pitch_pos_output_multiplier = active_mapping
   .pitch_pos_output_multiplier
   .clamp(AXIS_OUTPUT_RANGE_MIN, AXIS_OUTPUT_RANGE_MAX);
  active_mapping.pitch_neg_output_multiplier = active_mapping
   .pitch_neg_output_multiplier
   .clamp(AXIS_OUTPUT_RANGE_MIN, AXIS_OUTPUT_RANGE_MAX);
  active_mapping.yaw_pos_input_deadzone = active_mapping
   .yaw_pos_input_deadzone
   .clamp(AXIS_INPUT_DEADZONE_MIN, AXIS_INPUT_DEADZONE_MAX);
  active_mapping.yaw_neg_input_deadzone = active_mapping
   .yaw_neg_input_deadzone
   .clamp(AXIS_INPUT_DEADZONE_MIN, AXIS_INPUT_DEADZONE_MAX);
  active_mapping.pitch_pos_input_deadzone = active_mapping
   .pitch_pos_input_deadzone
   .clamp(AXIS_INPUT_DEADZONE_MIN, AXIS_INPUT_DEADZONE_MAX);
  active_mapping.pitch_neg_input_deadzone = active_mapping
   .pitch_neg_input_deadzone
   .clamp(AXIS_INPUT_DEADZONE_MIN, AXIS_INPUT_DEADZONE_MAX);
  active_mapping.yaw_pos_input_range_end = active_mapping
   .yaw_pos_input_range_end
   .clamp(AXIS_INPUT_DEADZONE_MIN, AXIS_INPUT_DEADZONE_MAX);
  active_mapping.yaw_neg_input_range_end = active_mapping
   .yaw_neg_input_range_end
   .clamp(AXIS_INPUT_DEADZONE_MIN, AXIS_INPUT_DEADZONE_MAX);
  active_mapping.pitch_pos_input_range_end = active_mapping
   .pitch_pos_input_range_end
   .clamp(AXIS_INPUT_DEADZONE_MIN, AXIS_INPUT_DEADZONE_MAX);
  active_mapping.pitch_neg_input_range_end = active_mapping
   .pitch_neg_input_range_end
   .clamp(AXIS_INPUT_DEADZONE_MIN, AXIS_INPUT_DEADZONE_MAX);
  active_mapping.yaw_pos_output_range_start = active_mapping
   .yaw_pos_output_range_start
   .clamp(AXIS_OUTPUT_RANGE_MIN, AXIS_OUTPUT_RANGE_MAX);
  active_mapping.yaw_neg_output_range_start = active_mapping
   .yaw_neg_output_range_start
   .clamp(AXIS_OUTPUT_RANGE_MIN, AXIS_OUTPUT_RANGE_MAX);
  active_mapping.pitch_pos_output_range_start = active_mapping
   .pitch_pos_output_range_start
   .clamp(AXIS_OUTPUT_RANGE_MIN, AXIS_OUTPUT_RANGE_MAX);
  active_mapping.pitch_neg_output_range_start = active_mapping
   .pitch_neg_output_range_start
   .clamp(AXIS_OUTPUT_RANGE_MIN, AXIS_OUTPUT_RANGE_MAX);
  active_mapping.ets2_relative_angular_velocity_deg_per_sec = active_mapping
   .ets2_relative_angular_velocity_deg_per_sec
   .clamp(ETS2_RELATIVE_ANGULAR_VELOCITY_MIN, ETS2_RELATIVE_ANGULAR_VELOCITY_MAX);
  active_mapping.ets2_relative_accumulation_reset_timeout_secs = active_mapping.ets2_relative_accumulation_reset_timeout_secs.clamp(
   ETS2_RELATIVE_ACCUMULATION_RESET_TIMEOUT_MIN,
   ETS2_RELATIVE_ACCUMULATION_RESET_TIMEOUT_MAX,
  );
  active_mapping.ets2_relative_auto_return_angular_velocity_deg_per_sec = active_mapping
   .ets2_relative_auto_return_angular_velocity_deg_per_sec
   .clamp(ETS2_RELATIVE_ANGULAR_VELOCITY_MIN, ETS2_RELATIVE_ANGULAR_VELOCITY_MAX);
  active_mapping.smoothing_alpha = active_mapping
   .smoothing_alpha
   .clamp(OUTPUT_EASING_ALPHA_MIN, OUTPUT_EASING_ALPHA_MAX);
  let mut frame_smoother = OutputFrameSmoother::new(active_mapping.smoothing_alpha);
  let mut ets2_relative_mapper = Ets2RelativeMapper::new(active_mapping.ets2_relative_angular_velocity_deg_per_sec);
  ets2_relative_mapper.set_auto_return_angular_velocity_deg_per_sec(active_mapping.ets2_relative_auto_return_angular_velocity_deg_per_sec);
  ets2_relative_mapper.set_accumulation_reset(
   active_mapping.ets2_relative_accumulation_reset_enabled,
   active_mapping.ets2_relative_accumulation_reset_timeout_secs,
   Instant::now(),
  );
  let mut frame_stabilizer = TrackingFrameStabilizer::new(config.input_filter.spike_rejection_enabled);
  let mut calibration = build_calibration(&config);

  let mut active_input_config = config.input.clone();
  let mut active_input_passthrough = config.vmc_osc_passthrough.clone();
  let mut receiver = RuntimeInputReceiver::from_input_config(&active_input_config, &active_input_passthrough, active_input_config.source);
  let mut output_layer = OutputBackendLayer::new(&config.output);
  let mut active_input_source = active_input_config.source;
  let mut active_backend = config.output.backend;
  let mut active_send_filter = config.output.send_filter.clone();
  let mut last_reconnect_attempt_at = Instant::now();
  let mut last_frame_at = Instant::now();
  let mut forced_idle_output = false;

  let initial_output_live = {
   let guard = shared.lock().expect("runtime state lock");
   guard.desired_output_enabled && !guard.desired_paused && guard.desired_output_clutch_engaged
  };
  if let Err(error) = output_layer.set_enabled(initial_output_live) {
   set_snapshot_error(&shared, format!("output init failed: {error}"));
  }

  if let Err(error) = receiver.connect() {
   set_snapshot_error(&shared, format!("input connect failed: {error}"));
  } else {
   clear_snapshot_error(&shared);
  }

  loop {
   let desired = consume_desired(&shared);

   if (active_mapping.yaw_pos_output_multiplier - desired.yaw_pos_output_multiplier).abs() > f32::EPSILON {
    active_mapping.yaw_pos_output_multiplier = desired.yaw_pos_output_multiplier;
   }
   if (active_mapping.yaw_neg_output_multiplier - desired.yaw_neg_output_multiplier).abs() > f32::EPSILON {
    active_mapping.yaw_neg_output_multiplier = desired.yaw_neg_output_multiplier;
   }
   if (active_mapping.pitch_pos_output_multiplier - desired.pitch_pos_output_multiplier).abs() > f32::EPSILON {
    active_mapping.pitch_pos_output_multiplier = desired.pitch_pos_output_multiplier;
   }
   if (active_mapping.pitch_neg_output_multiplier - desired.pitch_neg_output_multiplier).abs() > f32::EPSILON {
    active_mapping.pitch_neg_output_multiplier = desired.pitch_neg_output_multiplier;
   }
   if (active_mapping.yaw_pos_input_deadzone - desired.yaw_pos_input_deadzone).abs() > f32::EPSILON {
    active_mapping.yaw_pos_input_deadzone = desired.yaw_pos_input_deadzone;
   }
   if (active_mapping.yaw_neg_input_deadzone - desired.yaw_neg_input_deadzone).abs() > f32::EPSILON {
    active_mapping.yaw_neg_input_deadzone = desired.yaw_neg_input_deadzone;
   }
   if (active_mapping.pitch_pos_input_deadzone - desired.pitch_pos_input_deadzone).abs() > f32::EPSILON {
    active_mapping.pitch_pos_input_deadzone = desired.pitch_pos_input_deadzone;
   }
   if (active_mapping.pitch_neg_input_deadzone - desired.pitch_neg_input_deadzone).abs() > f32::EPSILON {
    active_mapping.pitch_neg_input_deadzone = desired.pitch_neg_input_deadzone;
   }
   if (active_mapping.yaw_pos_input_range_end - desired.yaw_pos_input_range_end).abs() > f32::EPSILON {
    active_mapping.yaw_pos_input_range_end = desired.yaw_pos_input_range_end;
   }
   if (active_mapping.yaw_neg_input_range_end - desired.yaw_neg_input_range_end).abs() > f32::EPSILON {
    active_mapping.yaw_neg_input_range_end = desired.yaw_neg_input_range_end;
   }
   if (active_mapping.pitch_pos_input_range_end - desired.pitch_pos_input_range_end).abs() > f32::EPSILON {
    active_mapping.pitch_pos_input_range_end = desired.pitch_pos_input_range_end;
   }
   if (active_mapping.pitch_neg_input_range_end - desired.pitch_neg_input_range_end).abs() > f32::EPSILON {
    active_mapping.pitch_neg_input_range_end = desired.pitch_neg_input_range_end;
   }
   if (active_mapping.yaw_pos_output_range_start - desired.yaw_pos_output_range_start).abs() > f32::EPSILON {
    active_mapping.yaw_pos_output_range_start = desired.yaw_pos_output_range_start;
   }
   if (active_mapping.yaw_neg_output_range_start - desired.yaw_neg_output_range_start).abs() > f32::EPSILON {
    active_mapping.yaw_neg_output_range_start = desired.yaw_neg_output_range_start;
   }
   if (active_mapping.pitch_pos_output_range_start - desired.pitch_pos_output_range_start).abs() > f32::EPSILON {
    active_mapping.pitch_pos_output_range_start = desired.pitch_pos_output_range_start;
   }
   if (active_mapping.pitch_neg_output_range_start - desired.pitch_neg_output_range_start).abs() > f32::EPSILON {
    active_mapping.pitch_neg_output_range_start = desired.pitch_neg_output_range_start;
   }
   let desired_relative_velocity = desired
    .ets2_relative_angular_velocity_deg_per_sec
    .clamp(ETS2_RELATIVE_ANGULAR_VELOCITY_MIN, ETS2_RELATIVE_ANGULAR_VELOCITY_MAX);
   if (active_mapping.ets2_relative_angular_velocity_deg_per_sec - desired_relative_velocity).abs() > f32::EPSILON {
    active_mapping.ets2_relative_angular_velocity_deg_per_sec = desired_relative_velocity;
    ets2_relative_mapper.set_angular_velocity_deg_per_sec(desired_relative_velocity);
   }
   let desired_relative_auto_return_velocity = desired
    .ets2_relative_auto_return_angular_velocity_deg_per_sec
    .clamp(ETS2_RELATIVE_ANGULAR_VELOCITY_MIN, ETS2_RELATIVE_ANGULAR_VELOCITY_MAX);
   if (active_mapping.ets2_relative_auto_return_angular_velocity_deg_per_sec - desired_relative_auto_return_velocity).abs() > f32::EPSILON {
    active_mapping.ets2_relative_auto_return_angular_velocity_deg_per_sec = desired_relative_auto_return_velocity;
    ets2_relative_mapper.set_auto_return_angular_velocity_deg_per_sec(desired_relative_auto_return_velocity);
   }
   let desired_reset_timeout = desired.ets2_relative_accumulation_reset_timeout_secs.clamp(
    ETS2_RELATIVE_ACCUMULATION_RESET_TIMEOUT_MIN,
    ETS2_RELATIVE_ACCUMULATION_RESET_TIMEOUT_MAX,
   );
   if active_mapping.ets2_relative_accumulation_reset_enabled != desired.ets2_relative_accumulation_reset_enabled
    || (active_mapping.ets2_relative_accumulation_reset_timeout_secs - desired_reset_timeout).abs() > f32::EPSILON
   {
    active_mapping.ets2_relative_accumulation_reset_enabled = desired.ets2_relative_accumulation_reset_enabled;
    active_mapping.ets2_relative_accumulation_reset_timeout_secs = desired_reset_timeout;
    ets2_relative_mapper.set_accumulation_reset(
     desired.ets2_relative_accumulation_reset_enabled,
     desired_reset_timeout,
     Instant::now(),
    );
   }
   if active_mapping.invert_output_yaw != desired.invert_output_yaw {
    active_mapping.invert_output_yaw = desired.invert_output_yaw;
   }
   if active_mapping.invert_output_pitch != desired.invert_output_pitch {
    active_mapping.invert_output_pitch = desired.invert_output_pitch;
   }

   let desired_easing_alpha = desired.output_easing_alpha.clamp(OUTPUT_EASING_ALPHA_MIN, OUTPUT_EASING_ALPHA_MAX);
   if (active_mapping.smoothing_alpha - desired_easing_alpha).abs() > f32::EPSILON {
    active_mapping.smoothing_alpha = desired_easing_alpha;
    frame_smoother.set_alpha(desired_easing_alpha);
   }
   if active_mapping.output_easing_enabled != desired.output_easing_enabled {
    active_mapping.output_easing_enabled = desired.output_easing_enabled;
    if !active_mapping.output_easing_enabled {
     frame_smoother.reset();
    }
   }

   if frame_stabilizer.is_enabled() != desired.spike_rejection_enabled {
    frame_stabilizer.set_enabled(desired.spike_rejection_enabled);
   }

   let mut input_needs_reconnect = false;
   if desired.vmc_osc_port != active_input_config.vmc_osc_port {
    active_input_config.vmc_osc_port = desired.vmc_osc_port;
    if matches!(active_input_source, InputSource::VmcOsc) {
     input_needs_reconnect = true;
    }
   }

   if desired.vmc_osc_passthrough_enabled != active_input_passthrough.enabled {
    active_input_passthrough.enabled = desired.vmc_osc_passthrough_enabled;
    if matches!(active_input_source, InputSource::VmcOsc) {
     input_needs_reconnect = true;
    }
   }

   if desired.vmc_osc_passthrough_mode != active_input_passthrough.mode {
    active_input_passthrough.mode = desired.vmc_osc_passthrough_mode;
    if matches!(active_input_source, InputSource::VmcOsc) {
     input_needs_reconnect = true;
    }
   }

   if desired.vmc_osc_passthrough_targets != active_input_passthrough.targets {
    active_input_passthrough.targets = desired.vmc_osc_passthrough_targets.clone();
    if matches!(active_input_source, InputSource::VmcOsc) {
     input_needs_reconnect = true;
    }
   }

   let desired_unmf_z_key = normalize_unmf_z_key(&desired.unmf_z_key);
   if desired_unmf_z_key != active_input_config.input_unmf_z_key() {
    active_input_config.unmf_z_key = desired_unmf_z_key;
    if matches!(active_input_source, InputSource::UnmfZ) {
     input_needs_reconnect = true;
    }
   }

   if desired.unmf_z_topic_mode != active_input_config.unmf_z_topic_mode {
    active_input_config.unmf_z_topic_mode = desired.unmf_z_topic_mode;
    if matches!(active_input_source, InputSource::UnmfZ) {
     input_needs_reconnect = true;
    }
   }

   if desired.unmf_z_connect != active_input_config.input_unmf_z_connect() {
    active_input_config.unmf_z_connect = desired.unmf_z_connect.clone();
    if matches!(active_input_source, InputSource::UnmfZ) {
     input_needs_reconnect = true;
    }
   }

   if desired.input_source != active_input_source {
    active_input_config.source = desired.input_source;
    active_input_source = desired.input_source;
    input_needs_reconnect = true;
   }

   if input_needs_reconnect {
    receiver.disconnect();
    receiver = RuntimeInputReceiver::from_input_config(&active_input_config, &active_input_passthrough, active_input_source);
    if let Err(error) = receiver.connect() {
     set_snapshot_error(&shared, format!("input reconnect failed: {error}"));
    } else {
     clear_snapshot_error(&shared);
    }
    last_reconnect_attempt_at = Instant::now();
   }

   if desired.output_backend != active_backend {
    match output_layer.set_active_backend(desired.output_backend) {
     Ok(()) => {
      active_backend = desired.output_backend;
      ets2_relative_mapper.reset();
      frame_smoother.reset();
      clear_snapshot_error(&shared);
     },
     Err(error) => set_snapshot_error(&shared, format!("backend switch failed: {error}")),
    }
   }

   if desired.output_send_filter != active_send_filter {
    match output_layer.set_send_filter(desired.output_send_filter.clone()) {
     Ok(()) => {
      active_send_filter = desired.output_send_filter.clone();
      clear_snapshot_error(&shared);
     },
     Err(error) => set_snapshot_error(&shared, format!("send filter update failed: {error}")),
    }
   }

   let output_live = desired.output_enabled && !desired.paused && desired.output_clutch_engaged;
   if let Err(error) = output_layer.set_enabled(output_live) {
    set_snapshot_error(&shared, format!("output enable failed: {error}"));
   }

   if !receiver.is_active() && last_reconnect_attempt_at.elapsed() >= RECONNECT_INTERVAL {
    if let Err(error) = receiver.connect() {
     set_snapshot_error(&shared, format!("input reconnect failed: {error}"));
    } else {
     clear_snapshot_error(&shared);
    }
    last_reconnect_attempt_at = Instant::now();
   }

   let output_filter_snapshot = collect_output_filter_snapshot(&output_layer);

   if desired.paused {
    let input_live = receiver.is_active() && last_frame_at.elapsed() < INPUT_LIVE_TIMEOUT;
    if !forced_idle_output {
     if output_live {
      let _ = output_layer.apply(OutputFrame::default());
     }
     forced_idle_output = true;
    }
    refresh_snapshot_metadata(
     &shared,
     input_live,
     desired.output_enabled,
     desired.output_clutch_engaged,
     desired.paused,
     active_input_source,
     active_backend,
     &output_filter_snapshot,
    );
    thread::sleep(POLL_INTERVAL);
    continue;
   }

   if let Some(frame) = receiver.poll_frame() {
    if desired.recalibration_requested {
     calibration.calibrate_from_frame(frame);
    }

    let stable_frame = frame_stabilizer.update(frame);
    let calibrated_frame = calibration.apply(stable_frame);
    let output_frame = build_output_frame(calibrated_frame, &active_mapping, active_input_source);
    let output_frame = if matches!(active_backend, OutputBackendKind::Ets2Relative) {
     ets2_relative_mapper.update(output_frame)
    } else {
     ets2_relative_mapper.reset();
     output_frame
    };
    let smoothed_output = if active_mapping.output_easing_enabled {
     frame_smoother.update(output_frame)
    } else {
     output_frame
    };

    if output_live {
     if let Err(error) = output_layer.apply(smoothed_output) {
      set_snapshot_error(&shared, format!("output apply failed: {error}"));
     } else {
      clear_snapshot_error(&shared);
     }
    }

    last_frame_at = Instant::now();
    forced_idle_output = false;
    refresh_snapshot_from_frame(
     &shared,
     smoothed_output,
     true,
     desired.output_enabled,
     desired.output_clutch_engaged,
     desired.paused,
     active_input_source,
     active_backend,
     &output_filter_snapshot,
    );
   } else {
    let input_live = receiver.is_active() && last_frame_at.elapsed() < INPUT_LIVE_TIMEOUT;

    if receiver.is_active() && !input_live {
     if let Some(message) = receiver.idle_diagnostic_message() {
      set_snapshot_error(&shared, message);
     }
    }

    let idle_expired = last_frame_at.elapsed() >= IDLE_TIMEOUT;
    let keep_idle_streaming = matches!(active_backend, OutputBackendKind::Ets2 | OutputBackendKind::Ets2Relative);
    if idle_expired && (!forced_idle_output || keep_idle_streaming) {
     if output_live {
      let _ = output_layer.apply(OutputFrame::default());
     }
     forced_idle_output = !keep_idle_streaming;
     refresh_snapshot_from_frame(
      &shared,
      OutputFrame::default(),
      input_live,
      desired.output_enabled,
      desired.output_clutch_engaged,
      desired.paused,
      active_input_source,
      active_backend,
      &output_filter_snapshot,
     );
    } else {
     refresh_snapshot_metadata(
      &shared,
      input_live,
      desired.output_enabled,
      desired.output_clutch_engaged,
      desired.paused,
      active_input_source,
      active_backend,
      &output_filter_snapshot,
     );
    }
   }

   thread::sleep(POLL_INTERVAL);
  }
 });
}

#[derive(Debug)]
struct Ets2RelativeMapper {
 yaw_deg: f32,
 pitch_deg: f32,
 angular_velocity_deg_per_sec: f32,
 auto_return_angular_velocity_deg_per_sec: f32,
 last_update_at: Option<Instant>,
 accumulation_reset_enabled: bool,
 accumulation_reset_timeout_secs: f32,
 last_non_zero_input_at: Option<Instant>,
 is_auto_returning: bool,
}

impl Ets2RelativeMapper {
 fn new(angular_velocity_deg_per_sec: f32) -> Self {
  let default_mapping = MappingConfig::default();
  Self {
   yaw_deg: 0.0,
   pitch_deg: 0.0,
   angular_velocity_deg_per_sec: angular_velocity_deg_per_sec.clamp(ETS2_RELATIVE_ANGULAR_VELOCITY_MIN, ETS2_RELATIVE_ANGULAR_VELOCITY_MAX),
   auto_return_angular_velocity_deg_per_sec: default_mapping
    .ets2_relative_auto_return_angular_velocity_deg_per_sec
    .clamp(ETS2_RELATIVE_ANGULAR_VELOCITY_MIN, ETS2_RELATIVE_ANGULAR_VELOCITY_MAX),
   last_update_at: None,
   accumulation_reset_enabled: false,
   accumulation_reset_timeout_secs: default_mapping.ets2_relative_accumulation_reset_timeout_secs,
   last_non_zero_input_at: None,
   is_auto_returning: false,
  }
 }

 fn set_angular_velocity_deg_per_sec(&mut self, angular_velocity_deg_per_sec: f32) {
  self.angular_velocity_deg_per_sec =
   angular_velocity_deg_per_sec.clamp(ETS2_RELATIVE_ANGULAR_VELOCITY_MIN, ETS2_RELATIVE_ANGULAR_VELOCITY_MAX);
 }

 fn set_auto_return_angular_velocity_deg_per_sec(&mut self, angular_velocity_deg_per_sec: f32) {
  self.auto_return_angular_velocity_deg_per_sec =
   angular_velocity_deg_per_sec.clamp(ETS2_RELATIVE_ANGULAR_VELOCITY_MIN, ETS2_RELATIVE_ANGULAR_VELOCITY_MAX);
 }

 fn set_accumulation_reset(&mut self, enabled: bool, timeout_secs: f32, now: Instant) {
  let was_enabled = self.accumulation_reset_enabled;
  self.accumulation_reset_enabled = enabled;
  self.accumulation_reset_timeout_secs = timeout_secs.clamp(
   ETS2_RELATIVE_ACCUMULATION_RESET_TIMEOUT_MIN,
   ETS2_RELATIVE_ACCUMULATION_RESET_TIMEOUT_MAX,
  );
  if enabled && !was_enabled {
   self.last_non_zero_input_at = Some(now);
  } else if !enabled {
   self.is_auto_returning = false;
   self.last_non_zero_input_at = None;
  }
 }

 fn reset(&mut self) {
  self.yaw_deg = 0.0;
  self.pitch_deg = 0.0;
  self.last_update_at = None;
  self.last_non_zero_input_at = None;
  self.is_auto_returning = false;
 }

 fn update(&mut self, frame: OutputFrame) -> OutputFrame {
  let now = Instant::now();
  let elapsed_secs = self
   .last_update_at
   .map(|last| now.duration_since(last).as_secs_f32().clamp(0.0, 0.1))
   .unwrap_or(0.0);
  self.last_update_at = Some(now);

  if !frame.active {
   self.reset();
   return OutputFrame::default();
  }

  let has_input = frame.look_yaw_norm != 0.0 || frame.look_pitch_norm != 0.0;

  if has_input {
   self.is_auto_returning = false;
   self.last_non_zero_input_at = Some(now);
   self.yaw_deg =
    (self.yaw_deg + frame.look_yaw_norm.clamp(-1.0, 1.0) * self.angular_velocity_deg_per_sec * elapsed_secs).clamp(-180.0, 180.0);
   self.pitch_deg =
    (self.pitch_deg + frame.look_pitch_norm.clamp(-1.0, 1.0) * self.angular_velocity_deg_per_sec * elapsed_secs).clamp(-180.0, 180.0);
  } else if self.is_auto_returning {
   let step = self.auto_return_angular_velocity_deg_per_sec * elapsed_secs;
   self.yaw_deg = if self.yaw_deg.abs() <= step {
    0.0
   } else {
    self.yaw_deg - self.yaw_deg.signum() * step
   };
   self.pitch_deg = if self.pitch_deg.abs() <= step {
    0.0
   } else {
    self.pitch_deg - self.pitch_deg.signum() * step
   };
   if self.yaw_deg == 0.0 && self.pitch_deg == 0.0 {
    self.is_auto_returning = false;
   }
  } else if self.accumulation_reset_enabled {
   if let Some(last_input_at) = self.last_non_zero_input_at {
    if now.duration_since(last_input_at).as_secs_f32() >= self.accumulation_reset_timeout_secs {
     self.is_auto_returning = true;
     self.last_non_zero_input_at = None;
    }
   }
  }

  OutputFrame {
   look_yaw_norm: self.yaw_deg / 180.0,
   look_pitch_norm: self.pitch_deg / 180.0,
   look_yaw_norm_raw: frame.look_yaw_norm_raw,
   look_pitch_norm_raw: frame.look_pitch_norm_raw,
   confidence: frame.confidence,
   active: frame.active,
  }
 }
}

fn consume_desired(shared: &Arc<Mutex<RuntimeShared>>) -> RuntimeDesired {
 let mut guard = shared.lock().expect("runtime state lock");
 let recalibration_requested = guard.request_recalibration;
 guard.request_recalibration = false;

 RuntimeDesired {
  input_source: guard.desired_input_source,
  vmc_osc_port: guard.desired_vmc_osc_port,
  unmf_z_key: guard.desired_unmf_z_key.clone(),
  unmf_z_topic_mode: guard.desired_unmf_z_topic_mode,
  unmf_z_connect: guard.desired_unmf_z_connect.clone(),
  vmc_osc_passthrough_enabled: guard.desired_vmc_osc_passthrough_enabled,
  vmc_osc_passthrough_mode: guard.desired_vmc_osc_passthrough_mode,
  vmc_osc_passthrough_targets: guard.desired_vmc_osc_passthrough_targets.clone(),
  output_backend: guard.desired_output_backend,
  output_send_filter: guard.desired_output_send_filter.clone(),
  output_enabled: guard.desired_output_enabled,
  output_clutch_engaged: guard.desired_output_clutch_engaged,
  yaw_pos_output_multiplier: guard.desired_yaw_pos_output_multiplier,
  yaw_neg_output_multiplier: guard.desired_yaw_neg_output_multiplier,
  pitch_pos_output_multiplier: guard.desired_pitch_pos_output_multiplier,
  pitch_neg_output_multiplier: guard.desired_pitch_neg_output_multiplier,
  yaw_pos_input_deadzone: guard.desired_yaw_pos_input_deadzone,
  yaw_neg_input_deadzone: guard.desired_yaw_neg_input_deadzone,
  pitch_pos_input_deadzone: guard.desired_pitch_pos_input_deadzone,
  pitch_neg_input_deadzone: guard.desired_pitch_neg_input_deadzone,
  yaw_pos_input_range_end: guard.desired_yaw_pos_input_range_end,
  yaw_neg_input_range_end: guard.desired_yaw_neg_input_range_end,
  pitch_pos_input_range_end: guard.desired_pitch_pos_input_range_end,
  pitch_neg_input_range_end: guard.desired_pitch_neg_input_range_end,
  yaw_pos_output_range_start: guard.desired_yaw_pos_output_range_start,
  yaw_neg_output_range_start: guard.desired_yaw_neg_output_range_start,
  pitch_pos_output_range_start: guard.desired_pitch_pos_output_range_start,
  pitch_neg_output_range_start: guard.desired_pitch_neg_output_range_start,
  ets2_relative_angular_velocity_deg_per_sec: guard.desired_ets2_relative_angular_velocity_deg_per_sec,
  ets2_relative_accumulation_reset_enabled: guard.desired_ets2_relative_accumulation_reset_enabled,
  ets2_relative_accumulation_reset_timeout_secs: guard.desired_ets2_relative_accumulation_reset_timeout_secs,
  ets2_relative_auto_return_angular_velocity_deg_per_sec: guard.desired_ets2_relative_auto_return_angular_velocity_deg_per_sec,
  invert_output_yaw: guard.desired_invert_output_yaw,
  invert_output_pitch: guard.desired_invert_output_pitch,
  spike_rejection_enabled: guard.desired_spike_rejection_enabled,
  output_easing_enabled: guard.desired_output_easing_enabled,
  output_easing_alpha: guard.desired_output_easing_alpha,
  paused: guard.desired_paused,
  recalibration_requested,
 }
}

fn refresh_snapshot_from_frame(
 shared: &Arc<Mutex<RuntimeShared>>,
 frame: OutputFrame,
 input_connected: bool,
 output_enabled: bool,
 output_clutch_engaged: bool,
 paused: bool,
 input_source: InputSource,
 output_backend: OutputBackendKind,
 output_filter: &OutputFilterSnapshot,
) {
 let mut guard = shared.lock().expect("runtime state lock");
 guard.snapshot.look_yaw_norm = frame.look_yaw_norm;
 guard.snapshot.look_pitch_norm = frame.look_pitch_norm;
 guard.snapshot.look_yaw_norm_raw = frame.look_yaw_norm_raw;
 guard.snapshot.look_pitch_norm_raw = frame.look_pitch_norm_raw;
 guard.snapshot.confidence = frame.confidence;
 guard.snapshot.active = frame.active;
 guard.snapshot.input_connected = input_connected;
 guard.snapshot.output_enabled = output_enabled;
 guard.snapshot.output_clutch_engaged = output_clutch_engaged;
 guard.snapshot.paused = paused;
 guard.snapshot.input_source = input_source;
 guard.snapshot.output_backend = output_backend;
 guard.snapshot.output_send_filter_mode = output_filter.mode;
 guard.snapshot.output_send_filter_process_names = output_filter.process_names.clone();
 guard.snapshot.output_send_filter_allowed = output_filter.allowed;
 guard.snapshot.output_send_filter_active_process = output_filter.active_process_name.clone();
 guard.snapshot.updated_at_ms = now_millis();
}

fn refresh_snapshot_metadata(
 shared: &Arc<Mutex<RuntimeShared>>,
 input_connected: bool,
 output_enabled: bool,
 output_clutch_engaged: bool,
 paused: bool,
 input_source: InputSource,
 output_backend: OutputBackendKind,
 output_filter: &OutputFilterSnapshot,
) {
 let mut guard = shared.lock().expect("runtime state lock");
 guard.snapshot.input_connected = input_connected;
 guard.snapshot.output_enabled = output_enabled;
 guard.snapshot.output_clutch_engaged = output_clutch_engaged;
 guard.snapshot.paused = paused;
 guard.snapshot.input_source = input_source;
 guard.snapshot.output_backend = output_backend;
 guard.snapshot.output_send_filter_mode = output_filter.mode;
 guard.snapshot.output_send_filter_process_names = output_filter.process_names.clone();
 guard.snapshot.output_send_filter_allowed = output_filter.allowed;
 guard.snapshot.output_send_filter_active_process = output_filter.active_process_name.clone();
 guard.snapshot.updated_at_ms = now_millis();
}

fn collect_output_filter_snapshot(output_layer: &OutputBackendLayer) -> OutputFilterSnapshot {
 let filter = output_layer.send_filter().clone();
 let status = output_layer.send_filter_status().unwrap_or_else(|_| SendFilterStatus {
  allowed: matches!(filter.mode, OutputSendFilterMode::Unrestricted),
  active_process_name: None,
 });

 OutputFilterSnapshot {
  mode: filter.mode,
  process_names: filter.process_names,
  allowed: status.allowed,
  active_process_name: status.active_process_name,
 }
}

fn persist_runtime_preferences_or_set_error(state: &RuntimeState) {
 if let Err(error) = persist_runtime_preferences(state) {
  set_snapshot_error(&state.shared, format!("settings persistence failed: {error}"));
 }
}

fn persist_session_settings_if_enabled_or_set_error(state: &RuntimeState) {
 if let Err(error) = persist_session_settings_if_enabled(state) {
  set_snapshot_error(&state.shared, format!("settings persistence failed: {error}"));
 }
}

fn persist_runtime_preferences(state: &RuntimeState) -> Result<(), String> {
 let (config_path, persist_session_settings, output_clutch_hotkey, output_clutch_hotkey_mode) = {
  let guard = state.shared.lock().expect("runtime state lock");
  (
   guard.config_path.clone(),
   guard.snapshot.persist_session_settings,
   guard.snapshot.output_clutch_hotkey.clone(),
   guard.snapshot.output_clutch_hotkey_mode,
  )
 };

 let mut config = AppConfig::load_or_default(&config_path).map_err(|error| format!("failed to load config for persistence: {error}"))?;
 config.runtime.persist_session_settings = persist_session_settings;
 config.runtime.hotkey_toggle = output_clutch_hotkey;
 config.runtime.clutch_hotkey_mode = output_clutch_hotkey_mode;
 config
  .save_to_path(&config_path)
  .map_err(|error| format!("failed to save config for persistence: {error}"))
}

fn persist_session_settings_if_enabled(state: &RuntimeState) -> Result<(), String> {
 let (
  config_path,
  persist_session_settings,
  input_source,
  vmc_osc_port,
  unmf_z_key,
  unmf_z_topic_mode,
  unmf_z_connect,
  vmc_osc_passthrough_enabled,
  vmc_osc_passthrough_mode,
  vmc_osc_passthrough_targets,
  output_backend,
  output_enabled,
  output_send_filter_mode,
  output_send_filter_process_names,
  yaw_pos_output_multiplier,
  yaw_neg_output_multiplier,
  pitch_pos_output_multiplier,
  pitch_neg_output_multiplier,
  yaw_pos_input_deadzone,
  yaw_neg_input_deadzone,
  pitch_pos_input_deadzone,
  pitch_neg_input_deadzone,
  yaw_pos_input_range_end,
  yaw_neg_input_range_end,
  pitch_pos_input_range_end,
  pitch_neg_input_range_end,
  yaw_pos_output_range_start,
  yaw_neg_output_range_start,
  pitch_pos_output_range_start,
  pitch_neg_output_range_start,
  ets2_relative_angular_velocity_deg_per_sec,
  ets2_relative_accumulation_reset_enabled,
  ets2_relative_accumulation_reset_timeout_secs,
  ets2_relative_auto_return_angular_velocity_deg_per_sec,
  invert_output_yaw,
  invert_output_pitch,
  spike_rejection_enabled,
  output_easing_enabled,
  output_easing_alpha,
 ) = {
  let guard = state.shared.lock().expect("runtime state lock");
  (
   guard.config_path.clone(),
   guard.snapshot.persist_session_settings,
   guard.snapshot.input_source,
   guard.snapshot.vmc_osc_port,
   guard.snapshot.unmf_z_key.clone(),
   guard.snapshot.unmf_z_topic_mode,
   guard.snapshot.unmf_z_connect.clone(),
   guard.snapshot.vmc_osc_passthrough_enabled,
   guard.snapshot.vmc_osc_passthrough_mode,
   guard.snapshot.vmc_osc_passthrough_targets.clone(),
   guard.snapshot.output_backend,
   guard.snapshot.output_enabled,
   guard.snapshot.output_send_filter_mode,
   guard.snapshot.output_send_filter_process_names.clone(),
   guard.snapshot.yaw_pos_output_multiplier,
   guard.snapshot.yaw_neg_output_multiplier,
   guard.snapshot.pitch_pos_output_multiplier,
   guard.snapshot.pitch_neg_output_multiplier,
   guard.snapshot.yaw_pos_input_deadzone,
   guard.snapshot.yaw_neg_input_deadzone,
   guard.snapshot.pitch_pos_input_deadzone,
   guard.snapshot.pitch_neg_input_deadzone,
   guard.snapshot.yaw_pos_input_range_end,
   guard.snapshot.yaw_neg_input_range_end,
   guard.snapshot.pitch_pos_input_range_end,
   guard.snapshot.pitch_neg_input_range_end,
   guard.snapshot.yaw_pos_output_range_start,
   guard.snapshot.yaw_neg_output_range_start,
   guard.snapshot.pitch_pos_output_range_start,
   guard.snapshot.pitch_neg_output_range_start,
   guard.snapshot.ets2_relative_angular_velocity_deg_per_sec,
   guard.snapshot.ets2_relative_accumulation_reset_enabled,
   guard.snapshot.ets2_relative_accumulation_reset_timeout_secs,
   guard.snapshot.ets2_relative_auto_return_angular_velocity_deg_per_sec,
   guard.snapshot.invert_output_yaw,
   guard.snapshot.invert_output_pitch,
   guard.snapshot.spike_rejection_enabled,
   guard.snapshot.output_easing_enabled,
   guard.snapshot.output_easing_alpha,
  )
 };

 if !persist_session_settings {
  return Ok(());
 }

 let mut config = AppConfig::load_or_default(&config_path).map_err(|error| format!("failed to load config for persistence: {error}"))?;
 config.input.source = input_source;
 config.input.vmc_osc_port = vmc_osc_port;
 config.input.unmf_z_key = normalize_unmf_z_key(&unmf_z_key);
 config.input.unmf_z_topic_mode = unmf_z_topic_mode;
 config.input.unmf_z_connect = unmf_z_connect;
 config.vmc_osc_passthrough.enabled = vmc_osc_passthrough_enabled;
 config.vmc_osc_passthrough.mode = vmc_osc_passthrough_mode;
 config.vmc_osc_passthrough.targets = vmc_osc_passthrough_targets;
 config.output.backend = output_backend;
 config.output.enabled = output_enabled;
 config.output.send_filter = OutputSendFilterConfig {
  mode: output_send_filter_mode,
  process_names: output_send_filter_process_names,
 };
 config.mapping.yaw_pos_output_multiplier = yaw_pos_output_multiplier.clamp(AXIS_OUTPUT_RANGE_MIN, AXIS_OUTPUT_RANGE_MAX);
 config.mapping.yaw_neg_output_multiplier = yaw_neg_output_multiplier.clamp(AXIS_OUTPUT_RANGE_MIN, AXIS_OUTPUT_RANGE_MAX);
 config.mapping.pitch_pos_output_multiplier = pitch_pos_output_multiplier.clamp(AXIS_OUTPUT_RANGE_MIN, AXIS_OUTPUT_RANGE_MAX);
 config.mapping.pitch_neg_output_multiplier = pitch_neg_output_multiplier.clamp(AXIS_OUTPUT_RANGE_MIN, AXIS_OUTPUT_RANGE_MAX);
 config.mapping.yaw_pos_input_deadzone = yaw_pos_input_deadzone.clamp(AXIS_INPUT_DEADZONE_MIN, AXIS_INPUT_DEADZONE_MAX);
 config.mapping.yaw_neg_input_deadzone = yaw_neg_input_deadzone.clamp(AXIS_INPUT_DEADZONE_MIN, AXIS_INPUT_DEADZONE_MAX);
 config.mapping.pitch_pos_input_deadzone = pitch_pos_input_deadzone.clamp(AXIS_INPUT_DEADZONE_MIN, AXIS_INPUT_DEADZONE_MAX);
 config.mapping.pitch_neg_input_deadzone = pitch_neg_input_deadzone.clamp(AXIS_INPUT_DEADZONE_MIN, AXIS_INPUT_DEADZONE_MAX);
 config.mapping.yaw_pos_input_range_end = yaw_pos_input_range_end.clamp(AXIS_INPUT_DEADZONE_MIN, AXIS_INPUT_DEADZONE_MAX);
 config.mapping.yaw_neg_input_range_end = yaw_neg_input_range_end.clamp(AXIS_INPUT_DEADZONE_MIN, AXIS_INPUT_DEADZONE_MAX);
 config.mapping.pitch_pos_input_range_end = pitch_pos_input_range_end.clamp(AXIS_INPUT_DEADZONE_MIN, AXIS_INPUT_DEADZONE_MAX);
 config.mapping.pitch_neg_input_range_end = pitch_neg_input_range_end.clamp(AXIS_INPUT_DEADZONE_MIN, AXIS_INPUT_DEADZONE_MAX);
 config.mapping.yaw_pos_output_range_start = yaw_pos_output_range_start.clamp(AXIS_OUTPUT_RANGE_MIN, AXIS_OUTPUT_RANGE_MAX);
 config.mapping.yaw_neg_output_range_start = yaw_neg_output_range_start.clamp(AXIS_OUTPUT_RANGE_MIN, AXIS_OUTPUT_RANGE_MAX);
 config.mapping.pitch_pos_output_range_start = pitch_pos_output_range_start.clamp(AXIS_OUTPUT_RANGE_MIN, AXIS_OUTPUT_RANGE_MAX);
 config.mapping.pitch_neg_output_range_start = pitch_neg_output_range_start.clamp(AXIS_OUTPUT_RANGE_MIN, AXIS_OUTPUT_RANGE_MAX);
 config.mapping.ets2_relative_angular_velocity_deg_per_sec =
  ets2_relative_angular_velocity_deg_per_sec.clamp(ETS2_RELATIVE_ANGULAR_VELOCITY_MIN, ETS2_RELATIVE_ANGULAR_VELOCITY_MAX);
 config.mapping.ets2_relative_accumulation_reset_enabled = ets2_relative_accumulation_reset_enabled;
 config.mapping.ets2_relative_accumulation_reset_timeout_secs = ets2_relative_accumulation_reset_timeout_secs.clamp(
  ETS2_RELATIVE_ACCUMULATION_RESET_TIMEOUT_MIN,
  ETS2_RELATIVE_ACCUMULATION_RESET_TIMEOUT_MAX,
 );
 config.mapping.ets2_relative_auto_return_angular_velocity_deg_per_sec =
  ets2_relative_auto_return_angular_velocity_deg_per_sec.clamp(ETS2_RELATIVE_ANGULAR_VELOCITY_MIN, ETS2_RELATIVE_ANGULAR_VELOCITY_MAX);
 config.mapping.invert_output_yaw = invert_output_yaw;
 config.mapping.invert_output_pitch = invert_output_pitch;
 config.input_filter.spike_rejection_enabled = spike_rejection_enabled;
 config.mapping.output_easing_enabled = output_easing_enabled;
 config.mapping.smoothing_alpha = output_easing_alpha.clamp(OUTPUT_EASING_ALPHA_MIN, OUTPUT_EASING_ALPHA_MAX);
 config
  .save_to_path(&config_path)
  .map_err(|error| format!("failed to save config for persistence: {error}"))
}

fn set_snapshot_error(shared: &Arc<Mutex<RuntimeShared>>, message: String) {
 let mut guard = shared.lock().expect("runtime state lock");
 guard.snapshot.last_error = Some(message);
 guard.snapshot.updated_at_ms = now_millis();
}

fn clear_snapshot_error(shared: &Arc<Mutex<RuntimeShared>>) {
 let mut guard = shared.lock().expect("runtime state lock");
 guard.snapshot.last_error = None;
 guard.snapshot.updated_at_ms = now_millis();
}

fn now_millis() -> u64 {
 SystemTime::now()
  .duration_since(UNIX_EPOCH)
  .map(|duration| duration.as_millis() as u64)
  .unwrap_or(0)
}

fn sanitize_passthrough_targets(targets: Vec<String>) -> Result<Vec<String>, String> {
 let mut normalized = Vec::new();
 let mut seen = HashSet::new();

 for raw in targets {
  let trimmed = raw.trim();
  if trimmed.is_empty() {
   continue;
  }

  let (host, port) = parse_passthrough_target(trimmed)
   .ok_or_else(|| format!("invalid passthrough target `{trimmed}` (expected host:port with port 1-65535)"))?;
  let formatted = format_passthrough_target(&host, port);

  if seen.insert(formatted.to_ascii_lowercase()) {
   normalized.push(formatted);
  }
 }

 Ok(normalized)
}

fn parse_passthrough_target(raw: &str) -> Option<(String, u16)> {
 let text = raw.trim();
 if text.is_empty() {
  return None;
 }

 if let Some(rest) = text.strip_prefix('[') {
  let end = rest.find(']')?;
  let host = rest[..end].trim().to_ascii_lowercase();
  if host.is_empty() {
   return None;
  }

  let port_text = rest[end + 1..].strip_prefix(':')?.trim();
  if port_text.is_empty() || port_text.contains(':') {
   return None;
  }

  let port = port_text.parse::<u16>().ok()?;
  if port == 0 {
   return None;
  }

  return Some((host, port));
 }

 let mut parts = text.rsplitn(2, ':');
 let port_text = parts.next()?.trim();
 let host = parts.next()?.trim().to_ascii_lowercase();
 if host.is_empty() || host.contains(':') {
  return None;
 }

 let port = port_text.parse::<u16>().ok()?;
 if port == 0 {
  return None;
 }

 Some((host, port))
}

fn format_passthrough_target(host: &str, port: u16) -> String {
 if host.contains(':') {
  format!("[{host}]:{port}")
 } else {
  format!("{host}:{port}")
 }
}

fn sanitize_input_range(start: f32, end: f32) -> (f32, f32) {
 let start = start.clamp(AXIS_INPUT_DEADZONE_MIN, AXIS_INPUT_DEADZONE_MAX);
 let end = end.clamp(AXIS_INPUT_DEADZONE_MIN, AXIS_INPUT_DEADZONE_MAX);
 if start <= end {
  (start, end)
 } else {
  (end, start)
 }
}

fn sanitize_output_range(start: f32, end: f32) -> (f32, f32) {
 let start = start.clamp(AXIS_OUTPUT_RANGE_MIN, AXIS_OUTPUT_RANGE_MAX);
 let end = end.clamp(AXIS_OUTPUT_RANGE_MIN, AXIS_OUTPUT_RANGE_MAX);
 if start <= end {
  (start, end)
 } else {
  (end, start)
 }
}

fn sanitize_process_names(process_names: Vec<String>) -> Vec<String> {
 let mut normalized = process_names
  .iter()
  .filter_map(|name| normalize_process_name(name))
  .collect::<Vec<_>>();
 normalized.sort();
 normalized.dedup();
 normalized
}

fn normalize_process_name(name: &str) -> Option<String> {
 let trimmed = name.trim();
 if trimmed.is_empty() {
  return None;
 }

 let normalized_path = trimmed.replace('/', "\\");
 let file_name = normalized_path.rsplit('\\').next().unwrap_or(trimmed).trim();
 if file_name.is_empty() {
  return None;
 }

 Some(file_name.to_ascii_lowercase())
}

fn build_calibration(config: &AppConfig) -> NeutralPoseCalibration {
 match config.calibration.offsets() {
  Some(offsets) => NeutralPoseCalibration::from_offsets(config.calibration.enabled, offsets),
  None => NeutralPoseCalibration::new(config.calibration.enabled),
 }
}

fn build_output_frame(frame: TrackingFrame, mapping: &MappingConfig, input_source: InputSource) -> OutputFrame {
 let blend_preset = match mapping.head_eye_blend_preset {
  MappingBlendPreset::Custom => HeadEyeBlendPreset::Custom,
  MappingBlendPreset::Balanced => HeadEyeBlendPreset::Balanced,
  MappingBlendPreset::EyeDominant => HeadEyeBlendPreset::EyeDominant,
  MappingBlendPreset::HeadDominant => HeadEyeBlendPreset::HeadDominant,
 };
 let (yaw_mix, pitch_mix) = resolve_head_eye_mix(blend_preset, mapping.eye_head_mix_yaw, mapping.eye_head_mix_pitch);

 let (eye_yaw_deg, eye_pitch_deg, head_yaw_deg, head_pitch_deg) = match input_source {
  InputSource::IfacialmocapUdp | InputSource::IfacialmocapTcp => {
   // iFacialMocap reports horizontal/vertical in an axis order opposite to our internal yaw/pitch labels.
   (frame.eye_pitch_deg, frame.eye_yaw_deg, frame.head_pitch_deg, frame.head_yaw_deg)
  },
  InputSource::VmcOsc | InputSource::UnmfZ => (frame.eye_yaw_deg, -frame.eye_pitch_deg, frame.head_yaw_deg, -frame.head_pitch_deg),
 };

 let mixed_yaw = mix_eye_and_head(eye_yaw_deg, head_yaw_deg, yaw_mix);
 let mixed_pitch = mix_eye_and_head(eye_pitch_deg, head_pitch_deg, pitch_mix);
 let response_curve = match mapping.response_curve_preset {
  MappingCurvePreset::Linear => ResponseCurvePreset::Linear,
  MappingCurvePreset::Smooth => ResponseCurvePreset::Smooth,
  MappingCurvePreset::Aggressive => ResponseCurvePreset::Aggressive,
 };

 let yaw_settings = AxisMappingSettings {
  sensitivity: mapping.yaw_sensitivity,
  deadzone: mapping.deadzone_percent,
  max_input_angle_deg: 35.0,
  response_curve,
 };
 let pitch_settings = AxisMappingSettings {
  sensitivity: mapping.pitch_sensitivity,
  deadzone: mapping.deadzone_percent,
  max_input_angle_deg: 25.0,
  response_curve,
 };

 let yaw_invert = if mapping.invert_output_yaw { -1.0_f32 } else { 1.0_f32 };
 let pitch_invert = if mapping.invert_output_pitch { -1.0_f32 } else { 1.0_f32 };
 let yaw_raw = map_angle_to_normalized(mixed_yaw * yaw_invert, yaw_settings);
 let pitch_raw = map_angle_to_normalized(mixed_pitch * pitch_invert, pitch_settings);

 OutputFrame {
  look_yaw_norm: map_directional_axis(
   yaw_raw,
   mapping.yaw_pos_input_deadzone,
   mapping.yaw_pos_input_range_end,
   mapping.yaw_pos_output_range_start,
   mapping.yaw_pos_output_multiplier,
   mapping.yaw_neg_input_deadzone,
   mapping.yaw_neg_input_range_end,
   mapping.yaw_neg_output_range_start,
   mapping.yaw_neg_output_multiplier,
  ),
  look_pitch_norm: map_directional_axis(
   pitch_raw,
   mapping.pitch_pos_input_deadzone,
   mapping.pitch_pos_input_range_end,
   mapping.pitch_pos_output_range_start,
   mapping.pitch_pos_output_multiplier,
   mapping.pitch_neg_input_deadzone,
   mapping.pitch_neg_input_range_end,
   mapping.pitch_neg_output_range_start,
   mapping.pitch_neg_output_multiplier,
  ),
  look_yaw_norm_raw: yaw_raw,
  look_pitch_norm_raw: pitch_raw,
  confidence: frame.confidence,
  active: frame.active,
 }
}

fn map_directional_axis(
 value: f32,
 pos_input_start: f32,
 pos_input_end: f32,
 pos_output_start: f32,
 pos_output_end: f32,
 neg_input_start: f32,
 neg_input_end: f32,
 neg_output_start: f32,
 neg_output_end: f32,
) -> f32 {
 let value = value.clamp(-1.0, 1.0);
 if value > 0.0 {
  project_axis_magnitude(value, pos_input_start, pos_input_end, pos_output_start, pos_output_end)
 } else if value < 0.0 {
  -project_axis_magnitude(value.abs(), neg_input_start, neg_input_end, neg_output_start, neg_output_end)
 } else {
  0.0
 }
}

fn project_axis_magnitude(value: f32, input_start: f32, input_end: f32, output_start: f32, output_end: f32) -> f32 {
 let (input_start, input_end) = sanitize_input_range(input_start, input_end);
 if value < input_start || value > input_end || (input_end - input_start).abs() <= f32::EPSILON {
  return 0.0;
 }

 let (output_start, output_end) = sanitize_output_range(output_start, output_end);
 let t = ((value - input_start) / (input_end - input_start)).clamp(0.0, 1.0);
 output_start + (output_end - output_start) * t
}

#[cfg(test)]
mod tests {
 use super::*;

 fn active_frame(yaw: f32, pitch: f32) -> OutputFrame {
  OutputFrame {
   look_yaw_norm: yaw,
   look_pitch_norm: pitch,
   look_yaw_norm_raw: yaw,
   look_pitch_norm_raw: pitch,
   confidence: 1.0,
   active: true,
  }
 }

 fn tracking_frame(yaw: f32, pitch: f32) -> TrackingFrame {
  TrackingFrame::from_raw(unvet_core::model::RawTrackingFrame {
   timestamp_ms: 0,
   head_yaw_deg: yaw,
   head_pitch_deg: pitch,
   head_roll_deg: 0.0,
   eye_yaw_deg: Some(yaw),
   eye_pitch_deg: Some(pitch),
   left_eye_yaw_deg: Some(yaw),
   left_eye_pitch_deg: Some(pitch),
   right_eye_yaw_deg: Some(yaw),
   right_eye_pitch_deg: Some(pitch),
   reported_confidence: Some(1.0),
   reported_active: Some(true),
  })
 }

 #[test]
 fn default_clutch_shortcut_parses_as_global_shortcut() {
  assert!(parse_global_shortcut("Ctrl+Shift+F12").is_ok());
 }

 #[test]
 fn unmf_z_connect_normalization_preserves_auto_and_validates_ip_port() {
  assert_eq!(normalize_unmf_z_connect(None).unwrap(), None);
  assert_eq!(normalize_unmf_z_connect(Some("  ")).unwrap(), None);
  assert_eq!(
   normalize_unmf_z_connect(Some("192.168.1.20:47447")).unwrap(),
   Some("192.168.1.20:47447".to_owned())
  );
  assert!(normalize_unmf_z_connect(Some("192.168.1.20")).is_err());
 }

 #[test]
 fn vmc_family_pitch_is_flipped_for_output_mapping() {
  let mut mapping = MappingConfig::default();
  mapping.response_curve_preset = MappingCurvePreset::Linear;
  mapping.deadzone_percent = 0.0;

  let vmc = build_output_frame(tracking_frame(10.0, -10.0), &mapping, InputSource::VmcOsc);
  let unmf_z = build_output_frame(tracking_frame(10.0, -10.0), &mapping, InputSource::UnmfZ);

  assert!(vmc.look_yaw_norm > 0.0);
  assert!(unmf_z.look_yaw_norm > 0.0);
  assert!(vmc.look_pitch_norm > 0.0);
  assert!(unmf_z.look_pitch_norm > 0.0);
 }

 #[test]
 fn ets2_relative_auto_return_moves_toward_center_smoothly() {
  const SIMULATED_TIME_ELAPSED: Duration = Duration::from_millis(100);
  let now = Instant::now();
  let mut mapper = Ets2RelativeMapper::new(120.0);
  mapper.set_accumulation_reset(true, 0.05, now);
  mapper.yaw_deg = 60.0;
  mapper.pitch_deg = -30.0;
  mapper.last_update_at = Some(now - SIMULATED_TIME_ELAPSED);
  mapper.last_non_zero_input_at = Some(now - SIMULATED_TIME_ELAPSED);

  let first_idle = mapper.update(active_frame(0.0, 0.0));
  assert_eq!(first_idle.look_yaw_norm, 60.0 / 180.0);
  assert_eq!(first_idle.look_pitch_norm, -30.0 / 180.0);
  assert!(mapper.is_auto_returning);

  mapper.last_update_at = Some(Instant::now() - SIMULATED_TIME_ELAPSED);
  let returning = mapper.update(active_frame(0.0, 0.0));
  assert!(returning.look_yaw_norm > 0.0);
  assert!(returning.look_yaw_norm < 60.0 / 180.0);
  assert!(returning.look_pitch_norm < 0.0);
  assert!(returning.look_pitch_norm > -30.0 / 180.0);
 }

 #[test]
 fn ets2_relative_auto_return_is_cancelled_by_input() {
  const SIMULATED_TIME_ELAPSED: Duration = Duration::from_millis(100);
  let now = Instant::now();
  let mut mapper = Ets2RelativeMapper::new(120.0);
  mapper.set_accumulation_reset(true, 0.05, now);
  mapper.yaw_deg = 30.0;
  mapper.is_auto_returning = true;
  mapper.last_update_at = Some(now - SIMULATED_TIME_ELAPSED);

  let output = mapper.update(active_frame(0.5, 0.0));

  assert!(!mapper.is_auto_returning);
  assert!(mapper.last_non_zero_input_at.is_some());
  assert!(output.look_yaw_norm > 30.0 / 180.0);
 }

 #[test]
 fn enabling_auto_return_starts_a_fresh_delay() {
  const SIMULATED_TIME_ELAPSED: Duration = Duration::from_millis(100);
  let now = Instant::now();
  let mut mapper = Ets2RelativeMapper::new(120.0);
  mapper.yaw_deg = 30.0;
  mapper.last_update_at = Some(now - SIMULATED_TIME_ELAPSED);

  mapper.set_accumulation_reset(true, 1.5, now);
  let output = mapper.update(active_frame(0.0, 0.0));

  assert_eq!(output.look_yaw_norm, 30.0 / 180.0);
  assert!(!mapper.is_auto_returning);
 }

 #[test]
 fn ets2_relative_auto_return_uses_dedicated_angular_velocity() {
  // Regular speed is 240 deg/sec (i.e. fast head-shake), auto-return is 30 deg/sec.
  // After 100 ms the yaw must move by ~3 deg (using auto-return velocity), not ~24 deg
  // (which would be the case if the regular velocity were used).
  const SIMULATED_TIME_ELAPSED: Duration = Duration::from_millis(100);
  let now = Instant::now();
  let mut mapper = Ets2RelativeMapper::new(240.0);
  mapper.set_auto_return_angular_velocity_deg_per_sec(30.0);
  mapper.set_accumulation_reset(true, 0.05, now);
  mapper.yaw_deg = 60.0;
  mapper.last_update_at = Some(now - SIMULATED_TIME_ELAPSED);
  mapper.last_non_zero_input_at = Some(now - SIMULATED_TIME_ELAPSED);

  // First idle frame: timeout elapses, auto-return engages but no movement yet.
  let _ = mapper.update(active_frame(0.0, 0.0));
  assert!(mapper.is_auto_returning);
  assert_eq!(mapper.yaw_deg, 60.0);

  // Next idle frame: yaw moves by auto-return velocity * elapsed (~3 deg).
  mapper.last_update_at = Some(Instant::now() - SIMULATED_TIME_ELAPSED);
  let _ = mapper.update(active_frame(0.0, 0.0));
  let delta = 60.0 - mapper.yaw_deg;
  assert!(
   (delta - 3.0).abs() < 0.5,
   "expected ~3 deg auto-return step (30 deg/sec * 0.1 s), got {delta}"
  );
  // Sanity: must not have used the regular 240 deg/sec velocity.
  assert!(delta < 12.0, "auto-return must not use the regular angular velocity");
 }
}
