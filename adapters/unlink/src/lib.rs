//! Typed UNMF 2 only. Keep legacy signal fallback on the legacy input.
use glam::{EulerRot, Quat};
use un_motion_frame_link::{
 Change, Inbox, Result, link,
 motion::{
  GazeSample, HumanoidBone, Subject, TransformSample,
  live::{
   Channel::{Body, Eyes, Head},
   Item, Value,
  },
 },
};
use unvet_core::model::{RawTrackingFrame, TrackingFrame};
include!("../../../crates/input-unmf-z/src/angles.rs");
/// Independent from whether this update produced a new measurement.
#[derive(Default, Debug, PartialEq, Eq)]
pub struct Available {
 pub head: bool,
 pub eyes: bool,
}
pub struct Tracker(Inbox);
impl Tracker {
 pub fn new(key: &str) -> Result<Self> {
  Ok(Self(Inbox::new(Subject::default(), &[(key, &[Body, Head, Eyes])])?))
 }
 /// Poll also during silence. A false flag invalidates downstream cached input;
 /// it does not mean that the driver looked at the centre.
 pub fn available(&mut self, ns: u64) -> Result<Available> {
  self.0.tick(ns)?;
  let state = self.0.state();
  let rotating = |channel, item| {
   state.get(channel, &item).is_some_and(|(_, o)| match &o.value {
    Value::Head(t) => t.rotation.is_some(),
    Value::Bone(b) => b.transform.rotation.is_some(),
    _ => false,
   })
  };
  Ok(Available {
   head: rotating(Head, Item::Head) || rotating(Body, Item::Bone(HumanoidBone::Head)),
   eyes: [Item::LeftGaze, Item::RightGaze, Item::CombinedGaze]
    .into_iter()
    .any(|item| state.get(Eyes, &item).is_some())
    || [HumanoidBone::LeftEye, HumanoidBone::RightEye]
     .into_iter()
     .any(|b| rotating(Body, Item::Bone(b))),
  })
 }
 pub fn update(&mut self, key: &str, ns: u64, msg: link::Update) -> Result<Option<TrackingFrame>> {
  let Change::Motion(report) = self.0.update(key, ns, msg)? else {
   return Ok(None);
  };
  let state = self.0.state();
  let fresh = |channel, item| {
   report.accepted.contains(&channel)
    && state
     .get(channel, &item)
     .is_some_and(|(s, _)| Some(s) == report.accepted_series.as_ref())
  };
  let bone = |b| {
   state.get(Body, &Item::Bone(b)).and_then(|(_, o)| match &o.value {
    Value::Bone(b) => transform_rotation_deg(&b.transform),
    _ => None,
   })
  };
  let skull = bone(HumanoidBone::Head);
  let head = skull.or_else(|| {
   state.get(Head, &Item::Head).and_then(|(_, o)| match &o.value {
    Value::Head(t) => transform_rotation_deg(t),
    _ => None,
   })
  });
  let measured = head.is_some()
   && if skull.is_some() {
    fresh(Body, Item::Bone(HumanoidBone::Head))
   } else {
    fresh(Head, Item::Head)
   };
  let eye = |item| {
   state.get(Eyes, &item).and_then(|(_, o)| match &o.value {
    Value::CombinedGaze(g) | Value::LeftGaze(g) | Value::RightGaze(g) => gaze_rotation_deg(g),
    _ => None,
   })
  };
  let both = eye(Item::CombinedGaze);
  let mut right = eye(Item::RightGaze).or(both);
  let mut left = eye(Item::LeftGaze).or(both);
  let gaze = left.is_some() || right.is_some();
  if !gaze {
   left = bone(HumanoidBone::LeftEye);
   right = bone(HumanoidBone::RightEye);
  }
  let left = left.or(right);
  let eye_update = if gaze {
   [Item::LeftGaze, Item::RightGaze, Item::CombinedGaze]
    .into_iter()
    .any(|item| fresh(Eyes, item))
  } else {
   [HumanoidBone::LeftEye, HumanoidBone::RightEye]
    .into_iter()
    .any(|bone| fresh(Body, Item::Bone(bone)))
  };
  if !measured && (left.is_none() || !eye_update) {
   return Ok(None);
  }
  let h = head.unwrap_or_default();
  let mut result = TrackingFrame::from_raw(RawTrackingFrame {
   timestamp_ms: ns / 1_000_000,
   head_yaw_deg: h.yaw_deg,
   head_pitch_deg: h.pitch_deg,
   head_roll_deg: h.roll_deg,
   left_eye_yaw_deg: left.map(|v| v.yaw_deg),
   left_eye_pitch_deg: left.map(|v| v.pitch_deg),
   right_eye_yaw_deg: right.map(|v| v.yaw_deg),
   right_eye_pitch_deg: right.map(|v| v.pitch_deg),
   ..Default::default()
  });
  result.parts.missing_head = head.is_none();
  result.parts.held_head = head.is_some() && !measured;
  result.parts.missing_eyes = left.is_none();
  result.eye_pitch_up_positive = left.is_some_and(|v| v.pitch_up_positive);
  Ok(Some(result))
 }
}

pub use unvet_config::{AppConfig, InputConfig, InputSource, UnmfZTopicMode};
pub fn from_input(input: &InputConfig, name: String, key: &str) -> Result<Option<(Tracker, link::Follow)>> {
 if input.source != InputSource::UnmfZ {
  return Ok(None);
 }
 if input.unmf_z_topic_mode != UnmfZTopicMode::Frame || input.unmf_z_connect.as_deref().is_some_and(|s| !s.trim().is_empty()) {
  return Err(std::io::Error::new(
   std::io::ErrorKind::Unsupported,
   "explicit endpoint or topic mapping required",
  ));
 }
 Ok(Some((
  Tracker::new(key)?,
  link::Follow::new(link::Target::Local(name), &input.input_unmf_z_key())?,
 )))
}
