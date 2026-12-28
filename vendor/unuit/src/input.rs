use crate::Bounds;
pub struct Regions<'a, K>(pub &'a [(K, Bounds)]);
impl<K: Copy + PartialEq> Regions<'_, K> {
	pub fn hit(&self, x: f32, y: f32) -> Option<K> {
		self.0.iter().rev().find(|(_, b)| b.contains(x, y)).map(|(k, _)| *k)
	}
	pub fn get(&self, k: K) -> Option<Bounds> {
		self.0.iter().find(|(key, _)| *key == k).map(|(_, b)| *b)
	}
	pub fn step(&self, k: Option<K>, reverse: bool) -> Option<K> {
		let n = self.0.len();
		if n == 0 {
			return None;
		}
		let next = match self.0.iter().position(|(key, _)| Some(*key) == k) {
			None if reverse => n - 1,
			None => 0,
			Some(i) if reverse => (i + n - 1) % n,
			Some(i) => (i + 1) % n,
		};
		Some(self.0[next].0)
	}
}
#[test]
fn boundaries() {
	use crate::area;
	let a = area(1., 2., 4., 5.);
	let r = Regions(&[(1, a), (2, area(5., 2., 4., 5.))]);
	assert_eq!(r.hit(5., 4.), Some(2));
	assert_eq!(r.hit(9., 4.), None);
	assert_eq!(r.step(None, true), Some(2));
	assert_eq!(r.step(Some(2), false), Some(1));
	assert_eq!(a.fraction(-1.), 0.);
	assert_eq!(a.fraction(10.), 1.);
}

/// One pointer per surface. Pass targets from Regions::hit, including None outside.
/// The host owns OS capture and calls cancel on capture loss.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Interaction<K> {
	hover: Option<K>,
	focus: Option<K>,
	pressed: Option<K>,
	keyboard: bool,
}
impl<K> Default for Interaction<K> {
	fn default() -> Self {
		Self {
			hover: None,
			focus: None,
			pressed: None,
			keyboard: false,
		}
	}
}
impl<K: Copy + PartialEq> Interaction<K> {
	pub fn focus(&self) -> Option<K> {
		self.focus
	}
	pub fn visible_focus(&self) -> Option<K> {
		self.focus.filter(|_| self.keyboard)
	}
	pub fn pressed(&self) -> Option<K> {
		self.pressed
	}
	pub fn hot(&self, key: K) -> bool {
		self.hover == Some(key)
	}
	pub fn keyboard_focus(&mut self, target: Option<K>) {
		self.keyboard = true;
		self.focus = target;
	}
	/// Returns true if the hovered target changed.
	pub fn hover(&mut self, target: Option<K>) -> bool {
		let changed = self.hover != target;
		self.hover = target;
		changed
	}
	pub fn press(&mut self, target: Option<K>) {
		self.keyboard = false;
		self.focus = target;
		self.pressed = target;
	}
	/// Activate only when the release matches the original press.
	pub fn release(&mut self, target: Option<K>) -> Option<K> {
		self.pressed.take().filter(|k| Some(*k) == target)
	}
	pub fn cancel(&mut self) {
		self.pressed = None;
	}
	/// Call after replacing the list of enabled regions, before dispatching events.
	pub fn reconcile(&mut self, regions: Regions<'_, K>) {
		let valid = |k: &K| regions.get(*k).is_some();
		self.focus = self.focus.filter(valid);
		self.hover = self.hover.filter(valid);
		self.pressed = self.pressed.filter(valid);
	}
}
#[test]
fn interaction_lifecycle() {
	let mut state = Interaction::default();
	let a = Some(1);
	let b = Some(2);
	let bounds = crate::area(0., 0., 10., 10.);
	state.keyboard_focus(a);
	assert_eq!(state.visible_focus(), a);
	state.press(b);
	assert_eq!(state.visible_focus(), None);
	assert_eq!(state.focus(), b);
	assert!(state.hover(b));
	assert!(!state.hover(b));
	assert_eq!(state.release(a), None);
	state.press(b);
	state.cancel();
	assert_eq!(state.release(b), None);
	state.press(b);
	state.reconcile(Regions(&[(1, bounds)]));
	assert!(!state.hot(2));
	assert_eq!(state.focus(), None);
	assert_eq!(state.release(b), None);
	state.press(a);
	state.reconcile(Regions(&[(1, bounds)]));
	assert_eq!(state.release(a), a);
	assert_eq!(state.release(a), None);
}
