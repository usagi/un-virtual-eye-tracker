//! Calibration feedback only. The tracking loop owns the session and never waits for graphics.
pub(crate) mod host;
mod paint;

use std::{
 sync::{Arc, Mutex},
 thread,
 time::{Duration, Instant},
};
use unvet_config::NeutralCapture;

use super::guide::PREPARE;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Phase {
 Prepare,
 Measuring,
 Review,
 Applied,
 Timeout,
 SendOn,
 SendOff,
 Restored,
}

#[derive(Clone, Copy)]
struct State {
 phase: Phase,
 until: Instant,
 aim: Option<(Instant, [f32; 2])>,
}

impl State {
 fn view(self, now: Instant) -> Option<View> {
  let left = self.until.saturating_duration_since(now);
  let total = match self.phase {
   Phase::Prepare => PREPARE,
   Phase::Measuring => NeutralCapture::TIMEOUT,
   _ if left.is_zero() => return None,
   _ => Duration::ZERO,
  };
  // A stalled receiver must never strand a topmost window.
  if now.saturating_duration_since(self.until) > Duration::from_millis(250) {
   return None;
  }
  let aim = self
   .aim
   .filter(|(at, _)| now.saturating_duration_since(*at) < Duration::from_millis(250))
   .map(|(_, a)| a);
  Some(View {
   phase: self.phase,
   aim,
   tenths: left.as_millis().div_ceil(100) as u32,
   progress: if total.is_zero() {
    1.
   } else {
    1. - (left.as_secs_f32() / total.as_secs_f32()).clamp(0., 1.)
   },
  })
 }
}
#[derive(Clone, Copy, Debug)]
struct View {
 phase: Phase,
 aim: Option<[f32; 2]>,
 tenths: u32,
 progress: f32,
}

pub(super) struct Session(Arc<Mutex<State>>);
impl unvet_application::guide::Feedback for Session {
 fn sample(&self, at: Instant, head: Option<[f32; 2]>) {
  self.sample(at, head);
 }
 fn transition(&self, stage: &str, now: Instant) {
  self.transition(stage, now);
 }
}

impl Session {
 pub(super) fn start(at: Instant, applied: bool) -> Option<Self> {
  Self::spawn(
   if applied { Phase::Applied } else { Phase::Prepare },
   if applied { at + Duration::from_millis(1100) } else { at },
  )
 }
 #[allow(dead_code)]
 pub(super) fn send_notice(enabled: bool) -> Option<Self> {
  Self::spawn(
   if enabled { Phase::SendOn } else { Phase::SendOff },
   Instant::now() + Duration::from_millis(1150),
  )
 }
 fn spawn(phase: Phase, until: Instant) -> Option<Self> {
  let state = Arc::new(Mutex::new(State { phase, until, aim: None }));
  let locale = crate::overlay_language::locale();
  let weak = Arc::downgrade(&state);
  if let Err(e) = thread::Builder::new().name("unvet-guide".into()).spawn(move || {
   let next = || {
    let s = *weak.upgrade()?.lock().ok()?;
    s.view(Instant::now())
   };
   if let Err(e) = host::run(&locale, next) {
    log::warn!(target:"unvet.input","overlay failed: {e}");
   }
  }) {
   log::warn!(target:"unvet.input","overlay spawn failed: {e}");
   return None;
  }
  Some(Self(state))
 }
 pub(super) fn sample(&self, at: Instant, head: Option<[f32; 2]>) {
  if let Ok(mut s) = self.0.lock() {
   s.aim = head.filter(|a| a.iter().all(|x| x.is_finite())).map(|a| (at, a));
  }
 }
 pub(super) fn transition(&self, stage: &str, now: Instant) {
  let Ok(mut s) = self.0.lock() else { return };
  match stage {
   "measuring" => {
    s.phase = Phase::Measuring;
    s.until += NeutralCapture::TIMEOUT;
   },
   "applied" | "restored" => {
    s.phase = if stage == "applied" { Phase::Applied } else { Phase::Restored };
    s.until = now + Duration::from_millis(1650);
    s.aim = None;
   },
   "review" | "timeout" => {
    s.phase = if stage == "review" { Phase::Review } else { Phase::Timeout };
    s.until = now + Duration::from_millis(1650);
    s.aim = None;
   },
   _ => {},
  }
 }
}
