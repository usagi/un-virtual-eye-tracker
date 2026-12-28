use super::{InputSource, MappingBlendPreset, MappingConfig};
use serde::{Deserialize, Serialize};
use unvet_core::{
 mapping::{HeadEyeBlendPreset, resolve_head_eye_mix},
 model::TrackingFrame,
};

/// Each gain is independent; changing eye gain never rescales head movement.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Blend {
 #[serde(default, skip_serializing_if = "Option::is_none")]
 pub driving: Option<crate::Driving>,
 pub head_yaw: f32,
 pub head_pitch: f32,
 pub eye_yaw: f32,
 pub eye_pitch: f32,
 pub invert_head_yaw: bool,
 pub invert_head_pitch: bool,
 pub invert_eye_yaw: bool,
 pub invert_eye_pitch: bool,
}

#[derive(Clone, Copy, Debug, Default, Serialize)]
pub struct BlendReading {
 pub phase: crate::DrivingPhase,
 pub input_valid: bool,
 pub missing_head: bool,
 pub missing_eyes: bool,
 pub head: [f32; 2],
 pub eye: [f32; 2],
 pub mixed: [f32; 2],
}

impl MappingConfig {
 pub fn blend(&self) -> Blend {
  self.independent_blend.unwrap_or_else(|| {
   let preset = match self.head_eye_blend_preset {
    MappingBlendPreset::Custom => HeadEyeBlendPreset::Custom,
    MappingBlendPreset::Balanced => HeadEyeBlendPreset::Balanced,
    MappingBlendPreset::EyeDominant => HeadEyeBlendPreset::EyeDominant,
    MappingBlendPreset::HeadDominant => HeadEyeBlendPreset::HeadDominant,
   };
   let (yaw, pitch) = resolve_head_eye_mix(preset, self.eye_head_mix_yaw, self.eye_head_mix_pitch);
   Blend {
    driving: None,
    head_yaw: 1.0 - yaw,
    head_pitch: 1.0 - pitch,
    eye_yaw: yaw,
    eye_pitch: pitch,
    invert_head_yaw: false,
    invert_head_pitch: false,
    invert_eye_yaw: false,
    invert_eye_pitch: false,
   }
  })
 }
}

impl Blend {
 pub fn valid(&self) -> bool {
  self.driving.is_none_or(crate::Driving::valid)
   && [self.head_yaw, self.head_pitch, self.eye_yaw, self.eye_pitch]
    .iter()
    .all(|v| (0.0..=2.0).contains(v))
 }

 pub fn read(self, f: TrackingFrame, source: InputSource) -> BlendReading {
  // Apply conventions AFTER neutral subtraction so saved raw offsets remain valid.
  let (head, eye) = match source {
   InputSource::IfacialmocapUdp | InputSource::IfacialmocapTcp => ([f.head_pitch_deg, f.head_yaw_deg], [f.eye_pitch_deg, f.eye_yaw_deg]),
   InputSource::VmcOsc | InputSource::UnmfZ => {
    let up = if source == InputSource::UnmfZ && f.eye_pitch_up_positive {
     f.eye_pitch_deg
    } else {
     -f.eye_pitch_deg
    };
    ([f.head_yaw_deg, -f.head_pitch_deg], [f.eye_yaw_deg, up])
   },
  };
  let head = if f.parts.missing_head { [0.; 2] } else { head };
  let eye = if f.parts.missing_eyes { [0.; 2] } else { eye };
  let apply = |value: f32, gain: f32, invert: bool| {
   if gain == 0.0 {
    0.0
   } else if invert {
    -value * gain
   } else {
    value * gain
   }
  };
  BlendReading {
   phase: crate::DrivingPhase::Center,
   input_valid: f.active,
   missing_head: f.parts.missing_head,
   missing_eyes: f.parts.missing_eyes,
   head,
   eye,
   mixed: [
    apply(eye[0], self.eye_yaw, self.invert_eye_yaw) + apply(head[0], self.head_yaw, self.invert_head_yaw),
    apply(eye[1], self.eye_pitch, self.invert_eye_pitch) + apply(head[1], self.head_pitch, self.invert_head_pitch),
   ],
  }
 }
}

#[cfg(test)]
mod tests {
 use super::*;
 use crate::{AppConfig, MappingProfile};
 use unvet_core::{calibration::NeutralPoseCalibration, mapping::mix_eye_and_head};

 #[test]
 fn old_presets_and_custom_use_the_original_weights() {
  for (preset, yaw, pitch) in [
   ("balanced", 0.7, 0.4),
   ("eye_dominant", 0.85, 0.7),
   ("head_dominant", 0.45, 0.25),
   ("custom", 0.22, 0.87),
  ] {
   let old = format!("[mapping]\nhead_eye_blend_preset = {preset:?}\neye_head_mix_yaw = 0.22\neye_head_mix_pitch = 0.87");
   let config = AppConfig::from_toml(&old).unwrap();
   let frame = TrackingFrame {
    head_yaw_deg: 12.,
    head_pitch_deg: 7.,
    eye_yaw_deg: -3.,
    eye_pitch_deg: -9.,
    ..Default::default()
   };
   assert_eq!(
    config.mapping.blend().read(frame, InputSource::VmcOsc).mixed,
    [mix_eye_and_head(-3., 12., yaw), mix_eye_and_head(9., -7., pitch)]
   );
   assert!(!toml::to_string(&config).unwrap().contains("independent_blend"));
  }
 }

 #[test]
 fn independent_gains_roundtrip_only_in_selected_profile() {
  let old = AppConfig::from_toml(
   r#"config_version = 2
[mapping]
eye_head_mix_pitch = 0.45
[calibration]
head_pitch_offset_deg = -2.5
[mapping_profiles.ets2]
head_eye_blend_preset = "head_dominant""#,
  )
  .unwrap();
  let mut cfg = old.clone();
  cfg.mapping_profiles.active = MappingProfile::Ets2;
  let mut b = cfg.effective_mapping().blend();
  b.head_yaw = 1.;
  b.head_pitch = 1.;
  b.eye_yaw = 0.3;
  b.eye_pitch = 0.;
  b.invert_eye_yaw = true;
  cfg.effective_mapping_mut().independent_blend = Some(b);
  let loaded = AppConfig::from_toml(&toml::to_string(&cfg).unwrap()).unwrap();
  assert_eq!(loaded.effective_mapping().blend(), b);
  assert_eq!(loaded.mapping, old.mapping);
  assert_eq!(loaded.mapping_profiles.ats, old.mapping_profiles.ats);
  assert_eq!(loaded.calibration, old.calibration);
  let f = TrackingFrame {
   head_yaw_deg: 7.,
   head_pitch_deg: -4.,
   eye_yaw_deg: 10.,
   eye_pitch_deg: 30.,
   ..Default::default()
  };
  assert_eq!(b.read(f, InputSource::VmcOsc).mixed, [4., 4.]);
  b.eye_yaw = 0.;
  assert_eq!(b.read(f, InputSource::VmcOsc).mixed, [7., 4.]);
  b.invert_head_pitch = true;
  assert_eq!(b.read(f, InputSource::VmcOsc).mixed, [7., -4.]);
  for value in [f32::NAN, -0.01, 2.01] {
   b.eye_pitch = value;
   assert!(!b.valid());
  }
 }

 #[test]
 fn raw_eye_offsets_are_subtracted_before_sign_correction() {
  let mut calibration = NeutralPoseCalibration::new(true);
  let neutral = TrackingFrame {
   head_pitch_deg: -3.,
   eye_pitch_deg: 2.,
   eye_pitch_up_positive: true,
   ..Default::default()
  };
  calibration.calibrate_from_frame(neutral);
  let blend = MappingConfig::default().blend();
  for sign in [-1., 1.] {
   let f = TrackingFrame {
    head_pitch_deg: -3. - sign * 10.,
    eye_pitch_deg: 2. + sign * 10.,
    ..neutral
   };
   let calibrated = calibration.apply(f);
   let reading = blend.read(calibrated, InputSource::UnmfZ);
   assert_eq!(reading.mixed[1], sign * 10.);
   assert_eq!(reading.eye[1], reading.head[1]);
  }
 }

 #[test]
 fn ifacial_axes_and_quaternion_inputs_agree() {
  let b = MappingConfig::default().blend();
  for source in [
   InputSource::IfacialmocapTcp,
   InputSource::IfacialmocapUdp,
   InputSource::VmcOsc,
   InputSource::UnmfZ,
  ] {
   let (x, y) = match source {
    InputSource::VmcOsc | InputSource::UnmfZ => (10., -5.),
    _ => (5., 10.),
   };
   let frame = TrackingFrame {
    head_yaw_deg: x,
    eye_yaw_deg: x,
    head_pitch_deg: y,
    eye_pitch_deg: y,
    ..Default::default()
   };
   assert_eq!(b.read(frame, source).mixed, [10., 5.]);
  }
 }
}
