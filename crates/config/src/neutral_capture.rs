use crate::{InputSource, MappingConfig};
use std::time::{Duration, Instant};
use unvet_core::{calibration::NeutralPoseCalibration, model::TrackingFrame};

/// Short, explicitly requested capture. Never recenter while driving on a timer.
#[derive(Default)]
pub struct NeutralCapture {
 requested: Option<Instant>,
 samples: Vec<(Instant, TrackingFrame)>,
}

impl NeutralCapture {
 pub const TIMEOUT: Duration = Duration::from_secs(3);

 pub fn request(&mut self, now: Instant) {
  self.samples.clear();
  self.requested = Some(now);
 }

 pub fn cancel(&mut self) {
  self.requested = None;
  self.samples.clear();
 }

 /// Call even while there are no frames so a stale request cannot fire on reconnect.
 pub fn expire(&mut self, now: Instant) -> bool {
  let expired = self
   .requested
   .is_some_and(|start| now.saturating_duration_since(start) >= Self::TIMEOUT);
  if expired {
   self.cancel();
  }
  expired
 }

 /// Only driving with UNMF/Z uses the multi-frame policy. Legacy mappings
 /// retain their original axis conventions and single-sample behavior.
 pub fn update(
  &mut self,
  now: Instant,
  f: TrackingFrame,
  source: InputSource,
  mapping: &MappingConfig,
  calibration: &mut NeutralPoseCalibration,
 ) -> bool {
  let stable = source == InputSource::UnmfZ && mapping.blend().driving.is_some_and(|c| c.enabled);
  self.collect(now, f, calibration, stable)
 }

 /// Automatic application always requires a stable, fresh multi-frame window.
 pub fn update_stable(&mut self, now: Instant, f: TrackingFrame, calibration: &mut NeutralPoseCalibration) -> bool {
  self.collect(now, f, calibration, true)
 }

 fn collect(&mut self, now: Instant, f: TrackingFrame, calibration: &mut NeutralPoseCalibration, stable: bool) -> bool {
  if self.requested.is_none() || self.expire(now) {
   return false;
  }
  if f.parts.missing_head || !f.active {
   self.samples.clear();
   return false;
  }
  if f.parts.held_head {
   return false;
  }
  if !stable {
   calibration.calibrate_from_frame(f);
   self.cancel();
   return true;
  }
  if !f.head_yaw_deg.is_finite() || !f.head_pitch_deg.is_finite() || !f.head_roll_deg.is_finite() {
   self.samples.clear();
   return false;
  }
  if let Some((last, prev)) = self.samples.last() {
   if now.duration_since(*last) >= Duration::from_millis(250) || (f.timestamp_ms != 0 && f.timestamp_ms < prev.timestamp_ms) {
    self.samples.clear();
   } else if f.timestamp_ms != 0 && f.timestamp_ms == prev.timestamp_ms {
    return false;
   }
  }
  self.samples.push((now, f));
  self.samples.retain(|(at, _)| now.duration_since(*at) <= Duration::from_millis(550));
  if self.samples.len() < 4 || now.duration_since(self.samples[0].0) < Duration::from_millis(350) {
   return false;
  }
  let median = |get: fn(&TrackingFrame) -> f32, spread: f32| {
   let mut a: Vec<_> = self.samples.iter().map(|(_, v)| get(v)).collect();
   if !a.iter().all(|x| x.is_finite()) {
    return None;
   }
   a.sort_unstable_by(f32::total_cmp);
   let trim = a.len() / 10;
   (a[a.len() - 1 - trim] - a[trim] <= spread).then_some(a[a.len() / 2])
  };
  let (Some(yaw), Some(pitch), Some(roll)) = (
   median(|v| v.head_yaw_deg, 4.),
   median(|v| v.head_pitch_deg, 4.),
   median(|v| v.head_roll_deg, 6.),
  ) else {
   return false;
  };
  let old = calibration.offsets();
  let allowed = if calibration.is_calibrated() {
   (yaw - old.head_yaw_offset_deg).abs() <= 15. && (pitch - old.head_pitch_offset_deg).abs() <= 15.
  } else {
   yaw.abs() <= 20. && pitch.abs() <= 30.
  };
  if !allowed {
   return false;
  }
  let mut neutral = TrackingFrame {
   head_yaw_deg: yaw,
   head_pitch_deg: pitch,
   head_roll_deg: roll,
   ..f
  };
  // A stable side glance can last longer than the sampling window.
  // Preserve the previous eye reference independently of head calibration.
  let eyes = median(|v| v.eye_yaw_deg, 12.)
   .filter(|_| self.samples.iter().all(|(_, v)| !v.parts.missing_eyes))
   .zip(median(|v| v.eye_pitch_deg, 12.))
   .filter(|(x, y)| x.abs() <= 12. && y.abs() <= 12. && (*x != 0. || *y != 0.));
  if let Some((x, y)) = eyes {
   neutral.eye_yaw_deg = x;
   neutral.eye_pitch_deg = y;
   neutral.left_eye_yaw_deg = median(|v| v.left_eye_yaw_deg, 16.).unwrap_or(x);
   neutral.right_eye_yaw_deg = median(|v| v.right_eye_yaw_deg, 16.).unwrap_or(x);
   neutral.left_eye_pitch_deg = median(|v| v.left_eye_pitch_deg, 16.).unwrap_or(y);
   neutral.right_eye_pitch_deg = median(|v| v.right_eye_pitch_deg, 16.).unwrap_or(y);
  } else {
   neutral.eye_yaw_deg = old.eye_yaw_offset_deg;
   neutral.eye_pitch_deg = old.eye_pitch_offset_deg;
   neutral.left_eye_yaw_deg = old.left_eye_yaw_offset_deg;
   neutral.right_eye_yaw_deg = old.right_eye_yaw_offset_deg;
   neutral.left_eye_pitch_deg = old.left_eye_pitch_offset_deg;
   neutral.right_eye_pitch_deg = old.right_eye_pitch_offset_deg;
  }
  calibration.calibrate_from_frame(neutral);
  self.cancel();
  true
 }
}

#[cfg(test)]
mod tests {
 use super::*;
 use crate::Driving;
 fn mapping() -> MappingConfig {
  let mut m = MappingConfig::default();
  let mut b = m.blend();
  b.driving = Some(Driving {
   enabled: true,
   ..Default::default()
  });
  m.independent_blend = Some(b);
  m
 }
 #[test]
 fn median_rejects_an_outlier_and_side_glance_keeps_eye_reference() {
  let t = Instant::now();
  let m = mapping();
  let mut c = NeutralCapture::default();
  let mut cal = NeutralPoseCalibration::new(true);
  cal.calibrate_from_frame(TrackingFrame {
   eye_yaw_deg: 2.,
   ..Default::default()
  });
  c.request(t);
  for i in 0..=18 {
   let f = TrackingFrame {
    head_yaw_deg: if i == 9 { 45. } else { -3. },
    eye_yaw_deg: -25.,
    active: true,
    ..Default::default()
   };
   assert_eq!(
    c.update(t + Duration::from_millis(i * 20), f, InputSource::UnmfZ, &m, &mut cal),
    i == 18
   );
  }
  assert_eq!(cal.offsets().head_yaw_offset_deg, -3.);
  assert_eq!(cal.offsets().eye_yaw_offset_deg, 2.);
 }
 #[test]
 fn motion_timeout_and_duplicates_cannot_replace_offsets() {
  let t = Instant::now();
  let m = mapping();
  let mut c = NeutralCapture::default();
  let mut cal = NeutralPoseCalibration::new(true);
  let f = TrackingFrame {
   active: true,
   head_yaw_deg: 2.,
   ..Default::default()
  };
  c.request(t);
  for i in 0..50 {
   let x = TrackingFrame {
    head_yaw_deg: if i % 2 == 0 { 15. } else { -12. },
    ..f
   };
   assert!(!c.update(t + Duration::from_millis(i * 20), x, InputSource::UnmfZ, &m, &mut cal));
  }
  for i in 50..100 {
   assert!(!c.update(
    t + Duration::from_millis(i * 20),
    TrackingFrame { timestamp_ms: 200, ..f },
    InputSource::UnmfZ,
    &m,
    &mut cal
   ));
  }
  assert!(!c.update(t + Duration::from_secs(4), f, InputSource::UnmfZ, &m, &mut cal));
  assert!(!cal.is_calibrated());
 }
 #[test]
 fn eye_updates_cannot_calibrate_a_held_head() {
  let t = Instant::now();
  let m = mapping();
  let mut cal = NeutralPoseCalibration::new(true);
  let mut c = NeutralCapture::default();
  c.request(t);
  for i in 0..12 {
   let mut f = TrackingFrame {
    active: true,
    timestamp_ms: i + 1,
    ..Default::default()
   };
   f.parts.held_head = i > 0 && i < 6;
   f.parts.missing_head = i >= 6;
   assert!(!c.update(t + Duration::from_millis(i * 80), f, InputSource::UnmfZ, &m, &mut cal));
  }
  assert!(!cal.is_calibrated());
 }
 #[test]
 fn head_only_low_fps_and_legacy_inputs() {
  let t = Instant::now();
  let m = mapping();
  let mut c = NeutralCapture::default();
  let mut cal = NeutralPoseCalibration::new(true);
  let f = TrackingFrame {
   active: true,
   head_yaw_deg: 2.,
   ..Default::default()
  };
  c.request(t);
  for i in 0..=3 {
   assert_eq!(
    c.update(t + Duration::from_millis(i * 125), f, InputSource::UnmfZ, &m, &mut cal),
    i == 3
   );
  }
  assert_eq!(cal.offsets().head_yaw_offset_deg, 2.);
  c.request(t);
  assert!(c.update(t, f, InputSource::VmcOsc, &m, &mut cal));
  c.request(t);
  assert!(c.update(t, f, InputSource::UnmfZ, &MappingConfig::default(), &mut cal));
 }
}
