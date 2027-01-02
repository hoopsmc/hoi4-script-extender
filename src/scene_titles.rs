//! Rasterise a short caption into horizontal runs once per line and size.
//! Only a private bitmap is selected into this memory DC. The screen,
//! the game's window and the system font collection are never changed.
use std::ptr::null_mut;
use std::sync::{Arc, Mutex};
use windows_sys::Win32::Foundation::SIZE;
use windows_sys::Win32::Graphics::Gdi::*;

pub(super) type Line = [f32; 4];
pub(super) type Colour = [f32; 4];
const SHADES: usize = 7;

pub(super) struct Text {
    width: i32,
    height: i32,
    ink: [Vec<Line>; SHADES],
}

struct Raster {
    dc: HDC,
    font: HFONT,
    bitmap: HBITMAP,
}

impl Drop for Raster {
    fn drop(&mut self) {
        unsafe {
            // Deleting the DC releases its selections before their objects.
            if !self.dc.is_null() {
                DeleteDC(self.dc);
            }
            if !self.font.is_null() {
                DeleteObject(self.font);
            }
            if !self.bitmap.is_null() {
                DeleteObject(self.bitmap);
            }
        }
    }
}

fn rasterize(text: &str, px: i32, limit: i32) -> Option<Text> {
    let utf: Vec<u16> = text.encode_utf16().collect();
    let face: Vec<u16> = "Segoe UI\0".encode_utf16().collect();
    let mut px = px.clamp(10, 128);
    if utf.is_empty() || utf.len() > 288 || limit < 1 {
        return None;
    }
    loop {
        // SAFETY: all handles are private to this function. The bitmap is
        // top-down 32bpp, hence exactly width * height u32s with no padding.
        unsafe {
            let mut r = Raster {
                dc: CreateCompatibleDC(null_mut()),
                font: CreateFontW(
                    -px,
                    0,
                    0,
                    0,
                    FW_SEMIBOLD as i32,
                    0,
                    0,
                    0,
                    u32::from(DEFAULT_CHARSET),
                    0,
                    0,
                    u32::from(ANTIALIASED_QUALITY),
                    0,
                    face.as_ptr(),
                ),
                bitmap: null_mut(),
            };
            if r.dc.is_null() || r.font.is_null() || SelectObject(r.dc, r.font).is_null() {
                return None;
            }
            let mut size = SIZE { cx: 0, cy: 0 };
            if GetTextExtentPoint32W(r.dc, utf.as_ptr(), utf.len() as i32, &mut size) == 0
                || size.cx < 1
                || size.cy < 1
                || size.cy > 256
            {
                return None;
            }
            if size.cx > limit {
                if px == 10 {
                    return None;
                }
                px = (px * limit / size.cx).clamp(10, px - 1);
                continue;
            }
            let (w, h) = (size.cx + 4, size.cy + 4);
            if w > 16384 {
                return None;
            }
            let mut info: BITMAPINFO = std::mem::zeroed();
            info.bmiHeader.biSize = size_of::<BITMAPINFOHEADER>() as u32;
            info.bmiHeader.biWidth = w;
            info.bmiHeader.biHeight = -h;
            info.bmiHeader.biPlanes = 1;
            info.bmiHeader.biBitCount = 32;
            info.bmiHeader.biCompression = BI_RGB;
            let mut pixels = null_mut();
            r.bitmap = CreateDIBSection(r.dc, &info, DIB_RGB_COLORS, &mut pixels, null_mut(), 0);
            if r.bitmap.is_null() || pixels.is_null() || SelectObject(r.dc, r.bitmap).is_null() {
                return None;
            }
            let length = (w * h) as usize;
            pixels.cast::<u32>().write_bytes(0, length);
            SetBkColor(r.dc, 0);
            SetTextColor(r.dc, 0xffffff);
            if TextOutW(r.dc, 2, 2, utf.as_ptr(), utf.len() as i32) == 0 || GdiFlush() == 0 {
                return None;
            }
            let pixels = std::slice::from_raw_parts(pixels.cast::<u32>(), length);
            return Text::from_bitmap(pixels, w, h);
        }
    }
}

impl Text {
    fn from_bitmap(pixels: &[u32], width: i32, height: i32) -> Option<Self> {
        let mut ink: [Vec<Line>; SHADES] = std::array::from_fn(|_| Vec::new());
        let mut top = height;
        let mut bottom = 0;
        for (row, data) in pixels.chunks_exact(width as usize).enumerate() {
            let y = row as f32 + 0.5;
            let mut start = 0;
            let mut shade = 0;
            for x in 0..=data.len() {
                let next = (((data.get(x).copied().unwrap_or_default() & 255) as usize) * SHADES
                    + 127)
                    / 255;
                if next != shade {
                    if shade != 0 {
                        top = top.min(row as i32);
                        bottom = bottom.max(row as i32 + 1);
                        let inset = if x == start + 1 { 0.1 } else { 0.5 };
                        ink[shade - 1].push([start as f32 + inset, y, x as f32 - inset, y]);
                    }
                    start = x;
                    shade = next;
                }
            }
        }
        if top >= bottom {
            return None;
        }
        for run in ink.iter_mut().flatten() {
            run[1] -= top as f32;
            run[3] -= top as f32;
        }
        Some(Self {
            width,
            height: bottom - top,
            ink,
        })
    }

    pub(super) fn draw(
        &self,
        cx: i32,
        cy: i32,
        background: Colour,
        paint: impl FnMut(&[Line], Colour),
    ) {
        self.draw_in(cx, cy, background, [0.98, 0.93, 0.81, 1.], paint);
    }

    pub(super) fn width(&self) -> i32 {
        self.width
    }

    pub(super) fn draw_in(
        &self,
        cx: i32,
        cy: i32,
        background: Colour,
        ink: Colour,
        mut paint: impl FnMut(&[Line], Colour),
    ) {
        let dx = (cx - self.width / 2) as f32;
        let dy = (cy - self.height / 2) as f32;
        let mut batch = [[0.; 4]; 64];
        for (i, lines) in self.ink.iter().enumerate() {
            let coverage = (i + 1) as f32 / SHADES as f32;
            let colour =
                std::array::from_fn(|k| background[k] + (ink[k] - background[k]) * coverage);
            for group in lines.chunks(batch.len()) {
                for (line, &[x, y, end, _]) in batch.iter_mut().zip(group) {
                    *line = [x + dx, y + dy, end + dx, y + dy];
                }
                paint(&batch[..group.len()], colour);
            }
        }
    }
}

struct Cached {
    text: String,
    px: i32,
    limit: i32,
    runs: Arc<Text>,
}
static LABELS: Mutex<[Option<Cached>; 2]> = Mutex::new([None, None]);

/// Many short lines that stand still, such as the list of faults. Each is rasterised once.
pub(super) fn line(text: &str, px: i32) -> Option<Arc<Text>> {
    type Known = std::collections::HashMap<(String, i32), Option<Arc<Text>>>;
    static LINES: Mutex<Option<Known>> = Mutex::new(None);
    let mut known = LINES.lock().ok()?;
    let known = known.get_or_insert_default();
    if known.len() > 256 {
        known.clear();
    }
    known.entry((text.to_owned(), px)).or_insert_with(|| rasterize(text, px, 16000).map(Arc::new)).clone()
}

pub(super) fn label(text: &str, px: i32, limit: i32, button: bool) -> Option<Arc<Text>> {
    let index = usize::from(button);
    if let Some(item) = &LABELS.lock().ok()?[index]
        && item.text == text
        && item.px == px
        && item.limit == limit
    {
        return Some(item.runs.clone());
    }
    let runs = Arc::new(rasterize(text, px, limit)?);
    LABELS.lock().ok()?[index] = Some(Cached {
        text: text.into(),
        px,
        limit,
        runs: runs.clone(),
    });
    Some(runs)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn label_is_legible_and_cached_across_frames() {
        let t = label("Skip", 24, 94, true).unwrap();
        assert!((28..=98).contains(&t.width));
        assert!((12..=34).contains(&t.height));
        assert!(Arc::ptr_eq(&t, &label("Skip", 24, 94, true).unwrap()));
        let mut count = 0;
        t.draw(68, 46, [0., 0., 0., 1.], |batch, colour| {
            assert!(colour[0] > 0. && colour[0] <= 1. && colour[3] == 1.);
            assert!(
                batch
                    .iter()
                    .all(|l| l[0] > 10. && l[0] < l[2] && l[2] < 126. && l[1] == l[3])
            );
            count += batch.len();
        });
        assert!(count > 50);
    }
}
