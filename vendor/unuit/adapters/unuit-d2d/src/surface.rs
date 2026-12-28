use super::require;
use windows::{
	Win32::{Foundation::E_FAIL, Graphics::Gdi::*},
	core::{Error, Result},
};

pub(super) struct Surface {
	pub dc: HDC,
	bitmap: HBITMAP,
	previous: HGDIOBJ,
	#[cfg(test)]
	pub pixels: *mut [[u8; 4]],
}

impl Surface {
	pub fn new(width: u32, height: u32) -> Result<Self> {
		require(width > 0 && height > 0 && u64::from(width) * u64::from(height) <= i32::MAX as u64 / 4)?;
		let info = BITMAPINFO {
			bmiHeader: BITMAPINFOHEADER {
				biSize: size_of::<BITMAPINFOHEADER>() as u32,
				biWidth: width as i32,
				biHeight: -(height as i32),
				biPlanes: 1,
				biBitCount: 32,
				biCompression: BI_RGB.0,
				..Default::default()
			},
			..Default::default()
		};
		let mut bits = std::ptr::null_mut();
		// SAFETY: valid top-down uncompressed header, DWORD-aligned rows.
		// Only this owner selects the bitmap and releases it after deselection.
		unsafe {
			let dc = CreateCompatibleDC(None);
			if dc.is_invalid() {
				return Err(Error::from_hresult(E_FAIL));
			}
			let mut surface = Self {
				dc,
				bitmap: HBITMAP::default(),
				previous: HGDIOBJ::default(),
				#[cfg(test)]
				pixels: std::ptr::slice_from_raw_parts_mut(std::ptr::null_mut(), 0),
			};
			surface.bitmap = CreateDIBSection(Some(dc), &info, DIB_RGB_COLORS, &mut bits, None, 0)?;
			surface.previous = SelectObject(dc, surface.bitmap.into());
			if surface.previous.is_invalid() || bits.is_null() {
				return Err(Error::from_hresult(E_FAIL));
			}
			#[cfg(test)]
			{
				surface.pixels = std::ptr::slice_from_raw_parts_mut(bits.cast(), (width * height) as usize);
			}
			Ok(surface)
		}
	}
}
impl Drop for Surface {
	fn drop(&mut self) {
		// SAFETY: also handles partial construction, including failed selection.
		unsafe {
			if !self.previous.is_invalid() {
				SelectObject(self.dc, self.previous);
			}
			let _ = DeleteDC(self.dc);
			if !self.bitmap.is_invalid() {
				let _ = DeleteObject(self.bitmap.into());
			}
		}
	}
}
