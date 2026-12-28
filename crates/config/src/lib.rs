use std::{fs, path::Path};

use serde::{Deserialize, Serialize};
use unvet_core::{AppError, AppResult, calibration::CalibrationOffsets};

mod blend;
mod driving;
mod neutral_capture;
pub use blend::{Blend, BlendReading};
pub use driving::{Driving, DrivingPhase, ViewMapper};
pub use neutral_capture::NeutralCapture;

pub const CURRENT_CONFIG_VERSION: u16 = 2;

fn missing_config_version() -> u16 {
 0
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum InputSource {
 IfacialmocapUdp,
 IfacialmocapTcp,
 VmcOsc,
 UnmfZ,
}

impl Default for InputSource {
 fn default() -> Self {
  Self::VmcOsc
 }
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum VmcOscPassthroughMode {
 RawUdpForward,
}

impl Default for VmcOscPassthroughMode {
 fn default() -> Self {
  Self::RawUdpForward
 }
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum UnmfZTopicMode {
 Frame,
 ByPrimarySource,
 ByStreamId,
}

impl Default for UnmfZTopicMode {
 fn default() -> Self {
  Self::Frame
 }
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum OutputBackendKind {
 Ets2,
 Ets2Relative,
 Mouse,
 Keyboard,
 Touch,
}

impl Default for OutputBackendKind {
 fn default() -> Self {
  Self::Ets2
 }
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum ClutchHotkeyMode {
 Toggle,
 PressOnReleaseOff,
}

impl Default for ClutchHotkeyMode {
 fn default() -> Self {
  Self::Toggle
 }
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum MappingCurvePreset {
 Linear,
 Smooth,
 Aggressive,
}

impl Default for MappingCurvePreset {
 fn default() -> Self {
  Self::Linear
 }
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum MappingBlendPreset {
 Custom,
 Balanced,
 EyeDominant,
 HeadDominant,
}

impl Default for MappingBlendPreset {
 fn default() -> Self {
  Self::Custom
 }
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum MappingProfile {
 Global,
 Ets2,
 Ats,
}

impl Default for MappingProfile {
 fn default() -> Self {
  Self::Global
 }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct InputConfig {
 pub source: InputSource,
 pub host: String,
 pub udp_port: u16,
 pub tcp_port: u16,
 pub vmc_osc_port: u16,
 pub unmf_z_key: String,
 pub unmf_z_topic_mode: UnmfZTopicMode,
 pub unmf_z_connect: Option<String>,
}

impl Default for InputConfig {
 fn default() -> Self {
  Self {
   source: InputSource::default(),
   host: "127.0.0.1".to_owned(),
   udp_port: 49983,
   tcp_port: 49986,
   vmc_osc_port: 39539,
   unmf_z_key: "un-motion/frame".to_owned(),
   unmf_z_topic_mode: UnmfZTopicMode::default(),
   unmf_z_connect: None,
  }
 }
}

impl InputConfig {
 pub fn input_unmf_z_key(&self) -> String {
  let trimmed = self.unmf_z_key.trim().trim_end_matches('/');
  if trimmed.is_empty() {
   "un-motion/frame".to_owned()
  } else {
   trimmed.to_owned()
  }
 }

 pub fn input_unmf_z_connect(&self) -> Option<String> {
  self
   .unmf_z_connect
   .as_deref()
   .map(str::trim)
   .filter(|value| !value.is_empty())
   // Old same-machine TCP becomes local IPC. Preserve the original document.
   .filter(|value| !value.parse::<std::net::SocketAddr>().is_ok_and(|a| a.ip().is_loopback() && a.port() != 0))
   .map(str::to_owned)
 }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct VmcOscPassthroughConfig {
 pub enabled: bool,
 pub targets: Vec<String>,
 pub mode: VmcOscPassthroughMode,
}

impl Default for VmcOscPassthroughConfig {
 fn default() -> Self {
  Self {
   enabled: false,
   targets: Vec::new(),
   mode: VmcOscPassthroughMode::default(),
  }
 }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct OutputSendFilterConfig {
 pub mode: OutputSendFilterMode,
 pub process_names: Vec<String>,
}

impl Default for OutputSendFilterConfig {
 fn default() -> Self {
  Self {
   mode: OutputSendFilterMode::default(),
   process_names: Vec::new(),
  }
 }
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum OutputSendFilterMode {
 Unrestricted,
 ForegroundProcess,
}

impl Default for OutputSendFilterMode {
 fn default() -> Self {
  Self::Unrestricted
 }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct OutputConfig {
 pub backend: OutputBackendKind,
 pub enabled: bool,
 pub send_filter: OutputSendFilterConfig,
}

impl Default for OutputConfig {
 fn default() -> Self {
  Self {
   backend: OutputBackendKind::default(),
   enabled: true,
   send_filter: OutputSendFilterConfig::default(),
  }
 }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct MappingConfig {
 pub smoothing_alpha: f32,
 pub output_easing_enabled: bool,
 pub deadzone_percent: f32,
 pub yaw_sensitivity: f32,
 pub pitch_sensitivity: f32,
 pub yaw_pos_output_multiplier: f32,
 pub yaw_neg_output_multiplier: f32,
 pub pitch_pos_output_multiplier: f32,
 pub pitch_neg_output_multiplier: f32,
 pub yaw_pos_input_deadzone: f32,
 pub yaw_neg_input_deadzone: f32,
 pub pitch_pos_input_deadzone: f32,
 pub pitch_neg_input_deadzone: f32,
 pub yaw_pos_input_range_end: f32,
 pub yaw_neg_input_range_end: f32,
 pub pitch_pos_input_range_end: f32,
 pub pitch_neg_input_range_end: f32,
 pub yaw_pos_output_range_start: f32,
 pub yaw_neg_output_range_start: f32,
 pub pitch_pos_output_range_start: f32,
 pub pitch_neg_output_range_start: f32,
 pub ets2_relative_angular_velocity_deg_per_sec: f32,
 pub ets2_relative_accumulation_reset_enabled: bool,
 pub ets2_relative_accumulation_reset_timeout_secs: f32,
 pub ets2_relative_auto_return_angular_velocity_deg_per_sec: f32,
 pub invert_output_yaw: bool,
 pub invert_output_pitch: bool,
 pub response_curve_preset: MappingCurvePreset,
 #[serde(skip_serializing_if = "Option::is_none")]
 pub independent_blend: Option<Blend>,
 pub head_eye_blend_preset: MappingBlendPreset,
 pub eye_head_mix_yaw: f32,
 pub eye_head_mix_pitch: f32,
}

impl Default for MappingConfig {
 fn default() -> Self {
  Self {
   smoothing_alpha: 0.18,
   output_easing_enabled: true,
   deadzone_percent: 0.06,
   yaw_sensitivity: 1.0,
   pitch_sensitivity: 1.0,
   yaw_pos_output_multiplier: 1.0,
   yaw_neg_output_multiplier: 1.0,
   pitch_pos_output_multiplier: 1.0,
   pitch_neg_output_multiplier: 1.0,
   yaw_pos_input_deadzone: 0.0,
   yaw_neg_input_deadzone: 0.0,
   pitch_pos_input_deadzone: 0.0,
   pitch_neg_input_deadzone: 0.0,
   yaw_pos_input_range_end: 1.0,
   yaw_neg_input_range_end: 1.0,
   pitch_pos_input_range_end: 1.0,
   pitch_neg_input_range_end: 1.0,
   yaw_pos_output_range_start: 0.0,
   yaw_neg_output_range_start: 0.0,
   pitch_pos_output_range_start: 0.0,
   pitch_neg_output_range_start: 0.0,
   ets2_relative_angular_velocity_deg_per_sec: 120.0,
   ets2_relative_accumulation_reset_enabled: false,
   ets2_relative_accumulation_reset_timeout_secs: 1.5,
   ets2_relative_auto_return_angular_velocity_deg_per_sec: 60.0,
   invert_output_yaw: false,
   invert_output_pitch: false,
   response_curve_preset: MappingCurvePreset::default(),
   independent_blend: None,
   head_eye_blend_preset: MappingBlendPreset::default(),
   eye_head_mix_yaw: 0.7,
   eye_head_mix_pitch: 0.4,
  }
 }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct MappingProfilesConfig {
 pub active: MappingProfile,
 pub ets2: MappingConfig,
 pub ats: MappingConfig,
}

impl Default for MappingProfilesConfig {
 fn default() -> Self {
  let mut ets2 = MappingConfig::default();
  ets2.head_eye_blend_preset = MappingBlendPreset::Balanced;
  ets2.eye_head_mix_yaw = 0.72;
  ets2.eye_head_mix_pitch = 0.45;

  let mut ats = MappingConfig::default();
  ats.head_eye_blend_preset = MappingBlendPreset::Balanced;
  ats.eye_head_mix_yaw = 0.68;
  ats.eye_head_mix_pitch = 0.42;
  ats.smoothing_alpha = 0.2;
  ats.deadzone_percent = 0.07;

  Self {
   active: MappingProfile::default(),
   ets2,
   ats,
  }
 }
}

impl MappingProfilesConfig {
 pub fn mapping_for(&self, profile: MappingProfile) -> Option<&MappingConfig> {
  match profile {
   MappingProfile::Global => None,
   MappingProfile::Ets2 => Some(&self.ets2),
   MappingProfile::Ats => Some(&self.ats),
  }
 }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct RuntimeConfig {
 pub pause_on_unfocused: bool,
 pub persist_session_settings: bool,
 pub hotkey_toggle: String,
 pub hotkey_recalibrate: String,
 #[serde(skip_serializing_if = "String::is_empty")]
 pub hotkey_undo_center: String,
 pub clutch_hotkey_mode: ClutchHotkeyMode,
 #[serde(skip_serializing_if = "Option::is_none")]
 pub theme_mode: Option<String>,
 #[serde(skip_serializing_if = "Option::is_none")]
 pub ui_richness: Option<String>,
 pub locale: String,
}

impl Default for RuntimeConfig {
 fn default() -> Self {
  Self {
   pause_on_unfocused: true,
   persist_session_settings: true,
   hotkey_toggle: "Ctrl+Shift+F12".to_owned(),
   hotkey_recalibrate: "Ctrl+Shift+R".to_owned(),
   hotkey_undo_center: String::new(),
   clutch_hotkey_mode: ClutchHotkeyMode::default(),
   theme_mode: None,
   ui_richness: None,
   locale: String::new(),
  }
 }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct CalibrationConfig {
 pub enabled: bool,
 pub capture_on_start: bool,
 pub calibrated: bool,
 pub head_yaw_offset_deg: f32,
 pub head_pitch_offset_deg: f32,
 pub head_roll_offset_deg: f32,
 pub eye_yaw_offset_deg: f32,
 pub eye_pitch_offset_deg: f32,
 pub left_eye_yaw_offset_deg: f32,
 pub left_eye_pitch_offset_deg: f32,
 pub right_eye_yaw_offset_deg: f32,
 pub right_eye_pitch_offset_deg: f32,
}

impl Default for CalibrationConfig {
 fn default() -> Self {
  Self {
   enabled: true,
   capture_on_start: false,
   calibrated: false,
   head_yaw_offset_deg: 0.0,
   head_pitch_offset_deg: 0.0,
   head_roll_offset_deg: 0.0,
   eye_yaw_offset_deg: 0.0,
   eye_pitch_offset_deg: 0.0,
   left_eye_yaw_offset_deg: 0.0,
   left_eye_pitch_offset_deg: 0.0,
   right_eye_yaw_offset_deg: 0.0,
   right_eye_pitch_offset_deg: 0.0,
  }
 }
}

impl CalibrationConfig {
 pub fn offsets(&self) -> Option<CalibrationOffsets> {
  if !self.calibrated {
   return None;
  }

  Some(CalibrationOffsets {
   head_yaw_offset_deg: self.head_yaw_offset_deg,
   head_pitch_offset_deg: self.head_pitch_offset_deg,
   head_roll_offset_deg: self.head_roll_offset_deg,
   eye_yaw_offset_deg: self.eye_yaw_offset_deg,
   eye_pitch_offset_deg: self.eye_pitch_offset_deg,
   left_eye_yaw_offset_deg: self.left_eye_yaw_offset_deg,
   left_eye_pitch_offset_deg: self.left_eye_pitch_offset_deg,
   right_eye_yaw_offset_deg: self.right_eye_yaw_offset_deg,
   right_eye_pitch_offset_deg: self.right_eye_pitch_offset_deg,
  })
 }

 pub fn set_offsets(&mut self, offsets: CalibrationOffsets) {
  self.calibrated = true;
  self.head_yaw_offset_deg = offsets.head_yaw_offset_deg;
  self.head_pitch_offset_deg = offsets.head_pitch_offset_deg;
  self.head_roll_offset_deg = offsets.head_roll_offset_deg;
  self.eye_yaw_offset_deg = offsets.eye_yaw_offset_deg;
  self.eye_pitch_offset_deg = offsets.eye_pitch_offset_deg;
  self.left_eye_yaw_offset_deg = offsets.left_eye_yaw_offset_deg;
  self.left_eye_pitch_offset_deg = offsets.left_eye_pitch_offset_deg;
  self.right_eye_yaw_offset_deg = offsets.right_eye_yaw_offset_deg;
  self.right_eye_pitch_offset_deg = offsets.right_eye_pitch_offset_deg;
 }

 pub fn clear_offsets(&mut self) {
  self.calibrated = false;
  self.head_yaw_offset_deg = 0.0;
  self.head_pitch_offset_deg = 0.0;
  self.head_roll_offset_deg = 0.0;
  self.eye_yaw_offset_deg = 0.0;
  self.eye_pitch_offset_deg = 0.0;
  self.left_eye_yaw_offset_deg = 0.0;
  self.left_eye_pitch_offset_deg = 0.0;
  self.right_eye_yaw_offset_deg = 0.0;
  self.right_eye_pitch_offset_deg = 0.0;
 }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct InputFilterConfig {
 /// Suppress sudden tracking-loss "origin spikes" by holding the last known-good
 /// frame when the input jumps to near-origin unexpectedly.
 /// Useful with MediaPipe-based senders (e.g. Warudo) that fall back to neutral
 /// pose during brief tracking failures.
 pub spike_rejection_enabled: bool,
}

impl Default for InputFilterConfig {
 fn default() -> Self {
  Self {
   spike_rejection_enabled: false,
  }
 }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct AppConfig {
 #[serde(default = "missing_config_version")]
 pub config_version: u16,
 pub input: InputConfig,
 pub input_filter: InputFilterConfig,
 pub vmc_osc_passthrough: VmcOscPassthroughConfig,
 pub output: OutputConfig,
 pub mapping: MappingConfig,
 pub mapping_profiles: MappingProfilesConfig,
 pub runtime: RuntimeConfig,
 pub calibration: CalibrationConfig,
}

impl Default for AppConfig {
 fn default() -> Self {
  Self {
   config_version: CURRENT_CONFIG_VERSION,
   input: InputConfig::default(),
   input_filter: InputFilterConfig::default(),
   vmc_osc_passthrough: VmcOscPassthroughConfig::default(),
   output: OutputConfig::default(),
   mapping: MappingConfig::default(),
   mapping_profiles: MappingProfilesConfig::default(),
   runtime: RuntimeConfig::default(),
   calibration: CalibrationConfig::default(),
  }
 }
}

impl AppConfig {
 pub fn load_or_default(path: &Path) -> AppResult<Self> {
  if !path.exists() {
   return Ok(Self::default());
  }

  let raw = fs::read_to_string(path)?;
  Self::from_toml(&raw).map_err(|err| AppError::Config(format!("{} ({})", err, path.display())))
 }

 pub fn from_toml(raw: &str) -> AppResult<Self> {
  let config: Self = toml::from_str(raw).map_err(|err| AppError::Config(format!("failed to parse config: {err}")))?;
  for mapping in [&config.mapping, &config.mapping_profiles.ets2, &config.mapping_profiles.ats] {
   if !mapping.blend().valid() {
    return Err(AppError::Config("Invalid head/eye gains or driving parameters".into()));
   }
  }
  Ok(config)
 }

 pub fn save_to_path(&self, path: &Path) -> AppResult<()> {
  if let Some(parent) = path.parent() {
   if !parent.as_os_str().is_empty() {
    fs::create_dir_all(parent)?;
   }
  }

  let mut config = self.clone();
  config.config_version = CURRENT_CONFIG_VERSION;
  let content = toml::to_string_pretty(&config).map_err(|err| AppError::Config(format!("failed to serialize config: {err}")))?;
  fs::write(path, content)?;
  Ok(())
 }

 pub fn effective_mapping_mut(&mut self) -> &mut MappingConfig {
  match self.mapping_profiles.active {
   MappingProfile::Global => &mut self.mapping,
   MappingProfile::Ets2 => &mut self.mapping_profiles.ets2,
   MappingProfile::Ats => &mut self.mapping_profiles.ats,
  }
 }

 pub fn effective_mapping(&self) -> MappingConfig {
  match self.mapping_profiles.mapping_for(self.mapping_profiles.active) {
   Some(profile_mapping) => profile_mapping.clone(),
   None => self.mapping.clone(),
  }
 }
}

#[cfg(test)]
mod tests {
 use super::*;
 use unvet_core::calibration::CalibrationOffsets;

 #[test]
 fn legacy_theme_roundtrip_preserves_absence_and_unknown_values() {
  for value in [None, Some("system"), Some("dark"), Some("light"), Some(""), Some("future")] {
   let mut config = AppConfig::default();
   config.runtime.theme_mode = value.map(str::to_owned);
   let source = toml::to_string_pretty(&config).unwrap();
   assert_eq!(source.contains("theme_mode ="), value.is_some());
   assert_eq!(AppConfig::from_toml(&source).unwrap().runtime.theme_mode.as_deref(), value);
  }
 }

 #[test]
 fn default_config_roundtrip() {
  let source = toml::to_string_pretty(&AppConfig::default()).expect("serialize default config");
  let parsed = AppConfig::from_toml(&source).expect("parse serialized config");

  assert_eq!(parsed, AppConfig::default());
 }

 #[test]
 fn unmf_z_connect_is_optional_and_normalized() {
  let mut input = InputConfig::default();
  assert_eq!(input.input_unmf_z_connect(), None);
  for address in ["127.0.0.1:47447", "[::1]:47447"] {
   input.unmf_z_connect = Some(address.to_owned());
   assert_eq!(input.input_unmf_z_connect(), None);
   assert_eq!(input.unmf_z_connect.as_deref(), Some(address));
  }
  input.unmf_z_connect = Some(" 192.168.1.20:47447 ".to_owned());
  assert_eq!(input.input_unmf_z_connect().as_deref(), Some("192.168.1.20:47447"));
 }

 #[test]
 fn missing_config_version_marks_legacy_config() {
  let config = AppConfig::from_toml("[runtime]\npersist_session_settings = true\n").expect("parse legacy config");
  assert_eq!(config.config_version, 0);
 }

 #[test]
 fn calibration_offsets_can_roundtrip() {
  let mut calibration = CalibrationConfig::default();
  assert!(calibration.offsets().is_none());

  calibration.set_offsets(CalibrationOffsets {
   head_yaw_offset_deg: 1.2,
   head_pitch_offset_deg: -0.8,
   ..CalibrationOffsets::default()
  });

  let offsets = calibration.offsets().expect("offsets should be available after set");
  assert!((offsets.head_yaw_offset_deg - 1.2).abs() < 0.001);
  assert!((offsets.head_pitch_offset_deg + 0.8).abs() < 0.001);

  calibration.clear_offsets();
  assert!(calibration.offsets().is_none());
 }

 #[test]
 fn effective_mapping_uses_global_by_default() {
  let mut config = AppConfig::default();
  config.mapping.yaw_sensitivity = 1.4;

  let effective = config.effective_mapping();
  assert!((effective.yaw_sensitivity - 1.4).abs() < 0.001);
 }

 #[test]
 fn effective_mapping_can_select_per_game_profile() {
  let mut config = AppConfig::default();
  config.mapping.yaw_sensitivity = 0.5;
  config.mapping_profiles.active = MappingProfile::Ets2;
  config.mapping_profiles.ets2.yaw_sensitivity = 1.7;

  let effective = config.effective_mapping();
  assert!((effective.yaw_sensitivity - 1.7).abs() < 0.001);
 }

 #[test]
 fn output_send_filter_can_parse_process_restriction() {
  let config = AppConfig::from_toml(
   r#"
[output]
backend = "keyboard"
enabled = true

[output.send_filter]
mode = "foreground_process"
process_names = ["eurotrucks2.exe", "amtrucks.exe"]
"#,
  )
  .expect("parse output send filter config");

  assert_eq!(config.output.send_filter.mode, OutputSendFilterMode::ForegroundProcess);
  assert_eq!(
   config.output.send_filter.process_names,
   vec!["eurotrucks2.exe".to_owned(), "amtrucks.exe".to_owned()]
  );
 }

 #[test]
 fn vmc_osc_passthrough_can_parse_targets() {
  let config = AppConfig::from_toml(
   r#"
  [vmc_osc_passthrough]
  enabled = true
  targets = ["127.0.0.1:39539", "127.0.0.1:39541"]
  mode = "raw_udp_forward"
  "#,
  )
  .expect("parse vmc_osc_passthrough config");

  assert!(config.vmc_osc_passthrough.enabled);
  assert_eq!(
   config.vmc_osc_passthrough.targets,
   vec!["127.0.0.1:39539".to_owned(), "127.0.0.1:39541".to_owned()]
  );
  assert_eq!(config.vmc_osc_passthrough.mode, VmcOscPassthroughMode::RawUdpForward);
 }
}
