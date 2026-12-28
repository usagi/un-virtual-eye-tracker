use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use glam::{EulerRot, Quat};
use un_motion_frame::{
 BoneSample, GazeSample, HumanoidBone, MotionSignalValue, SampleState, SubjectKind, TrackingState as UnmfTrackingState, TransformSample,
 UNMotionFrame,
};
use un_motion_frame_zenoh::{
 Subscriber, TopicMode, ZenohSubscriberBackend, ZenohTopicStrategy,
 local::{self, Place, Role},
};
use unvet_core::{
 AppError, AppResult,
 model::{RawTrackingFrame, TrackingFrame},
 ports::InputReceiver,
};

pub const UNMF_Z_DEFAULT_BASE_KEY_EXPR: &str = "un-motion/frame";
pub const UNMF_Z_DEFAULT_POLL_TIMEOUT_MS: u64 = 0;
/// A part keeps its first sender. After this silence, another one may take over.
const SENDER_TIMEOUT: Duration = Duration::from_secs(1);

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
 /// Legacy address. Only a loopback literal can be migrated to this PC without pairing.
 pub connect_address: Option<String>,
 /// Where the apps on this PC meet. Trials use one of their own.
 pub place: Place,
}

impl Default for ReceiverOptions {
 fn default() -> Self {
  Self {
   base_key_expr: UNMF_Z_DEFAULT_BASE_KEY_EXPR.to_owned(),
   topic_mode: TopicMode::Frame,
   poll_timeout: Duration::from_millis(UNMF_Z_DEFAULT_POLL_TIMEOUT_MS),
   connect_address: None,
   place: Place::shared(),
  }
 }
}

#[derive(Debug, Clone, Default)]
pub struct ReceiverStats {
 pub last_stream: Option<String>,
 pub messages_received: u64,
 pub frames_emitted: u64,
 pub frames_ignored: u64,
 pub last_frame_timestamp_ms: Option<u64>,
 pub last_subscribe_key_expr: Option<String>,
 pub last_error: Option<String>,
}

struct LocalInput {
 reader: un_motion_frame_link::host::Reader,
 tracker: unvet_link::Tracker,
 start: Instant,
}

pub struct UnmfZReceiver {
 local: Option<LocalInput>,
 options: ReceiverOptions,
 state: ConnectionState,
 active: bool,
 subscriber: Option<Subscriber>,
 backend: Option<ZenohSubscriberBackend>,
 accumulator: UnmfZTrackingAccumulator,
 last_message: Option<Instant>,
 stats: ReceiverStats,
}

impl UnmfZReceiver {
 pub fn new(options: ReceiverOptions) -> Self {
  Self {
   local: None,
   options,
   state: ConnectionState::Disconnected,
   active: false,
   subscriber: None,
   backend: None,
   accumulator: UnmfZTrackingAccumulator::default(),
   last_message: None,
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

 pub fn connect_loopback(&mut self) -> AppResult<()> {
  let port = self.options.connect_address.as_deref()
   .and_then(|v| v.parse::<std::net::SocketAddr>().ok())
   .filter(|a| a.ip().is_loopback() && a.port() != 0)
   .ok_or_else(|| AppError::InvalidState("expected a loopback endpoint".into()))?.port();
  // Diagnostic replay uses a separate IPC namespace, never the user's channels.
  let place = Place::new(format!("unvet-replay-{port}"), 2).map_err(|e| AppError::InvalidState(e.to_string()))?;
  self.open(Some(place))
 }
 pub fn connect(&mut self) -> AppResult<()> {
  if self.options.connect_address.as_deref().and_then(|v| v.parse::<std::net::SocketAddr>().ok())
   .is_some_and(|a| a.ip().is_loopback() && a.port() != 0) {
   self.options.connect_address = None;
  }
  self.open(None)
 }
 fn open(&mut self, replay: Option<Place>) -> AppResult<()> {
  self.disconnect();
  self.stats.last_stream = None;
  self.state = ConnectionState::Connecting;

  if replay.is_none() && let Some(route) = un_motion_frame_link::host::Local::configured(&self.options.base_key_expr)
   .map_err(|e| AppError::InvalidState(e.to_string()))? {
   if route.subject.is_some() || self.options.connect_address.is_some() || self.options.topic_mode != TopicMode::Frame {
    return Err(AppError::InvalidState("UNLink needs one local owner frame route".into()));
   }
   let start = Instant::now();
   let key = &self.options.base_key_expr;
   self.local = Some(LocalInput {
    start,
    tracker: unvet_link::Tracker::new(key).map_err(|e| AppError::InvalidState(e.to_string()))?,
    reader: route.subscribe(key).map_err(|e| AppError::InvalidState(e.to_string()))?,
   });
   self.active = true;
   self.stats.last_subscribe_key_expr = Some(key.clone());
   return Ok(());
  }

  if replay.is_none() && self.options.connect_address.is_some() {
    let message = "Old TCP endpoint unavailable. Clear the address in Input to receive on this PC.";
    self.record_error(message.into());
    return Err(AppError::InvalidState(message.into()));
  }
  let session = local::open_in(replay.as_ref().unwrap_or(&self.options.place), &[], Role::Receiver, None).map(|opened| opened.session)
  .map_err(|error| {
   self.record_error(format!("failed to open UNLink for motion input: {error}"));
   AppError::InvalidState(format!("failed to open UNLink for motion input: {error}"))
  })?;
  let mut backend = ZenohSubscriberBackend::from_session(session);
  let strategy = ZenohTopicStrategy::new(self.options.base_key_expr.clone(), self.options.topic_mode);
  let subscribe_key_expr = strategy.subscribe_key_expr();
  let subscriber = Subscriber::declare_with_v1(&mut backend, strategy).map_err(|error| {
   self.record_error(format!("failed to declare UNLink motion subscriber: {error}"));
   AppError::InvalidState(format!("failed to declare UNLink motion subscriber: {error}"))
  })?;

  self.subscriber = Some(subscriber);
  self.backend = Some(backend);
  self.last_message = None;
  self.accumulator = UnmfZTrackingAccumulator::default();
  self.state = ConnectionState::Receiving;
  self.active = true;
  self.stats.last_error = None;
  self.stats.last_subscribe_key_expr = Some(subscribe_key_expr);
  Ok(())
 }

 pub fn disconnect(&mut self) {
  { self.local = None; }
  self.last_message = None;
  self.accumulator = Default::default();
  self.subscriber = None;
  self.backend = None;
  self.state = ConnectionState::Disconnected;
  self.active = false;
 }

 fn record_error(&mut self, message: String) {
  self.subscriber = None;
  self.backend = None;
  self.last_message = None;
  self.accumulator = UnmfZTrackingAccumulator::default();
  self.state = ConnectionState::Error;
  self.active = false;
  self.stats.last_error = Some(message);
 }

 /// Includes decoded packets without a usable head or gaze.
 pub fn received_within(&self, window: Duration) -> bool {
  self.active && self.last_message.is_some_and(|at| at.elapsed() < window)
 }
 fn process_unmfz_frame(&mut self, frame: &UNMotionFrame) {
  self.last_message = Some(Instant::now());
  if self.stats.last_stream != frame.header.stream_id {
   self.stats.last_stream.clone_from(&frame.header.stream_id);
  }
  self.stats.messages_received = self.stats.messages_received.saturating_add(1);
  if self.accumulator.apply_frame(frame) {
   self.stats.last_error = None;
  } else {
   self.stats.frames_ignored = self.stats.frames_ignored.saturating_add(1);
   self.stats.last_error = Some("UNMF frame did not contain usable head or eye tracking data".to_owned());
  }
 }

 fn record_decode_error(&mut self, error: impl std::fmt::Display) {
  self.stats.frames_ignored = self.stats.frames_ignored.saturating_add(1);
  self.stats.last_error = Some(format!("failed to decode UNMF frame: {error}"));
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
  // Yield to control and shutdown even with a continuously full subscriber.
  for _ in 0..256 {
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
  if let Some(input) = &mut self.local {
   use un_motion_frame_link::link::Update;
   let mut latest = None;
   for _ in 0..64 {
    let (at, event) = match input.reader.poll() {
     Ok(Some(v)) => v,
     Ok(None) => break,
     Err(e) => { self.record_error(e.to_string()); return None; }
    };
    match &event {
     Update::Disconnected { error, .. } => {
      self.state = ConnectionState::Connecting;
      self.stats.last_error = Some(error.to_string());
      self.last_message = None;
     }
     Update::Connected { .. } => {
      self.state = ConnectionState::Receiving;
      self.stats.last_error = None;
     }
     Update::Received { .. } => self.stats.messages_received += 1,
    }
    let ns = at.duration_since(input.start).as_nanos() as u64;
    match input.tracker.update(&self.options.base_key_expr, ns, event) {
     Ok(frame) => {
      if frame.is_some() { self.last_message = Some(at); }
      latest = frame;
     }
     Err(e) => {self.stats.frames_ignored += 1; self.stats.last_error = Some(e.to_string());}
    }
   }
   let frame = latest?;
   if !self.last_message.is_some_and(|at| at.elapsed() < Duration::from_millis(100)) { return None; }
   self.stats.frames_emitted += 1;
   self.stats.last_frame_timestamp_ms = Some(frame.timestamp_ms);
   return Some(frame);
  }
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

/// Who moves a part. Two senders must not pull it to and fro.
#[derive(Debug, Clone, Default)]
struct Holder(Option<(Option<String>, Instant)>);
impl Holder {
 fn takes(&mut self, sender: &Option<String>, now: Instant) -> bool {
  let held = self
   .0
   .as_ref()
   .is_some_and(|(who, at)| who != sender && now.saturating_duration_since(*at) < SENDER_TIMEOUT);
  if !held {
   self.0 = Some((sender.clone(), now));
  }
  !held
 }
}

#[derive(Debug, Clone)]
struct UnmfZTrackingAccumulator {
 last_head: Option<Instant>,
 last_left: Option<Instant>,
 last_right: Option<Instant>,
 head_from: Holder,
 face_head: bool,
 eye_gaze: bool,
 eyes_from: Holder,
 new_head: bool,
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
   last_head: None,
   last_left: None,
   last_right: None,
   head_from: Holder::default(),
   face_head: false,
   eye_gaze: false,
   eyes_from: Holder::default(),
   new_head: false,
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
  self.apply_at(frame, Instant::now())
 }
 fn apply_at(&mut self, frame: &UNMotionFrame, now: Instant) -> bool {
  // A companion on the stream has a body of its own.
  if frame.subject.kind != SubjectKind::Owner {
   return false;
  }
  let mut parts = UnmfZFrameParts::from_frame(frame);
  if parts.head.is_some() && !self.head_from.takes(&frame.sender_id, now) {
   parts.head = None;
  }
  if (parts.left_eye.is_some() || parts.right_eye.is_some()) && !self.eyes_from.takes(&frame.sender_id, now) {
   (parts.left_eye, parts.right_eye) = (None, None);
  }
  // Missing fields can simply be split frames. Only an explicit withdrawal
  // from the current producer invalidates a previously measured part.
  let withdrawn = |a| matches!(a, Some(un_motion_frame::Absence::Disabled | un_motion_frame::Absence::Occluded));
  let held_by_sender = |h: &Holder| h.0.as_ref().is_some_and(|(id, _)| id == &frame.sender_id);
  let clear_head = parts.head.is_none() && self.face_head && withdrawn(frame.parts.face.absence) && held_by_sender(&self.head_from);
  let clear_eyes = parts.left_eye.is_none() && parts.right_eye.is_none() && self.eye_gaze
   && withdrawn(frame.parts.eyes.absence) && held_by_sender(&self.eyes_from);
  if clear_head {
   self.head = None;
   self.last_head = None;
   self.new_head = false;
   self.head_from = Holder::default();
  }
  if clear_eyes {
   self.left_eye = None;
   self.right_eye = None;
   self.last_left = None;
   self.last_right = None;
   self.eyes_from = Holder::default();
  }
  if !parts.has_tracking_data() {
   self.dirty |= clear_head || clear_eyes;
   return clear_head || clear_eyes;
  }

  // Use local monotonic arrivals, never compare clocks across publishers.
  for (sample, last) in [
   (&mut self.head, self.last_head),
   (&mut self.left_eye, self.last_left),
   (&mut self.right_eye, self.last_right),
  ] {
   if last.is_some_and(|at| now.saturating_duration_since(at) >= Duration::from_millis(250)) {
    *sample = None;
   }
  }
  if let Some(head) = parts.head {
   self.new_head = true;
   self.last_head = Some(now);
   self.head = Some(head);
   self.face_head = humanoid_bone_rotation(frame, HumanoidBone::Head).is_none()
    && frame.face.as_ref().and_then(|face| face.head.as_ref()).and_then(transform_rotation_deg).is_some();
  }
  if parts.left_eye.is_some() || parts.right_eye.is_some() {
   self.eye_gaze = frame.eyes.as_ref().is_some_and(|eyes| {
    [eyes.combined_gaze.as_ref(), eyes.left_gaze.as_ref(), eyes.right_gaze.as_ref()].into_iter().flatten().any(|g| gaze_rotation_deg(g).is_some())
   });
  }
  // Never mix cached bone rotations with gaze vectors after a representation change.
  if let (Some(old), Some(new)) = (self.left_eye.or(self.right_eye), parts.left_eye.or(parts.right_eye))
   && old.pitch_up_positive != new.pitch_up_positive
  {
   self.left_eye = None;
   self.right_eye = None;
  }
  if let Some(left_eye) = parts.left_eye {
   self.last_left = Some(now);
   self.left_eye = Some(left_eye);
  }
  if let Some(right_eye) = parts.right_eye {
   self.last_right = Some(now);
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
  self.new_head = false;
  self.dirty = false;
  Some(frame)
 }

 fn snapshot(&self) -> Option<TrackingFrame> {
  if self.head.is_none() && self.left_eye.is_none() && self.right_eye.is_none() {
   return None;
  }
  let head = self.head.unwrap_or_default();
  let left_eye = self.left_eye.or(self.right_eye);
  let right_eye = self.right_eye;

  let mut snapshot = TrackingFrame::from_raw(RawTrackingFrame {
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
  });
  snapshot.parts.missing_head = self.head.is_none();
  snapshot.parts.held_head = self.head.is_some() && !self.new_head;
  snapshot.parts.missing_eyes = left_eye.is_none();
  snapshot.eye_pitch_up_positive = left_eye.or(right_eye).is_some_and(|eye| eye.pitch_up_positive);
  Some(snapshot)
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

fn frame_timestamp_ms(frame: &UNMotionFrame) -> u64 {
 let timestamp_ns = frame.header.frame_timestamp_ns.max(frame.header.capture_timestamp_ns);
 if timestamp_ns == 0 {
  now_millis()
 } else {
  timestamp_ns / 1_000_000
 }
}

include!("rotation.rs");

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
 fn legacy_remote_does_not_subscribe_to_local_motion() {
  let mut receiver = UnmfZReceiver::new(ReceiverOptions {
   connect_address: Some("192.0.2.1:47447".into()),
   ..Default::default()
  });
  assert!(receiver.connect().is_err());
  assert!(receiver.stats().last_subscribe_key_expr.is_none());
  assert!(receiver.connect_loopback().is_err());
 }
 #[test]
 fn direct_connection_is_opt_in() {
  let automatic = ReceiverOptions::default();
  assert_eq!(automatic.connect_address, None);
  let direct = ReceiverOptions {
   connect_address: Some("192.168.1.20:47447".to_owned()),
   ..ReceiverOptions::default()
  };
  assert_eq!(direct.connect_address.as_deref(), Some("192.168.1.20:47447"));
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
  assert!(!tracking.eye_pitch_up_positive);
  assert!((tracking.head_pitch_deg + 4.0).abs() < 0.1);
  assert!((tracking.left_eye_yaw_deg - 6.0).abs() < 0.1);
  assert!((tracking.right_eye_pitch_deg + 3.0).abs() < 0.1);
  assert!(tracking.active);
  assert!(tracking.confidence < 0.9);
  assert!(tracking.confidence > 0.85);
 }

 #[test]
 fn valid_neutral_head_resets_cached_angle_and_single_axis_eye_can_move_alone() {
  let mut acc = UnmfZTrackingAccumulator::default();
  let mut f = UNMotionFrame::new(1);
  f.signals = vec![scalar_signal_sample("eye.right.pitch", 0.2)];
  assert!(acc.apply_frame(&f));
  let eyes = acc.take_dirty_snapshot().unwrap();
  assert_eq!(eyes.head_pitch_deg, 0.);
  assert_eq!(eyes.eye_pitch_deg, 7.);
  assert!(eyes.eye_pitch_up_positive);
  for v in [0.5, 0.] {
   f.signals = vec![scalar_signal_sample("head.pitch", v)];
   assert!(acc.apply_frame(&f));
   assert_eq!(acc.take_dirty_snapshot().unwrap().head_pitch_deg, -v * SIGNAL_HEAD_PITCH_MAX_DEG);
  }
 }

 #[test]
 fn ignores_empty_frame() {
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
  assert!(tracking.eye_pitch_up_positive);
  assert!(tracking.head_pitch_deg > 9.0);
  assert!((tracking.left_eye_yaw_deg - 7.0).abs() < 0.01);
  assert!((tracking.right_eye_yaw_deg - 10.5).abs() < 0.01);
  assert!((tracking.left_eye_pitch_deg + 3.5).abs() < 0.01);
  assert!((tracking.right_eye_pitch_deg + 7.0).abs() < 0.01);
  assert!(tracking.active);
 }

 #[test]
 fn split_parts_expire_independently_and_neutral_is_a_sample() {
  let mut acc = UnmfZTrackingAccumulator::default();
  let mut head = UNMotionFrame::new(1);
  head.signals = vec![scalar_signal_sample("head.yaw", 0.), scalar_signal_sample("head.pitch", 0.)];
  let mut eye = UNMotionFrame::new(1);
  eye.signals = vec![scalar_signal_sample("eye.left.yaw", 0.), scalar_signal_sample("eye.left.pitch", 0.)];
  let t = Instant::now();
  for (ms, msg, missing_head, missing_eyes, held) in [
   (0, &head, false, true, false),
   (80, &eye, false, false, true),
   (250, &eye, true, false, false),
   (270, &head, false, false, false),
   (500, &head, false, true, false),
  ] {
   assert!(acc.apply_at(msg, t + Duration::from_millis(ms)));
   let f = acc.take_dirty_snapshot().unwrap();
   assert_eq!(
    (f.parts.missing_head, f.parts.missing_eyes, f.parts.held_head),
    (missing_head, missing_eyes, held)
   );
  }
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

 #[test]
 fn gaze_pitch_and_eye_bones_keep_their_distinct_conventions() {
  let mut frame = UNMotionFrame::new(123);
  frame.signals = vec![scalar_signal_sample("head.pitch", 0.2)];
  frame.eyes = Some(un_motion_frame::EyeMotion {
   tracking_state: UnmfTrackingState::Valid,
   confidence: 1.0,
   left_gaze: None,
   right_gaze: None,
   blink_left: None,
   blink_right: None,
   combined_gaze: Some(GazeSample {
    origin: None,
    target: None,
    confidence: 1.,
    source_index: None,
    direction: un_motion_frame::Vec3f { x: 0., y: 0.2, z: 1. },
   }),
  });
  let mut acc = UnmfZTrackingAccumulator::default();
  assert!(acc.apply_frame(&frame));
  let gaze = acc.take_dirty_snapshot().unwrap();
  assert!(gaze.eye_pitch_up_positive && gaze.eye_pitch_deg > 0. && gaze.head_pitch_deg < 0.);
  frame.body = Some(BodyMotion {
   tracking_state: UnmfTrackingState::Valid,
   confidence: 1.,
   humanoid: Some(HumanoidPose {
    root: None,
    bones: vec![rotation_sample(HumanoidBone::LeftEye, 0., -5., 0.)],
   }),
  });
  // The gaze goes first. The bone counts once the gaze is only a repeat.
  assert!(acc.apply_frame(&frame));
  assert!(acc.take_dirty_snapshot().unwrap().eye_pitch_up_positive);
  frame.parts.eyes.state = Some(SampleState::Held);
  assert!(acc.apply_frame(&frame));
  let bone = acc.take_dirty_snapshot().unwrap();
  assert!(!bone.eye_pitch_up_positive);
  assert!((bone.eye_pitch_deg + 5.).abs() < 0.01);
 }

 fn with_head(sender: &str, yaw_deg: f32) -> UNMotionFrame {
  let mut frame = UNMotionFrame::new(1);
  frame.sender_id = Some(sender.into());
  frame.body = Some(BodyMotion {
   tracking_state: UnmfTrackingState::Valid,
   confidence: 1.,
   humanoid: Some(HumanoidPose {
    root: None,
    bones: vec![rotation_sample(HumanoidBone::Head, yaw_deg, 0., 0.)],
   }),
  });
  frame
 }
 #[test]
 fn a_companion_and_an_unmeasured_head_do_not_move_the_view() {
  let mut acc = UnmfZTrackingAccumulator::default();
  let mut frame = with_head("a", 20.);
  for kind in [SubjectKind::Companion, SubjectKind::Other, SubjectKind::Unknown] {
   frame.subject.kind = kind;
   assert!(!acc.apply_frame(&frame));
  }
  frame.subject.kind = SubjectKind::Owner;
  for (state, used) in [
   (SampleState::Held, false),
   (SampleState::Decayed, false),
   (SampleState::Fallback, false),
   (SampleState::Inferred, true),
  ] {
   frame.body.as_mut().unwrap().humanoid.as_mut().unwrap().bones[0].state = state;
   assert_eq!(acc.apply_frame(&frame), used, "{state:?}");
  }
 }
 #[test]
 fn a_second_sender_waits_until_the_first_has_been_silent() {
  let mut acc = UnmfZTrackingAccumulator::default();
  let t = Instant::now();
  for (ms, sender, used) in [
   (0, "a", true),
   (10, "b", false),
   (900, "a", true),
   (1800, "b", false),
   (1901, "b", true),
   (1902, "a", false),
  ] {
   assert_eq!(acc.apply_at(&with_head(sender, 5.), t + Duration::from_millis(ms)), used, "{ms}");
  }
 }
 #[test]
 fn look_expressions_turn_both_eyes_the_same_way() {
  let mut frame = UNMotionFrame::new(1);
  let look = |name: &str, value| un_motion_frame::ExpressionSample {
   name: name.into(),
   value,
   confidence: 1.,
   source_index: None,
   state: SampleState::Valid,
  };
  frame.face = Some(un_motion_frame::FaceMotion {
   tracking_state: UnmfTrackingState::Valid,
   confidence: 1.,
   head: None,
   expressions: vec![look("eyeLookInLeft", 0.4), look("eyeLookOutRight", 0.4), look("eyeLookUpLeft", 0.2)],
  });
  let eyes = tracking_frame_from_unmotion_frame(&frame).unwrap();
  assert!((eyes.left_eye_yaw_deg - 14.).abs() < 0.01 && (eyes.right_eye_yaw_deg - 14.).abs() < 0.01);
  assert!((eyes.left_eye_pitch_deg - 7.).abs() < 0.01 && eyes.eye_pitch_up_positive);
 }
 /// Through a named pipe, in both versions of the format, in a place that no real app visits.
 #[test]
 fn hears_an_app_on_this_pc_without_a_port() {
  use un_motion_frame_zenoh::{Publisher, ZenohSessionBackend};
  let place = Place::new(format!("unvet-test-{}", std::process::id()), 2).unwrap();
  let sender = local::open_in(&place, &[], Role::Sender, None).unwrap().session;
  let mut publisher = Publisher::new(ZenohSessionBackend::from_session(sender))
   .with_v1(true)
   .with_strategy(ZenohTopicStrategy::new("unvet/test", TopicMode::Frame));
  let mut receiver = UnmfZReceiver::new(ReceiverOptions {
   base_key_expr: "unvet/test".into(),
   connect_address: Some("127.0.0.1:47447".into()),
   place,
   ..ReceiverOptions::default()
  });
  receiver.connect().unwrap();
  let end = Instant::now() + Duration::from_secs(10);
  let head = loop {
   assert!(Instant::now() < end, "{:?}", receiver.stats());
   publisher.send(&with_head("a", 12.)).unwrap();
   std::thread::sleep(Duration::from_millis(20));
   if let Some(frame) = receiver.poll_frame() {
    break frame;
   }
  };
  assert!((head.head_yaw_deg - 12.).abs() < 0.1);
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

#[cfg(test)]
#[test]
#[ignore = "synthetic UNLink host, requires private endpoint"]
fn unlink_process() {
	let settings = unvet_link::AppConfig::load_or_default(std::path::Path::new(&std::env::var("UNLINK_SETTINGS").unwrap())).unwrap();
	let mut r = UnmfZReceiver::new(ReceiverOptions {
		base_key_expr: settings.input.unmf_z_key,
		place: Place::new(std::env::var("UNLINK_TRIAL").unwrap(), 8).unwrap(),
		..Default::default()
	});
	r.connect().unwrap();
	println!("LINK ready");
	for line in std::io::stdin().lines() {
		let cmd = line.unwrap();
		if cmd == "quit" {
			break;
		}
		match r.poll_frame() {
			Some(f) => println!(
				"LINK pose {} {} {}",
				f.head_yaw_deg.round(),
				f.left_eye_yaw_deg.round(),
				f.parts.missing_head
			),
			None => println!("LINK {:?}", r.state()),
		}
	}
	r.disconnect();
}
