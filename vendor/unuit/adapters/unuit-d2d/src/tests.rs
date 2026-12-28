use super::*;
const WHITE: Color = Color::rgb(0xffffff);
const CLEAR: Color = Color::TRANSPARENT;

fn pixels(canvas: &Canvas) -> Vec<[u8; 4]> {
	// SAFETY: flush pending GDI accesses and copy the entire selected 32bpp DIB
	// after EndDraw, before allowing any further mutation of this canvas.
	unsafe {
		windows::Win32::Graphics::Gdi::GdiFlush().ok().unwrap();
		(&*canvas.surface.pixels).to_vec()
	}
}

#[test]
fn premultiplied_top_down_and_clear() -> Result<()> {
	for dpi in [96., 120., 144., 192.] {
		let w = dpi as u32;
		let mut c = Canvas::new(w, w, dpi, Alpha::Premultiplied)?;
		assert_eq!(c.bounds(), area(0., 0., 96., 96.));
		c.draw(CLEAR, |f| {
			f.fill(area(0., 0., 48., 24.), 0., Color::rgba(0xff0080, 128))?;
			f.disc((48., 56.), 16., WHITE)
		})?;
		let p = pixels(&c);
		assert_eq!(p.len(), (w * w) as usize);
		assert_eq!(p[0], [64, 0, 128, 128]);
		assert_eq!(p[(w / 2) as usize], [0; 4]);
		assert_eq!(p[(w * w / 4) as usize], [0; 4]);
		assert_eq!(p[(w * w / 2 + w / 2) as usize], [255; 4]);
		assert!(p.iter().any(|[b, g, r, a]| *a > 0 && *a < 255 && b == a && g == a && r == a));
		assert!(p.iter().all(|[b, g, r, a]| b <= a && g <= a && r <= a));
		c.draw(CLEAR, |_| Ok(()))?;
		assert!(pixels(&c).iter().all(|p| *p == [0; 4]));
	}
	Ok(())
}

#[test]
fn ring_quadrants() -> Result<()> {
	let mut c = Canvas::new(80, 80, 96., Alpha::Premultiplied)?;
	for i in 0..=4 {
		c.draw(CLEAR, |f| f.arc((40., 40.), 24., i as f32 / 4., 4., WHITE))?;
		let p = pixels(&c);
		for (j, (x, y)) in [(57, 23), (57, 57), (23, 57), (23, 23)].into_iter().enumerate() {
			assert_eq!(p[y * 80 + x][3], if j < i { 255 } else { 0 }, "quarter {i}, index {j}");
		}
		assert_eq!(p[40 * 80 + 40], [0; 4]);
	}
	Ok(())
}

#[test]
fn text_metrics_centering_and_clip() -> Result<()> {
	let mut c = Canvas::new(180, 80, 96., Alpha::Premultiplied)?;
	let font = c.font("Yu Gothic UI", "ja-JP", 18., true, Align::Center)?;
	let (w, h) = font.measure("正面 2")?;
	assert!(w > 18. && w < 100. && h >= 18.);
	assert!(font.measure("正面 2 ")?.0 > w);
	c.draw(CLEAR, |f| f.text(&font, "正面 2", area(30., 10., 120., 60.), WHITE))?;
	let p = pixels(&c);
	let mut min = 180;
	let mut max = 0;
	for (idx, &[b, g, r, a]) in p.iter().enumerate() {
		if a == 0 {
			continue;
		}
		assert_eq!([b, g, r], [a; 3]);
		let x = idx % 180;
		assert!((30..150).contains(&x) && (10..70).contains(&(idx / 180)));
		min = min.min(x);
		max = max.max(x);
	}
	assert!(max > min && (min + max).abs_diff(180) < 10);
	c.draw(CLEAR, |f| f.text(&font, "計測中 123456789", area(60., 30., 40., 20.), WHITE))?;
	assert!(
		pixels(&c)
			.iter()
			.enumerate()
			.all(|(i, p)| p[3] == 0 || ((60..100).contains(&(i % 180)) && (30..50).contains(&(i / 180))))
	);
	Ok(())
}

#[test]
fn invalid_inputs_and_draw_recovery() -> Result<()> {
	for (w, h, dpi) in [
		(0, 32, 96.),
		(32, 0, 96.),
		(u32::MAX, u32::MAX, 96.),
		(32, 32, f32::NAN),
		(32, 32, 0.),
	] {
		assert!(Canvas::new(w, h, dpi, Alpha::Opaque).is_err());
	}
	let mut c = Canvas::new(32, 32, 96., Alpha::Opaque)?;
	assert!(c.font("x\0y", "", 12., false, Align::Leading).is_err());
	for p in [-0.01, 1.01, f32::NAN] {
		assert_eq!(
			c.draw(WHITE, |f| f.arc((12., 12.), 4., p, 1., WHITE)).unwrap_err().code(),
			E_INVALIDARG
		);
	}
	let panic = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| c.draw(WHITE, |_| panic!("cancel"))));
	assert!(panic.is_err());
	c.draw(Color::rgb(0x123456), |f| f.line((0., 0.), (32., 32.), 2., WHITE))?;
	let p = pixels(&c);
	assert_eq!(p[31][..3], [0x56, 0x34, 0x12]);
	assert_eq!(p[16 * 32 + 16][..3], [255; 3]);
	Ok(())
}

#[cfg(feature = "widgets")]
#[test]
fn widget_commands() -> Result<()> {
	use unuit::widgets::Paint;
	let mut c = Canvas::new(96, 32, 96., Alpha::Premultiplied)?;
	let font = c.font("Segoe UI", "en-US", 14., false, Align::Center)?;
	let b = area(2., 2., 92., 28.);
	c.draw(CLEAR, |f| {
		for cmd in [
			Paint::Fill(b, 5., 0x101010),
			Paint::Stroke(b, 5., 1., 0xffffff),
			Paint::Dot(9., 16., 3., 0xff0000),
			Paint::Text(b, unuit::widgets::TextRole::Button, "OK", 0xffffff),
		] {
			f.paint(cmd, |_| &font)?;
		}
		Ok(())
	})?;
	assert_eq!(pixels(&c)[16 * 96 + 9], [0, 0, 255, 255]);
	Ok(())
}
