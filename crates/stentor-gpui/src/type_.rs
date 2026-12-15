//! Text rasterized as Chromium rasterizes it on Windows, so the pixel font looks the same as in the web
//! window.
//!
//! Chromium's Skia asks DirectWrite for a ClearType 3x1 mask of the glyphs, averages its three
//! subpixels into one coverage, and corrects that coverage with a table picked by the luminance of the
//! text color (`SkMaskGamma`: sRGB, no contrast, 8 steps of luminance). GPUI asks DirectWrite for an
//! aliased mask instead, which leaves the edges of Silkscreen sharp. Measured against the web window
//! in `docs/RESEARCH.md`.

use std::cell::RefCell;

use windows::core::Interface;
use windows::Win32::Graphics::DirectWrite::*;

use crate::skin::Bitmap;

/// Silkscreen, as GPUI also loads it.
const FONT: &[u8] = include_bytes!("../../../public/fonts/Silkscreen-Regular.ttf");

struct Writer {
    factory: IDWriteFactory5,
    face: IDWriteFontFace,
}

thread_local! {
    static WRITER: RefCell<Option<Writer>> = const { RefCell::new(None) };
}

fn writer() -> windows::core::Result<Writer> {
    unsafe {
        let factory: IDWriteFactory5 = DWriteCreateFactory(DWRITE_FACTORY_TYPE_SHARED)?;
        let loader = factory.CreateInMemoryFontFileLoader()?;
        factory.RegisterFontFileLoader(&loader)?;
        let file = loader.CreateInMemoryFontFileReference(
            &factory,
            FONT.as_ptr().cast(),
            FONT.len() as u32,
            None,
        )?;
        let face = factory.CreateFontFace(
            DWRITE_FONT_FACE_TYPE_TRUETYPE,
            &[Some(file)],
            0,
            DWRITE_FONT_SIMULATIONS_NONE,
        )?;
        Ok(Writer { factory, face })
    }
}

/// A line of text as a picture: its pixels and where its top left corner lies from the baseline origin.
pub struct Picture {
    pub bitmap: Bitmap,
    pub left: i32,
    pub top: i32,
}

/// Draws glyphs of Silkscreen in `color`. `glyphs` are glyph ids with their x from the origin, in screen
/// pixels; the origin of the baseline is a whole pixel.
pub fn draw(glyphs: &[(u16, f32)], size: f32, color: [u8; 3]) -> Option<Picture> {
    if glyphs.is_empty() {
        return None;
    }
    let coverage = WRITER.with(|cell| {
        let mut cell = cell.borrow_mut();
        if cell.is_none() {
            *cell = writer().ok();
        }
        cell.as_ref().and_then(|w| coverage(w, glyphs, size).ok())
    })?;
    let (left, top, w, h, mask) = coverage?;
    let table = preblend(color);
    let [r, g, b] = color;
    let px = mask.iter().map(|&c| [r, g, b, table[c as usize]]).collect();
    Some(Picture { bitmap: Bitmap { w, h, px }, left, top })
}

type Coverage = Option<(i32, i32, u32, u32, Vec<u8>)>;

fn coverage(writer: &Writer, glyphs: &[(u16, f32)], size: f32) -> windows::core::Result<Coverage> {
    let ids: Vec<u16> = glyphs.iter().map(|g| g.0).collect();
    let advances: Vec<f32> =
        glyphs.iter().enumerate().map(|(i, g)| glyphs.get(i + 1).map_or(0., |next| next.1 - g.1)).collect();
    let run = DWRITE_GLYPH_RUN {
        fontFace: std::mem::ManuallyDrop::new(Some(writer.face.clone())),
        fontEmSize: size,
        glyphCount: ids.len() as u32,
        glyphIndices: ids.as_ptr(),
        glyphAdvances: advances.as_ptr(),
        glyphOffsets: std::ptr::null(),
        isSideways: false.into(),
        bidiLevel: 0,
    };
    let result = unsafe {
        let factory: IDWriteFactory2 = writer.factory.cast()?;
        let analysis = factory.CreateGlyphRunAnalysis(
            &run,
            None,
            DWRITE_RENDERING_MODE_NATURAL_SYMMETRIC,
            DWRITE_MEASURING_MODE_NATURAL,
            DWRITE_GRID_FIT_MODE_DEFAULT,
            DWRITE_TEXT_ANTIALIAS_MODE_CLEARTYPE,
            glyphs[0].1,
            0.,
        );
        // The run holds a reference to the face that the struct would not release.
        let _ = std::mem::ManuallyDrop::into_inner(run.fontFace);
        let analysis = analysis?;
        let r = analysis.GetAlphaTextureBounds(DWRITE_TEXTURE_CLEARTYPE_3x1)?;
        let (w, h) = ((r.right - r.left).max(0) as u32, (r.bottom - r.top).max(0) as u32);
        if w == 0 || h == 0 {
            return Ok(None);
        }
        let mut raw = vec![0u8; (w * h * 3) as usize];
        analysis.CreateAlphaTexture(DWRITE_TEXTURE_CLEARTYPE_3x1, &r, &mut raw)?;
        let mask = raw
            .as_chunks::<3>()
            .0
            .iter()
            .map(|c| ((c[0] as u32 + c[1] as u32 + c[2] as u32) / 3) as u8)
            .collect();
        Some((r.left, r.top, w, h, mask))
    };
    Ok(result)
}

/// Chromium's paint gamma on Windows.
const GAMMA: f32 = 1.2;

fn to_linear(v: f32) -> f32 {
    if v <= 0.04045 {
        v / 12.92
    } else {
        ((v + 0.055) / 1.055).powf(2.4)
    }
}

fn to_srgb(v: f32) -> f32 {
    if v <= 0.003_130_8 {
        v * 12.92
    } else {
        1.055 * v.powf(1. / 2.4) - 0.055
    }
}

/// A 3-bit step of luminance stretched back to 0..255, as Skia's `sk_t_scale255<3>`.
fn scale255(step: u8) -> u8 {
    let mut v = u32::from(step) << 5;
    v |= v >> 3;
    v |= v >> 6;
    v as u8
}

/// Skia's coverage table for a text color (`SkTMaskGamma_build_correcting_lut` with sRGB on both sides
/// and no contrast), picked by the luminance of the color with every channel cut to 3 bits: Rec. 601
/// weights under a gamma of 1.2, Chromium's `SK_GAMMA_EXPONENT` on Windows. Fitted to five text colors
/// of the web window; other formulas pick a wrong table for at least one of them.
pub fn preblend(color: [u8; 3]) -> [u8; 256] {
    let [r, g, b] = color.map(|c| (f32::from(scale255(c >> 5)) / 255.).powf(GAMMA));
    let luminance = ((0.299 * r + 0.587 * g + 0.114 * b).powf(1. / GAMMA) * 255.).round() as u8;
    let src = f32::from(scale255(luminance >> 5)) / 255.;
    let dst = 1. - src;
    let (lin_src, lin_dst) = (to_linear(src), to_linear(dst));
    let mut table = [0u8; 256];
    for (i, out) in table.iter_mut().enumerate() {
        let a = i as f32 / 255.;
        let value = if (src - dst).abs() < 1. / 256. {
            a
        } else {
            (to_srgb(lin_src * a + (1. - a) * lin_dst) - dst) / (src - dst)
        };
        *out = (value * 255.).round().clamp(0., 255.) as u8;
    }
    table
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tables_match_chromium_measurements() {
        // Coverage 28 and 226 are the edges of Silkscreen's 2-pixel strokes at 16 px.
        let mute = preblend([216, 196, 188]);
        assert_eq!((mute[28], mute[226]), (70, 239));
        let master = preblend([243, 207, 192]);
        assert_eq!((master[28], master[226]), (93, 242));
        assert_eq!((master[0], master[255]), (0, 255));
        let mark = preblend([138, 90, 80]);
        assert_eq!(mark[225], 219);
        let boosted = preblend([255, 176, 58]);
        assert_eq!((boosted[28], boosted[226]), (48, 236));
    }

    #[test]
    fn silkscreen_edges_are_soft() {
        // A glyph at 16 px from a whole pixel: each 2-pixel stroke spreads one pixel to each side, white
        // text taking the brightest table (93 and 242 for coverage 28 and 226).
        let picture = draw(&[(48, 0.)], 16., [255, 255, 255]).expect("a glyph");
        let row = &picture.bitmap.px[(picture.bitmap.w * 4) as usize..(picture.bitmap.w * 5) as usize];
        let alpha: Vec<u8> = row.iter().map(|p| p[3]).take(4).collect();
        assert_eq!(alpha, vec![93, 242, 242, 93]);
    }
}
