#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]
//! Only the installed host manages the TrackIR compatibility child.
use std::{
 error::Error,
 path::PathBuf,
 time::{Duration, Instant},
};
use un_artdesign_theme::{Preference, Richness, Scheme, Theme};
use unuit::{
 area,
 widgets::{Paint::*, TextRole::*},
};
use crate::desktop::{Ui, View};
use unvet_application::{
 self as app, RuntimeSnapshot, RuntimeState, Session,
 guide::{self, Action},
};
use unvet_config::{AppConfig, CURRENT_CONFIG_VERSION, InputSource, OutputBackendKind};

#[cfg(windows)]
use language::overlay_language;
#[cfg(windows)]
#[path = "../../desktop/src-tauri/src/overlay/mod.rs"]
mod overlay;
#[cfg(windows)]
#[path = "../../desktop/src-tauri/src/trackir.rs"]
mod trackir;
#[cfg(windows)]
fn start_feedback(at: Instant, applied: bool) -> Option<Box<dyn guide::Feedback>> {
 overlay::Session::start(at, applied).map(|s| Box::new(s) as Box<dyn guide::Feedback>)
}
#[cfg(windows)]
mod bindings;
mod cockpit;
mod controls;
mod desktop;
#[cfg(windows)]
mod diagnostic;
mod host;
mod language;
use language::{Detail, Message as M};
mod profile;
mod quick;
mod setup;
fn origin(width: f32, height: f32) -> (f32, f32) {
 ((width - SIZE.0 as f32) * 0.5, (height - SIZE.1 as f32) * 0.5)
}
#[cfg(windows)]
mod shortcut;
use profile::Style;
use unvet_config::{Blend, Driving, DrivingPhase};
const SIZE: (u32, u32) = (1000, 640);
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Page {
 Basic,
 Horizontal,
 Vertical,
 Settings,
 Detail,
 Connection,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Key {
 Setup(setup::Action),
 Page(Page),
 ToggleSettings,
 TryDriving,
 Preset(usize),
 Flip(usize),
 ClearFlips,
 TuneSides,
 Source(InputSource),
 #[cfg(windows)]
 Edit(bindings::Edit),
 NextUi(bool),
 KeepEditing,
 Discard,
 Mode(bool),
 Assist,
 Range(usize),
 Theme(Preference),
 Richness(Richness),
 CycleTheme,
 ToggleLanguage,
 Language(&'static str),
 Save,
 /// Start again so that saved routing takes effect.
 Relaunch,
 /// Ask U.N. Motion for tracking.
 OpenMotion,
 /// The gold step while nothing arrives. The signal pill keeps its own identity.
 CheckInput,
 Step(usize, i32),
 Reset,
 Restore,
 Send,
 Pause,
 Quick,
 Measure,
 Cancel,
 Accept,
 Undo,
}

#[derive(PartialEq)]
struct Panel {
 last_stream: Option<String>,
 can_undo: bool,
 /// A center has been applied.
 centered: bool,
 blend: Blend,
 head: Option<[f32; 2]>,
 eye: Option<[f32; 2]>,
 phase: Option<DrivingPhase>,
 live: bool,
 input: (&'static str, bool),
 output: M,
 status: M,
 detail: Detail,
 send: bool,
 paused: bool,
 stage: Option<&'static str>,
 yaw: i32,
 pitch: i32,
}
/// The single place the gold key points to.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Next {
 Save,
 Relaunch,
 Input,
 Center,
 Send,
 Nothing,
}
/// A wait is told in the words of its source. The raw diagnostic stays for the classic view.
fn waiting(source: InputSource, reason: app::InputWait) -> M {
 match (source, reason) {
  (_, app::InputWait::Unusable) => M::WaitHead,
  (InputSource::VmcOsc, _) => M::WaitVmc,
  (InputSource::UnmfZ, _) => M::WaitUnm,
  _ => M::WaitIFacial,
 }
}
impl From<RuntimeSnapshot> for Panel {
 fn from(s: RuntimeSnapshot) -> Self {
  // Tracking that stopped is waiting again. An applied center stays on display instead.
  let lost = s.active_center.is_none() && !(s.active && s.input_connected) && s.last_error.is_none() && !s.paused;
  let wait = s.waiting.or(lost.then_some(app::InputWait::Silent)).map(|reason| waiting(s.input_source, reason));
  let status = if s.last_error.is_some() && wait.is_none() {
   M::CheckInput
  } else if s.paused {
   M::Paused
  } else if !s.output_enabled {
   M::OutputOff
  } else if !s.output_clutch_engaged {
   M::Clutch
  } else if !s.output_send_filter_allowed {
   M::Inactive
  } else if !s.input_connected || !s.active {
   M::NoInput
  } else {
   M::Ready
  };
  let stage = s.guide.map(|g| g.stage);
  let detail = match s.guide {
   Some(g) => match g.stage {
    "prepare" => M::LookAhead.into(),
    "measuring" => M::Measuring.into(),
    "timeout" => M::Failed.into(),
    "review" => Detail::Review(g.after[0], g.after[1]),
    "applied" => M::Applied.into(),
    "disabled" => M::Disabled.into(),
    _ => M::Working.into(),
   },
   None => match s.active_center {
    Some([y, p]) => Detail::Applied(y, p),
    None => M::Unset.into(),
   },
  };
  let reading = s.blend_reading.filter(|r| r.input_valid && !s.paused && s.input_connected);
  let live = reading.is_some() && s.active;
  Self {
   last_stream: s.last_stream,
   can_undo: s.can_undo_center,
   centered: s.active_center.is_some(),
   blend: s.blend,
   head: reading.filter(|r| !r.missing_head).map(|r| r.head),
   eye: reading.filter(|r| !r.missing_eyes).map(|r| r.eye),
   phase: reading
    .filter(|r| live && !r.missing_head && s.blend.driving.is_some_and(|d| d.enabled))
    .map(|r| r.phase),
   live,
   input: (
    match s.input_source {
     InputSource::VmcOsc => "VMC / OSC",
     InputSource::UnmfZ => "UNLink",
     InputSource::IfacialmocapUdp => "iFacialMocap UDP",
     InputSource::IfacialmocapTcp => "iFacialMocap TCP",
    },
    s.active && s.input_connected,
   ),
   output: match s.output_backend {
    OutputBackendKind::Ets2 => M::Ets,
    OutputBackendKind::Ets2Relative => M::Relative,
    OutputBackendKind::Mouse => M::Mouse,
    OutputBackendKind::Touch => M::Touch,
    OutputBackendKind::Keyboard => M::Keyboard,
   },
   status,
   send: s.output_enabled,
   paused: s.paused,
   stage,
   detail: if stage.is_some() {
    detail
   } else if let Some(wait) = wait {
    wait.into()
   } else {
    s.last_error
     .map(|e| Detail::Diagnostic(e.chars().take(44).collect()))
     .unwrap_or(detail)
   },
   yaw: (s.look_yaw_norm * 100.).round() as i32,
   pitch: (s.look_pitch_norm * 100.).round() as i32,
  }
 }
}
struct Desk {
 setup: setup::Workspace,
 page: Page,
 driving_page: Page,
 original_source: InputSource,
 next_source: InputSource,
 compatibility: Option<M>,
 #[cfg(windows)]
 keys: bindings::Editor,
 #[cfg(windows)]
 notice: Option<overlay::Session>,
 file: Option<profile::File>,
 next_native: Option<bool>,
 confirm_exit: bool,
 style: Style,
 saved: Style,
 os: Option<Scheme>,
 english_os: bool,
 original: Blend,
 error: Option<Detail>,
 returned_until: Option<Instant>,
 state: RuntimeState,
 panel: Panel,
 trail: std::collections::VecDeque<cockpit::TrailSample>,
 monitor_only: bool,
 next: Option<Instant>,
 /// Raised when the host should start again after closing.
 relaunch: std::rc::Rc<std::cell::Cell<bool>>,
 motion_found: bool,
}
impl Desk {
 fn new(state: RuntimeState) -> Self {
  let style = Style::read(&AppConfig::default());
  Self {
   #[cfg(windows)]
   keys: bindings::Editor::default(),
   setup: setup::Workspace::default(),
   #[cfg(windows)]
   notice: None,
   file: None,
   page: Page::Basic,
   driving_page: Page::Basic,
   original_source: app::get_runtime_snapshot(&state).input_source,
   next_source: app::get_runtime_snapshot(&state).input_source,
   compatibility: None,
   next_native: None,
   confirm_exit: false,
   style,
   saved: style,
   os: None,
   english_os: language::system_english(),
   original: app::get_runtime_snapshot(&state).blend,
   error: None,
   returned_until: None,
   monitor_only: false,
   panel: app::get_runtime_snapshot(&state).into(),
   trail: std::collections::VecDeque::new(),
   state,
   next: Some(Instant::now()),
   relaunch: Default::default(),
   motion_found: setup::motion_program().is_some(),
  }
 }
 /// Saved routing differs from the running one.
 fn needs_relaunch(&self) -> bool {
  self.file.is_some() && !self.dirty() && (self.setup.restart || self.original_source != app::get_runtime_snapshot(&self.state).input_source)
 }
 fn next_step(&self) -> Next {
  let p = &self.panel;
  if p.stage.is_some() || p.turning() {
   Next::Nothing
  } else if self.file.is_some() && self.dirty() {
   Next::Save
  } else if self.needs_relaunch() {
   Next::Relaunch
  } else if !p.live {
   if p.paused { Next::Nothing } else { Next::Input }
  } else if !p.centered {
   Next::Center
  } else if !p.send {
   Next::Send
  } else {
   Next::Nothing
  }
 }
 fn send(&mut self, enabled: bool) {
  app::set_output_enabled(enabled, &self.state);
  #[cfg(windows)]
  log::info!(target:"unvet.input","send requested={enabled} enabled={}",app::get_runtime_snapshot(&self.state).output_enabled);
  #[cfg(windows)]
  if self.keys.enabled {
   overlay_language::select(self.english());
   self.notice = overlay::Session::send_notice(enabled);
  }
 }
 fn sync(&mut self) -> bool {
  self.observe(app::get_runtime_snapshot(&self.state), Instant::now())
 }
 fn observe(&mut self, snapshot: RuntimeSnapshot, now: Instant) -> bool {
  let failure = snapshot.last_error.as_ref().filter(|_| snapshot.waiting.is_none());
  let error_changed = self.setup.last_error.as_ref() != failure;
  if error_changed {
   self.setup.last_error = failure.cloned();
  }
  let stamp = now.saturating_duration_since(*self.setup.since.get_or_insert(now)).as_millis();
  let source = snapshot.input_source;
  let tracking = snapshot.active && snapshot.input_connected;
  let panel = Panel::from(snapshot);
  if error_changed
   || self.panel.status != panel.status
   || self.panel.output != panel.output
   || self.panel.input != panel.input
   || self.panel.live != panel.live
   || self.panel.last_stream != panel.last_stream
  {
   if self.setup.history.len() == 32 {
    self.setup.history.pop_front();
   }
   self.setup.sequence = self.setup.sequence.wrapping_add(1);
   self.setup.confirm_clear = false;
   self.setup.history.push_back(setup::Event {
    id: self.setup.sequence,
    elapsed_ms: stamp,
    source,
    tracking,
    output: panel.output,
    status: panel.status,
    error: self.setup.last_error.clone(),
   });
  }
  #[cfg(windows)]
  if panel.stage != self.panel.stage || panel.status != self.panel.status || panel.can_undo != self.panel.can_undo {
   log::info!(target:"unvet.input","state stage={:?} send={} status={:?} undo={}",panel.stage,panel.send,panel.status,panel.can_undo);
  }
  let old = self.returned_until;
  // Gaze can already be primed for the next turn when the previous turn releases.
  let released = matches!(panel.phase, Some(DrivingPhase::Center | DrivingPhase::Primed));
  if !released || self.returned_until.is_some_and(|t| t <= now) {
   self.returned_until = None;
  }
  if released && self.panel.turning() && self.panel.blend.driving == panel.blend.driving {
   self.returned_until = Some(now + Duration::from_millis(700));
  }
  if !error_changed && panel == self.panel && old == self.returned_until {
   return false;
  }
  if panel.live {
   if self.trail.len() >= 48 {
    self.trail.pop_front();
   }
   self.trail.push_back(cockpit::TrailSample {
    yaw: panel.yaw.clamp(-100, 100) as f32 / 100.,
    pitch: panel.pitch.clamp(-100, 100) as f32 / 100.,
    head: panel.head.map(|v| [(v[0] / 45.).clamp(-1., 1.), (v[1] / 45.).clamp(-1., 1.)]),
    eye: panel.eye.map(|v| [(v[0] / 45.).clamp(-1., 1.), (v[1] / 45.).clamp(-1., 1.)]),
   });
  } else {
   self.trail.clear();
  }
  // Compare every other field by construction, including new fields added later.
  // Changing turn eligibility also changes which settings may be edited.
  let same_controls = panel.turning() == self.panel.turning();
  self.panel.head = panel.head;
  self.panel.eye = panel.eye;
  self.panel.phase = panel.phase;
  self.panel.yaw = panel.yaw;
  self.panel.pitch = panel.pitch;
  self.monitor_only = same_controls
   && !error_changed
   && panel == self.panel
   && !self.confirm_exit
   && self.setup.page.is_none()
   && self.setup.edit.is_none()
   && !matches!(self.page, Page::Settings | Page::Connection);
  #[cfg(windows)]
  if self.keys.draft.is_some() {
   self.monitor_only = false;
  }
  self.panel = panel;
  true
 }
}
impl View for Desk {
 type Id = Key;
 fn next_update(&self) -> Option<Instant> {
  self.next
 }
 fn visibility(&mut self, on: bool) {
  self.next = on.then(Instant::now);
 }
 fn refresh(&mut self, now: Instant) -> bool {
  if self.next.is_none() {
   return false;
  }
  self.next = Some(now + Duration::from_millis(if self.panel.paused { 120 } else { 33 }));
  self.sync()
 }
 fn escape(&mut self) -> bool {
  if self.confirm_exit {
   self.confirm_exit = false;
   return true;
  }
  #[cfg(windows)]
  if self.keys.draft.is_some() {
   self.keys.action(bindings::Edit::Cancel);
   return true;
  }
  if self.setup.page.is_some() || self.setup.edit.is_some() {
   self.setup_action(setup::Action::Back);
   return true;
  }
  if self.panel.stage.is_none() {
   if matches!(self.page, Page::Settings | Page::Connection) {
    self.page = self.driving_page;
    return true;
   }
   if self.page != Page::Basic {
    self.page = Page::Basic;
    return true;
   }
   return false;
  }
  self.activate(Key::Cancel);
  true
 }
 fn activate(&mut self, id: Key) {
  match id {
   Key::Setup(action) => self.setup_action(action),
   #[cfg(windows)]
   Key::Edit(a) => self.keys.action(a),
   Key::TryDriving => return self.activate(Key::Mode(true)),
   Key::ToggleSettings => {
    if matches!(self.page, Page::Settings | Page::Connection) {
     self.page = self.driving_page;
    } else {
     self.driving_page = self.page;
     self.page = Page::Settings;
    }
   },
   Key::TuneSides => self.page = Page::Horizontal,
   Key::Page(page) => self.page = page,
   Key::Source(source) if self.file.is_some() && self.panel.stage.is_none() => self.next_source = source,
   Key::NextUi(native) => {
    if let (Some(file), Some(current)) = (&self.file, self.next_native) {
     if native == current {
      return;
     }
     match app::startup::choose(&file.path, native) {
      Ok(()) => {
       self.next_native = Some(native);
       self.error = None;
      },
      Err(_) => self.error = Some(M::StartupFailed.into()),
     }
    }
   },
   Key::KeepEditing => self.confirm_exit = false,
   Key::Discard => return, // host owns termination
   Key::Range(i) => {
    if self.panel.stage.is_none() && self.setup.edit.is_none() && self.range(i).is_some() {
     self.setup_action(setup::Action::Edit(setup::FieldId::Tune(i)));
     if let Some(e) = self.setup.edit.as_mut() {
      e.opener = id;
     }
    }
   },
   Key::Save => self.save(),
   // The host closes the window and the program starts again.
   Key::Relaunch => self.relaunch.set(self.needs_relaunch()),
   Key::CheckInput => self.setup_action(setup::Action::InputHelp),
   Key::OpenMotion => {
    if setup::open_motion().is_err() {
     self.setup_action(setup::Action::InputHelp);
    }
   },
   Key::Theme(theme) => self.style.theme = theme,
   Key::Richness(richness) => self.style.richness = richness,
   Key::CycleTheme => {
    let next = match self.style.theme.resolve_daily(self.os, None) {
     Theme::AnnularEclipse => Theme::MidnightSun,
     Theme::MidnightSun => Theme::LunarEclipse,
     Theme::LunarEclipse => Theme::AnnularEclipse,
    };
    self.style.theme = Preference::Explicit(next);
   },
   Key::ToggleLanguage => {
    self.style.language = if self.english() { "ja-JP" } else { "en-US" };
   },
   Key::Language(language) => self.style.language = language,
   Key::Restore if !self.panel.turning() && self.panel.stage.is_none() => {
    if let Some(next) = self.change(id) {
     self.error = app::set_blend(next, &self.state).err().map(Detail::Diagnostic);
    } else {
     self.error = None;
    }
    if self.error.is_none() {
     self.setup.revert(&self.state);
     self.next_source = self.original_source;
     self.style = self.saved;
     #[cfg(windows)]
     {
      self.keys.current = self.keys.saved.clone();
      self.keys.acknowledged = false;
      self.keys.scan();
     }
    }
   },
   Key::Send => self.send(!self.panel.send),
   Key::Pause => app::set_paused(!self.panel.paused, &self.state),
   Key::Measure | Key::Quick => {
    if self.setup.edit.is_some() || self.setup.processes.is_some() {
     return;
    }
    if self.panel.paused || !matches!(self.panel.stage, None | Some("timeout")) {
     return;
    }

    self.setup.page = None;
    #[cfg(windows)]
    overlay_language::select(self.english());
    guide::guide_action(if id == Key::Quick { Action::Quick } else { Action::Measure }, &self.state)
   },
   Key::Cancel => guide::guide_action(Action::Cancel, &self.state),
   Key::Accept => guide::guide_action(Action::Accept, &self.state),
   Key::Undo => {
    #[cfg(windows)]
    overlay_language::select(self.english());
    guide::guide_action(Action::Undo, &self.state)
   },
   key => {
    if let Some(next) = self.change(key) {
     self.error = app::set_blend(next, &self.state).err().map(Detail::Diagnostic);
    }
   },
  }
  self.sync();
 }
 fn view(&self, ui: &mut Ui<Key>) {
  self.cockpit(ui);
 }
}

#[cfg(windows)]
fn notice(text: &str, flags: u32) -> i32 {
 use windows_sys::Win32::UI::WindowsAndMessaging::MessageBoxW;
 let message: Vec<_> = text.encode_utf16().chain([0]).collect();
 // Both buffers are NUL terminated and remain live until MessageBoxW returns.
 unsafe { MessageBoxW(std::ptr::null_mut(), message.as_ptr(), windows_sys::w!("UNVET"), flags) }
}
fn main() {
 if let Err(err) = run() {
  eprintln!("UNVET: {err}");
  #[cfg(windows)]
  if std::env::args_os().len() == 1 {
   notice(
    &format!("{}\n{err}", M::StartupError.text(language::system_english())),
    windows_sys::Win32::UI::WindowsAndMessaging::MB_ICONERROR,
   );
  }
  std::process::exit(1);
 }
}
#[cfg(windows)]
fn pitch_choice(cfg: &AppConfig) -> Option<bool> {
 use windows_sys::Win32::UI::WindowsAndMessaging::*;
 let lang = Style::read(cfg).language;
 let en = language::use_english(&lang, &sys_locale::get_locale().unwrap_or_default());
 let text = M::UpgradePitch.text(en);
 match notice(text, MB_YESNOCANCEL | MB_ICONQUESTION | MB_DEFBUTTON3) {
  IDYES => Some(true),
  IDNO => Some(false),
  _ => None,
 }
}
fn run() -> Result<(), Box<dyn Error>> {
 if std::env::args_os().skip(1).eq([std::ffi::OsStr::new("--licenses")]) {
  print!("{}", include_str!("../LICENSE.unuit"));
  return Ok(());
 }
 let exe = std::env::current_exe()?;
 app::startup::check_installation(&exe)?;
 let mut args = std::env::args_os().skip(1);
 let direct = args.len() == 0;
 let (flag, profile) = if direct {
  (
   std::ffi::OsString::from("--installed"),
   app::startup::profile(&exe).into_os_string(),
  )
 } else if let (Some(flag), Some(profile), None) = (args.next(), args.next(), args.next()) {
  (flag, profile)
 } else {
  return Err("usage: unvet [--config|--edit-profile <profile.toml>]".into());
 };
 let installed = flag == "--installed" || cfg!(windows) && flag == "--probe-installed";
 if !installed && flag != "--config" && flag != "--edit-profile" && !(cfg!(windows) && (flag == "--probe-vmc" || flag == "--probe-edit")) {
  return Err("expected --config".into());
 }
 #[cfg(windows)]
 diagnostic::init()?;
 let lease = Session::acquire()?;
 let path = PathBuf::from(profile);
 #[allow(unused_mut)]
 let (mut cfg, source) = app::startup::read(&path)?;
 #[cfg(windows)]
 let (mut cfg, source) = if direct && cfg.config_version < CURRENT_CONFIG_VERSION {
  let Some(invert) = pitch_choice(&cfg) else { return Ok(()) };
  if app::startup::read(&path)?.1 != source {
   return Err(M::ProfileChanged.text(language::system_english()).into());
  }
  app::resolve_v2_pitch_migration(invert, &RuntimeState::new(&cfg, path.clone(), true))?;
  app::startup::read(&path)?
 } else {
  (cfg, source)
 };
 let fresh = source.is_none();
 if fresh && !installed {
  return Err("profile not found".into());
 }
 let raw = source.unwrap_or_else(|| format!("config_version = {CURRENT_CONFIG_VERSION}\n"));
 let next_native = if installed && !direct {
  Some(app::startup::selected(&path)?)
 } else {
  None
 };
 let style = Style::read(&cfg);
 #[cfg(windows)]
 let bindings = bindings::Map::read(&cfg, &raw);
 let file = (installed || flag == "--edit-profile" || flag == "--probe-edit").then(|| profile::File {
  path: path.clone(),
  raw,
  fresh,
 });
 if cfg.config_version != CURRENT_CONFIG_VERSION {
  return Err(
   M::UnsupportedProfile
    .text(language::use_english(style.language, &sys_locale::get_locale().unwrap_or_default()))
    .into(),
  );
 }
 let setup = setup::Workspace::new(cfg.clone());
 cfg.runtime.persist_session_settings = false;
 cfg.output.enabled = false;
 #[cfg(windows)]
 let (compatibility, warning) =
  if flag == "--installed" && matches!(cfg.output.backend, OutputBackendKind::Ets2 | OutputBackendKind::Ets2Relative) {
   match trackir::start() {
    Ok(child) => (Some(child), None),
    Err(e) => {
     log::warn!("TrackIR: {e}");
     (
      None,
      Some(match e.kind() {
       std::io::ErrorKind::AlreadyExists => M::TrackRegistration,
       std::io::ErrorKind::NotFound => M::TrackFiles,
       _ => M::TrackSettings,
      }),
     )
    },
   }
  } else {
   (None, None)
  };
 let state = RuntimeState::new(&cfg, path, false).with_live_tuning();
 #[cfg(windows)]
 let (mut worker, title) = if flag == "--probe-vmc" || flag == "--probe-edit" || flag == "--probe-installed" {
  use unvet_config::OutputBackendKind::Ets2;
  let layer = unvet_output::OutputBackendLayer::with_backends(
   Ets2,
   cfg.output.send_filter.clone(),
   vec![(Ets2, Box::new(unvet_output_ets2::Ets2Backend::isolated()))],
  )?;
  if cfg.input.source == InputSource::UnmfZ {
   (lease.start_unmf_loopback(&state, cfg, layer)?, "UNVET / isolated UNMF/Z")
  } else {
   (lease.start_loopback(&state, cfg, layer)?, "UNVET / isolated VMC")
  }
 } else {
  (lease.start(&state, cfg, Some(start_feedback))?, "UNVET / Cockpit")
 };
 #[cfg(not(windows))]
 let (mut worker, title) = (lease.start(&state, cfg, None)?, "UNVET / Cockpit");
 let mut desk = Desk::new(state);
 #[cfg(windows)]
 if flag != "--probe-vmc" {
  desk.keys.init(bindings);
 }
 #[cfg(windows)]
 {
  desk.compatibility = warning;
  if warning.is_some() {
   desk.page = Page::Connection;
  }
 }
 desk.setup = setup;
 desk.setup.offer_driving = app::get_runtime_snapshot(&desk.state).offer_driving;
 desk.file = file;
 desk.next_native = next_native;
 desk.style = style;
 desk.saved = style;
 let relaunch = desk.relaunch.clone();
 let result = host::run(title, SIZE, desk);
 let stopped = worker.stop();
 #[cfg(windows)]
 drop(compatibility);
 stopped?;
 result?;
 if relaunch.get() {
  // Release the exclusive session and the receiver first. The new one needs both.
  drop(worker);
  std::process::Command::new(exe).args(std::env::args_os().skip(1)).spawn()?;
 }
 Ok(())
}

#[cfg(test)]
mod comparison;
#[cfg(all(test, windows))]
mod tests;

#[cfg(test)]
mod edit_tests;
