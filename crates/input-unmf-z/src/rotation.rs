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

include!("angles.rs");

fn head_rotation_deg(frame: &UNMotionFrame) -> Option<RotationDeg> {
 humanoid_bone_rotation(frame, HumanoidBone::Head)
  .or_else(|| frame.face.as_ref().and_then(|face| transform_rotation_deg(face.head.as_ref()?)))
  .or_else(|| head_rotation_from_signals(frame))
}

fn eye_rotation_deg(frame: &UNMotionFrame) -> (Option<RotationDeg>, Option<RotationDeg>) {
 // The first that has either eye. Mixing them would mix their signs.
 let measured = frame.parts.eyes.state.is_none_or(is_measured);
 if let Some(eyes) = frame.eyes.as_ref().filter(|_| measured) {
  let combined = eyes.combined_gaze.as_ref().and_then(gaze_rotation_deg);
  let left = eyes.left_gaze.as_ref().and_then(gaze_rotation_deg).or(combined);
  let right = eyes.right_gaze.as_ref().and_then(gaze_rotation_deg).or(combined);
  if left.is_some() || right.is_some() {
   return (left, right);
  }
 }
 let left = humanoid_bone_rotation(frame, HumanoidBone::LeftEye);
 let right = humanoid_bone_rotation(frame, HumanoidBone::RightEye);
 if left.is_some() || right.is_some() {
  return (left, right);
 }
 // Version 1 of U.N. Motion has only these for a camera.
 match eye_rotation_from_signals(frame) {
  (None, None) => (eye_rotation_from_look(frame, true), eye_rotation_from_look(frame, false)),
  eyes => eyes,
 }
}

/// From the ARKit expressions, which say how far an eye turns to each side.
fn eye_rotation_from_look(frame: &UNMotionFrame, left: bool) -> Option<RotationDeg> {
 let side = if left { "Left" } else { "Right" };
 let look = |way: &str| {
  let name = format!("eyeLook{way}{side}");
  let usable = |s: &&un_motion_frame::ExpressionSample| s.name == name && is_measured(s.state) && s.confidence > 0.0 && s.value.is_finite();
  let sample = frame.face.as_ref()?.expressions.iter().find(usable)?;
  Some(sample.value.clamp(0.0, 1.0))
 };
 let ways = [look("In"), look("Out"), look("Up"), look("Down")];
 if ways.iter().all(Option::is_none) {
  return None;
 }
 let [inward, outward, up, down] = ways.map(Option::unwrap_or_default);
 // Inward is to the right for the left eye.
 let right = if left { inward - outward } else { outward - inward };
 Some(RotationDeg {
  yaw_deg: right * SIGNAL_EYE_MAX_ANGLE_DEG,
  pitch_deg: (up - down) * SIGNAL_EYE_MAX_ANGLE_DEG,
  pitch_up_positive: true,
  roll_deg: 0.0,
 })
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

/// Repeated and resting poses would move the mouse or the view while nobody does.
fn is_measured(state: SampleState) -> bool {
 matches!(state, SampleState::Valid | SampleState::Inferred)
}
fn sample_is_usable(sample: &BoneSample) -> bool {
 is_measured(sample.state) && sample.confidence > 0.0
}

fn head_rotation_from_signals(frame: &UNMotionFrame) -> Option<RotationDeg> {
 let yaw = scalar_signal(frame, SIGNAL_HEAD_YAW);
 let pitch = scalar_signal(frame, SIGNAL_HEAD_PITCH);
 let roll = scalar_signal(frame, SIGNAL_HEAD_ROLL);
 if yaw.is_none() && pitch.is_none() && roll.is_none() {
  return None;
 }
 let (yaw, pitch, roll) = (yaw.unwrap_or_default(), pitch.unwrap_or_default(), roll.unwrap_or_default());
 Some(RotationDeg {
  yaw_deg: yaw.clamp(-1.0, 1.0) * SIGNAL_HEAD_YAW_MAX_DEG,
  pitch_deg: -pitch.clamp(-1.0, 1.0) * SIGNAL_HEAD_PITCH_MAX_DEG,
  pitch_up_positive: false,
  roll_deg: -roll.clamp(-1.0, 1.0) * SIGNAL_HEAD_ROLL_MAX_DEG,
 })
}

fn eye_rotation_from_signals(frame: &UNMotionFrame) -> (Option<RotationDeg>, Option<RotationDeg>) {
 let left = eye_side_rotation_from_signals(frame, SIGNAL_EYE_LEFT_YAW, SIGNAL_EYE_LEFT_PITCH);
 let right = eye_side_rotation_from_signals(frame, SIGNAL_EYE_RIGHT_YAW, SIGNAL_EYE_RIGHT_PITCH);
 if left.is_some() || right.is_some() {
  return (left, right);
 }

 let combined = eye_side_rotation_from_signals(frame, SIGNAL_EYE_YAW, SIGNAL_EYE_PITCH);
 (combined, combined)
}

fn eye_side_rotation_from_signals(frame: &UNMotionFrame, yaw_name: &str, pitch_name: &str) -> Option<RotationDeg> {
 let yaw = scalar_signal(frame, yaw_name);
 let pitch = scalar_signal(frame, pitch_name);
 if yaw.is_none() && pitch.is_none() {
  return None;
 }
 let (yaw, pitch) = (yaw.unwrap_or_default(), pitch.unwrap_or_default());
 Some(RotationDeg {
  yaw_deg: yaw.clamp(-1.0, 1.0) * SIGNAL_EYE_MAX_ANGLE_DEG,
  pitch_deg: pitch.clamp(-1.0, 1.0) * SIGNAL_EYE_MAX_ANGLE_DEG,
  pitch_up_positive: true,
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
 is_measured(signal.state) && signal.confidence > 0.0 && matches!(signal.value, MotionSignalValue::Scalar(_))
}
