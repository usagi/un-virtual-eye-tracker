//! Allocation-free UI primitives. Coordinates are logical units, independent of DPI.
#![no_std]
#![forbid(unsafe_code)]

#[cfg(feature = "input")]
pub mod input;
#[cfg(feature = "layout")]
pub mod layout;
#[cfg(feature = "motion")]
pub mod motion;
#[cfg(feature = "theme")]
pub mod theme;
#[cfg(feature = "widgets")]
pub mod widgets;

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Bounds {
	pub x: f32,
	pub y: f32,
	pub w: f32,
	pub h: f32,
}
pub const fn area(x: f32, y: f32, w: f32, h: f32) -> Bounds {
	Bounds { x, y, w, h }
}
impl Bounds {
	pub const fn right(self) -> f32 {
		self.x + self.w
	}
	pub const fn bottom(self) -> f32 {
		self.y + self.h
	}
	pub const fn center(self) -> (f32, f32) {
		(self.x + self.w * 0.5, self.y + self.h * 0.5)
	}
	pub fn contains(self, x: f32, y: f32) -> bool {
		x >= self.x && x < self.right() && y >= self.y && y < self.bottom()
	}
	pub fn fraction(self, x: f32) -> f32 {
		if self.w > 0. { ((x - self.x) / self.w).clamp(0., 1.) } else { 0. }
	}
	pub const fn local(self, x: f32, y: f32, w: f32, h: f32) -> Self {
		area(self.x + x, self.y + y, w, h)
	}
}
#[test]
fn empty() {
	let r = Bounds::default();
	assert!(!r.contains(0., 0.));
	assert_eq!(r.fraction(0.), 0.);
}
