#[cfg(windows)]
mod overlay;
#[cfg(windows)]
mod overlay_language {
 pub fn locale() -> String {
  rust_i18n::locale().to_string()
 }
 pub fn labels(locale: &str) -> [String; 10] {
  [
   "overlay.prepare",
   "overlay.measuring",
   "overlay.review",
   "overlay.applied",
   "overlay.timeout",
   "overlay.wait",
   "overlay.head",
   "overlay.send_on",
   "overlay.send_off",
   "overlay.restored",
  ]
  .map(|key| rust_i18n::t!(key, locale = locale).into_owned())
 }
}

use std::str::FromStr;
use unvet_application::{self as runtime, RuntimeSnapshot, RuntimeState};
mod guide;
#[cfg(all(test, windows))]
use std::process::{Command, Stdio};
use unvet_config::{Blend, ClutchHotkeyMode, InputSource, OutputBackendKind, OutputSendFilterMode, UnmfZTopicMode, VmcOscPassthroughMode};

use runtime::AppSettings;
use tauri::{AppHandle, Manager, State};
use tauri_plugin_global_shortcut::{GlobalShortcutExt, Shortcut, ShortcutState};
mod i18n;

rust_i18n::i18n!("locales", fallback = "ja-JP", backend = (*crate::i18n::UN_I18N_STORE).clone());

#[cfg(windows)]
mod trackir;
#[cfg(windows)]
use trackir::TrackIrDummyProcess;

#[tauri::command]
fn package_manager(launch: bool) -> Result<bool, String> {
 un_packagemanager::bundled("unvet", launch).map_err(|e| e.to_string())
}

#[tauri::command]
fn get_runtime_snapshot(state: State<RuntimeState>) -> RuntimeSnapshot {
 runtime::get_runtime_snapshot(state.inner())
}

#[tauri::command]
fn set_output_enabled(enabled: bool, state: State<RuntimeState>) {
 runtime::set_output_enabled(enabled, state.inner())
}

#[tauri::command]
fn set_output_clutch(engaged: bool, state: State<RuntimeState>) {
 runtime::set_output_clutch(engaged, state.inner())
}

#[tauri::command]
fn set_output_clutch_hotkey(hotkey: String, app: AppHandle, state: State<RuntimeState>) -> Result<(), String> {
 let normalized = hotkey.trim();
 if normalized.is_empty() {
  return Err("hotkey must not be empty".to_owned());
 }
 register_clutch_global_shortcut(&app, normalized)?;
 runtime::set_output_clutch_hotkey(normalized, state.inner());
 Ok(())
}

#[tauri::command]
fn set_output_clutch_hotkey_mode(mode: ClutchHotkeyMode, state: State<RuntimeState>) {
 runtime::set_output_clutch_hotkey_mode(mode, state.inner())
}

#[tauri::command]
fn set_persist_session_settings(enabled: bool, state: State<RuntimeState>) {
 runtime::set_persist_session_settings(enabled, state.inner())
}

#[tauri::command]
fn set_output_axis_ranges(
 yaw_pos_input_start: f32,
 yaw_pos_input_end: f32,
 yaw_pos_output_start: f32,
 yaw_pos_output_end: f32,
 yaw_neg_input_start: f32,
 yaw_neg_input_end: f32,
 yaw_neg_output_start: f32,
 yaw_neg_output_end: f32,
 pitch_pos_input_start: f32,
 pitch_pos_input_end: f32,
 pitch_pos_output_start: f32,
 pitch_pos_output_end: f32,
 pitch_neg_input_start: f32,
 pitch_neg_input_end: f32,
 pitch_neg_output_start: f32,
 pitch_neg_output_end: f32,
 state: State<RuntimeState>,
) {
 runtime::set_output_axis_ranges(
  yaw_pos_input_start,
  yaw_pos_input_end,
  yaw_pos_output_start,
  yaw_pos_output_end,
  yaw_neg_input_start,
  yaw_neg_input_end,
  yaw_neg_output_start,
  yaw_neg_output_end,
  pitch_pos_input_start,
  pitch_pos_input_end,
  pitch_pos_output_start,
  pitch_pos_output_end,
  pitch_neg_input_start,
  pitch_neg_input_end,
  pitch_neg_output_start,
  pitch_neg_output_end,
  state.inner(),
 )
}

#[tauri::command]
fn set_ets2_relative_angular_velocity(angular_velocity_deg_per_sec: f32, state: State<RuntimeState>) {
 runtime::set_ets2_relative_angular_velocity(angular_velocity_deg_per_sec, state.inner())
}

#[tauri::command]
fn set_ets2_relative_auto_return_angular_velocity(angular_velocity_deg_per_sec: f32, state: State<RuntimeState>) {
 runtime::set_ets2_relative_auto_return_angular_velocity(angular_velocity_deg_per_sec, state.inner())
}

#[tauri::command]
fn set_ets2_relative_accumulation_reset(enabled: bool, timeout_secs: f32, state: State<RuntimeState>) {
 runtime::set_ets2_relative_accumulation_reset(enabled, timeout_secs, state.inner())
}

#[tauri::command]
fn set_blend(blend: Blend, state: State<RuntimeState>) -> Result<(), String> {
 runtime::set_blend(blend, state.inner())
}

#[tauri::command]
fn set_output_axis_inversion(invert_yaw: bool, invert_pitch: bool, state: State<RuntimeState>) {
 runtime::set_output_axis_inversion(invert_yaw, invert_pitch, state.inner())
}

#[tauri::command]
fn resolve_v2_pitch_migration(invert_existing_pitch: bool, state: State<RuntimeState>) -> Result<(), String> {
 runtime::resolve_v2_pitch_migration(invert_existing_pitch, state.inner())
}

#[tauri::command]
fn set_output_easing(enabled: bool, alpha: f32, state: State<RuntimeState>) {
 runtime::set_output_easing(enabled, alpha, state.inner())
}

#[tauri::command]
fn set_spike_rejection_enabled(enabled: bool, state: State<RuntimeState>) {
 runtime::set_spike_rejection_enabled(enabled, state.inner())
}

#[tauri::command]
fn set_paused(paused: bool, state: State<RuntimeState>) {
 runtime::set_paused(paused, state.inner())
}

#[tauri::command]
fn set_input_source(source: InputSource, state: State<RuntimeState>) {
 runtime::set_input_source(source, state.inner())
}

#[tauri::command]
fn set_vmc_osc_port(port: u16, state: State<RuntimeState>) -> Result<(), String> {
 runtime::set_vmc_osc_port(port, state.inner())
}

#[tauri::command]
fn set_unmf_z_key(key: String, state: State<RuntimeState>) {
 runtime::set_unmf_z_key(key, state.inner())
}

#[tauri::command]
fn set_unmf_z_topic_mode(mode: UnmfZTopicMode, state: State<RuntimeState>) {
 runtime::set_unmf_z_topic_mode(mode, state.inner())
}

#[tauri::command]
fn set_unmf_z_connect(connect: Option<String>, state: State<RuntimeState>) -> Result<(), String> {
 runtime::set_unmf_z_connect(connect, state.inner())
}

#[tauri::command]
fn set_vmc_osc_passthrough_enabled(enabled: bool, state: State<RuntimeState>) {
 runtime::set_vmc_osc_passthrough_enabled(enabled, state.inner())
}

#[tauri::command]
fn set_vmc_osc_passthrough_mode(mode: VmcOscPassthroughMode, state: State<RuntimeState>) {
 runtime::set_vmc_osc_passthrough_mode(mode, state.inner())
}

#[tauri::command]
fn set_vmc_osc_passthrough_targets(targets: Vec<String>, state: State<RuntimeState>) -> Result<(), String> {
 runtime::set_vmc_osc_passthrough_targets(targets, state.inner())
}

#[tauri::command]
fn set_output_backend(backend: OutputBackendKind, state: State<RuntimeState>) {
 runtime::set_output_backend(backend, state.inner())
}

#[tauri::command]
fn set_output_send_filter(mode: OutputSendFilterMode, process_names: Vec<String>, state: State<RuntimeState>) {
 runtime::set_output_send_filter(mode, process_names, state.inner())
}

#[tauri::command]
fn list_running_processes() -> Result<Vec<String>, String> {
 runtime::list_running_processes()
}

#[tauri::command]
fn request_recalibration(state: State<RuntimeState>) {
 runtime::request_recalibration(state.inner())
}

#[tauri::command]
fn get_app_settings(state: State<RuntimeState>) -> Result<AppSettings, String> {
 runtime::get_app_settings(state.inner(), normalize_locale)
}

#[tauri::command]
fn sync_app_settings(settings: AppSettings, state: State<RuntimeState>) -> Result<AppSettings, String> {
 runtime::sync_app_settings(settings, state.inner(), normalize_locale, apply_runtime_locale)
}

fn normalize_locale(raw: &str) -> String {
 if raw.is_empty() || i18n::UN_I18N_STORE.has_locale(raw) {
  raw.to_owned()
 } else {
  String::new()
 }
}

fn apply_runtime_locale(locale: &str) {
 let normalized = normalize_locale(locale);
 if normalized.is_empty() {
  i18n::apply_locale(&i18n::resolve_default_locale(&i18n::UN_I18N_STORE));
 } else {
  i18n::apply_locale(&normalized);
 }
}

fn parse_global_shortcut(hotkey: &str) -> Result<Shortcut, String> {
 Shortcut::from_str(hotkey).map_err(|error| format!("invalid global shortcut `{hotkey}`: {error}"))
}

fn handle_clutch_global_shortcut(app: &AppHandle, shortcut_state: ShortcutState) {
 let event = match shortcut_state {
  ShortcutState::Pressed => runtime::ClutchEvent::Pressed,
  ShortcutState::Released => runtime::ClutchEvent::Released,
 };
 runtime::handle_clutch(app.state::<RuntimeState>().inner(), event);
}

#[cfg(windows)]
fn start_feedback(at: std::time::Instant, applied: bool) -> Option<Box<dyn guide::Feedback>> {
 overlay::Session::start(at, applied).map(|s| Box::new(s) as Box<dyn guide::Feedback>)
}

fn register_clutch_global_shortcut(app: &AppHandle, hotkey: &str) -> Result<(), String> {
 let shortcut = parse_global_shortcut(hotkey)?;
 let global_shortcut = app.global_shortcut();
 global_shortcut
  .unregister_all()
  .map_err(|error| format!("failed to clear global shortcuts: {error}"))?;
 global_shortcut
  .register(shortcut)
  .map_err(|error| format!("failed to register global shortcut `{hotkey}`: {error}"))
}

use runtime::startup;
#[derive(serde::Serialize)]
struct UiChoice {
 available: bool,
 native: bool,
 fallback: bool,
}
struct Installation {
 profile: std::path::PathBuf,
 binary: std::path::PathBuf,
 fallback: bool,
}
#[tauri::command]
fn startup_ui(installation: State<Installation>, native: Option<bool>) -> Result<UiChoice, String> {
 let available = installation.binary.is_file();
 let path = &installation.profile;
 if let Some(on) = native {
  if on && (!available || startup::read(path).map_err(|e| e.to_string())?.0.config_version != unvet_config::CURRENT_CONFIG_VERSION) {
   return Err("UNVET: native UI or current profile unavailable".into());
  }
  startup::choose(path, on).map_err(|e| e.to_string())?;
 }
 Ok(UiChoice {
  available,
  native: startup::selected(path).map_err(|e| e.to_string())?,
  fallback: installation.fallback,
 })
}

fn startup_error(reason: &str) {
 eprintln!("UNVET: {reason}");
 #[cfg(windows)]
 {
  let msg: Vec<_> =
   format!("UNVET を起動できません。設定は変更していません。\nCannot start UNVET. Settings were not changed.\n\n{reason}\0")
    .encode_utf16()
    .collect();
  // SAFETY: null owner and two terminated UTF-16 strings, used only during the call.
  unsafe {
   windows_sys::Win32::UI::WindowsAndMessaging::MessageBoxW(std::ptr::null_mut(), msg.as_ptr(), windows_sys::core::w!("UNVET"), 0x10);
  }
 }
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
 let exe = match std::env::current_exe() {
  Ok(e) => e,
  Err(e) => return startup_error(&e.to_string()),
 };
 let config_path = startup::profile(&exe);
 let (mut config, _) = match startup::read(&config_path) {
  Ok(data) => data,
  Err(e) => return startup_error(&format!("{}: {e}", config_path.display())),
 };
 let mut config_upgrade_pending = config.config_version < unvet_config::CURRENT_CONFIG_VERSION;
 let binary = startup::native_exe(&exe);
 let mut fallback = false;
 let force_web = std::env::args_os().skip(1).any(|s| s == "--web");
 // Never hold a runtime lease or install TrackIR in the dispatching process.
 if !force_web && !config_upgrade_pending && startup::selected(&config_path).unwrap_or(false) {
  let mut command = std::process::Command::new(&binary);
  command
   .arg(if cfg!(all(debug_assertions, feature = "isolated-ui")) {
    "--probe-installed"
   } else {
    "--installed"
   })
   .arg(&config_path);
  #[cfg(windows)]
  std::os::windows::process::CommandExt::creation_flags(&mut command, 0x08000000);
  if command.status().is_ok_and(|s| s.success()) {
   return;
  }
  // A failed child may already have saved settings before exiting.
  config = match startup::read(&config_path) {
   Ok((latest, _)) => latest,
   Err(e) => return startup_error(&format!("{}: {e}", config_path.display())),
  };
  config_upgrade_pending = config.config_version < unvet_config::CURRENT_CONFIG_VERSION;
  fallback = true;
 }
 let session = match runtime::Session::acquire() {
  Ok(session) => session,
  Err(err) => return startup_error(&err.to_string()),
 };
 let installation = Installation {
  profile: config_path.clone(),
  binary,
  fallback,
 };
 apply_runtime_locale(&config.runtime.locale);
 let runtime_state = RuntimeState::new(&config, config_path, config_upgrade_pending);

 #[cfg(target_os = "windows")]
 let mut trackir_dummy_process = if cfg!(all(debug_assertions, feature = "isolated-ui")) {
  None
 } else {
  match trackir::start() {
   Ok(child) => Some(child),
   Err(e) => {
    log::warn!("TrackIR: {e}");
    None
   },
  }
 };

 #[cfg(windows)]
 let feedback = Some(start_feedback as guide::StartFeedback);
 #[cfg(not(windows))]
 let feedback = None;
 let mut worker = if cfg!(all(debug_assertions, feature = "isolated-ui")) {
  None
 } else {
  Some(
   session
    .start(&runtime_state, config, feedback)
    .expect("UNVET runtime startup failed"),
  )
 };

 tauri::Builder::default()
  .plugin(
   tauri_plugin_global_shortcut::Builder::new()
    .with_handler(|app, _shortcut, event| {
     handle_clutch_global_shortcut(app, event.state());
    })
    .build(),
  )
  .manage(runtime_state)
  .manage(installation)
  .invoke_handler(tauri::generate_handler![
   startup_ui,
   package_manager,
   get_runtime_snapshot,
   set_output_enabled,
   set_output_clutch,
   set_output_clutch_hotkey,
   set_output_clutch_hotkey_mode,
   set_persist_session_settings,
   set_output_axis_ranges,
   set_ets2_relative_angular_velocity,
   set_ets2_relative_accumulation_reset,
   set_ets2_relative_auto_return_angular_velocity,
   set_blend,
   set_output_axis_inversion,
   resolve_v2_pitch_migration,
   set_output_easing,
   set_paused,
   set_input_source,
   set_vmc_osc_port,
   set_unmf_z_key,
   set_unmf_z_topic_mode,
   set_unmf_z_connect,
   set_vmc_osc_passthrough_enabled,
   set_vmc_osc_passthrough_mode,
   set_vmc_osc_passthrough_targets,
   set_output_backend,
   set_output_send_filter,
   list_running_processes,
   guide::guide_action,
   request_recalibration,
   set_spike_rejection_enabled,
   get_app_settings,
   sync_app_settings,
   i18n::i18n_get_svelte_bundle,
   i18n::i18n_available_locales,
   i18n::i18n_resolve_default_locale,
  ])
  .setup(|app| {
   if cfg!(all(debug_assertions, feature = "isolated-ui")) {
    return Ok(());
   }
   if cfg!(debug_assertions) {
    app
     .handle()
     .plugin(tauri_plugin_log::Builder::default().level(log::LevelFilter::Info).build())?;
   }
   let hotkey = {
    let runtime_state = app.state::<RuntimeState>();
    runtime::get_runtime_snapshot(runtime_state.inner()).output_clutch_hotkey
   };
   if let Err(error) = register_clutch_global_shortcut(app.handle(), &hotkey) {
    log::warn!("Global clutch shortcut setup failed: {error}");
   }
   Ok(())
  })
  .build(tauri::generate_context!())
  .expect("error while building tauri application")
  .run(move |_, _event| {
   if matches!(_event, tauri::RunEvent::Exit) {
    if let Err(err) = worker.as_mut().map(|w| w.stop()).transpose() {
     log::error!("UNVET shutdown: {err}");
    }
   }
   #[cfg(target_os = "windows")]
   release_trackir_on_exit(&_event, &mut trackir_dummy_process);
  });
}

#[cfg(target_os = "windows")]
fn release_trackir_on_exit(event: &tauri::RunEvent, child: &mut Option<TrackIrDummyProcess>) {
 // ExitRequested can be cancelled. On Exit, Tauri may terminate without unwinding run().
 if matches!(event, tauri::RunEvent::Exit) {
  drop(child.take());
 }
}

#[cfg(test)]
mod tests {
 use super::*;
 #[cfg(windows)]
 #[test]
 fn exit_waits_for_only_the_owned_trackir_child() {
  use std::os::windows::io::{AsHandle, AsRawHandle};
  use windows_sys::Win32::System::Threading::WaitForSingleObject;
  // Reuse the test binary as an inert child. Never start the app or register TrackIR.
  const MARKER: &str = "UNVET_TEST_IDLE_CHILD";
  if std::env::var_os(MARKER).is_some() {
   std::thread::sleep(std::time::Duration::from_secs(15));
   return;
  }
  let spawn = || {
   TrackIrDummyProcess(
    Command::new(std::env::current_exe().unwrap())
     .args(["--exact", "tests::exit_waits_for_only_the_owned_trackir_child"])
     .env(MARKER, "1")
     .stdout(Stdio::null())
     .spawn()
     .unwrap(),
   )
  };
  let mut other = spawn();
  let child = spawn();
  let handle = child.0.as_handle().try_clone_to_owned().unwrap();
  let mut owned = Some(child);
  release_trackir_on_exit(&tauri::RunEvent::Ready, &mut owned);
  assert!(owned.as_mut().unwrap().0.try_wait().unwrap().is_none());
  release_trackir_on_exit(&tauri::RunEvent::Exit, &mut owned);
  assert!(owned.is_none());
  // SAFETY: the duplicate process handle remains valid after Child is dropped.
  assert_eq!(unsafe { WaitForSingleObject(handle.as_raw_handle(), 0) }, 0);
  release_trackir_on_exit(&tauri::RunEvent::Exit, &mut owned);
  assert!(other.0.try_wait().unwrap().is_none());
 }
 #[test]
 fn default_clutch_shortcut_parses_as_global_shortcut() {
  assert!(parse_global_shortcut("Ctrl+Shift+F12").is_ok());
 }
}
