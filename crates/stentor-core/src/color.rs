use std::fmt;

use serde::{Deserialize, Serialize};

/// Written as `#rrggbb`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(try_from = "String", into = "String")]
pub struct Color([u8; 3]);

impl Color {
    pub const BLACK: Self = Self([0; 3]);
    pub const WHITE: Self = Self([255; 3]);

    pub const fn hex(rgb: u32) -> Self {
        let [_, r, g, b] = rgb.to_be_bytes();
        Self([r, g, b])
    }

    /// Red, green and blue.
    pub const fn rgb(self) -> [u8; 3] {
        self.0
    }

    /// Moved `amount` (0..=1) of the way to `other`.
    pub fn mix(self, other: Self, amount: f32) -> Self {
        let mut mixed = self.0;
        for (channel, target) in mixed.iter_mut().zip(other.0) {
            let from = f32::from(*channel);
            *channel = (from + (f32::from(target) - from) * amount).round() as u8;
        }
        Self(mixed)
    }

    /// WCAG contrast, 1..=21.
    pub fn contrast(self, other: Self) -> f32 {
        let (a, b) = (self.luminance(), other.luminance());
        (a.max(b) + 0.05) / (a.min(b) + 0.05)
    }

    /// Whether white reads better on it than black.
    pub fn is_dark(self) -> bool {
        self.contrast(Self::WHITE) > self.contrast(Self::BLACK)
    }

    /// This color, or the nearest one towards black or white that has at least
    /// the contrast `least` on `background`. Up to 4.5 is always possible.
    pub fn readable(self, background: Self, least: f32) -> Self {
        let end = if background.is_dark() { Self::WHITE } else { Self::BLACK };
        (0..20)
            .map(|step| self.mix(end, step as f32 / 20.0))
            .find(|color| color.contrast(background) >= least)
            .unwrap_or(end)
    }

    fn luminance(self) -> f32 {
        let [r, g, b] = self.0.map(|channel| {
            let value = f32::from(channel) / 255.0;
            if value <= 0.04045 {
                value / 12.92
            } else {
                ((value + 0.055) / 1.055).powf(2.4)
            }
        });
        0.2126 * r + 0.7152 * g + 0.0722 * b
    }
}

impl TryFrom<String> for Color {
    type Error = String;

    fn try_from(text: String) -> Result<Self, String> {
        text.strip_prefix('#')
            .filter(|hex| hex.len() == 6 && hex.bytes().all(|b| b.is_ascii_hexdigit()))
            .and_then(|hex| u32::from_str_radix(hex, 16).ok())
            .map(Self::hex)
            .ok_or_else(|| format!("{text} is not a color like #1a2b3c"))
    }
}

impl From<Color> for String {
    fn from(color: Color) -> Self {
        color.to_string()
    }
}

impl fmt::Display for Color {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        let [r, g, b] = self.0;
        write!(f, "#{r:02x}{g:02x}{b:02x}")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn text_form_round_trips_and_rejects_the_rest() {
        assert_eq!(Color::try_from("#1A2b3c".to_owned()).unwrap().to_string(), "#1a2b3c");
        for bad in ["", "1a2b3c", "#1a2b3", "#1a2b3cd", "#+a2b3c", "#1a2b3é", "red"] {
            assert!(Color::try_from(bad.to_owned()).is_err(), "{bad}");
        }
    }

    #[test]
    fn contrast_matches_wcag() {
        assert!((Color::BLACK.contrast(Color::WHITE) - 21.0).abs() < 0.01);
        assert!((Color::hex(0x777777).contrast(Color::WHITE) - 4.48).abs() < 0.01);
    }

    #[test]
    fn readable_keeps_a_good_color_and_fixes_a_bad_one() {
        let blue = Color::hex(0x005fb8);
        assert_eq!(blue.readable(Color::WHITE, 4.5), blue);
        for gray in (0..=255).map(|v| Color([v; 3])) {
            assert!(gray.readable(gray, 4.5).contrast(gray) >= 4.5, "{gray}");
        }
    }
}
