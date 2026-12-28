//! Thread-local Windows offscreen canvas. Geometry and font sizes are in DIPs.
#![cfg(windows)]
#![deny(unsafe_op_in_unsafe_fn)]

mod surface;
use std::ffi::c_void;
use surface::Surface;
pub use unuit::{Bounds, area};
use windows::{
	Win32::{
		Foundation::{E_INVALIDARG, RECT},
		Graphics::{
			Direct2D::{Common::*, *},
			DirectWrite::*,
			Dxgi::Common::DXGI_FORMAT_B8G8R8A8_UNORM,
		},
	},
	core::{Error, HSTRING, Result},
};
use windows_numerics::Vector2 as V;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Alpha {
	Premultiplied,
	Opaque,
}

/// Straight sRGB input. Direct2D premultiplies on output for layered windows.
#[derive(Clone, Copy, Debug)]
pub struct Color(D2D1_COLOR_F);
impl Color {
	pub const TRANSPARENT: Self = Self::rgba(0, 0);
	pub const fn rgb(rgb: u32) -> Self {
		Self::rgba(rgb, 255)
	}
	pub const fn rgba(rgb: u32, alpha: u8) -> Self {
		Self(D2D1_COLOR_F {
			r: ((rgb >> 16) & 255) as f32 / 255.,
			g: ((rgb >> 8) & 255) as f32 / 255.,
			b: (rgb & 255) as f32 / 255.,
			a: alpha as f32 / 255.,
		})
	}
}

#[derive(Clone, Copy, Debug)]
pub enum Align {
	Leading,
	Center,
	Trailing,
}

/// Reuse across frames. No wrapping; explicit line breaks are respected.
pub struct Font {
	factory: IDWriteFactory,
	format: IDWriteTextFormat,
}
impl Font {
	/// Natural advance including trailing spaces, and line height, in DIPs.
	pub fn measure(&self, text: &str) -> Result<(f32, f32)> {
		let utf16: Vec<_> = text.encode_utf16().collect();
		let mut metrics = DWRITE_TEXT_METRICS::default();
		// SAFETY: layout reads a live UTF-16 slice; metrics is writable.
		unsafe {
			self.factory
				.CreateTextLayout(&utf16, &self.format, 65536., 65536.)?
				.GetMetrics(&mut metrics)?;
		}
		Ok((metrics.widthIncludingTrailingWhitespace, metrics.height))
	}
}

pub struct Canvas {
	brush: ID2D1SolidColorBrush,
	target: ID2D1DCRenderTarget,
	factory: ID2D1Factory,
	write: IDWriteFactory,
	utf16: Vec<u16>,
	bounds: Bounds,
	// Drop after the bound render target.
	surface: Surface,
}

fn require(ok: bool) -> Result<()> {
	if ok { Ok(()) } else { Err(Error::from_hresult(E_INVALIDARG)) }
}
fn positive(n: f32) -> bool {
	n.is_finite() && n > 0.
}
fn point((x, y): (f32, f32)) -> Result<V> {
	require(x.is_finite() && y.is_finite())?;
	Ok(V { X: x, Y: y })
}
fn rect(b: Bounds) -> Result<D2D_RECT_F> {
	require(b.x.is_finite() && b.y.is_finite() && b.w >= 0. && b.h >= 0. && b.right().is_finite() && b.bottom().is_finite())?;
	Ok(D2D_RECT_F {
		left: b.x,
		top: b.y,
		right: b.right(),
		bottom: b.bottom(),
	})
}

impl Canvas {
	/// Allocate a fixed-size surface. Recreate it on DPI / pixel size changes or target loss.
	pub fn new(width_px: u32, height_px: u32, dpi: f32, alpha: Alpha) -> Result<Self> {
		require(positive(dpi))?;
		let bounds = area(0., 0., width_px as f32 * 96. / dpi, height_px as f32 * 96. / dpi);
		require(positive(bounds.w) && positive(bounds.h))?;
		let surface = Surface::new(width_px, height_px)?;
		// SAFETY: surface owns a selected 32-bit DIB covering the entire bind rectangle.
		// Its HDC stays live until after target destruction. Surface is thread-bound.
		unsafe {
			let factory: ID2D1Factory = D2D1CreateFactory(D2D1_FACTORY_TYPE_SINGLE_THREADED, None)?;
			let target = factory.CreateDCRenderTarget(&D2D1_RENDER_TARGET_PROPERTIES {
				r#type: D2D1_RENDER_TARGET_TYPE_SOFTWARE,
				pixelFormat: D2D1_PIXEL_FORMAT {
					format: DXGI_FORMAT_B8G8R8A8_UNORM,
					alphaMode: match alpha {
						Alpha::Premultiplied => D2D1_ALPHA_MODE_PREMULTIPLIED,
						Alpha::Opaque => D2D1_ALPHA_MODE_IGNORE,
					},
				},
				dpiX: dpi,
				dpiY: dpi,
				..Default::default()
			})?;
			target.BindDC(
				surface.dc,
				&RECT {
					left: 0,
					top: 0,
					right: width_px as i32,
					bottom: height_px as i32,
				},
			)?;
			target.SetTextAntialiasMode(D2D1_TEXT_ANTIALIAS_MODE_GRAYSCALE);
			let brush = target.CreateSolidColorBrush(&Color::rgb(0).0, None)?;
			let write = DWriteCreateFactory(DWRITE_FACTORY_TYPE_SHARED)?;
			Ok(Self {
				brush,
				target,
				factory,
				write,
				utf16: Vec::new(),
				bounds,
				surface,
			})
		}
	}
	pub fn bounds(&self) -> Bounds {
		self.bounds
	}
	/// Borrowed source HDC for synchronous presentation after a successful draw.
	/// Do not delete, reselect objects, mutate the DC or retain it past the canvas lifetime.
	pub fn hdc(&self) -> *mut c_void {
		self.surface.dc.0
	}
	pub fn font(&self, family: &str, locale: &str, size: f32, bold: bool, align: Align) -> Result<Font> {
		require(positive(size) && !family.is_empty() && !family.contains('\0') && !locale.contains('\0'))?;
		// SAFETY: both strings are NUL-terminated and live throughout CreateTextFormat.
		unsafe {
			let format = self.write.CreateTextFormat(
				&HSTRING::from(family),
				None,
				if bold { DWRITE_FONT_WEIGHT_BOLD } else { DWRITE_FONT_WEIGHT_NORMAL },
				DWRITE_FONT_STYLE_NORMAL,
				DWRITE_FONT_STRETCH_NORMAL,
				size,
				&HSTRING::from(locale),
			)?;
			format.SetWordWrapping(DWRITE_WORD_WRAPPING_NO_WRAP)?;
			format.SetParagraphAlignment(DWRITE_PARAGRAPH_ALIGNMENT_CENTER)?;
			format.SetTextAlignment(match align {
				Align::Leading => DWRITE_TEXT_ALIGNMENT_LEADING,
				Align::Center => DWRITE_TEXT_ALIGNMENT_CENTER,
				Align::Trailing => DWRITE_TEXT_ALIGNMENT_TRAILING,
			})?;
			Ok(Font {
				factory: self.write.clone(),
				format,
			})
		}
	}
	/// Clears the whole surface. Present only on Ok; EndDraw may report deferred failures.
	pub fn draw(&mut self, clear: Color, paint: impl FnOnce(&mut Frame<'_>) -> Result<()>) -> Result<()> {
		// SAFETY: unique borrow excludes nested drawing. The guard balances BeginDraw on unwind.
		unsafe {
			self.target.BeginDraw();
		}
		let guard = End(&self.target);
		unsafe {
			self.target.Clear(Some(&clear.0));
		}
		let result = paint(&mut Frame {
			target: &self.target,
			brush: &self.brush,
			factory: &self.factory,
			utf16: &mut self.utf16,
		});
		std::mem::forget(guard);
		unsafe { self.target.EndDraw(None, None) }?;
		result
	}
}

struct End<'a>(&'a ID2D1DCRenderTarget);
impl Drop for End<'_> {
	fn drop(&mut self) {
		let _ = unsafe { self.0.EndDraw(None, None) };
	}
}

pub struct Frame<'a> {
	target: &'a ID2D1DCRenderTarget,
	brush: &'a ID2D1SolidColorBrush,
	factory: &'a ID2D1Factory,
	utf16: &'a mut Vec<u16>,
}

impl Frame<'_> {
	// SAFETY for drawing calls below: Frame exists only inside a matched drawing
	// session. Its brush belongs to this target and all inputs live through each call.
	fn ink(&self, c: Color) -> &ID2D1SolidColorBrush {
		unsafe { self.brush.SetColor(&c.0) };
		self.brush
	}
	pub fn line(&mut self, a: (f32, f32), b: (f32, f32), width: f32, c: Color) -> Result<()> {
		require(positive(width))?;
		unsafe {
			self.target.DrawLine(point(a)?, point(b)?, self.ink(c), width, None);
		}
		Ok(())
	}
	fn ellipse(center: (f32, f32), radius: f32) -> Result<D2D1_ELLIPSE> {
		require(positive(radius))?;
		Ok(D2D1_ELLIPSE {
			point: point(center)?,
			radiusX: radius,
			radiusY: radius,
		})
	}
	pub fn disc(&mut self, center: (f32, f32), radius: f32, c: Color) -> Result<()> {
		unsafe {
			self.target.FillEllipse(&Self::ellipse(center, radius)?, self.ink(c));
		}
		Ok(())
	}
	pub fn circle(&mut self, center: (f32, f32), radius: f32, width: f32, c: Color) -> Result<()> {
		require(positive(width))?;
		unsafe {
			self.target.DrawEllipse(&Self::ellipse(center, radius)?, self.ink(c), width, None);
		}
		Ok(())
	}
	/// Clockwise from twelve o'clock. Zero is empty; one is a closed circle.
	pub fn arc(&mut self, center: (f32, f32), radius: f32, progress: f32, width: f32, c: Color) -> Result<()> {
		require((0.0..=1.0).contains(&progress) && positive(radius) && positive(width))?;
		let (x, y) = center;
		let start = point((x, y - radius))?;
		if progress == 0. {
			return Ok(());
		}
		if progress == 1. {
			return self.circle(center, radius, width, c);
		}
		let (s, cos) = (std::f32::consts::TAU * progress).sin_cos();
		let arc = D2D1_ARC_SEGMENT {
			point: point((x + radius * s, y - radius * cos))?,
			size: D2D_SIZE_F {
				width: radius,
				height: radius,
			},
			rotationAngle: 0.,
			sweepDirection: D2D1_SWEEP_DIRECTION_CLOCKWISE,
			arcSize: if progress > 0.5 { D2D1_ARC_SIZE_LARGE } else { D2D1_ARC_SIZE_SMALL },
		};
		unsafe {
			let path = self.factory.CreatePathGeometry()?;
			let sink = path.Open()?;
			sink.BeginFigure(start, D2D1_FIGURE_BEGIN_HOLLOW);
			sink.AddArc(&arc);
			sink.EndFigure(D2D1_FIGURE_END_OPEN);
			sink.Close()?;
			self.target.DrawGeometry(&path, self.ink(c), width, None);
		}
		Ok(())
	}
	fn rounded(b: Bounds, r: f32) -> Result<D2D1_ROUNDED_RECT> {
		require(r.is_finite() && r >= 0.)?;
		Ok(D2D1_ROUNDED_RECT {
			rect: rect(b)?,
			radiusX: r,
			radiusY: r,
		})
	}
	pub fn fill(&mut self, b: Bounds, r: f32, c: Color) -> Result<()> {
		unsafe {
			self.target.FillRoundedRectangle(&Self::rounded(b, r)?, self.ink(c));
		}
		Ok(())
	}
	pub fn stroke(&mut self, b: Bounds, r: f32, width: f32, c: Color) -> Result<()> {
		require(positive(width))?;
		unsafe {
			self.target.DrawRoundedRectangle(&Self::rounded(b, r)?, self.ink(c), width, None);
		}
		Ok(())
	}
	pub fn text(&mut self, font: &Font, text: &str, b: Bounds, c: Color) -> Result<()> {
		self.utf16.clear();
		self.utf16.extend(text.encode_utf16());
		unsafe {
			self.target.DrawText(
				self.utf16,
				&font.format,
				&rect(b)?,
				self.ink(c),
				D2D1_DRAW_TEXT_OPTIONS_CLIP,
				DWRITE_MEASURING_MODE_NATURAL,
			);
		}
		Ok(())
	}
	#[cfg(feature = "widgets")]
	pub fn paint<'a>(&mut self, cmd: unuit::widgets::Paint<'_>, font: impl FnOnce(unuit::widgets::TextRole) -> &'a Font) -> Result<()> {
		use unuit::widgets::Paint;
		match cmd {
			Paint::Fill(b, r, c) => self.fill(b, r, Color::rgb(c)),
			Paint::Stroke(b, r, w, c) => self.stroke(b, r, w, Color::rgb(c)),
			Paint::Dot(x, y, r, c) => self.disc((x, y), r, Color::rgb(c)),
			Paint::Text(b, role, t, c) => self.text(font(role), t, b, Color::rgb(c)),
		}
	}
}

#[cfg(test)]
mod tests;
