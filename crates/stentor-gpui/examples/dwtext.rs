//! Probe: DirectWrite coverage of a line of Silkscreen, to compare with Chromium (docs/RESEARCH.md).
//! `cargo run -p stentor-gpui --example dwtext -- <text> <size> <rendering mode> [ct] [out]`
use windows::core::{Interface, HSTRING};
use windows::Win32::Graphics::DirectWrite::*;

fn main() -> windows::core::Result<()> {
    let args: Vec<String> = std::env::args().collect();
    let text = args.get(1).cloned().unwrap_or("62%".into());
    let size: f32 = args.get(2).map_or(16., |s| s.parse().unwrap());
    let mode = args.get(3).map_or(4, |s| s.parse().unwrap());
    let ct = args.get(4).is_some_and(|s| s == "ct");
    let tex = if ct { DWRITE_TEXTURE_CLEARTYPE_3x1 } else { DWRITE_TEXTURE_ALIASED_1x1 };
    let k = if ct { 3 } else { 1 };
    unsafe {
        let factory: IDWriteFactory2 = DWriteCreateFactory(DWRITE_FACTORY_TYPE_SHARED)?;
        let file = factory.CreateFontFileReference(
            &HSTRING::from(concat!(env!("CARGO_MANIFEST_DIR"), "/../../public/fonts/Silkscreen-Regular.ttf")),
            None,
        )?;
        let face = factory.CreateFontFace(
            DWRITE_FONT_FACE_TYPE_TRUETYPE,
            &[Some(file)],
            0,
            DWRITE_FONT_SIMULATIONS_NONE,
        )?;
        let mut metrics = DWRITE_FONT_METRICS::default();
        face.GetMetrics(&mut metrics);
        let points: Vec<u32> = text.chars().map(|c| c as u32).collect();
        let mut glyphs = vec![0u16; points.len()];
        face.GetGlyphIndices(points.as_ptr(), points.len() as u32, glyphs.as_mut_ptr())?;
        let mut gm = vec![DWRITE_GLYPH_METRICS::default(); glyphs.len()];
        face.GetDesignGlyphMetrics(glyphs.as_ptr(), glyphs.len() as u32, gm.as_mut_ptr(), false)?;
        let advances: Vec<f32> =
            gm.iter().map(|m| m.advanceWidth as f32 * size / metrics.designUnitsPerEm as f32).collect();
        println!(
            "strike {} {} upem {} ascent {} descent {} advances {:?} total {}",
            metrics.strikethroughPosition,
            metrics.strikethroughThickness,
            metrics.designUnitsPerEm,
            metrics.ascent,
            metrics.descent,
            advances,
            advances.iter().sum::<f32>()
        );
        let run = DWRITE_GLYPH_RUN {
            fontFace: std::mem::ManuallyDrop::new(Some(face.cast()?)),
            fontEmSize: size,
            glyphCount: glyphs.len() as u32,
            glyphIndices: glyphs.as_ptr(),
            glyphAdvances: advances.as_ptr(),
            glyphOffsets: std::ptr::null(),
            isSideways: false.into(),
            bidiLevel: 0,
        };
        for off in [0., 0.125, 0.25, 0.375, 0.5, 0.625, 0.75] {
            let analysis = factory.CreateGlyphRunAnalysis(
                &run,
                None,
                DWRITE_RENDERING_MODE(mode),
                DWRITE_MEASURING_MODE_NATURAL,
                DWRITE_GRID_FIT_MODE_DEFAULT,
                if ct { DWRITE_TEXT_ANTIALIAS_MODE_CLEARTYPE } else { DWRITE_TEXT_ANTIALIAS_MODE_GRAYSCALE },
                off,
                20.,
            )?;
            let r = analysis.GetAlphaTextureBounds(tex)?;
            let (w, h) = ((r.right - r.left) as usize, (r.bottom - r.top) as usize);
            let mut raw = vec![0u8; w * h * k];
            analysis.CreateAlphaTexture(tex, &r, &mut raw)?;
            let px: Vec<u8> =
                raw.chunks(k).map(|c| (c.iter().map(|&v| v as u32).sum::<u32>() / k as u32) as u8).collect();
            if let Some(out) = args.get(5) {
                {
                    let out = format!("{out}-{}", (off * 1000.) as u32);
                    let mut bytes = format!("{} {} {} {}\n", w, h, r.left, r.top).into_bytes();
                    bytes.extend_from_slice(&px);
                    std::fs::write(out, bytes).unwrap();
                }
            }
            // the row with most coverage
            let row =
                (0..h).max_by_key(|y| px[y * w..y * w + w].iter().map(|&v| v as u32).sum::<u32>()).unwrap();
            println!(
                "off {off}: left {} top {} w {w} h {h} row {}: {:?}",
                r.left,
                r.top,
                row,
                &px[row * w..row * w + w.min(14)]
            );
        }
    }
    Ok(())
}
