use super::*;
use crate::desktop::{Raster, Screen};
use unvet_config::ViewMapper;
use unvet_core::{calibration::NeutralPoseCalibration, filter::OutputFrameSmoother, model::TrackingFrame};

fn desk() -> Desk {
 let mut cfg = AppConfig::default();
 cfg.runtime.persist_session_settings = false;
 cfg.output.enabled = false;
 cfg.input.source = InputSource::UnmfZ;
 let path = std::env::temp_dir().join(format!("unvet-compare-{}.toml", std::process::id()));
 assert!(!path.exists());
 Desk::new(RuntimeState::new(&cfg, path, false).with_live_tuning())
}
fn click(d: &mut Desk, x: f32, y: f32) {
 let mut screen = Screen::default();
 screen.layout(d, area(0., 0., 1000., 640.));
 screen.pointer(Some((x, y)));
 screen.press();
 d.activate(screen.release().expect("enabled control"));
 assert!(d.error.is_none());
}
#[test]
fn controls() {
 let mut d = desk();
 let original = d.panel.blend;
 click(&mut d, 905., 104.);
 assert!(d.panel.blend.driving.unwrap().enabled);
 click(&mut d, 890., 324.);
 assert_eq!(d.panel.blend.driving.unwrap().sensitivity, 1.01);
 click(&mut d, 935., 324.);
 assert_eq!(d.panel.blend.driving.unwrap().sensitivity, 1.11);
 for i in 0..7 {
  d.activate(Key::Page(if matches!(i, 0 | 2 | 4) { Page::Basic } else { Page::Detail }));
  for step in [-1, 1] {
   for _ in 0..201 {
    d.activate(Key::Step(i, step));
    assert!(d.panel.blend.valid());
   }
   assert!(d.change(Key::Step(i, step)).is_none());
  }
  d.activate(Key::Reset);
 }
 d.activate(Key::Page(Page::Basic));
 d.activate(Key::Assist);
 assert!(d.change(Key::Step(1, 1)).is_none());
 d.activate(Key::Step(0, -12));
 assert_eq!(d.panel.blend.driving.unwrap().early_deg, 12.);
 d.activate(Key::Reset);
 d.activate(Key::Step(4, -72));
 assert!(d.change(Key::Step(5, 1)).is_none());
 d.activate(Key::Restore);
 assert_eq!(d.panel.blend, original);
 let mut sn = app::get_runtime_snapshot(&d.state);
 sn.active = true;
 sn.input_connected = true;
 sn.blend_reading = Some(unvet_config::BlendReading {
  input_valid: true,
  missing_eyes: true,
  ..Default::default()
 });
 d.observe(sn.clone(), Instant::now());
 assert!(d.panel.eye.is_none() && d.panel.head.is_some());
 sn.paused = true;
 d.observe(sn, Instant::now());
 assert!(!d.panel.live && d.panel.head.is_none());
}

// Timed, synthetic, calibrated angles. Step the product mapper at 60 Hz,
// then send the same serialized observations to the two views at 12 Hz.
#[test]
fn replay() {
 let out = std::env::var_os("UNVET_COMPARE").map(PathBuf::from);
 let mut desk = desk();
 #[cfg(windows)]
 let release = std::env::var_os("UNVET_RELEASE_SHOTS").map(PathBuf::from);
 #[cfg(windows)]
 if release.is_some() {
  // Match the installed controls without registering shortcuts or writing a profile.
  desk.keys.enabled = true;
  desk.keys.current = bindings::Map::suggested();
  desk.keys.saved = desk.keys.current.clone();
  desk.file = Some(profile::File {
   path: PathBuf::from("config/unvet.toml"),
   raw: "config_version=2\n".into(),
   fresh: false,
  });
  desk.style.language = "ja-JP";
  desk.style.theme = Preference::Explicit(Theme::AnnularEclipse);
  desk.saved = desk.style;
 }
 click(&mut desk, 900., 103.);
 let mut s = app::get_runtime_snapshot(&desk.state);
 s.input_connected = true;
 let mut m = AppConfig::default().effective_mapping();
 m.independent_blend = Some(s.blend);
 let mut vm = ViewMapper::default();
 let mut sm = OutputFrameSmoother::new(m.smoothing_alpha);
 let mut raster = out.as_ref().map(|_| Raster::new(1000, 640, 1.).unwrap());
 let mut frames = Vec::new();
 let start = Instant::now();
 let points: [(usize, f32, f32, f32); 19] = [
  (0, 0., 0., 0.),
  (40, 0., 0., 0.),
  (57, 0., -22., -6.),
  (101, 0., -22., -6.),
  (118, 0., 0., 0.),
  (151, 0., 0., 0.),
  (163, 0., 23., 0.),
  (198, 34., 5., 0.),
  (230, 34., 0., 0.),
  (264, 22., -24., 0.),
  (334, 22., -24., 0.),
  (378, 0., 0., 0.),
  (450, 0., 0., 0.),
  (505, -35., 0., 0.),
  (539, -35., 0., 0.),
  (565, -23., 26., 0.),
  (612, -23., 26., 0.),
  (660, 0., 0., 0.),
  (720, 0., 0., 0.),
 ];
 for i in 0..720 {
  let pair = points.windows(2).find(|p| i < p[1].0).unwrap();
  let (a, b) = (pair[0], pair[1]);
  let t = (i - a.0) as f32 / (b.0 - a.0) as f32;
  let t = t * t * (3. - 2. * t);
  let lerp = |x: f32, y: f32| x + t * (y - x);
  let raw = TrackingFrame {
   head_yaw_deg: lerp(a.1, b.1),
   eye_yaw_deg: lerp(a.2, b.2),
   eye_pitch_deg: lerp(a.3, b.3),
   eye_pitch_up_positive: true,
   active: true,
   confidence: 1.,
   ..Default::default()
  };
  let (f, r) = vm.map(raw, &NeutralPoseCalibration::default(), &m, s.input_source, 1. / 60., &mut sm);
  let f = sm.update(f);
  s.blend_reading = Some(r);
  s.active = f.active;
  s.confidence = f.confidence;
  s.look_yaw_norm = f.look_yaw_norm;
  s.look_pitch_norm = f.look_pitch_norm;
  if i < 151 {
   assert_eq!(s.look_yaw_norm, 0.);
  }
  if i % 5 != 0 {
   continue;
  }
  let turning = desk.panel.turning();
  let changed = desk.observe(s.clone(), start + Duration::from_secs_f32(i as f32 / 60.));
  if changed && turning != desk.panel.turning() {
   assert!(!desk.monitor_only);
  }
  if changed && i == 80 {
   assert!(desk.monitor_only);
  }
  if [80, 175, 215, 280, 380, 590, 675].contains(&i) {
   println!(
    "frame {}: {:?} head {:.1} eye {:.1} yaw {:.1}% return {}",
    i / 5,
    r.phase,
    r.head[0],
    r.eye[0],
    f.look_yaw_norm * 100.,
    desk.returned_until.is_some()
   );
  }
  if i == 280 {
   assert!(desk.panel.turning() && r.phase == DrivingPhase::Holding);
   assert!(desk.change(Key::Step(0, 1)).is_none());
   // Exercise adjustments on a separate, controlled turn below.
  }
  if i == 380 {
   assert!(desk.returned_until.is_some());
  }
  if i == 710 {
   assert!(desk.returned_until.is_none());
   assert!(f.look_yaw_norm.abs() < 0.001);
  }
  #[cfg(windows)]
  if let Some(dir) = &release {
   if i == 280 || i == 710 {
    let mut screen = Screen::default();
    screen.layout(&desk, area(0., 0., 1000., 640.));
    for (j, point) in [(0, (80., 599.)), (1, (457., 118.)), (2, (467., 599.))] {
     screen.pointer(Some(point));
     screen.press();
     assert_eq!(screen.release(), Some(Key::Edit(bindings::Edit::Cap(j))));
    }
    picture(&desk, &mut Raster::new(1000, 640, 1.).unwrap(), dir, i / 5);
   }
  }
  if let (Some(dir), Some(r)) = (&out, &mut raster) {
   picture(&desk, r, dir, i / 5);
   frames.push(serde_json::to_value(&s).unwrap());
  }
 }
 if let Some(dir) = out {
  std::fs::write(dir.join("trace.json"), serde_json::to_vec(&frames).unwrap()).unwrap();
 }
}
#[test]
fn held_turn_survives_repeated_adjustments() {
 let mut d = desk();
 d.activate(Key::Mode(true));
 let mut m = AppConfig::default().effective_mapping();
 m.independent_blend = Some(d.panel.blend);
 let mut vm = ViewMapper::default();
 let mut sm = OutputFrameSmoother::new(m.smoothing_alpha);
 for i in 0..145 {
  let h = if i < 20 {
   35.
  } else if i < 72 {
   23.
  } else {
   0.
  };
  let raw = TrackingFrame {
   head_yaw_deg: h,
   eye_yaw_deg: if i < 90 { -24. } else { 0. },
   active: true,
   confidence: 1.,
   ..Default::default()
  };
  let (f, r) = vm.map(raw, &NeutralPoseCalibration::default(), &m, InputSource::UnmfZ, 1. / 60., &mut sm);
  let f = sm.update(f);
  if (23..70).contains(&i) {
   assert_eq!(r.phase, DrivingPhase::Holding);
   assert!(f.look_yaw_norm > 0.01);
   d.panel.phase = Some(r.phase);
   if i % 5 == 0 {
    let old = m.blend();
    d.activate(Key::Step(2 + (i / 5) % 3, 1));
    assert!(vm.retune(old, d.panel.blend));
    m.independent_blend = Some(d.panel.blend);
   }
  }
  if i == 89 {
   assert_eq!(r.phase, DrivingPhase::Primed);
   assert!(f.look_yaw_norm.abs() < 0.001);
  }
  if i == 144 {
   assert_eq!(r.phase, DrivingPhase::Center);
   assert!(f.look_yaw_norm.abs() < 0.001);
  }
 }
}

pub(super) fn picture(desk: &Desk, r: &mut Raster, dir: &std::path::Path, i: usize) {
 picture_focus(desk, r, dir, i, &mut Screen::default());
}
pub(super) fn picture_focus(desk: &Desk, r: &mut Raster, dir: &std::path::Path, i: usize, screen: &mut Screen<Key>) {
 r.begin();
 screen.draw_on(desk, area(0., 0., 1000., 640.), r);
 assert_eq!((r.missing, r.overflows), (0, 0));
 let path = dir.join(format!("n{:03}.png", i));
 let mut e = png::Encoder::new(std::io::BufWriter::new(std::fs::File::create(path).unwrap()), 1000, 640);
 e.set_color(png::ColorType::Rgba);
 e.set_compression(png::Compression::Fast);
 e.write_header().unwrap().write_image_data(r.rgba()).unwrap();
}

#[cfg(windows)]
#[test]
fn paired_actions() {
 use bindings::{Edit, Map};
 let mut d = desk();
 d.keys.enabled = true;
 d.keys.current = Map::suggested();
 d.keys.current.labels[0] = "Shift+F8".into();
 d.keys.saved = d.keys.current.clone();
 d.style.language = "ja-JP";
 d.style.theme = Preference::Explicit(Theme::AnnularEclipse);
 let mut s = Screen::default();
 let bounds = area(0., 0., 1000., 640.);
 s.layout(&d, bounds);
 for (i, x, y, z, act) in [
  (0, 80., 570., 599., Some(Key::Quick)),
  (1, 457., 85., 118., Some(Key::Send)),
  (2, 467., 570., 599., None),
 ] {
  let edit = Key::Edit(Edit::Cap(i));
  for (from, to, expected) in [(y, y, act), (y, z, None), (z, y, None), (z, z, Some(edit))] {
   s.pointer(Some((x, from)));
   s.press();
   s.pointer(Some((x, to)));
   assert_eq!(s.release(), expected);
  }
  if let Some(k) = act {
   host::focus_key(&mut s, k);
   assert_eq!(s.focus(), Some(k));
   s.tab(false);
   assert_eq!(s.focus(), Some(edit));
  }
  d.activate(edit);
  assert!(d.keys.draft.is_some());
  s.layout(&d, bounds);
  let record = Key::Edit(Edit::Record(i));
  host::focus_key(&mut s, record);
  assert_eq!(s.focus(), Some(record));
  assert!(d.escape());
  s.layout(&d, bounds);
  host::focus_key(&mut s, edit);
  assert_eq!(s.focus(), Some(edit));
 }
 let mut r = Raster::new(1000, 640, 1.).unwrap();
 for (n, theme) in [Theme::AnnularEclipse, Theme::MidnightSun, Theme::LunarEclipse]
  .into_iter()
  .enumerate()
 {
  d.style.theme = Preference::Explicit(theme);
  if let Some(dir) = std::env::var_os("UNVET_HUD_SHOTS") {
   let dir = PathBuf::from(dir);
   picture(&d, &mut r, &dir, 80 + n);
   host::focus_key(&mut s, Key::Edit(Edit::Cap(0)));
   picture_focus(&d, &mut r, &dir, 90 + n, &mut s);
  }
  s.pointer(None);
  d.keys.current.labels[2] = "Ctrl+Shift+Alt+F12".into();
  d.keys.warnings[2] = true;
  r.begin();
  s.draw(&d, bounds, |p| r.paint(p));
  assert_eq!((r.missing, r.overflows), (0, 0));
  d.keys.current = d.keys.saved.clone();
  d.keys.warnings = [false; 3];
 }
}

#[test]
fn instrument_updates_match_full_render() {
 let mut d = desk();
 click(&mut d, 900., 103.);
 let mut snap = app::get_runtime_snapshot(&d.state);
 snap.active = true;
 snap.input_connected = true;

 let mut frames = Vec::new();
 for i in 0..10 {
  snap.look_yaw_norm = (i as f32 - 4.) / 5.;
  snap.look_pitch_norm = (i as f32 - 6.) / 7.;
  frames.push(snap.clone());
 }
 for z in [1., 1.25, 1.5, 1.75, 2.] {
  let mut full = Raster::new((1000. * z) as u32, (640. * z) as u32, z).unwrap();
  let mut partial = Raster::new((1000. * z) as u32, (640. * z) as u32, z).unwrap();
  let b = area(0., 0., 1000., 640.);
  let mut screen = Screen::default();
  let mut ft = Duration::ZERO;
  let mut pt = Duration::ZERO;
  for (i, f) in frames.iter().enumerate() {
   d.observe(f.clone(), Instant::now());
   d.panel.live = true;
   // Reuse the sky on horizontal turns, then force it to change with pitch.
   d.panel.pitch = [0, 0, -40, -40, 35, 35, 100, 100, -100, 0][i];
   d.panel.head = Some([i as f32 * 4., -3.]);
   d.panel.eye = if i == 4 { None } else { Some([7., i as f32]) };
   d.returned_until = (i == 3).then(Instant::now);
   let start = Instant::now();
   full.plates = Default::default();
   full.begin();
   screen.draw_on(&d, b, &mut full);
   if i == 0 {
    partial.begin();
    screen.draw_on(&d, b, &mut partial);
    assert!(screen.focus_id(Key::Range(2)));
    partial.begin();
    screen.draw_on(&d, b, &mut partial);
    continue;
   }
   ft += start.elapsed();
   let start = Instant::now();
   d.monitor(0., 0., &mut partial);
   pt += start.elapsed();
   assert_eq!(screen.focus(), Some(Key::Range(2)));
   if let Some(k) = full.rgba().iter().zip(partial.rgba()).position(|(a, b)| a != b) {
    let w = (1000. * z) as usize;
    panic!("frame {i} at {z} differs at {},{}", k / 4 % w, k / 4 / w)
   }
  }
  println!("scale {z} nine frames full={ft:?} monitor={pt:?}");
 }
}

#[test]
fn dial_opens_numeric_entry_and_escape_preserves_value() {
 let mut d = desk();
 click(&mut d, 900., 103.);
 let original = d.panel.blend;
 for (i, y) in [(0, 245.), (2, 345.), (4, 445.)] {
  click(&mut d, 619., y);
  assert_eq!(d.setup.edit.as_ref().unwrap().opener, Key::Setup(setup::Action::Edit(setup::FieldId::Tune(i))));
  assert!(d.escape());
  assert_eq!(d.panel.blend, original);
 }
}

#[test]
fn range_edit_returns_to_origin() {
 let mut d = desk();
 click(&mut d, 900., 103.);
 let original = d.panel.blend;
 let mut r = Raster::new(1000, 640, 1.).unwrap();
 let mut screen = Screen::default();
 for i in [0, 2, 4] {
  screen.layout(&d, area(0., 0., 1000., 640.));
  let id = Key::Range(i);
  assert!(screen.focus_id(id));
  d.activate(id);
  assert_eq!(d.setup.edit.as_ref().unwrap().opener, id);
  if let Some(dir) = std::env::var_os("UNVET_P30_SHOTS") {
   picture(&d, &mut r, &PathBuf::from(dir), 500 + i);
  }
  d.setup.edit.as_mut().unwrap().field.insert("1.5").unwrap();
  d.activate(Key::Setup(setup::Action::Apply));
  assert!(d.setup.edit.as_ref().unwrap().error);
  assert!(d.escape());
  assert_eq!(d.panel.blend, original);
 }
}

#[test]
fn showcase_editorial_celestial_glass() {
 let Some(dir) = std::env::var_os("UNVET_SHOWCASE_DIR").map(PathBuf::from) else {
  return;
 };
 std::fs::create_dir_all(&dir).unwrap();
 let mut d = desk();
 d.file = Some(profile::File {
  path: PathBuf::from("config/unvet.toml"),
  raw: "config_version=2\n".into(),
  fresh: false,
 });
 d.next_native = Some(true);
 #[cfg(windows)]
 {
  d.keys.enabled = true;
  d.keys.current = bindings::Map::suggested();
  d.keys.saved = d.keys.current.clone();
 }
 d.activate(Key::Mode(true));
 d.original = d.panel.blend;
 let mut snap = app::get_runtime_snapshot(&d.state);
 snap.input_connected = true;
 snap.active = true;
 snap.output_enabled = true;
 snap.active_center = Some([-1.2, 0.8]);
 let start = Instant::now();
 for i in 0..42 {
  let u = i as f32 / 41.;
  let yaw = (u * std::f32::consts::PI * 1.45 - 0.5).sin() * 0.78;
  let pitch = (u * std::f32::consts::PI * 2.1).cos() * 0.42 + 0.08 * (u - 0.5);
  snap.look_yaw_norm = yaw;
  snap.look_pitch_norm = pitch;
  snap.blend_reading = Some(unvet_config::BlendReading {
   input_valid: true,
   head: [yaw * 32., pitch * 18.],
   eye: [yaw * 22. + 6. * (u * 5.).sin(), pitch * 15. - 3. * (u * 4.).cos()],
   phase: if yaw.abs() > 0.52 {
    DrivingPhase::Holding
   } else if yaw.abs() > 0.25 {
    DrivingPhase::Turning
   } else {
    DrivingPhase::Primed
   },
   ..Default::default()
  });
  d.observe(snap.clone(), start + Duration::from_millis(i * 60));
 }
 let mut r = Raster::new(1000, 640, 1.).unwrap();
 let save = |name: &str, d: &Desk, r: &mut Raster| {
  r.begin();
  Screen::default().draw_on(d, area(0., 0., 1000., 640.), r);
  assert_eq!((r.missing, r.overflows), (0, 0), "{name}");
  let path = dir.join(name);
  let mut e = png::Encoder::new(std::io::BufWriter::new(std::fs::File::create(path).unwrap()), 1000, 640);
  e.set_color(png::ColorType::Rgba);
  e.set_compression(png::Compression::Fast);
  e.write_header().unwrap().write_image_data(r.rgba()).unwrap();
 };
 d.style.language = "ja-JP";
 d.page = Page::Basic;
 d.confirm_exit = false;
 for (name, theme, tier) in [
  ("unvet-lunar-rich.png", Theme::LunarEclipse, Richness::UnRich),
  ("unvet-annular-rich.png", Theme::AnnularEclipse, Richness::UnRich),
  ("unvet-midnight-rich.png", Theme::MidnightSun, Richness::UnRich),
  ("unvet-lunar-middle.png", Theme::LunarEclipse, Richness::UnMiddle),
  ("unvet-lunar-simple.png", Theme::LunarEclipse, Richness::UnSimple),
 ] {
  d.style.theme = Preference::Explicit(theme);
  d.style.richness = tier;
  d.saved = d.style;
  save(name, &d, &mut r);
 }
 d.style.theme = Preference::Explicit(Theme::LunarEclipse);
 d.style.richness = Richness::UnRich;
 d.page = Page::Settings;
 save("unvet-settings-lunar-rich.png", &d, &mut r);

 d.style.theme = Preference::Explicit(Theme::MidnightSun);
 d.page = Page::Settings;
 save("unvet-settings-midnight-rich.png", &d, &mut r);

 d.style.theme = Preference::Explicit(Theme::LunarEclipse);
 d.page = Page::Connection;
 save("unvet-connection-lunar-rich.png", &d, &mut r);

 d.page = Page::Settings;
 d.setup.page = Some(setup::Tab::Input);
 save("unvet-setup-input-lunar-rich.png", &d, &mut r);
 let mut legacy = AppConfig::default();
 legacy.input.unmf_z_connect = Some("192.0.2.20:47447".into());
 let original = std::mem::replace(&mut d.setup, setup::Workspace::new(legacy));
 d.setup.page = Some(setup::Tab::Input);
 save("unvet-legacy-address.png", &d, &mut r);
 d.setup = original;
 d.setup.page = Some(setup::Tab::Status);
 save("unvet-setup-status-lunar-rich.png", &d, &mut r);
 d.setup.page = Some(setup::Tab::About);
 save("unvet-setup-about-lunar-rich.png", &d, &mut r);
 d.setup.page = None;

 #[cfg(windows)]
 {
  d.keys.draft = Some(d.keys.current.clone());
  d.keys.check();
  save("unvet-hotkeys-lunar-rich.png", &d, &mut r);
  d.keys.draft = None;
 }

 d.page = Page::Basic;
 d.style.theme = Preference::Explicit(Theme::AnnularEclipse);
 d.style.richness = Richness::UnRich;
 d.confirm_exit = true;
 save("unvet-dialog-annular-rich.png", &d, &mut r);

 d.confirm_exit = false;
 let trail_backup = d.trail.clone();
 d.activate(Key::Mode(false));
 d.trail = trail_backup;
 d.panel.blend.driving = None;
 d.panel.live = true;
 d.panel.head = Some([-18.4, 7.2]);
 d.panel.eye = Some([-16.2, 5.8]);
 d.panel.yaw = -58;
 d.panel.pitch = 38;
 d.panel.phase = None;
 d.style.language = "en-US";
 d.style.theme = Preference::Explicit(Theme::LunarEclipse);
 d.style.richness = Richness::UnRich;
 d.saved = d.style;
 d.original = d.panel.blend;
 save("unvet-standard-en-rich.png", &d, &mut r);
}

#[test]
fn export_release_media() {
 let Some(dir) = std::env::var_os("UNVET_RELEASE_MEDIA_DIR").map(PathBuf::from) else {
  return;
 };
 std::fs::create_dir_all(&dir).unwrap();
 let make = |source: InputSource| {
  let mut cfg = AppConfig::default();
  cfg.runtime.persist_session_settings = false;
  cfg.output.enabled = false;
  cfg.input.source = source;
  let path = std::env::temp_dir().join(format!("unvet-relmedia-{}.toml", std::process::id()));
  let mut d = Desk::new(RuntimeState::new(&cfg, path, false).with_live_tuning());
  d.file = Some(profile::File {
   path: PathBuf::from("config/unvet.toml"),
   raw: "config_version=2\n".into(),
   fresh: false,
  });
  d.next_native = Some(true);
  d.next_source = source;
  d.original_source = source;
  d.style.theme = Preference::Explicit(Theme::LunarEclipse);
  d.style.richness = Richness::UnRich;
  d.saved = d.style;
  #[cfg(windows)]
  {
   d.keys.enabled = true;
   d.keys.current = bindings::Map::suggested();
   d.keys.saved = d.keys.current.clone();
  }
  d
 };
 let mut r = Raster::new(1000, 640, 1.).unwrap();
 let save = |name: &str, d: &Desk, r: &mut Raster| {
  r.begin();
  Screen::default().draw_on(d, area(0., 0., 1000., 640.), r);
  assert_eq!((r.missing, r.overflows), (0, 0), "{name}");
  let path = dir.join(name);
  let mut e = png::Encoder::new(std::io::BufWriter::new(std::fs::File::create(path).unwrap()), 1000, 640);
  e.set_color(png::ColorType::Rgba);
  e.set_compression(png::Compression::Fast);
  e.write_header().unwrap().write_image_data(r.rgba()).unwrap();
 };

 // 1. cockpit.png (JA, VMC/OSC waiting, Driving Mode Basic, unsaved)
 let mut d = make(InputSource::VmcOsc);
 d.style.language = "ja-JP";
 d.activate(Key::Mode(true));
 d.page = Page::Basic;
 save("cockpit.png", &d, &mut r);

 // 2. cockpit-en.png (EN, VMC/OSC waiting, Driving Mode Basic, unsaved)
 d.style.language = "en-US";
 save("cockpit-en.png", &d, &mut r);

 // 3. pitch.png (JA, Vertical tab with up=6 deg, down=14 deg)
 d.style.language = "ja-JP";
 d.page = Page::Vertical;
 if let Some(dr) = d.panel.blend.driving.as_mut() {
  dr.vertical_deg = 6.;
  dr.down_deg = Some(14.);
 }
 save("pitch.png", &d, &mut r);

 // 4. connection.png (JA, Settings -> Connection)
 d.page = Page::Connection;
 save("connection.png", &d, &mut r);

 // 5. update.png (JA, Setup -> About with UNPM Update::Available)
 d.page = Page::Settings;
 d.setup.page = Some(setup::Tab::About);
 d.setup.update = Some(setup::Update::Available);
 save("update.png", &d, &mut r);

 // 6. hold.png (JA, UNLink replay, head +22°, eye -24°, view +56% Holding)
 let mut h = make(InputSource::UnmfZ);
 h.style.language = "ja-JP";
 h.activate(Key::Mode(true));
 h.page = Page::Basic;
 let mut snap = app::get_runtime_snapshot(&h.state);
 snap.active_center = Some([0., 0.]);
 snap.input_source = InputSource::UnmfZ;
 snap.input_connected = true;
 snap.active = true;
 snap.output_enabled = false;
 let start = Instant::now();
 for i in 0..36 {
  let u = i as f32 / 35.;
  // Smooth ease-out rightward turn ending at head=+22°, eye=-24°, view=+56%.
  let ease = 1. - (1. - u).powi(2);
  let yaw = 0.56 * ease;
  let head_y = 22.0 * ease;
  let eye_y = if u < 0.45 {
   12.0 * (u / 0.45)
  } else {
   12.0 - 36.0 * ((u - 0.45) / 0.55)
  };
  snap.look_yaw_norm = yaw;
  snap.look_pitch_norm = 0.;
  snap.blend_reading = Some(unvet_config::BlendReading {
   input_valid: true,
   head: [head_y, 0.],
   eye: [eye_y, 0.],
   phase: if u > 0.6 {
    DrivingPhase::Holding
   } else if u > 0.25 {
    DrivingPhase::Turning
   } else {
    DrivingPhase::Primed
   },
   ..Default::default()
  });
  h.observe(snap.clone(), start + Duration::from_millis(i * 55));
 }
 h.panel.send = false;
 h.panel.head = Some([22.0, 0.0]);
 h.panel.eye = Some([-24.0, 0.0]);
 h.panel.yaw = 56;
 h.panel.pitch = 0;
 h.panel.phase = Some(DrivingPhase::Holding);
 h.original = h.panel.blend.clone();
 h.saved = h.style;
 assert!(h.panel.centered && !h.dirty());
 save("hold.png", &h, &mut r);
 h.style.language = "en-US";
 h.saved = h.style;
 save("hold-en.png", &h, &mut r);
}
