use super::{host::Result, Phase, View};
use unuit_d2d::{area, Align, Alpha, Canvas, Color, Font};

pub(super) struct Renderer {
 pub canvas: Canvas,
 pub width: u32,
 pub height: u32,
 pub dpi: u32,
 title: Font,
 detail: Font,
 labels: [String; 10],
}
impl Renderer {
 #[cfg(test)]
 pub fn new(dpi: u32) -> Result<Self> {
  let locale = crate::overlay_language::locale();
  Self::localized(dpi, &locale)
 }
 pub fn localized(dpi: u32, locale: &str) -> Result<Self> {
  let width = 320 * dpi / 96;
  let height = 224 * dpi / 96;
  let canvas = Canvas::new(width, height, dpi as f32, Alpha::Premultiplied)?;
  let title = canvas.font("Yu Gothic UI", locale, 17., true, Align::Center)?;
  let detail = canvas.font("Yu Gothic UI", locale, 13., false, Align::Center)?;
  let labels = crate::overlay_language::labels(locale);
  Ok(Self {
   canvas,
   width,
   height,
   dpi,
   title,
   detail,
   labels,
  })
 }
 pub fn draw(&mut self, v: View) -> Result<()> {
  let (x, y) = self.canvas.bounds().center();
  let dark = Color::rgba(0x051526, 235);
  let white = Color::rgb(0xf7fcff);
  let accent = Color::rgb(if matches!(v.phase, Phase::Timeout | Phase::SendOff) {
   0xffba72
  } else {
   0x57ebd9
  });
  let active = matches!(v.phase, Phase::Prepare | Phase::Measuring);
  let label = &self.labels[match v.phase {
   Phase::Prepare => 0,
   Phase::Measuring => 1,
   Phase::Review => 2,
   Phase::Applied => 3,
   Phase::Timeout => 4,
   Phase::SendOn => 7,
   Phase::SendOff => 8,
   Phase::Restored => 9,
  }];
  let text = if active {
   format!("{}   {}.{} s", label, v.tenths / 10, v.tenths % 10)
  } else {
   label.clone()
  };
  self.canvas.draw(Color::TRANSPARENT, |f| {
   if active {
    f.disc((x, y), 41., Color::rgba(0x041424, 176))?;
    f.circle((x, y), 37., 3., Color::rgba(0xffffff, 60))?;
    f.arc((x, y), 37., v.progress, 3., accent)?;
    for (dx, dy) in [(0., 1.), (0., -1.), (1., 0.), (-1., 0.)] {
     f.line((x + dx * 7., y + dy * 7.), (x + dx * 23., y + dy * 23.), 2., white)?;
    }
    f.disc((x, y), 2., white)?;
    if let Some([yaw, pitch]) = v.aim {
     // A direction cue relative to the old neutral, not a gaze pixel estimate.
     let scale = 2.0_f32.min(28. / yaw.hypot(pitch).max(1.));
     let (a, b) = (x + yaw * scale, y - pitch * scale);
     for sign in [-1., 1.] {
      let ends = ((a - 5., b - sign * 5.), (a + 5., b + sign * 5.));
      f.line(ends.0, ends.1, 4., dark)?;
      f.line(ends.0, ends.1, 2., accent)?;
     }
    }
    f.fill(area(x - 138., y + 48., 276., 56.), 12., dark)?;
    f.text(&self.title, &text, area(x - 136., y + 50., 272., 28.), white)?;
    f.text(
     &self.detail,
     &self.labels[if v.aim.is_some() { 6 } else { 5 }],
     area(x - 134., y + 76., 268., 23.),
     accent,
    )?;
   } else {
    // Keep output notices above a concurrent calibration reticle.
    let y = if matches!(v.phase, Phase::SendOn | Phase::SendOff) {
     y - 140.
    } else {
     y
    };
    f.fill(area(x - 140., y + 48., 280., 40.), 12., dark)?;
    f.text(&self.title, &text, area(x - 137., y + 48., 274., 40.), accent)?;
   }
   Ok(())
  })?;
  Ok(())
 }
}

#[cfg(test)]
impl Renderer {
 pub(super) fn check_labels(&self) {
  for (i, label) in self.labels.iter().enumerate() {
   assert!(!label.is_empty() && !label.starts_with("overlay."), "{label}");
   let text = if i < 2 { format!("{label}   3.0 s") } else { label.clone() };
   let (w, h) = if i < 5 || i >= 7 {
    self.title.measure(&text)
   } else {
    self.detail.measure(&text)
   }
   .unwrap();
   assert!(w < 268. && h <= 28., "{text} {w} x {h}");
  }
 }
}
