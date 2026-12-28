use super::*;

/// Optional host-owned calibration visual. Dropping the session dismisses it.
pub trait Feedback: Send {
 fn sample(&self, at: Instant, head: Option<[f32; 2]>);
 fn transition(&self, stage: &str, now: Instant);
}
pub type StartFeedback = fn(Instant, bool) -> Option<Box<dyn Feedback>>;

pub const PREPARE: Duration = Duration::from_secs(2);

#[derive(Debug, Clone, Copy, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Action {
 Trial,
 #[serde(skip)]
 Quick,
 #[serde(skip)]
 QuickInWindow(usize, fn(usize) -> bool),
 Measure,
 Accept,
 Undo,
 Cancel,
}

#[derive(Debug, Clone, Copy, Serialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct Preview {
 pub stage: &'static str,
 pub before: [f32; 2],
 pub after: [f32; 2],
 pub eye: [f32; 2],
 pub reading: Option<BlendReading>,
 pub output: [f32; 2],
}

fn angles(c: NeutralPoseCalibration) -> [f32; 2] {
 let o = c.offsets();
 [o.head_yaw_offset_deg, o.head_pitch_offset_deg]
}

#[derive(Default)]
pub struct Guide {
 pub preview: Option<Preview>,
 pub feedback: Option<Box<dyn Feedback>>,
 quick: bool,
 window: Option<(usize, fn(usize) -> bool)>,
 dismiss: Option<Instant>,
 capture: unvet_config::NeutralCapture,
 candidate: NeutralPoseCalibration,
 undo: Option<NeutralPoseCalibration>,
 mapper: unvet_config::ViewMapper,
 smoother: Option<OutputFrameSmoother>,
 start: Option<Instant>,
}

impl Guide {
 pub fn can_undo(&self) -> bool {
  self.undo.is_some()
 }
 pub fn quick_pending(&self) -> bool {
  self.quick && matches!(self.preview.map(|p| p.stage), Some("prepare" | "measuring"))
 }
 fn clear_preview(&mut self) {
  let undo = self.undo.take();
  *self = Self {
   undo,
   ..Default::default()
  };
 }
 pub fn apply_ready(&mut self, current: &mut NeutralPoseCalibration, now: Instant) -> bool {
  if !self.quick || self.preview.map(|p| p.stage) != Some("ready") {
   return false;
  }
  if self.lost_window() {
   self.clear_preview();
   return false;
  }
  self.window = None;
  self.undo = Some(*current);
  *current = self.candidate;
  self.preview = None;
  self.quick = false;
  if let Some(session) = &self.feedback {
   session.transition("applied", now);
  }
  self.dismiss = Some(now + Duration::from_millis(1700));
  true
 }

 pub fn action(&mut self, a: Action, current: &mut NeutralPoseCalibration, now: Instant) -> bool {
  let (a, window) = match a {
   Action::QuickInWindow(id, active) => (Action::Quick, Some((id, active))),
   other => (other, None),
  };
  let stage = self.preview.map(|p| p.stage);
  match a {
   Action::Cancel => self.clear_preview(),
   Action::Quick if matches!(stage, Some("prepare" | "measuring" | "review" | "applied" | "trial")) => return false,
   Action::Trial | Action::Measure | Action::Quick => {
    self.clear_preview();
    self.window = window;
    self.quick = matches!(a, Action::Quick);
    self.candidate = *current;
    let stage = if matches!(a, Action::Trial) {
     "trial"
    } else if !current.is_enabled() {
     "disabled"
    } else {
     // Let the driver look back at the game after clicking.
     self.start = Some(now + PREPARE);
     "prepare"
    };
    self.preview = Some(Preview {
     stage,
     before: angles(*current),
     ..Default::default()
    });
   },
   Action::Accept if stage == Some("review") => {
    self.undo = Some(*current);
    *current = self.candidate;
    self.preview.as_mut().unwrap().stage = "applied";
    return true;
   },
   Action::Undo if stage == Some("applied") || stage.is_none() => {
    if let Some(old) = self.undo.take() {
     *current = old;
     *self = Self::default();
     return true;
    }
   },
   _ => {},
  }
  false
 }

 pub fn restored(&mut self, start: StartFeedback) {
  let now = Instant::now();
  self.feedback = start(now, true);
  if let Some(s) = &self.feedback {
   s.transition("restored", now);
  }
  self.dismiss = Some(now + Duration::from_millis(1700));
 }
 pub fn show_feedback(&mut self, action: Action, start: StartFeedback) {
  match (action, self.preview.map(|p| p.stage)) {
   (Action::Measure | Action::Quick | Action::QuickInWindow(..), Some("prepare")) => {
    self.feedback = self.start.and_then(|at| start(at, false))
   },
   (Action::Accept, Some("applied")) => self.feedback = start(Instant::now(), true),
   _ => {},
  }
 }

 fn lost_window(&self) -> bool {
  self.window.is_some_and(|(id, active)| !active(id))
 }
 pub fn tick(&mut self, now: Instant) {
  if self.quick_pending() && self.lost_window() {
   self.clear_preview();
   return;
  }
  if self.dismiss.is_some_and(|d| now >= d) {
   self.clear_preview();
  }
  if let Some(p) = &mut self.preview {
   if let Some(at) = self.start.filter(|&at| now >= at) {
    self.start = None;
    self.capture.request(at);
    p.stage = "measuring";
    if let Some(session) = &self.feedback {
     session.transition(p.stage, now);
    }
   }
   if self.capture.expire(now) {
    p.stage = "timeout";
    if self.quick {
     self.dismiss = Some(now + Duration::from_secs(3));
    }
    if let Some(session) = &self.feedback {
     session.transition(p.stage, now);
    }
   }
  }
 }

 pub fn frame(&mut self, now: Instant, raw: TrackingFrame, stable: TrackingFrame, source: InputSource, mapping: &MappingConfig, dt: f32) {
  let Some(p) = &mut self.preview else { return };
  if p.stage == "measuring" && self.capture.expire(now) {
   p.stage = "timeout";
   if self.quick {
    self.dismiss = Some(now + Duration::from_secs(3));
   }
   if let Some(session) = &self.feedback {
    session.transition(p.stage, now);
   }
  }
  if p.stage == "measuring"
   && (if self.quick {
    self.capture.update_stable(now, raw, &mut self.candidate)
   } else {
    (raw.active || source == InputSource::UnmfZ) && self.capture.update(now, raw, source, mapping, &mut self.candidate)
   })
  {
   p.after = angles(self.candidate);
   let o = self.candidate.offsets();
   p.eye = [o.eye_yaw_offset_deg, o.eye_pitch_offset_deg];
   if self.quick {
    p.stage = "ready";
    return;
   }
   p.stage = "review";
   if let Some(session) = &self.feedback {
    session.transition(p.stage, now);
   }
  }
  if !matches!(p.stage, "trial" | "review") {
   return;
  }
  let mut m = mapping.clone();
  if p.stage == "trial" {
   let mut b = m.blend();
   b.driving.get_or_insert_with(Default::default).enabled = true;
   m.independent_blend = Some(b);
  }
  let sm = self.smoother.get_or_insert_with(|| OutputFrameSmoother::new(m.smoothing_alpha));
  let (out, reading) = self.mapper.map(stable, &self.candidate, &m, source, dt, sm);
  let out = if m.output_easing_enabled { sm.update(out) } else { out };
  p.output = [out.look_yaw_norm, out.look_pitch_norm];
  p.reading = stable.active.then_some(reading);
 }
}

pub(crate) fn eligible(config: &AppConfig, path: &std::path::Path) -> bool {
 path.is_file()
  && AppConfig::load_or_default(path).is_ok()
  && [&config.mapping, &config.mapping_profiles.ets2, &config.mapping_profiles.ats]
   .iter()
   .all(|m| m.blend().driving.is_none())
}

pub fn guide_action(action: Action, state: &RuntimeState) {
 state.shared.lock().expect("runtime state lock").guide_action = Some(action);
}
#[cfg(test)]
mod tests {
 use super::*;
 use unvet_core::model::RawTrackingFrame;

 fn sample(yaw: f32, pitch: f32) -> TrackingFrame {
  TrackingFrame::from_raw(RawTrackingFrame {
   timestamp_ms: 0,
   head_yaw_deg: yaw,
   head_pitch_deg: pitch,
   head_roll_deg: 0.,
   eye_yaw_deg: Some(1.4),
   eye_pitch_deg: Some(3.1),
   left_eye_yaw_deg: None,
   left_eye_pitch_deg: None,
   right_eye_yaw_deg: None,
   right_eye_pitch_deg: None,
   reported_confidence: Some(1.),
   reported_active: Some(true),
  })
 }
 #[test]
 fn quick_stability_timeout_and_undo() {
  for source in [InputSource::UnmfZ, InputSource::VmcOsc, InputSource::IfacialmocapUdp] {
   let m = MappingConfig::default();
   let mut c = NeutralPoseCalibration::new(true);
   c.calibrate_from_frame(sample(-5., 1.));
   let mut g = Guide::default();
   let t = Instant::now();
   g.action(Action::Quick, &mut c, t);
   assert!(g.quick_pending());
   let begin = t + PREPARE;
   g.tick(begin);
   for i in 0..5 {
    let at = begin + Duration::from_millis(i * 100);
    let f = sample(2., 3.);
    g.frame(at, f, f, source, &m, 0.1);
    assert_eq!(g.apply_ready(&mut c, at), i == 4);
    assert!(!g.apply_ready(&mut c, at));
   }
   assert!(g.preview.is_none() && g.can_undo());
   assert_eq!(angles(c), [2., 3.]);
   g.tick(begin + Duration::from_secs(3));
   assert!(g.can_undo());
   let retry = begin + Duration::from_secs(4);
   g.action(Action::Quick, &mut c, retry);
   g.tick(retry + PREPARE);
   for i in 0..29 {
    let at = retry + PREPARE + Duration::from_millis(i * 100);
    let f = sample(if i % 2 == 0 { 6. } else { -6. }, 0.);
    g.frame(at, f, f, source, &m, 0.1);
    assert!(!g.apply_ready(&mut c, at));
   }
   g.tick(retry + PREPARE + unvet_config::NeutralCapture::TIMEOUT);
   assert_eq!(g.preview.unwrap().stage, "timeout");
   assert_eq!(angles(c), [2., 3.]);
   g.tick(retry + Duration::from_secs(9));
   assert!(g.preview.is_none());
   assert!(g.action(Action::Undo, &mut c, retry + Duration::from_secs(10)));
   assert_eq!(angles(c), [-5., 1.]);
   assert!(!g.can_undo());
  }
 }

 #[test]
 fn measure_preview_apply_undo_and_timeout() {
  let mut m = MappingConfig::default();
  let mut b = m.blend();
  b.driving = Some(unvet_config::Driving {
   enabled: true,
   ..Default::default()
  });
  m.independent_blend = Some(b);
  let mut c = NeutralPoseCalibration::new(true);
  c.calibrate_from_frame(sample(-9.33, -8.08));
  let prev = c;
  let mut g = Guide::default();
  let start = Instant::now();
  let f = sample(-2.61, -3.33);
  for accept in [false, true] {
   g.action(Action::Measure, &mut c, start);
   for i in 0..=120 {
    let at = start + Duration::from_millis(i * 20);
    g.tick(at);
    g.frame(at, f, f, InputSource::UnmfZ, &m, 0.02);
    if i < 100 {
     assert_eq!(g.preview.unwrap().stage, "prepare");
    }
   }
   let p = g.preview.unwrap();
   assert_eq!(p.stage, "review");
   assert_eq!(p.before, [-9.33, -8.08]);
   assert_eq!(p.after, [-2.61, -3.33]);
   assert_eq!(p.output, [0., 0.]);
   assert_eq!(prev, c);
   if accept {
    assert!(g.action(Action::Accept, &mut c, start));
    assert_eq!(angles(c), p.after);
    assert!(g.action(Action::Undo, &mut c, start));
   } else {
    g.action(Action::Cancel, &mut c, start);
   }
   assert_eq!(prev, c);
   assert!(g.preview.is_none());
  }
  g.action(Action::Measure, &mut c, start);
  g.tick(start + Duration::from_secs(5));
  assert_eq!(g.preview.unwrap().stage, "timeout");
  assert!(!g.action(Action::Accept, &mut c, start));
  assert_eq!(prev, c);
  c.set_enabled(false);
  g.action(Action::Measure, &mut c, start);
  assert_eq!(g.preview.unwrap().stage, "disabled");
 }

 #[test]
 fn trial_uses_separate_mapper_and_never_replaces_the_original_mix() {
  let m = MappingConfig::default();
  let mut c = NeutralPoseCalibration::new(true);
  let mut g = Guide::default();
  let now = Instant::now();
  g.action(Action::Trial, &mut c, now);
  let f = sample(35., 0.);
  for _ in 0..60 {
   g.frame(now, f, f, InputSource::UnmfZ, &m, 0.016);
  }
  assert!(g.preview.unwrap().output[0].abs() > 0.1);
  assert!(m.blend().driving.is_none());
  assert!(!g.action(Action::Accept, &mut c, now));
  assert!(!c.is_calibrated());
  g.action(Action::Cancel, &mut c, now);
  assert!(g.preview.is_none());
 }

 #[test]
 fn upgrade_offer_checks_all_profiles_without_saving() {
  let path = std::env::current_exe()
   .unwrap()
   .with_extension(format!("{}.guide.toml", std::process::id()));
  assert!(!path.exists());
  let mut cfg = AppConfig::default();
  assert!(!eligible(&cfg, &path));
  std::fs::write(&path, "broken=[").unwrap();
  assert!(!eligible(&cfg, &path));
  for independent in [false, true] {
   if independent {
    cfg.mapping.independent_blend = Some(cfg.mapping.blend());
   }
   cfg.save_to_path(&path).unwrap();
   let bytes = std::fs::read(&path).unwrap();
   let state = RuntimeState::new(&cfg, path.clone(), false);
   assert!(state.shared.lock().unwrap().snapshot.offer_driving);
   assert_eq!(bytes, std::fs::read(&path).unwrap());
  }
  let mut b = cfg.mapping.blend();
  b.driving = Some(Default::default());
  cfg.mapping_profiles.ats.independent_blend = Some(b);
  cfg.save_to_path(&path).unwrap();
  assert!(!eligible(&cfg, &path));
  let state = RuntimeState::new(&cfg, path.clone(), false);
  let old = consume_desired(&state.shared).blend;
  #[cfg(windows)]
  {
   let permissions = std::fs::metadata(&path).unwrap().permissions();
   let mut locked = permissions.clone();
   locked.set_readonly(true);
   std::fs::set_permissions(&path, locked).unwrap();
   let result = apply_blend(b, &state);
   std::fs::set_permissions(&path, permissions).unwrap();
   assert!(result.is_err());
   assert_eq!(old, consume_desired(&state.shared).blend);
  }
  std::fs::write(&path, "broken=[").unwrap();
  assert!(apply_blend(b, &state).is_err());
  assert_eq!(old, consume_desired(&state.shared).blend);
  std::fs::remove_file(path).unwrap();
 }
}
