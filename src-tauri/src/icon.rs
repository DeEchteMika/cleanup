//! Het icoon van de prullenbak zoals Windows het zelf toont, leeg en vol.

use serde::Serialize;
use windows::Win32::{
    Graphics::Gdi::{BI_RGB, BITMAP, BITMAPINFO, BITMAPINFOHEADER, DIB_RGB_COLORS, DeleteObject, GetDC, GetDIBits, GetObjectW, ReleaseDC},
    UI::{
        Shell::{SHGSI_ICON, SHGSI_LARGEICON, SHGetStockIconInfo, SHSTOCKICONID, SHSTOCKICONINFO, SIID_RECYCLER, SIID_RECYCLERFULL},
        WindowsAndMessaging::{DestroyIcon, GetIconInfo, HICON, ICONINFO},
    },
};

#[derive(Serialize)]
pub struct Picture {
    width: i32,
    height: i32,
    /// Rood, groen, blauw en doorzichtigheid, van linksboven naar rechtsonder.
    pixels: Vec<u8>,
}

/// Eerst leeg, dan vol. Lukt het niet, dan houdt het venster zijn eigen tekening.
pub fn recycle_bin() -> Option<[Picture; 2]> {
    Some([stock(SIID_RECYCLER)?, stock(SIID_RECYCLERFULL)?])
}

fn stock(id: SHSTOCKICONID) -> Option<Picture> {
    let mut info = SHSTOCKICONINFO { cbSize: size_of::<SHSTOCKICONINFO>() as u32, ..Default::default() };
    unsafe {
        SHGetStockIconInfo(id, SHGSI_ICON | SHGSI_LARGEICON, &mut info).ok()?;
        let picture = read(info.hIcon);
        let _ = DestroyIcon(info.hIcon);
        picture
    }
}

unsafe fn read(icon: HICON) -> Option<Picture> {
    let mut parts = ICONINFO::default();
    unsafe {
        GetIconInfo(icon, &mut parts).ok()?;
        let mut bitmap = BITMAP::default();
        let known = GetObjectW(parts.hbmColor.into(), size_of::<BITMAP>() as i32, Some((&raw mut bitmap).cast()));
        let (width, height) = (bitmap.bmWidth, bitmap.bmHeight);
        let mut picture = None;
        if known != 0 && (1..=256).contains(&width) && (1..=256).contains(&height) {
            let mut pixels = vec![0u8; (width * height * 4) as usize];
            // Een negatieve hoogte betekent: de bovenste regel eerst.
            let header = BITMAPINFOHEADER { biSize: size_of::<BITMAPINFOHEADER>() as u32, biWidth: width, biHeight: -height, biPlanes: 1, biBitCount: 32, biCompression: BI_RGB.0, ..Default::default() };
            let mut format = BITMAPINFO { bmiHeader: header, ..Default::default() };
            let screen = GetDC(None);
            let lines = GetDIBits(screen, parts.hbmColor, 0, height as u32, Some(pixels.as_mut_ptr().cast()), &mut format, DIB_RGB_COLORS);
            ReleaseDC(None, screen);
            // Windows geeft blauw, groen, rood. Zonder doorzichtigheid is het een oud soort icoon; dat slaan we over.
            pixels.chunks_exact_mut(4).for_each(|p| p.swap(0, 2));
            if lines == height && pixels.chunks_exact(4).any(|p| p[3] != 0) {
                picture = Some(Picture { width, height, pixels });
            }
        }
        let _ = DeleteObject(parts.hbmColor.into());
        let _ = DeleteObject(parts.hbmMask.into());
        picture
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn windows_gives_both_icons() {
        let [empty, full] = recycle_bin().unwrap();
        assert_eq!(empty.pixels.len(), (empty.width * empty.height * 4) as usize);
        assert!(empty.pixels != full.pixels);
    }
}
