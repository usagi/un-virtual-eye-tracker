//! Renderer-neutral widget styles, with no assumptions about an event loop.
use crate::{Bounds, area, theme::Palette};
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum ButtonState {
	Disabled,
	Ready,
	Hover,
	Pressed,
}
#[derive(Clone, Copy, Debug)]
pub enum Tone {
	Neutral,
	Good,
	Working,
	Warning,
}
impl Tone {
	pub const fn color(self, p: &Palette) -> u32 {
		match self {
			Self::Neutral => p.muted,
			Self::Good => p.success,
			Self::Working => p.working,
			Self::Warning => p.warning,
		}
	}
}
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ButtonStyle {
	pub fill: u32,
	pub ink: u32,
	pub border: Option<u32>,
	pub offset: f32,
}
impl ButtonState {
	pub fn style(self, p: &Palette, primary: bool) -> ButtonStyle {
		let hot = matches!(self, Self::Hover | Self::Pressed);
		let (fill, ink, border) = if self == Self::Disabled {
			(p.disabled, p.on_disabled, None)
		} else if primary {
			(if hot { p.accent_hover } else { p.accent }, p.on_accent, None)
		} else {
			(
				if hot { p.hover } else { p.raised },
				p.text,
				Some(if hot { p.accent } else { p.outline }),
			)
		};
		ButtonStyle {
			fill,
			ink,
			border,
			offset: if self == Self::Pressed { 2. } else { 0. },
		}
	}
}
pub fn toggle(b: Bounds, on: bool, progress: f32) -> (Bounds, f32) {
	let (x, y) = b.center();
	let t = progress.clamp(0., 1.);
	(area(x - 24., y - 13., 48., 26.), x - 11. + 22. * if on { t } else { 1. - t })
}
#[test]
fn custom() {
	let p = Palette {
		accent: 123,
		..crate::theme::DARK
	};
	assert_eq!(ButtonState::Ready.style(&p, true).fill, 123);
	assert_eq!(ButtonState::Disabled.style(&p, true).fill, p.disabled);
	assert_eq!(toggle(area(0., 0., 48., 26.), true, 1.).1, 35.);
}

/// Renderer maps these roles to its own font handles and alignment.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TextRole {
	Label,
	Button,
	Status,
	Value,
}

/// Commands are consumed synchronously. All coordinates are logical units.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Paint<'a> {
	Fill(Bounds, f32, u32),
	Stroke(Bounds, f32, f32, u32),
	Dot(f32, f32, f32, u32),
	Text(Bounds, TextRole, &'a str, u32),
}

/// Standard controls. The sink can paint immediately without storing a display list.
pub struct Painter<'a, F> {
	pub palette: &'a Palette,
	pub metrics: &'a crate::theme::Metrics,
	pub emit: F,
}
impl<F: FnMut(Paint<'_>)> Painter<'_, F> {
	pub fn button(&mut self, b: Bounds, text: &str, primary: bool, state: ButtonState) {
		let style = state.style(self.palette, primary);
		let r = self.metrics.button_radius;
		(self.emit)(Paint::Fill(b, r, style.fill));
		if let Some(col) = style.border {
			(self.emit)(Paint::Stroke(b, r, 1., col));
		}
		let dy = style.offset.min(b.h);
		(self.emit)(Paint::Text(b.local(0., dy, b.w, b.h - dy), TextRole::Button, text, style.ink));
	}
	pub fn status(&mut self, b: Bounds, text: &str, tone: Tone) {
		let col = tone.color(self.palette);
		(self.emit)(Paint::Dot(b.x + 4., b.center().1, 3.5, col));
		(self.emit)(Paint::Text(b.local(15., 0., (b.w - 15.).max(0.), b.h), TextRole::Status, text, col));
	}
	pub fn toggle(&mut self, b: Bounds, on: bool, hot: bool, progress: f32) {
		let p = self.palette;
		let (track, x) = toggle(b, on, progress);
		(self.emit)(Paint::Fill(track, 13., if on { p.accent } else { p.border }));
		if hot {
			(self.emit)(Paint::Stroke(track, 13., 1.5, p.text));
		}
		(self.emit)(Paint::Dot(x, b.center().1, 10., if on { p.on_accent } else { p.text }));
	}
	/// b is the pointer track. Reserve 29 units above for the caption and value.
	pub fn slider(&mut self, b: Bounds, title: &str, value: &str, fraction: f32, active: bool) {
		let p = self.palette;
		let width = b.w * fraction.clamp(0., 1.);
		let x = b.x + width;
		let y = b.center().1;
		let field = b.local((b.w - 74.).max(0.), -29., 74f32.min(b.w), 26.);
		let label = b.local(0., -28., (b.w - field.w - self.metrics.gap).clamp(0., 240.), 26.);
		(self.emit)(Paint::Text(label, TextRole::Label, title, p.text));
		(self.emit)(Paint::Fill(field, 7., p.field));
		(self.emit)(Paint::Text(field, TextRole::Value, value, p.accent));
		(self.emit)(Paint::Fill(area(b.x, y - 2., b.w, 4.), 2., p.border));
		if width > 0. {
			(self.emit)(Paint::Fill(area(b.x, y - 2., width, 4.), 2., p.accent));
		}
		if active {
			(self.emit)(Paint::Dot(x, y, 13., p.halo));
		}
		(self.emit)(Paint::Dot(x, y, 8., p.accent));
		(self.emit)(Paint::Dot(x, y, 3., p.on_accent));
	}
}
impl ButtonState {
	pub fn resolve(enabled: bool, hot: bool, pressed: bool) -> Self {
		match (enabled, hot, pressed) {
			(false, _, _) => Self::Disabled,
			(_, false, _) => Self::Ready,
			(_, _, true) => Self::Pressed,
			_ => Self::Hover,
		}
	}
}
/// Pointer range is independent of the host's keyboard and persistence limits.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SliderScale(pub u16);
impl SliderScale {
	pub fn value(self, b: Bounds, x: f32) -> u16 {
		(f64::from(b.fraction(x) * f32::from(self.0)) + 0.5) as u16
	}
	pub fn fraction(self, value: u16) -> f32 {
		f32::from(value.min(self.0)) / f32::from(self.0.max(1))
	}
}
#[test]
fn slider_range() {
	let b = area(5., 10., 100., 30.);
	for max in [0, 100, 160] {
		let scale = SliderScale(max);
		for v in 0..=max {
			assert_eq!(scale.value(b, b.x + b.w * scale.fraction(v)), v);
		}
		assert_eq!(scale.value(b, -1.), 0);
		assert_eq!(scale.value(b, 110.), max);
	}
	assert_eq!(SliderScale(160).fraction(u16::MAX), 1.);
	assert_eq!(SliderScale(100).value(b, 5.5), 1);
}
#[test]
fn draw_commands() {
	use crate::theme::{DARK, STANDARD};
	let mut count = 0;
	let mut sink = Painter {
		palette: &DARK,
		metrics: &STANDARD,
		emit: |cmd: Paint<'_>| {
			if let Paint::Fill(b, _, _) | Paint::Text(b, _, _, _) = cmd {
				assert!(b.w >= 0. && b.h >= 0.);
			}
			count += 1;
		},
	};
	let b = area(0., 30., 48., 26.);
	sink.button(b, "OK", true, ButtonState::Ready);
	sink.toggle(b, true, true, 1.);
	sink.slider(b, "x", "1", 2., true);
	sink.status(b, "OK", Tone::Good);
	assert_eq!(count, 2 + 3 + 8 + 2);
	assert_eq!(ButtonState::resolve(false, true, true), ButtonState::Disabled);
}
