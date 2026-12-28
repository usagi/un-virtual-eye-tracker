//! Visual roles for the native settings workspace. Action IDs are also hit targets.
use super::*;
use setup::Action as A;
use unuit::{
 Bounds,
 theme::Surface,
 widgets::{ButtonState, surface, toggle},
};
pub(super) fn control(ui: &mut Ui<Key>, b: Bounds, id: A, label: &str, selected: bool, pal: &cockpit::Palette) {
 let s = pal.s;
 let nav = matches!(id, A::Open(_));
 let choice = matches!(id, A::Source(_) | A::Topic(_) | A::Backend(_) | A::Process(_));
 let switch = matches!(id, A::Forward | A::Filter | A::Smooth | A::Spike | A::Invert(_) | A::Reset);
 let field = matches!(id, A::Edit(_));
 if !(nav || choice || field || switch) {
  gold_button(ui, b, Some(Key::Setup(id)), label, selected, pal);
  return;
 }
 let (state, focus) = ui.control(Key::Setup(id), b);
 let r = 8.;
 if focus {
  surface::focus(b, r, s, |p| ui.paint(p))
 }
 let pressed = state == ButtonState::Pressed;
 let hover = state != ButtonState::Ready;
 if field {
  let fill = mix(pal.bg, pal.card, if pal.is_dark { 42 } else { 88 });
  let edge = if hover { pal.gold } else { pal.card_border };
  ui.paint(Fill(b, r, fill));
  ui.paint(Stroke(b, r, 1., edge));
  ui.paint(Fill(
   b.local(8., b.h - 2.5, (b.w - 16.).max(0.), if hover { 2. } else { 1. }),
   0.,
   if hover { pal.gold } else { pal.line },
  ));
  ui.paint(Text(b, Button, label, pal.text));
 } else if switch {
  let (track, cx) = toggle(b.local(b.w - 65., 0., 60., b.h), selected, 1.);
  if hover {
   ui.paint(Stroke(b, r, 1., mix(pal.card_border, pal.gold, 50)))
  }
  let cy = track.center().1;
  if selected {
   ui.paint(Fill(track, 13., mix(pal.bg, pal.gold, if pal.is_dark { 34 } else { 28 })));
   ui.paint(Stroke(track, 13., 1.2, pal.gold));
   ui.paint(Dot(cx, cy, 9.2, pal.gold));
   ui.paint(Dot(cx - 1.5, cy - 1.5, 2.8, mix(pal.gold, 0xffffff, 55)));
  } else {
   ui.paint(Fill(track, 13., mix(pal.bg, pal.card, 45)));
   ui.paint(Stroke(track, 13., 1.2, if hover { pal.gold } else { pal.card_border }));
   ui.paint(Dot(cx, cy, 8.8, pal.soft));
  }
  ui.paint(Text(b.local(0., 0., b.w - 68., b.h), Button, label, pal.text));
 } else if nav {
  if selected {
   ui.paint(Fill(b, r, mix(pal.card, pal.gold, if pal.is_dark { 16 } else { 14 })));
   ui.paint(Stroke(b, r, 1., mix(pal.card_border, pal.gold, 42)));
   ui.paint(Fill(b.local(0., 5., 3., (b.h - 10.).max(0.)), 1.5, pal.gold));
   ui.paint(Text(b, Button, label, pal.gold));
  } else {
   if hover {
    ui.paint(Fill(b, r, mix(pal.card, s.text, if pressed { 14 } else { 8 })));
    ui.paint(Stroke(b, r, 1., mix(pal.card_border, pal.gold, 35)));
   }
   ui.paint(Text(b, Button, label, if hover { pal.text } else { pal.soft }));
  }
 } else if selected {
  chosen(ui, b, label, pressed, hover, pal);
 } else {
  let base_fill = mix(pal.card, s.text, if pal.is_dark { 5 } else { 3 });
  let fill = mix(
   base_fill,
   s.text,
   match (pressed, hover) {
    (true, _) => if pal.is_dark { 14 } else { 10 },
    (_, true) => if pal.is_dark { 9 } else { 6 },
    _ => 0,
   },
  );
  let border = if hover {
   mix(pal.card_border, pal.gold, 45)
  } else {
   pal.card_border
  };
  ui.paint(Fill(b, r, fill));
  ui.paint(Stroke(b, r, 1., border));
  if pal.richness != Richness::UnSimple {
   ui.paint(Fill(b.local(6., 1., (b.w - 12.).max(0.), 1.), 0., mix(fill, pal.edge_highlight, 35)));
  }
  ui.paint(Text(b.local(0., if pressed { 1. } else { 0. }, b.w, b.h), Button, label, pal.text));
 }
}
pub(super) fn mix(a: u32, b: u32, percent: u32) -> u32 {
 [0, 8, 16]
  .into_iter()
  .map(|n| ((((a >> n) & 255) * (100 - percent) + ((b >> n) & 255) * percent) / 100) << n)
  .sum()
}

pub struct Placement {
 pub plan: unuit_ui::Plan,
 pub scroll: f32,
 pub anchor: (f32, f32),
 pub bounds: Bounds,
}
pub fn editor(ui: &mut Ui<Key>, e: &setup::Editing, b: Bounds, s: Surface, accent: u32) -> bool {
 use unuit_text::TextMode::Natural;
 let display = e.field.display();
 let text = display.text.as_ref();
 let mut saved = e.placement.borrow_mut();
 let previous = saved.take().map_or(0., |p| p.scroll);
 let Ok(shape) = ui.prepare(Label, text, Natural) else {
  return false;
 };
 // Widths come from the same shaped run as the label. Group multi-glyph characters.
 let mut advances = vec![0f32; text.len() + 1];
 for line in shape.lines() {
  for glyph in line.glyphs() {
   advances[glyph.bytes.start] += glyph.advance;
  }
 }
 let mut i = 0;
 let Ok(plan) = unuit_ui::Plan::new(text, unuit_ui::Mode::Natural, |g| {
  let start = i;
  i += g.len();
  advances[start..i].iter().sum()
 }) else {
  return false;
 };
 // Reveal the preedit start first, then give the IME caret final priority.
 let previous = display
  .composing
  .as_ref()
  .and_then(|r| plan.lines().next()?.reveal(r.start, previous, b.w).ok())
  .unwrap_or(previous);
 let Ok(geo) = e.field.geometry(&plan, b.w, previous) else {
  return false;
 };
 let line = plan.lines().next().unwrap();
 let first = line.hit(geo.scroll);
 let left = line.x(first).unwrap();
 let end = line.hit(left + b.w);
 // Keep complete graphemes at both edges; the field has 16 DIP padding.
 let x = b.x + left - geo.scroll;
 if let Some(r) = geo.selection {
  ui.paint(Fill(b.local(r.start, 0., r.end - r.start, b.h), 3., mix(s.surface, accent, 32)));
 }
 if end > first {
  let Ok(run) = ui.prepare(Label, &text[first..end], Natural) else {
   return false;
  };
  if ui.paint_plan(area(x, b.y + 3., b.w + 14., b.h), &run, s.text).is_err() {
   return false;
  }
 }
 if let Some(r) = geo.underline {
  ui.paint(Fill(b.local(r.start, b.h - 2., r.end - r.start, 2.), 0., accent));
 }
 if let Some(caret) = geo.caret {
  ui.paint(Fill(b.local(caret, 1., 2., b.h - 2.), 0., s.text));
 }
 *saved = Some(Placement {
  plan,
  scroll: geo.scroll,
  anchor: (b.x + geo.anchor, b.y),
  bounds: b,
 });
 true
}

/// The current choice. An amber outline and a mark, never the solid gold of a next step.
fn chosen(ui: &mut Ui<Key>, b: Bounds, label: &str, pressed: bool, hot: bool, pal: &cockpit::Palette) {
 let r = 8.;
 let depth = if pal.is_dark { 18 } else { 14 } + if hot { 6 } else { 0 };
 ui.paint(Fill(b, r, mix(pal.card, pal.gold, depth)));
 ui.paint(Stroke(b, r, 1.6, pal.gold));
 ui.paint(Fill(b.local(b.w * 0.5 - 14., b.h - 4.5, 28., 2.5), 1.2, pal.gold));
 ui.paint(Text(b.local(0., if pressed { 1. } else { 0. }, b.w, b.h), Button, label, pal.text));
}

// Keep product actions and hit targets stable. A selected mode is not a primary action.
pub(super) fn instrument(
 ui: &mut Ui<Key>,
 b: Bounds,
 id: Option<Key>,
 label: &str,
 selected: bool,
 pal: &cockpit::Palette,
) {
 let s = pal.s;
 let Some(key) = id else {
  ui.button(b, None, label, false, s);
  // Locked during a turn or calibration. Keep the current choice identifiable.
  if selected {
   ui.paint(Fill(b.local(10., b.h - 4., b.w - 20., 2.), 1., pal.gold));
  }
  return;
 };
 let (state, focus) = ui.control(key, b);
 let pressed = state == ButtonState::Pressed;
 let hot = state != ButtonState::Ready;
 let field = matches!(key, Key::Setup(_));
 let r = 8.;
 if focus {
  surface::focus(b, r, s, |cmd| ui.paint(cmd))
 }
 if selected && !field {
  chosen(ui, b, label, pressed, hot, pal);
  return;
 }
 let ink = if hot { s.text } else { s.text };
 let base_fill = if field {
  mix(pal.bg, pal.card, 88)
 } else {
  mix(pal.card, s.text, if pal.is_dark { 5 } else { 3 })
 };
 let fill = mix(
  base_fill,
  s.text,
  match (pressed, hot) {
   (true, _) => if pal.is_dark { 14 } else { 10 },
   (_, true) => if pal.is_dark { 9 } else { 6 },
   _ => 0,
  },
 );
 let border = if hot {
  mix(pal.card_border, pal.gold, 45)
 } else {
  pal.card_border
 };
 ui.paint(Fill(b, r, fill));
 ui.paint(Stroke(b, r, 1., border));
 if field || pressed {
  ui.paint(Fill(b.local(6., b.h - 3., (b.w - 12.).max(0.), 1.), 0., if hot { pal.gold } else { pal.line }));
 } else if pal.richness != Richness::UnSimple {
  ui.paint(Fill(b.local(6., 1., (b.w - 12.).max(0.), 1.), 0., mix(fill, pal.edge_highlight, 35)));
 }
 ui.paint(Text(b.local(0., if pressed { 1. } else { 0. }, b.w, b.h), Button, label, ink));
}

// 1-B complete pill Warm Gold Key for primary actions; calm glass pill for secondary.
pub(super) fn gold_button(ui: &mut Ui<Key>, b: Bounds, id: Option<Key>, label: &str, primary: bool, pal: &cockpit::Palette) {
 let r = (b.h * 0.5).min(22.);
 let Some(key) = id else {
  let fill = mix(pal.card, pal.bg, 35);
  ui.paint(Fill(b, r, fill));
  ui.paint(Stroke(b, r, 1., mix(pal.card_border, pal.bg, 35)));
  ui.paint(Text(b, Button, label, pal.soft));
  return;
 };
 let (state, focus) = ui.control(key, b);
 let pressed = state == ButtonState::Pressed;
 let hot = state != ButtonState::Ready;
 if focus {
  surface::focus(b, r, pal.s, |cmd| ui.paint(cmd))
 }
 if primary {
  let gk = pal.gold_key;
  let top = if pressed {
   mix(gk.face_bottom, gk.bevel, 18)
  } else if hot {
   mix(gk.face_top, gk.specular, 18)
  } else {
   gk.face_top
  };
  let bot = if pressed {
   mix(gk.face_bottom, gk.bevel, 28)
  } else if hot {
   mix(gk.face_top, gk.face_bottom, 60)
  } else {
   gk.face_bottom
  };
  let border = if hot { gk.specular } else { gk.bevel };
  ui.canvas(|c| {
   if pal.richness == Richness::UnRich {
    c.glow_radii(b, [r; 4], 4.5, gk.face_top, if hot { 0.24 } else { 0.14 });
   }
   c.rect_radii_gradient(b, [r; 4], top, bot, 90., 1.);
   c.rect_radii_alpha(b, [r; 4], border, 1., 1.15);
   if pal.richness != Richness::UnSimple {
    c.rect_radii_alpha(
     b.local(r, 1.5, (b.w - r * 2.).max(0.), 1.),
     [0.; 4],
     gk.specular,
     0.48,
     0.,
    );
   }
  });
  ui.paint(Text(b.local(0., if pressed { 1. } else { 0. }, b.w, b.h), Button, label, gk.ink));
 } else {
  let fill = mix(
   pal.card,
   pal.s.text,
   match (pressed, hot) {
    (true, _) => 14,
    (_, true) => 9,
    _ => 3,
   },
  );
  let border = if hot { pal.gold } else { pal.card_border };
  ui.canvas(|c| {
   c.rect_radii_alpha(b, [r; 4], fill, if pal.richness == Richness::UnSimple { 1. } else { 0.88 }, 0.);
   c.rect_radii_alpha(b, [r; 4], border, 1., 1.);
   if pal.richness != Richness::UnSimple {
    c.rect_radii_alpha(
     b.local(r, 1.5, (b.w - r * 2.).max(0.), 1.),
     [0.; 4],
     pal.edge_highlight,
     0.28,
     0.,
    );
   }
  });
  ui.paint(Text(b.local(0., if pressed { 1. } else { 0. }, b.w, b.h), Button, label, pal.s.text));
 }
}

// 3-A full-moon slider knob.
pub(super) fn dial(ui: &mut Ui<Key>, x: f32, y: f32, color: u32, pal: &cockpit::Palette) {
 if pal.richness != Richness::UnSimple {
  ui.paint(Dot(x, y, 9.5, mix(pal.card, color, 26)));
 }
 ui.paint(Dot(x, y, 6.8, pal.card));
 ui.paint(Dot(x, y, 5.6, color));
 ui.paint(Dot(x - 1.2, y - 1.2, 2.2, mix(color, 0xffffff, 55)));
}
