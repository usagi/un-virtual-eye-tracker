use std::{
 env,
 path::PathBuf,
 thread,
 time::{Duration, Instant},
};

use tracing::{info, warn};
use unvet_config::{AppConfig, InputSource, MappingBlendPreset, MappingConfig, MappingCurvePreset, UnmfZTopicMode, VmcOscPassthroughMode};
use unvet_core::{
 AppResult,
 calibration::NeutralPoseCalibration,
 filter::{OutputFrameSmoother, TrackingFrameStabilizer},
 logging,
 mapping::{AxisMappingSettings, HeadEyeBlendPreset, ResponseCurvePreset, map_angle_to_normalized, mix_eye_and_head, resolve_head_eye_mix},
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
 let input_start = input_start.clamp(0.0, 1.0);
 let input_end = input_end.clamp(0.0, 1.0);
 let (input_start, input_end) = if input_start <= input_end {
  (input_start, input_end)
 } else {
  (input_end, input_start)
 };
 if value < input_start || value > input_end || (input_end - input_start).abs() <= f32::EPSILON {
  return 0.0;
 }

 let output_start = output_start.clamp(0.0, 1.0);
 let output_end = output_end.clamp(0.0, 1.0);
 let (output_start, output_end) = if output_start <= output_end {
  (output_start, output_end)
 } else {
  (output_end, output_start)
 };
 let t = ((value - input_start) / (input_end - input_start)).clamp(0.0, 1.0);
 output_start + (output_end - output_start) * t
}

fn build_calibration(config: &AppConfig) -> NeutralPoseCalibration {
 match config.calibration.offsets() {
  Some(offsets) => NeutralPoseCalibration::from_offsets(config.calibration.enabled, offsets),
  None => NeutralPoseCalibration::new(config.calibration.enabled),
 }
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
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
 let mut frame_smoother = OutputFrameSmoother::new(active_mapping.smoothing_alpha);
 let mut frame_stabilizer = TrackingFrameStabilizer::new(config.input_filter.spike_rejection_enabled);

 let mut output_layer = OutputBackendLayer::new(&config.output);
 output_layer.set_enabled(config.output.enabled)?;

 let poll_interval = Duration::from_millis(8);
 let no_frame_idle_timeout = Duration::from_millis(250);
 let reconnect_interval = Duration::from_secs(1);
 let mut last_frame_at = Instant::now();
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

  if let Some(frame) = receiver.poll_frame() {
   if config.calibration.enabled && config.calibration.capture_on_start && !config.calibration.calibrated && receiver.is_active() {
    calibration.calibrate_from_frame(frame);
    config.calibration.set_offsets(calibration.offsets());
    config.calibration.capture_on_start = false;
    config.save_to_path(&config_path)?;
    info!(path = %config_path.display(), "neutral calibration captured and persisted");
   }

   let stable_frame = frame_stabilizer.update(frame);
   let calibrated_frame = calibration.apply(stable_frame);
   let output_frame = build_output_frame(calibrated_frame, &active_mapping, config.input.source);
   let smoothed_output = if active_mapping.output_easing_enabled {
    frame_smoother.update(output_frame)
   } else {
    frame_smoother.reset();
    output_frame
   };
   if output_live {
    output_layer.apply(smoothed_output)?;
   }

   last_frame_at = Instant::now();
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
