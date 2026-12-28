use super::shortcut::{Availability, Chord};
use super::*;
use std::collections::BTreeMap;
use std::{collections::BTreeSet, fs, path::Path};
use unvet_config::ClutchHotkeyMode;

#[derive(Clone, PartialEq, Debug)]
pub struct Map {
 pub labels: [String; 3],
 pub hold: bool,
}
impl Map {
 pub fn suggested() -> Self {
  Self {
   labels: ["Ctrl+F8", "Ctrl+Shift+F8", "Alt+F8"].map(String::from),
   hold: false,
  }
 }
 pub fn read(c: &AppConfig, raw: &str) -> Self {
  let mut m = Self::suggested();
  let doc = raw.parse::<toml_edit::DocumentMut>().ok();
  let r = doc.as_ref().and_then(|d| d.get("runtime"));
  let rt = &c.runtime;
  for (i, k) in FIELDS.iter().enumerate() {
   if r.and_then(|d| d.get(k)).is_some() {
    m.labels[i] = [&rt.hotkey_recalibrate, &rt.hotkey_toggle, &rt.hotkey_undo_center][i].clone();
   }
  }
  m.hold = rt.clutch_hotkey_mode == ClutchHotkeyMode::PressOnReleaseOff;
  m
 }
 pub fn chords(&self) -> [Option<Chord>; 3] {
  self.labels.each_ref().map(|s| Chord::parse(s))
 }
 fn duplicate(&self, i: usize) -> bool {
  let c = self.chords();
  c[i].is_some() && c.iter().filter(|x| **x == c[i]).count() > 1
 }
 pub fn valid(&self) -> bool {
  self
   .labels
   .iter()
   .enumerate()
   .all(|(i, s)| s.is_empty() || (Chord::parse(s).is_some() && !self.duplicate(i)))
 }
 pub fn write(&self, old: &Self, doc: &mut toml_edit::DocumentMut) {
  for (i, k) in FIELDS.iter().enumerate() {
   if old.labels[i] != self.labels[i] {
    doc["runtime"][*k] = toml_edit::value(&self.labels[i]);
   }
  }
  if old.hold != self.hold {
   doc["runtime"]["clutch_hotkey_mode"] = toml_edit::value(if self.hold { "press_on_release_off" } else { "toggle" });
  }
 }
}
const FIELDS: [&str; 3] = ["hotkey_recalibrate", "hotkey_toggle", "hotkey_undo_center"];
#[derive(Default)]
struct Controls {
 uses: BTreeSet<(String, String, String)>,
 files: usize,
 partial: bool,
}
impl Controls {
 fn parse(&mut self, game: &str, src: &str) {
  let mut found = false;
  for line in src.lines() {
   let Some((_, line)) = line.split_once("\"mix ") else { continue };
   let Some((action, expr)) = line.split_once(' ') else { continue };
   for part in expr.split("keyboard.").skip(1) {
    let key: String = part.chars().take_while(|c| c.is_ascii_alphanumeric() || *c == '_').collect();
    if key.is_empty() {
     continue;
    }
    found = true;
    // SCS names the main row key0..key9, and the keypad num0..num9.
    let key = key.to_ascii_uppercase();
    let symbol = key
     .strip_prefix("KEY")
     .filter(|s| s.len() == 1 && s.as_bytes()[0].is_ascii_digit())
     .unwrap_or(&key);
    self.uses.insert((symbol.to_owned(), game.into(), action.into()));
   }
  }
  if found { self.files += 1 } else { self.partial = true }
 }
 fn load() -> Self {
  use std::os::windows::ffi::OsStringExt;
  use windows_sys::Win32::UI::Shell::{CSIDL_PERSONAL, SHGetFolderPathW};
  let mut buf = [0u16; 260];
  // SAFETY: SHGetFolderPathW accepts a MAX_PATH buffer. No CSIDL_FLAG_CREATE.
  if unsafe {
   SHGetFolderPathW(
    std::ptr::null_mut(),
    CSIDL_PERSONAL as i32,
    std::ptr::null_mut(),
    0,
    buf.as_mut_ptr(),
   )
  } != 0
  {
   return Self::default();
  }
  let end = buf.iter().position(|v| *v == 0).unwrap_or(buf.len());
  Self::scan(Path::new(&std::ffi::OsString::from_wide(&buf[..end])))
 }
 fn scan(root: &Path) -> Self {
  let mut s = Self::default();
  for (game, folder) in [("ETS2", "Euro Truck Simulator 2"), ("ATS", "American Truck Simulator")] {
   for sub in ["profiles", "steam_profiles"] {
    let dir = root.join(folder).join(sub);
    let profiles = match fs::read_dir(dir) {
     Ok(p) => p,
     Err(e) => {
      s.partial |= e.kind() != std::io::ErrorKind::NotFound;
      continue;
     },
    };
    for item in profiles {
     let Ok(item) = item else {
      s.partial = true;
      continue;
     };
     if !item.file_type().is_ok_and(|t| t.is_dir()) {
      continue;
     }
     let p = item.path().join("controls.sii");
     if !fs::metadata(&p).is_ok_and(|m| m.is_file() && m.len() < 4 * 1024 * 1024) {
      s.partial = true;
      continue;
     }
     match fs::read_to_string(p) {
      Ok(src) => s.parse(game, &src),
      Err(_) => s.partial = true,
     }
    }
   }
  }
  s
 }
 fn conflicts(&self, key: &str) -> Vec<String> {
  let key = key.rsplit('+').next().unwrap_or("").trim().to_ascii_uppercase();
  let mut hits: Vec<_> = self.uses.iter().filter(|(k, _, _)| k == &key).collect();
  hits.sort_by_key(|(_, _, a)| {
   !matches!(
    a.as_str(),
    "radio" | "headreset" | "headtren" | "cam1" | "cam2" | "cam3" | "cam4" | "cam5" | "cam6" | "cam7" | "cam8" | "cam9" | "cam0"
   )
  });
  hits.into_iter().map(|(_, g, a)| format!("{g} / {a}")).collect()
 }
}
/// One snapshot per user action. Never query the OS while painting or tracking.
#[derive(Default, Clone, PartialEq)]
struct Survey {
 windows: BTreeMap<Chord, Availability>,
 suggestion: Option<[String; 3]>,
}
impl Survey {
 fn status(&self, label: &str) -> Option<Availability> {
  Chord::parse(label).map(|k| self.windows.get(&k).copied().unwrap_or(Availability::Unknown(0)))
 }
 fn collect(controls: &Controls, current: &Map, draft: &Map, mut probe: impl FnMut(Chord) -> Availability) -> Self {
  let mut out = Self::default();
  for chord in current.chords().into_iter().chain(draft.chords()).flatten() {
   out.windows.entry(chord).or_insert_with(|| probe(chord));
  }
  // A missing controls.sii is not evidence that any game key is free.
  if controls.files == 0 {
   return out;
  }
  let mut labels = draft.labels.clone();
  let mut used = BTreeSet::new();
  let mut missing = Vec::new();
  for (i, label) in labels.iter().enumerate() {
   if out.status(label) != Some(Availability::Free) || !controls.conflicts(label).is_empty() || !used.insert(Chord::parse(label).unwrap()) {
    missing.push(i);
   }
  }
  if missing.is_empty() {
   return out;
  }
  // Keep all conflict-free choices. Prefer a familiar group on a single
  // main key. Exclude F4, F10, F12 and Ctrl+Alt (AltGr).
  for n in [8, 7, 6, 9, 5, 3, 2, 1, 11] {
   let key = format!("F{n}");
   if !controls.conflicts(&key).is_empty() {
    continue;
   }
   missing.retain(|&i| {
    for prefix in [
     ["Ctrl", "Shift", "Ctrl+Shift", "Alt", "Alt+Shift"],
     ["Ctrl+Shift", "Shift", "Ctrl", "Alt", "Alt+Shift"],
     ["Alt", "Alt+Shift", "Shift", "Ctrl+Shift", "Ctrl"],
    ][i]
    {
     let candidate = format!("{prefix}+{key}");
     let chord = Chord::parse(&candidate).unwrap();
     if !used.contains(&chord) && *out.windows.entry(chord).or_insert_with(|| probe(chord)) == Availability::Free {
      used.insert(chord);
      labels[i] = candidate;
      return false;
     }
    }
    true
   });
   if missing.is_empty() {
    out.suggestion = Some(labels);
    break;
   }
  }
  out
 }
}
pub struct Editor {
 pub current: Map,
 pub saved: Map,
 pub draft: Option<Map>,
 pub recording: Option<usize>,
 controls: Controls,
 survey: Survey,
 changed: bool,
 pub warnings: [bool; 3],
 pub acknowledged: bool,
 pub invalid: bool,
 pub enabled: bool,
}
impl Default for Editor {
 fn default() -> Self {
  let current = Map::suggested();
  Self {
   saved: current.clone(),
   current,
   draft: None,
   recording: None,
   controls: Controls::default(),
   survey: Survey::default(),
   changed: false,
   warnings: [false; 3],
   acknowledged: false,
   invalid: false,
   enabled: false,
  }
 }
}
impl Editor {
 pub fn init(&mut self, m: Map) {
  self.enabled = true;
  self.saved = m.clone();
  self.current = m;
  self.scan();
 }
 pub fn scan(&mut self) {
  let next = Controls::load();
  let draft = self.draft.as_ref().unwrap_or(&self.current);
  let survey = std::thread::scope(|scope| {
   std::thread::Builder::new()
    .name("unvet-key-check".into())
    .spawn_scoped(scope, || Survey::collect(&next, &self.current, draft, Chord::probe))
    .ok()
    .and_then(|t| t.join().ok())
    .unwrap_or_default()
  });
  self.changed = next.uses != self.controls.uses || draft.labels.iter().any(|k| survey.status(k) != self.survey.status(k));
  if self.changed || self.current.labels.iter().any(|k| survey.status(k) != self.survey.status(k)) {
   self.acknowledged = false;
  }
  self.controls = next;
  self.survey = survey;
  self.check();
 }
 pub fn check(&mut self) {
  self.warnings = std::array::from_fn(|i| {
   self.current.duplicate(i)
    || (!self.current.labels[i].is_empty()
     && (self.survey.status(&self.current.labels[i]) != Some(Availability::Free)
      || !self.controls.conflicts(&self.current.labels[i]).is_empty()))
  });
 }
 pub fn action(&mut self, a: Edit) {
  self.invalid = false;
  self.changed = false;
  self.recording = None;
  match a {
   Edit::Open | Edit::Cap(_) => {
    self.draft = Some(self.current.clone());
    self.scan();
    self.changed = false;
   },
   Edit::Cancel => self.draft = None,
   Edit::Record(i) => self.recording = Some(i),
   Edit::Clear(i) => {
    if let Some(m) = &mut self.draft {
     m.labels[i].clear();
     self.scan();
     self.changed = false;
    }
   },
   Edit::Refresh => {
    self.scan();
    self.changed = false;
   },
   Edit::Suggest => {
    self.scan();
    if let (Some(m), Some(labels)) = (&mut self.draft, &self.survey.suggestion) {
     m.labels = labels.clone();
     self.survey.suggestion = None;
    }
    self.changed = false;
   },
   Edit::Hold => {
    if let Some(m) = &mut self.draft {
     m.hold = !m.hold
    }
   },
   Edit::Apply => {
    if self.draft.as_ref().is_some_and(Map::valid) {
     self.scan();
     if self.changed {
      return;
     }
     self.current = self.draft.take().unwrap();
     self.check();
     self.acknowledged = true;
     log::info!(target:"unvet.input","bindings applied center={} send={} undo={} warnings={:?}",self.cap(0),self.cap(1),self.cap(2),self.warnings);
    }
   },
  }
 }
 pub fn record(&mut self, event: &winit::event::KeyEvent, mods: winit::keyboard::ModifiersState) {
  use winit::{
   keyboard::{Key, NamedKey},
   platform::modifier_supplement::KeyEventExtModifierSupplement,
  };
  if event.repeat {
   return;
  }
  let Some(i) = self.recording else { return };
  let key = match event.key_without_modifiers() {
   Key::Named(NamedKey::Escape) => {
    self.recording = None;
    self.invalid = false;
    return;
   },
   Key::Named(NamedKey::Control | NamedKey::Alt | NamedKey::Shift | NamedKey::Super) => return,
   Key::Named(k) => format!("{k:?}"),
   Key::Character(c) => c.to_ascii_uppercase(),
   _ => String::new(),
  };
  let mut label = String::new();
  if mods.control_key() {
   label.push_str("Ctrl+")
  }
  if mods.shift_key() {
   label.push_str("Shift+")
  }
  if mods.alt_key() {
   label.push_str("Alt+")
  }
  label.push_str(&key);
  self.invalid = event.location == winit::keyboard::KeyLocation::Numpad || mods.super_key() || Chord::parse(&label).is_none();
  if !self.invalid {
   if let Some(m) = &mut self.draft {
    m.labels[i] = label;
    self.scan();
    self.changed = false;
   }
   self.recording = None;
  }
 }
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Edit {
 Open,
 Cap(usize),
 Cancel,
 Record(usize),
 Clear(usize),
 Hold,
 Suggest,
 Refresh,
 Apply,
}

impl Editor {
 pub fn cap(&self, i: usize) -> String {
  let s = &self.current.labels[i];
  let label = if s.is_empty() {
   "—".into()
  } else if Chord::parse(s).is_none() {
   "?".into()
  } else {
   let label = s.replace("Control+", "Ctrl+").replace(' ', "");
   if label.len() > 14 { label.replace("Shift+", "⇧+") } else { label }
  };
  format!("{}{label}", if self.warnings[i] && !self.acknowledged { "! " } else { "" })
 }
}
impl Desk {
 pub fn key_view(&self, ui: &mut Ui<Key>) {
  let e = &self.keys;
  let m = e.draft.as_ref().unwrap();
  let (x, y) = super::origin(ui.bounds.w, ui.bounds.h);
  let b = |l, t, w, h| area(x + l, y + t, w, h);
  let theme = self.style.theme.resolve_daily(self.os, None);
  let pal = cockpit::palette(theme, self.style.richness);
  let s = pal.s;
  let gold = pal.gold;
  let edit = |k| Some(Key::Edit(k));
  ui.paint(Text(b(32., 23., 900., 38.), Value, self.msg(M::ShortcutTitle), s.text));
  ui.paint(Text(b(32., 65., 950., 29.), Label, self.msg(M::ShortcutHelp), s.secondary));
  let mut risk = false;
  for i in 0..3 {
   let t = 108. + i as f32 * 94.;
   let row = b(26., t, 948., 85.);
   ui.canvas(|c| {
    c.rect_radii_alpha(
     row,
     [12.; 4],
     pal.card,
     if pal.richness == Richness::UnSimple { 1. } else { 0.78 },
     0.,
    );
    c.rect_radii_alpha(row, [12.; 4], pal.card_border, 1., 1.);
    if pal.richness != Richness::UnSimple {
     c.rect_radii_alpha(row.local(14., 1., row.w - 28., 1.), [0.; 4], pal.edge_highlight, 0.30, 0.);
    }
   });
   ui.paint(Text(
    b(46., t + 11., 244., 30.),
    Label,
    [M::CenterView, M::GameOutput, M::UndoCentering].map(|k| self.msg(k))[i],
    s.text,
   ));
   let recording = e.recording == Some(i);
   let cap = if recording {
    self.msg(M::PressKeys)
   } else if m.labels[i].is_empty() {
    self.msg(M::Unbound)
   } else if m.labels[i].len() > 21 {
    "?"
   } else {
    &m.labels[i]
   };
   let rec_rect = b(294., t + 9., 240., 39.);
   let (rec_state, rec_focus) = ui.control(Key::Edit(Edit::Record(i)), rec_rect);
   if rec_focus {
    unuit::widgets::surface::focus(rec_rect, 8., s, |cmd| ui.paint(cmd));
   }
   let rec_pressed = rec_state == unuit::widgets::ButtonState::Pressed;
   let rec_hot = rec_state != unuit::widgets::ButtonState::Ready;
   let rec_fill = if recording {
    controls::mix(pal.card, pal.gold, 20)
   } else {
    let base = controls::mix(pal.bg, pal.card, if pal.is_dark { 40 } else { 88 });
    controls::mix(
     base,
     s.text,
     match (rec_pressed, rec_hot) {
      (true, _) => if pal.is_dark { 12 } else { 8 },
      (_, true) => if pal.is_dark { 7 } else { 4 },
      _ => 0,
     },
    )
   };
   let rec_edge = if recording || rec_hot { pal.gold } else { pal.card_border };
   let rec_ink = if recording {
    pal.gold
   } else if m.labels[i].is_empty() {
    pal.soft
   } else {
    pal.text
   };
   ui.paint(Fill(rec_rect, 8., rec_fill));
   ui.paint(Stroke(rec_rect, 8., if recording { 1.5 } else { 1. }, rec_edge));
   ui.paint(Text(rec_rect.local(0., if rec_pressed { 1. } else { 0. }, rec_rect.w, rec_rect.h), Button, cap, rec_ink));
   controls::gold_button(ui, b(545., t + 9., 91., 39.), edit(Edit::Clear(i)), self.msg(M::Clear), false, &pal);
   if i == 1 {
    controls::gold_button(
     ui,
     b(652., t + 9., 300., 39.),
     edit(Edit::Hold),
     if m.hold {
      self.msg(M::HoldToSend)
     } else {
      self.msg(M::ToggleOnPress)
     },
     false,
     &pal,
    );
   }
   let conflicts = e.controls.conflicts(&m.labels[i]);
   let external = match e.survey.status(&m.labels[i]) {
    Some(Availability::Taken) => Some(self.msg(M::WindowsTaken).to_owned()),
    Some(Availability::Reserved) => Some(self.msg(M::ReservedByWindows).to_owned()),
    Some(Availability::Unknown(code)) => Some(format!("{} ({code})", self.msg(M::UnknownAvailability))),
    _ => None,
   };
   let conflict = !conflicts.is_empty() || external.is_some();
   risk |= conflict;
   let mut msg = if recording {
    self.msg(M::ChordHint).to_owned()
   } else if m.duplicate(i) {
    self.msg(M::DuplicateBinding).into()
   } else if m.labels[i].is_empty() {
    self.msg(M::ButtonOnly).into()
   } else if Chord::parse(&m.labels[i]).is_none() {
    self.msg(M::UnsupportedKey).into()
   } else if conflict {
    let mut reasons = external.into_iter().collect::<Vec<_>>();
    reasons.extend(conflicts.iter().take(2).map(|name| self.game_action(name)));
    let more = if conflicts.len() > 2 { " …" } else { "" };
    format!("{} {}{more}", self.msg(M::Conflict), reasons.join("   ·   "))
   } else if e.controls.files == 0 {
    self.msg(M::GamesUnknown).into()
   } else {
    self.msg(M::NoGameMatch).into()
   };
   while msg.chars().count() > 78 {
    msg.pop();
   }
   ui.paint(Text(
    b(46., t + 48., 900., 28.),
    Status,
    &msg,
    if conflict || m.duplicate(i) { gold } else { s.secondary },
   ));
  }
  controls::gold_button(
   ui,
   b(30., 402., 226., 41.),
   (e.survey.suggestion.is_some() && e.recording.is_none()).then_some(Key::Edit(Edit::Suggest)),
   self.msg(M::PreviewSuggestion),
   false,
   &pal,
  );
  controls::gold_button(ui, b(846., 402., 122., 41.), edit(Edit::Refresh), self.msg(M::Recheck), false, &pal);
  let info = if let Some(keys) = &e.survey.suggestion {
   format!("{}   {}", self.msg(M::InOrder), keys.join("   /   "))
  } else if e.controls.files == 0 {
   self.msg(M::MissingProfiles).into()
  } else if risk {
   self.msg(M::NoSuggestion).into()
  } else {
   self.msg(M::NoConflict).into()
  };
  ui.paint(Text(b(272., 407., 566., 31.), Status, &info, s.text));
  let coverage = format!(
   "Windows  ·  {} {}   /   {}",
   self.msg(M::Profiles),
   e.controls.files,
   if e.controls.partial || e.controls.files == 0 {
    self.msg(M::IncompleteScan)
   } else {
    self.msg(M::ScanScope)
   }
  );
  ui.paint(Text(b(32., 568., 495., 32.), Status, &coverage, s.secondary));
  ui.paint(Text(
   b(32., 466., 942., 32.),
   Label,
   if e.changed {
    self.msg(M::ReviewAgain)
   } else if e.invalid {
    self.msg(M::ModifiersHint)
   } else if risk {
    self.msg(M::SuspendedKeys)
   } else {
    self.msg(M::ShortcutScope)
   },
   if risk || e.invalid || e.changed { gold } else { s.text },
  ));
  ui.paint(Text(
   b(32., 505., 930., 29.),
   Status,
   if self.file.is_some() {
    self.msg(M::ApplySaveHint)
   } else {
    self.msg(M::TemporaryChange)
   },
   s.secondary,
  ));
  controls::gold_button(ui, b(535., 561., 161., 48.), edit(Edit::Cancel), self.msg(M::CancelBinding), false, &pal);
  controls::gold_button(
   ui,
   b(708., 561., 260., 48.),
   (e.recording.is_none() && m.valid()).then_some(Key::Edit(Edit::Apply)),
   if risk {
    self.msg(M::AcceptConflict)
   } else {
    self.msg(M::ApplyAndReturn)
   },
   true,
   &pal,
  );
 }
}

#[cfg(test)]
mod tests {
 use super::*;
 use crate::desktop::{Raster, Screen};
 #[test]
 fn main_row_digits_warn_without_matching_keypad() {
  let mut e = Editor::default();
  for n in 0..10 {
   let key = format!("Ctrl+Shift+{n}");
   e.controls.parse("ETS2", &format!("\"mix keypad `keyboard.num{n}?0`\""));
   assert!(e.controls.conflicts(&key).is_empty());
   e.controls.parse("ETS2", &format!("\"mix cam{n} `keyboard.key{n}?0 | joy.b2?0`\""));
   assert_eq!(e.controls.conflicts(&key), [format!("ETS2 / cam{n}")]);
   e.current.labels[0] = key;
   e.check();
   assert!(e.warnings[0] && !e.acknowledged);
  }
 }
 #[test]
 fn joint_suggestion() {
  let mut c = Controls::default();
  let mut m = Map::suggested();
  m.labels[1] = "Ctrl+Shift+2".into();
  let free = |_| Availability::Free;
  assert_eq!(Survey::collect(&c, &m, &m, free).suggestion, None);
  c.parse("ETS2", r#""mix cam2 `keyboard.key2?0`""#);
  let probe = |ch| {
   if Some(ch) == Chord::parse("Ctrl+F8") {
    Availability::Taken
   } else {
    Availability::Free
   }
  };
  let s = Survey::collect(&c, &m, &m, probe);
  assert_eq!(s.suggestion.unwrap(), ["Shift+F8", "Ctrl+Shift+F8", "Alt+F8"]);
  c.parse("ATS", r#""mix other `keyboard.f8?0`""#);
  let s = Survey::collect(&c, &m, &m, probe);
  assert_eq!(s.suggestion.unwrap(), ["Ctrl+F7", "Ctrl+Shift+F7", "Alt+F7"]);
  assert!(Survey::collect(&c, &m, &m, |_| Availability::Unknown(5)).suggestion.is_none());
 }
 #[test]
 fn new_registration_between_preview_and_apply() {
  use windows_sys::Win32::UI::Input::KeyboardAndMouse::*;
  let mut e = Editor::default();
  e.init(Map::suggested());
  e.action(Edit::Open);
  let draft = e.draft.as_mut().unwrap();
  draft.labels[0] = "Ctrl+Shift+F23".into();
  e.scan();
  let key = Chord::parse("Ctrl+Shift+F23").unwrap();
  assert_eq!(e.survey.windows[&key], Availability::Free);
  // The test owns only this thread-local registration; the scanner uses a separate thread.
  let ok = unsafe { RegisterHotKey(std::ptr::null_mut(), 87, MOD_CONTROL | MOD_SHIFT | MOD_NOREPEAT, VK_F23.into()) };
  assert_ne!(ok, 0);
  e.action(Edit::Apply);
  let released = unsafe { UnregisterHotKey(std::ptr::null_mut(), 87) };
  assert_ne!(released, 0);
  assert!(e.changed && e.draft.is_some());
  assert_eq!(e.survey.windows[&key], Availability::Taken);
  assert_eq!(e.current, e.saved);
  e.action(Edit::Refresh);
  assert_eq!(e.survey.windows[&key], Availability::Free);
  e.action(Edit::Apply);
  assert_eq!(e.current.labels[0], "Ctrl+Shift+F23");
 }
 #[test]
 fn local_suggestion() {
  let mut cfg = AppConfig::default();
  cfg.runtime.persist_session_settings = false;
  let mut d = Desk::new(RuntimeState::new(&cfg, PathBuf::new(), false));
  let mut m = Map::suggested();
  m.labels[1] = "Ctrl+Shift+2".into();
  m.hold = true;
  d.keys.init(m.clone());
  d.keys.action(Edit::Open);
  println!(
   "combined survey {:?} recommendation {:?}",
   d.keys.survey.status("Ctrl+F8"),
   d.keys.survey.suggestion
  );
  let mut r = Raster::new(1000, 640, 1.).unwrap();
  let mut shot = |d: &Desk, i| {
   if let Some(dir) = std::env::var_os("UNVET_HUD_SHOTS") {
    comparison::picture(d, &mut r, &PathBuf::from(dir), i);
   }
  };
  d.style.language = "ja-JP";
  d.style.theme = Preference::Explicit(Theme::AnnularEclipse);
  shot(&d, 60);
  if let Some(labels) = d.keys.survey.suggestion.clone() {
   d.keys.action(Edit::Suggest);
   assert_eq!(d.keys.current, m);
   assert_eq!(d.keys.draft.as_ref().unwrap().labels, labels);
   assert!(d.keys.draft.as_ref().unwrap().hold);
   shot(&d, 61);
   d.keys.action(Edit::Apply);
   assert_eq!(d.keys.current.labels, labels);
   assert_eq!(d.keys.saved, m);
   assert!(!d.keys.warnings.contains(&true));
  }
 }
 #[test]
 fn conflicts_and_editor() {
  crate::diagnostic::test_trace();
  let mut cfg = AppConfig::default();
  cfg.runtime.persist_session_settings = false;
  let raw = "config_version=2\n[runtime]\nhotkey_toggle='Ctrl+Shift+F12'\nhotkey_recalibrate='Ctrl+Shift+R'\n";
  let mut d = Desk::new(RuntimeState::new(&cfg, PathBuf::new(), false));
  d.keys.init(Map::read(&cfg, raw));
  println!(
   "Local controls files: {}, partial {}, F8 {:?}, R {:?}, F12 {:?}",
   d.keys.controls.files,
   d.keys.controls.partial,
   d.keys.controls.conflicts("F8"),
   d.keys.controls.conflicts("R"),
   d.keys.controls.conflicts("F12")
  );
  if let Some(dir) = std::env::var_os("UNVET_HUD_SHOTS") {
   d.style.language = "ja-JP";
   d.style.theme = Preference::Explicit(Theme::AnnularEclipse);
   d.keys.draft = Some(d.keys.current.clone());
   comparison::picture(&d, &mut Raster::new(1000, 640, 1.).unwrap(), &PathBuf::from(&dir), 50);
   let draft = d.keys.draft.as_mut().unwrap();
   draft.labels[0] = "Ctrl+Shift+1".into();
   draft.labels[1] = "Ctrl+Shift+2".into();
   comparison::picture(&d, &mut Raster::new(1000, 640, 1.).unwrap(), &PathBuf::from(dir), 51);
  }
  d.keys.controls = Controls::default();
  d.keys.controls.parse(
   "ETS2",
   r#"config_lines[1]: "mix radio `keyboard.r?0`"
 config_lines[2]: "mix headreset `keyboard.f12?0`""#,
  );
  d.keys.survey = Survey::collect(&d.keys.controls, &d.keys.current, &d.keys.current, |_| Availability::Free);
  d.keys.check();
  assert_eq!(d.keys.warnings, [true, true, false]);
  let mut r = Raster::new(1000, 640, 1.).unwrap();
  for (n, lang) in ["ja-JP", "en-US"].into_iter().enumerate() {
   d.style.language = lang;
   d.style.theme = Preference::Explicit(if n == 0 { Theme::AnnularEclipse } else { Theme::MidnightSun });
   d.keys.draft = None;
   for i in 0..5 {
    match i {
     1 => d.keys.draft = Some(d.keys.current.clone()),
     2 => d.keys.action(Edit::Suggest),
     3 => d.keys.action(Edit::Record(0)),
     4 => {
      d.keys.action(Edit::Cancel);
      d.keys.action(Edit::Suggest);
      d.keys.action(Edit::Apply);
     },
     _ => {},
    }
    r.begin();
    Screen::default().draw(&d, area(0., 0., 1000., 640.), |p| r.paint(p));
    if let Some(dir) = std::env::var_os("UNVET_HUD_SHOTS") {
     comparison::picture(&d, &mut r, &PathBuf::from(dir), 30 + n * 10 + i);
    }
    assert_eq!((r.missing, r.overflows), (0, 0), "{lang} screen {i}");
   }
   d.keys.current = d.keys.saved.clone();
   d.keys.acknowledged = false;
   d.keys.check();
  }
  let mut m = Map::suggested();
  m.labels[1] = "Control+F8".into();
  assert!(!m.valid());
 }
}
