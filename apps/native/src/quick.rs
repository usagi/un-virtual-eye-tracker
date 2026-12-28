//! The background of the monitor, drawn once and copied afterwards, and shapes cut to its frame.
use crate::desktop::Raster;
use unuit::Bounds;
use unuit_canvas::{Canvas, PolyPoint, Surface};

#[derive(Clone, Copy, PartialEq)]
pub enum Layer {
 Panel,
 Horizon(u32),
}

/// A finished background, valid while everything that shaped it stays the same.
#[derive(Default)]
pub struct Plate {
 key: Option<(Layer, [usize; 4], [u32; 5], un_artdesign_theme::Theme, un_artdesign_theme::Richness)>,
 pixels: Vec<u32>,
}

impl Raster {
 /// Draw an opaque, unchanging background once and copy it afterwards.
 pub fn plate(&mut self, layer: Layer, b: Bounds, theme: un_artdesign_theme::Theme, richness: un_artdesign_theme::Richness, draw: impl FnOnce(&mut Self)) {
  let cells = self.cells(b, b);
  let [l, t, r, bottom] = cells;
  if l >= r || t >= bottom {
   return draw(self);
  }
  let (w, _) = self.size();
  let key = Some((layer, cells, [b.x, b.y, b.w, b.h, self.scale()].map(f32::to_bits), theme, richness));
  let slot = match layer { Layer::Panel => 0, Layer::Horizon(_) => 1 };
  let mut plate = std::mem::take(&mut self.plates[slot]);
  if plate.key == key {
   for (y, from) in (t..bottom).zip(plate.pixels.chunks_exact(r - l)) {
    self.row(y * w + l..y * w + r).copy_from_slice(from);
   }
  } else {
   draw(self);
   plate.pixels.clear();
   for y in t..bottom {
    plate.pixels.extend_from_slice(self.row(y * w + l..y * w + r));
   }
   plate.key = key;
  }
  self.plates[slot] = plate;
 }

 /// Pixel rectangle of `b` inside `clip`, rounded the way `Canvas` does.
 fn cells(&self, b: Bounds, clip: Bounds) -> [usize; 4] {
  let (w, h) = self.size();
  let edge = |p: f32| (p * self.scale()).round() as usize;
  let inner = [edge(clip.x).min(w), edge(clip.y).min(h), edge(clip.right()).min(w), edge(clip.bottom()).min(h)];
  [
   edge(b.x).min(w).max(inner[0]),
   edge(b.y).min(h).max(inner[1]),
   edge(b.right()).min(inner[2]),
   edge(b.bottom()).min(inner[3]),
  ]
 }

 pub fn polygon(&mut self, clip: Bounds, points: &[[f32; 2]], color: u32, alpha: f32) {
  self.within(clip, |c| c.polygon_alpha(points, color, alpha));
 }
 pub fn trail_additive(&mut self, clip: Bounds, points: &[PolyPoint], radius: f32, intensity: f32) {
  self.within(clip, |c| c.polyline_additive(points, radius, intensity, false));
 }
 pub fn trail_alpha(&mut self, clip: Bounds, points: &[PolyPoint], thickness: f32) {
  self.within(clip, |c| c.polyline_alpha(points, thickness, false));
 }
 fn within(&mut self, clip: Bounds, draw: impl FnOnce(&mut Canvas)) {
  self.canvas(|c| {
   // Only a frame without a size is refused, and nothing shows in that.
   let _ = c.clipped(clip, draw);
  });
 }
}

#[cfg(test)]
mod timing {
 use crate::*;
 use desktop::Raster;
 /// Run by hand: cargo test --release ... -- --ignored --nocapture monitor_cost
 #[test]
 #[ignore = "measurement"]
 fn monitor_cost() {
  let mut d = Desk::new(RuntimeState::new(&AppConfig::default(), PathBuf::from("unused.toml"), false));
  d.panel.live = true;
  for i in 0..48 {
   let t = i as f32 * 0.13;
   d.trail.push_back(cockpit::TrailSample { yaw: t.sin() * 0.4, pitch: (t * 2.).sin() * 0.1, head: Some([t.sin() * 0.5, 0.1]), eye: Some([t.cos() * 0.2, 0.]) });
  }
  d.panel.head = Some([12., 3.]);
  d.panel.eye = Some([-5., 0.]);
  let mut r = Raster::new(1500, 960, 1.5).unwrap();
  d.monitor(0., 0., &mut r);
  let start = Instant::now();
  for _ in 0..60 {
   d.monitor(0., 0., &mut r);
  }
  println!("monitor {:.2} ms", start.elapsed().as_secs_f32() * 1000. / 60.);
 }
}
