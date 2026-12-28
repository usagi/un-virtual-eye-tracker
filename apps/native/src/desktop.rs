//! Internal UNUIT 2.0.0 desktop adapter backed by `unuit-canvas` (`expressive`)
//! and `unuit-text`. Keeps UNVET's `Raster`, `Ui`, `Screen`, and `View` contract
//! intact without retired `unuit-desktop` or `tiny-skia`.
use unuit::{
 Bounds,
 input::{Interaction, Regions},
 theme::Surface as ThemeSurface,
 widgets::{ButtonState, Paint, TextRole, surface},
};
use unuit_canvas::{Canvas, Fonts, Surface};
pub use unuit_canvas::PixelGrid;
use unuit_text::TextEngine;
#[allow(unused_imports)]
pub use unuit_text::{TextCache, TextError, TextMode, TextPlan, TextRows, TextSize, TextStyle};

/// CPU framebuffer + shaped text backend with direct `expressive` canvas access.
pub struct Raster {
 pixels: Vec<u32>,
 rgba_buf: Vec<u8>,
 width: u32,
 height: u32,
 canvas_fonts: Fonts,
 engine: TextEngine,
 pub(crate) plates: [crate::quick::Plate; 2],
 pub(crate) trails: [Vec<unuit_canvas::PolyPoint>; 3],
 pub overflows: usize,
 pub missing: usize,
}

impl Raster {
 pub fn new(width: u32, height: u32, scale: f32) -> Option<Self> {
  if width == 0 || height == 0 || !scale.is_finite() || scale <= 0. {
   return None;
  }
  let len = (width as usize).checked_mul(height as usize)?;
  Some(Self {
   pixels: vec![0; len],
   rgba_buf: Vec::new(),
   width,
   height,
   canvas_fonts: Fonts::empty(),
   engine: TextEngine::new(scale)?,
   plates: Default::default(),
   trails: Default::default(),
   overflows: 0,
   missing: 0,
  })
 }

 pub fn resize(&mut self, w: u32, h: u32, scale: f32) -> bool {
  if w == 0 || h == 0 || !scale.is_finite() || scale <= 0. {
   return false;
  }
  if w != self.width || h != self.height {
   let Some(len) = (w as usize).checked_mul(h as usize) else {
    return false;
   };
   self.pixels.resize(len, 0);
   self.width = w;
   self.height = h;
  }
  self.engine.set_scale(scale)
 }

 pub fn scale(&self) -> f32 {
  self.engine.scale()
 }

 pub(crate) fn size(&self) -> (usize, usize) {
  (self.width as usize, self.height as usize)
 }
 pub(crate) fn row(&mut self, cells: std::ops::Range<usize>) -> &mut [u32] {
  &mut self.pixels[cells]
 }

 pub fn begin(&mut self) {
  self.overflows = 0;
  self.missing = 0;
  self.pixels.fill(0);
 }

 /// Borrow packed top-down `0x00RRGGBB` pixels for zero-copy `softbuffer` output.
 pub fn u32_pixels(&self) -> &[u32] {
  &self.pixels
 }

 /// Convert the current framebuffer into straight RGBA bytes (used by tests and PNG export).
 pub fn rgba(&mut self) -> &[u8] {
  let needed = self.pixels.len() * 4;
  if self.rgba_buf.len() != needed {
   self.rgba_buf.resize(needed, 255);
  }
  for (dst, &px) in self.rgba_buf.as_chunks_mut::<4>().0.iter_mut().zip(&self.pixels) {
   dst[0] = ((px >> 16) & 0xff) as u8;
   dst[1] = ((px >> 8) & 0xff) as u8;
   dst[2] = (px & 0xff) as u8;
   dst[3] = 255;
  }
  &self.rgba_buf
 }

 /// Paint directly with `unuit_canvas::Canvas` (`expressive` gradients, polygons, polylines).
 pub fn canvas(&mut self, draw: impl FnOnce(&mut Canvas<'_>)) {
  let scale = self.engine.scale();
  if let Ok(mut cv) = Canvas::new(&mut self.pixels, self.width as usize, scale, &mut self.canvas_fonts) {
   draw(&mut cv);
  }
 }

 pub fn paint(&mut self, cmd: Paint<'_>) {
  match cmd {
   Paint::Text(b, role, s, c) => {
    self.typeset(role, s, None, Some((b, c)));
   },
   Paint::Dot(x, y, r, c) => self.canvas(|cv| cv.circle(x, y, r, c, 1., 0.)),
   Paint::Fill(b, r, c) => self.canvas(|cv| cv.rect(b, r, c, 0.)),
   Paint::Stroke(b, r, w, c) if w > 0. => self.canvas(|cv| cv.rect(b, r, c, w)),
   _ => {},
  }
 }

 /// `None` measures natural width. Pass the same positive width to `paragraph`.
 #[allow(dead_code)]
 pub fn measure(&mut self, role: TextRole, s: &str, wrap_width: Option<f32>) -> TextSize {
  self.typeset(role, s, wrap_width, None)
 }

 /// Top-aligned, clipped, word wrap with glyph fallback. Returns full content size.
 #[allow(dead_code)]
 pub fn paragraph(&mut self, b: Bounds, role: TextRole, s: &str, ink: u32) -> TextSize {
  self.typeset(role, s, Some(b.w), Some((b, ink)))
 }

 fn typeset(&mut self, role: TextRole, s: &str, wrap: Option<f32>, paint: Option<(Bounds, u32)>) -> TextSize {
  let size = self.engine.measure(role, s, wrap);
  let z = self.engine.scale();
  let width = size.width * z;
  let height = size.height * z;
  let align = if role == TextRole::Button { 0.5 } else { 0. };
  let Some((b, c)) = paint else { return size };
  if width > b.w * z + 0.5 || height > b.h * z + 0.5 {
   #[cfg(test)]
   eprintln!("text overflow {s:?} {width} {height} {b:?}");
   self.overflows += 1;
  }
  let mut blend = clipped_sink_u32(&mut self.pixels, self.width as i32, self.height as i32, b, b, z);
  let (dx, dy) = if wrap.is_some() {
   (0, 0)
  } else {
   (
    ((b.w * z - width).max(0.) * align).round() as i32,
    ((b.h * z - height) * 0.5).round() as i32,
   )
  };
  self.missing += self.engine.draw_current(c, |x, y, ink| blend(x + dx, y + dy, ink));
  size
 }

 pub fn prepare(&mut self, role: impl Into<TextStyle>, source: &str, mode: TextMode) -> Result<TextPlan, TextError> {
  self.engine.prepare(role, source, mode)
 }

 pub(crate) fn validate(&self, plan: &TextPlan) -> Result<(), TextError> {
  self.engine.validate(plan)
 }

 /// Top-left positioned, clipped to `b`. Reuses the shaped layout.
 pub fn paint_plan(&mut self, b: Bounds, plan: &TextPlan, color: u32) -> Result<(), TextError> {
  let z = self.scale();
  let mut blend = clipped_sink_u32(&mut self.pixels, self.width as i32, self.height as i32, b, b, z);
  self.engine.text_pixels(plan, color, |x, y, ink| blend(x, y, ink))?;
  if plan.size().width > b.w + 0.5 / z || plan.size().height > b.h + 0.5 / z {
   #[cfg(test)]
   eprintln!("plan overflow {:?} {b:?}", plan.size());
   self.overflows += 1;
  }
  self.missing += plan.missing_glyphs();
  Ok(())
 }

 /// Place the first visual line at `dest`'s top and clip to `dest` and `parent`.
 #[allow(dead_code)]
 pub fn paint_rows(&mut self, dest: Bounds, parent: Bounds, rows: TextRows<'_>, color: u32) -> Result<(), TextError> {
  let z = self.scale();
  let mut blend = clipped_sink_u32(&mut self.pixels, self.width as i32, self.height as i32, dest, parent, z);
  let dy = (((dest.y - rows.top()) * z).round() + (rows.top() * z).round() - (dest.y * z).round()) as i32;
  self.engine.row_pixels(rows, color, |x, y, ink| blend(x, y + dy, ink))?;
  if rows.width() > dest.w + 0.5 / z || rows.height() > dest.h + 0.5 / z {
   #[cfg(test)]
   eprintln!("row overflow {dest:?}");
   self.overflows += 1;
  }
  self.missing += rows.missing();
  Ok(())
 }
}

fn clipped_sink_u32(
 pixels: &mut [u32],
 w: i32,
 h: i32,
 b: Bounds,
 clip: Bounds,
 z: f32,
) -> impl FnMut(i32, i32, [u8; 4]) + '_ {
 let left = (b.x * z).round() as i32;
 let x0 = left.max((clip.x * z).round() as i32).max(0);
 let y0 = (b.y.max(clip.y) * z).round().max(0.) as i32;
 let top = (b.y * z).round() as i32;
 let right = ((b.right().min(clip.right()) * z).round() as i32).min(w);
 let bottom = ((b.bottom().min(clip.bottom()) * z).round() as i32).min(h);
 move |x, y, ink| {
  let (x, y) = (left + x, top + y);
  if x < x0 || x >= right || y < y0 || y >= bottom {
   return;
  }
  let a = ink[3] as u32;
  if a == 0 {
   return;
  }
  let idx = y as usize * w as usize + x as usize;
  let dst = pixels[idx];
  if a == 255 {
   pixels[idx] = ((ink[0] as u32) << 16) | ((ink[1] as u32) << 8) | ink[2] as u32;
   return;
  }
  let inv = 255 - a;
  let r = (a * ink[0] as u32 + inv * ((dst >> 16) & 255) + 127) / 255;
  let g = (a * ink[1] as u32 + inv * ((dst >> 8) & 255) + 127) / 255;
  let bl = (a * ink[2] as u32 + inv * (dst & 255) + 127) / 255;
  pixels[idx] = (r << 16) | (g << 8) | bl;
 }
}

pub trait View {
 type Id: Copy + Eq;
 fn view(&self, ui: &mut Ui<'_, Self::Id>);
 #[allow(dead_code)]
 fn activate(&mut self, id: Self::Id);
 fn refresh(&mut self, _now: std::time::Instant) -> bool {
  false
 }
 fn next_update(&self) -> Option<std::time::Instant> {
  None
 }
 fn escape(&mut self) -> bool {
  false
 }
 fn visibility(&mut self, _visible: bool) {}
 fn presented(&mut self, _at: std::time::Instant) {}
}

enum Target<'a> {
 Commands(&'a mut dyn FnMut(Paint<'_>)),
 Raster(&'a mut Raster, bool),
}

#[allow(dead_code)]
#[derive(Debug, PartialEq, Clone, Copy)]
pub enum ActionError {
 NoRaster,
 Layout(unuit::layout::LayoutError),
 Height { required: f32 },
}

pub struct Ui<'a, K> {
 pub grid: Option<PixelGrid>,
 input: &'a Interaction<K>,
 controls: &'a mut Vec<(K, Bounds)>,
 target: Target<'a>,
 pub bounds: Bounds,
}

impl<K: Copy + Eq> Ui<'_, K> {
 pub fn paint(&mut self, cmd: Paint<'_>) {
  match &mut self.target {
   Target::Commands(emit) => emit(cmd),
   Target::Raster(r, true) => r.paint(cmd),
   Target::Raster(_, false) => {},
  }
 }

 /// Execute expressive 2D canvas drawing only during an active raster pass.
 pub fn canvas(&mut self, draw: impl FnOnce(&mut Canvas<'_>)) {
  if let Target::Raster(r, true) = &mut self.target {
   r.canvas(draw);
  }
 }

 /// Access the backing `Raster` directly (used by the monitor viewport) during an active raster pass.
 pub fn with_raster(&mut self, draw: impl FnOnce(&mut Raster)) {
  if let Target::Raster(r, true) = &mut self.target {
   draw(r);
  }
 }

 pub fn scale(&self) -> Option<f32> {
  match &self.target {
   Target::Raster(r, _) => Some(r.scale()),
   Target::Commands(_) => None,
  }
 }

 pub fn prepare(&mut self, role: impl Into<TextStyle>, source: &str, mode: TextMode) -> Result<TextPlan, TextError> {
  match &mut self.target {
   Target::Raster(r, _) => r.prepare(role, source, mode),
   Target::Commands(_) => Err(TextError::NoRaster),
  }
 }

 pub fn paint_plan(&mut self, b: Bounds, plan: &TextPlan, ink: u32) -> Result<(), TextError> {
  match &mut self.target {
   Target::Raster(r, true) => r.paint_plan(b, plan, ink),
   Target::Raster(r, false) => r.validate(plan),
   Target::Commands(_) => Err(TextError::NoRaster),
  }
 }

 #[allow(dead_code)]
 pub fn paint_rows(&mut self, dest: Bounds, parent: Bounds, rows: TextRows<'_>, ink: u32) -> Result<(), TextError> {
  match &mut self.target {
   Target::Raster(r, true) => r.paint_rows(dest, parent, rows, ink),
   Target::Raster(r, false) => r.validate(rows.plan()),
   Target::Commands(_) => Err(TextError::NoRaster),
  }
 }

 #[allow(dead_code)]
 pub fn actions<const N: usize>(&mut self, gap: f32, items: [(Option<K>, &str, bool); N], s: ThemeSurface) -> Result<f32, ActionError> {
  use unuit::layout::{Flow, Track};
  let Target::Raster(r, _) = &mut self.target else {
   return Err(ActionError::NoRaster);
  };
  let plans = items.map(|(_, label, _)| {
   r.prepare(TextRole::Button, label, TextMode::Natural)
    .expect("natural width is unconstrained")
  });
  let widths = plans.each_ref().map(|p| Track::content(p.size().width.ceil() + 32.));
  let flow = Flow::fit(self.bounds.w, gap, gap, widths, |i, _| {
   ((plans[i].size().height.ceil() + 16.).max(40.), i)
  })
  .map_err(ActionError::Layout)?;
  if flow.height > self.bounds.h {
   return Err(ActionError::Height { required: flow.height });
  }
  flow.place(self.bounds.x, self.bounds.y, |b, &i| {
   let b = self.grid.map_or(b, |g| g.snap(b));
   let (id, label, primary) = items[i];
   let state = self.button_state(id, b, s);
   surface::button(b, 7., label, primary, state, s, |cmd| match cmd {
    Paint::Text(_, _, _, ink) => {
     let plan = &plans[i];
     let size = plan.size();
     let rect = b.local(
      ((b.w - size.width) * 0.5).floor(),
      ((b.h - size.height) * 0.5).floor(),
      size.width.ceil() + 2.,
      size.height.ceil() + 2.,
     );
     self
      .paint_plan(rect, plan, ink)
      .expect("the plans were just prepared on this raster");
    },
    other => self.paint(other),
   });
  });
  Ok(flow.height)
 }

 pub fn control(&mut self, id: K, b: Bounds) -> (ButtonState, bool) {
  debug_assert!(Regions(self.controls).get(id).is_none(), "two controls have the same ID");
  self.controls.push((id, b));
  (
   ButtonState::resolve(true, self.input.hot(id), self.input.pressed() == Some(id)),
   self.input.visible_focus() == Some(id),
  )
 }

 pub fn button(&mut self, b: Bounds, id: Option<K>, label: &str, primary: bool, s: ThemeSurface) {
  let b = self.grid.map_or(b, |g| g.snap(b));
  let state = self.button_state(id, b, s);
  surface::button(b, 7., label, primary, state, s, |cmd| self.paint(cmd));
 }

 fn button_state(&mut self, id: Option<K>, b: Bounds, s: ThemeSurface) -> ButtonState {
  let (state, focus) = id.map(|k| self.control(k, b)).unwrap_or((ButtonState::Disabled, false));
  if focus {
   surface::focus(b, 7., s, |cmd| self.paint(cmd));
  }
  state
 }
}

/// Embedded input router. Reconcile controls after a model change before the next input.
pub struct Screen<K> {
 grid: Option<PixelGrid>,
 input: Interaction<K>,
 controls: Vec<(K, Bounds)>,
 cursor: Option<(f32, f32)>,
}

impl<K> Default for Screen<K> {
 fn default() -> Self {
  Self {
   grid: None,
   input: Interaction::default(),
   controls: Vec::new(),
   cursor: None,
  }
 }
}

impl<K: Copy + Eq> Screen<K> {
 pub fn set_grid(&mut self, grid: Option<PixelGrid>) {
  if self.grid != grid {
   self.cancel();
   self.grid = grid;
  }
 }

 pub fn draw(&mut self, view: &impl View<Id = K>, bounds: Bounds, mut sink: impl FnMut(Paint<'_>)) {
  self.render(view, bounds, Target::Commands(&mut sink))
 }

 pub fn draw_on(&mut self, view: &impl View<Id = K>, bounds: Bounds, raster: &mut Raster) {
  self.set_grid(PixelGrid::new(raster.scale()));
  self.render(view, bounds, Target::Raster(raster, true))
 }

 pub fn layout_on(&mut self, view: &impl View<Id = K>, bounds: Bounds, raster: &mut Raster) {
  self.set_grid(PixelGrid::new(raster.scale()));
  self.render(view, bounds, Target::Raster(raster, false))
 }

 fn render(&mut self, view: &impl View<Id = K>, bounds: Bounds, mut target: Target<'_>) {
  self.controls.clear();
  view.view(&mut Ui {
   grid: self.grid,
   input: &self.input,
   controls: &mut self.controls,
   target: match &mut target {
    Target::Commands(sink) => Target::Commands(*sink),
    Target::Raster(r, draw) => Target::Raster(r, *draw),
   },
   bounds,
  });
  self.input.reconcile(Regions(&self.controls));
  self.input.hover(self.hit());
 }

 pub fn layout(&mut self, view: &impl View<Id = K>, bounds: Bounds) {
  self.draw(view, bounds, |_| {});
 }

 pub fn focus(&self) -> Option<K> {
  self.input.focus()
 }

 pub fn pointer(&mut self, pos: Option<(f32, f32)>) -> bool {
  self.cursor = pos;
  self.input.hover(self.hit())
 }

 fn hit(&self) -> Option<K> {
  self.cursor.and_then(|(x, y)| Regions(&self.controls).hit(x, y))
 }

 pub fn press(&mut self) {
  self.input.press(self.hit())
 }

 pub fn release(&mut self) -> Option<K> {
  self.input.release(self.hit())
 }

 pub fn cancel_press(&mut self) {
  self.input.cancel();
 }

 pub fn cancel(&mut self) {
  self.cancel_press();
  self.pointer(None);
 }

 pub fn focus_id(&mut self, id: K) -> bool {
  if Regions(&self.controls).get(id).is_none() {
   return false;
  }
  self.cancel_press();
  self.input.keyboard_focus(Some(id));
  true
 }

 pub fn tab(&mut self, back: bool) {
  self.input.keyboard_focus(Regions(&self.controls).step(self.focus(), back));
 }
}
