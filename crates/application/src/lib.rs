//! UI-independent UNVET runtime. All hosts share the same mapping and save policy.
pub mod guide;
mod lifecycle;
pub mod startup;
#[cfg(windows)]
pub fn trackir_active() -> Result<bool, String> {
 list_running_process_names()
  .map(|names| names.iter().any(|name| name.eq_ignore_ascii_case("TrackIR.exe")))
  .map_err(|e| e.to_string())
}
pub use lifecycle::{Runtime, Session};
use std::{
 collections::HashSet,
 path::PathBuf,
 sync::{Arc, Mutex},
 thread,
 time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};

use serde::{Deserialize, Serialize};
use unvet_config::{
 AppConfig, Blend, BlendReading, ClutchHotkeyMode, InputConfig, InputSource, MappingConfig, OutputBackendKind, OutputSendFilterConfig,
 OutputSendFilterMode, UnmfZTopicMode, VmcOscPassthroughConfig, VmcOscPassthroughMode,
};
use unvet_core::{
 calibration::NeutralPoseCalibration,
 filter::{OutputFrameSmoother, TrackingFrameStabilizer},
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

 fn connect(&mut self, loopback: bool) -> AppResult<()> {
  match self {
   Self::IfacialMocap(receiver) => receiver.connect(),
   Self::UnmfZ(receiver) if loopback => receiver.connect_loopback(),
   Self::UnmfZ(receiver) => receiver.connect(),
   Self::VmcOsc(receiver) if loopback => receiver.bind(std::net::Ipv4Addr::LOCALHOST),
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

 fn input_live(&self, last: Instant) -> bool {
  match self {
   Self::UnmfZ(r) => r.received_within(INPUT_LIVE_TIMEOUT),
   _ => self.is_active() && last.elapsed() < INPUT_LIVE_TIMEOUT,
  }
 }
 /// Whether anything arrived at all. Only meaningful with an idle diagnostic.
 fn wait_reason(&self) -> InputWait {
  let arrived = match self {
   Self::IfacialMocap(r) => r.stats().frames_dropped > 0,
   Self::UnmfZ(r) => r.stats().messages_received > 0,
   Self::VmcOsc(r) => r.stats().udp_packets_received > 0,
  };
  if arrived { InputWait::Unusable } else { InputWait::Silent }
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
     return Some(format!("UNLink motion frames were received but ignored: {error}"));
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
     .unwrap_or_else(|| "local UNLink".to_owned());
    if stats.messages_received > 0 {
     return Some(format!(
      "UNLink motion frames received on {subscribe_key}, waiting for a usable head pose to combine with partial tracking data"
     ));
    }

    Some(format!(
     "no UNLink motion frames received yet on {subscribe_key} via {connection}; verify the connection, publisher key, and topic mode"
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
 // Keep the raw loopback port available to the explicitly isolated replay only.
 options.connect_address = config.unmf_z_connect.as_deref().map(str::trim).filter(|s| !s.is_empty()).map(str::to_owned);
 options
}

pub fn normalize_unmf_z_key(key: &str) -> String {
 let trimmed = key.trim().trim_end_matches('/');
 if trimmed.is_empty() {
  "un-motion/frame".to_owned()
 } else {
  trimmed.to_owned()
 }
}

pub fn normalize_unmf_z_connect(connect: Option<&str>) -> Result<Option<String>, String> {
 let Some(address) = connect.map(str::trim).filter(|value| !value.is_empty()) else {
  return Ok(None);
 };
 address
  .parse::<std::net::SocketAddr>()
  .map(|a| (!(a.ip().is_loopback() && a.port() != 0)).then(|| address.to_owned()))
  .map_err(|_| "Legacy endpoint must be an IP:port address".to_owned())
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

/// The state before the first usable frame.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum InputWait {
 /// Nothing arrived.
 Silent,
 /// Something arrived, but no head pose could be read from it.
 Unusable,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RuntimeSnapshot {
 pub offer_driving: bool,
 pub guide: Option<guide::Preview>,
 /// Active calibration, independent of the proposed center in the guide.
 #[serde(skip)]
 pub active_center: Option<[f32; 2]>,
 #[serde(skip)]
 pub can_undo_center: bool,
 pub blend: Blend,
 pub blend_reading: Option<BlendReading>,
 #[serde(skip)]
 pub last_stream: Option<String>,
 pub input_connected: bool,
 pub output_enabled: bool,
 pub output_clutch_engaged: bool,
 pub output_clutch_hotkey: String,
 pub output_clutch_hotkey_mode: ClutchHotkeyMode,
 pub persist_session_settings: bool,
 pub paused: bool,
 pub input_source: InputSource,
 pub vmc_osc_port: u16,
 pub unmf_z_key: String,
 pub unmf_z_topic_mode: UnmfZTopicMode,
 pub unmf_z_connect: Option<String>,
 pub vmc_osc_passthrough_enabled: bool,
 pub vmc_osc_passthrough_mode: VmcOscPassthroughMode,
 pub vmc_osc_passthrough_targets: Vec<String>,
 pub output_backend: OutputBackendKind,
 pub output_send_filter_mode: OutputSendFilterMode,
 pub output_send_filter_process_names: Vec<String>,
 pub output_send_filter_allowed: bool,
 pub output_send_filter_active_process: Option<String>,
 pub yaw_pos_output_multiplier: f32,
 pub yaw_neg_output_multiplier: f32,
 pub pitch_pos_output_multiplier: f32,
 pub pitch_neg_output_multiplier: f32,
 pub yaw_pos_input_deadzone: f32,
 pub yaw_neg_input_deadzone: f32,
 pub pitch_pos_input_deadzone: f32,
 pub pitch_neg_input_deadzone: f32,
 pub yaw_pos_input_range_end: f32,
 pub yaw_neg_input_range_end: f32,
 pub pitch_pos_input_range_end: f32,
 pub pitch_neg_input_range_end: f32,
 pub yaw_pos_output_range_start: f32,
 pub yaw_neg_output_range_start: f32,
 pub pitch_pos_output_range_start: f32,
 pub pitch_neg_output_range_start: f32,
 pub ets2_relative_angular_velocity_deg_per_sec: f32,
 pub ets2_relative_accumulation_reset_enabled: bool,
 pub ets2_relative_accumulation_reset_timeout_secs: f32,
 pub ets2_relative_auto_return_angular_velocity_deg_per_sec: f32,
 pub invert_output_yaw: bool,
 pub invert_output_pitch: bool,
 pub spike_rejection_enabled: bool,
 pub output_easing_enabled: bool,
 pub output_easing_alpha: f32,
 pub look_yaw_norm: f32,
 pub look_pitch_norm: f32,
 pub look_yaw_norm_raw: f32,
 pub look_pitch_norm_raw: f32,
 pub confidence: f32,
 pub active: bool,
 pub last_error: Option<String>,
 /// Why no tracking arrives yet. Waiting is not a failure, so each view words it itself.
 #[serde(skip)]
 pub waiting: Option<InputWait>,
 pub updated_at_ms: u64,
 pub config_upgrade_pending: bool,
}

impl RuntimeSnapshot {
 fn from_config(config: &AppConfig, config_upgrade_pending: bool) -> Self {
  Self {
   blend: config.effective_mapping().blend(),
   blend_reading: None,
   offer_driving: false,
   guide: None,
   active_center: active_center(&build_calibration(config)),
   can_undo_center: false,
   last_stream: None,
   input_connected: false,
   output_enabled: config.output.enabled,
   output_clutch_engaged: true,
   output_clutch_hotkey: config.runtime.hotkey_toggle.clone(),
   output_clutch_hotkey_mode: config.runtime.clutch_hotkey_mode,
   persist_session_settings: config.runtime.persist_session_settings,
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
   waiting: None,
   updated_at_ms: now_millis(),
   config_upgrade_pending,
  }
 }
}

#[derive(Debug)]
struct RuntimeShared {
 live_tuning: bool,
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
 guide_action: Option<guide::Action>,
 request_recalibration: bool,
 snapshot: RuntimeSnapshot,
}

#[derive(Clone)]
pub struct RuntimeState {
 shared: Arc<Mutex<RuntimeShared>>,
}

impl RuntimeState {
 /// Select before startup. Other hosts keep the original reset-on-change policy.
 pub fn with_live_tuning(self) -> Self {
  self.shared.lock().expect("runtime state lock").live_tuning = true;
  self
 }

 pub fn new(config: &AppConfig, config_path: PathBuf, config_upgrade_pending: bool) -> Self {
  let mut snapshot = RuntimeSnapshot::from_config(config, config_upgrade_pending);
  snapshot.offer_driving = guide::eligible(config, &config_path);
  Self {
   shared: Arc::new(Mutex::new(RuntimeShared {
    live_tuning: false,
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
    guide_action: None,
    request_recalibration: false,
    snapshot,
   })),
  }
 }
}

#[derive(Debug, Clone)]
struct RuntimeDesired {
 blend: Blend,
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
 guide_action: Option<guide::Action>,
 recalibration_requested: bool,
}

#[derive(Debug, Clone)]
struct OutputFilterSnapshot {
 mode: OutputSendFilterMode,
 process_names: Vec<String>,
 allowed: bool,
 active_process_name: Option<String>,
}

pub fn get_runtime_snapshot(state: &RuntimeState) -> RuntimeSnapshot {
 let guard = state.shared.lock().expect("runtime state lock");
 guard.snapshot.clone()
}

pub fn set_output_enabled(enabled: bool, state: &RuntimeState) {
 let mut guard = state.shared.lock().expect("runtime state lock");
 guard.desired_output_enabled = enabled;
 guard.snapshot.output_enabled = enabled;
 guard.snapshot.updated_at_ms = now_millis();
 drop(guard);
 persist_session_settings_if_enabled_or_set_error(state);
}

pub fn set_output_clutch(engaged: bool, state: &RuntimeState) {
 let mut guard = state.shared.lock().expect("runtime state lock");
 guard.desired_output_clutch_engaged = engaged;
 guard.snapshot.output_clutch_engaged = engaged;
 guard.snapshot.updated_at_ms = now_millis();
}

pub fn set_output_clutch_hotkey(normalized: &str, state: &RuntimeState) {
 let mut guard = state.shared.lock().expect("runtime state lock");
 guard.snapshot.output_clutch_hotkey = normalized.to_owned();
 guard.snapshot.updated_at_ms = now_millis();
 drop(guard);
 persist_runtime_preferences_or_set_error(state);
}

pub fn set_output_clutch_hotkey_mode(mode: ClutchHotkeyMode, state: &RuntimeState) {
 let mut guard = state.shared.lock().expect("runtime state lock");
 guard.snapshot.output_clutch_hotkey_mode = mode;
 guard.snapshot.updated_at_ms = now_millis();
 drop(guard);
 persist_runtime_preferences_or_set_error(state);
}

pub fn set_persist_session_settings(enabled: bool, state: &RuntimeState) {
 let mut guard = state.shared.lock().expect("runtime state lock");
 guard.desired_persist_session_settings = enabled;
 guard.snapshot.persist_session_settings = enabled;
 guard.snapshot.updated_at_ms = now_millis();
 drop(guard);

 persist_runtime_preferences_or_set_error(state);
 if enabled {
  persist_session_settings_if_enabled_or_set_error(state);
 }
}

pub fn set_output_axis_ranges(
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
 state: &RuntimeState,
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

 persist_session_settings_if_enabled_or_set_error(state);
}

pub fn set_ets2_relative_angular_velocity(angular_velocity_deg_per_sec: f32, state: &RuntimeState) {
 let clamped_velocity = angular_velocity_deg_per_sec.clamp(ETS2_RELATIVE_ANGULAR_VELOCITY_MIN, ETS2_RELATIVE_ANGULAR_VELOCITY_MAX);

 let mut guard = state.shared.lock().expect("runtime state lock");
 guard.desired_ets2_relative_angular_velocity_deg_per_sec = clamped_velocity;
 guard.snapshot.ets2_relative_angular_velocity_deg_per_sec = clamped_velocity;
 guard.snapshot.updated_at_ms = now_millis();
 drop(guard);

 persist_session_settings_if_enabled_or_set_error(state);
}

pub fn set_ets2_relative_auto_return_angular_velocity(angular_velocity_deg_per_sec: f32, state: &RuntimeState) {
 let clamped_velocity = angular_velocity_deg_per_sec.clamp(ETS2_RELATIVE_ANGULAR_VELOCITY_MIN, ETS2_RELATIVE_ANGULAR_VELOCITY_MAX);

 let mut guard = state.shared.lock().expect("runtime state lock");
 guard.desired_ets2_relative_auto_return_angular_velocity_deg_per_sec = clamped_velocity;
 guard.snapshot.ets2_relative_auto_return_angular_velocity_deg_per_sec = clamped_velocity;
 guard.snapshot.updated_at_ms = now_millis();
 drop(guard);

 persist_session_settings_if_enabled_or_set_error(state);
}

pub fn set_ets2_relative_accumulation_reset(enabled: bool, timeout_secs: f32, state: &RuntimeState) {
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

 persist_session_settings_if_enabled_or_set_error(state);
}

pub fn set_blend(blend: Blend, state: &RuntimeState) -> Result<(), String> {
 apply_blend(blend, state)
}

fn apply_blend(blend: Blend, state: &RuntimeState) -> Result<(), String> {
 if !blend.valid() {
  return Err("Invalid head/eye gains or driving parameters".into());
 }
 let path = {
  let guard = state.shared.lock().expect("runtime state lock");
  guard.snapshot.persist_session_settings.then(|| guard.config_path.clone())
 };
 if let Some(path) = path {
  let (mut config, original) = startup::read(&path).map_err(|e| e.to_string())?;
  config.effective_mapping_mut().independent_blend = Some(blend);
  startup::save(&path, original.as_deref(), &config).map_err(|e| e.to_string())?;
 }
 let mut guard = state.shared.lock().expect("runtime state lock");
 guard.snapshot.blend = blend;
 guard.snapshot.updated_at_ms = now_millis();
 Ok(())
}

pub fn set_output_axis_inversion(invert_yaw: bool, invert_pitch: bool, state: &RuntimeState) {
 let mut guard = state.shared.lock().expect("runtime state lock");
 guard.desired_invert_output_yaw = invert_yaw;
 guard.desired_invert_output_pitch = invert_pitch;
 guard.snapshot.invert_output_yaw = invert_yaw;
 guard.snapshot.invert_output_pitch = invert_pitch;
 guard.snapshot.updated_at_ms = now_millis();
 drop(guard);

 persist_session_settings_if_enabled_or_set_error(state);
}

pub fn resolve_v2_pitch_migration(invert: bool, state: &RuntimeState) -> Result<(), String> {
 let mut guard = state.shared.lock().expect("runtime state lock");
 if !guard.snapshot.config_upgrade_pending {
  return Ok(());
 }
 let current = guard.snapshot.invert_output_pitch;
 if let Err(e) = startup::migrate(&guard.config_path, current, invert) {
  let message = format!("failed to save v2 migration decision: {e}");
  guard.snapshot.last_error = Some(message.clone());
  return Err(message);
 }
 guard.desired_invert_output_pitch = current ^ invert;
 guard.snapshot.invert_output_pitch = current ^ invert;
 guard.snapshot.config_upgrade_pending = false;
 guard.snapshot.updated_at_ms = now_millis();
 Ok(())
}

pub fn set_output_easing(enabled: bool, alpha: f32, state: &RuntimeState) {
 let clamped_alpha = alpha.clamp(OUTPUT_EASING_ALPHA_MIN, OUTPUT_EASING_ALPHA_MAX);

 let mut guard = state.shared.lock().expect("runtime state lock");
 guard.desired_output_easing_enabled = enabled;
 guard.desired_output_easing_alpha = clamped_alpha;
 guard.snapshot.output_easing_enabled = enabled;
 guard.snapshot.output_easing_alpha = clamped_alpha;
 guard.snapshot.updated_at_ms = now_millis();
 drop(guard);

 persist_session_settings_if_enabled_or_set_error(state);
}

pub fn set_spike_rejection_enabled(enabled: bool, state: &RuntimeState) {
 let mut guard = state.shared.lock().expect("runtime state lock");
 guard.desired_spike_rejection_enabled = enabled;
 guard.snapshot.spike_rejection_enabled = enabled;
 guard.snapshot.updated_at_ms = now_millis();
 drop(guard);

 persist_session_settings_if_enabled_or_set_error(state);
}

pub fn set_paused(paused: bool, state: &RuntimeState) {
 let mut guard = state.shared.lock().expect("runtime state lock");
 guard.desired_paused = paused;
 guard.snapshot.paused = paused;
 guard.snapshot.updated_at_ms = now_millis();
}

pub fn set_input_source(source: InputSource, state: &RuntimeState) {
 let mut guard = state.shared.lock().expect("runtime state lock");
 guard.desired_input_source = source;
 guard.snapshot.input_source = source;
 guard.snapshot.updated_at_ms = now_millis();
 drop(guard);
 persist_session_settings_if_enabled_or_set_error(state);
}

pub fn set_vmc_osc_port(port: u16, state: &RuntimeState) -> Result<(), String> {
 if port == 0 {
  return Err("port must be in range 1-65535".to_owned());
 }

 let mut guard = state.shared.lock().expect("runtime state lock");
 guard.desired_vmc_osc_port = port;
 guard.snapshot.vmc_osc_port = port;
 guard.snapshot.updated_at_ms = now_millis();
 drop(guard);
 persist_session_settings_if_enabled_or_set_error(state);
 Ok(())
}

pub fn set_unmf_z_key(key: String, state: &RuntimeState) {
 let normalized_key = normalize_unmf_z_key(&key);

 let mut guard = state.shared.lock().expect("runtime state lock");
 guard.desired_unmf_z_key = normalized_key.clone();
 guard.snapshot.unmf_z_key = normalized_key;
 guard.snapshot.updated_at_ms = now_millis();
 drop(guard);
 persist_session_settings_if_enabled_or_set_error(state);
}

pub fn set_unmf_z_topic_mode(mode: UnmfZTopicMode, state: &RuntimeState) {
 let mut guard = state.shared.lock().expect("runtime state lock");
 guard.desired_unmf_z_topic_mode = mode;
 guard.snapshot.unmf_z_topic_mode = mode;
 guard.snapshot.updated_at_ms = now_millis();
 drop(guard);
 persist_session_settings_if_enabled_or_set_error(state);
}

pub fn set_unmf_z_connect(connect: Option<String>, state: &RuntimeState) -> Result<(), String> {
 let connect = normalize_unmf_z_connect(connect.as_deref())?;
 let mut guard = state.shared.lock().expect("runtime state lock");
 guard.desired_unmf_z_connect = connect.clone();
 guard.snapshot.unmf_z_connect = connect;
 guard.snapshot.updated_at_ms = now_millis();
 drop(guard);
 persist_session_settings_if_enabled_or_set_error(state);
 Ok(())
}

pub fn set_vmc_osc_passthrough_enabled(enabled: bool, state: &RuntimeState) {
 let mut guard = state.shared.lock().expect("runtime state lock");
 guard.desired_vmc_osc_passthrough_enabled = enabled;
 guard.snapshot.vmc_osc_passthrough_enabled = enabled;
 guard.snapshot.updated_at_ms = now_millis();
 drop(guard);
 persist_session_settings_if_enabled_or_set_error(state);
}

pub fn set_vmc_osc_passthrough_mode(mode: VmcOscPassthroughMode, state: &RuntimeState) {
 let mut guard = state.shared.lock().expect("runtime state lock");
 guard.desired_vmc_osc_passthrough_mode = mode;
 guard.snapshot.vmc_osc_passthrough_mode = mode;
 guard.snapshot.updated_at_ms = now_millis();
 drop(guard);
 persist_session_settings_if_enabled_or_set_error(state);
}

pub fn set_vmc_osc_passthrough_targets(targets: Vec<String>, state: &RuntimeState) -> Result<(), String> {
 let normalized_targets = sanitize_passthrough_targets(targets)?;

 let mut guard = state.shared.lock().expect("runtime state lock");
 guard.desired_vmc_osc_passthrough_targets = normalized_targets.clone();
 guard.snapshot.vmc_osc_passthrough_targets = normalized_targets;
 guard.snapshot.updated_at_ms = now_millis();
 drop(guard);
 persist_session_settings_if_enabled_or_set_error(state);
 Ok(())
}

pub fn set_output_backend(backend: OutputBackendKind, state: &RuntimeState) {
 let mut guard = state.shared.lock().expect("runtime state lock");
 guard.desired_output_backend = backend;
 guard.snapshot.output_backend = backend;
 guard.snapshot.updated_at_ms = now_millis();
 drop(guard);
 persist_session_settings_if_enabled_or_set_error(state);
}

pub fn set_output_send_filter(mode: OutputSendFilterMode, process_names: Vec<String>, state: &RuntimeState) {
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
 persist_session_settings_if_enabled_or_set_error(state);
}

pub fn list_running_processes() -> Result<Vec<String>, String> {
 list_running_process_names().map_err(|error| format!("failed to query process list: {error}"))
}

pub fn request_recalibration(state: &RuntimeState) {
 let mut guard = state.shared.lock().expect("runtime state lock");
 guard.request_recalibration = true;
}

#[derive(Debug, Clone, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AppSettings {
 pub theme_mode: Option<String>,
 pub locale: String,
}

pub fn get_app_settings(state: &RuntimeState, normalize_locale: fn(&str) -> String) -> Result<AppSettings, String> {
 let config_path = state.config_path();
 let config = AppConfig::load_or_default(&config_path).map_err(|error| format!("failed to load app settings: {error}"))?;
 Ok(AppSettings {
  theme_mode: config.runtime.theme_mode,
  locale: normalize_locale(&config.runtime.locale),
 })
}

pub fn sync_app_settings(
 settings: AppSettings,
 state: &RuntimeState,
 normalize_locale: fn(&str) -> String,
 apply_runtime_locale: fn(&str),
) -> Result<AppSettings, String> {
 let config_path = state.config_path();
 let (mut config, original) = startup::read(&config_path).map_err(|error| format!("failed to load app settings: {error}"))?;
 config.runtime.locale = normalize_locale(&settings.locale);
 startup::save(&config_path, original.as_deref(), &config).map_err(|error| format!("failed to save app settings: {error}"))?;
 apply_runtime_locale(&config.runtime.locale);
 Ok(AppSettings {
  theme_mode: config.runtime.theme_mode,
  locale: config.runtime.locale,
 })
}

impl RuntimeState {
 fn config_path(&self) -> PathBuf {
  self.shared.lock().expect("runtime state lock").config_path.clone()
 }
}

#[derive(Clone, Copy)]
pub enum ClutchEvent {
 Pressed,
 Released,
}
fn set_live_send_state(shared: &Arc<Mutex<RuntimeShared>>, enabled: bool) {
 let mut guard = shared.lock().expect("runtime state lock");
 guard.desired_output_enabled = enabled;
 guard.desired_output_clutch_engaged = enabled;
 guard.snapshot.output_enabled = enabled;
 guard.snapshot.output_clutch_engaged = enabled;
 guard.snapshot.updated_at_ms = now_millis();
}

pub fn handle_clutch(runtime_state: &RuntimeState, shortcut_state: ClutchEvent) {
 let mode = {
  let guard = runtime_state.shared.lock().expect("runtime state lock");
  guard.snapshot.output_clutch_hotkey_mode
 };

 match (mode, shortcut_state) {
  (ClutchHotkeyMode::Toggle, ClutchEvent::Pressed) => {
   let next = {
    let guard = runtime_state.shared.lock().expect("runtime state lock");
    !(guard.desired_output_enabled && guard.desired_output_clutch_engaged)
   };
   set_live_send_state(&runtime_state.shared, next);
   persist_session_settings_if_enabled_or_set_error(runtime_state);
  },
  (ClutchHotkeyMode::PressOnReleaseOff, ClutchEvent::Pressed) => {
   set_live_send_state(&runtime_state.shared, true);
   persist_session_settings_if_enabled_or_set_error(runtime_state);
  },
  (ClutchHotkeyMode::PressOnReleaseOff, ClutchEvent::Released) => {
   set_live_send_state(&runtime_state.shared, false);
   persist_session_settings_if_enabled_or_set_error(runtime_state);
  },
  _ => {},
 }
}

fn run_runtime(
 shared: Arc<Mutex<RuntimeShared>>,
 config: AppConfig,
 feedback: Option<guide::StartFeedback>,
 mut output_layer: OutputBackendLayer,
 loopback: bool,
 stop: std::sync::mpsc::Receiver<()>,
) -> AppResult<()> {
 let live_tuning = shared.lock().expect("runtime state lock").live_tuning;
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
 let mut guide = guide::Guide::default();
 let mut capture = unvet_config::NeutralCapture::default();
 let mut view_mapper = unvet_config::ViewMapper::default();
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

 if let Err(error) = receiver.connect(loopback) {
  set_snapshot_error(&shared, format!("input connect failed: {error}"));
 } else {
  clear_snapshot_error(&shared);
 }

 while matches!(stop.try_recv(), Err(std::sync::mpsc::TryRecvError::Empty)) {
  let desired = consume_desired(&shared);
  if loopback && (desired.input_source != config.input.source || desired.vmc_osc_passthrough_enabled) {
   let _ = output_layer.set_enabled(false);
   receiver.disconnect();
   return Err(unvet_core::AppError::InvalidState("invalid loopback input change".into()));
  }
  let had_guide = guide.preview.is_some();
  let had_undo = guide.can_undo();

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
  if active_mapping.blend() != desired.blend {
   capture.cancel();
   guide = guide::Guide::default();
   if !live_tuning || !view_mapper.retune(active_mapping.blend(), desired.blend) {
    view_mapper.reset();
    frame_smoother.set_alpha(active_mapping.smoothing_alpha);
    frame_smoother.reset();
    ets2_relative_mapper.reset();
   }
   active_mapping.independent_blend = Some(desired.blend);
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
   frame_stabilizer.reset();
   shared.lock().expect("runtime state lock").snapshot.last_stream = None;
   capture.cancel();
   guide = guide::Guide::default();
   if active_mapping.blend().driving.is_some_and(|d| d.enabled) {
    view_mapper.reset();
    frame_smoother.reset();
    ets2_relative_mapper.reset();
   }
   receiver.disconnect();
   receiver = RuntimeInputReceiver::from_input_config(&active_input_config, &active_input_passthrough, active_input_source);
   if let Err(error) = receiver.connect(loopback) {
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
     view_mapper.reset();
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
   if let Err(error) = receiver.connect(loopback) {
    set_snapshot_error(&shared, format!("input reconnect failed: {error}"));
   } else {
    clear_snapshot_error(&shared);
   }
   last_reconnect_attempt_at = Instant::now();
  }

  let output_filter_snapshot = collect_output_filter_snapshot(&output_layer);

  if desired.paused {
   if had_guide || had_undo {
    let mut guard = shared.lock().expect("runtime state lock");
    guard.snapshot.guide = None;
    guard.snapshot.can_undo_center = false;
   }
   capture.cancel();
   guide = guide::Guide::default();
   if active_mapping.blend().driving.is_some_and(|d| d.enabled) {
    view_mapper.reset();
    frame_smoother.reset();
    ets2_relative_mapper.reset();
   }
   let input_live = receiver.input_live(last_frame_at);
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
   if !matches!(stop.recv_timeout(POLL_INTERVAL), Err(std::sync::mpsc::RecvTimeoutError::Timeout)) {
    break;
   }
   continue;
  }

  if let Some(action) = desired.guide_action {
   capture.cancel();
   let applied = guide.action(action, &mut calibration, Instant::now());
   if applied {
    shared.lock().expect("runtime state lock").snapshot.active_center = active_center(&calibration);
    view_mapper.reset();
    frame_smoother.reset();
    ets2_relative_mapper.reset();
    frame_stabilizer.reset();
   }
   if let Some(start) = feedback {
    if applied && matches!(action, guide::Action::Undo) {
     guide.restored(start);
    } else {
     guide.show_feedback(action, start);
    }
   }
  }
  guide.tick(Instant::now());
  if capture.expire(Instant::now()) {
   log::warn!("No stable neutral pose within 3 s. Kept previous calibration.");
  }
  if desired.recalibration_requested {
   guide = guide::Guide::default();
   capture.request(Instant::now());
  }
  let incoming = receiver.poll_frame();
  if let RuntimeInputReceiver::UnmfZ(rx) = &receiver {
   let id = &rx.stats().last_stream;
   let mut guard = shared.lock().expect("runtime state lock");
   if guard.snapshot.last_stream != *id {
    guard.snapshot.last_stream.clone_from(id);
   }
  }
  if let Some(frame) = incoming {
   if capture.update(Instant::now(), frame, active_input_source, &active_mapping, &mut calibration) {
    shared.lock().expect("runtime state lock").snapshot.active_center = active_center(&calibration);
    if active_mapping.blend().driving.is_some_and(|d| d.enabled) {
     view_mapper.reset();
     frame_smoother.reset();
     ets2_relative_mapper.reset();
     frame_stabilizer.reset();
     log::info!("Driving neutral calibration completed");
    }
   }

   let mut stable_frame = frame_stabilizer.update(frame);
   let frame_at = Instant::now();
   guide.frame(
    frame_at,
    frame,
    stable_frame,
    active_input_source,
    &active_mapping,
    frame_at.duration_since(last_frame_at).as_secs_f32(),
   );
   if guide.apply_ready(&mut calibration, frame_at) {
    shared.lock().expect("runtime state lock").snapshot.active_center = active_center(&calibration);
    view_mapper.reset();
    frame_smoother.reset();
    ets2_relative_mapper.reset();
    frame_stabilizer.reset();
    stable_frame = frame_stabilizer.update(frame);
   }
   let (output_frame, reading) = view_mapper.map(
    stable_frame,
    &calibration,
    &active_mapping,
    active_input_source,
    frame_at.duration_since(last_frame_at).as_secs_f32(),
    &mut frame_smoother,
   );
   if let Some(session) = &guide.feedback {
    if matches!(guide.preview.map(|p| p.stage), Some("prepare" | "measuring")) {
     if !frame.parts.held_head {
      session.sample(frame_at, (frame.active && !frame.parts.missing_head).then_some(reading.head));
     }
    }
   }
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

   last_frame_at = frame_at;
   forced_idle_output = false;
   refresh_snapshot_from_frame(
    &shared,
    smoothed_output,
    Some(reading),
    true,
    desired.output_enabled,
    desired.output_clutch_engaged,
    desired.paused,
    active_input_source,
    active_backend,
    &output_filter_snapshot,
   );
  } else {
   let input_live = receiver.input_live(last_frame_at);

   if receiver.is_active() && !input_live {
    if let Some(message) = receiver.idle_diagnostic_message() {
     set_snapshot_waiting(&shared, message, receiver.wait_reason());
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
     None,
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

  if had_guide || guide.preview.is_some() || had_undo != guide.can_undo() {
   let mut guard = shared.lock().expect("runtime state lock");
   guard.snapshot.guide = guide.preview;
   guard.snapshot.can_undo_center = guide.can_undo();
  }
  if !matches!(stop.recv_timeout(POLL_INTERVAL), Err(std::sync::mpsc::RecvTimeoutError::Timeout)) {
   break;
  }
 }
 let result = output_layer.set_enabled(false);
 receiver.disconnect();
 result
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
  blend: guard.snapshot.blend,
  invert_output_yaw: guard.desired_invert_output_yaw,
  invert_output_pitch: guard.desired_invert_output_pitch,
  spike_rejection_enabled: guard.desired_spike_rejection_enabled,
  output_easing_enabled: guard.desired_output_easing_enabled,
  output_easing_alpha: guard.desired_output_easing_alpha,
  paused: guard.desired_paused,
  guide_action: guard.guide_action.take(),
  recalibration_requested,
 }
}

fn refresh_snapshot_from_frame(
 shared: &Arc<Mutex<RuntimeShared>>,
 frame: OutputFrame,
 reading: Option<BlendReading>,
 input_connected: bool,
 output_enabled: bool,
 output_clutch_engaged: bool,
 paused: bool,
 input_source: InputSource,
 output_backend: OutputBackendKind,
 output_filter: &OutputFilterSnapshot,
) {
 let mut guard = shared.lock().expect("runtime state lock");
 // Tracking arrived, whichever source it came from. Genuine failures stay.
 if reading.is_some() && guard.snapshot.waiting.take().is_some() {
  guard.snapshot.last_error = None;
 }
 guard.snapshot.blend_reading = reading;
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

 let (mut config, original) = startup::read(&config_path).map_err(|error| format!("failed to load config for persistence: {error}"))?;
 config.runtime.persist_session_settings = persist_session_settings;
 config.runtime.hotkey_toggle = output_clutch_hotkey;
 config.runtime.clutch_hotkey_mode = output_clutch_hotkey_mode;
 startup::save(&config_path, original.as_deref(), &config).map_err(|error| format!("failed to save config for persistence: {error}"))
}

fn persist_session_settings_if_enabled(state: &RuntimeState) -> Result<(), String> {
 let (
  config_path,
  blend,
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
   guard.snapshot.blend,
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

 let (mut config, original) = startup::read(&config_path).map_err(|error| format!("failed to load config for persistence: {error}"))?;
 config.input.source = input_source;
 config.input.vmc_osc_port = vmc_osc_port;
 config.input.unmf_z_key = normalize_unmf_z_key(&unmf_z_key);
 config.input.unmf_z_topic_mode = unmf_z_topic_mode;
 // A normalized loopback address is already local. Preserve the stored alias
 // when unrelated preferences are persisted.
 if config.input.input_unmf_z_connect() != unmf_z_connect {
  config.input.unmf_z_connect = unmf_z_connect;
 }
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
 let active = config.effective_mapping_mut();
 if active.blend() != blend {
  active.independent_blend = Some(blend);
 }
 config.mapping.invert_output_yaw = invert_output_yaw;
 config.mapping.invert_output_pitch = invert_output_pitch;
 config.input_filter.spike_rejection_enabled = spike_rejection_enabled;
 config.mapping.output_easing_enabled = output_easing_enabled;
 config.mapping.smoothing_alpha = output_easing_alpha.clamp(OUTPUT_EASING_ALPHA_MIN, OUTPUT_EASING_ALPHA_MAX);
 startup::save(&config_path, original.as_deref(), &config).map_err(|error| format!("failed to save config for persistence: {error}"))
}

fn set_snapshot_waiting(shared: &Arc<Mutex<RuntimeShared>>, message: String, reason: InputWait) {
 let mut guard = shared.lock().expect("runtime state lock");
 guard.snapshot.last_error = Some(message);
 guard.snapshot.waiting = Some(reason);
 guard.snapshot.updated_at_ms = now_millis();
}

fn set_snapshot_error(shared: &Arc<Mutex<RuntimeShared>>, message: String) {
 let mut guard = shared.lock().expect("runtime state lock");
 guard.snapshot.last_error = Some(message);
 guard.snapshot.waiting = None;
 guard.snapshot.updated_at_ms = now_millis();
}

fn clear_snapshot_error(shared: &Arc<Mutex<RuntimeShared>>) {
 let mut guard = shared.lock().expect("runtime state lock");
 guard.snapshot.last_error = None;
 guard.snapshot.waiting = None;
 guard.snapshot.updated_at_ms = now_millis();
}

fn now_millis() -> u64 {
 SystemTime::now()
  .duration_since(UNIX_EPOCH)
  .map(|duration| duration.as_millis() as u64)
  .unwrap_or(0)
}

pub fn sanitize_passthrough_targets(targets: Vec<String>) -> Result<Vec<String>, String> {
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

fn active_center(calibration: &NeutralPoseCalibration) -> Option<[f32; 2]> {
 (calibration.is_enabled() && calibration.is_calibrated()).then(|| {
  let o = calibration.offsets();
  [o.head_yaw_offset_deg, o.head_pitch_offset_deg]
 })
}

fn build_calibration(config: &AppConfig) -> NeutralPoseCalibration {
 match config.calibration.offsets() {
  Some(offsets) => NeutralPoseCalibration::from_offsets(config.calibration.enabled, offsets),
  None => NeutralPoseCalibration::new(config.calibration.enabled),
 }
}
#[cfg(test)]
mod tests {
 use super::*;
 use unvet_config::{MappingConfig, MappingCurvePreset};

 fn build_output_frame(f: TrackingFrame, m: &MappingConfig, s: InputSource) -> (OutputFrame, BlendReading) {
  unvet_config::ViewMapper::default().map(
   f,
   &NeutralPoseCalibration::default(),
   m,
   s,
   0.016,
   &mut OutputFrameSmoother::new(m.smoothing_alpha),
  )
 }

 /// Waiting used to stay on screen as a failure until something was sent to a game.
 #[test]
 fn waiting_ends_with_the_first_frame_but_failures_stay() {
  for source in [InputSource::VmcOsc, InputSource::UnmfZ, InputSource::IfacialmocapUdp] {
   let state = RuntimeState::new(&AppConfig::default(), PathBuf::from("unused.toml"), false);
   let arrive = || {
    let (frame, reading) = build_output_frame(TrackingFrame::default(), &MappingConfig::default(), source);
    refresh_snapshot_from_frame(
     &state.shared,
     frame,
     Some(reading),
     true,
     false,
     true,
     false,
     source,
     OutputBackendKind::Ets2,
     &OutputFilterSnapshot {
      mode: OutputSendFilterMode::Unrestricted,
      process_names: Vec::new(),
      allowed: true,
      active_process_name: None,
     },
    );
    get_runtime_snapshot(&state)
   };
   set_snapshot_waiting(&state.shared, "nothing yet".into(), InputWait::Silent);
   assert_eq!(get_runtime_snapshot(&state).waiting, Some(InputWait::Silent));
   let after = arrive();
   assert_eq!((after.waiting, after.last_error), (None, None));
   set_snapshot_waiting(&state.shared, "nothing yet".into(), InputWait::Silent);
   set_snapshot_error(&state.shared, "save failed".into());
   assert_eq!(arrive().last_error.as_deref(), Some("save failed"));
  }
 }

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
 fn unmf_eye_and_head_pitch_reinforce_each_other_before_output_inversion() {
  let mut m = MappingConfig::default();
  m.deadzone_percent = 0.;
  for direction in [-1., 1.] {
   let mut frame = tracking_frame(10. * direction, -5. * direction);
   frame.eye_pitch_up_positive = true;
   frame.eye_pitch_deg = 10. * direction;
   m.invert_output_pitch = false;
   let (normal, r) = build_output_frame(frame, &m, InputSource::UnmfZ);
   assert_eq!(r.mixed, [10. * direction, 7. * direction]);
   assert!(normal.look_pitch_norm * direction > 0.);
   m.invert_output_pitch = true;
   let (inverted, _) = build_output_frame(frame, &m, InputSource::UnmfZ);
   assert_eq!(normal.look_pitch_norm_raw, -inverted.look_pitch_norm_raw);
  }
 }

 #[test]
 fn blend_persistence_respects_session_and_profile() {
  let mut cfg = AppConfig::default();
  cfg.mapping_profiles.active = unvet_config::MappingProfile::Ats;
  cfg.runtime.persist_session_settings = false;
  // Only create the fixture in the test binary's isolated build directory.
  let path = std::env::current_exe()
   .unwrap()
   .with_extension(format!("{}.blend.toml", std::process::id()));
  assert!(!path.exists());
  let state = RuntimeState::new(&cfg, path.clone(), false);
  let mut blend = cfg.effective_mapping().blend();
  blend.eye_yaw = 0.;
  blend.invert_head_pitch = true;
  apply_blend(blend, &state).unwrap();
  assert!(!path.exists());
  assert_eq!(consume_desired(&state.shared).blend, blend);
  cfg.runtime.persist_session_settings = true;
  cfg.input.unmf_z_connect = Some("127.0.0.1:47447".into());
  cfg.save_to_path(&path).unwrap();
  let state = RuntimeState::new(&cfg, path.clone(), false);
  apply_blend(blend, &state).unwrap();
  let saved = AppConfig::load_or_default(&path).unwrap();
  std::fs::remove_file(path).unwrap();
  assert_eq!(saved.input.unmf_z_connect, cfg.input.unmf_z_connect);
  assert_eq!(saved.input.input_unmf_z_connect(), None);
  assert_eq!(saved.effective_mapping().blend(), blend);
  assert_eq!(saved.mapping, cfg.mapping);
  assert_eq!(saved.mapping_profiles.ets2, cfg.mapping_profiles.ets2);
  let mut bad = blend;
  bad.eye_pitch = f32::NAN;
  assert!(apply_blend(bad, &state).is_err());
  assert_eq!(consume_desired(&state.shared).blend, blend);
 }

 #[test]
 fn unmf_z_connect_normalization_preserves_auto_and_validates_ip_port() {
  assert_eq!(normalize_unmf_z_connect(None).unwrap(), None);
  assert_eq!(normalize_unmf_z_connect(Some("127.0.0.1:47447")).unwrap(), None);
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

  let (vmc, _) = build_output_frame(tracking_frame(10.0, -10.0), &mapping, InputSource::VmcOsc);
  let (unmf_z, _) = build_output_frame(tracking_frame(10.0, -10.0), &mapping, InputSource::UnmfZ);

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
