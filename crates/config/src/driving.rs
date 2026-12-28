//! Driving camera policy, shared by the GUI and CLI. All angles are in degrees.
use super::{BlendReading, InputSource, MappingConfig, MappingCurvePreset};
use serde::{Deserialize, Serialize};
use unvet_core::{
 calibration::NeutralPoseCalibration,
 filter::OutputFrameSmoother,
 mapping::{AxisMappingSettings, ResponseCurvePreset, map_angle_to_normalized},
 model::{OutputFrame, TrackingFrame},
};

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Driving {
 pub enabled: bool,
 pub gaze_assist: bool,
 pub early_deg: f32,
 pub start_deg: f32,
 /// Upward threshold. Legacy profiles use this for both directions.
 pub vertical_deg: f32,
 #[serde(skip_serializing_if = "Option::is_none")]
 pub down_deg: Option<f32>,
 // Positive head yaw is right, pitch is up, before final output inversion.
 #[serde(skip_serializing_if = "Option::is_none")]
 pub right_start_deg: Option<f32>,
 #[serde(skip_serializing_if = "Option::is_none")]
 pub right_sensitivity: Option<f32>,
 #[serde(skip_serializing_if = "Option::is_none")]
 pub up_sensitivity: Option<f32>,
 #[serde(skip_serializing_if = "Option::is_none")]
 pub down_sensitivity: Option<f32>,
 pub sensitivity: f32,
 pub hold: f32,
 pub release_deg: f32,
}

impl Default for Driving {
 fn default() -> Self {
  Self {
   enabled: false,
   gaze_assist: true,
   early_deg: 16.,
   start_deg: 24.,
   right_start_deg: None,
   right_sensitivity: None,
   up_sensitivity: None,
   down_sensitivity: None,

   vertical_deg: 10.,
   down_deg: None,
   sensitivity: 1.,
   hold: 0.72,
   release_deg: 7.,
  }
 }
}
impl Driving {
 pub fn start(self, yaw: f32) -> f32 {
  if yaw > 0. {
   self.right_start_deg.unwrap_or(self.start_deg)
  } else {
   self.start_deg
  }
 }
 pub fn gain(self, yaw: f32) -> f32 {
  if yaw > 0. {
   self.right_sensitivity.unwrap_or(self.sensitivity)
  } else {
   self.sensitivity
  }
 }
 pub fn pitch_gain(self, pitch: f32) -> f32 {
  (if pitch < 0. { self.down_sensitivity } else { self.up_sensitivity }).unwrap_or(1.)
 }
 pub fn down(self) -> f32 {
  self.down_deg.unwrap_or(self.vertical_deg)
 }

 pub fn valid(self) -> bool {
  (2.0..=12.).contains(&self.release_deg)
   && (8.0..=30.).contains(&self.early_deg)
   && (12.0..=36.).contains(&self.start_deg)
   && self.release_deg < self.early_deg
   && (12.0..=36.).contains(&self.start(1.))
   && self.early_deg <= self.start_deg.min(self.start(1.))
   && [self.gain(1.), self.pitch_gain(1.), self.pitch_gain(-1.)]
    .iter()
    .all(|v| (0.5..=2.).contains(v))
   && (0.0..=20.).contains(&self.vertical_deg)
   && (0.0..=20.).contains(&self.down())
   && (0.5..=2.).contains(&self.sensitivity)
   && (0.0..=1.).contains(&self.hold)
 }
}

#[derive(Default, Clone, Copy, Debug, Serialize, PartialEq)]
#[serde(rename_all = "snake_case")]
pub enum DrivingPhase {
 #[default]
 Center,
 Primed,
 Turning,
 Holding,
}

#[derive(Default)]
pub struct ViewMapper {
 last: Option<Driving>,
 dropout: DropoutGuard,
 dir: f32,
 peak: f32,
 previous: f32,
 lead: f32,
 gaze: f32,
 start: f32,
}

/// UNMF/Z can continue reporting an active head when both eye axes
/// collapse to exactly zero. Require a fast, simultaneous inward jump.
/// Keep the last plausible angle briefly, then release even on persistent loss.
#[derive(Default)]
struct DropoutGuard {
 last_head: f32,
 had_gaze: bool,
 zero_time: f32,
 held: Option<f32>,
}
impl DropoutGuard {
 fn update(&mut self, h: f32, zero: bool, dt: f32, c: Driving) -> f32 {
  if !zero || dt >= 0.1 {
   self.zero_time = 0.;
   self.held = None;
   self.had_gaze = !zero;
  } else {
   self.zero_time += dt;
   if self.had_gaze
    && self.zero_time <= 0.12
    && self.last_head.abs() >= c.start(self.last_head)
    && self.last_head.abs() - h.abs() > 7.
    && self.last_head * h > 0.
   {
    self.held.get_or_insert(self.last_head);
   }
  }
  self.last_head = h;
  if let Some(anchor) = self.held {
   if h * anchor <= 0. || h.abs() < c.release_deg || h.abs() >= anchor.abs() || self.zero_time >= 0.30 {
    self.held = None;
   } else {
    return h + (anchor - h) * (1. - ease((self.zero_time - 0.12) / 0.18));
   }
  }
  h
 }
}

fn ease(t: f32) -> f32 {
 let u = t.clamp(0., 1.);
 u * u * (3. - 2. * u)
}
fn signed(angle: f32, invert: bool) -> f32 {
 if invert { -angle } else { angle }
}

impl ViewMapper {
 pub fn reset(&mut self) {
  *self = Self::default();
 }

 /// Preserve a latched turn only for changes that leave all trigger rules intact.
 pub fn retune(&mut self, previous: super::Blend, next: super::Blend) -> bool {
  let (Some(old), Some(new)) = (previous.driving, next.driving) else {
   return false;
  };
  if !old.enabled || self.last != Some(old) || !next.valid() {
   return false;
  }
  let tuned = Driving {
   sensitivity: new.sensitivity,
   right_sensitivity: new.right_sensitivity,
   up_sensitivity: new.up_sensitivity,
   down_sensitivity: new.down_sensitivity,

   hold: new.hold,
   vertical_deg: new.vertical_deg,
   down_deg: new.down_deg,
   ..old
  };
  if (super::Blend {
   driving: Some(tuned),
   ..previous
  })
   != next
  {
   return false;
  }
  self.last = Some(tuned);
  true
 }

 // Only a head crossing starts a turn. After that the eyes are free to scan
 // the display. Retention depends on angular excursion, never a timer.
 fn yaw(&mut self, c: Driving, h: f32, e: f32, dt: f32) -> (f32, DrivingPhase) {
  if h.abs() < c.release_deg || h * self.dir < 0. {
   self.dir = 0.;
   self.peak = 0.;
  }
  self.lead = self.lead.signum() * (self.lead.abs() - dt).max(0.);
  if c.gaze_assist && e.is_finite() {
   self.gaze += (e - self.gaze) * (1. - (-dt / 0.055).exp());
   if h.abs() < c.early_deg.min(10.) && self.gaze.abs() > 6. {
    self.lead = self.gaze.signum() * 0.55;
   }
  } else {
   self.lead = 0.;
   self.gaze = 0.;
  }
  let angle = h.abs();
  if self.dir == 0. {
   let early = h * self.lead > 0. && angle >= c.early_deg && self.previous.abs() < c.early_deg;
   if early || angle >= c.start(h) {
    self.dir = h.signum();
    self.start = if early { c.early_deg } else { c.start(h) };
   }
  }
  self.previous = h;
  if self.dir == 0. {
   return (
    0.,
    if self.lead != 0. {
     DrivingPhase::Primed
    } else {
     DrivingPhase::Center
    },
   );
  }
  self.peak = self.peak.max(angle).min(45.);
  let retained = ((self.peak - angle).max(0.) * c.hold).min(7.) * ease((self.peak - self.start) / 9.) * ease((angle - c.release_deg) / 12.);
  let drive = (angle - self.start).max(0.) + retained;
  let yaw = self.dir * 35. * (drive * c.gain(self.dir) / 17.).tanh() * ease(drive / 5.) * 32. / 35.;
  (
   yaw,
   if retained > 0.5 {
    DrivingPhase::Holding
   } else {
    DrivingPhase::Turning
   },
  )
 }

 pub fn map(
  &mut self,
  raw: TrackingFrame,
  calibration: &NeutralPoseCalibration,
  mapping: &MappingConfig,
  source: InputSource,
  dt: f32,
  sm: &mut OutputFrameSmoother,
 ) -> (OutputFrame, BlendReading) {
  let frame = calibration.apply(raw);
  let blend = mapping.blend();
  let mut reading = blend.read(frame, source);
  let mode = blend.driving.filter(|d| d.enabled);
  if self.last != mode {
   self.reset();
   sm.reset();
   sm.set_alpha(mapping.smoothing_alpha);
   self.last = mode;
  }
  if let Some(c) = mode {
   let h = signed(reading.head[0], blend.invert_head_yaw);
   let p = signed(reading.head[1], blend.invert_head_pitch);
   if frame.parts.missing_head || !frame.active || !h.is_finite() || !p.is_finite() || !dt.is_finite() || dt >= 0.25 {
    self.reset();
    sm.reset();
    reading.mixed = [0.; 2];
    return (OutputFrame::default(), reading);
   }
   let dt = dt.max(0.001);
   let mut gaze = reading.eye[0];
   let mut guarded = h;
   if source == InputSource::UnmfZ {
    let zero = raw.eye_yaw_deg == 0. && raw.eye_pitch_deg == 0.;
    // Do not arm a turn from a missing gaze or a previously saved
    // extreme side-glance offset. Leave the saved profile untouched.
    if frame.parts.missing_eyes {
     self.lead = 0.;
     self.gaze = 0.;
     gaze = 0.;
    } else if zero {
     // Looking back at the monitor must not cancel a recent lead.
     // A zero pair cannot create or refresh one.
     self.gaze = 0.;
     gaze = 0.;
    } else if (raw.eye_yaw_deg - gaze).abs() > 12. {
     gaze = raw.eye_yaw_deg;
    }
    reading.eye[0] = gaze;
    guarded = self.dropout.update(h, zero, dt, c);
   }
   let (yaw, phase) = self.yaw(c, guarded, signed(gaze, blend.invert_eye_yaw), dt);
   // Head pitch is positive up after source normalization and head inversion.
   let threshold = if p < 0. { c.down() } else { c.vertical_deg };
   let pitch = (p.abs() - threshold).max(0.);
   reading.mixed = [yaw, p.signum() * 25. * (pitch * c.pitch_gain(p) / 13.).tanh() * ease(pitch / 4.)];
   reading.phase = phase;
   let tau = 0.065 - 0.038 * ease((22. - h.abs()) / 12.);
   sm.set_alpha(1. - (-dt / tau).exp());
  }
  (map_angles(frame, mapping, reading.mixed), reading)
 }
}

fn map_angles(frame: TrackingFrame, mapping: &MappingConfig, [mixed_yaw, mixed_pitch]: [f32; 2]) -> OutputFrame {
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

#[cfg(test)]
mod tests {
 use super::*;
 use crate::{AppConfig, MappingProfile};
 fn map(vm: &mut ViewMapper, sm: &mut OutputFrameSmoother, m: &MappingConfig, h: f32, e: f32, dt: f32) -> (f32, DrivingPhase) {
  let f = TrackingFrame {
   head_yaw_deg: h,
   eye_yaw_deg: e,
   active: true,
   confidence: 1.,
   ..Default::default()
  };
  let (o, r) = vm.map(f, &NeutralPoseCalibration::default(), m, InputSource::UnmfZ, dt, sm);
  (sm.update(o).look_yaw_norm, r.phase)
 }
 #[test]
 fn direction_tuning_is_independent_and_legacy_is_symmetric() {
  let old: Driving = toml::from_str("enabled=true\nstart_deg=24.0\nsensitivity=1.0").unwrap();
  let tuned = Driving {
   right_start_deg: Some(20.),
   right_sensitivity: Some(1.3),
   up_sensitivity: Some(0.8),
   down_sensitivity: Some(1.2),
   ..old
  };
  assert!(tuned.valid());
  assert!(
   !Driving {
    right_start_deg: Some(15.),
    ..tuned
   }
   .valid()
  );
  assert!(
   !Driving {
    up_sensitivity: Some(f32::NAN),
    ..tuned
   }
   .valid()
  );
  let run = |d: Driving, h, p: f32| {
   let mut m = MappingConfig::default();
   let mut b = m.blend();
   b.driving = Some(d);
   m.independent_blend = Some(b);
   let f = TrackingFrame {
    head_yaw_deg: h,
    head_pitch_deg: -p,
    active: true,
    confidence: 1.,
    ..Default::default()
   };
   ViewMapper::default()
    .map(
     f,
     &NeutralPoseCalibration::default(),
     &m,
     InputSource::UnmfZ,
     0.016,
     &mut OutputFrameSmoother::new(0.18),
    )
    .1
    .mixed
  };
  assert_eq!(run(tuned, -22., 0.)[0], 0.);
  assert!(run(tuned, 22., 0.)[0] > 0.);
  assert_eq!(run(tuned, -32., 0.), run(old, -32., 0.));
  assert!(run(tuned, 32., 0.)[0] > run(old, 32., 0.)[0]);
  assert!(run(tuned, 0., 17.)[1] < run(old, 0., 17.)[1]);
  assert!(run(tuned, 0., -17.)[1] < run(old, 0., -17.)[1]);
  assert_eq!(run(old, -32., 0.)[0], -run(old, 32., 0.)[0]);
  for (h, p) in [(-30., 0.), (30., 0.), (0., 17.), (0., -17.)] {
   println!("head {h},{p}: {:?} -> {:?}", run(old, h, p), run(tuned, h, p));
  }
 }
 #[test]
 fn driving_preserves_directional_yaw_gain() {
  let mut m = MappingConfig::default();
  let mut b = m.blend();
  b.driving = Some(Driving {
   enabled: true,
   ..Default::default()
  });
  m.independent_blend = Some(b);
  let response = |m: &MappingConfig| {
   [36., -36.].map(|h| {
    let mut vm = ViewMapper::default();
    let mut sm = OutputFrameSmoother::new(0.18);
    (0..60).map(|_| map(&mut vm, &mut sm, m, h, 0., 1. / 60.).0.abs()).last().unwrap()
   })
  };
  let reference = response(&m);
  assert!(reference.iter().all(|v| *v > 0.1));
  m.yaw_pos_output_multiplier *= 0.5;
  let a = response(&m);
  m.yaw_neg_output_multiplier *= 0.5;
  let b = response(&m);
  assert_eq!(a.iter().zip(reference).filter(|(v, r)| **v == *r).count(), 1);
  for i in 0..2 {
   assert!((b[i] - reference[i] * 0.5).abs() < 0.001);
  }
 }
 #[test]
 fn asymmetric_pitch_is_independent_of_output_inversion() {
  for source in [InputSource::UnmfZ, InputSource::VmcOsc] {
   let mut m = MappingConfig::default();
   let mut b = m.blend();
   let mut d = Driving {
    enabled: true,
    vertical_deg: 7.,
    ..Default::default()
   };
   assert_eq!(d.down(), 7.);
   d.down_deg = Some(14.);
   assert!(!Driving { down_deg: Some(21.), ..d }.valid());
   b.driving = Some(d);
   m.independent_blend = Some(b);
   for flip in [false, true] {
    m.invert_output_pitch = flip;
    for (p, expected) in [(7., 0.), (10., 1.), (-10., 0.), (-14., 0.), (-17., -1.)] {
     let f = TrackingFrame {
      head_pitch_deg: -p,
      active: true,
      confidence: 1.,
      ..Default::default()
     };
     let (_, r) = ViewMapper::default().map(
      f,
      &NeutralPoseCalibration::default(),
      &m,
      source,
      0.02,
      &mut OutputFrameSmoother::new(0.18),
     );
     if expected == 0. {
      assert_eq!(r.mixed[1], 0.)
     } else {
      assert_eq!(r.mixed[1].signum(), expected)
     }
    }
   }
  }
 }
 #[test]
 fn missing_eyes_cancel_a_pending_turn_and_missing_head_stops_output() {
  let mut m = MappingConfig::default();
  let mut b = m.blend();
  b.driving = Some(Driving {
   enabled: true,
   ..Default::default()
  });
  m.independent_blend = Some(b);
  let mut vm = ViewMapper::default();
  let mut sm = OutputFrameSmoother::new(0.18);
  for _ in 0..12 {
   map(&mut vm, &mut sm, &m, 0., 22., 0.016);
  }
  assert!(vm.lead > 0.);
  let mut f = TrackingFrame {
   active: true,
   confidence: 1.,
   ..Default::default()
  };
  f.parts.missing_eyes = true;
  vm.map(f, &NeutralPoseCalibration::default(), &m, InputSource::UnmfZ, 0.016, &mut sm);
  assert_eq!(vm.lead, 0.);
  assert_eq!(map(&mut vm, &mut sm, &m, 20., 0., 0.016).0, 0.);
  assert!(map(&mut vm, &mut sm, &m, 34., 0., 0.016).0 > 0.);
  f.parts.missing_eyes = false;
  f.parts.missing_head = true;
  f.eye_yaw_deg = 25.;
  let (out, r) = vm.map(f, &NeutralPoseCalibration::default(), &m, InputSource::UnmfZ, 0.016, &mut sm);
  assert!(!out.active && r.missing_head && r.input_valid);
  assert_eq!(out.look_yaw_norm, 0.);
 }
 #[test]
 fn gaze_primes_but_only_the_head_can_turn() {
  for direction in [-1., 1.] {
   let mut m = MappingConfig::default();
   let mut b = m.blend();
   b.driving = Some(Driving {
    enabled: true,
    ..Default::default()
   });
   m.independent_blend = Some(b);
   let mut vm = ViewMapper::default();
   let mut sm = OutputFrameSmoother::new(0.18);
   for _ in 0..40 {
    assert_eq!(map(&mut vm, &mut sm, &m, 0., direction * 28., 0.016).0, 0.);
   }
   let mut out = 0.;
   for _ in 0..50 {
    out = map(&mut vm, &mut sm, &m, direction * 30., 0., 0.016).0;
   }
   assert!(out * direction > 0.58);
   let (held, phase) = map(&mut vm, &mut sm, &m, direction * 24., -30. * direction, 0.016);
   assert_eq!(phase, DrivingPhase::Holding);
   assert!(held * direction > 0.52);
   for _ in 0..12 {
    out = map(&mut vm, &mut sm, &m, 0., 0., 0.016).0;
   }
   assert!(out.abs() < 0.001);
   assert_eq!(map(&mut vm, &mut sm, &m, 35., 0., 0.4).0, 0.);
   assert_eq!(map(&mut vm, &mut sm, &m, 20., 0., 0.016).0, 0.);
   assert!(map(&mut vm, &mut sm, &m, 35., 0., 0.016).0 > 0.);
   b.driving.as_mut().unwrap().enabled = false;
   m.independent_blend = Some(b);
   assert_eq!(map(&mut vm, &mut sm, &m, 0., 0., 0.016).0, 0.);
  }
 }
 #[test]
 fn head_only_and_gaze_assist_work_at_low_frame_rates() {
  let mut m = MappingConfig::default();
  let mut b = m.blend();
  let mut sm = OutputFrameSmoother::new(0.18);
  for assist in [false, true] {
   b.driving = Some(Driving {
    enabled: true,
    gaze_assist: assist,
    ..Default::default()
   });
   m.independent_blend = Some(b);
   let mut vm = ViewMapper::default();
   assert_eq!(map(&mut vm, &mut sm, &m, 0., 20., 0.125).0, 0.);
   assert_eq!(map(&mut vm, &mut sm, &m, 21., 0., 0.125).0 > 0., assist);
   assert!(map(&mut vm, &mut sm, &m, 32., 0., 0.125).0 > 0.);
   assert_eq!(map(&mut vm, &mut sm, &m, 21., 0., 0.25).0, 0.);
   assert_eq!(map(&mut vm, &mut sm, &m, 21., 0., 0.125).0, 0.);
  }
 }
 #[test]
 fn dropout_requires_coincident_collapse_and_respects_real_returns() {
  for sign in [-1., 1.] {
   let c = Driving::default();
   let mut g = DropoutGuard::default();
   let mut step = |angle: f32, zero| sign * g.update(angle * sign, zero, 0.016, c);
   assert_eq!(step(32., true), 32.);
   assert_eq!(step(9., true), 9.); // head only
   assert_eq!(step(32., false), 32.);
   assert_eq!(step(9., false), 9.); // tracked return
   step(32., false);
   assert_eq!(step(31., true), 31.);
   assert_eq!(step(18., true), 31.);
   assert_eq!(step(9., true), 31.);
   assert_eq!(step(0., true), 0.);
   step(32., false);
   step(9., true);
   assert_eq!(step(-10., true), -10.);
   step(32., false);
   step(9., true);
   assert_eq!(step(16., false), 16.);
   step(32., false);
   let mut last = 32.;
   for _ in 0..24 {
    let x = step(9., true);
    assert!(x <= last && x >= 9.);
    last = x;
   }
   assert_eq!(last, 9.);
  }
 }
 #[test]
 fn extreme_saved_eye_offset_does_not_prime_a_turn_or_modify_normal_mode() {
  let mut m = MappingConfig::default();
  let mut b = m.blend();
  let mut cal = NeutralPoseCalibration::new(true);
  cal.calibrate_from_frame(TrackingFrame {
   eye_yaw_deg: -25.,
   ..Default::default()
  });
  let mut sm = OutputFrameSmoother::new(0.18);
  let mut vm = ViewMapper::default();
  for enabled in [true, false] {
   b.driving = Some(Driving {
    enabled,
    ..Default::default()
   });
   m.independent_blend = Some(b);
   for _ in 0..40 {
    let f = TrackingFrame {
     eye_yaw_deg: 1.,
     active: true,
     confidence: 1.,
     ..Default::default()
    };
    let (o, r) = vm.map(f, &cal, &m, InputSource::UnmfZ, 0.016, &mut sm);
    assert_eq!(r.phase, DrivingPhase::Center);
    assert_eq!(o.look_yaw_norm == 0., enabled);
   }
  }
 }
 #[test]
 fn old_profiles_stay_standard_and_settings_round_trip() {
  let mut cfg = AppConfig::from_toml("").unwrap();
  assert!(cfg.effective_mapping().blend().driving.is_none());
  let before = cfg.clone();
  cfg.mapping_profiles.active = MappingProfile::Ets2;
  let mut b = cfg.effective_mapping().blend();
  b.eye_yaw = 0.25;
  b.driving = Some(Driving {
   enabled: true,
   hold: 0.48,
   ..Default::default()
  });
  cfg.effective_mapping_mut().independent_blend = Some(b);
  let saved = AppConfig::from_toml(&toml::to_string(&cfg).unwrap()).unwrap();
  assert_eq!(saved.effective_mapping().blend(), b);
  assert_eq!(saved.mapping, before.mapping);
  assert_eq!(saved.mapping_profiles.ats, before.mapping_profiles.ats);
  b.driving.as_mut().unwrap().early_deg = 26.;
  cfg.effective_mapping_mut().independent_blend = Some(b);
  assert!(AppConfig::from_toml(&toml::to_string(&cfg).unwrap()).is_err());
 }
}
