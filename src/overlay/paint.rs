// SPDX-FileCopyrightText: 2027 AniRoqp
// SPDX-License-Identifier: LicenseRef-PolyForm-Strict-1.0.0

//! Draws the strip into a small bitmap: a dark glass pill like the ones on the bio page.

use std::ptr::{null, null_mut};

use windows_sys::Win32::Foundation::{HANDLE, SIZE};
use windows_sys::Win32::Graphics::Gdi::*;

use super::Level;
use crate::theme::INTER_SEMIBOLD;
use crate::tray::wide_nul;

const HEIGHT: f32 = 30.0;
const SIDE: f32 = 15.0;
const LABEL: f32 = 11.0;
const VALUE: f32 = 14.0;
/// Between a label and its number, and on each side of a divider.
const NEAR: f32 = 6.0;
const FAR: f32 = 12.0;
/// Inter's capitals, as a share of the font size. Centres the text by what is actually visible.
const CAPS: f32 = 0.727;

type Rgb = [f32; 3];
const GLASS: Rgb = [9.0, 14.0, 26.0];
const WHITE: Rgb = [255.0; 3];
const MUTED: Rgb = [142.0, 176.0, 222.0];

#[derive(Clone, PartialEq, Debug)]
pub struct Cell {
    pub label: &'static str,
    pub text: String,
    /// Sets the width, so the strip doesn't jitter as the digits change.
    pub widest: &'static str,
    pub level: Level,
}

impl Level {
    fn color(self) -> Rgb {
        match self {
            Self::Good => WHITE,
            Self::Warn => [255.0, 205.0, 92.0],
            Self::Bad => [255.0, 112.0, 112.0],
        }
    }
}

/// A top-down 32-bit bitmap with a device context to draw on it.
pub struct Canvas {
    pub dc: HDC,
    pub w: i32,
    pub h: i32,
    bitmap: HBITMAP,
    old: HGDIOBJ,
    bits: *mut u32,
}

impl Canvas {
    fn new(w: i32, h: i32) -> Option<Self> {
        unsafe {
            let mut info: BITMAPINFO = std::mem::zeroed();
            info.bmiHeader.biSize = size_of::<BITMAPINFOHEADER>() as u32;
            info.bmiHeader.biWidth = w;
            info.bmiHeader.biHeight = -h;
            info.bmiHeader.biPlanes = 1;
            info.bmiHeader.biBitCount = 32;
            let dc = CreateCompatibleDC(null_mut());
            let mut bits = null_mut();
            let bitmap = CreateDIBSection(dc, &info, DIB_RGB_COLORS, &mut bits, null_mut(), 0);
            if bitmap.is_null() || bits.is_null() {
                DeleteDC(dc);
                return None;
            }
            let old = SelectObject(dc, bitmap);
            Some(Self { dc, w, h, bitmap, old, bits: bits.cast() })
        }
    }

    fn pixels(&mut self) -> &mut [u32] {
        unsafe {
            // GDI may still have drawing queued up for this bitmap.
            GdiFlush();
            std::slice::from_raw_parts_mut(self.bits, (self.w * self.h) as usize)
        }
    }
}

impl Drop for Canvas {
    fn drop(&mut self) {
        unsafe {
            SelectObject(self.dc, self.old);
            DeleteObject(self.bitmap);
            DeleteDC(self.dc);
        }
    }
}

pub struct Painter {
    font_file: HANDLE,
    fonts: Option<(f32, HFONT, HFONT)>,
}

impl Painter {
    pub fn new() -> Self {
        let count = 0u32;
        let font_file = unsafe {
            AddFontMemResourceEx(INTER_SEMIBOLD.as_ptr().cast(), INTER_SEMIBOLD.len() as u32, null(), &count)
        };
        Self { font_file, fonts: None }
    }

    /// Label and number fonts for a display scale.
    fn fonts(&mut self, scale: f32) -> (HFONT, HFONT) {
        if self.fonts.is_none_or(|f| f.0 != scale) {
            self.drop_fonts();
            let name = wide_nul("Inter");
            let make = |size: f32| unsafe {
                let height = -(size * scale).round() as i32;
                CreateFontW(height, 0, 0, 0, 650, 0, 0, 0, 1, 0, 0, u32::from(ANTIALIASED_QUALITY), 0, name.as_ptr())
            };
            self.fonts = Some((scale, make(LABEL), make(VALUE)));
        }
        self.fonts.map_or((null_mut(), null_mut()), |f| (f.1, f.2))
    }

    fn drop_fonts(&mut self) {
        if let Some((_, label, value)) = self.fonts.take() {
            unsafe {
                DeleteObject(label);
                DeleteObject(value);
            }
        }
    }

    pub fn strip(&mut self, cells: &[Cell], scale: f32) -> Option<Canvas> {
        let (label_font, value_font) = self.fonts(scale);
        let px = |v: f32| (v * scale).round() as i32;
        let (h, near, far) = (px(HEIGHT), px(NEAR), px(FAR));

        // Where everything goes: (x, font, text, colour), plus the dividers.
        let ruler = Canvas::new(1, 1)?;
        let (mut runs, mut dividers, mut x) = (Vec::new(), Vec::new(), px(SIDE));
        for (i, c) in cells.iter().enumerate() {
            if i > 0 {
                x += far;
                dividers.push(x);
                x += far;
            }
            runs.push((x, label_font, c.label, MUTED));
            x += width(ruler.dc, label_font, c.label) + near;
            runs.push((x, value_font, c.text.as_str(), c.level.color()));
            x += width(ruler.dc, value_font, c.widest).max(width(ruler.dc, value_font, &c.text));
        }
        let w = x + px(SIDE);

        // White on black, so a pixel's brightness says how much of it the text covers.
        let mut text = Canvas::new(w, h)?;
        let baseline = (h as f32 / 2.0 + VALUE * scale * CAPS / 2.0).round() as i32;
        unsafe {
            SetBkMode(text.dc, TRANSPARENT as i32);
            SetTextColor(text.dc, 0x00FF_FFFF);
            SetTextAlign(text.dc, TA_BASELINE);
            for (x, font, s, _) in &runs {
                SelectObject(text.dc, *font);
                let s: Vec<u16> = s.encode_utf16().collect();
                ExtTextOutW(text.dc, *x, baseline, 0, null(), s.as_ptr(), s.len() as u32, null());
            }
            // The fonts must not be in use when they are deleted.
            SelectObject(text.dc, GetStockObject(SYSTEM_FONT));
        }

        let mut out = Canvas::new(w, h)?;
        let (ink, pixels) = (text.pixels(), out.pixels());
        let line = scale.max(1.0);
        let inset = h as f32 * 0.3;
        for y in 0..h {
            for x in 0..w {
                let i = (y * w + x) as usize;
                let edge = pill_edge(x, y, w, h);
                let mut p = Pixel::default();
                p.over(GLASS, 0.82 * inside(edge));
                // Brighter at the top, like light on glass.
                let light = 0.34 - 0.22 * y as f32 / h as f32;
                p.over(WHITE, light * (inside(edge) - inside(edge + line)));
                if dividers.contains(&x) && (y as f32) >= inset && (y as f32) < h as f32 - inset {
                    p.over(WHITE, 0.2);
                }
                let cover = (ink[i] & 0xFF) as f32 / 255.0;
                if cover > 0.0 {
                    let color = runs.iter().rev().find(|r| r.0 <= x + 1).map_or(WHITE, |r| r.3);
                    p.over(color, cover);
                }
                pixels[i] = p.packed();
            }
        }
        Some(out)
    }
}

impl Drop for Painter {
    fn drop(&mut self) {
        self.drop_fonts();
        if !self.font_file.is_null() {
            unsafe { RemoveFontMemResourceEx(self.font_file) };
        }
    }
}

fn width(dc: HDC, font: HFONT, text: &str) -> i32 {
    let text: Vec<u16> = text.encode_utf16().collect();
    let mut size = SIZE { cx: 0, cy: 0 };
    unsafe {
        let old = SelectObject(dc, font);
        GetTextExtentPoint32W(dc, text.as_ptr(), text.len() as i32, &mut size);
        SelectObject(dc, old);
    }
    size.cx
}

/// Distance from a pixel's centre to the outline of a full-size pill; negative inside.
fn pill_edge(x: i32, y: i32, w: i32, h: i32) -> f32 {
    let (r, half) = (h as f32 / 2.0, w as f32 / 2.0);
    let dx = ((x as f32 + 0.5 - half).abs() - (half - r)).max(0.0);
    let dy = y as f32 + 0.5 - r;
    dx.hypot(dy) - r
}

fn inside(edge: f32) -> f32 {
    (0.5 - edge).clamp(0.0, 1.0)
}

/// Colour already multiplied by its opacity, which is what layered windows expect.
#[derive(Default)]
struct Pixel {
    rgb: Rgb,
    alpha: f32,
}

impl Pixel {
    fn over(&mut self, color: Rgb, alpha: f32) {
        for (c, new) in self.rgb.iter_mut().zip(color) {
            *c = new * alpha + *c * (1.0 - alpha);
        }
        self.alpha = alpha + self.alpha * (1.0 - alpha);
    }

    fn packed(&self) -> u32 {
        let byte = |v: f32| v.round().clamp(0.0, 255.0) as u32;
        let [r, g, b] = self.rgb.map(byte);
        byte(self.alpha * 255.0) << 24 | r << 16 | g << 8 | b
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample(fps: &str) -> Vec<Cell> {
        let cell = |label, text: &str, widest, level| Cell { label, text: text.to_owned(), widest, level };
        vec![
            cell("FPS", fps, "888", Level::Good),
            cell("CPU", "91%", "88%", Level::Warn),
            cell("GPU", "47%", "88%", Level::Good),
            cell("RAM", "30.4 GB", "88.8 GB", Level::Bad),
        ]
    }

    #[test]
    fn draws_a_readable_pill_that_keeps_its_width() {
        let mut painter = Painter::new();
        let wide = painter.strip(&sample("144"), 1.0).unwrap().w;
        let mut strip = painter.strip(&sample("9"), 1.0).unwrap();
        assert_eq!((strip.w, strip.h), (wide, 30));
        let (w, pixels) = (strip.w as usize, strip.pixels());
        assert_eq!(pixels[0], 0, "corners are see-through");
        assert!(pixels[15 * w + w / 2] >> 24 > 150, "the middle is dark glass");
        assert!(pixels.iter().any(|p| p >> 24 > 240 && p & 0xFF > 240), "text was drawn");
        // Layered windows show garbage if a colour is brighter than its opacity.
        assert!(pixels.iter().all(|p| (p >> 16 & 0xFF).max(p >> 8 & 0xFF).max(p & 0xFF) <= p >> 24));
    }
}
