use super::*;
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct TrailSample {
 pub yaw: f32,
 pub pitch: f32,
 pub head: Option<[f32; 2]>,
 pub eye: Option<[f32; 2]>,
}
#[derive(Clone, Copy, Debug)]
pub(super) struct Palette {
 pub is_dark: bool,
 pub richness: Richness,
 pub s: unuit::theme::Surface,
 pub atmo: un_artdesign_theme::Atmosphere,
 pub gold_key: un_artdesign_theme::GoldKey,
 pub dialog: un_artdesign_theme::DialogCraft,
 pub bg: u32,
 pub card: u32,
 pub card_border: u32,
 pub edge_highlight: u32,
 pub line: u32,
 pub status_bg: u32,
 pub text: u32,
 pub soft: u32,
 pub gold: u32,
 pub blue: u32,
 pub mint: u32,
}
pub(super) fn palette(theme: Theme, richness: Richness) -> Palette {
 let s = theme.base();
 let is_dark = theme != Theme::MidnightSun;
 let atmo = theme.atmosphere();
 let gold_key = theme.gold_key();
 let craft = theme.craft();
 let dialog = theme.dialog();
 let bg = if richness == Richness::UnRich { atmo.base } else { s.surface };
 let panel_pct = match richness {
  Richness::UnSimple => 92,
  _ => ((craft.panel_alpha as u32) * 100) / 255,
 };
 let card = controls::mix(bg, craft.panel, panel_pct);
 let card_border = if richness == Richness::UnSimple {
  controls::mix(bg, craft.edge, 75)
 } else {
  craft.edge
 };
 let line = controls::mix(card, craft.edge, 70);
 let status_bg = controls::mix(card, s.text, if is_dark { 8 } else { 5 });
 let gold = if is_dark { theme.gold() } else { craft.selection_bar };
 let blue = if is_dark { controls::mix(atmo.glow_a, s.text, 34) } else { 0x1655a8 };
 let mint = if is_dark { 0x76eed6 } else { 0x0b7261 };
 let soft = if is_dark { s.secondary } else { controls::mix(s.secondary, s.text, 16) };
 Palette {
  is_dark,
  richness,
  s,
  atmo,
  gold_key,
  dialog,
  bg,
  card,
  card_border,
  edge_highlight: craft.edge_highlight,
  line,
  status_bg,
  text: s.text,
  soft,
  gold,
  blue,
  mint,
 }
}
pub(super) fn paint_backdrop(ui: &mut Ui<Key>, bounds: unuit::Bounds, x: f32, y: f32, pal: &Palette) {
 ui.paint(Fill(bounds, 0., pal.bg));
 if pal.richness == Richness::UnSimple {
  return;
 }
 use unuit_canvas::Surface;
 let rich = pal.richness == Richness::UnRich;
 let top_a = if rich { 0.24 } else { 0.13 };
 let side_a = if rich { 0.16 } else { 0.08 };
 // Keep the region behind the monitor card (x: 22..552, y: 141..498) pure pal.bg
 // so partial monitor refreshes match full redraws byte-for-byte at every DPI scale.
 let top_h = (y + 136.).max(0.).min(bounds.h);
 let right_x = (x + 560.).min(bounds.right());
 ui.canvas(|c| {
  if top_h > 0. {
   let top_rect = area(bounds.x, bounds.y, bounds.w, top_h);
   let _ = c.clipped(top_rect, |c| {
    c.radial_gradient(x + 210., y - 10., 460., 185., pal.atmo.glow_a, top_a, pal.bg, 0.);
    c.radial_gradient(x + 840., y + 20., 360., 165., pal.atmo.glow_b, top_a * 0.78, pal.bg, 0.);
   });
  }
  if right_x < bounds.right() && top_h < bounds.h {
   let right_rect = area(right_x, bounds.y + top_h, bounds.right() - right_x, bounds.h - top_h);
   let _ = c.clipped(right_rect, |c| {
    c.radial_gradient(
     x + bounds.w * 0.96,
     y + bounds.h * 0.72,
     420.,
     340.,
     pal.atmo.glow_b,
     side_a,
     pal.bg,
     0.,
    );
   });
  }
 });
}
pub(super) fn card_radii(base: f32, focal: bool, richness: Richness) -> [f32; 4] {
 if focal && richness != Richness::UnSimple {
  [6., 24., 6., 6.]
 } else {
  [base; 4]
 }
}
pub(super) fn paint_card_chrome_raster(
 r: &mut crate::desktop::Raster,
 rect: unuit::Bounds,
 radii: [f32; 4],
 pal: &Palette,
 with_glow: bool,
) {
 let rich = pal.richness == Richness::UnRich;
 let simple = pal.richness == Richness::UnSimple;
 let alpha = if simple {
  1.
 } else if rich {
  0.76
 } else {
  0.86
 };
 r.canvas(|c| {
  if with_glow && !simple {
   c.glow_radii(rect, radii, 6.0, pal.atmo.glow_a, if rich { 0.14 } else { 0.08 });
  }
  c.rect_radii_alpha(rect, radii, pal.card, alpha, 0.);
  if !simple {
   c.rect_radii_gradient(
    rect,
    radii,
    pal.edge_highlight,
    pal.card,
    45.,
    if rich { 0.08 } else { 0.04 },
   );
  }
  c.rect_radii_alpha(rect, radii, pal.card_border, 1., 1.);
  if !simple {
   let left_inset = (radii[0] + 2.).min(rect.w * 0.25);
   let right_inset = (radii[1] + 2.).min(rect.w * 0.25);
   c.rect_radii_alpha(
    rect.local(left_inset, 1., (rect.w - left_inset - right_inset).max(0.), 1.),
    [0.; 4],
    pal.edge_highlight,
    0.58,
    0.,
   );
   // Top-left gold registration bar.
   c.rect_radii_alpha(rect.local(18., 1., 38., 3.), [1.5; 4], pal.gold, 1., 0.);
  }
  if rich && rect.w >= 180. {
   // Architectural 110° rim hatch strictly in top 6px rim, avoiding the TR corner curve.
   let hatch_end = rect.x + rect.w - (radii[1] + 8.).max(26.);
   let hatch_start = (hatch_end - 62.).max(rect.x + 68.);
   let mut bx = hatch_start;
   while bx <= hatch_end {
    c.line(bx, rect.y + 1.5, bx - 2.2, rect.y + 7.0, 1.0, pal.atmo.hatch, 0.34);
    bx += 6.5;
   }
  }
 });
}
fn draw_star_canvas(c: &mut unuit_canvas::Canvas<'_>, cx: f32, cy: f32, r: f32, color: u32) {
 let inner = r * 0.28;
 let pts = [
  [cx, cy - r],
  [cx + inner, cy - inner],
  [cx + r, cy],
  [cx + inner, cy + inner],
  [cx, cy + r],
  [cx - inner, cy + inner],
  [cx - r, cy],
  [cx - inner, cy - inner],
 ];
 c.polygon_alpha(&pts, color, 1.);
}
fn draw_theme_icon(cx: f32, cy: f32, theme: Theme, color: u32, bg: u32, emit: &mut impl FnMut(unuit::widgets::Paint<'_>)) {
 match theme {
  Theme::AnnularEclipse => {
   emit(Dot(cx, cy, 6.2, color));
   emit(Dot(cx, cy, 4.1, bg));
  },
  Theme::LunarEclipse => {
   emit(Dot(cx, cy, 5.8, color));
   emit(Dot(cx + 2.4, cy - 1.6, 4.6, bg));
  },
  Theme::MidnightSun => {
   emit(Dot(cx, cy, 3.3, color));
   for i in 0..8 {
    let ang = i as f32 * std::f32::consts::FRAC_PI_4;
    emit(Dot(cx + ang.cos() * 5.6, cy + ang.sin() * 5.6, 0.95, color));
   }
  },
 }
}
fn draw_globe_icon(cx: f32, cy: f32, r: f32, color: u32, bg: u32, emit: &mut impl FnMut(unuit::widgets::Paint<'_>)) {
 emit(Dot(cx, cy, r, color));
 emit(Dot(cx, cy, r - 1.2, bg));
 emit(Fill(area(cx - r + 1.2, cy - 0.55, (r - 1.2) * 2., 1.1), 0., color));
 emit(Fill(area(cx - 0.55, cy - r + 1.2, 1.1, (r - 1.2) * 2.), 0., color));
 emit(Stroke(area(cx - r * 0.45, cy - r + 1., r * 0.9, (r - 1.) * 2.), r * 0.45, 1., color));
}
fn draw_chevron_down(cx: f32, cy: f32, color: u32, emit: &mut impl FnMut(unuit::widgets::Paint<'_>)) {
 for i in 0..5 {
  let d = i as f32 * 0.85;
  emit(Dot(cx - 3.4 + d, cy - 1.5 + d, 0.85, color));
  emit(Dot(cx + 3.4 - d, cy - 1.5 + d, 0.85, color));
 }
}
fn draw_status_pill(
 rect: unuit::Bounds,
 dot: u32,
 label: &str,
 pal: &Palette,
 emit: &mut impl FnMut(unuit::widgets::Paint<'_>),
) {
 let r = (rect.h * 0.5).min(15.);
 emit(Fill(rect, r, pal.status_bg));
 emit(Stroke(rect, r, 1., pal.card_border));
 emit(Dot(rect.x + 13., rect.center().1, 5.2, controls::mix(pal.status_bg, dot, 32)));
 emit(Dot(rect.x + 13., rect.center().1, 3.2, dot));
 emit(Text(
  area(rect.x + 22., rect.y - 1., (rect.w - 28.).max(0.), rect.h + 2.),
  Status,
  label,
  pal.text,
 ));
}

const NAMES: [M; 13] = [
 M::HeadStart,
 M::LeadStart,
 M::Sensitivity,
 M::UpDead,
 M::Hold,
 M::ReleaseAngle,
 M::DownDead,
 M::LeftStart,
 M::RightStart,
 M::LeftGain,
 M::RightGain,
 M::UpGain,
 M::DownGain,
];
// Range IDs after the driving controls belong to the four standard gains.
pub(super) const GAIN: usize = NAMES.len();
const PRESETS: [[u8; 4]; 5] = [
 [100, 100, 0, 0],
 [55, 75, 45, 25],
 [30, 60, 70, 40],
 [15, 30, 85, 70],
 [0, 0, 100, 100],
];
fn gains(b: Blend) -> [f32; 4] {
 [b.head_yaw, b.head_pitch, b.eye_yaw, b.eye_pitch].map(|v| v * 100.)
}
fn standard_change(mut b: Blend, k: Key) -> Option<Blend> {
 match k {
  Key::Preset(i) => {
   [b.head_yaw, b.head_pitch, b.eye_yaw, b.eye_pitch] = PRESETS.get(i)?.map(|v| f32::from(v) / 100.);
  },
  Key::Flip(i) => {
   let axis = [
    &mut b.invert_head_yaw,
    &mut b.invert_head_pitch,
    &mut b.invert_eye_yaw,
    &mut b.invert_eye_pitch,
   ]
   .into_iter()
   .nth(i)?;
   *axis = !*axis;
  },
  Key::ClearFlips => {
   b.invert_head_yaw = false;
   b.invert_head_pitch = false;
   b.invert_eye_yaw = false;
   b.invert_eye_pitch = false;
  },
  Key::Step(i, delta) => {
   let gain = [&mut b.head_yaw, &mut b.head_pitch, &mut b.eye_yaw, &mut b.eye_pitch]
    .into_iter()
    .nth(i.checked_sub(GAIN)?)?;
   *gain = ((*gain * 100.).round() + delta as f32).clamp(0., 200.) / 100.;
  },
  _ => return None,
 }
 Some(b)
}
fn values(d: Driving) -> [f32; 13] {
 [
  d.start_deg,
  d.early_deg,
  d.sensitivity * 100.,
  d.vertical_deg,
  d.hold * 100.,
  d.release_deg,
  d.down(),
  d.start_deg,
  d.start(1.),
  d.sensitivity * 100.,
  d.gain(1.) * 100.,
  d.pitch_gain(1.) * 100.,
  d.pitch_gain(-1.) * 100.,
 ]
}
impl Panel {
 pub(super) fn turning(&self) -> bool {
  matches!(self.phase, Some(DrivingPhase::Turning | DrivingPhase::Holding))
 }
}
impl Desk {
 pub(super) fn change(&self, k: Key) -> Option<Blend> {
  let p = &self.panel;
  if p.stage.is_some() {
   return None;
  }
  let mut b = p.blend;
  let mut d = b.driving.unwrap_or_default();
  match k {
   Key::Mode(on) if !p.turning() && on != d.enabled => d.enabled = on,
   Key::Restore if !p.turning() => {
    b = self.original;
    return (b != p.blend).then_some(b);
   },
   _ if !d.enabled => {
    let next = standard_change(b, k)?;
    return (next != b && next.valid()).then_some(next);
   },
   Key::Reset if !p.turning() && d.enabled => {
    let defaults = Driving::default();
    match self.page {
     Page::Basic => {
      if d.right_start_deg.is_none() {
       d.start_deg = defaults.start_deg.max(d.early_deg);
      }
      if d.right_sensitivity.is_none() {
       d.sensitivity = defaults.sensitivity;
      }
      d.hold = defaults.hold;
     },
     Page::Detail => {
      d.gaze_assist = defaults.gaze_assist;
      d.early_deg = defaults.early_deg.min(d.start_deg).min(d.start(1.));
      d.release_deg = defaults.release_deg;
     },
     Page::Horizontal => {
      d.start_deg = defaults.start_deg.max(d.early_deg);
      d.right_start_deg = None;
      d.sensitivity = defaults.sensitivity;
      d.right_sensitivity = None;
     },
     Page::Vertical => {
      d.up_sensitivity = None;
      d.down_sensitivity = None;
      d.vertical_deg = defaults.vertical_deg;
      d.down_deg = None;
     },
     Page::Settings | Page::Connection => return None,
    }
   },
   Key::Assist if !p.turning() && d.enabled => d.gaze_assist = !d.gaze_assist,
   Key::Step(i, delta) if d.enabled => {
    if p.turning() && !matches!(i, 2..=4 | 6 | 9..=12) {
     return None;
    }
    let mut v = values(d).get(i)?.round() + delta as f32;
    if delta.abs() == 10 && matches!(i, 2 | 4 | 9..=12) {
     v = match i {
      2 | 9..=12 => v.clamp(50., 200.),
      4 => v.clamp(0., 100.),
      _ => return None,
     };
    }
    match i {
     0 if d.right_start_deg.is_none() => {
      d.start_deg = v;
      if !d.gaze_assist {
       d.early_deg = d.early_deg.min(v);
      }
     },
     1 if d.gaze_assist => d.early_deg = v,
     2 if d.right_sensitivity.is_none() => d.sensitivity = v / 100.,
     7 | 8 => {
      let right = if i == 8 { v } else { d.start(1.) };
      if i == 7 {
       d.start_deg = v;
      }
      d.right_start_deg = (right != d.start_deg).then_some(right);
     },
     9 | 10 => {
      let right = if i == 10 { v / 100. } else { d.gain(1.) };
      if i == 9 {
       d.sensitivity = v / 100.;
      }
      d.right_sensitivity = (right != d.sensitivity).then_some(right);
     },
     11 => d.up_sensitivity = (v != 100.).then_some(v / 100.),
     12 => d.down_sensitivity = (v != 100.).then_some(v / 100.),
     3 | 6 => {
      let down = if i == 6 { v } else { d.down() };
      if i == 3 {
       d.vertical_deg = v;
      }
      d.down_deg = (down != d.vertical_deg).then_some(down);
     },
     4 => d.hold = v / 100.,
     5 if d.hold > 0. => d.release_deg = v,
     _ => return None,
    }
   },
   _ => return None,
  }
  b.driving = Some(d);
  (b != p.blend && b.valid()).then_some(b)
 }

 // This view has no hit targets. The host can refresh it without rebuilding the form.
 pub(super) fn monitor(&self, x: f32, y: f32, r: &mut crate::desktop::Raster) {
  use unuit_canvas::{PolyPoint, Surface};
  let p = &self.panel;
  let theme = self.style.theme.resolve_daily(self.os, None);
  let pal = palette(theme, self.style.richness);
  let (text_color, soft, line, card, gold, blue, mint) =
   (pal.text, pal.soft, pal.line, pal.card, pal.gold, pal.blue, pal.mint);
  let b = |l, t, w, h| area(x + l, y + t, w, h);
  let tr = |v| self.msg(v);
  macro_rules! text {
   ($l:expr,$t:expr,$w:expr,$role:expr,$v:expr,$col:expr) => {
    r.paint(Text(b($l, $t, $w, 32.), $role, $v, $col))
   };
  }
  // Restore the uniform background around antialiased corners before each pass.
  r.plate(crate::quick::Layer::Panel, b(22., 141., 530., 357.), theme, pal.richness, |r| {
   r.paint(Fill(b(22., 141., 530., 357.), 0., pal.bg));
   paint_card_chrome_raster(r, b(24., 143., 526., 353.), card_radii(16., true, pal.richness), &pal, false);
  });
  text!(44., 155., 178., Label, tr(M::Monitor), text_color);
  let phase = match p.phase {
   Some(DrivingPhase::Primed) => tr(M::EyeLead),
   Some(DrivingPhase::Turning) => tr(M::Turning),
   Some(DrivingPhase::Holding) => tr(M::Holding),
   Some(DrivingPhase::Center) => tr(M::Center),
   None if p.paused => tr(M::Paused),
   None if p.head.is_none() && p.eye.is_some() => tr(M::NoHead),
   None if p.live => tr(M::Combined),
   None => tr(M::NoInput),
  };
  if self.returned_until.is_some() {
   text!(
    264.,
    155.,
    122.,
    Label,
    if p.yaw.abs() <= 2 { tr(M::Centered) } else { tr(M::Returning) },
    gold
   );
  }
  draw_status_pill(
   b(394., 157., 138., 28.),
   if p.live { mint } else { soft },
   phase,
   &pal,
   &mut |cmd| r.paint(cmd),
  );
  // The horizon moves against the output. The reticle stays on the physical display.
  let yaw = if p.live { p.yaw.clamp(-100, 100) as f32 / 100. } else { 0. };
  let pitch = if p.live { p.pitch.clamp(-100, 100) as f32 / 100. } else { 0. };
  let cx = 287. - yaw * 191.;
  let horizon = 272. + pitch * 40.;
  // Dark themes use a luminous night observatory; Midnight Sun uses crisp Arctic daylight (no purple).
  let (
   vp_base,
   sky_top,
   sky_bot,
   ridge_col,
   ground_col,
   road_col,
   road_edge,
   bezel_outer,
   bezel_top,
   hud_mint,
   hud_gold,
   hud_blue,
   hud_tick,
   hud_center,
  ) = if pal.is_dark {
   let vp_base = controls::mix(pal.atmo.base, 0x000000, 32);
   (
    vp_base,
    controls::mix(vp_base, pal.atmo.glow_a, 14),
    controls::mix(vp_base, pal.atmo.glow_b, 20),
    controls::mix(vp_base, pal.atmo.glow_a, 24),
    controls::mix(vp_base, 0x000000, 20),
    controls::mix(controls::mix(vp_base, 0x000000, 20), 0xffffff, 14),
    controls::mix(pal.atmo.glow_a, 0xffffff, 35),
    controls::mix(vp_base, 0x000000, 38),
    controls::mix(pal.atmo.header_hairline, pal.edge_highlight, 45),
    0x76eed6,
    gold,
    blue,
    0xb4c2dd,
    0xf1f4fe,
   )
  } else {
   (
    0xdce9f5,
    0x9bc0e6,
    0xf7ecd8,
    0x7d97b5,
    0xcfd3cf,
    0x535e6e,
    0xf9f7f1,
    controls::mix(pal.card_border, 0x4b586b, 38),
    0xffffff,
    0x088c79,
    0xc77d12,
    0x1b63c6,
    0x2b3e57,
    0xfffdf8,
   )
  };
  let map_pt = |yn: f32, pn: f32| {
   (
    x + (287. + yn.clamp(-1., 1.) * 205.).clamp(54., 508.),
    y + (272. - pn.clamp(-1., 1.) * 54.).clamp(206., 338.),
   )
  };
  let vp_inner = b(46., 197., 482., 151.);
  let simple = pal.richness == Richness::UnSimple;
  // Horizontal turns change the road and markers, but not the sky or ridge.
  r.plate(crate::quick::Layer::Horizon(horizon.to_bits()), b(42., 193., 490., 159.), theme, pal.richness, |r| {
   r.canvas(|c| {
    c.rect_radii_alpha(b(44., 195., 486., 155.), [8.; 4], vp_base, 1., 0.);
    let _ = c.clipped(vp_inner, |c| {
     // 1-call smooth vertical sky gradient.
     c.rect_radii_gradient(
      b(46., 197., 482., (horizon - 197.).max(1.)),
      [0.; 4],
      sky_top,
      sky_bot,
      90.,
      1.,
     );
    });
   });
   // Smooth anti-aliased mountain ridge silhouette polygon.
   let mut ridge = [[0.; 2]; 63];
   ridge[0] = [x + 46., y + horizon + 2.];
   for i in 0..=60 {
    let j = i as f32 * 2.;
    let h = 12. + (j * 0.09).sin() * 7. + (j * 0.22).cos() * 4.;
    ridge[i + 1] = [x + 46. + (i as f32 / 60.) * 482., y + horizon - h];
   }
   ridge[62] = [x + 528., y + horizon + 2.];
   r.polygon(vp_inner, &ridge, ridge_col, 1.);
   r.canvas(|c| {
    let _ = c.clipped(vp_inner, |c| {
     // Ground plane.
     c.rect_radii_alpha(b(46., horizon, 482., (348. - horizon).max(1.)), [0.; 4], ground_col, 1., 0.);
    });
   });
  });
  // Perspective road trapezoid polygon + anti-aliased lane edges.
  let road_h = (348. - horizon).max(0.);
  let top_half = 9.;
  let bot_half = 9. + road_h * 1.7;
  if road_h > 0. {
   let road_poly = [
    [x + cx - top_half, y + horizon],
    [x + cx + top_half, y + horizon],
    [x + cx + bot_half, y + 348.],
    [x + cx - bot_half, y + 348.],
   ];
   r.polygon(vp_inner, &road_poly, road_col, 1.);
  }
  r.canvas(|c| {
   let _ = c.clipped(vp_inner, |c| {
    if road_h > 0. {
     c.line(x + cx - top_half, y + horizon, x + cx - bot_half, y + 348., 1.8, road_edge, 0.92);
     c.line(x + cx + top_half, y + horizon, x + cx + bot_half, y + 348., 1.8, road_edge, 0.92);
     for &(a0, a1) in &[(4., 7.), (13., 20.), (32., 47.), (68., 97.)] {
      let y0 = horizon + a0;
      let y1 = (horizon + a1).min(348.);
      if y0 < 348. {
       c.line(x + cx, y + y0, x + cx, y + y1, 2.2, hud_center, 0.85);
      }
     }
    }
    // Top Yaw compass scale.
    for i in 0..=20 {
     let h = if i % 5 == 0 { 11. } else { 5. };
     c.rect_radii_alpha(b(67. + i as f32 * 22., 205., 1., h), [0.; 4], hud_tick, 0.82, 0.);
    }
    // Right-edge Pitch vertical scale.
    for i in 0..=8 {
     let py = 216. + i as f32 * 14.;
     let w = if i == 4 { 11. } else if i % 2 == 0 { 7. } else { 4. };
     c.rect_radii_alpha(b(522. - w, py, w, 1.), [0.; 4], hud_tick, 0.82, 0.);
    }
   });
  });
  // Reuse the same three point buffers for the viewport and the three waveform wells.
  let mut trails = std::mem::take(&mut r.trails);
  for points in &mut trails {
   points.clear();
  }
  // Dark mode uses true additive optical bloom; Midnight Sun uses a luminous daylight ribbon.
  if p.live {
   let yaw_dot = (x + 287. + yaw * 220., y + 213.);
   let pitch_dot = (x + 516., y + (272. - pitch * 54.).clamp(216., 328.));
   let n = self.trail.len();
   if pal.is_dark {
    r.canvas(|c| {
     let _ = c.clipped(vp_inner, |c| {
      if !simple {
       c.glow_disc_additive(yaw_dot.0, yaw_dot.1, 8.5, hud_mint, 0.45);
       c.glow_disc_additive(pitch_dot.0, pitch_dot.1, 8.5, hud_mint, 0.45);
      }
     });
    });
    if n >= 2 {
     let max_i = (n - 1) as f32;
     let [bloom_pts, beam_pts, core_pts] = &mut trails;
     for (idx, s) in self.trail.iter().enumerate() {
      let t = idx as f32 / max_i;
      let t2 = t * t;
      let (px, py) = map_pt(s.yaw, s.pitch);
      bloom_pts.push(PolyPoint { x: px, y: py, color: hud_mint, alpha: 0.03 + t2 * 0.97 });
      beam_pts.push(PolyPoint { x: px, y: py, color: hud_mint, alpha: 0.08 + t2 * 0.92 });
      core_pts.push(PolyPoint { x: px, y: py, color: hud_center, alpha: t2 * t * 0.92 });
     }
     if !simple {
      r.trail_additive(vp_inner, bloom_pts, 9.5, 0.30);
     }
     r.trail_additive(vp_inner, beam_pts, 3.4, 0.78);
     r.trail_additive(vp_inner, core_pts, 1.5, 0.90);
    }
    r.canvas(|c| {
     let _ = c.clipped(vp_inner, |c| {
      if let Some(h) = p.head {
       let (hx, hy) = map_pt(h[0] / 45., h[1] / 45.);
       c.glow_disc_additive(hx, hy, 11.0, hud_gold, 0.42);
       c.circle(hx, hy, 2.8, hud_gold, 1., 0.);
       c.glow_disc_additive(hx, hy, 3.2, hud_center, 0.55);
      }
      if let Some(e) = p.eye {
       let (ex, ey) = map_pt(e[0] / 45., e[1] / 45.);
       c.glow_disc_additive(ex, ey, 9.0, hud_blue, 0.38);
       c.circle(ex, ey, 2.4, hud_blue, 1., 0.);
      }
      let (vx, vy) = map_pt(yaw, pitch);
      if !simple {
       c.glow_disc_additive(vx, vy, 16.5, hud_mint, 0.42);
      }
      c.glow_disc_additive(vx, vy, 7.5, hud_mint, 0.68);
      c.circle(yaw_dot.0, yaw_dot.1, 3.4, hud_mint, 1., 0.);
      c.circle(pitch_dot.0, pitch_dot.1, 3.2, hud_mint, 1., 0.);
      c.circle(vx, vy, 3.4, hud_mint, 1., 0.);
      c.glow_disc_additive(vx, vy, 3.4, hud_center, 0.95);
     });
    });
   } else {
    if n >= 2 {
     let max_i = (n - 1) as f32;
     let [day_halo_pts, day_beam_pts, day_core_pts] = &mut trails;
     for (idx, s) in self.trail.iter().enumerate() {
      let t = idx as f32 / max_i;
      let t2 = t * t;
      let (px, py) = map_pt(s.yaw, s.pitch);
      day_halo_pts.push(PolyPoint { x: px, y: py, color: 0xffffff, alpha: 0.06 + t2 * 0.50 });
      day_beam_pts.push(PolyPoint { x: px, y: py, color: hud_mint, alpha: 0.14 + t2 * 0.86 });
      day_core_pts.push(PolyPoint { x: px, y: py, color: 0x44d8c2, alpha: t2 * t * 0.85 });
     }
     if !simple {
      r.trail_alpha(vp_inner, day_halo_pts, 6.2);
     }
     r.trail_alpha(vp_inner, day_beam_pts, 3.0);
     r.trail_alpha(vp_inner, day_core_pts, 1.3);
    }
    r.canvas(|c| {
     let _ = c.clipped(vp_inner, |c| {
      if let Some(h) = p.head {
       let (hx, hy) = map_pt(h[0] / 45., h[1] / 45.);
       c.circle(hx, hy, 6.2, 0xfff6dc, 0.78, 0.);
       c.circle(hx, hy, 3.2, hud_gold, 1., 0.);
       c.circle(hx - 0.8, hy - 0.8, 1.1, hud_center, 0.92, 0.);
      }
      if let Some(e) = p.eye {
       let (ex, ey) = map_pt(e[0] / 45., e[1] / 45.);
       c.circle(ex, ey, 5.2, 0xedf4ff, 0.76, 0.);
       c.circle(ex, ey, 2.6, hud_blue, 1., 0.);
      }
      let (vx, vy) = map_pt(yaw, pitch);
      c.circle(yaw_dot.0, yaw_dot.1, 5.4, 0xffffff, 0.72, 0.);
      c.circle(yaw_dot.0, yaw_dot.1, 3.4, hud_mint, 1., 0.);
      c.circle(pitch_dot.0, pitch_dot.1, 5.4, 0xffffff, 0.72, 0.);
      c.circle(pitch_dot.0, pitch_dot.1, 3.4, hud_mint, 1., 0.);
      c.circle(vx, vy, 9.0, 0xffffff, 0.55, 0.);
      c.circle(vx, vy, 5.5, 0xffffff, 0.85, 0.);
      c.circle(vx, vy, 3.6, hud_mint, 1., 0.);
      c.circle(vx - 0.7, vy - 0.7, 1.5, 0x8af5e3, 0.96, 0.);
     });
    });
   }
  }
  // Crisp bezel & reticle crosshairs with gentle center halo on top of viewport.
  let reticle_halo_col = if pal.is_dark { hud_mint } else { 0xffffff };
  let reticle_halo_alpha = if pal.is_dark { 0.30 } else { 0.72 };
  r.canvas(|c| {
   if pal.is_dark && !simple {
    let _ = c.clipped(vp_inner, |c| c.glow_disc_additive(x + 287., y + 272., 18.0, hud_mint, 0.12));
   }
   c.rect_radii_alpha(b(45., 196., 484., 153.), [8.; 4], bezel_outer, 1., 2.);
   c.rect_radii_alpha(b(55., 197., 464., 1.), [0.; 4], bezel_top, 0.85, 0.);
   for offset in [-17., 6.] {
    c.rect_radii_alpha(b(286. + offset, 270., 13., 4.), [2.; 4], reticle_halo_col, reticle_halo_alpha, 0.);
    c.rect_radii_alpha(b(285., 271. + offset, 4., 13.), [2.; 4], reticle_halo_col, reticle_halo_alpha, 0.);
    c.rect_radii_alpha(b(287. + offset, 271., 11., 2.), [1.; 4], hud_mint, 1., 0.);
    c.rect_radii_alpha(b(286., 272. + offset, 2., 11.), [1.; 4], hud_mint, 1., 0.);
   }
  });
  text!(338., 350., 90., Status, tr(M::Yaw), soft);
  text!(439., 350., 88., Status, tr(M::Pitch), soft);
  let result = p.live.then_some([p.yaw as f32, p.pitch as f32]);
  let well_bg = controls::mix(pal.bg, card, 38);
  let well_edge = controls::mix(line, pal.card_border, 50);
  for (i, (name, reading, color)) in [(tr(M::Head), p.head, gold), (tr(M::Eyes), p.eye, blue), (tr(M::View), result, mint)]
   .into_iter()
   .enumerate()
  {
   let t = 377. + i as f32 * 36.;
   let pitch_color = controls::mix(color, text_color, 30);
   text!(46., t, 58., Label, name, color);
   let well = b(222., t + 3., 96., 26.);
   // Dual-axis center-zero meters (upper = Yaw, lower = Pitch) + waveform well base.
   r.canvas(|c| {
    c.rect_radii_alpha(b(108., t + 9., 106., 2.), [1.; 4], line, 1., 0.);
    c.rect_radii_alpha(b(160.5, t + 5., 1., 10.), [0.; 4], soft, 0.85, 0.);
    c.rect_radii_alpha(b(108., t + 22., 106., 2.), [1.; 4], line, 1., 0.);
    c.rect_radii_alpha(b(160.5, t + 18., 1., 10.), [0.; 4], soft, 0.85, 0.);
    if let Some(v) = reading {
     let scale = if i == 2 { 100. } else { 45. };
     let wy = (v[0] / scale).clamp(-1., 1.) * 51.;
     c.rect_radii_alpha(b(161. + wy.min(0.), t + 8.5, wy.abs().max(1.), 3.), [1.5; 4], color, 1., 0.);
     c.circle(x + 161. + wy, y + t + 10., 3.2, color, 1., 0.);
     let wp = (v[1] / scale).clamp(-1., 1.) * 51.;
     c.rect_radii_alpha(b(161. + wp.min(0.), t + 21.5, wp.abs().max(1.), 3.), [1.5; 4], pitch_color, 1., 0.);
     c.circle(x + 161. + wp, y + t + 23., 3.0, pitch_color, 1., 0.);
    }
    c.rect_radii_alpha(well, [5.; 4], well_bg, 1., 0.);
    c.rect_radii_alpha(well, [5.; 4], well_edge, 1., 1.);
    c.rect_radii_alpha(b(225., t + 15.5, 90., 1.), [0.; 4], soft, 0.24, 0.);
   });
   // Temporal fading waveform well (additive glow underlay on dark themes, crisp source-over on top).
   let n = self.trail.len();
   if p.live && n >= 2 {
    let max_idx = (n - 1) as f32;
    let [yaw_run, pit_run, _] = &mut trails;
    yaw_run.clear();
    pit_run.clear();
    let mut last_tip: Option<(f32, f32, f32)> = None;
    let use_add = pal.is_dark && !simple;
    let flush = |r: &mut crate::desktop::Raster, yr: &mut Vec<PolyPoint>, pr: &mut Vec<PolyPoint>| {
     if use_add && yr.len() >= 2 {
      r.trail_additive(well, yr, 3.6, 0.34);
     }
     if pr.len() >= 2 {
      r.trail_alpha(well, pr, 1.4);
     }
     if yr.len() >= 2 {
      r.trail_alpha(well, yr, 2.0);
     }
     yr.clear();
     pr.clear();
    };
    for (idx, sample) in self.trail.iter().enumerate() {
     let pair = match i {
      0 => sample.head,
      1 => sample.eye,
      _ => Some([sample.yaw, sample.pitch]),
     };
     let Some(pair) = pair else {
      flush(r, yaw_run, pit_run);
      continue;
     };
     let u = idx as f32 / max_idx;
     let px = x + 225. + u * 89.;
     let py_yaw = y + (t + 16. - pair[0].clamp(-1., 1.) * 10.);
     let py_pitch = y + (t + 16. - pair[1].clamp(-1., 1.) * 10.);
     pit_run.push(PolyPoint {
      x: px,
      y: py_pitch,
      color: pitch_color,
      alpha: 0.14 + u * 0.72,
     });
     yaw_run.push(PolyPoint {
      x: px,
      y: py_yaw,
      color,
      alpha: 0.16 + u * 0.80,
     });
     last_tip = Some((px, py_yaw, py_pitch));
    }
    flush(r, yaw_run, pit_run);
    if let Some((tx, ty_yaw, ty_pitch)) = last_tip {
     r.canvas(|c| {
      let _ = c.clipped(well, |c| {
       if use_add {
        c.glow_disc_additive(tx, ty_yaw, 5.5, color, 0.55);
       }
       c.circle(tx, ty_pitch, 1.9, pitch_color, 1., 0.);
       c.circle(tx, ty_yaw, 2.3, color, 1., 0.);
      });
     });
    }
   }
   for j in 0..2 {
    let val = reading.map_or_else(
     || "—".to_string(),
     |v| {
      if i == 2 {
       format!("{:+.0}%", v[j])
      } else {
       format!("{:+.1}°", if v[j].abs() < 0.05 { 0. } else { v[j] })
      }
     },
    );
    text!(330. + j as f32 * 101., t, 94., Label, &val, if j == 0 { color } else { pitch_color });
   }
  }
  r.trails = trails;
 }
 pub(super) fn cockpit(&self, ui: &mut Ui<Key>) {
  let p = &self.panel;
  let d = p.blend.driving.unwrap_or_default();
  let (x, y) = super::origin(ui.bounds.w, ui.bounds.h);
  let b = |l, t, w, h| area(x + l, y + t, w, h);
  let theme = self.style.theme.resolve_daily(self.os, None);
  let pal = palette(theme, self.style.richness);
  let s = pal.s;
  let (text_color, soft, line, card, gold, blue, mint) =
   (pal.text, pal.soft, pal.line, pal.card, pal.gold, pal.blue, pal.mint);
  let tr = |v| self.msg(v);

  macro_rules! text {
   ($l:expr,$t:expr,$w:expr,$role:expr,$v:expr,$col:expr) => {
    ui.paint(Text(b($l, $t, $w, 32.), $role, $v, $col))
   };
  }
  let allow = |k| self.change(k).map(|_| k);
  let next = self.next_step();
  paint_backdrop(ui, ui.bounds, x, y, &pal);
  if self.confirm_exit {
   let modal = b(180., 218., 640., 204.);
   let backdrop_alpha = (pal.dialog.backdrop_alpha as f32 / 255.).clamp(0.45, 0.72);
   let screen_bounds = ui.bounds;
   ui.canvas(|c| {
    c.rect_alpha(screen_bounds, 0., pal.dialog.backdrop, backdrop_alpha, 0.);
    c.glow_radii(modal, [18.; 4], 12., 0x000000, 0.36);
    c.rect_radii_alpha(modal, [18.; 4], pal.dialog.panel, 0.96, 0.);
    c.rect_radii_alpha(modal, [18.; 4], pal.dialog.border, 1., 1.);
    c.rect_radii_alpha(modal.local(20., 1.5, modal.w - 40., 1.), [0.; 4], pal.edge_highlight, 0.28, 0.);
   });
   text!(217., 252., 550., Value, self.msg(M::DiscardPrompt), text_color);
   controls::gold_button(ui, b(217., 333., 263., 48.), Some(Key::KeepEditing), self.msg(M::ContinueEditing), true, &pal);
   controls::gold_button(ui, b(515., 333., 267., 48.), Some(Key::Discard), self.msg(M::DiscardAndExit), false, &pal);
   return;
  }
  #[cfg(windows)]
  if self.keys.draft.is_some() {
   self.key_view(ui);
   return;
  }
  if let Some(page) = self.setup.page.or_else(|| self.setup.edit.as_ref().map(|_| setup::Tab::Axes)) {
   self.setup_view(ui, page);
   return;
  }
  // Row 1 — U.N. Suite Common App Chrome (y = 0..58, fixed across all screens/states).
  ui.paint(Fill(b(14., 17., 3., 24.), 1.5, gold));
  text!(24., 13., 92., Value, "UNVET", text_color);
  if pal.richness != Richness::UnSimple {
   ui.canvas(|c| draw_star_canvas(c, x + 114., y + 29., 5.2, gold));
  }
  // Unified Input -> Output signal pipeline pill (ETS2 / ATS is unmistakably the output target).
  let pipe = b(128., 12., 442., 34.);
  let pipe_click = (!p.live && p.stage.is_none()).then_some(Key::Setup(setup::Action::InputHelp));
  let (pipe_hot, pipe_focus) = if let Some(id) = pipe_click {
   let (st, f) = ui.control(id, pipe);
   (st != unuit::widgets::ButtonState::Ready, f)
  } else {
   (false, false)
  };
  if pipe_focus {
   unuit::widgets::surface::focus(pipe, 17., s, |cmd| ui.paint(cmd));
  }
  let pipe_bg = if pipe_hot {
   controls::mix(pal.status_bg, text_color, 10)
  } else {
   pal.status_bg
  };
  let pipe_edge = if pipe_hot {
   gold
  } else if p.live {
   controls::mix(pal.card_border, mint, 36)
  } else {
   pal.card_border
  };
  let pipe_dot = if p.live { mint } else { gold };
  ui.paint(Fill(pipe, 17., pipe_bg));
  ui.paint(Stroke(pipe, 17., 1., pipe_edge));
  ui.paint(Dot(pipe.x + 15., pipe.center().1, 5.2, controls::mix(pipe_bg, pipe_dot, 32)));
  ui.paint(Dot(pipe.x + 15., pipe.center().1, 3.2, pipe_dot));
  let pipe_label = format!("{}   →   {}", self.input_text(), self.msg(p.output));
  if pipe_click.is_some() {
   // Say where a click leads instead of leaving the pill to be discovered.
   ui.paint(Text(area(pipe.right() - 118., pipe.y - 1., 104., pipe.h + 2.), Status, self.msg(M::OpenInput), gold));
  }
  ui.paint(Text(
   area(pipe.x + 26., pipe.y - 1., pipe.w - 38., pipe.h + 2.),
   Status,
   &pipe_label,
   text_color,
  ));
  let settings = matches!(self.page, Page::Settings | Page::Connection);
  #[cfg(windows)]
  let warn = self.keys.enabled && self.keys.warnings.contains(&true) && !self.keys.acknowledged;
  #[cfg(not(windows))]
  let warn = false;
  controls::gold_button(
   ui,
   b(586., 11., 172., 36.),
   Some(Key::ToggleSettings),
   if settings {
    self.msg(M::ReturnToDrive)
   } else if warn {
    self.msg(M::CheckHotkeys)
   } else {
    self.msg(M::AppSettings)
   },
   false,
   &pal,
  );
  if warn && !settings {
   ui.paint(Stroke(b(586., 11., 172., 36.), 18., 1., gold));
  }
  let th_rect = b(766., 11., 134., 36.);
  let (th_state, th_focus) = ui.control(Key::CycleTheme, th_rect);
  if th_focus {
   unuit::widgets::surface::focus(th_rect, 18., s, |cmd| ui.paint(cmd));
  }
  let th_bg = if th_state == unuit::widgets::ButtonState::Ready {
   pal.status_bg
  } else {
   controls::mix(pal.status_bg, text_color, 10)
  };
  ui.paint(Fill(th_rect, 18., th_bg));
  ui.paint(Stroke(
   th_rect,
   18.,
   1.,
   if th_state == unuit::widgets::ButtonState::Ready { pal.card_border } else { gold },
  ));
  draw_theme_icon(th_rect.x + 17., th_rect.center().1, theme, gold, th_bg, &mut |cmd| ui.paint(cmd));
  let th_label = match theme {
   Theme::AnnularEclipse => self.msg(M::Dark),
   Theme::MidnightSun => self.msg(M::Light),
   Theme::LunarEclipse => self.msg(M::Lunar),
  };
  ui.paint(Text(area(th_rect.x + 28., th_rect.y, th_rect.w - 48., th_rect.h), Status, th_label, text_color));
  draw_chevron_down(th_rect.x + th_rect.w - 14., th_rect.center().1 + 0.5, soft, &mut |cmd| ui.paint(cmd));

  let lg_rect = b(908., 11., 68., 36.);
  let (lg_state, lg_focus) = ui.control(Key::ToggleLanguage, lg_rect);
  if lg_focus {
   unuit::widgets::surface::focus(lg_rect, 18., s, |cmd| ui.paint(cmd));
  }
  let lg_bg = if lg_state == unuit::widgets::ButtonState::Ready {
   pal.status_bg
  } else {
   controls::mix(pal.status_bg, text_color, 10)
  };
  ui.paint(Fill(lg_rect, 18., lg_bg));
  ui.paint(Stroke(
   lg_rect,
   18.,
   1.,
   if lg_state == unuit::widgets::ButtonState::Ready { pal.card_border } else { gold },
  ));
  draw_globe_icon(lg_rect.x + 16., lg_rect.center().1, 6.2, soft, lg_bg, &mut |cmd| ui.paint(cmd));
  ui.paint(Text(
   area(lg_rect.x + 26., lg_rect.y, lg_rect.w - 30., lg_rect.h),
   Status,
   if self.english() { "EN" } else { "JA" },
   text_color,
  ));
  ui.paint(Fill(b(24., 58., 952., 1.), 0., controls::mix(line, pal.atmo.header_hairline, 40)));
  ui.paint(Fill(b(24., 58., 88., 2.), 1., gold));

  // Row 2 — Cockpit Live Control Bar (y = 59..136, pure high-frequency controls & mode).
  text!(
   24.,
   85.,
   94.,
   Value,
   if settings { self.msg(M::Setup) } else { tr(M::Cockpit) },
   text_color
  );
  let unsaved = self.file.is_some() && self.dirty();
  if unsaved {
   ui.paint(Dot(x + 116., y + 101., 3., gold));
  }
  text!(
   123.,
   86.,
   86.,
   Status,
   if self.file.is_none() {
    tr(M::Session)
   } else if self.dirty() {
    tr(M::Unsaved)
   } else {
    tr(M::Saved)
   },
   if unsaved { gold } else { soft }
  );
  draw_status_pill(
   b(214., 88., 154., 30.),
   if p.send { mint } else { gold },
   self.msg(p.status),
   &pal,
   &mut |cmd| ui.paint(cmd),
  );
  let send_label = if p.send {
   self.msg(M::StopGameAction)
  } else {
   self.msg(M::AllowGameOutput)
  };
  #[cfg(windows)]
  let send_y = if self.keys.enabled { 69. } else { 84. };
  #[cfg(not(windows))]
  let send_y = 84.;
  self.key_action(ui, b(376., send_y, 162., 36.), Some(Key::Send), send_label, Some(1), next == Next::Send);
  controls::gold_button(
   ui,
   b(546., 84., 106., 38.),
   Some(Key::Pause),
   if p.paused { tr(M::Resume) } else { self.msg(M::Pause) },
   false,
   &pal,
  );
  let show_compat = self.compatibility.is_some() && !settings;
  let show_guide = self.compatibility.is_none() && !settings && self.setup.offer_driving && !d.enabled && p.stage.is_none();
  if show_compat {
   ui.paint(Text(b(697., 60., 279., 22.), Status, self.msg(M::InspectConnection), gold));
  } else if show_guide {
   ui.paint(Text(b(697., 60., 279., 22.), Status, self.msg(M::DrivingGuide), mint));
  }
  let modes = b(697., 84., 279., 38.)
   .row(7., [unuit::layout::Track::fill(1); 2])
   .expect("two fixed mode slots");
  for (slot, on) in modes.into_iter().zip([false, true]) {
   controls::instrument(
    ui,
    slot,
    if p.stage.is_none() && !p.turning() {
     Some(Key::Mode(on))
    } else {
     None
    },
    if on { tr(M::Driving) } else { tr(M::Standard) },
    d.enabled == on,
    &pal,
   );
  }
  ui.with_raster(|r| self.monitor(x, y, r));
  ui.with_raster(|r| paint_card_chrome_raster(r, b(24., 510., 526., 107.), [14.; 4], &pal, true));
  text!(
   44.,
   520.,
   484.,
   Label,
   &self.detail_text(),
   if self.error.is_some() { gold } else { text_color }
  );
  let idle = matches!(p.stage, None | Some("timeout"));
  let (action, label) = match p.stage {
   Some("review") => (Some(Key::Accept), tr(M::UseCenter)),
   Some("applied") => (Some(Key::Undo), tr(M::Undo)),
   _ => (idle.then_some(Key::Quick), tr(M::AutoCenter)),
  };
  self.key_action(ui, b(44., 551., 186., 33.), action.filter(|_| !p.paused), label, idle.then_some(0), next == Next::Center || p.stage == Some("review") || p.stage == Some("timeout"));
  if idle {
   controls::gold_button(
    ui,
    b(240., 560., 137., 40.),
    if next == Next::Input {
     Some(self.input_step())
    } else {
     (!p.paused).then_some(Key::Measure)
    },
    if next == Next::Input {
     match self.input_step() {
      Key::OpenMotion => tr(M::OpenMotion),
      _ => tr(M::InspectInput),
     }
    } else {
     tr(M::ReviewFirst)
    },
    next == Next::Input,
    &pal,
   );
   self.key_action(
    ui,
    b(387., 551., 143., 33.),
    (p.can_undo && !p.paused && p.stage.is_none()).then_some(Key::Undo),
    tr(M::UndoCenter),
    Some(2),
    false,
   );
  } else {
   controls::gold_button(
    ui,
    b(240., 560., 137., 40.),
    Some(Key::Cancel),
    if p.stage == Some("applied") { tr(M::Close) } else { tr(M::Cancel) },
    false,
    &pal,
   );
  }
  ui.with_raster(|r| {
   paint_card_chrome_raster(r, b(566., 143., 410., 474.), card_radii(16., true, pal.richness), &pal, true)
  });
  let tabs: &[(Page, &str)] = if settings {
   &[(Page::Settings, self.msg(M::General)), (Page::Connection, self.msg(M::Connection))]
  } else {
   &[
    (Page::Basic, self.msg(M::Basic)),
    (Page::Horizontal, self.msg(M::Yaw)),
    (Page::Vertical, self.msg(M::Pitch)),
    (Page::Detail, self.msg(M::Assist)),
   ]
  };
  if settings || d.enabled {
   use unuit_ui::tab_sheet::{TabSheetColors, TabSheetLayout, TabSheetSpec, TabState, paint_frame};
   // 3-layer Folder-Tab + Connected Tab Body Sheet + Separate Common Footer.
   let tab_bounds = b(576., 154., 390., 390.);
   let sheet_bg = if pal.is_dark {
    controls::mix(card, text_color, 7)
   } else {
    0xffffff
   };
   let sheet_edge = controls::mix(pal.card_border, mint, if pal.is_dark { 42 } else { 36 });
   let inactive_bg = controls::mix(pal.bg, card, if pal.is_dark { 45 } else { 58 });
   let active_idx = tabs.iter().position(|&(pg, _)| pg == self.page);
   let spec = TabSheetSpec::default();
   let tab_layout = match ui.scale() {
    Some(scale) => TabSheetLayout::compute_snapped(tab_bounds, tabs.len(), active_idx, spec, scale),
    None => TabSheetLayout::compute(tab_bounds, tabs.len(), active_idx, spec),
   }
   .expect("fixed cockpit tab sheet bounds");
   // Register hit targets in exact tab order for predictable keyboard navigation.
   let mut tab_states = Vec::with_capacity(tabs.len());
   let mut focuses = Vec::with_capacity(tabs.len());
   for (ear, &(page, _)) in tab_layout.ears().iter().zip(tabs.iter()) {
    let (state, focus) = ui.control(Key::Page(page), ear.hit);
    let ts = match state {
     unuit::widgets::ButtonState::Pressed => TabState::Pressed,
     unuit::widgets::ButtonState::Ready => TabState::Ready,
     _ => TabState::Hover,
    };
    tab_states.push(ts);
    focuses.push(focus);
   }
   let colors = TabSheetColors {
    sheet_bg,
    sheet_edge,
    inactive_bg,
    inactive_hover_bg: controls::mix(inactive_bg, text_color, 8),
    inactive_pressed_bg: controls::mix(inactive_bg, text_color, 14),
    inactive_edge: pal.card_border,
    inactive_hover_edge: controls::mix(pal.card_border, mint, 35),
    accent: Some(mint),
   };
   ui.canvas(|c| paint_frame(c, &tab_layout, &tab_states, &colors));
   let inactive_ink = controls::mix(soft, text_color, if pal.is_dark { 42 } else { 50 });
   for ((ear, &(_, title)), (&ts, &focus)) in tab_layout.ears().iter().zip(tabs.iter()).zip(tab_states.iter().zip(focuses.iter())) {
    if focus {
     unuit::widgets::surface::focus(ear.visual, ear.radii[0], s, |cmd| ui.paint(cmd));
    }
    if ear.active {
     ui.paint(Text(ear.label, Button, title, mint));
    } else {
     let dy = if ts == TabState::Pressed { 1. } else { 0. };
     ui.paint(Text(ear.label.local(0., dy, ear.label.w, ear.label.h), Button, title, inactive_ink));
    }
   }
  } else {
   // Standard mode has no tabs; separate tuning controls from the common footer calmly.
   ui.paint(Fill(b(582., 548., 376., 1.), 0., line));
  }
  let basic = self.page == Page::Basic;
  if self.page == Page::Settings {
   text!(586., 201., 364., Status, self.msg(M::Theme), soft);
   let themes = [
    (Preference::System, self.msg(M::FollowSystem)),
    (Preference::Explicit(Theme::AnnularEclipse), self.msg(M::Dark)),
    (Preference::Explicit(Theme::MidnightSun), self.msg(M::Light)),
    (Preference::Explicit(Theme::LunarEclipse), self.msg(M::Lunar)),
   ];
   for (r, (value, label)) in b(586., 227., 370., 36.).grid(themes.len(), 1, 6.).zip(themes) {
    controls::instrument(ui, r, Some(Key::Theme(value)), label, self.style.theme == value, &pal);
   }
   text!(586., 269., 364., Status, self.msg(M::Language), soft);
   let languages = [("", self.msg(M::FollowSystem)), ("ja-JP", "日本語"), ("en-US", "English")];
   for (r, (value, label)) in b(586., 295., 370., 36.).grid(languages.len(), 1, 6.).zip(languages) {
    controls::instrument(ui, r, Some(Key::Language(value)), label, self.style.language == value, &pal);
   }
   #[cfg(windows)]
   if self.keys.enabled {
    use super::bindings::Edit;
    let warn = self.keys.warnings.contains(&true) && !self.keys.acknowledged;
    controls::gold_button(
     ui,
     b(586., 344., 370., 38.),
     Some(Key::Edit(Edit::Open)),
     if warn {
      self.msg(M::ReviewConflicts)
     } else {
      self.msg(M::EditHotkeys)
     },
     false,
     &pal,
    );
   }
   controls::gold_button(
    ui,
    b(586., 391., 370., 38.),
    p.stage.is_none().then_some(Key::Setup(setup::Action::Open(setup::Tab::Status))),
    self.msg(M::ConnectionDetails),
    false,
    &pal,
   );
   if let Some(native) = self.next_native {
    ui.paint(Fill(b(586., 446., 370., 1.), 0., line));
    ui.paint(Text(b(586., 456., 370., 26.), Status, self.msg(M::NextLaunchHint), soft));
    for (r, (value, label)) in b(586., 486., 370., 38.)
     .grid(2, 1, 6.)
     .zip([(true, self.msg(M::Native)), (false, self.msg(M::Classic))])
    {
     controls::instrument(ui, r, Some(Key::NextUi(value)), label, native == value, &pal);
    }
   }
  } else if self.page == Page::Connection {
   let snap = app::get_runtime_snapshot(&self.state);
   let clip = |v: &str| {
    let mut used = 0;
    let mut result = String::new();
    for c in v.chars().filter(|c| !c.is_control()) {
     used += if c.is_ascii() { 1 } else { 2 };
     if used > 35 {
      result.push('…');
      break;
     }
     result.push(c);
    }
    result
   };
   let route = match snap.input_source {
    InputSource::UnmfZ => format!("{}  {}", snap.unmf_z_connect.as_deref().unwrap_or(self.msg(M::AutoConnect)), snap.unmf_z_key),
    InputSource::VmcOsc => format!("UDP  {}", snap.vmc_osc_port),
    _ => "iFacialMocap".to_string(),
   };
   text!(586., 200., 370., Label, &self.input_text(), mint);
   text!(586., 228., 370., Status, &clip(&route), text_color);
   let last = if snap.input_source == InputSource::UnmfZ {
    format!("{}  {}", self.msg(M::LastStream), p.last_stream.as_deref().unwrap_or("—"))
   } else if snap.input_source == InputSource::VmcOsc && snap.vmc_osc_passthrough_enabled {
    format!("{}  {}", self.msg(M::ForwardingTo), snap.vmc_osc_passthrough_targets.join(", "))
   } else {
    self.msg(M::NoStreamID).to_string()
   };
   text!(586., 254., 370., Status, &clip(&last), soft);
   text!(586., 291., 370., Label, &format!("{}   /   {}", tr(p.output), tr(p.status)), gold);
   let filter = if snap.output_send_filter_mode == unvet_config::OutputSendFilterMode::ForegroundProcess {
    format!("{}  {}", self.msg(M::Only), snap.output_send_filter_process_names.join(", "))
   } else {
    self.msg(M::Unrestricted).to_string()
   };
   text!(586., 319., 370., Status, &clip(&filter), soft);
   ui.paint(Fill(b(586., 360., 370., 1.), 0., line));
   text!(586., 368., 370., Label, self.msg(M::InputOnNextLaunch), text_color);
   let can_edit = self.file.is_some() && p.stage.is_none();
   for (i, (src, title)) in [(InputSource::UnmfZ, "UNLink"), (InputSource::VmcOsc, "VMC / OSC")]
    .into_iter()
    .enumerate()
   {
    controls::instrument(
     ui,
     b(586. + 189. * i as f32, 409., 181., 37.),
     can_edit.then_some(Key::Source(src)),
     title,
     self.next_source == src,
     &pal,
    );
   }
   let note = if self.needs_relaunch() {
    self.msg(M::RelaunchNote)
   } else if snap.input_source == InputSource::VmcOsc && snap.vmc_osc_passthrough_enabled {
    self.msg(M::ForwardActive)
   } else if self.next_source != self.original_source {
    self.msg(M::SaveRestart)
   } else if self.original_source != snap.input_source {
    self.msg(M::SavedRestart)
   } else if !matches!(self.next_source, InputSource::UnmfZ | InputSource::VmcOsc) {
    "iFacialMocap"
   } else {
    self.msg(M::KeepConnection)
   };
   text!(586., 452., 371., Status, note, soft);
   controls::gold_button(
    ui,
    b(586., 486., 370., 40.),
    p.stage.is_none().then_some(Key::Setup(setup::Action::Open(setup::Tab::Input))),
    self.msg(M::EditConnection),
    false,
    &pal,
   );
   if let Some(message) = self.compatibility {
    ui.paint(Text(b(586., 524., 371., 20.), Status, tr(message), gold));
   }
  } else if !d.enabled {
   let mix = p.blend;
   let current = gains(mix);
   let selected = PRESETS
    .iter()
    .position(|a| a.iter().zip(current).all(|(&v, c)| (f32::from(v) - c).abs() < 0.001));
   text!(586., 151., 210., Label, self.msg(M::HeadAndEyes), text_color);
   text!(
    810.,
    151.,
    146.,
    Status,
    if selected.is_some() {
     self.msg(M::Preset)
    } else {
     self.msg(M::Custom)
    },
    mint
   );
   let labels = [M::HeadOnly, M::MoreHead, M::Balanced, M::MoreEyes, M::EyesOnly].map(|k| self.msg(k));
   for (i, label) in labels.into_iter().enumerate() {
    controls::instrument(
     ui,
     b(586. + (i % 3) as f32 * 125., 187. + (i / 3) as f32 * 39., 120., 34.),
     p.stage.is_none().then_some(Key::Preset(i)),
     label,
     selected == Some(i),
     &pal,
    );
   }
   controls::instrument(
    ui,
    b(836., 226., 120., 34.),
    allow(Key::ClearFlips),
    self.msg(M::ResetFlips),
    false,
    &pal,
   );
   let flips = [mix.invert_head_yaw, mix.invert_head_pitch, mix.invert_eye_yaw, mix.invert_eye_pitch];
   for (row, v) in current.into_iter().enumerate() {
    let i = GAIN + row;
    let t = 272. + row as f32 * 57.;
    let color = if row < 2 { gold } else { blue };
    text!(586., t, 116., Label, self.adjustment_name(i), color);
    controls::instrument(ui, b(706., t, 34., 31.), allow(Key::Step(i, -1)), "−", false, &pal);
    controls::instrument(
     ui,
     b(744., t, 62., 31.),
     p.stage
      .is_none()
      .then_some(Key::Setup(setup::Action::Edit(setup::FieldId::Tune(i)))),
     &format!("{v:.0}%"),
     false,
     &pal,
    );
    controls::instrument(ui, b(810., t, 34., 31.), allow(Key::Step(i, 1)), "＋", false, &pal);
    let flip = flips[row];
    controls::instrument(
     ui,
     b(855., t, 101., 31.),
     allow(Key::Flip(row)),
     if flip { self.msg(M::Flipped) } else { self.msg(M::Flip) },
     flip,
     &pal,
    );
    let rect = b(581., t + 31., 380., 19.);
    if p.stage.is_none() && ui.control(Key::Range(i), rect).1 {
     ui.paint(Fill(rect, 5., s.focus));
     ui.paint(Fill(b(583., t + 33., 376., 15.), 4., card));
    }
    let w = 370. * v / 200.;
    ui.paint(Fill(b(586., t + 39., 370., 4.), 2., line));
    if w > 0. {
     ui.paint(Fill(b(586., t + 39., w, 4.), 2., color));
    }
    ui.paint(Fill(b(770., t + 36., 2., 10.), 1., soft));
    controls::dial(ui, x + 586. + w, y + t + 41., color, &pal);
   }
   if p.stage.is_some() {
    text!(586., 507., 370., Status, tr(M::Finish), soft);
   } else {
    if flips[..3].contains(&true) {
     text!(586., 507., 164., Status, self.msg(M::FlipsAffectDriving), gold);
    } else {
     text!(586., 507., 164., Status, self.msg(M::ForMirrorChecks), soft);
    }
    controls::gold_button(
     ui,
     b(750., 505., 206., 37.),
     allow(Key::Mode(true)).map(|_| Key::TryDriving),
     self.msg(M::TryDrivingMode),
     false,
     &pal,
    );
   }
  } else {
   if self.page == Page::Detail {
    text!(586., 207., 174., Label, self.msg(M::GazeLead), text_color);
    controls::instrument(
     ui,
     b(767., 204., 188., 36.),
     allow(Key::Assist),
     if d.gaze_assist { tr(M::LeadOn) } else { tr(M::LeadOff) },
     d.gaze_assist,
     &pal,
    );
   }
   if matches!(self.page, Page::Horizontal | Page::Vertical) {
    ui.paint(Fill(b(586., 342., 370., 1.), 0., line));
    text!(586., 484., 370., Status, self.msg(M::NumericHint), soft);
   }
   let current = values(d);
   let saved = values(self.original.driving.unwrap_or_default());
   let rows: &[usize] = match self.page {
    Page::Basic => &[0, 2, 4],
    Page::Horizontal => &[7, 8, 9, 10],
    Page::Vertical => &[3, 6, 11, 12],
    Page::Detail => &[1, 5],
    _ => unreachable!(),
   };
   for (row, &i) in rows.iter().enumerate() {
    let v = current[i];
    let t = if basic {
     210. + row as f32 * 100.
    } else if self.page == Page::Detail {
     265. + row as f32 * 113.
    } else {
     210. + row as f32 * 74.
    };
    if self.page == Page::Detail {
     text!(
      586.,
      t + 45.,
      373.,
      Status,
      if i == 1 {
       self.msg(M::EyeStartHint)
      } else {
       self.msg(M::ReleaseHint)
      },
      soft
     );
    }
    if basic {
     if (i == 0 && d.right_start_deg.is_some()) || (i == 2 && d.right_sensitivity.is_some()) {
      let unit = if i == 0 { "°" } else { "%" };
      let right = current[if i == 0 { 8 } else { 10 }];
      text!(586., t, 180., Label, tr(NAMES[i]), text_color);
      text!(
       586.,
       t + 38.,
       370.,
       Label,
       &format!(
        "{} {:.0}{}    {} {:.0}{}",
        self.msg(M::LeftShort),
        v,
        unit,
        self.msg(M::RightShort),
        right,
        unit
       ),
       mint
      );
      if i == 0 || d.right_start_deg.is_none() {
       controls::gold_button(ui, b(778., t, 178., 38.), Some(Key::TuneSides), self.msg(M::EditBySide), false, &pal);
      }
      continue;
     }
     let caption = match i {
      0 => self.msg(M::ThresholdHint),
      2 => self.msg(M::GainHint),
      _ => self.msg(M::HoldHint),
     };
     text!(666., t + 46., 294., Status, caption, soft);
     let enabled = allow(Key::Step(i, -1)).is_some() || allow(Key::Step(i, 1)).is_some();
     let (lo, hi) = limits(d, i);
     let fraction = ((v - lo) / (hi - lo).max(1.)).clamp(0., 1.);
     let ink = if !enabled { soft } else if i == 4 { mint } else if i == 2 { controls::mix(blue, text_color, 38) } else { gold };
     let face = b(582., t - 2., 74., 74.);
     let (cx, cy) = face.center();
     let (hover, focused) = if enabled {
      let (state, focus) = ui.control(Key::Setup(setup::Action::Edit(setup::FieldId::Tune(i))), face);
      (state != unuit::widgets::ButtonState::Ready, focus)
     } else {
      (false, false)
     };
     ui.paint(Dot(cx, cy, 36., if hover { controls::mix(pal.bg, ink, 22) } else { pal.bg }));
     ui.paint(Stroke(face, 37., if focused { 2. } else { 1. }, if focused { s.focus } else { ink }));
     ui.canvas(|c| {
      for tick in 0..=40 {
       let f = tick as f32 / 40.;
       let (sin, cos) = (std::f32::consts::PI * (0.75 + 1.5 * f)).sin_cos();
       let radius = if tick % 5 == 0 { 26. } else { 30. };
       c.line(cx + radius * cos, cy + radius * sin, cx + 34. * cos, cy + 34. * sin, 1.6, if f <= fraction { ink } else { line }, 1.);
      }
      draw_star_canvas(c, cx, cy + 31., 4., ink);
     });
     ui.paint(Text(face, Button, &format!("{v:.0}{}", unit(i).label), ink));
     ui.paint(Fill(b(582., t + 84., 378., 1.), 0., line));
    }
    let minus = allow(Key::Step(i, -1));
    let plus = allow(Key::Step(i, 1));
    let col = if minus.is_none() && plus.is_none() { soft } else { text_color };
    if basic {
     text!(666., t, 138., Label, tr(NAMES[i]), col);
    } else {
     text!(586., t, 171., Label, tr(NAMES[i]), col);
    }
    let coarse = unit(i).label == "%";
    if coarse {
     controls::instrument(ui, b(if basic { 810. } else { 729. }, t - 2., 41., 31.), allow(Key::Step(i, -10)), "−10", false, &pal);
    }
    controls::instrument(ui, b(if basic { 854. } else { 777. }, t - 2., if basic { 29. } else { 32. }, 31.), minus, "−", false, &pal);
    if !basic {
     controls::instrument(
      ui,
      b(812., t - 2., 61., 31.),
      (minus.is_some() || plus.is_some()).then_some(Key::Setup(setup::Action::Edit(setup::FieldId::Tune(i)))),
      &format!("{v:.0}{}", unit(i).label),
      false,
      &pal,
     );
    }
    controls::instrument(ui, b(if basic { 885. } else { 876. }, t - 2., if basic { 28. } else { 32. }, 31.), plus, "＋", false, &pal);
    if coarse {
     controls::instrument(ui, b(915., t - 2., 41., 31.), allow(Key::Step(i, 10)), "+10", false, &pal);
    }
    let (start, span) = self.track_geometry();
    let rect = b(start - 5., t + 29., span + 10., 15.);
    let enabled = minus.is_some() || plus.is_some();
    let focus = enabled && ui.control(Key::Range(i), rect).1;
    let (min, max) = limits(d, i);
    let w = span * ((v - min) / (max - min).max(1.)).clamp(0., 1.);
    if focus {
     ui.paint(Fill(rect, 5., s.focus));
     ui.paint(Fill(b(start - 3., t + 31., span + 6., 10.), 4., card));
    }
    ui.paint(Fill(b(start, t + 34., span, 4.), 2., line));
    if enabled {
     ui.paint(Fill(b(start, t + 34., w.max(1.), 4.), 2., blue));
    }
    if !basic && self.file.is_some() && (saved[i] - v).abs() > 0.001 && (min..=max).contains(&saved[i]) {
     let reference = 370. * (saved[i] - min) / (max - min).max(1.);
     ui.paint(Fill(b(585. + reference, t + 30., 2., 12.), 1., gold));
    }
    controls::dial(ui, x + start + w, y + t + 36., if enabled { blue } else { soft }, &pal);
   }
   let hint = if p.stage.is_some() {
    tr(M::Finish)
   } else if !d.enabled {
    tr(M::SelectDriving)
   } else if p.turning() {
    tr(M::FaceForward)
   } else if basic {
    if !p.live {
     self.msg(M::InputGuide)
    } else if !p.send {
     self.msg(M::CenterGuide)
    } else {
     self.msg(M::SideHint)
    }
   } else if self.page == Page::Horizontal {
    self.msg(M::AngleHint)
   } else if self.page == Page::Vertical {
    self.msg(M::DeadZoneHint)
   } else {
    self.msg(M::HoldDisabled)
   };
   text!(586., 513., 374., Status, hint, soft);
  }
  controls::gold_button(
   ui,
   b(586., 558., 119., 41.),
   (!p.turning() && p.stage.is_none() && self.dirty()).then_some(Key::Restore),
   self.msg(M::RevertAll),
   false,
   &pal,
  );
  if next == Next::Relaunch {
   controls::gold_button(ui, b(843., 558., 113., 41.), Some(Key::Relaunch), self.msg(M::Relaunch), true, &pal);
   return;
  }
  controls::gold_button(
   ui,
   b(843., 558., 113., 41.),
   (self.dirty() && self.file.is_some() && p.stage.is_none()).then_some(Key::Save),
   if self.setup.issue().is_some() {
    self.msg(M::Review)
   } else {
    self.msg(M::SaveAll)
   },
   true,
   &pal,
  );
  if !settings && d.enabled {
   controls::gold_button(
    ui,
    b(714., 558., 120., 41.),
    allow(Key::Reset),
    if self.page == Page::Basic {
     self.msg(M::ResetBasic)
    } else {
     match self.page {
      Page::Horizontal => self.msg(M::ResetYaw),
      Page::Vertical => self.msg(M::ResetPitch),
      _ => self.msg(M::ResetPage),
     }
    },
    false,
    &pal,
   );
  }
 }
}
pub(super) fn unit(i: usize) -> unuit_ui::Unit {
 unuit_ui::Unit::new(if i >= GAIN || matches!(i, 2 | 4 | 9..=12) { "%" } else { "°" }, 1, 0).expect("whole degrees or percent")
}
fn limits(d: Driving, i: usize) -> (f32, f32) {
 match i {
  0 => (
   12f32.max(if d.gaze_assist {
    d.early_deg.ceil()
   } else {
    d.release_deg.floor() + 1.
   }),
   36.,
  ),
  1 => (
   8f32.max(d.release_deg.floor() + 1.),
   30f32.min(d.start_deg.min(d.start(1.)).floor()),
  ),
  7 | 8 => (12f32.max(d.early_deg.ceil()), 36.),
  2 | 9..=12 => (50., 200.),
  3 | 6 => (0., 20.),
  4 => (0., 100.),
  _ => (2., 12f32.min(d.early_deg.ceil() - 1.)),
 }
}
impl Desk {
 pub(super) fn adjustment_name(&self, i: usize) -> &str {
  if i < GAIN {
   return self.msg(NAMES[i]);
  }
  self.msg([M::HeadYaw, M::HeadPitch, M::EyeYaw, M::EyePitch][i - GAIN])
 }
 pub(super) fn target(&self, i: usize, v: f32) -> Option<Key> {
  let (_, _, current) = self.range(i)?;
  let k = Key::Step(i, (v - current.round()) as i32);
  self.change(k).map(|_| k)
 }
 pub(super) fn range(&self, i: usize) -> Option<(f32, f32, f32)> {
  let blend = self.panel.blend;
  if !blend.driving.is_some_and(|d| d.enabled) {
   return Some((0., 200., *gains(blend).get(i.checked_sub(GAIN)?)?));
  }
  let d = blend.driving?;
  let (a, b) = limits(d, i);
  Some((a, b, *values(d).get(i)?))
 }
 fn track_geometry(&self) -> (f32, f32) {
  if self.page == Page::Basic && self.panel.blend.driving.is_some_and(|d| d.enabled) {
   (666., 290.)
  } else {
   (586., 370.)
  }
 }
 pub fn slider(&self, i: usize, x: f32) -> Option<Key> {
  let (a, b, _) = self.range(i)?;
  let (start, span) = self.track_geometry();
  self.target(i, (a + (b - a) * ((x - start) / span).clamp(0., 1.)).round())
 }
 pub fn shortcut(&self, focus: Option<Key>, key: winit::keyboard::NamedKey, shift: bool) -> Option<Key> {
  use winit::keyboard::NamedKey::*;
  let Key::Range(i) = focus? else { return None };
  let (a, b, current) = self.range(i)?;
  if a > b {
   return None;
  }
  let v = current.round();
  let step = if shift { 10. } else { 1. };
  self.target(
   i,
   match key {
    ArrowRight | ArrowUp => v + step,
    ArrowLeft | ArrowDown => v - step,
    Home => a,
    End => b,
    PageUp => v + 10.,
    PageDown => v - 10.,
    _ => return None,
   }
   .clamp(a, b),
  )
 }
}

impl Desk {
 /// How to get tracking going. Only offer U.N. Motion where it can be the answer.
 fn input_step(&self) -> Key {
  if app::get_runtime_snapshot(&self.state).input_source == InputSource::UnmfZ && self.motion_found {
   Key::OpenMotion
  } else {
   Key::CheckInput
  }
 }
 #[allow(clippy::too_many_arguments)]
 fn key_action(&self, ui: &mut Ui<Key>, top: unuit::Bounds, action: Option<Key>, label: &str, index: Option<usize>, gold: bool) {
  let theme = self.style.theme.resolve_daily(self.os, None);
  let pal = palette(theme, self.style.richness);
  let s = pal.s;
  #[cfg(windows)]
  if let Some(i) = index.filter(|_| self.keys.enabled) {
   use unuit::widgets::ButtonState::*;
   let h = if i == 1 { 63. } else { 62. };
   let full = top.local(0., 0., top.w, h);
   let cap = top.local(0., top.h, top.w, h - top.h);
   let (a, af) = action.map(|id| ui.control(id, top)).unwrap_or((Disabled, false));
   let (e, ef) = ui.control(Key::Edit(super::bindings::Edit::Cap(i)), cap);
   let primary = gold && a != Disabled;
   let gk = pal.gold_key;
   let ink = if primary {
    gk.ink
   } else if a == Disabled {
    pal.soft
   } else {
    s.text
   };
   let face = if primary { gk.face_top } else { pal.card };
   let shade = controls::mix(pal.card, pal.card_border, 40);
   ui.paint(Fill(full, 8., shade));
   ui.paint(Fill(top, 8., face));
   ui.paint(Fill(top.local(0., top.h - 8., top.w, 8.), 0., if primary { gk.face_bottom } else { face }));
   ui.paint(Stroke(full, 8., 1., if primary { gk.bevel } else { pal.card_border }));
   ui.paint(Fill(
    top.local(0., top.h - 1., top.w, 1.),
    0.,
    if primary { gk.bevel } else { pal.line },
   ));
   if primary {
    ui.paint(Fill(top.local(10., 1., (top.w - 20.).max(0.), 1.), 0., controls::mix(gk.face_top, gk.specular, 55)));
   }
   ui.paint(Text(top, Button, label, ink));
   let hot = matches!(e, Hover | Pressed);
   let lift = if e == Pressed { 2. } else { 0. };
   let key = cap.local(5., 3. + lift, cap.w - 28., cap.h - 7.);
   ui.paint(Fill(key.local(0., 2. - lift, key.w, key.h), 4., pal.card_border));
   ui.paint(Fill(key, 4., s.surface));
   let name = self.keys.cap(i);
   ui.paint(Text(key, Button, &name, if name.starts_with('!') { s.focus } else { s.text }));
   // Pencil in logical units, independent of the installed icon fonts.
   let icon = if hot || ef { s.focus } else { pal.soft };
   let x = cap.x + cap.w - 18.;
   let y = cap.y + cap.h * 0.5 + 5. + lift;
   for t in [0., 2., 3., 4., 5., 6., 7., 8., 11.5] {
    ui.paint(Dot(x + t, y - t, if t == 0. { 1. } else { 2. }, icon));
   }
   for (rect, state, focused, color) in [(top, a, af, ink), (cap, e, ef, s.text)] {
    if focused || matches!(state, Hover | Pressed) {
     let inset = if state == Pressed { 3. } else { 1.5 };
     ui.paint(Stroke(
      rect.local(inset, inset, rect.w - 2. * inset, rect.h - 2. * inset),
      5.,
      if focused { 2. } else { 1. },
      if focused && rect.y != top.y { s.focus } else { color },
     ));
    }
   }
   return;
  }
  controls::gold_button(ui, top, action, label, gold, &pal);
 }
}
