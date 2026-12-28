//! UNVET input host derived from unuit-desktop/window.rs.
// MIT License
//
// Copyright (c) 2026 usagi / USAGI.NETWORK
//
// Permission is hereby granted, free of charge, to any person obtaining a copy
// of this software and associated documentation files (the "Software"), to deal
// in the Software without restriction, including without limitation the rights
// to use, copy, modify, merge, publish, distribute, sublicense, and/or sell
// copies of the Software, and to permit persons to whom the Software is
// furnished to do so, subject to the following conditions:
//
// The above copyright notice and this permission notice shall be included in all
// copies or substantial portions of the Software.
//
// THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF ANY KIND, EXPRESS OR
// IMPLIED, INCLUDING BUT NOT LIMITED TO THE WARRANTIES OF MERCHANTABILITY,
// FITNESS FOR A PARTICULAR PURPOSE AND NONINFRINGEMENT. IN NO EVENT SHALL THE
// AUTHORS OR COPYRIGHT HOLDERS BE LIABLE FOR ANY CLAIM, DAMAGES OR OTHER
// LIABILITY, WHETHER IN AN ACTION OF CONTRACT, TORT OR OTHERWISE, ARISING FROM,
// OUT OF OR IN CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER DEALINGS IN THE
// SOFTWARE.
use super::{Desk, Key as Id};
use softbuffer::{Context, Surface};
use std::{error::Error, rc::Rc, time::Instant};
use crate::desktop::{Raster, Screen, View};
use winit::{
 application::ApplicationHandler,
 dpi::LogicalSize,
 event::{ElementState, MouseButton, WindowEvent},
 event_loop::{ActiveEventLoop, ControlFlow, EventLoop},
 keyboard::{Key, NamedKey},
 window::{Window, WindowId},
};

type Result<T> = std::result::Result<T, Box<dyn Error>>;
pub fn run(title: &str, size: (u32, u32), view: Desk) -> Result<()> {
 let events = EventLoop::new()?;
 // UNPM asks before it replaces the files. This takes the way of the close button.
 let close = events.create_proxy();
 un_packagemanager::on_close_request(move || {
  let _ = close.send_event(());
 })?;
 #[cfg(windows)]
 let hotkey = super::shortcut::Shortcut::new(&view.keys.current.labels[0]);
 let mut app = App {
  #[cfg(windows)]
  hotkey,
  clipboard: Default::default(),
  #[cfg(windows)]
  return_key: None,
  title,
  size,
  view,
  drag: None,
  x: 0.,
  pointer: None,
  selecting: false,
  screen: Screen::default(),
  output: None,
  mods: Default::default(),
  shift: false,
  hidden: false,
  occluded: false,
  layout_dirty: true,
  retained: None,
  error: None,
 };
 events.run_app(&mut app)?;
 if let Some(e) = app.error {
  return Err(e);
 }
 Ok(())
}
struct Output {
 window: Rc<Window>,
 surface: Surface<Rc<Window>, Rc<Window>>,
 raster: Raster,
}
struct App<'a> {
 clipboard: unuit_ui::SystemClipboard,
 #[cfg(windows)]
 hotkey: super::shortcut::Shortcut,
 #[cfg(windows)]
 return_key: Option<Id>,
 title: &'a str,
 size: (u32, u32),
 view: Desk,
 screen: Screen<Id>,
 drag: Option<usize>,
 x: f32,
 pointer: Option<(f32, f32)>,
 selecting: bool,
 output: Option<Output>,
 mods: winit::keyboard::ModifiersState,
 shift: bool,
 hidden: bool,
 occluded: bool,
 layout_dirty: bool,
 retained: Option<(u32, u32, f32)>,
 error: Option<Box<dyn Error>>,
}
impl App<'_> {
 fn open(&mut self, events: &ActiveEventLoop) -> Result<()> {
  let (w, h) = self.size;
  let size = LogicalSize::new(w, h);
  let attr = Window::default_attributes()
   .with_title(self.title)
   .with_inner_size(size)
   .with_min_inner_size(size);
  let window = Rc::new(events.create_window(attr)?);
  self.view.scheme(window.theme());
  let context = Context::new(window.clone())?;
  let surface = Surface::new(&context, window.clone())?;
  let raster = Raster::new(w, h, 1.).ok_or("invalid initial size")?;
  window.request_redraw();
  self.retained = None;
  self.output = Some(Output { window, surface, raster });
  self.layout_dirty = true;
  self.hidden = false;
  self.occluded = false;
  self.view.visibility(true);
  self.update();
  Ok(())
 }
 fn update(&mut self) {
  if self.hidden || self.output.is_none() {
   return;
  }

  if self.view.refresh(Instant::now()) {
   if !self.view.monitor_only {
    self.retained = None;
    self.layout_dirty = true;
   }
   if let Some(out) = &self.output {
    out.window.request_redraw();
   }
  }
 }
 fn visible(&mut self, visible: bool) {
  if self.hidden != visible {
   return;
  }
  self.retained = None;
  self.hidden = !visible;
  self.drag = None;
  self.screen.cancel();
  self.shift = false;
  self.layout_dirty = true;
  self.view.visibility(visible);
  if visible {
   self.update();
   if let Some(out) = &self.output {
    out.window.request_redraw();
   }
  }
 }
 fn draw(&mut self, _events: &ActiveEventLoop) -> Result<()> {
  let Some(out) = self.output.as_mut() else { return Ok(()) };
  if self.hidden {
   return Ok(());
  }
  let size = out.window.inner_size();
  let (Ok(w), Ok(h)) = (size.width.try_into(), size.height.try_into()) else {
   return Ok(());
  };
  let z = out.window.scale_factor() as f32;
  let r = &mut out.raster;
  if !r.resize(size.width, size.height, z) {
   return Err("raster resize failed".into());
  }
  let geometry = (size.width, size.height, z);
  if self.retained == Some(geometry) && self.view.monitor_only && !self.layout_dirty {
   let (x, y) = super::origin(size.width as f32 / z, size.height as f32 / z);
   self.view.monitor(x, y, r);
  } else {
   r.begin();
   self
    .screen
    .draw_on(&self.view, unuit::area(0., 0., size.width as f32 / z, size.height as f32 / z), r);
  }
  self.retained = Some(geometry);
  if !self.view.confirm_exit
   && let Some(e) = &self.view.setup.edit
   && let Some(p) = e.placement.borrow().as_ref()
  {
   out
    .window
    .set_ime_cursor_area(winit::dpi::LogicalPosition::new(p.anchor.0, p.anchor.1), LogicalSize::new(2, 30));
  }
  out.surface.resize(w, h)?;
  let mut buf = out.surface.buffer_mut()?;
  buf.copy_from_slice(r.u32_pixels());
  out.window.pre_present_notify();
  buf.present()?;
  self.view.presented(Instant::now());
  self.layout_dirty = false;
  Ok(())
 }
 fn dispatch(&mut self, events: &ActiveEventLoop, event: WindowEvent) -> Result<()> {
  let Some(out) = self.output.as_mut() else { return Ok(()) };
  if !matches!(event, WindowEvent::RedrawRequested) {
   self.retained = None;
  }
  let inspected = self.view.setup.detail.as_ref().map(|(id, _)| *id);
  let checking_update = self.view.setup.update.is_some();
  #[cfg(windows)]
  let confirming_exit = self.view.confirm_exit;
  let confirming_clear = self.view.setup.confirm_clear;
  let had_field = self.view.setup.edit.is_some() && !self.view.confirm_exit;
  let return_from = if self.view.confirm_exit {
   None
  } else if let Some(e) = &self.view.setup.edit {
   Some(e.opener)
  } else if self.view.setup.processes.is_some() {
   Some(Id::Setup(super::setup::Action::Processes))
  } else if self.view.setup.page.is_some() {
   self.view.setup.entry
  } else {
   None
  };
  let mut action = None;
  #[cfg(windows)]
  let editing = self.view.keys.draft.is_some();
  if self.hidden
   && !matches!(
    event,
    WindowEvent::Resized(_) | WindowEvent::Occluded(_) | WindowEvent::CloseRequested | WindowEvent::Destroyed
   )
  {
   return Ok(());
  }
  if self.layout_dirty
   && matches!(
    event,
    WindowEvent::MouseInput { .. } | WindowEvent::KeyboardInput { .. } | WindowEvent::CursorMoved { .. }
   )
  {
   let size = out.window.inner_size().to_logical::<f32>(out.window.scale_factor());
   self
    .screen
    .layout_on(&self.view, unuit::area(0., 0., size.width, size.height), &mut out.raster);
   self.layout_dirty = false;
  }
  match event {
   WindowEvent::Ime(ime) if had_field => {
    self.layout_dirty = true;
    let e = self.view.setup.edit.as_mut().unwrap();
    if e.field.ime(&ime).is_err() {
     e.error = true;
    }
   },
   WindowEvent::KeyboardInput {
    event,
    is_synthetic: false,
    ..
   } if had_field => {
    self.layout_dirty = true;
    let e = self.view.setup.edit.as_mut().unwrap();
    match e.field.keyboard(&event, self.mods, &mut self.clipboard) {
     Ok(unuit_ui::Reply::Submit) => action = Some(Id::Setup(super::setup::Action::Apply)),
     Ok(unuit_ui::Reply::Changed) => e.error = false,
     Ok(unuit_ui::Reply::Forward) if event.logical_key == Key::Named(NamedKey::Escape) && !event.repeat => {
      action = Some(Id::Setup(super::setup::Action::Back))
     },
     Err(_) => e.error = true,
     _ => {},
    }
   },
   WindowEvent::ThemeChanged(theme) => self.view.scheme(Some(theme)),
   // A repeated close request must never bypass the editor-only draft.
   WindowEvent::CloseRequested if self.view.confirm_exit => return Ok(un_packagemanager::decline_close()?),
   WindowEvent::CloseRequested => {
    #[cfg(windows)]
    let draft = self.view.keys.draft.as_ref().is_some_and(|m| m != &self.view.keys.current);
    #[cfg(not(windows))]
    let draft = false;
    if self.view.file.is_some() && (draft || had_field || self.view.dirty()) {
     if had_field {
      self.view.setup.edit.as_mut().unwrap().field.blur();
      out.window.set_ime_allowed(false);
     }
     self.view.confirm_exit = true;
     self.screen.cancel();
     self.drag = None;
     self.layout_dirty = true;
     out.window.request_redraw();
     un_packagemanager::decline_close()?;
     return Ok(());
    }
    events.exit();
    return Ok(());
   },
   WindowEvent::RedrawRequested => return self.draw(events),
   WindowEvent::Occluded(hidden) => {
    self.occluded = hidden;
    let size = out.window.inner_size();
    let visible = !hidden && size.width > 0 && size.height > 0 && out.window.is_minimized() != Some(true);
    self.visible(visible);
    return Ok(());
   },
   WindowEvent::Resized(size) => {
    let visible = !self.occluded && size.width > 0 && size.height > 0 && out.window.is_minimized() != Some(true);
    self.drag = None;
    self.screen.cancel();
    self.layout_dirty = true;
    if visible == self.hidden {
     self.visible(visible);
     return Ok(());
    }
   },
   WindowEvent::ScaleFactorChanged { .. } => {
    self.drag = None;
    self.screen.cancel();
    self.layout_dirty = true;
   },
   WindowEvent::Focused(false) => {
    if let Some(e) = &mut self.view.setup.edit {
     e.field.blur();
    }
    self.mods = Default::default();
    #[cfg(windows)]
    {
     self.view.keys.recording = None;
     self.view.keys.invalid = false;
    }
    self.drag = None;
    self.screen.cancel();
    self.selecting = false;
    self.shift = false;
   },
   WindowEvent::ModifiersChanged(m) => {
    self.mods = m.state();
    self.shift = m.state().shift_key();
    return Ok(());
   },
   WindowEvent::CursorMoved { position, .. } => {
    let p = position.to_logical::<f32>(out.window.scale_factor());
    let size = out.window.inner_size().to_logical::<f32>(out.window.scale_factor());
    self.x = p.x - super::origin(size.width, size.height).0;
    self.pointer = Some((p.x, p.y));
    if self.selecting && had_field {
     if let Some(e) = self.view.setup.edit.as_mut()
      && let Some(a) = e.placement.borrow().as_ref()
     {
      let _ = e.field.point(&a.plan, p.x - a.bounds.x, a.scroll, true);
     }
     out.window.request_redraw();
     return Ok(());
    }
    let changed = self.screen.pointer(Some((p.x, p.y)));
    if let Some(i) = self.drag {
     action = self.view.slider(i, self.x);
    }
    // A drag can span several pixels within one value. Repaint only on a value or hover change.
    if !changed && action.is_none() {
     return Ok(());
    }
   },
   WindowEvent::CursorLeft { .. } => {
    self.pointer = None;
    self.selecting = false;
    self.drag = None;
    self.screen.cancel()
   },
   WindowEvent::MouseInput {
    button: MouseButton::Left,
    state,
    ..
   } => {
    if state == ElementState::Pressed {
     if had_field
      && let Some((x, y)) = self.pointer
      && let Some(e) = self.view.setup.edit.as_mut()
      && let Some(a) = e.placement.borrow().as_ref()
      && (a.bounds.y - 12. ..=a.bounds.y + a.bounds.h + 12.).contains(&y)
      && (a.bounds.x - 12. ..=a.bounds.x + a.bounds.w + 12.).contains(&x)
     {
      self.selecting = e.field.point(&a.plan, x - a.bounds.x, a.scroll, self.shift).is_ok();
      self.screen.cancel_press();
      out.window.request_redraw();
      return Ok(());
     }
     self.screen.press();
     if let Some(Id::Range(i)) = self.screen.focus() {
      self.drag = Some(i);
      action = self.view.slider(i, self.x);
     }
    } else {
     self.drag = None;
     self.selecting = false;
     action = self.screen.release().filter(|k| !matches!(k, Id::Range(_)))
    }
   },
   #[cfg(windows)]
   WindowEvent::KeyboardInput {
    event,
    is_synthetic: false,
    ..
   } if event.state.is_pressed() && !self.view.confirm_exit && self.view.keys.recording.is_some() => {
    self.view.keys.record(&event, self.mods);
    self.layout_dirty = true;
   },
   WindowEvent::KeyboardInput {
    event,
    is_synthetic: false,
    ..
   } if event.state.is_pressed() => match event.logical_key {
    Key::Named(NamedKey::Tab) => {
     self.drag = None;
     self.screen.cancel_press();
     self.screen.tab(self.shift)
    },
    Key::Named(NamedKey::Escape) if !event.repeat => {
     self.drag = None;
     self.screen.cancel_press();
     self.layout_dirty |= self.view.escape();
    },
    Key::Named(NamedKey::Enter | NamedKey::Space) if !event.repeat => action = self.screen.focus(),
    Key::Named(NamedKey::F2) if !event.repeat => action = self.screen.focus().filter(|id| matches!(id, Id::Range(_))),
    Key::Named(key) => action = self.view.shortcut(self.screen.focus(), key, self.shift),
    Key::Character(ref c) if self.mods.control_key() && !event.repeat && !self.view.confirm_exit && c.eq_ignore_ascii_case("s") => {
     action = (self.view.file.is_some() && self.view.dirty()).then_some(Id::Save)
    },
    _ => return Ok(()),
   },
   _ => return Ok(()),
  }
  if action == Some(Id::Discard) && self.view.confirm_exit {
   events.exit();
   return Ok(());
  }
  if let Some(id) = action {
   self.view.activate(id);
   if self.view.relaunch.get() {
    events.exit();
    return Ok(());
   }
   self.layout_dirty = true;
  }
  // Both Escape and KeepEditing dismiss the prompt. Discard exits above.
  #[cfg(windows)]
  if confirming_exit && !self.view.confirm_exit {
   notify_close_cancelled();
  }
  let field = self.view.setup.edit.is_some() && !self.view.confirm_exit;
  if field != had_field {
   self.screen.cancel();
   self.drag = None;
   self.layout_dirty = true;
   out.window.set_ime_allowed(field);
   self.selecting = false;
  }
  if !self.view.confirm_exit
   && let Some(id) = return_from
  {
   let back = match id {
    Id::Range(_) | Id::Setup(super::setup::Action::Edit(_)) => !field,
    Id::Setup(super::setup::Action::Processes) => self.view.setup.processes.is_none(),
    _ => self.view.setup.page.is_none(),
   };
   if back {
    let size = out.window.inner_size().to_logical::<f32>(out.window.scale_factor());
    self
     .screen
     .layout_on(&self.view, unuit::area(0., 0., size.width, size.height), &mut out.raster);
    if !self.screen.focus_id(id) {
     self.screen.focus_id(Id::ToggleSettings);
    }
   }
  }
  // A review step must never give Enter to an external launch or destructive action.
  if !self.view.confirm_exit && self.view.setup.page.is_some() {
   use super::setup::Action as A;
   let w = &self.view.setup;
   let target = if inspected.is_none() && w.detail.is_some() {
    Some(A::Dismiss)
   } else if let Some(id) = inspected
    && w.detail.is_none()
   {
    Some(A::Inspect(id))
   } else if !checking_update && w.update.is_some() || !confirming_clear && w.confirm_clear {
    Some(A::Dismiss)
   } else if checking_update && w.update.is_none() && w.page == Some(super::setup::Tab::About) {
    Some(A::Update)
   } else if confirming_clear && !w.confirm_clear && w.page == Some(super::setup::Tab::History) {
    Some(if w.history.is_empty() {
     A::Open(super::setup::Tab::History)
    } else {
     A::Clear
    })
   } else {
    None
   };
   if let Some(id) = target {
    let size = out.window.inner_size().to_logical::<f32>(out.window.scale_factor());
    self
     .screen
     .layout_on(&self.view, unuit::area(0., 0., size.width, size.height), &mut out.raster);
    self.screen.focus_id(Id::Setup(id));
   }
  }
  #[cfg(windows)]
  {
   use super::bindings::Edit;
   let target = match action {
    Some(id @ Id::Edit(Edit::Cap(i))) => {
     self.return_key = Some(id);
     Some(Id::Edit(Edit::Record(i)))
    },
    Some(id @ Id::Edit(Edit::Open)) => {
     self.return_key = Some(id);
     None
    },
    _ if editing && self.view.keys.draft.is_none() => self.return_key.take(),
    _ => None,
   };
   if let Some(id) = target {
    let size = out.window.inner_size().to_logical::<f32>(out.window.scale_factor());
    self
     .screen
     .layout_on(&self.view, unuit::area(0., 0., size.width, size.height), &mut out.raster);
    focus_key(&mut self.screen, id);
   }
  }
  if !self.hidden {
   out.window.request_redraw()
  }
  Ok(())
 }
}
impl ApplicationHandler for App<'_> {
 fn resumed(&mut self, e: &ActiveEventLoop) {
  if self.output.is_none()
   && let Err(err) = self.open(e)
  {
   self.error = Some(err);
   e.exit()
  }
 }
 fn suspended(&mut self, _: &ActiveEventLoop) {
  self.visible(false);
  self.output = None;
  self.drag = None;
  self.screen.cancel();
 }
 fn user_event(&mut self, e: &ActiveEventLoop, _: ()) {
  if let Err(err) = self.dispatch(e, WindowEvent::CloseRequested) {
   self.error = Some(err);
   e.exit();
  }
 }
 fn window_event(&mut self, e: &ActiveEventLoop, id: WindowId, event: WindowEvent) {
  if self.output.as_ref().is_some_and(|o| o.window.id() == id)
   && let Err(err) = self.dispatch(e, event)
  {
   self.error = Some(err);
   e.exit();
  }
 }
 fn about_to_wait(&mut self, e: &ActiveEventLoop) {
  #[cfg(windows)]
  if self.hotkey.poll(&mut self.view) {
   self.retained = None;
   self.layout_dirty = true;
   if !self.hidden
    && let Some(out) = &self.output
   {
    out.window.request_redraw();
   }
  }
  let mut next = None;
  if !self.hidden && self.output.is_some() {
   if self.view.next_update().is_some_and(|t| t <= Instant::now()) {
    self.update();
   }
   next = self.view.next_update();
  }
  #[cfg(windows)]
  if let Some(due) = self.hotkey.deadline() {
   next = Some(next.map_or(due, |t| t.min(due)));
  }
  e.set_control_flow(next.map_or(ControlFlow::Wait, ControlFlow::WaitUntil));
 }
}

#[cfg(windows)]
pub(super) fn focus_key(screen: &mut Screen<Id>, target: Id) {
 screen.focus_id(target);
}

/// UNPM owns the event only while it waits for this instance to close.
/// A signal can only cancel an update, never approve it.
#[cfg(windows)]
fn notify_close_cancelled() {
 use windows_sys::Win32::{
  Foundation::{CloseHandle, ERROR_FILE_NOT_FOUND, GetLastError},
  System::Threading::{EVENT_MODIFY_STATE, OpenEventW, SetEvent},
 };
 let name = format!(r"Local\UNPM.CancelClose.v1.{}", std::process::id());
 let wide: Vec<_> = name.encode_utf16().chain([0]).collect();
 // SAFETY: the name stays NUL-terminated and live. Only close a valid owned handle.
 unsafe {
  let event = OpenEventW(EVENT_MODIFY_STATE, 0, wide.as_ptr());
  if event.is_null() {
   let error = GetLastError();
   if error != ERROR_FILE_NOT_FOUND {
    log::warn!("UNPM cancel event unavailable: {error}");
   }
   return;
  }
  if SetEvent(event) == 0 {
   log::warn!("UNPM cancel notification failed: {}", GetLastError());
  }
  CloseHandle(event);
 }
}

#[cfg(windows)]
#[test]
fn cancel_signal_is_local_to_the_waiting_process() {
 use windows_sys::Win32::{
  Foundation::{CloseHandle, WAIT_OBJECT_0, WAIT_TIMEOUT},
  System::Threading::{CreateEventW, WaitForSingleObject},
 };
 let name = format!(r"Local\UNPM.CancelClose.v1.{}", std::process::id());
 let wide: Vec<_> = name.encode_utf16().chain([0]).collect();
 // SAFETY: the event is local to this test process and the buffer includes a trailing NUL.
 unsafe {
  let handle = CreateEventW(std::ptr::null(), 1, 0, wide.as_ptr());
  assert!(!handle.is_null());
  let before = WaitForSingleObject(handle, 0);
  notify_close_cancelled();
  let after = WaitForSingleObject(handle, 0);
  CloseHandle(handle);
  assert_eq!((before, after), (WAIT_TIMEOUT, WAIT_OBJECT_0));
 }
 // Ordinary exit prompts have no waiting manager.
 notify_close_cancelled();
}
