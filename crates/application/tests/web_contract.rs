//! No host, input receiver, output backend, or installed settings required.
use std::{fs, path::PathBuf};
use unvet_application::*;
use unvet_config::{AppConfig, ClutchHotkeyMode, CURRENT_CONFIG_VERSION};

struct Scratch(PathBuf);
impl Scratch {
 fn new(name: &str) -> Self {
  let dir = std::env::temp_dir().join(format!("unvet-{}-{name}", std::process::id()));
  fs::create_dir(&dir).unwrap();
  Self(dir.join("unvet.toml"))
 }
}
impl Drop for Scratch {
 fn drop(&mut self) {
  if self.0.exists() {
   fs::remove_file(&self.0).unwrap();
  }
  fs::remove_dir(self.0.parent().unwrap()).unwrap();
 }
}

#[test]
fn default_snapshot_matches_pre_split_web_ipc() {
 let path = Scratch::new("snapshot");
 let state = RuntimeState::new(&AppConfig::default(), path.0.clone(), false);
 let mut s = get_runtime_snapshot(&state);
 s.updated_at_ms = 0;
 let expected = include_str!("web-default.json").replace("\r\n", "\n");
 assert_eq!(serde_json::to_string_pretty(&s).unwrap(), expected);
 assert!(!path.0.exists());
}

#[test]
fn legacy_profile_is_read_only_until_decision_and_pitch_changes_once() {
 let path = Scratch::new("legacy");
 let old = "[runtime]\npersist_session_settings = false\ntheme_mode = \"future\"\n";
 fs::write(&path.0, old).unwrap();
 let cfg = AppConfig::load_or_default(&path.0).unwrap();
 assert!(cfg.config_version < CURRENT_CONFIG_VERSION);
 let state = RuntimeState::new(&cfg, path.0.clone(), true);
 let s = get_runtime_snapshot(&state);
 assert!(s.config_upgrade_pending && s.offer_driving);
 set_paused(true, &state);
 assert!(set_vmc_osc_port(0, &state).is_err());
 assert_eq!(get_runtime_snapshot(&state).vmc_osc_port, s.vmc_osc_port);
 set_vmc_osc_port(45001, &state).unwrap();
 assert_eq!(fs::read_to_string(&path.0).unwrap(), old);
 resolve_v2_pitch_migration(true, &state).unwrap();
 let saved = fs::read(&path.0).unwrap();
 assert_ne!(get_runtime_snapshot(&state).invert_output_pitch, s.invert_output_pitch);
 resolve_v2_pitch_migration(true, &state).unwrap();
 assert_eq!(fs::read(&path.0).unwrap(), saved);
 let cfg = AppConfig::load_or_default(&path.0).unwrap();
 assert_eq!(cfg.config_version, CURRENT_CONFIG_VERSION);
 assert_eq!(cfg.runtime.theme_mode.as_deref(), Some("future"));
 assert!(!cfg.runtime.persist_session_settings);
 assert_eq!(cfg.input.vmc_osc_port, s.vmc_osc_port);
}

#[test]
fn clutch_edges_and_temporary_mode_do_not_write() {
 let path = Scratch::new("clutch");
 let mut cfg = AppConfig::default();
 cfg.runtime.persist_session_settings = false;
 for mode in [ClutchHotkeyMode::Toggle, ClutchHotkeyMode::PressOnReleaseOff] {
  cfg.runtime.clutch_hotkey_mode = mode;
  let state = RuntimeState::new(&cfg, path.0.clone(), false);
  set_output_enabled(false, &state);
  handle_clutch(&state, ClutchEvent::Pressed);
  assert!(get_runtime_snapshot(&state).output_enabled);
  handle_clutch(&state, ClutchEvent::Released);
  assert_eq!(
   get_runtime_snapshot(&state).output_enabled,
   matches!(mode, ClutchHotkeyMode::Toggle)
  );
 }
 assert!(!path.0.exists());
}

#[test]
fn migration_retry_keeps_unknowns_and_only_flips_once() {
 let path = Scratch::new("retry");
 let old = "# old\nconfig_version=1 # keep\n[mapping]\ninvert_output_pitch=false # axis\n[future]\nunknown='keep'\n";
 fs::write(&path.0, old).unwrap();
 let cfg = AppConfig::load_or_default(&path.0).unwrap();
 let state = RuntimeState::new(&cfg, path.0.clone(), true);
 let block = path.0.with_extension(format!("{}.new", std::process::id()));
 fs::File::create_new(&block).unwrap();
 assert!(resolve_v2_pitch_migration(true, &state).is_err());
 assert!(get_runtime_snapshot(&state).config_upgrade_pending);
 assert!(!get_runtime_snapshot(&state).invert_output_pitch);
 assert_eq!(fs::read_to_string(&path.0).unwrap(), old);
 fs::remove_file(block).unwrap();
 resolve_v2_pitch_migration(true, &state).unwrap();
 resolve_v2_pitch_migration(true, &state).unwrap();
 assert_eq!(
  fs::read_to_string(&path.0).unwrap(),
  old.replace("version=1", "version=2").replace("pitch=false", "pitch=true")
 );
}
#[test]
fn installation_choice_is_local_and_profile_is_not_created_on_launch() {
 let dir = std::env::temp_dir().join(format!("unvet-p30-start-{}", std::process::id()));
 fs::create_dir(&dir).unwrap();
 let path = startup::profile(&dir.join("unvet-desktop.exe"));
 assert_eq!(path, dir.join("config/unvet.toml"));
 assert!(!startup::selected(&path).unwrap());
 assert!(startup::read(&path).unwrap().1.is_none());
 startup::choose(&path, true).unwrap();
 assert!(startup::selected(&path).unwrap() && !path.exists());
 startup::choose(&path, false).unwrap();
 assert!(!startup::selected(&path).unwrap());
 for raw in ["config_version=99", "[invalid"] {
  fs::write(&path, raw).unwrap();
  assert!(startup::read(&path).is_err());
  assert!(startup::write(&path, None, "new").is_err());
  assert_eq!(fs::read_to_string(&path).unwrap(), raw);
 }
 fs::remove_file(&path).unwrap();
 fs::remove_dir(path.parent().unwrap()).unwrap();
 fs::remove_dir(dir).unwrap();
}

#[test]
fn web_edit_preserves_future_fields_and_requires_migration() {
 let path = Scratch::new("web-edit");
 let old = "# user\nconfig_version=1\n[runtime]\nlocale='ja-JP' # lang\nfuture=99\n[future]\nkey=12\n";
 let edit = || {
  let cfg = AppConfig::load_or_default(&path.0).unwrap();
  let state = RuntimeState::new(&cfg, path.0.clone(), cfg.config_version == 1);
  sync_app_settings(
   AppSettings {
    theme_mode: None,
    locale: "en-US".into(),
   },
   &state,
   |s| s.to_owned(),
   |_| {},
  )
 };
 fs::write(&path.0, old).unwrap();
 assert!(edit().is_err());
 assert_eq!(fs::read_to_string(&path.0).unwrap(), old);
 let current = old.replace("version=1", "version=2").replace('\n', "\r\n");
 fs::write(&path.0, &current).unwrap();
 edit().unwrap();
 assert_eq!(fs::read_to_string(&path.0).unwrap(), current.replace("'ja-JP'", "\"en-US\""));
}

#[test]
fn web_tuning_preserves_directional_settings_until_reset() {
 let file = Scratch::new("directional");
 fs::write(
  &file.0,
  r#"config_version=2
[runtime]
persist_session_settings=true
[mapping.independent_blend]
head_yaw=0.3
head_pitch=0.6
eye_yaw=0.7
eye_pitch=0.4
invert_head_yaw=false
invert_head_pitch=false
invert_eye_yaw=false
invert_eye_pitch=false
[mapping.independent_blend.driving]
enabled=true
right_start_deg=20.0
right_sensitivity=1.3
up_sensitivity=0.8
down_sensitivity=1.2
future_field=42 # keep
"#,
 )
 .unwrap();
 let cfg = AppConfig::load_or_default(&file.0).unwrap();
 let state = RuntimeState::new(&cfg, file.0.clone(), false);
 let mut blend = get_runtime_snapshot(&state).blend;
 let drive = blend.driving.as_mut().unwrap();
 assert_eq!(drive.start(1.), 20.);
 drive.hold = 0.6;
 set_blend(blend, &state).unwrap();
 let reloaded = AppConfig::load_or_default(&file.0).unwrap();
 assert_eq!(reloaded.effective_mapping().blend(), blend);
 blend.driving = Some(unvet_config::Driving {
  enabled: true,
  ..Default::default()
 });
 set_blend(blend, &state).unwrap();
 let text = fs::read_to_string(&file.0).unwrap();
 assert!(text.contains("future_field=42 # keep") && !text.contains("right_start_deg") && !text.contains("down_sensitivity"));
}
