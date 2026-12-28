#[derive(Debug, Clone, Copy, Default)]
struct RotationDeg {
 pitch_up_positive: bool,
 yaw_deg: f32,
 pitch_deg: f32,
 roll_deg: f32,
}

fn transform_rotation_deg(transform: &TransformSample) -> Option<RotationDeg> {
 let rotation = transform.rotation?;
 quaternion_to_rotation_deg(rotation.x, rotation.y, rotation.z, rotation.w)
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
  pitch_up_positive: true,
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
  pitch_up_positive: false,
  roll_deg: roll_rad.to_degrees(),
 })
}
