use std::collections::BTreeMap;

use serde::Serialize;

use crate::Color;

/// The skin as it was drawn: everything red follows the main color.
pub const MAIN_COLOR: Color = Color::hex(0xff3a2a);

/// Every red of the skin's bitmaps. They share one palette of 32 colors, so
/// swapping these pixels recolors them exactly. The steel has none of them.
const PIXELS: [u32; 14] = [
    0x140606, 0x390a0b, 0x391818, 0x4e0a0c, 0x530b0d, 0x541314, 0x581314, 0x64080a, 0x6d514c, 0x731718,
    0x7d3633, 0x8c0e10, 0xb21616, 0xdc3c32,
];

/// Surfaces and lines: keep their depth, whatever the main color.
const SURFACES: [(&str, u32); 14] = [
    ("panel", 0x1a1416),
    ("hover-panel", 0x241c1e),
    ("slot", 0x0c0808),
    ("cap", 0x2c2426),
    ("cap-edge", 0x5a4448),
    ("track", 0x160606),
    ("track-dark", 0x050202),
    ("track-light", 0x3a1414),
    ("list", 0x1a0808),
    ("led-off", 0x3a0606),
    ("graph", 0x120404),
    ("graph-grid", 0x3a0c0c),
    ("graph-zero", 0x5a1414),
    ("curve-off", 0x7a2a24),
];

/// Words: only their tint changes, so they stay as readable as they were.
const TEXTS: [(&str, u32); 5] = [
    ("text", 0xf3cfc0),
    ("skin-soft", 0xc09a90),
    ("soft", 0xb08c84),
    ("button-text", 0xd8c4bc),
    ("off-text", 0x8a5a50),
];

/// What shines: as bright as the main color, but never lost on the dark ground.
const LIGHTS: [(&str, u32); 5] = [
    ("accent", 0xff3a2a),
    ("led", 0xff3030),
    ("lcd-text", 0xff4a3a),
    ("focus", 0xff5a48),
    ("hot-text", 0xff6a5a),
];

/// The colors of the window in one main color.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Skin {
    /// Bitmap pixels to swap: from, to. Empty for the skin as drawn.
    pub pixels: Vec<(Color, Color)>,
    /// Everything that is not a bitmap, by name.
    pub paint: BTreeMap<&'static str, Color>,
}

impl Skin {
    pub fn new(main: Color) -> Self {
        let tint = Tint::to(main);
        let pixels = if main == MAIN_COLOR {
            Vec::new()
        } else {
            PIXELS.map(Color::hex).map(|from| (from, tint.surface(from))).into()
        };
        let ground = tint.surface(Color::hex(0x1a1416));
        let surfaces = SURFACES.map(|(name, color)| (name, tint.surface(Color::hex(color))));
        let texts = TEXTS.map(|(name, color)| (name, tint.text(Color::hex(color))));
        let lights = LIGHTS.map(|(name, color)| (name, tint.light(Color::hex(color)).readable(ground, 4.5)));
        Self { pixels, paint: surfaces.into_iter().chain(texts).chain(lights).collect() }
    }
}

/// The way from the drawn main color to the chosen one, applied to every shade:
/// each keeps its distance from the main color.
struct Tint {
    same: bool,
    lightness: f32,
    chroma: f32,
    /// Radians.
    hue: f32,
}

impl Tint {
    fn to(main: Color) -> Self {
        let (from, to) = (Lch::from(MAIN_COLOR), Lch::from(main));
        Self {
            same: main == MAIN_COLOR,
            lightness: to.lightness / from.lightness,
            chroma: to.chroma / from.chroma,
            hue: to.hue - from.hue,
        }
    }

    fn surface(&self, color: Color) -> Color {
        // A white or black main color must not flatten the relief.
        self.apply(color, self.lightness.clamp(0.7, 1.2))
    }

    fn text(&self, color: Color) -> Color {
        self.apply(color, 1.0)
    }

    fn light(&self, color: Color) -> Color {
        self.apply(color, self.lightness)
    }

    fn apply(&self, color: Color, lightness: f32) -> Color {
        if self.same {
            return color;
        }
        let from = Lch::from(color);
        Lch {
            lightness: (from.lightness * lightness).min(1.0),
            chroma: from.chroma * self.chroma,
            hue: from.hue + self.hue,
        }
        .into()
    }
}

/// OKLCH: equal steps look equal in every hue, unlike in HSL, where a green is
/// far brighter than the red it replaces.
#[derive(Clone, Copy)]
struct Lch {
    lightness: f32,
    chroma: f32,
    hue: f32,
}

impl Lch {
    /// Linear light. Outside 0..=1 when no screen can show it.
    fn linear(self) -> [f32; 3] {
        let (a, b) = (self.chroma * self.hue.cos(), self.chroma * self.hue.sin());
        let l = (self.lightness + 0.396_337_78 * a + 0.215_803_76 * b).powi(3);
        let m = (self.lightness - 0.105_561_346 * a - 0.063_854_17 * b).powi(3);
        let s = (self.lightness - 0.089_484_18 * a - 1.291_485_5 * b).powi(3);
        [
            4.076_741_7 * l - 3.307_711_6 * m + 0.230_969_94 * s,
            -1.268_438 * l + 2.609_757_4 * m - 0.341_319_4 * s,
            -0.004_196_086_3 * l - 0.703_418_6 * m + 1.707_614_7 * s,
        ]
    }

    fn fits(self) -> bool {
        self.linear().iter().all(|v| (-0.001..=1.001).contains(v))
    }
}

impl From<Color> for Lch {
    fn from(color: Color) -> Self {
        let [r, g, b] = color.rgb().map(|channel| {
            let value = f32::from(channel) / 255.0;
            if value <= 0.04045 {
                value / 12.92
            } else {
                ((value + 0.055) / 1.055).powf(2.4)
            }
        });
        let l = (0.412_221_46 * r + 0.536_332_55 * g + 0.051_445_995 * b).cbrt();
        let m = (0.211_903_5 * r + 0.680_699_5 * g + 0.107_396_96 * b).cbrt();
        let s = (0.088_302_46 * r + 0.281_718_85 * g + 0.629_978_7 * b).cbrt();
        let a = 1.977_998_5 * l - 2.428_592_2 * m + 0.450_593_7 * s;
        let b = 0.025_904_037 * l + 0.782_771_77 * m - 0.808_675_77 * s;
        Self {
            lightness: 0.210_454_26 * l + 0.793_617_8 * m - 0.004_072_047 * s,
            chroma: a.hypot(b),
            hue: b.atan2(a),
        }
    }
}

impl From<Lch> for Color {
    /// A color no screen can show gets paler, not another hue.
    fn from(mut color: Lch) -> Self {
        if !color.fits() {
            let (mut low, mut high) = (0.0, color.chroma);
            for _ in 0..16 {
                color.chroma = (low + high) / 2.0;
                if color.fits() {
                    low = color.chroma;
                } else {
                    high = color.chroma;
                }
            }
            color.chroma = low;
        }
        let [r, g, b] = color.linear().map(|value| {
            let value = value.clamp(0.0, 1.0);
            let encoded =
                if value <= 0.003_130_8 { value * 12.92 } else { 1.055 * value.powf(1.0 / 2.4) - 0.055 };
            (encoded * 255.0).round() as u8
        });
        Self::hex(u32::from_be_bytes([0, r, g, b]))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const PICKED: [u32; 10] =
        [0x00ff00, 0x2fbf4f, 0x0000ff, 0x2a7bff, 0xffd000, 0xff00ff, 0xffffff, 0x000000, 0x808080, 0x102010];

    #[test]
    fn the_drawn_color_changes_nothing() {
        let skin = Skin::new(MAIN_COLOR);
        assert!(skin.pixels.is_empty());
        for (name, color) in SURFACES.iter().chain(&TEXTS).chain(&LIGHTS) {
            assert_eq!(skin.paint[name], Color::hex(*color), "{name}");
        }
    }

    #[test]
    fn a_bright_color_is_shown_exactly_as_picked() {
        for main in [0x00ff00, 0x2fbf4f, 0x2a9bff, 0xffd000, 0xff00ff, 0xffffff].map(Color::hex) {
            let shown = Skin::new(main).paint["accent"];
            let apart = shown.rgb().iter().zip(main.rgb()).map(|(a, b)| a.abs_diff(b)).max();
            assert!(apart <= Some(2), "{main} became {shown}");
        }
    }

    #[test]
    fn every_color_stays_readable() {
        for main in PICKED.map(Color::hex) {
            let skin = Skin::new(main);
            for name in ["text", "soft", "accent", "lcd-text", "hot-text"] {
                assert!(skin.paint[name].contrast(skin.paint["panel"]) >= 4.5, "{name} in {main}");
            }
            // Names of the programs on the plate of a channel.
            let plate = skin.pixels.iter().find(|(from, _)| *from == Color::hex(0x541314)).unwrap().1;
            assert!(skin.paint["text"].contrast(plate) >= 4.5, "plate in {main}: {plate}");
        }
    }

    #[test]
    fn green_has_no_red_left_and_gray_has_no_color() {
        for (from, to) in Skin::new(Color::hex(0x00ff00)).pixels {
            let [r, g, b] = to.rgb();
            assert!(g >= r && g >= b, "{from} became {to}");
        }
        for (from, to) in Skin::new(Color::hex(0x808080)).pixels {
            let [r, g, b] = to.rgb();
            assert!(r.abs_diff(g) <= 1 && g.abs_diff(b) <= 1, "{from} became {to}");
        }
    }
}
