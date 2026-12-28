//! Host-owned data and storage. No renderer, package I/O or desktop session required.
use unuit::{
	area,
	input::{Interaction, Regions},
};

fn main() {
	let window = area(0., 0., 640., 360.).inset(16., 16.);
	let (_, list) = window.split_top(32., 8.);
	let packages = ["Editor", "Player", "Tools"];
	let mut rows = [("", unuit::Bounds::default()); 3];
	for ((row, name), bounds) in rows.iter_mut().zip(packages).zip(list.grid(1, packages.len(), 6.)) {
		*row = (name, bounds);
	}
	let keys = Regions(&rows);
	let mut input = Interaction::default();
	input.press(keys.hit(128., 203.));
	let selected = input.release(keys.hit(128., 203.));
	assert_eq!(selected, Some("Player"));
	input.keyboard_focus(keys.step(input.focus(), false));
	assert_eq!(input.visible_focus(), Some("Tools"));
	assert_eq!(keys.hit(128., 150.), None); // gap between rows
	println!("Selected {}", selected.unwrap());
}
