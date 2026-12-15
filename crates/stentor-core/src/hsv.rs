//! Hue, saturation and value of the main color, as the settings' color picker shows them.

use crate::Color;

/// `h` in degrees 0..360, `s` and `v` 0..=1.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Hsv {
    pub h: f32,
    pub s: f32,
    pub v: f32,
}

impl Hsv {
    /// The color, each channel rounded to a whole level.
    pub fn color(self) -> Color {
        let Hsv { h, s, v } = self;
        let part = |n: f32| {
            let k = (n + h / 60.) % 6.;
            let level = (v - v * s * k.min(4. - k).clamp(0., 1.)) * 255.;
            // `Math.round`: halves go up.
            (level + 0.5).floor().clamp(0., 255.) as u32
        };
        Color::hex(part(5.) << 16 | part(3.) << 8 | part(1.))
    }

    /// The color's hue, saturation and value. Gray has no hue of its own: it keeps `hue`, where the
    /// strip was.
    pub fn of(color: Color, hue: f32) -> Self {
        let [r, g, b] = color.rgb().map(|c| f32::from(c) / 255.);
        let v = r.max(g).max(b);
        let range = v - r.min(g).min(b);
        if range == 0. {
            return Self { h: hue, s: 0., v };
        }
        let h = if v == r {
            (g - b) / range
        } else if v == g {
            (b - r) / range + 2.
        } else {
            (r - g) / range + 4.
        };
        Self { h: (h * 60. + 360.) % 360., s: range / v, v }
    }
}

/// A color typed by hand: `#rrggbb` or `rrggbb`, spaces around it allowed.
pub fn parse_hex(text: &str) -> Option<Color> {
    let digits = text.trim();
    let digits = digits.strip_prefix('#').unwrap_or(digits);
    if digits.len() != 6 || !digits.chars().all(|c| c.is_ascii_hexdigit()) {
        return None;
    }
    u32::from_str_radix(digits, 16).ok().map(Color::hex)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn colors_go_there_and_back() {
        for hex in [0xff3a2a, 0x2fbf4f, 0x123456, 0xffffff, 0x000000, 0x808080] {
            let color = Color::hex(hex);
            assert_eq!(Hsv::of(color, 0.).color(), color, "{hex:06x}");
        }
    }

    #[test]
    fn gray_keeps_the_hue_it_had() {
        assert_eq!(Hsv::of(Color::hex(0x808080), 200.).h, 200.);
        assert_eq!(Hsv::of(Color::BLACK, 33.), Hsv { h: 33., s: 0., v: 0. });
    }

    #[test]
    fn the_main_color_reads_as_the_picker_shows_it() {
        let hsv = Hsv::of(Color::hex(0xff3a2a), 0.);
        assert!((hsv.h - 4.507).abs() < 0.01 && (hsv.s - 0.835).abs() < 0.001 && hsv.v == 1.);
    }

    #[test]
    fn typed_colors_need_six_digits() {
        assert_eq!(parse_hex(" #2FBF4F "), Some(Color::hex(0x2fbf4f)));
        assert_eq!(parse_hex("2fbf4f"), Some(Color::hex(0x2fbf4f)));
        for bad in ["#2fbf4", "#2fbf4fa", "#gggggg", "", "#"] {
            assert_eq!(parse_hex(bad), None, "{bad}");
        }
    }
}
