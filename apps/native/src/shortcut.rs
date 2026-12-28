//! Read only the configured chord while UNVET or a truck simulator owns the foreground.
// No hooks, raw input registration, simulated keys or persistent global reservation.
use super::Desk;
use super::guide::{self, Action};
use std::time::{Duration, Instant};
use crate::desktop::View;
fn active(id: usize) -> bool {
 // SAFETY: compare opaque window handles without dereferencing either.
 unsafe { GetForegroundWindow() as usize == id }
}
use windows_sys::Win32::{
 Foundation::CloseHandle,
 System::Threading::{OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION, QueryFullProcessImageNameW},
 UI::{
  Input::KeyboardAndMouse::*,
  WindowsAndMessaging::{GetForegroundWindow, GetWindowThreadProcessId},
 },
};

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Availability {
 Free,
 Taken,
 Reserved,
 Unknown(u32),
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct Chord {
 key: u16,
 ctrl: bool,
 alt: bool,
 shift: bool,
}
impl Chord {
 pub fn parse(label: &str) -> Option<Self> {
  let mut result = Self {
   key: 0,
   ctrl: false,
   alt: false,
   shift: false,
  };
  for word in label.split('+') {
   let word = word.trim().to_ascii_uppercase();
   match word.as_str() {
    "CTRL" | "CONTROL" if !result.ctrl => result.ctrl = true,
    "ALT" if !result.alt => result.alt = true,
    "SHIFT" if !result.shift => result.shift = true,
    _ if result.key == 0 => {
     result.key = if word.len() == 1 && word.as_bytes()[0].is_ascii_alphanumeric() {
      word.as_bytes()[0] as u16
     } else {
      let n = word.strip_prefix('F')?.parse::<u16>().ok()?;
      if !(1..=24).contains(&n) {
       return None;
      }
      VK_F1 + n - 1
     };
    },
    _ => return None,
   }
  }
  (result.key != 0 && (result.ctrl || result.alt || result.shift || result.key >= VK_F1)).then_some(result)
 }
 // Called only on a short-lived worker thread. Never unregister a failed
 // registration. No app hotkeys share the worker's thread-local ID.
 pub fn probe(self) -> Availability {
  use windows_sys::Win32::Foundation::{ERROR_HOTKEY_ALREADY_REGISTERED, GetLastError};
  if self.key == VK_F12 {
   return Availability::Reserved;
  }
  let mods = (if self.ctrl { MOD_CONTROL } else { 0 }) | (if self.alt { MOD_ALT } else { 0 }) | (if self.shift { MOD_SHIFT } else { 0 });
  // SAFETY: NULL associates the registration with this thread. Release it
  // immediately on success, before allocation, logging, or any other work.
  unsafe {
   if RegisterHotKey(std::ptr::null_mut(), 1, mods | MOD_NOREPEAT, self.key.into()) == 0 {
    return match GetLastError() {
     ERROR_HOTKEY_ALREADY_REGISTERED => Availability::Taken,
     code => Availability::Unknown(code),
    };
   }
   if UnregisterHotKey(std::ptr::null_mut(), 1) == 0 {
    return Availability::Unknown(GetLastError());
   }
  }
  Availability::Free
 }
 fn matches(&self, down: impl Fn(u16) -> bool) -> bool {
  down(self.key)
   && self.ctrl == down(VK_CONTROL)
   && self.alt == down(VK_MENU)
   && self.shift == down(VK_SHIFT)
   && !down(VK_LWIN)
   && !down(VK_RWIN)
 }
}
fn is_game(pid: u32) -> bool {
 if pid == 0 || pid == std::process::id() {
  return false;
 }
 // SAFETY: The handle is used only for this query and closed on both outcomes.
 unsafe {
  let h = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid);
  if h.is_null() {
   return false;
  }
  let mut path = [0u16; 1024];
  let mut n = path.len() as u32;
  let ok = QueryFullProcessImageNameW(h, 0, path.as_mut_ptr(), &mut n);
  CloseHandle(h);
  ok != 0 && super::overlay::host::game(&path[..n as usize])
 }
}

pub struct Shortcut {
 chords: [Option<Chord>; 3],
 last: Option<super::bindings::Map>,
 pressed: [bool; 3],
 holding: bool,
 local: bool,
 next: Instant,
 foreground: (usize, u32),
 game: bool,
 held: bool,
 active: fn(usize) -> bool,
}
impl Shortcut {
 pub fn new(label: &str) -> Self {
  Self {
   chords: [Chord::parse(label), None, None],
   last: None,
   pressed: [true; 3],
   holding: false,
   local: false,
   next: Instant::now(),
   foreground: (0, 0),
   game: false,
   held: false,
   active,
  }
 }

 #[cfg(test)]
 pub fn simulated(&mut self, check: fn(usize) -> bool) {
  self.active = check;
 }
 pub fn deadline(&self) -> Option<Instant> {
  Some(self.next)
 }
 fn edge(&mut self, game: bool, down: bool) -> bool {
  let hit = game && !self.held && down;
  self.held = down;
  hit
 }
 pub fn poll(&mut self, d: &mut Desk) -> bool {
  if !d.keys.enabled {
   self.next = Instant::now() + Duration::from_secs(60);
   return false;
  }
  let now = Instant::now();
  if now < self.next {
   return false;
  }
  let mut pid = 0;
  // SAFETY: no input is injected. A missing foreground window gives PID 0.
  let hwnd = unsafe {
   let w = GetForegroundWindow();
   if !w.is_null() {
    GetWindowThreadProcessId(w, &mut pid);
   }
   w
  };
  let changed = self.foreground != (hwnd as usize, pid);
  if changed {
   self.foreground = (hwnd as usize, pid);
   self.game = is_game(pid);
   self.local = pid == std::process::id();
   log::info!(target:"unvet.input","foreground {}",if self.game{"game"}else if self.local{"unvet"}else{"other"});
  }
  let updated = self.last.as_ref() != Some(&d.keys.current);
  if updated {
   self.last = Some(d.keys.current.clone());
   self.chords = d.keys.current.chords();
  }
  let scope = (self.game || self.local) && d.keys.draft.is_none() && d.setup.edit.is_none() && !d.confirm_exit;
  self.next = now + Duration::from_millis(if scope { 12 } else { 100 });
  let down = |vk: u16| unsafe { GetAsyncKeyState(i32::from(vk)) < 0 };
  let pressed = self.chords.map(|c| scope && c.is_some_and(|c| down(c.key)));
  let exact = self.chords.map(|c| scope && c.is_some_and(|c| c.matches(down)));
  self.update(d, changed || updated || !scope, pressed, exact)
 }
 fn update(&mut self, d: &mut Desk, reset: bool, pressed: [bool; 3], exact: [bool; 3]) -> bool {
  let old = self.pressed;
  self.pressed = if reset { [true; 3] } else { pressed };
  if self.holding && (reset || !exact[1]) {
   log::info!(target:"unvet.input","hold release reset={reset}");
   self.holding = false;
   d.send(false);
   d.sync();
   return true;
  }
  if reset {
   return false;
  }
  for i in 0..3 {
   if old[i] || !pressed[i] || !exact[i] {
    continue;
   }
   let blocked = d.keys.warnings[i] && !d.keys.acknowledged;
   log::info!(target:"unvet.input","hotkey source={} action={} chord={} conflict_blocked={blocked}",
    if self.game{"game"}else{"unvet"},["center","send","undo"][i],d.keys.cap(i));
   if blocked {
    continue;
   }
   d.sync();
   match i {
    0 if d.panel.paused || !matches!(d.panel.stage, None | Some("timeout")) => {
     log::info!(target:"unvet.input","center rejected paused={} stage={:?}",d.panel.paused,d.panel.stage);
     return false;
    },
    0 => {
     self.held = false;
     if self.game {
      return self.dispatch(d, true, true);
     }
     d.activate(super::Key::Quick);
    },
    1 => {
     self.holding = d.keys.current.hold;
     d.send(self.holding || !d.panel.send);
     d.sync();
    },
    _ if d.panel.can_undo && !d.panel.paused && matches!(d.panel.stage, None | Some("applied")) => {
     d.activate(super::Key::Undo);
    },
    _ => {
     log::info!(target:"unvet.input","undo unavailable");
     return false;
    },
   }
   return true;
  }
  false
 }
 pub(super) fn dispatch(&mut self, d: &mut Desk, game: bool, down: bool) -> bool {
  if !self.edge(game, down) {
   return false;
  }
  let changed = d.sync();
  if d.panel.paused || !matches!(d.panel.stage, None | Some("timeout")) {
   return changed;
  }
  super::overlay_language::select(d.english());
  guide::guide_action(Action::QuickInWindow(self.foreground.0, self.active), &d.state);
  true
 }
}
#[cfg(test)]
mod tests {
 use super::*;
 #[test]
 fn shortcut_scope_edges_and_exact_modifiers() {
  let mut key = Shortcut::new("Ctrl+Shift+R");
  let chord = key.chords[0].unwrap();
  assert!(chord.matches(|k| [VK_CONTROL, VK_SHIFT, VK_R].contains(&k)));
  assert!(!chord.matches(|k| [VK_CONTROL, VK_SHIFT, VK_R, VK_MENU].contains(&k)));
  assert!(!key.edge(false, true));
  assert!(!key.edge(true, true));
  assert!(!key.edge(true, false));
  assert!(key.edge(true, true));
  assert!(!key.edge(true, true));
  assert!(!key.edge(true, false));
  assert!(key.edge(true, true));
  for label in ["", "R", "Ctrl+", "Shift+F25", "Ctrl+R+P", "Alt+Alt+W"] {
   assert!(Chord::parse(label).is_none())
  }
  assert_eq!(Chord::parse("Ctrl+Shift+F10").unwrap().key, VK_F10);
 }
}
#[test]
fn output_edges() {
 super::diagnostic::test_trace();
 let mut cfg = super::AppConfig::default();
 cfg.runtime.persist_session_settings = false;
 cfg.output.enabled = false;
 let mut d = Desk::new(super::RuntimeState::new(&cfg, Default::default(), false));
 let mut h = Shortcut::new("Ctrl+F8");
 let off = [false; 3];
 let key = [true; 3];
 let send = [false, true, false];
 h.update(&mut d, false, off, off);
 d.keys.warnings[1] = true;
 assert!(!h.update(&mut d, false, key, send));
 assert!(!d.panel.send);
 d.keys.acknowledged = true;
 h.update(&mut d, false, off, off);
 assert!(h.update(&mut d, false, key, send));
 assert!(d.panel.send);
 assert!(!h.update(&mut d, false, key, [true, false, false]));
 assert!(!h.update(&mut d, false, key, send));
 assert!(d.panel.send);
 h.update(&mut d, false, off, off);
 assert!(h.update(&mut d, false, key, send));
 assert!(!d.panel.send);
 d.keys.current.hold = true;
 for lost in [false, true] {
  h.update(&mut d, false, off, off);
  assert!(h.update(&mut d, false, key, send));
  assert!(d.panel.send);
  assert!(h.update(&mut d, lost, off, off));
  assert!(!d.panel.send);
 }
}
