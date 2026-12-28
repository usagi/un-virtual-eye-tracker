use super::*;
use std::fs;
use crate::desktop::{Raster, Screen};
use winit::keyboard::NamedKey::*;
struct Fixture(PathBuf);
impl Fixture {
 fn new(name: &str, raw: &str) -> Self {
  use std::sync::atomic::{AtomicUsize, Ordering};
  static NEXT: AtomicUsize = AtomicUsize::new(0);
  let id = NEXT.fetch_add(1, Ordering::Relaxed);
  let p = std::env::temp_dir().join(format!("unvet-p24-{name}-{}-{id}.toml", std::process::id()));
  fs::File::create_new(&p).unwrap();
  fs::write(&p, raw).unwrap();
  Self(p)
 }
 fn open(&self) -> Desk {
  let raw = fs::read_to_string(&self.0).unwrap();
  let mut c = AppConfig::from_toml(&raw).unwrap();
  let setup = setup::Workspace::new(c.clone());
  c.runtime.persist_session_settings = false;
  c.output.enabled = false;
  let mut d = Desk::new(RuntimeState::new(&c, self.0.clone(), false).with_live_tuning());
  d.setup = setup;
  d.file = Some(profile::File {
   path: self.0.clone(),
   raw,
   fresh: false,
  });
  d.style = Style::read(&c);
  d.saved = d.style;
  d
 }
}
impl Drop for Fixture {
 fn drop(&mut self) {
  fs::remove_file(&self.0).unwrap()
 }
}
#[test]
fn profile_roundtrip() {
 for active in ["global", "ets2", "ats"] {
  let raw = format!(
   "config_version=2\n# preserve\n[output]\nenabled=true\n[mapping_profiles]\nactive='{active}'\n[runtime]\ntheme_mode='future'\nlocale='xx'\ncustom=12\n"
  );
  let f = Fixture::new(active, &raw);
  let mut d = f.open();
  d.activate(Key::Mode(true));
  d.activate(Key::Restore);
  assert!(!d.dirty());
  assert_eq!(fs::read_to_string(&f.0).unwrap(), raw);
  d.activate(Key::Mode(true));
  d.activate(Key::Step(2, 8));
  d.activate(Key::Save);
  assert!(!d.dirty(), "{:?}", d.error);
  let text = fs::read_to_string(&f.0).unwrap();
  for k in ["# preserve", "enabled=true", "theme_mode='future'", "locale='xx'", "custom=12"] {
   assert!(text.contains(k), "{text}")
  }
  let cfg = AppConfig::from_toml(&text).unwrap();
  let maps = [cfg.mapping, cfg.mapping_profiles.ets2, cfg.mapping_profiles.ats];
  assert_eq!(maps.iter().filter(|m| m.independent_blend.is_some()).count(), 1);
  assert_eq!(
   maps[match active {
    "global" => 0,
    "ets2" => 1,
    _ => 2,
   }]
   .blend(),
   d.panel.blend
  );
  let mut re = f.open();
  assert_eq!(re.panel.blend, d.panel.blend);
  re.activate(Key::Theme(Preference::Explicit(Theme::AnnularEclipse)));
  re.activate(Key::Language("ja-JP"));
  re.activate(Key::Language("en-US"));
  re.activate(Key::Step(2, -1));
  re.activate(Key::Save);
  assert!(!re.dirty());
  let mut last = f.open();
  assert!(last.style == re.style && last.english());
  last.activate(Key::Reset);
  last.activate(Key::Restore);
  assert_eq!(last.panel.blend, re.panel.blend);
  fs::write(&f.0, "# outside change").unwrap();
  last.activate(Key::Reset);
  last.activate(Key::Save);
  assert!(last.error.is_some() && last.dirty());
  assert_eq!(fs::read_to_string(&f.0).unwrap(), "# outside change");
 }
}
#[test]
fn drag_over_the_same_value_does_not_repeat_steps() {
 let f = Fixture::new("drag-steps", "config_version=2");
 let mut d = f.open();
 d.activate(Key::Mode(true));
 let mut changes = 0;
 for x in 666..=956 {
  if let Some(k) = d.slider(2, x as f32) {
   changes += 1;
   d.activate(k);
  }
  assert!(d.slider(2, x as f32).is_none());
 }
 assert_eq!(changes, 151);
 assert_eq!(d.range(2).unwrap().2, 200.);
}

#[test]
fn slider_keyboard() {
 let f = Fixture::new("slider", "config_version=2");
 let mut d = f.open();
 d.activate(Key::Mode(true));
 let mut screen = Screen::default();
 let bounds = area(0., 0., 1000., 640.);
 for (i, t) in [
  (0, 210.),
  (1, 265.),
  (2, 310.),
  (3, 210.),
  (6, 284.),
  (4, 410.),
  (5, 378.),
  (7, 210.),
  (8, 284.),
  (9, 358.),
  (10, 432.),
  (11, 358.),
  (12, 432.),
 ] {
  d.activate(Key::Page(match i {
   0 | 2 | 4 => Page::Basic,
   1 | 5 => Page::Detail,
   7..=10 => Page::Horizontal,
   _ => Page::Vertical,
  }));
  screen.layout(&d, bounds);
  screen.pointer(Some((700., t + 36.)));
  screen.press();
  assert!(screen.focus() == Some(Key::Range(i)));
  for x in [580., 690., 825., 970.] {
   if let Some(k) = d.slider(i, x) {
    d.activate(k);
   }
   assert!(d.panel.blend.valid());
  }
  screen.release();
  for key in [Home, ArrowRight, PageUp, End, ArrowDown, PageDown] {
   if let Some(k) = d.shortcut(screen.focus(), key, false) {
    d.activate(k);
   }
   assert!(d.panel.blend.valid());
  }
  d.activate(Key::Reset);
 }
 d.activate(Key::Page(Page::Basic));
 screen.layout(&d, bounds);
 for _ in 0..40 {
  screen.tab(false);
  if screen.focus() == Some(Key::Range(2)) {
   break;
  }
 }
 for (key, shift, v) in [
  (ArrowRight, false, 101),
  (ArrowUp, true, 111),
  (PageDown, false, 101),
  (End, false, 200),
  (Home, false, 50),
 ] {
  d.activate(d.shortcut(screen.focus(), key, shift).unwrap());
  assert_eq!((d.panel.blend.driving.unwrap().sensitivity * 100.).round() as i32, v);
 }
 d.activate(Key::Theme(Preference::Explicit(Theme::AnnularEclipse)));
 d.activate(Key::Language("ja-JP"));
 screen.layout(&d, bounds);
 assert!(screen.focus() == Some(Key::Range(2)));
 d.activate(Key::Restore);
 assert!(!d.dirty());
}
#[test]
fn palettes() {
 let f = Fixture::new("palette", "config_version=2");
 let mut d = f.open();
 d.activate(Key::Mode(true));
 d.scheme(Some(winit::window::Theme::Light));
 d.scheme(None);
 assert_eq!(d.style.theme.resolve_daily(d.os, None), Theme::MidnightSun);
 let mut r = Raster::new(1000, 640, 1.).unwrap();
 for locale in ["ja-JP", "en-US"] {
  d.style.language = locale;
  for (i, t) in [Theme::AnnularEclipse, Theme::MidnightSun, Theme::LunarEclipse]
   .into_iter()
   .enumerate()
  {
   d.style.theme = Preference::Explicit(t);
   if let Some(dir) = std::env::var_os("UNVET_COMPARE") {
    comparison::picture(&d, &mut r, &PathBuf::from(dir), 200 + i + if d.english() { 3 } else { 0 });
   }
   for phase in [Some("prepare"), Some("review"), Some("applied"), None] {
    let mut s = Screen::default();
    d.panel.stage = phase;
    r.begin();
    s.draw(&d, area(0., 0., 1000., 640.), |p| r.paint(p));
    assert_eq!((r.missing, r.overflows), (0, 0), "{locale}");
   }
  }
 }
}
#[test]
fn edit_sequence() {
 let f = Fixture::new("actions", "config_version=2\n[runtime]\nlocale='ja-JP'\ntheme_mode='dark'\n");
 let mut d = f.open();
 let mut screen = Screen::default();
 let mut raster = std::env::var_os("UNVET_EDIT_SHOTS").map(|dir| (PathBuf::from(dir), Raster::new(1000, 640, 1.).unwrap()));
 for i in 0..36 {
  screen.layout(&d, area(0., 0., 1000., 640.));
  let mut press = |x, y| {
   screen.pointer(Some((x, y)));
   screen.press();
   d.activate(screen.release().unwrap());
  };
  match i {
   0 => press(900., 105.),
   1..=21 => {
    let x = 666. + 290. * (1. / 3. + (i - 1) as f32 * 0.01);
    screen.pointer(Some((x, 346.)));
    if i == 1 {
     screen.press();
    }
    if let Some(Key::Range(id)) = screen.focus() {
     if let Some(k) = d.slider(id, x) {
      d.activate(k);
     }
    } else {
     panic!("slider lost")
    }
    if i == 21 {
     screen.release();
     assert_eq!(d.panel.blend.driving.unwrap().sensitivity, 1.30);
    }
   },
   22 => {
    screen.tab(true);
    screen.tab(false);
    d.activate(d.shortcut(screen.focus(), ArrowRight, false).unwrap());
   },
   23 => press(672., 29.),
   24 => press(800., 240.),
   25 => press(897., 311.),
   26 => press(672., 29.),
   27 => press(900., 580.),
   28 => press(770., 580.),
   29 => press(632., 580.),
   30 => {
    d = f.open();
    assert_eq!(d.panel.blend.driving.unwrap().sensitivity, 1.31);
    assert!(!d.dirty() && d.english());
    assert_eq!(d.style.theme, Preference::Explicit(Theme::MidnightSun));
   },
   31 => press(672., 29.),
   32 => {
    press(722., 240.);
    assert!(d.dirty());
   },
   33 => {
    press(632., 580.);
   },

   34 => assert!(!d.dirty()),
   _ => break,
  }
  if let Some((dir, r)) = &mut raster {
   comparison::picture_focus(&d, r, dir, i, &mut screen);
  }
 }
}

#[test]
fn center_feedback_survives_close() {
 let f = Fixture::new("center", "config_version=2\n[runtime]\nlocale='ja-JP'");
 let mut d = f.open();
 let mut snapshot = app::get_runtime_snapshot(&d.state);
 #[cfg(windows)]
 {
  d.keys.enabled = true;
  d.keys.current.labels[0] = "Ctrl+Shift+R".into();
  d.keys.saved = d.keys.current.clone();
 }
 d.activate(Key::Mode(true));
 d.original = d.panel.blend;
 snapshot.blend = d.panel.blend;
 snapshot.active_center = None;
 snapshot.guide = None;
 for language in ["ja-JP", "en-US"] {
  d.style.language = language;
  let mut raster = Raster::new(1000, 640, 1.).unwrap();
  for (i, stage) in [None, Some("prepare"), Some("measuring"), Some("review"), Some("applied"), None]
   .into_iter()
   .enumerate()
  {
   snapshot.guide = stage.map(|stage| guide::Preview {
    stage,
    after: [-12.4, 3.6],
    ..Default::default()
   });
   snapshot.can_undo_center = i >= 4;
   snapshot.active_center = (i >= 4).then_some([-12.4, 3.6]);
   d.observe(snapshot.clone(), Instant::now());
   if i == 3 {
    assert!(d.detail_text().contains(if d.english() { "Not applied" } else { "未適用" }));
   }
   if i == 5 {
    assert!(d.detail_text().contains(if d.english() { "Center active" } else { "正面適用済み" }));
   }
   raster.begin();
   Screen::default().draw(&d, area(0., 0., 1000., 640.), |p| raster.paint(p));
   assert_eq!((raster.missing, raster.overflows), (0, 0));
   if let Some(dir) = std::env::var_os("UNVET_HUD_SHOTS") {
    comparison::picture(&d, &mut raster, &PathBuf::from(dir), i + if d.english() { 10 } else { 0 });
   }
  }
 }
}
#[cfg(windows)]
#[test]
fn hotkey_roundtrip() {
 use bindings::{Edit, Map};
 let f = Fixture::new(
  "keys",
  "config_version=2\n[runtime]\nhotkey_recalibrate='Ctrl+Shift+R'\nhotkey_toggle='Ctrl+Shift+F12'\ncustom=12\n",
 );
 let mut d = f.open();
 let read = || {
  let raw = fs::read_to_string(&f.0).unwrap();
  assert!(raw.contains("custom=12"));
  Map::read(&AppConfig::from_toml(&raw).unwrap(), &raw)
 };
 d.keys.init(read());
 let old = read();
 for save in [false, true] {
  d.activate(Key::Edit(Edit::Open));
  d.keys.draft = Some(Map::suggested());
  d.activate(Key::Edit(Edit::Hold));
  d.activate(Key::Edit(Edit::Clear(2)));
  d.activate(Key::Edit(Edit::Apply));
  assert!(d.dirty());
  assert_eq!(read(), old);
  d.activate(if save { Key::Save } else { Key::Restore });
  assert!(!d.dirty());
  assert_eq!(d.keys.current, read());
 }
 assert_eq!(read().labels, ["Ctrl+F8", "Ctrl+Shift+F8", ""]);
 assert!(read().hold);
}

#[test]
fn installed_cockpit_and_first_save() {
 let f = Fixture::new("fresh", "config_version=2\n");
 let mut d = f.open();
 fs::remove_file(&f.0).unwrap();
 d.file.as_mut().unwrap().fresh = true;
 d.next_native = Some(true);
 #[cfg(windows)]
 {
  d.keys.enabled = true;
 }
 assert!(!f.0.exists());
 d.activate(Key::Theme(Preference::Explicit(Theme::AnnularEclipse)));
 d.activate(Key::Save);
 assert!(d.error.is_none() && !d.dirty());
 let raw = fs::read_to_string(&f.0).unwrap();
 assert_eq!(AppConfig::from_toml(&raw).unwrap().config_version, 2);
 let mut r = Raster::new(1000, 640, 1.).unwrap();
 for (n, lang) in ["ja-JP", "en-US"].into_iter().enumerate() {
  d.style.language = lang;
  for i in 0..3 {
   d.next_native = Some(i == 0);
   d.confirm_exit = i == 2;
   r.begin();
   Screen::default().draw(&d, area(0., 0., 1000., 640.), |p| r.paint(p));
   assert_eq!((r.missing, r.overflows), (0, 0), "{lang} {i}");
   if let Some(dir) = std::env::var_os("UNVET_P30_SHOTS") {
    comparison::picture(&d, &mut r, &PathBuf::from(dir), 100 + n * 3 + i);
   }
  }
  assert!(d.escape() && !d.confirm_exit);
 }
}

#[test]
fn asymmetric_save_reopen_reset() {
 let f = Fixture::new("pitch", "config_version=2\n");
 let mut d = f.open();
 d.activate(Key::Mode(true));
 d.activate(Key::Step(3, -4));
 assert_eq!(d.panel.blend.driving.unwrap().down(), 10.);
 d.activate(Key::Step(6, 3));
 d.activate(Key::Save);
 assert!(!d.dirty(), "{:?}", d.error);
 let mut again = f.open();
 let c = again.panel.blend.driving.unwrap();
 assert_eq!((c.vertical_deg, c.down()), (6., 13.));
 if let Some(dir) = std::env::var_os("UNVET_P30_SHOTS") {
  let mut r = Raster::new(1000, 640, 1.).unwrap();
  #[cfg(windows)]
  {
   again.keys.enabled = true;
  }
  again.style.language = "ja-JP";
  again.activate(Key::Step(6, 1));
  comparison::picture(&again, &mut r, &PathBuf::from(dir), 110);
 }
 again.activate(Key::Page(Page::Vertical));
 again.activate(Key::Reset);
 again.activate(Key::Save);
 assert!(!again.dirty(), "{:?}", again.error);
 assert_eq!(f.open().panel.blend.driving.unwrap().down_deg, None);
}

#[test]
fn cockpit_pages_retain_tuning_and_queue_next_input() {
 let f = Fixture::new("p31", "config_version=2\n[input]\nsource='vmc_osc'\nvmc_osc_port=41235 # user\n");
 let mut d = f.open();
 d.activate(Key::Mode(true));
 d.activate(Key::Step(3, -4));
 d.activate(Key::Step(6, 4));
 d.next_native = Some(true);
 #[cfg(windows)]
 {
  d.keys.enabled = true;
 }
 let mut r = Raster::new(1000, 640, 1.).unwrap();
 let bounds = area(0., 0., 1000., 640.);
 for (n, locale) in ["ja-JP", "en-US"].into_iter().enumerate() {
  d.style.language = locale;
  for (m, t) in [Theme::AnnularEclipse, Theme::MidnightSun, Theme::LunarEclipse]
   .into_iter()
   .enumerate()
  {
   d.style.theme = Preference::Explicit(t);
   for (j, page) in [
    Page::Basic,
    Page::Horizontal,
    Page::Vertical,
    Page::Detail,
    Page::Settings,
    Page::Connection,
   ]
   .into_iter()
   .enumerate()
   {
    if j == 0 && matches!(d.page, Page::Connection | Page::Settings) {
     d.activate(Key::ToggleSettings);
    }
    if j == 4 {
     d.activate(Key::ToggleSettings);
    }
    let mut screen = Screen::default();
    screen.layout(&d, bounds);
    screen.pointer(Some((
     if j < 4 {
      620. + 94. * j as f32
     } else {
      625. + 188. * (j - 4) as f32
     },
     171.,
    )));
    screen.press();
    d.activate(screen.release().unwrap());
    assert_eq!(d.page, page);
    assert_eq!(d.panel.blend.driving.unwrap().down(), 14.);
    r.begin();
    screen.draw(&d, bounds, |p| r.paint(p));
    assert_eq!((r.missing, r.overflows), (0, 0), "{locale} {t:?} {page:?}");
    if let Some(dir) = std::env::var_os("UNVET_P30_SHOTS") {
     comparison::picture(&d, &mut r, &PathBuf::from(dir), 320 + n * 18 + m * 6 + j);
    }
   }
  }
 }
 d.activate(Key::Source(InputSource::UnmfZ));
 assert_eq!(app::get_runtime_snapshot(&d.state).input_source, InputSource::VmcOsc);
 d.activate(Key::Save);
 assert!(!d.dirty(), "{:?}", d.error);
 assert_eq!(f.open().original_source, InputSource::UnmfZ);
 assert!(fs::read_to_string(&f.0).unwrap().contains("vmc_osc_port=41235 # user"));
 d.activate(Key::Source(InputSource::VmcOsc));
 d.activate(Key::Restore);
 assert_eq!(d.next_source, InputSource::UnmfZ);
 assert!(d.escape());
 assert_eq!(d.page, Page::Detail);
 assert!(d.escape());
 assert_eq!(d.page, Page::Basic);
}

#[test]
fn reset_respects_page_boundaries() {
 let f = Fixture::new("page-reset", "config_version=2\n");
 let mut d = f.open();
 d.activate(Key::Mode(true));
 d.activate(Key::Step(0, 10));
 d.activate(Key::Step(1, 12));
 d.activate(Key::Step(6, 4));
 let tuned = d.panel.blend.driving.unwrap();
 d.activate(Key::Reset);
 let basic = d.panel.blend.driving.unwrap();
 assert_eq!(basic.start_deg, tuned.early_deg);
 assert_eq!(basic.down_deg, tuned.down_deg);
 d.activate(Key::Step(2, 10));
 let gain = d.panel.blend.driving.unwrap().sensitivity;
 d.activate(Key::Page(Page::Vertical));
 d.activate(Key::Reset);
 let detail = d.panel.blend.driving.unwrap();
 assert_eq!(detail.down_deg, None);
 assert_eq!(detail.sensitivity, gain);
 assert_eq!(detail.start_deg, basic.start_deg);
 assert!(d.panel.blend.valid());
}

#[test]
fn switch_input_with_missing_or_inline_table() {
 for raw in ["config_version=2\n", "config_version=2\ninput={vmc_osc_port=41235} # preserved\n"] {
  let f = Fixture::new("source-section", raw);
  let mut d = f.open();
  let next = if d.original_source == InputSource::VmcOsc {
   InputSource::UnmfZ
  } else {
   InputSource::VmcOsc
  };
  d.activate(Key::Source(next));
  d.activate(Key::Save);
  assert!(!d.dirty(), "{:?}", d.error);
  assert_eq!(f.open().original_source, next);
  if raw.contains("41235") {
   let text = fs::read_to_string(&f.0).unwrap();
   assert!(text.contains("# preserved") && text.contains("41235"));
  }
 }
}

#[test]
fn directional_trip() {
 let f = Fixture::new(
  "direction",
  "config_version=2\n[runtime]\nlocale='ja-JP'\ntheme_mode='dark'\n[mapping]\nyaw_pos_output_multiplier=0.9 # preserved\n",
 );
 let mut d = f.open();
 d.next_native = Some(true);
 #[cfg(windows)]
 {
  d.keys.enabled = true;
 }
 let mut r = Raster::new(1000, 640, 1.).unwrap();
 let mut capture = |d: &Desk, i| {
  if let Some(dir) = std::env::var_os("UNVET_P30_SHOTS") {
   comparison::picture(d, &mut r, &PathBuf::from(dir), i);
  }
  assert_eq!((r.missing, r.overflows), (0, 0));
 };
 let click = |d: &mut Desk, x, y| {
  let mut s = Screen::default();
  s.layout(d, area(0., 0., 1000., 640.));
  s.pointer(Some((x, y)));
  s.press();
  d.activate(s.release().unwrap_or_else(|| panic!("no action at {x},{y}")));
 };
 capture(&d, 360);
 click(&mut d, 846., 521.);
 click(&mut d, 713., 170.);
 click(&mut d, 790., 295.);
 click(&mut d, 935., 445.);
 capture(&d, 361);
 click(&mut d, 620., 170.);
 capture(&d, 362);
 click(&mut d, 845., 230.);
 assert_eq!(d.page, Page::Horizontal);
 click(&mut d, 806., 170.);
 click(&mut d, 790., 225.);
 click(&mut d, 891., 295.);
 click(&mut d, 745., 370.);
 click(&mut d, 935., 444.);
 capture(&d, 363);
 click(&mut d, 672., 29.);
 assert_eq!(d.page, Page::Settings);
 click(&mut d, 672., 29.);
 assert_eq!(d.page, Page::Vertical);
 click(&mut d, 910., 575.);
 assert!(!d.dirty(), "{:?}", d.error);
 let mut re = f.open();
 let v = re.panel.blend.driving.unwrap();
 assert_eq!([v.start(-1.), v.start(1.), v.gain(-1.), v.gain(1.)], [24., 23., 1., 1.1]);
 assert_eq!([v.vertical_deg, v.down(), v.pitch_gain(1.), v.pitch_gain(-1.)], [9., 11., 0.9, 1.1]);
 re.activate(Key::Reset);
 assert_eq!(v, re.panel.blend.driving.unwrap());
 re.activate(Key::Page(Page::Vertical));
 re.activate(Key::Reset);
 assert_eq!(re.panel.blend.driving.unwrap().right_start_deg, Some(23.));
 re.activate(Key::Page(Page::Horizontal));
 re.activate(Key::Reset);
 re.activate(Key::Save);
 assert_eq!(
  f.open().panel.blend.driving.unwrap(),
  Driving {
   enabled: true,
   ..Default::default()
  }
 );
 let text = fs::read_to_string(&f.0).unwrap();
 assert!(text.contains("0.9 # preserved") && !text.contains("right_start_deg") && !text.contains("down_sensitivity"));
}

#[test]
fn standard_blend_roundtrip() {
 use cockpit::GAIN;
 for active in ["global", "ets2", "ats"] {
  let raw = format!("config_version=2\n[mapping_profiles]\nactive='{active}'\n[runtime]\nlocale='ja-JP'\n");
  let f = Fixture::new(active, &raw);
  let mut d = f.open();
  let before = d.panel.blend;
  d.activate(Key::Mode(false));
  assert!(!d.dirty());
  for axis in 0..4 {
   d.activate(Key::Flip(axis));
  }
  for (i, expected) in [
   [100, 100, 0, 0],
   [55, 75, 45, 25],
   [30, 60, 70, 40],
   [15, 30, 85, 70],
   [0, 0, 100, 100],
  ]
  .into_iter()
  .enumerate()
  {
   d.activate(Key::Preset(i));
   let b = d.panel.blend;
   assert_eq!(
    [b.head_yaw, b.head_pitch, b.eye_yaw, b.eye_pitch],
    expected.map(|v| v as f32 / 100.)
   );
   assert!(b.invert_head_yaw && b.invert_head_pitch && b.invert_eye_yaw && b.invert_eye_pitch);
  }
  assert!(d.dirty());
  d.activate(Key::Restore);
  assert_eq!(d.panel.blend, before);
  assert_eq!(fs::read_to_string(&f.0).unwrap(), raw);
  d.activate(Key::Preset(0));
  d.activate(Key::Flip(2));
  d.activate(Key::Save);
  assert!(!d.dirty(), "{:?}", d.error);
  let saved = d.panel.blend;
  assert_eq!(saved.driving, None);
  let mut d = f.open();
  assert_eq!(d.panel.blend, saved);
  d.activate(Key::Step(GAIN + 2, 1));
  assert!(d.dirty());
  d.activate(Key::Save);
  assert_eq!(f.open().panel.blend.eye_yaw, 0.01);
  d.activate(Key::Mode(true));
  assert!(d.change(Key::Preset(4)).is_none() && d.slider(GAIN, 600.).is_none());
  d.activate(Key::Step(8, 1));
  d.activate(Key::Mode(false));
  let drive = d.panel.blend.driving;
  d.activate(Key::ClearFlips);
  d.activate(Key::Preset(2));
  assert!(!d.panel.blend.invert_eye_yaw);
  d.activate(Key::Save);
  assert_eq!(f.open().panel.blend.driving, drive);
  let raw = fs::read_to_string(&f.0)
   .unwrap()
   .replace("head_yaw = 0.3", "head_yaw = 0.3 # axis\nfuture_mix = 5");
  fs::write(&f.0, &raw).unwrap();
  let mut d = f.open();
  d.activate(Key::Step(GAIN, 1));
  d.activate(Key::Save);
  assert_eq!(f.open().panel.blend.head_yaw, 0.31);
  let text = fs::read_to_string(&f.0).unwrap();
  assert!(text.contains("# axis") && text.contains("future_mix = 5"));
 }
}

#[test]
fn standard_controls() {
 use cockpit::GAIN;
 let f = Fixture::new("standard", "config_version=2\n[runtime]\nlocale='ja-JP'\ntheme_mode='dark'\n");
 let mut d = f.open();
 #[cfg(windows)]
 {
  d.keys.enabled = true;
 }
 let mut screen = Screen::default();
 let mut raster = Raster::new(1000, 640, 1.).unwrap();
 let mut shot = |d: &Desk, i| {
  if let Some(dir) = std::env::var_os("UNVET_P33_SHOTS") {
   comparison::picture(d, &mut raster, &PathBuf::from(dir), i);
  } else {
   raster.begin();
   Screen::default().draw(d, area(0., 0., 1000., 640.), |p| raster.paint(p));
   assert_eq!((raster.missing, raster.overflows), (0, 0));
  }
 };
 shot(&d, 370);
 for i in 0..4 {
  screen.layout(&d, area(0., 0., 1000., 640.));
  screen.pointer(Some((700., 313. + 57. * i as f32)));
  screen.press();
  let focus = screen.focus();
  assert_eq!(focus, Some(Key::Range(GAIN + i)));
  screen.release();
  for x in [586., 956., 771.] {
   if let Some(k) = d.slider(GAIN + i, x) {
    d.activate(k);
   }
   let b = d.panel.blend;
   assert_eq!([b.head_yaw, b.head_pitch, b.eye_yaw, b.eye_pitch][i], (x - 586.) / 185.);
  }
  for (key, shift) in [(ArrowLeft, false), (ArrowRight, true), (End, false), (Home, false)] {
   d.activate(d.shortcut(focus, key, shift).unwrap());
  }
 }
 d.activate(Key::Preset(1));
 d.activate(Key::Step(GAIN + 2, 1));
 d.activate(Key::Flip(2));
 for (l, language) in ["ja-JP", "en-US"].into_iter().enumerate() {
  d.style.language = language;
  for (t, theme) in [Theme::AnnularEclipse, Theme::MidnightSun, Theme::LunarEclipse]
   .into_iter()
   .enumerate()
  {
   d.style.theme = Preference::Explicit(theme);
   shot(&d, 371 + 3 * l + t);
  }
 }
 d.panel.stage = Some("measuring");
 assert!(d.change(Key::Flip(2)).is_none() && d.change(Key::Preset(0)).is_none() && d.slider(GAIN, 956.).is_none());
 shot(&d, 377);
}

#[test]
fn standard_mapper_replay() {
 use unvet_config::ViewMapper;
 use unvet_core::{calibration::NeutralPoseCalibration, filter::OutputFrameSmoother, model::TrackingFrame};
 let f = Fixture::new("standard-map", "config_version=2\n[runtime]\nlocale='ja-JP'\ntheme_mode='dark'\n");
 let mut d = f.open();
 #[cfg(windows)]
 {
  d.keys.enabled = true;
 }
 let frame = TrackingFrame {
  head_yaw_deg: 20.,
  head_pitch_deg: -8.,
  eye_yaw_deg: -10.,
  eye_pitch_deg: 4.,
  active: true,
  confidence: 1.,
  ..Default::default()
 };
 let mut m = AppConfig::default().effective_mapping();
 let mut vm = ViewMapper::default();
 let mut sm = OutputFrameSmoother::new(m.smoothing_alpha);
 let mut r = Raster::new(1000, 640, 1.).unwrap();
 for (i, expected) in [[20., 8.], [6.5, 5.], [-1., 3.2], [-5.5, -0.4], [-10., -4.]]
  .into_iter()
  .enumerate()
 {
  d.activate(Key::Preset(i));
  let mut snapshot = app::get_runtime_snapshot(&d.state);
  m.independent_blend = Some(snapshot.blend);
  let (out, reading) = vm.map(
   frame,
   &NeutralPoseCalibration::default(),
   &m,
   InputSource::VmcOsc,
   1. / 60.,
   &mut sm,
  );
  for (actual, want) in reading.mixed.into_iter().zip(expected) {
   assert!((actual - want).abs() < 0.0001, "{i} {actual} {want}");
  }
  snapshot.active = out.active;
  snapshot.input_connected = true;
  snapshot.blend_reading = Some(reading);
  snapshot.look_yaw_norm = out.look_yaw_norm;
  snapshot.look_pitch_norm = out.look_pitch_norm;
  d.observe(snapshot, Instant::now());
  if let Some(dir) = std::env::var_os("UNVET_P33_SHOTS") {
   comparison::picture(&d, &mut r, &PathBuf::from(dir), 380 + i);
  }
 }
}

fn enter_field(d: &mut Desk, id: setup::FieldId, text: &str) {
 use setup::Action as A;
 d.activate(Key::Setup(A::Edit(id)));
 let e = d.setup.edit.as_mut().unwrap();
 e.field.insert(text).unwrap();
 d.activate(Key::Setup(A::Apply));
}
#[test]
fn workspace_round_trip() {
 use setup::{Action as A, FieldId as F, Tab};
 let raw = "config_version=2\n[input]\nsource='vmc_osc'\nvmc_osc_port=39999 # retained\nunmf_z_connect='127.0.0.1:7222'\n[runtime]\nlocale='ja-JP'\nfuture=42\n[mapping_profiles]\nactive='ats'\n[mapping_profiles.ats]\nyaw_sensitivity=2.5\n";
 let f = Fixture::new("workspace", raw);
 let mut d = f.open();
 d.activate(Key::Setup(A::Open(Tab::Input)));
 for (id, v) in [
  (F::Port, "0"),
  (F::Connect, "bad"),
  (F::Targets, "localhost:0"),
  (F::Axis(0, 0), "101"),
  (F::Easing, "NaN"),
  (F::Velocity, "0"),
 ] {
  enter_field(&mut d, id, v);
  assert!(d.setup.edit.as_ref().unwrap().error);
  d.escape();
  assert!(!d.dirty());
 }
 enter_field(&mut d, F::Axis(0, 0), "15");
 assert_eq!(app::get_runtime_snapshot(&d.state).yaw_pos_input_deadzone, 0.15);
 d.activate(Key::Restore);
 assert_eq!(app::get_runtime_snapshot(&d.state).yaw_pos_input_deadzone, 0.);
 assert_eq!(fs::read_to_string(&f.0).unwrap(), raw);
 for (id, v) in [
  (F::Port, "41102"),
  (F::Host, "127.0.0.2"),
  (F::Tcp, "50001"),
  (F::Udp, "50002"),
  (F::TopicKey, "eyes/test"),
  (F::Targets, "localhost:39990,localhost:39990"),
  (F::Processes, "eurotrucks2.exe, amtrucks.exe"),
  (F::Easing, "12"),
  (F::Velocity, "245"),
  (F::Return, "68"),
  (F::Timeout, "2.5"),
 ] {
  enter_field(&mut d, id, v);
  assert!(d.setup.edit.is_none(), "{id:?}");
 }
 for i in 0..4 {
  for (j, v) in ["10", "93", "8", "77"].iter().enumerate() {
   enter_field(&mut d, F::Axis(i, j), v);
  }
 }
 for action in [
  A::Source(InputSource::UnmfZ),
  A::Topic(unvet_config::UnmfZTopicMode::ByStreamId),
  A::Backend(OutputBackendKind::Ets2Relative),
  A::Forward,
  A::Filter,
  A::Spike,
  A::Smooth,
  A::Reset,
  A::Invert(true),
 ] {
  d.activate(Key::Setup(action));
 }
 d.activate(Key::Preset(0));
 d.activate(Key::Save);
 assert!(!d.dirty(), "{:?}", d.error);
 let text = fs::read_to_string(&f.0).unwrap();
 assert!(text.contains("# retained") && text.contains("future=42"));
 let cfg = AppConfig::from_toml(&text).unwrap();
 assert_eq!(cfg.input.vmc_osc_port, 41102);
 assert_eq!(cfg.input.source, InputSource::UnmfZ);
 assert_eq!(cfg.vmc_osc_passthrough.targets, ["localhost:39990"]);
 assert_eq!(cfg.output.send_filter.process_names.len(), 2);
 assert_eq!(cfg.mapping.pitch_neg_output_multiplier, 0.77);
 assert_eq!(cfg.effective_mapping().blend().eye_yaw, 0.);
 assert_eq!(cfg.effective_mapping().yaw_sensitivity, 2.5);
 assert_eq!(app::get_runtime_snapshot(&d.state).input_source, InputSource::VmcOsc);
 let mut d = f.open();
 d.activate(Key::Setup(A::Edit(F::Connect)));
 d.setup.edit.as_mut().unwrap().field.key(unuit_ui::Key::Delete, false);
 d.activate(Key::Setup(A::Apply));
 d.activate(Key::Save);
 assert!(!fs::read_to_string(&f.0).unwrap().contains("unmf_z_connect"));
}
#[test]
fn workspace_layout() {
 use setup::{Action as A, FieldId as F, Tab::*};
 let f = Fixture::new("workspace-ui", "config_version=2\n[runtime]\nlocale='ja-JP'\n");
 let mut d = f.open();
 let mut r = Raster::new(1000, 640, 1.).unwrap();
 let mut i = 400;
 let mut shot = |d: &Desk| {
  if let Some(dir) = std::env::var_os("UNVET_IO_SHOTS") {
   comparison::picture(d, &mut r, &PathBuf::from(dir), i);
  } else {
   r.begin();
   Screen::default().draw_on(d, area(0., 0., 1000., 640.), &mut r);
   assert_eq!((r.missing, r.overflows), (0, 0), "{i}");
  }
  i += 1;
 };
 for language in ["ja-JP", "en-US"] {
  d.style.language = language;
  for theme in [Theme::AnnularEclipse, Theme::MidnightSun, Theme::LunarEclipse] {
   d.style.theme = Preference::Explicit(theme);
   d.activate(Key::Setup(A::Source(InputSource::UnmfZ)));
   d.setup.history = (1..=10)
    .map(|n| setup::Event {
     id: n as u64,
     elapsed_ms: n * 1000,
     source: InputSource::UnmfZ,
     tracking: true,
     output: M::Ets,
     status: M::Ready,
     error: None,
    })
    .collect();
   for tab in [Input, Forward, Output, Axes, Relative, Filter, Status, About, History] {
    d.activate(Key::Setup(A::Open(tab)));
    shot(&d);
   }
   d.activate(Key::Setup(A::Edit(F::Targets)));
   shot(&d);
   d.escape();
   for src in [InputSource::VmcOsc, InputSource::IfacialmocapUdp, InputSource::IfacialmocapTcp] {
    d.activate(Key::Setup(A::Open(Input)));
    d.activate(Key::Setup(A::Source(src)));
    shot(&d);
   }
  }
 }
}

#[test]
fn cockpit_direct_numeric_entry() {
 let f = Fixture::new("numeric", "config_version=2\n");
 let mut d = f.open();
 d.activate(Key::Mode(false));
 let id = setup::FieldId::Tune(cockpit::GAIN);
 enter_field(&mut d, id, "201");
 assert!(d.setup.edit.as_ref().unwrap().error);
 assert!(d.escape());
 enter_field(&mut d, id, "132");
 assert_eq!(d.range(cockpit::GAIN).unwrap().2.round(), 132.);
 d.activate(Key::Mode(true));
 enter_field(&mut d, setup::FieldId::Tune(2), "129");
 assert_eq!(d.range(2).unwrap().2.round(), 129.);
 assert!(d.setup.edit.is_none());
 d.activate(Key::Save);
 assert!(!d.dirty());
 assert_eq!(f.open().range(2).unwrap().2.round(), 129.);
}

#[test]
fn native_legacy_migration() {
 for flip in [false, true] {
  let f = Fixture::new(
   "native-v1",
   "# unchanged\r\n[mapping]\r\ninvert_output_pitch = true # pitch\r\n[runtime]\r\nextra=42\r\n",
  );
  let (cfg, _) = app::startup::read(&f.0).unwrap();
  assert_eq!(cfg.config_version, 0);
  let state = RuntimeState::new(&cfg, f.0.clone(), true);
  app::resolve_v2_pitch_migration(flip, &state).unwrap();
  let (after, text) = app::startup::read(&f.0).unwrap();
  assert_eq!(after.config_version, 2);
  assert_eq!(after.mapping.invert_output_pitch, !flip);
  let text = text.unwrap();
  assert!(text.contains("# unchanged\r\n") && text.contains("# pitch\r\n") && text.contains("extra=42"));
  assert!(!text.replace("\r\n", "").contains('\n'));
  let mut d = f.open();
  d.activate(Key::Mode(true));
  d.activate(Key::Save);
  assert!(d.error.is_none() && !d.dirty());
  assert!(f.open().panel.blend.driving.unwrap().enabled);
 }
}
#[test]
fn history_uses_arriving_state_and_is_bounded() {
 use setup::Action as A;
 let f = Fixture::new("events", "config_version=2\n[runtime]\nlocale='en-US'");
 let mut d = f.open();
 let mut snap = app::get_runtime_snapshot(&d.state);
 for i in 0..41 {
  snap.input_connected = i % 2 == 0;
  snap.active = snap.input_connected;
  d.observe(snap.clone(), Instant::now());
 }
 assert_eq!(d.setup.history.len(), 32);
 assert!(d.setup.history.back().unwrap().input_state(true) == "Live");
 d.setup_action(A::Open(setup::Tab::History));
 d.setup_action(A::Older);
 assert_eq!(d.setup.log_offset, 8);
 d.setup_action(A::Clear);
 assert!(d.setup.confirm_clear && d.setup.history.len() == 32);
 assert!(d.escape());
 assert!(!d.setup.confirm_clear && d.setup.page == Some(setup::Tab::History));
 d.setup_action(A::Clear);
 d.setup_action(A::ConfirmClear);
 assert!(d.setup.history.is_empty() && !d.dirty());
}

#[test]
fn editor_layout_and_focus() {
 use setup::{Action as A, FieldId as F};
 let f = Fixture::new("focus", "config_version=2\n");
 let mut d = f.open();
 let mut screen = Screen::default();
 let mut r = Raster::new(1000, 640, 1.).unwrap();
 let bounds = area(0., 0., 1000., 640.);
 let help = Key::Setup(A::InputHelp);
 screen.layout(&d, bounds);
 assert!(screen.focus_id(help));
 d.activate(help);
 assert_eq!(d.setup.entry, Some(help));
 d.activate(Key::Setup(A::Source(InputSource::VmcOsc)));
 let port = Key::Setup(A::Edit(F::Port));
 d.activate(port);
 screen.draw_on(&d, bounds, &mut r);
 assert!(!screen.focus_id(port));
 let e = d.setup.edit.as_mut().unwrap();
 assert!(e.placement.borrow().is_some());
 e.field.insert(&"東京Wi".repeat(42)).unwrap();
 if let Some(dir) = std::env::var_os("UNVET_IO_SHOTS") {
  comparison::picture(&d, &mut r, &PathBuf::from(dir), 490);
 }
 for z in [1., 1.25, 1.5, 2.] {
  assert!(r.resize((1100. * z) as u32, (740. * z) as u32, z));
  let canvas = area(0., 0., 1100., 740.);
  screen.draw_on(&d, canvas, &mut r);
  let e = d.setup.edit.as_mut().unwrap();
  let saved = e.placement.borrow();
  let at = saved.as_ref().unwrap();
  assert!(at.scroll > 0. && (at.anchor.0 - 908.).abs() < 1.);
  e.field.point(&at.plan, 0., at.scroll, false).unwrap();
  assert!(e.field.selection().caret > 0 && e.field.selection().caret < e.field.value().len());
  e.field.select(unuit_ui::Selection::at(0)).unwrap();
  e.field.preedit("入力中", Some(unuit_ui::Selection::at("入力".len()))).unwrap();
  drop(saved);
  screen.draw_on(&d, canvas, &mut r);
  let e = d.setup.edit.as_mut().unwrap();
  assert!(e.placement.borrow().as_ref().unwrap().anchor.0 > 192.);
  e.field.blur();
  e.field.select(unuit_ui::Selection::at(e.field.value().len())).unwrap();
 }
 assert!(d.escape());
 screen.layout(&d, bounds);
 assert!(screen.focus_id(port));
 assert_eq!(screen.focus(), Some(port));
 assert!(d.escape());
 screen.layout(&d, bounds);
 assert!(screen.focus_id(help));
}

#[test]
fn direct_settings_choices_keep_focus_and_separate_startup() {
 let f = Fixture::new("instant", "config_version=2\n[runtime]\nlocale='ja-JP'\ntheme_mode='dark'\n");
 let mut d = f.open();
 let folder = f.0.with_extension("isolated");
 fs::create_dir(&folder).unwrap();
 let path = folder.join("unvet.toml");
 fs::copy(&f.0, &path).unwrap();
 d.file.as_mut().unwrap().path = path.clone();
 d.next_native = Some(false);
 d.activate(Key::ToggleSettings);
 let mut screen = Screen::default();
 for (x, y, id) in [
  (915., 245., Key::Theme(Preference::Explicit(Theme::LunarEclipse))),
  (637., 245., Key::Theme(Preference::System)),
  (889., 310., Key::Language("en-US")),
  (631., 310., Key::Language("")),
  (641., 502., Key::NextUi(true)),
  (641., 502., Key::NextUi(true)),
  (633., 577., Key::Restore),
  (863., 501., Key::NextUi(false)),
 ] {
  let b = area(0., 0., 1000., 640.);
  screen.layout(&d, b);
  screen.pointer(Some((x, y)));
  screen.press();
  assert_eq!(screen.release(), Some(id));
  d.activate(id);
  screen.layout(&d, b);
  if id != Key::Restore {
   assert_eq!(screen.focus(), Some(id));
  } else {
   assert!(!d.dirty());
   assert_eq!(d.next_native, Some(true));
  }
  assert_eq!(app::startup::selected(&path).unwrap(), d.next_native.unwrap());
  assert_eq!(fs::read(&path).unwrap(), fs::read(&f.0).unwrap());
 }
 fs::remove_file(path).unwrap();
 fs::remove_dir(folder).unwrap();
}

#[test]
fn diagnostics_review_flow() {
 use setup::{Action as A, Tab, Update};
 let f = Fixture::new("review", "config_version=2\n[runtime]\nlocale='ja-JP'\n");
 let before = fs::read(&f.0).unwrap();
 let mut d = f.open();
 let mut r = Raster::new(1000, 640, 1.).unwrap();
 let mut shot = |d: &Desk, i| {
  if let Some(dir) = std::env::var_os("UNVET_IO_SHOTS") {
   comparison::picture(d, &mut r, &PathBuf::from(dir), i);
  } else {
   r.begin();
   Screen::default().draw_on(d, area(0., 0., 1000., 640.), &mut r);
  }
  assert_eq!((r.missing, r.overflows), (0, 0), "shot {i}");
 };
 let hit = |d: &Desk, x, y| {
  let mut screen = Screen::default();
  screen.layout(d, area(0., 0., 1000., 640.));
  screen.pointer(Some((x, y)));
  screen.press();
  screen.release()
 };
 d.activate(Key::ToggleSettings);
 d.activate(hit(&d, 760., 409.).unwrap());
 assert_eq!(d.setup.page, Some(Tab::Status));
 shot(&d, 600);
 d.activate(hit(&d, 854., 266.).unwrap());
 assert_eq!(d.setup.page, Some(Tab::History));
 assert!(hit(&d, 813., 490.).is_none());
 shot(&d, 601);
 let mut snap = app::get_runtime_snapshot(&d.state);
 let start = Instant::now();
 snap.input_connected = true;
 for i in 0..17 {
  snap.active = i % 2 == 0;
  snap.output_enabled = i % 3 == 0;
  snap.output_backend = if i > 7 {
   OutputBackendKind::Ets2Relative
  } else {
   OutputBackendKind::Ets2
  };
  d.observe(snap.clone(), start + Duration::from_millis(513 * i));
 }
 d.observe(app::get_runtime_snapshot(&d.state), start + Duration::from_millis(9000));
 shot(&d, 602);
 d.activate(hit(&d, 547., 486.).unwrap());
 assert_eq!(d.setup.log_offset, 8);
 d.activate(hit(&d, 320., 486.).unwrap());
 assert_eq!(d.setup.log_offset, 0);
 d.activate(hit(&d, 844., 486.).unwrap());
 assert_eq!(hit(&d, 844., 486.), Some(Key::Setup(A::Dismiss)));
 shot(&d, 603);
 assert!(d.escape() && !d.setup.history.is_empty());
 snap.last_error = Some("VMC / OSC\nCannot bind UDP port 39539. Close the other receiver and retry.".into());
 d.observe(snap, start + Duration::from_millis(9500));
 shot(&d, 605);
 d.activate(hit(&d, 812., 195.).unwrap());
 assert!(d.setup.detail.is_some());
 shot(&d, 606);
 assert!(d.escape() && d.setup.page == Some(Tab::History) && d.setup.detail.is_none());
 d.activate(hit(&d, 100., 507.).unwrap());
 assert_eq!(d.setup.page, Some(Tab::About));
 assert_eq!(hit(&d, 812., 226.), Some(Key::Setup(A::Notices)));
 let check = hit(&d, 430., 463.).unwrap();
 assert_eq!(check, Key::Setup(A::Update));
 d.activate(check);
 assert!(d.setup.update.is_some());
 assert_ne!(hit(&d, 430., 463.), Some(Key::Setup(A::Manager)));
 assert!(d.escape() && d.setup.page == Some(Tab::About));
 for (j, locale) in ["ja-JP", "en-US"].into_iter().enumerate() {
  d.style.language = locale;
  for (k, theme) in [Theme::AnnularEclipse, Theme::MidnightSun, Theme::LunarEclipse]
   .into_iter()
   .enumerate()
  {
   d.style.theme = Preference::Explicit(theme);
   for (i, state) in [Update::Available, Update::Missing, Update::Invalid].into_iter().enumerate() {
    d.setup.update = Some(state);
    assert_eq!(hit(&d, 805., 467.) == Some(Key::Setup(A::Manager)), state == Update::Available);
    assert_ne!(hit(&d, 430., 463.), Some(Key::Setup(A::Manager)));
    shot(&d, 610 + j * 9 + k * 3 + i);
   }
  }
 }
 d.activate(Key::Setup(A::Dismiss));
 d.activate(Key::Setup(A::Open(Tab::History)));
 shot(&d, 604);
 assert_eq!(
  d.setup.history.iter().find(|e| e.tracking).unwrap().input_state(d.english()),
  "Live"
 );
 d.activate(Key::Restore);
 assert_eq!(fs::read(&f.0).unwrap(), before);
}

#[test]
fn cross_page_validation_returns_to_the_setting_without_saving() {
 use setup::{Action as A, Tab};
 let raw = "config_version=2\n# retained\n";
 let f = Fixture::new("cross-page", raw);
 for (i, (action, target)) in [(A::Forward, Tab::Forward), (A::Filter, Tab::Filter)].into_iter().enumerate() {
  let mut d = f.open();
  d.activate(Key::Mode(true));
  d.activate(Key::Setup(A::Open(target)));
  d.activate(Key::Setup(action));
  d.activate(Key::Setup(A::Open(Tab::About)));
  assert!(d.setup.issue().is_some());
  let mut r = Raster::new(1000, 640, 1.).unwrap();
  let mut screen = Screen::default();
  for n in 0..2 {
   if let Some(dir) = std::env::var_os("UNVET_IO_SHOTS") {
    comparison::picture(&d, &mut r, &PathBuf::from(dir), 640 + i * 2 + n);
   }
   screen.layout(&d, area(0., 0., 1000., 640.));
   screen.pointer(Some((867., 577.)));
   screen.press();
   if n == 0 {
    let key = screen.release().unwrap();
    assert_eq!(key, Key::Save);
    d.activate(key);
    assert_eq!(d.setup.page, Some(target));
   } else {
    assert!(screen.release().is_none());
   }
   assert!(d.dirty() && d.panel.blend.driving.unwrap().enabled);
   assert_eq!(fs::read_to_string(&f.0).unwrap(), raw);
  }
  assert!(d.escape());
  d.activate(Key::Save);
  assert_eq!(d.setup.page, Some(target));
  assert_eq!(d.setup.entry, Some(Key::Save));
  d.activate(Key::Restore);
  assert!(d.setup.issue().is_none() && !d.dirty());
  assert_eq!(fs::read_to_string(&f.0).unwrap(), raw);
 }
}

#[test]
fn interrupted_installation_blocks_startup_before_profile_access() {
 let dir = std::env::temp_dir().join(format!("unvet-pending-{}", std::process::id()));
 fs::create_dir(&dir).unwrap();
 let exe = dir.join("unvet.exe");
 let journal = dir.join(".unpm-transaction");
 let backup = dir.join(".unpm-backup-2.1.0");
 let lock = dir.join(".unpm.lock");
 fs::create_dir(&backup).unwrap();
 fs::File::create_new(&lock).unwrap();
 app::startup::check_installation(&exe).unwrap();
 fs::create_dir(&journal).unwrap();
 fs::write(journal.join("committed"), []).unwrap();
 assert!(app::startup::check_installation(&exe).unwrap_err().to_string().contains("UNPM"));
 fs::remove_file(journal.join("committed")).unwrap();
 fs::remove_dir(&journal).unwrap();
 fs::File::create_new(&journal).unwrap();
 assert!(app::startup::check_installation(&exe).is_err());
 fs::remove_file(&journal).unwrap();
 app::startup::check_installation(&exe).unwrap();
 fs::remove_file(lock).unwrap();
 fs::remove_dir(backup).unwrap();
 fs::remove_dir(dir).unwrap();
}

#[test]
fn locale_switch_preserves_draft_history_and_calibration() {
 use setup::{Action as A, FieldId as F, Tab};
 let raw = "config_version=2\n[input]\nsource='vmc_osc'\nvmc_osc_port=39999\n[calibration]\ncalibrated=true\nhead_yaw_offset_deg=4.0\nhead_pitch_offset_deg=-3.0\n[runtime]\nlocale='ja-JP'\nfuture=42\n";
 let f = Fixture::new("language-switch", raw);
 let mut d = f.open();
 d.activate(Key::Setup(A::Open(Tab::Input)));
 d.activate(Key::Setup(A::Edit(F::Port)));
 d.setup.edit.as_mut().unwrap().field.insert("41002").unwrap();
 d.setup.history.push_back(setup::Event {
  id: 9,
  elapsed_ms: 11,
  source: InputSource::VmcOsc,
  tracking: true,
  output: M::Mouse,
  status: M::Ready,
  error: None,
 });
 d.setup.notice = Some(M::OpenedUNPM);
 for (locale, state, title, msg) in [
  ("en-US", "Ready", "Center active", "Opened UNPM."),
  ("ja-JP", "送信準備完了", "正面適用済み", "UNPM を開きました"),
 ] {
  d.activate(Key::Language(locale));
  assert_eq!(d.setup.edit.as_ref().unwrap().field.value(), "41002");
  assert_eq!(d.setup.page, Some(Tab::Input));
  assert_eq!(d.msg(d.setup.history[0].status), state);
  assert_eq!(d.panel.detail, Detail::Applied(4.0, -3.0));
  assert!(d.detail_text().starts_with(title));
  assert_eq!(d.msg(d.setup.notice.unwrap()), msg);
  assert_eq!(fs::read_to_string(&f.0).unwrap(), raw);
 }
 #[cfg(windows)]
 {
  assert_eq!(d.game_action("ETS2 / cam2"), "ETS2 / 視点切替 2");
  assert_eq!(d.game_action("ETS2 / cam20"), "ETS2 / cam20");
  assert_eq!(d.game_action("ATS / radio_custom"), "ATS / radio_custom");
 }
}

#[cfg(windows)]
#[test]
fn overlay_messages_match_both_existing_languages() {
 for (locale, raw) in [
  ("ja-JP", include_str!("../../desktop/src-tauri/locales/ja-JP.toml")),
  ("en-US", include_str!("../../desktop/src-tauri/locales/en-US.toml")),
 ] {
  let doc = raw.parse::<toml_edit::DocumentMut>().unwrap();
  let labels = overlay_language::labels(locale);
  for (name, label) in [
   "prepare",
   "measuring",
   "review",
   "applied",
   "timeout",
   "wait",
   "head",
   "send_on",
   "send_off",
   "restored",
  ]
  .into_iter()
  .zip(labels)
  {
   assert_eq!(doc["overlay"][name].as_str(), Some(label.as_str()), "{locale} {name}");
  }
 }
}

#[test]
fn ui_richness_roundtrip_and_default_preservation() {
 let raw = "config_version=2\n[runtime]\nlocale='ja-JP'\n";
 let f = Fixture::new("richness", raw);
 let mut d = f.open();
 assert_eq!(d.style.richness, Richness::UnRich);
 assert!(!d.dirty());
 // Saving unrelated change without touching richness must NOT write ui_richness.
 d.activate(Key::Mode(true));
 d.activate(Key::Save);
 assert!(!fs::read_to_string(&f.0).unwrap().contains("ui_richness"));
 // Explicitly cycle and persist each tier.
 for tier in [Richness::UnSimple, Richness::UnMiddle, Richness::UnRich] {
  d.activate(Key::Richness(tier));
  assert!(d.dirty());
  d.activate(Key::Save);
  assert!(!d.dirty(), "{:?}", d.error);
  let reopened = f.open();
  assert_eq!(reopened.style.richness, tier);
  assert!(fs::read_to_string(&f.0).unwrap().contains(&format!("ui_richness = \"{}\"", tier.key())));
 }
}

/// One gold key at a time, and it follows what is needed next.
#[test]
fn gold_follows_the_next_step() {
 let f = Fixture::new("next-step", "config_version=2\n");
 let mut d = f.open();
 d.sync();
 assert_eq!(d.next_step(), Next::Input);
 d.panel.live = true;
 assert_eq!(d.next_step(), Next::Center);
 d.panel.centered = true;
 assert_eq!(d.next_step(), Next::Send);
 d.panel.send = true;
 assert_eq!(d.next_step(), Next::Nothing);
 d.activate(Key::Source(InputSource::UnmfZ));
 assert_eq!(d.next_step(), Next::Save);
 // Only saved routing asks for a restart, and nothing restarts before that.
 d.activate(Key::Relaunch);
 assert!(!d.relaunch.get());
 d.activate(Key::Save);
 assert_eq!(d.next_step(), Next::Relaunch);
 d.activate(Key::Relaunch);
 assert!(d.relaunch.get());
}

#[test]
fn waiting_is_told_apart_from_failure() {
 let f = Fixture::new("waiting", "config_version=2\n[input]\nsource='vmc_osc'\n");
 let d = f.open();
 let snap = |waiting| {
  let mut s = app::get_runtime_snapshot(&d.state);
  s.last_error = Some("no VMC/OSC packets received yet on UDP port 39539".into());
  s.waiting = waiting;
  Panel::from(s)
 };
 let wait = snap(Some(app::InputWait::Silent));
 assert_ne!(wait.status, M::CheckInput);
 assert_eq!(wait.detail, Detail::Label(M::WaitVmc));
 assert_eq!(snap(Some(app::InputWait::Unusable)).detail, Detail::Label(M::WaitHead));
 assert_eq!(snap(None).status, M::CheckInput);
}
