//! The skin's bitmaps, inside the exe and painted in the main color, and the colors of what code draws.

use std::collections::{BTreeMap, HashMap};

use gpui_kit::{rgb, Rgba};
use stentor_core::{Color, Skin as Tints};

macro_rules! bitmaps {
    ($($name:literal),* $(,)?) => {
        &[$(($name, include_bytes!(concat!("../../../public/skin/", $name, ".png")) as &[u8])),*]
    };
}

const FILES: &[(&str, &[u8])] = bitmaps!(
    "blood-1",
    "blood-2",
    "blood-3",
    "blood-4",
    "blood-5",
    "button",
    "button-hover",
    "button-lit",
    "button-pressed",
    "divider",
    "divider-cap-l",
    "divider-cap-r",
    "eq-cap",
    "eq-graph-bezel",
    "eq-slot",
    "fader-cap",
    "fader-slot",
    "frame-corner-bl",
    "frame-corner-br",
    "frame-corner-tl",
    "frame-corner-tr",
    "frame-edge-bottom",
    "frame-edge-left",
    "frame-edge-right",
    "frame-edge-top",
    "fx-bay",
    "knob-ring",
    "knob-strip",
    "lcd-bezel",
    "master-bay-bottom",
    "master-bay-mid",
    "master-bay-top",
    "meter-slot",
    "plate-iron",
    "settings-frame",
    "settings-plate",
    "strip",
    "title-button",
    "title-button-hover",
    "title-button-pressed",
);

/// Bitmaps with red in them, the ones another main color changes. The steel plate keeps its color.
const UNCOLORED: &[&str] = &["plate-iron"];

/// One skin pixel is this many logical pixels.
pub const PIXEL: f32 = 2.;

/// A bitmap of the skin: straight RGBA, one entry per skin pixel.
pub struct Bitmap {
    pub w: u32,
    pub h: u32,
    pub px: Vec<[u8; 4]>,
}

impl Bitmap {
    fn decode(png: &[u8]) -> Self {
        let image = image::load_from_memory_with_format(png, image::ImageFormat::Png)
            .expect("the skin's bitmaps are part of the exe")
            .into_rgba8();
        let (w, h) = image.dimensions();
        Self { w, h, px: image.pixels().map(|p| p.0).collect() }
    }

    pub fn at(&self, x: u32, y: u32) -> [u8; 4] {
        self.px[(y * self.w + x) as usize]
    }
}

/// Skin pixels a 9-slice bitmap keeps at each side.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Insets {
    pub top: u32,
    pub right: u32,
    pub bottom: u32,
    pub left: u32,
}

pub struct Skin {
    pub main: Color,
    bitmaps: HashMap<&'static str, Bitmap>,
    slices: HashMap<String, Insets>,
    paint: BTreeMap<&'static str, Color>,
}

impl Skin {
    pub fn new(main: Color) -> Self {
        let tints = Tints::new(main);
        let swap: HashMap<[u8; 3], [u8; 3]> =
            tints.pixels.iter().map(|(from, to)| (from.rgb(), to.rgb())).collect();
        let bitmaps = FILES
            .iter()
            .map(|&(name, png)| {
                let mut bitmap = Bitmap::decode(png);
                if !UNCOLORED.contains(&name) {
                    for p in &mut bitmap.px {
                        if let Some(to) = swap.get(&[p[0], p[1], p[2]]) {
                            p[..3].copy_from_slice(to);
                        }
                    }
                }
                (name, bitmap)
            })
            .collect();
        Self { main, bitmaps, slices: slices(), paint: tints.paint }
    }

    pub fn bitmap(&self, name: &str) -> &Bitmap {
        self.bitmaps.get(name).unwrap_or_else(|| panic!("no bitmap {name} in the skin"))
    }

    pub fn insets(&self, name: &str) -> Insets {
        self.slices.get(name).copied().unwrap_or_default()
    }

    /// A color of the skin for what code draws, by its CSS name.
    pub fn color(&self, name: &str) -> Rgba {
        let [r, g, b] = self.paint.get(name).map_or([255, 0, 255], |c| c.rgb());
        rgb(u32::from_be_bytes([0, r, g, b]))
    }
}

fn slices() -> HashMap<String, Insets> {
    let json: serde_json::Value = serde_json::from_str(include_str!("../../../public/skin/slices.json"))
        .expect("slices.json is part of the exe");
    let side =
        |v: &serde_json::Value, key: &str| v.get(key).and_then(serde_json::Value::as_u64).unwrap_or(0) as u32;
    json.as_object()
        .into_iter()
        .flatten()
        .filter(|(_, v)| v.is_object())
        .map(|(name, v)| {
            let insets = Insets {
                top: side(v, "top"),
                right: side(v, "right"),
                bottom: side(v, "bottom"),
                left: side(v, "left"),
            };
            (name.clone(), insets)
        })
        .collect()
}

/// `#rrggbb` as a GPUI color.
pub fn hex(rgb_hex: u32) -> Rgba {
    rgb(rgb_hex)
}
