use super::{paint::Renderer, View};
use std::{
 io,
 ptr::{null, null_mut},
 time::{Duration, Instant},
};
use windows_sys::{
 core::w,
 Win32::{
  Foundation::*,
  Graphics::Gdi::*,
  System::Threading::*,
  UI::{HiDpi::*, WindowsAndMessaging::*},
 },
};

pub(super) type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;

fn center(r: RECT) -> POINT {
 POINT {
  x: r.left + (r.right - r.left) / 2,
  y: r.top + (r.bottom - r.top) / 2,
 }
}

pub(crate) fn game(path: &[u16]) -> bool {
 let name = path.rsplit(|&u| u == 92 || u == 47).next().unwrap_or_default();
 [b"eurotrucks2.exe".as_slice(), b"amtrucks.exe"]
  .iter()
  .any(|exe| name.len() == exe.len() && name.iter().zip(*exe).all(|(&u, b)| u < 128 && (u as u8).eq_ignore_ascii_case(b)))
}

#[derive(Default)]
struct Targets {
 game: HWND,
 app: HWND,
}

// EnumWindows calls this synchronously on the owner thread. Never retain the
// callback pointer or query another application's UI via synchronous messages.
unsafe extern "system" fn candidate(hwnd: HWND, data: LPARAM) -> i32 {
 // SAFETY: find passes a unique Targets pointer for this synchronous EnumWindows call.
 unsafe {
  if IsWindowVisible(hwnd) == 0 || IsIconic(hwnd) != 0 || GetWindowLongW(hwnd, GWL_EXSTYLE) as u32 & WS_EX_TOOLWINDOW != 0 {
   return 1;
  }
  let mut r = RECT::default();
  if GetClientRect(hwnd, &mut r) == 0 || r.right < 320 || r.bottom < 200 {
   return 1;
  }
  let targets = &mut *(data as *mut Targets);
  let mut pid = 0;
  GetWindowThreadProcessId(hwnd, &mut pid);
  if pid == std::process::id() {
   if targets.app.is_null() {
    targets.app = hwnd
   }
   return 1;
  }
  let handle = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid);
  if handle.is_null() {
   return 1;
  }
  let mut buf = [0u16; 1024];
  let mut n = buf.len() as u32;
  let ok = QueryFullProcessImageNameW(handle, 0, buf.as_mut_ptr(), &mut n);
  CloseHandle(handle);
  if ok != 0 && game(&buf[..n as usize]) {
   targets.game = hwnd;
   return 0;
  }
  1
 }
}

fn find() -> Targets {
 let mut targets = Targets::default();
 unsafe {
  EnumWindows(Some(candidate), (&mut targets as *mut Targets) as LPARAM);
 }
 targets
}
impl Targets {
 fn position(&self) -> Result<POINT> {
  unsafe {
   if !self.game.is_null() && IsWindowVisible(self.game) != 0 && IsIconic(self.game) == 0 {
    let mut r = RECT::default();
    if GetClientRect(self.game, &mut r) != 0 && r.right > 0 && r.bottom > 0 {
     let mut p = center(r);
     if ClientToScreen(self.game, &mut p) != 0 {
      return Ok(p);
     }
    }
   }
   let primary = MonitorFromPoint(POINT::default(), MONITOR_DEFAULTTOPRIMARY);
   for monitor in [primary, MonitorFromWindow(self.app, MONITOR_DEFAULTTONEAREST)] {
    let mut mi = MONITORINFO {
     cbSize: std::mem::size_of::<MONITORINFO>() as u32,
     ..Default::default()
    };
    if GetMonitorInfoW(monitor, &mut mi) != 0 {
     return Ok(center(mi.rcMonitor));
    }
   }
   Err(io::Error::last_os_error().into())
  }
 }
}

// System STATIC supplies the default window procedure. The per-pixel layered
// popup gets neither activation nor hit tests and is never added to Alt+Tab.
struct Popup(HWND);
impl Drop for Popup {
 fn drop(&mut self) {
  unsafe {
   DestroyWindow(self.0);
  }
 }
}
impl Popup {
 fn new(p: POINT) -> Result<Self> {
  unsafe {
   let h = CreateWindowExW(
    WS_EX_LAYERED | WS_EX_TRANSPARENT | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE | WS_EX_TOPMOST,
    w!("STATIC"),
    w!("UNVET calibration"),
    WS_POPUP,
    p.x,
    p.y,
    1,
    1,
    null_mut(),
    null_mut(),
    null_mut(),
    null(),
   );
   if h.is_null() {
    return Err(io::Error::last_os_error().into());
   }
   Ok(Self(h))
  }
 }
 fn present(&self, p: POINT, r: &Renderer) -> Result<()> {
  let size = SIZE {
   cx: r.width as i32,
   cy: r.height as i32,
  };
  let dst = POINT {
   x: p.x - size.cx / 2,
   y: p.y - size.cy / 2,
  };
  let blend = BLENDFUNCTION {
   BlendOp: AC_SRC_OVER as u8,
   BlendFlags: 0,
   SourceConstantAlpha: 255,
   AlphaFormat: AC_SRC_ALPHA as u8,
  };
  // The canvas owns a premultiplied BGRA DIB, borrowed only for this call.
  unsafe {
   if UpdateLayeredWindow(
    self.0,
    null_mut(),
    &dst,
    &size,
    r.canvas.hdc(),
    &POINT::default(),
    0,
    &blend,
    ULW_ALPHA,
   ) == 0
   {
    return Err(io::Error::last_os_error().into());
   }
   if IsWindowVisible(self.0) == 0 {
    ShowWindow(self.0, SW_SHOWNOACTIVATE);
   }
  }
  Ok(())
 }
}

pub(super) fn run(locale: &str, next: impl Fn() -> Option<View>) -> Result<()> {
 if next().is_none() {
  return Ok(());
 }
 let mut targets = find();
 let window = Popup::new(targets.position()?)?;
 let mut renderer = None::<Renderer>;
 let mut scan = Instant::now();
 let mut last_notice = None;
 let mut presented = None;
 loop {
  let now = Instant::now();
  unsafe {
   let mut msg = MSG::default();
   while PeekMessageW(&mut msg, null_mut(), 0, 0, PM_REMOVE) != 0 {
    if msg.message == WM_QUIT {
     return Ok(());
    }
    DispatchMessageW(&msg);
   }
  }
  let Some(view) = next() else { return Ok(()) };
  if scan.elapsed() >= Duration::from_millis(500)
   && (targets.game.is_null() || unsafe { IsWindowVisible(targets.game) == 0 || IsIconic(targets.game) != 0 })
  {
   targets = find();
   scan = Instant::now();
  }
  let p = targets.position()?;
  let dpi = unsafe { GetDpiForWindow(window.0) }.max(96);
  if renderer.as_ref().is_none_or(|r| r.dpi != dpi) {
   renderer = Some(Renderer::localized(dpi, locale)?);
  }
  let r = renderer.as_mut().unwrap();
  // Retain static result pixels in the layered window without repainting.
  let notice = (view.progress == 1. && view.aim.is_none()).then_some((view.phase, p.x, p.y, dpi));
  if notice.is_none() || notice != last_notice {
   r.draw(view)?;
   let Some(current) = next() else { return Ok(()) };
   if current.phase != view.phase {
    continue;
   }
   window.present(p, r)?;
   if presented != Some(view.phase) {
    log::info!(target:"unvet.input","overlay presented phase={:?}",view.phase);
    presented = Some(view.phase);
   }
   last_notice = notice;
  }
  std::thread::sleep(Duration::from_millis(33).saturating_sub(now.elapsed()));
 }
}

#[cfg(test)]
#[path = "tests.rs"]
mod tests;
