//! Semantic RGB colors (0xRRGGBB) and logical font roles. No native handles.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Palette {
	pub background: u32,
	pub panel: u32,
	pub raised: u32,
	pub border: u32,
	pub text: u32,
	pub muted: u32,
	pub accent: u32,
	pub on_accent: u32,
	pub accent_hover: u32,
	pub hover: u32,
	pub disabled: u32,
	pub on_disabled: u32,
	pub focus: u32,
	pub working: u32,
	pub success: u32,
	pub warning: u32,
	pub field: u32,
	pub halo: u32,
	pub outline: u32,
}
pub const DARK: Palette = Palette {
	background: 0x11151d,
	panel: 0x1b212c,
	raised: 0x252e3d,
	border: 0x42516a,
	text: 0xedf2fa,
	muted: 0xaab9cf,
	accent: 0x8dd9cd,
	on_accent: 0x112a27,
	accent_hover: 0xb3f6eb,
	hover: 0x354559,
	disabled: 0x171e29,
	on_disabled: 0x8291a7,
	focus: 0xffdcac,
	working: 0x98caff,
	success: 0x95e49b,
	warning: 0xffc389,
	field: 0x101823,
	halo: 0x345054,
	outline: 0x364355,
};
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Font {
	pub size: f32,
	pub bold: bool,
	pub center: bool,
}
pub const fn font(size: f32, bold: bool, center: bool) -> Font {
	Font { size, bold, center }
}
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Metrics {
	pub gap: f32,
	pub padding: f32,
	pub button_height: f32,
	pub button_radius: f32,
	pub panel_radius: f32,
}
pub const STANDARD: Metrics = Metrics {
	gap: 8.,
	padding: 16.,
	button_height: 36.,
	button_radius: 9.,
	panel_radius: 12.,
};
