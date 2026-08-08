use std::time::{Duration, SystemTime, UNIX_EPOCH};

use glam::{EulerRot, Quat};
use un_motion_frame::{
 BoneSample, GazeSample, HumanoidBone, MotionSignalValue, SampleState, TrackingState as UnmfTrackingState, TransformSample, UNMotionFrame,
};
use un_motion_frame_zenoh::{Subscriber, TopicMode, ZenohSessionConfig, ZenohSubscriberBackend, ZenohTopicStrategy};
use unvet_core::{
 AppError, AppResult,
 model::{RawTrackingFrame, TrackingFrame},
 ports::InputReceiver,
};

pub const UNMF_Z_DEFAULT_BASE_KEY_EXPR: &str = "un-motion/frame";
pub const UNMF_Z_DEFAULT_POLL_TIMEOUT_MS: u64 = 0;
const SIGNAL_HEAD_YAW_MAX_DEG: f32 = 0.85_f32.to_degrees();
const SIGNAL_HEAD_PITCH_MAX_DEG: f32 = 0.65_f32.to_degrees();
const SIGNAL_HEAD_ROLL_MAX_DEG: f32 = 0.55_f32.to_degrees();
const SIGNAL_EYE_MAX_ANGLE_DEG: f32 = 35.0;
const SIGNAL_HEAD_YAW: &str = "head.yaw";
const SIGNAL_HEAD_PITCH: &str = "head.pitch";
const SIGNAL_HEAD_ROLL: &str = "head.roll";
const SIGNAL_EYE_YAW: &str = "eye.yaw";
const SIGNAL_EYE_PITCH: &str = "eye.pitch";
const SIGNAL_EYE_LEFT_YAW: &str = "eye.left.yaw";
const SIGNAL_EYE_LEFT_PITCH: &str = "eye.left.pitch";
const SIGNAL_EYE_RIGHT_YAW: &str = "eye.right.yaw";
const SIGNAL_EYE_RIGHT_PITCH: &str = "eye.right.pitch";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ConnectionState {
 Disconnected,
 Connecting,
 Receiving,
 Error,
}

#[derive(Debug, Clone)]
pub struct ReceiverOptions {
 pub base_key_expr: String,
 pub topic_mode: TopicMode,
 pub poll_timeout: Duration,
 pub connect_address: Option<String>,
}

impl Default for ReceiverOptions {
 fn default() -> Self {
  Self {
   base_key_expr: UNMF_Z_DEFAULT_BASE_KEY_EXPR.to_owned(),
   topic_mode: TopicMode::Frame,
   poll_timeout: Duration::from_millis(UNMF_Z_DEFAULT_POLL_TIMEOUT_MS),
   connect_address: None,
  }
 }
}

#[derive(Debug, Clone, Default)]
pub struct ReceiverStats {
 pub messages_received: u64,
 pub frames_emitted: u64,
 pub frames_ignored: u64,
 pub last_frame_timestamp_ms: Option<u64>,
 pub last_subscribe_key_expr: Option<String>,
 pub last_error: Option<String>,
}

pub struct UnmfZReceiver {
 options: ReceiverOptions,
 state: ConnectionState,
 active: bool,
 subscriber: Option<Subscriber>,
 backend: Option<ZenohSubscriberBackend>,
 accumulator: UnmfZTrackingAccumulator,
 stats: ReceiverStats,
}

impl UnmfZReceiver {
 pub fn new(options: ReceiverOptions) -> Self {
  Self {
   options,
   state: ConnectionState::Disconnected,
   active: false,
   subscriber: None,
   backend: None,
   accumulator: UnmfZTrackingAccumulator::default(),
   stats: ReceiverStats::default(),
  }
 }

 pub fn options(&self) -> &ReceiverOptions {
  &self.options
 }

 pub fn state(&self) -> ConnectionState {
  self.state
 }

 pub fn stats(&self) -> &ReceiverStats {
  &self.stats
 }

 pub fn connect(&mut self) -> AppResult<()> {
  self.disconnect();
  self.state = ConnectionState::Connecting;

  let mut backend = match self.options.connect_address.as_deref() {
   Some(address) => {
    let config = ZenohSessionConfig::default()
     .with_connect_endpoint(format!("tcp/{address}"))
     .with_multicast_scouting(false);
    ZenohSubscriberBackend::open(&config)
   },
   None => ZenohSubscriberBackend::open_default(),
  }
  .map_err(|error| {
   self.record_error(format!("failed to open Zenoh session for UNMF/Z input: {error}"));
   AppError::InvalidState(format!("failed to open Zenoh session for UNMF/Z input: {error}"))
  })?;
  let strategy = ZenohTopicStrategy::new(self.options.base_key_expr.clone(), self.options.topic_mode);
  let subscribe_key_expr = strategy.subscribe_key_expr();
  let subscriber = Subscriber::declare(&mut backend, strategy).map_err(|error| {
   self.record_error(format!("failed to declare UNMF/Z subscriber: {error}"));
   AppError::InvalidState(format!("failed to declare UNMF/Z subscriber: {error}"))
  })?;

  self.subscriber = Some(subscriber);
  self.backend = Some(backend);
  self.accumulator = UnmfZTrackingAccumulator::default();
  self.state = ConnectionState::Receiving;
  self.active = true;
  self.stats.last_error = None;
  self.stats.last_subscribe_key_expr = Some(subscribe_key_expr);
  Ok(())
 }

 pub fn disconnect(&mut self) {
  self.subscriber = None;
  self.backend = None;
  self.state = ConnectionState::Disconnected;
  self.active = false;
 }

 fn record_error(&mut self, message: String) {
  self.subscriber = None;
  self.backend = None;
  self.accumulator = UnmfZTrackingAccumulator::default();
  self.state = ConnectionState::Error;
  self.active = false;
  self.stats.last_error = Some(message);
 }

 fn process_unmfz_frame(&mut self, frame: &UNMotionFrame) {
  self.stats.messages_received = self.stats.messages_received.saturating_add(1);
  if self.accumulator.apply_frame(frame) {
   self.stats.last_error = None;
  } else {
   self.stats.frames_ignored = self.stats.frames_ignored.saturating_add(1);
   self.stats.last_error = Some("UNMF/Z frame did not contain usable head or eye tracking data".to_owned());
  }
 }

 fn record_decode_error(&mut self, error: impl std::fmt::Display) {
  self.stats.frames_ignored = self.stats.frames_ignored.saturating_add(1);
  self.stats.last_error = Some(format!("failed to decode UNMF/Z frame: {error}"));
 }

 fn recv_frame(&self, wait: bool) -> Result<Option<UNMotionFrame>, String> {
  let Some(subscriber) = &self.subscriber else {
   return Ok(None);
  };

  let result = if wait {
   subscriber.recv_frame_timeout(self.options.poll_timeout)
  } else {
   subscriber.try_recv_frame()
  };
  result.map_err(|error| error.to_string())
 }

 fn drain_available_frames(&mut self) {
  loop {
   match self.recv_frame(false) {
    Ok(Some(frame)) => self.process_unmfz_frame(&frame),
    Ok(None) => break,
    Err(error) => {
     self.record_decode_error(error);
     break;
    },
   }
  }
 }
}

impl InputReceiver for UnmfZReceiver {
 fn source_name(&self) -> &'static str {
  "unmf_z"
 }

 fn poll_frame(&mut self) -> Option<TrackingFrame> {
  self.subscriber.as_ref()?;

  if !self.options.poll_timeout.is_zero() {
   match self.recv_frame(true) {
    Ok(Some(frame)) => self.process_unmfz_frame(&frame),
    Ok(None) => return None,
    Err(error) => {
     self.record_decode_error(error);
     return None;
    },
   }
  }
  self.drain_available_frames();

  let Some(frame) = self.accumulator.take_dirty_snapshot() else {
   return None;
  };

  self.stats.frames_emitted = self.stats.frames_emitted.saturating_add(1);
  self.stats.last_frame_timestamp_ms = Some(frame.timestamp_ms);
  self.stats.last_error = None;
  Some(frame)
 }

 fn is_active(&self) -> bool {
  self.active
 }
}

pub fn tracking_frame_from_unmotion_frame(frame: &UNMotionFrame) -> Option<TrackingFrame> {
 let mut accumulator = UnmfZTrackingAccumulator::default();
 accumulator.apply_frame(frame);
 accumulator.take_dirty_snapshot()
}

#[derive(Debug, Clone)]
struct UnmfZTrackingAccumulator {
 timestamp_ms: u64,
 head: Option<RotationDeg>,
 left_eye: Option<RotationDeg>,
 right_eye: Option<RotationDeg>,
 confidence: f32,
 active: bool,
 dirty: bool,
}

impl Default for UnmfZTrackingAccumulator {
 fn default() -> Self {
  Self {
   timestamp_ms: 0,
   head: None,
   left_eye: None,
   right_eye: None,
   confidence: 1.0,
   active: false,
   dirty: false,
  }
 }
}

impl UnmfZTrackingAccumulator {
 fn apply_frame(&mut self, frame: &UNMotionFrame) -> bool {
  let parts = UnmfZFrameParts::from_frame(frame);
  if !parts.has_tracking_data() {
   return false;
  }

  if let Some(head) = parts.head {
   self.head = Some(head);
  }
  if let Some(left_eye) = parts.left_eye {
   self.left_eye = Some(left_eye);
  }
  if let Some(right_eye) = parts.right_eye {
   self.right_eye = Some(right_eye);
  }

  self.timestamp_ms = self.timestamp_ms.max(parts.timestamp_ms);
  self.confidence = parts.confidence;
  self.active = parts.active;
  self.dirty = true;
  true
 }

 fn take_dirty_snapshot(&mut self) -> Option<TrackingFrame> {
  if !self.dirty {
   return None;
  }

  let frame = self.snapshot()?;
  self.dirty = false;
  Some(frame)
 }

 fn snapshot(&self) -> Option<TrackingFrame> {
  let head = self.head?;
  let left_eye = self.left_eye;
  let right_eye = self.right_eye;

  Some(TrackingFrame::from_raw(RawTrackingFrame {
   timestamp_ms: self.timestamp_ms,
   head_yaw_deg: head.yaw_deg,
   head_pitch_deg: head.pitch_deg,
   head_roll_deg: head.roll_deg,
   eye_yaw_deg: None,
   eye_pitch_deg: None,
   left_eye_yaw_deg: left_eye.map(|rotation| rotation.yaw_deg),
   left_eye_pitch_deg: left_eye.map(|rotation| rotation.pitch_deg),
   right_eye_yaw_deg: right_eye.map(|rotation| rotation.yaw_deg),
   right_eye_pitch_deg: right_eye.map(|rotation| rotation.pitch_deg),
   reported_confidence: Some(self.confidence),
   reported_active: Some(self.active),
  }))
 }
}

#[derive(Debug, Clone, Copy)]
struct UnmfZFrameParts {
 timestamp_ms: u64,
 head: Option<RotationDeg>,
 left_eye: Option<RotationDeg>,
 right_eye: Option<RotationDeg>,
 confidence: f32,
 active: bool,
}

impl UnmfZFrameParts {
 fn from_frame(frame: &UNMotionFrame) -> Self {
  let (left_eye, right_eye) = eye_rotation_deg(frame);
  Self {
   timestamp_ms: frame_timestamp_ms(frame),
   head: head_rotation_deg(frame),
   left_eye,
   right_eye,
   confidence: frame_confidence(frame),
   active: frame_active(frame),
  }
 }

 fn has_tracking_data(&self) -> bool {
  self.head.is_some() || self.left_eye.is_some() || self.right_eye.is_some()
 }
}

fn frame_has_usable_signal(frame: &UNMotionFrame) -> bool {
 frame.signals.iter().any(signal_is_usable_scalar)
}

#[derive(Debug, Clone, Copy, Default)]
struct RotationDeg {
 yaw_deg: f32,
 pitch_deg: f32,
 roll_deg: f32,
}

fn frame_timestamp_ms(frame: &UNMotionFrame) -> u64 {
 let timestamp_ns = frame.header.frame_timestamp_ns.max(frame.header.capture_timestamp_ns);
 if timestamp_ns == 0 {
  now_millis()
 } else {
  timestamp_ns / 1_000_000
 }
}

fn head_rotation_deg(frame: &UNMotionFrame) -> Option<RotationDeg> {
 humanoid_bone_rotation(frame, HumanoidBone::Head)
  .or_else(|| frame.face.as_ref().and_then(|face| transform_rotation_deg(face.head.as_ref()?)))
  .or_else(|| head_rotation_from_signals(frame))
}

fn eye_rotation_deg(frame: &UNMotionFrame) -> (Option<RotationDeg>, Option<RotationDeg>) {
 let left_bone = humanoid_bone_rotation(frame, HumanoidBone::LeftEye);
 let right_bone = humanoid_bone_rotation(frame, HumanoidBone::RightEye);
 if left_bone.is_some() || right_bone.is_some() {
  return (left_bone, right_bone);
 }

 let Some(eyes) = frame.eyes.as_ref() else {
  return eye_rotation_from_signals(frame);
 };

 let combined = eyes.combined_gaze.as_ref().and_then(gaze_rotation_deg);
 let left = eyes.left_gaze.as_ref().and_then(gaze_rotation_deg).or(combined);
 let right = eyes.right_gaze.as_ref().and_then(gaze_rotation_deg).or(combined);
 if left.is_some() || right.is_some() {
  return (left, right);
 }

 eye_rotation_from_signals(frame)
}

fn humanoid_bone_rotation(frame: &UNMotionFrame, bone: HumanoidBone) -> Option<RotationDeg> {
 let sample = frame
  .body
  .as_ref()?
  .humanoid
  .as_ref()?
  .bones
  .iter()
  .find(|sample| sample.bone == bone && sample_is_usable(sample))?;
 transform_rotation_deg(&sample.transform)
}

fn sample_is_usable(sample: &BoneSample) -> bool {
 matches!(sample.state, SampleState::Valid | SampleState::Inferred | SampleState::Held) && sample.confidence > 0.0
}

fn transform_rotation_deg(transform: &TransformSample) -> Option<RotationDeg> {
 let rotation = transform.rotation?;
 quaternion_to_rotation_deg(rotation.x, rotation.y, rotation.z, rotation.w)
}

fn head_rotation_from_signals(frame: &UNMotionFrame) -> Option<RotationDeg> {
 let yaw = scalar_signal(frame, SIGNAL_HEAD_YAW).unwrap_or(0.0);
 let pitch = scalar_signal(frame, SIGNAL_HEAD_PITCH).unwrap_or(0.0);
 let roll = scalar_signal(frame, SIGNAL_HEAD_ROLL).unwrap_or(0.0);
 if yaw == 0.0 && pitch == 0.0 && roll == 0.0 {
  return None;
 }

 Some(RotationDeg {
  yaw_deg: yaw.clamp(-1.0, 1.0) * SIGNAL_HEAD_YAW_MAX_DEG,
  pitch_deg: -pitch.clamp(-1.0, 1.0) * SIGNAL_HEAD_PITCH_MAX_DEG,
  roll_deg: -roll.clamp(-1.0, 1.0) * SIGNAL_HEAD_ROLL_MAX_DEG,
 })
}

fn eye_rotation_from_signals(frame: &UNMotionFrame) -> (Option<RotationDeg>, Option<RotationDeg>) {
 let left = eye_side_rotation_from_signals(frame, SIGNAL_EYE_LEFT_YAW, SIGNAL_EYE_LEFT_PITCH);
 let right = eye_side_rotation_from_signals(frame, SIGNAL_EYE_RIGHT_YAW, SIGNAL_EYE_RIGHT_PITCH);
 if left.is_some() || right.is_some() {
  return (left, right);
 }

 let yaw = scalar_signal(frame, SIGNAL_EYE_YAW);
 let pitch = scalar_signal(frame, SIGNAL_EYE_PITCH);
 let combined = match (yaw, pitch) {
  (Some(yaw), Some(pitch)) => Some(RotationDeg {
   yaw_deg: yaw.clamp(-1.0, 1.0) * SIGNAL_EYE_MAX_ANGLE_DEG,
   pitch_deg: pitch.clamp(-1.0, 1.0) * SIGNAL_EYE_MAX_ANGLE_DEG,
   roll_deg: 0.0,
  }),
  _ => None,
 };
 (combined, combined)
}

fn eye_side_rotation_from_signals(frame: &UNMotionFrame, yaw_name: &str, pitch_name: &str) -> Option<RotationDeg> {
 let yaw = scalar_signal(frame, yaw_name)?;
 let pitch = scalar_signal(frame, pitch_name)?;
 Some(RotationDeg {
  yaw_deg: yaw.clamp(-1.0, 1.0) * SIGNAL_EYE_MAX_ANGLE_DEG,
  pitch_deg: pitch.clamp(-1.0, 1.0) * SIGNAL_EYE_MAX_ANGLE_DEG,
  roll_deg: 0.0,
 })
}

fn scalar_signal(frame: &UNMotionFrame, name: &str) -> Option<f32> {
 frame.signals.iter().find_map(|signal| {
  if signal.name == name && signal_is_usable_scalar(signal) {
   match signal.value {
    MotionSignalValue::Scalar(value) => Some(value),
    _ => None,
   }
  } else {
   None
  }
 })
}

fn signal_is_usable_scalar(signal: &un_motion_frame::MotionSignal) -> bool {
 matches!(signal.state, SampleState::Valid | SampleState::Inferred | SampleState::Held)
  && signal.confidence > 0.0
  && matches!(signal.value, MotionSignalValue::Scalar(_))
}

fn gaze_rotation_deg(gaze: &GazeSample) -> Option<RotationDeg> {
 let direction = gaze.direction;
 if !direction.x.is_finite() || !direction.y.is_finite() || !direction.z.is_finite() {
  return None;
 }

 let length = (direction.x * direction.x + direction.y * direction.y + direction.z * direction.z).sqrt();
 if length <= f32::EPSILON {
  return None;
 }

 let x = direction.x / length;
 let y = direction.y / length;
 let z = direction.z / length;
 Some(RotationDeg {
  yaw_deg: x.atan2(z.abs().max(f32::EPSILON)).to_degrees(),
  pitch_deg: y.atan2((x * x + z * z).sqrt().max(f32::EPSILON)).to_degrees(),
  roll_deg: 0.0,
 })
}

fn quaternion_to_rotation_deg(x: f32, y: f32, z: f32, w: f32) -> Option<RotationDeg> {
 let quat = Quat::from_xyzw(x, y, z, w);
 if !quat.is_finite() {
  return None;
 }

 let normalized = quat.normalize();
 if !normalized.is_finite() {
  return None;
 }

 let (yaw_rad, pitch_rad, roll_rad) = normalized.to_euler(EulerRot::YXZ);
 Some(RotationDeg {
  yaw_deg: yaw_rad.to_degrees(),
  pitch_deg: pitch_rad.to_degrees(),
  roll_deg: roll_rad.to_degrees(),
 })
}

fn frame_confidence(frame: &UNMotionFrame) -> f32 {
 [
  frame.body.as_ref().map(|body| body.confidence),
  frame.face.as_ref().map(|face| face.confidence),
  frame.eyes.as_ref().map(|eyes| eyes.confidence),
 ]
 .into_iter()
 .flatten()
 .fold(1.0_f32, f32::min)
 .clamp(0.0, 1.0)
}

fn frame_active(frame: &UNMotionFrame) -> bool {
 let states = [
  frame.body.as_ref().map(|body| body.tracking_state),
  frame.face.as_ref().map(|face| face.tracking_state),
  frame.eyes.as_ref().map(|eyes| eyes.tracking_state),
 ];

 states.into_iter().flatten().any(|state| {
  matches!(
   state,
   UnmfTrackingState::Valid | UnmfTrackingState::Partial | UnmfTrackingState::Recovering
  )
 })
  || frame_has_usable_signal(frame)
}

fn now_millis() -> u64 {
 SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default().as_millis() as u64
}

#[cfg(test)]
mod tests {
 use super::*;
 use un_motion_frame::{BodyMotion, HumanoidPose, MotionSignal, Quatf, TransformSample};

 #[test]
 fn direct_connection_is_opt_in() {
  let automatic = ReceiverOptions::default();
  assert_eq!(automatic.connect_address, None);
  let direct = ReceiverOptions {
   connect_address: Some("192.168.1.20:39542".to_owned()),
   ..ReceiverOptions::default()
  };
  assert_eq!(direct.connect_address.as_deref(), Some("192.168.1.20:39542"));
 }

 fn rotation_sample(bone: HumanoidBone, yaw_deg: f32, pitch_deg: f32, roll_deg: f32) -> BoneSample {
  let quat = Quat::from_euler(EulerRot::YXZ, yaw_deg.to_radians(), pitch_deg.to_radians(), roll_deg.to_radians());
  BoneSample {
   bone,
   transform: TransformSample {
    translation: None,
    rotation: Some(Quatf {
     x: quat.x,
     y: quat.y,
     z: quat.z,
     w: quat.w,
    }),
    scale: None,
    linear_velocity: None,
    angular_velocity: None,
   },
   confidence: 1.0,
   source_index: None,
   state: SampleState::Valid,
  }
 }

 #[test]
 fn converts_head_and_eye_bones_to_tracking_frame() {
  let mut frame = UNMotionFrame::new(7);
  frame.header.frame_timestamp_ns = 123_000_000;
  frame.body = Some(BodyMotion {
   tracking_state: UnmfTrackingState::Valid,
   confidence: 0.9,
   humanoid: Some(HumanoidPose {
    root: None,
    bones: vec![
     rotation_sample(HumanoidBone::Head, 10.0, -4.0, 1.0),
     rotation_sample(HumanoidBone::LeftEye, 6.0, -2.0, 0.0),
     rotation_sample(HumanoidBone::RightEye, 8.0, -3.0, 0.0),
    ],
   }),
  });

  let tracking = tracking_frame_from_unmotion_frame(&frame).expect("tracking frame");
  assert_eq!(tracking.timestamp_ms, 123);
  assert!((tracking.head_yaw_deg - 10.0).abs() < 0.1);
  assert!((tracking.head_pitch_deg + 4.0).abs() < 0.1);
  assert!((tracking.left_eye_yaw_deg - 6.0).abs() < 0.1);
  assert!((tracking.right_eye_pitch_deg + 3.0).abs() < 0.1);
  assert!(tracking.active);
  assert!(tracking.confidence < 0.9);
  assert!(tracking.confidence > 0.85);
 }

 #[test]
 fn ignores_frame_without_head_pose() {
  let frame = UNMotionFrame::new(8);
  assert!(tracking_frame_from_unmotion_frame(&frame).is_none());
 }

 #[test]
 fn converts_signal_only_head_and_eyes_to_tracking_frame() {
  let mut frame = UNMotionFrame::new(9);
  frame.signals = vec![
   scalar_signal_sample("head.yaw", 0.5),
   scalar_signal_sample("head.pitch", -0.25),
   scalar_signal_sample("eye.left.yaw", 0.2),
   scalar_signal_sample("eye.left.pitch", -0.1),
   scalar_signal_sample("eye.right.yaw", 0.3),
   scalar_signal_sample("eye.right.pitch", -0.2),
  ];

  let tracking = tracking_frame_from_unmotion_frame(&frame).expect("tracking frame");
  assert!(tracking.head_yaw_deg > 24.0);
  assert!(tracking.head_pitch_deg > 9.0);
  assert!((tracking.left_eye_yaw_deg - 7.0).abs() < 0.01);
  assert!((tracking.right_eye_yaw_deg - 10.5).abs() < 0.01);
  assert!((tracking.left_eye_pitch_deg + 3.5).abs() < 0.01);
  assert!((tracking.right_eye_pitch_deg + 7.0).abs() < 0.01);
  assert!(tracking.active);
 }

 #[test]
 fn accumulates_split_head_and_eye_frames() {
  let mut head_frame = UNMotionFrame::new(10);
  head_frame.header.frame_timestamp_ns = 200_000_000;
  head_frame.body = Some(BodyMotion {
   tracking_state: UnmfTrackingState::Valid,
   confidence: 1.0,
   humanoid: Some(HumanoidPose {
    root: None,
    bones: vec![rotation_sample(HumanoidBone::Head, 12.0, -5.0, 1.0)],
   }),
  });

  let mut eye_frame = UNMotionFrame::new(11);
  eye_frame.header.frame_timestamp_ns = 201_000_000;
  eye_frame.signals = vec![
   scalar_signal_sample("eye.left.yaw", 0.4),
   scalar_signal_sample("eye.left.pitch", -0.2),
   scalar_signal_sample("eye.right.yaw", 0.5),
   scalar_signal_sample("eye.right.pitch", -0.3),
  ];

  let mut accumulator = UnmfZTrackingAccumulator::default();
  assert!(accumulator.apply_frame(&head_frame));
  let head_only = accumulator.take_dirty_snapshot().expect("head frame");
  assert!((head_only.head_yaw_deg - 12.0).abs() < 0.1);
  assert!((head_only.left_eye_yaw_deg - 0.0).abs() < 0.1);

  assert!(accumulator.apply_frame(&eye_frame));
  let combined = accumulator.take_dirty_snapshot().expect("combined frame");
  assert_eq!(combined.timestamp_ms, 201);
  assert!((combined.head_yaw_deg - 12.0).abs() < 0.1);
  assert!((combined.left_eye_yaw_deg - 14.0).abs() < 0.01);
  assert!((combined.right_eye_yaw_deg - 17.5).abs() < 0.01);
  assert!(combined.active);
 }

 fn scalar_signal_sample(name: &str, value: f32) -> MotionSignal {
  MotionSignal {
   name: name.to_owned(),
   value: MotionSignalValue::Scalar(value),
   confidence: 1.0,
   source_index: Some(0),
   state: SampleState::Valid,
  }
 }
}
