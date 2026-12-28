use super::super::{Phase, Session, State, PREPARE};
use super::*;
use std::sync::{Arc, Mutex};
use windows_sys::Win32::System::StationsAndDesktops::*;

#[test]
fn guide_feedback_lifetime() {
 use unvet_application::guide::{Action, Guide};
 use unvet_config::{InputSource, MappingConfig};
 use unvet_core::{calibration::NeutralPoseCalibration, model::TrackingFrame};
 let mut guide = Guide::default();
 let mut c = NeutralPoseCalibration::new(true);
 let t = Instant::now();
 let at = t + PREPARE;
 for action in [Action::Cancel, Action::Measure, Action::Undo] {
  guide.action(Action::Measure, &mut c, t);
  let state = Arc::new(Mutex::new(State {
   phase: Phase::Prepare,
   until: at,
   aim: None,
  }));
  let observer = Arc::downgrade(&state);
  guide.feedback = Some(Box::new(Session(state)));
  guide.tick(at);
  assert_eq!(observer.upgrade().unwrap().lock().unwrap().phase, Phase::Measuring);
  match action {
   Action::Measure => {
    guide.tick(at + unvet_config::NeutralCapture::TIMEOUT);
    assert_eq!(observer.upgrade().unwrap().lock().unwrap().phase, Phase::Timeout);
   },
   Action::Undo => {
    let f = TrackingFrame {
     active: true,
     ..Default::default()
    };
    guide.frame(at, f, f, InputSource::VmcOsc, &MappingConfig::default(), 0.02);
    assert_eq!(observer.upgrade().unwrap().lock().unwrap().phase, Phase::Review);
    assert!(guide.action(Action::Accept, &mut c, at));
   },
   _ => {},
  }
  guide.action(action, &mut c, at);
  assert!(observer.upgrade().is_none());
 }
}

#[test]
fn timing_and_input_loss() {
 let t = Instant::now();
 let session = Session(Arc::new(Mutex::new(State {
  phase: Phase::Prepare,
  until: t + PREPARE,
  aim: None,
 })));
 let at = |ms| t + Duration::from_millis(ms);
 let view = |ms| session.0.lock().unwrap().view(at(ms));
 session.sample(t, Some([2., -1.]));
 assert_eq!(view(0).unwrap().tenths, 20);
 assert_eq!(view(249).unwrap().aim, Some([2., -1.]));
 assert!(view(250).unwrap().aim.is_none());
 session.sample(at(260), Some([f32::NAN, 1.]));
 assert!(view(260).unwrap().aim.is_none());
 session.transition("measuring", at(2100));
 assert_eq!(view(2100).unwrap().tenths, 29);
 session.transition("review", at(2380));
 assert_eq!(view(2380).unwrap().phase, Phase::Review);
 assert!(view(4030).is_none());
}

#[test]
fn game_names_and_signed_coordinates() {
 for (path, expected) in [
  (r"C:\Games\EuroTrucks2.exe", true),
  ("amtrucks.exe", true),
  ("xamtrucks.exe", false),
  ("eurotrucks2.exe.bak", false),
 ] {
  assert_eq!(game(&path.encode_utf16().collect::<Vec<_>>()), expected);
 }
 let p = center(RECT {
  left: -1920,
  right: 0,
  top: -120,
  bottom: 960,
 });
 assert_eq!((p.x, p.y), (-960, 420));
}

fn frame(phase: Phase) -> View {
 View {
  phase,
  aim: Some([8., -5.]),
  tenths: 14,
  progress: if phase == Phase::Measuring { 1. - 1.4 / 3. } else { 0.3 },
 }
}

#[test]
fn alpha_dpi_and_labels() -> Result<()> {
 for locale in ["ja-JP", "en-US"] {
  for dpi in [96, 120, 144, 192] {
   let mut r = Renderer::localized(dpi, locale)?;
   assert_eq!(r.canvas.bounds().center(), (160., 112.));
   r.check_labels();
   for phase in [
    Phase::Prepare,
    Phase::Measuring,
    Phase::Review,
    Phase::Applied,
    Phase::Timeout,
    Phase::SendOn,
    Phase::SendOff,
    Phase::Restored,
   ] {
    r.draw(frame(phase))?;
    // Read only this test's own selected DIB after EndDraw, never the desktop.
    unsafe {
     let dc = r.canvas.hdc();
     let mut bm = BITMAP::default();
     assert_ne!(GdiFlush(), 0);
     assert_ne!(
      GetObjectW(
       GetCurrentObject(dc, OBJ_BITMAP as u32),
       std::mem::size_of::<BITMAP>() as i32,
       (&mut bm as *mut BITMAP).cast()
      ),
      0
     );
     assert!(!bm.bmBits.is_null());
     assert_eq!(bm.bmBitsPixel, 32);
     assert_eq!((bm.bmWidth, bm.bmHeight), (r.width as i32, r.height as i32));
     let bytes = std::slice::from_raw_parts(bm.bmBits.cast::<u8>(), (r.width * r.height * 4) as usize);
     assert_eq!(&bytes[..4], &[0; 4]);
     assert!(bytes.chunks_exact(4).any(|s| s[3] == 255));
     assert!(bytes.chunks_exact(4).all(|s| s[..3].iter().all(|c| *c <= s[3])));
     if dpi == 144 {
      if let Some(path) = std::env::var_os("UNVET_TEST_OVERLAY_DIR") {
       std::fs::write(std::path::PathBuf::from(path).join(format!("{locale}-{phase:?}.bgra")), bytes)?;
      }
     }
    }
   }
  }
 }
 Ok(())
}

#[test]
fn isolated_popup() {
 // No SwitchDesktop, input injection, physical capture or interaction with the user's windows.
 unsafe {
  let name: Vec<u16> = format!("UNVET-guide-test-{}\0", std::process::id()).encode_utf16().collect();
  let desk = CreateDesktopW(
   name.as_ptr(),
   null(),
   null(),
   0,
   DESKTOP_CREATEWINDOW | DESKTOP_READOBJECTS | DESKTOP_WRITEOBJECTS | DESKTOP_ENUMERATE,
   null(),
  );
  assert!(!desk.is_null(), "{}", io::Error::last_os_error());
  let id = desk as usize;
  let result = std::thread::spawn(move || {
   assert_ne!(SetThreadDesktop(id as HDESK), 0, "{}", io::Error::last_os_error());
   let base = Popup(CreateWindowExW(
    0,
    w!("BUTTON"),
    w!("Test target"),
    WS_POPUP,
    40,
    60,
    640,
    360,
    null_mut(),
    null_mut(),
    null_mut(),
    null(),
   ));
   assert!(!base.0.is_null());
   ShowWindow(base.0, SW_SHOWNOACTIVATE);
   let target = Targets {
    game: base.0,
    app: null_mut(),
   };
   let p = target.position().unwrap();
   assert_eq!((p.x, p.y), (360, 240));
   assert_eq!(WindowFromPoint(p), base.0);
   let before = GetForegroundWindow();
   let mut r = Renderer::new(96).unwrap();
   let hwnd;
   {
    let win = Popup::new(p).unwrap();
    hwnd = win.0;
    let flags = WS_EX_NOACTIVATE | WS_EX_TRANSPARENT | WS_EX_LAYERED | WS_EX_TOOLWINDOW | WS_EX_TOPMOST;
    assert_eq!(GetWindowLongW(hwnd, GWL_EXSTYLE) as u32 & flags, flags);
    for phase in [
     Phase::Prepare,
     Phase::Measuring,
     Phase::Review,
     Phase::Applied,
     Phase::Timeout,
     Phase::SendOn,
     Phase::SendOff,
     Phase::Restored,
    ] {
     r.draw(frame(phase)).unwrap();
     win.present(p, &r).unwrap();
     assert_ne!(IsWindowVisible(hwnd), 0);
     let mut rect = RECT::default();
     assert_ne!(GetWindowRect(hwnd, &mut rect), 0);
     assert_eq!((center(rect).x, center(rect).y), (p.x, p.y));
     assert_eq!(WindowFromPoint(p), base.0);
     assert_eq!(WindowFromPoint(POINT { x: p.x, y: p.y + 70 }), base.0);
     assert_eq!(GetForegroundWindow(), before);
    }
   }
   assert_eq!(IsWindow(hwnd), 0);
   // Exercise the real presentation loop, including suppression of duplicate static notices.
   let calls = std::cell::Cell::new(0);
   run("ja-JP", || {
    let n = calls.get();
    calls.set(n + 1);
    let phase = match n {
     0..=3 => Phase::SendOn,
     4..=5 => Phase::SendOff,
     _ => return None,
    };
    Some(View {
     phase,
     aim: None,
     tenths: 0,
     progress: 1.,
    })
   })
   .unwrap();
   assert_eq!(calls.get(), 7);
   assert_eq!(GetForegroundWindow(), before);
   ShowWindow(base.0, SW_HIDE);
   let primary = Targets::default().position().unwrap();
   let fallback = target.position().unwrap();
   assert_eq!((fallback.x, fallback.y), (primary.x, primary.y));
  })
  .join();
  assert_ne!(CloseDesktop(desk), 0);
  result.unwrap();
 }
}
