use std::{
 env,
 path::PathBuf,
 thread,
 time::{Duration, Instant},
};

use tracing::{info, warn};
use unvet_config::{AppConfig, InputSource, UnmfZTopicMode, VmcOscPassthroughMode};
use unvet_core::{
 AppResult,
 calibration::NeutralPoseCalibration,
 filter::{OutputFrameSmoother, TrackingFrameStabilizer},
 logging,
 model::{OutputFrame, TrackingFrame},
 ports::InputReceiver,
};
use unvet_input_ifacialmocap::{IfacialMocapReceiver, ReceiverOptions};
use unvet_input_unmf_z::{ReceiverOptions as UnmfZReceiverOptions, UnmfZReceiver};
use unvet_input_vmc_osc::{
 PassthroughMode as VmcReceiverPassthroughMode, PassthroughOptions as VmcReceiverPassthroughOptions,
 ReceiverOptions as VmcOscReceiverOptions, VmcOscReceiver,
};
use unvet_output::OutputBackendLayer;

const OUTPUT_EASING_ALPHA_MIN: f32 = 0.01;
const OUTPUT_EASING_ALPHA_MAX: f32 = 1.0;

enum ActiveInputReceiver {
 IfacialMocap(IfacialMocapReceiver),
 UnmfZ(UnmfZReceiver),
 VmcOsc(VmcOscReceiver),
}

impl ActiveInputReceiver {
 fn from_config(config: &AppConfig) -> Self {
  match config.input.source {
   InputSource::IfacialmocapUdp | InputSource::IfacialmocapTcp => {
    let mut options = ReceiverOptions::default();
    options.host = config.input.host.clone();
    options.udp_port = config.input.udp_port;
    options.tcp_port = config.input.tcp_port;
    options.use_tcp = matches!(config.input.source, InputSource::IfacialmocapTcp);
    Self::IfacialMocap(IfacialMocapReceiver::new(options))
   },
   InputSource::VmcOsc => {
    let mut options = VmcOscReceiverOptions::default();
    options.udp_port = config.input.vmc_osc_port;
    options.passthrough = VmcReceiverPassthroughOptions {
     enabled: config.vmc_osc_passthrough.enabled,
     targets: config.vmc_osc_passthrough.targets.clone(),
     mode: match config.vmc_osc_passthrough.mode {
      VmcOscPassthroughMode::RawUdpForward => VmcReceiverPassthroughMode::RawUdpForward,
     },
    };
    Self::VmcOsc(VmcOscReceiver::new(options))
   },
   InputSource::UnmfZ => Self::UnmfZ(UnmfZReceiver::new(to_unmf_z_receiver_options(&config.input))),
  }
 }

 fn connect(&mut self) -> AppResult<()> {
  match self {
   Self::IfacialMocap(receiver) => receiver.connect(),
   Self::UnmfZ(receiver) => receiver.connect(),
   Self::VmcOsc(receiver) => receiver.connect(),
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

 fn source_name(&self) -> &'static str {
  match self {
   Self::IfacialMocap(receiver) => receiver.source_name(),
   Self::UnmfZ(receiver) => receiver.source_name(),
   Self::VmcOsc(receiver) => receiver.source_name(),
  }
 }
}

fn to_unmf_z_receiver_options(config: &unvet_config::InputConfig) -> UnmfZReceiverOptions {
 let mut options = UnmfZReceiverOptions::default();
 options.base_key_expr = config.input_unmf_z_key();
 options.connect_address = config.input_unmf_z_connect();
 options.topic_mode = match config.unmf_z_topic_mode {
  UnmfZTopicMode::Frame => un_motion_frame_zenoh::TopicMode::Frame,
  UnmfZTopicMode::ByPrimarySource => un_motion_frame_zenoh::TopicMode::ByPrimarySource,
  UnmfZTopicMode::ByStreamId => un_motion_frame_zenoh::TopicMode::ByStreamId,
 };
 options
}

fn default_config_path() -> PathBuf {
 PathBuf::from("config/unvet.toml")
}

fn build_calibration(config: &AppConfig) -> NeutralPoseCalibration {
 match config.calibration.offsets() {
  Some(offsets) => NeutralPoseCalibration::from_offsets(config.calibration.enabled, offsets),
  None => NeutralPoseCalibration::new(config.calibration.enabled),
 }
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
 unvet_core::installation::check_installation(&env::current_exe()?)?;
 logging::init_logging("info");

 let config_path = env::args_os().nth(1).map(PathBuf::from).unwrap_or_else(default_config_path);
 let mut config = AppConfig::load_or_default(&config_path)?;

 if !config_path.exists() {
  config.save_to_path(&config_path)?;
  info!(path = %config_path.display(), "default config generated");
 }

 let mut receiver = ActiveInputReceiver::from_config(&config);
 if let Err(error) = receiver.connect() {
  warn!(error = %error, "input receiver startup failed; running with fallback frame for bootstrap");
 }

 let mut calibration = build_calibration(&config);
 let mut active_mapping = config.effective_mapping();
 active_mapping.smoothing_alpha = active_mapping
  .smoothing_alpha
  .clamp(OUTPUT_EASING_ALPHA_MIN, OUTPUT_EASING_ALPHA_MAX);
 let mut capture = unvet_config::NeutralCapture::default();
 let mut view_mapper = unvet_config::ViewMapper::default();
 let mut frame_smoother = OutputFrameSmoother::new(active_mapping.smoothing_alpha);
 let mut frame_stabilizer = TrackingFrameStabilizer::new(config.input_filter.spike_rejection_enabled);

 let mut output_layer = OutputBackendLayer::new(&config.output);
 output_layer.set_enabled(config.output.enabled)?;

 let poll_interval = Duration::from_millis(8);
 let no_frame_idle_timeout = Duration::from_millis(250);
 let reconnect_interval = Duration::from_secs(1);
 let mut last_frame_at = Instant::now();
 let mut requested = false;
 let mut last_reconnect_attempt_at = Instant::now();
 let mut forced_idle_output = false;

 info!(
  receiver = receiver.source_name(),
  backend = output_layer.active_backend_name()?,
  "UNVET runtime loop started; press Ctrl+C to stop"
 );

 loop {
  let output_live = config.output.enabled;

  if !receiver.is_active() && last_reconnect_attempt_at.elapsed() >= reconnect_interval {
   match receiver.connect() {
    Ok(()) => info!(receiver = receiver.source_name(), "input receiver reconnected"),
    Err(error) => warn!(error = %error, "input receiver reconnect failed"),
   }
   last_reconnect_attempt_at = Instant::now();
  }

  if capture.expire(Instant::now()) {
   warn!("No stable neutral pose within 3 s. Calibration has not been saved.");
  }
  if let Some(frame) = receiver.poll_frame() {
   if !requested
    && config.calibration.enabled
    && config.calibration.capture_on_start
    && !config.calibration.calibrated
    && receiver.is_active()
   {
    capture.request(Instant::now());
    requested = true;
   }
   if capture.update(Instant::now(), frame, config.input.source, &active_mapping, &mut calibration) {
    frame_stabilizer.reset();
    view_mapper.reset();
    frame_smoother.reset();
    config.calibration.set_offsets(calibration.offsets());
    config.calibration.capture_on_start = false;
    config.save_to_path(&config_path)?;
    info!(path = %config_path.display(), "neutral calibration captured and persisted");
   }

   let stable_frame = frame_stabilizer.update(frame);
   let frame_at = Instant::now();
   let (output_frame, _) = view_mapper.map(
    stable_frame,
    &calibration,
    &active_mapping,
    config.input.source,
    frame_at.duration_since(last_frame_at).as_secs_f32(),
    &mut frame_smoother,
   );
   let smoothed_output = if active_mapping.output_easing_enabled {
    frame_smoother.update(output_frame)
   } else {
    frame_smoother.reset();
    output_frame
   };
   if output_live {
    output_layer.apply(smoothed_output)?;
   }

   last_frame_at = frame_at;
   forced_idle_output = false;
  } else if !forced_idle_output && last_frame_at.elapsed() >= no_frame_idle_timeout {
   // On temporary tracking loss, send an inactive frame once to avoid stuck output state.
   if output_live {
    output_layer.apply(OutputFrame::default())?;
   }
   forced_idle_output = true;
  }

  thread::sleep(poll_interval);
 }
}

#[cfg(test)]
mod tests {
 use super::*;
 use unvet_config::{MappingConfig, MappingCurvePreset};
 fn build_output_frame(f: TrackingFrame, m: &MappingConfig, s: InputSource) -> OutputFrame {
  unvet_config::ViewMapper::default()
   .map(
    f,
    &NeutralPoseCalibration::default(),
    m,
    s,
    0.016,
    &mut OutputFrameSmoother::new(m.smoothing_alpha),
   )
   .0
 }
 use unvet_core::model::RawTrackingFrame;

 fn tracking_frame(yaw: f32, pitch: f32) -> TrackingFrame {
  TrackingFrame::from_raw(RawTrackingFrame {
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
}
