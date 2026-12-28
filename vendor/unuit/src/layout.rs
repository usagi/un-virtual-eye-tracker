//! Fixed tracks with flexible remainder and equal cells.
use crate::{Bounds, area};
impl Bounds {
	pub fn inset(self, dx: f32, dy: f32) -> Self {
		let x = dx.min(self.w * 0.5);
		let y = dy.min(self.h * 0.5);
		self.local(x, y, self.w - 2. * x, self.h - 2. * y)
	}
	pub fn split_left(self, width: f32, gap: f32) -> (Self, Self) {
		let w = width.clamp(0., self.w.max(0.));
		let used = (w + gap.max(0.)).min(self.w);
		(self.local(0., 0., w, self.h), self.local(used, 0., self.w - used, self.h))
	}
	pub fn split_top(self, height: f32, gap: f32) -> (Self, Self) {
		let h = height.clamp(0., self.h.max(0.));
		let used = (h + gap.max(0.)).min(self.h);
		(self.local(0., 0., self.w, h), self.local(0., used, self.w, self.h - used))
	}
	/// Equal-size, row-major cells. An empty grid produces no items.
	pub fn grid(self, columns: usize, rows: usize, gap: f32) -> impl ExactSizeIterator<Item = Self> {
		let count = columns.checked_mul(rows).unwrap_or(0);
		let gap = gap.max(0.);
		let side = |n: usize, span: f32| {
			let g = gap.min(span.max(0.) / n.saturating_sub(1).max(1) as f32);
			let size = ((span - g * n.saturating_sub(1) as f32) / n.max(1) as f32).max(0.);
			(size, size + g)
		};
		let (w, dx) = side(columns, self.w);
		let (h, dy) = side(rows, self.h);
		(0..count).map(move |i| {
			let col = i % columns;
			let row = i / columns;
			let x = self.x + col as f32 * dx;
			let y = self.y + row as f32 * dy;
			let right = if col + 1 == columns {
				self.right()
			} else if gap == 0. {
				self.x + (col + 1) as f32 * dx
			} else {
				x + w
			};
			let bottom = if row + 1 == rows {
				self.bottom()
			} else if gap == 0. {
				self.y + (row + 1) as f32 * dy
			} else {
				y + h
			};
			area(x, y, (right - x).max(0.), (bottom - y).max(0.))
		})
	}
	/// Project a rectangle from a source coordinate system, preserving aspect and centering.
	pub fn project(self, source: Bounds, item: Bounds) -> Option<Self> {
		if source.w <= 0. || source.h <= 0. || self.w <= 0. || self.h <= 0. {
			return None;
		}
		let scale = (self.w / source.w).min(self.h / source.h);
		let (x, y) = self.center();
		let (sx, sy) = source.center();
		Some(area(
			x + (item.x - sx) * scale,
			y + (item.y - sy) * scale,
			item.w * scale,
			item.h * scale,
		))
	}
}
#[test]
fn tracks() {
	let b = area(20., 10., 200., 80.);
	assert_eq!(b.grid(0, 2, 10.).len(), 0);
	assert_eq!(b.grid(3, 2, 5.).last().unwrap().right(), b.right());
	assert_eq!(b.split_left(210., 5.).1.w, 0.);
	assert_eq!(b.inset(200., 80.).center(), b.center());
	assert_eq!(
		b.project(area(-50., 0., 100., 40.), area(-50., 0., 50., 40.)).unwrap(),
		area(20., 10., 100., 80.)
	);
}

/// A zero-based viewport for equally sized rows. Reconstruct with the previous
/// first index when the filtered count or capacity changes. All operations are O(1).
///
/// ```
/// use unuit::{area, layout::RowWindow};
/// let mut rows = RowWindow::new(6, 4, 0);
/// rows.reveal(4);
/// assert_eq!(rows.visible(), 1..5);
/// // Keep the full grid capacity even if there are fewer items.
/// let list = area(0., 0., 200., 120.);
/// let mut cells = rows.visible().zip(list.grid(1, 4, 0.));
/// assert_eq!(cells.next(), Some((1, area(0., 0., 200., 30.))));
/// ```
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct RowWindow {
	first: usize,
	total: usize,
	capacity: usize,
}

impl RowWindow {
	/// Empty lists and zero capacity always produce 0..0.
	pub fn new(total: usize, capacity: usize, first: usize) -> Self {
		let mut rows = Self { first: 0, total, capacity };
		rows.first = first.min(rows.max_first());
		rows
	}

	fn max_first(self) -> usize {
		if self.capacity == 0 {
			0
		} else {
			self.total.saturating_sub(self.capacity)
		}
	}

	pub fn first(self) -> usize {
		self.first
	}

	/// Absolute indices into the current list, end exclusive.
	pub fn visible(self) -> core::ops::Range<usize> {
		self.first..self.first + self.capacity.min(self.total)
	}

	/// Positive deltas move toward the end, negative deltas toward the start.
	pub fn scroll(&mut self, delta: isize) {
		self.first = self.first.saturating_add_signed(delta).min(self.max_first());
	}

	/// Move the minimum distance required. Ignore missing indices and zero capacity.
	pub fn reveal(&mut self, index: usize) {
		if index < self.total && self.capacity != 0 {
			self.first = self.first.clamp((index + 1).saturating_sub(self.capacity), index);
		}
	}
}

#[test]
fn row_window_navigation() {
	let mut rows = RowWindow::new(6, 4, 0);
	assert_eq!(rows.visible(), 0..4);
	rows.reveal(4);
	assert_eq!(rows.visible(), 1..5);
	rows.reveal(2);
	assert_eq!(rows.first(), 1);
	rows.scroll(isize::MAX);
	assert_eq!(rows.visible(), 2..6);
	assert_eq!(RowWindow::new(2, 4, rows.first()).visible(), 0..2);
	rows.reveal(1);
	assert_eq!(rows.first(), 1);
	rows.scroll(isize::MIN);
	assert_eq!(rows.first(), 0);
	rows.reveal(6);
	assert_eq!(rows.first(), 0);
}

#[test]
fn row_window_limits() {
	let max = usize::MAX;
	for (total, capacity) in [(0, 4), (4, 0), (0, 0), (max, 0)] {
		let mut rows = RowWindow::new(total, capacity, max);
		rows.scroll(1);
		rows.reveal(3);
		assert_eq!(rows.visible(), 0..0);
	}
	let mut rows = RowWindow::new(max, 4, 0);
	rows.reveal(max - 1);
	rows.scroll(isize::MAX);
	rows.reveal(max);
	assert_eq!(rows.visible(), max - 4..max);
	assert_eq!(RowWindow::new(max, max, max).visible(), 0..max);
}
