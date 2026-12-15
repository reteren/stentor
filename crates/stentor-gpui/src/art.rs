//! Boxes painted with the skin. Each one gets its picture made for its size on screen (see `raster`),
//! kept while it is in use and dropped from the GPU when it is not.

use std::collections::HashMap;
use std::sync::Arc;

use gpui_kit::{canvas, App, Bounds, Corners, Global, IntoElement, Pixels, RenderImage, Styled, Window};

use crate::raster::{Area, Part, Raster, Repeat};
use crate::skin::{Bitmap, Skin, PIXEL};

/// What a box shows. Lengths are logical pixels, as the web window's CSS had them.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum Art {
    /// `border-image`: the bitmap, the slices it is cut by, and how its middle fills.
    Nine(&'static str, &'static str, Repeat),
    /// `background` with a tile size and where the first tile starts, repeated along x and y as asked.
    Tile { name: &'static str, tile: (i32, i32), at: (i32, i32), repeat: (bool, bool) },
    /// The whole bitmap stretched over the box.
    Stretch(&'static str),
    /// The same, under CSS `filter: brightness(1.3)`, as a title button under the hand.
    Bright(&'static str),
    /// One part of a bitmap stretched over the box, like a frame of the knob strip.
    Part(&'static str, Part),
    /// A program's icon at skin size, stretched over the box; dimmed and gray while it is quiet.
    Icon(String, bool),
    /// The selected strip's glow: CSS `drop-shadow(0 0 2px accent) drop-shadow(0 0 1px accent)` of a
    /// 9-slice, `GLOW` pixels larger than it on every side.
    Glow(&'static str),
    /// The equalizer's graph on its background: the row of the curve in every column, the row of the first
    /// value before clamping, and whether the equalizer is on.
    Graph { rows: Vec<i32>, first: i32, on: bool },
    /// The color picker's field for a hue, in hundredths of a degree: white to the hue across, black
    /// coming up from below.
    Shade(u32),
    /// The strip of every hue under it.
    Hues,
    /// CSS `filter: drop-shadow(0 10px 16px rgb(0 0 0 / 0.6))` of the settings drawer: its frame with
    /// the plate inside, `SHADOW` pixels larger on every side.
    Shadow,
    /// The list's arrow, `Icon.svelte`'s chevron: a 1.5 px stroke on a 16 px grid, in a color.
    Chevron([u8; 3]),
}

/// How far the drawer's shadow reaches past it on every side.
pub const SHADOW: f32 = 64.;

/// The title buttons' `brightness()` under the hand.
pub const BRIGHT: f32 = 1.3;

/// How far the selected strip's glow reaches past it.
pub const GLOW: f32 = 6.;

impl Art {
    pub fn nine(name: &'static str) -> Self {
        Self::Nine(name, name, Repeat::Round)
    }

    fn draw(&self, skin: &Skin, icons: &HashMap<String, Bitmap>, w: u32, h: u32, scale: f32) -> Raster {
        let mut raster = Raster::new(w, h);
        let all = Area::new(0., 0., w as f32, h as f32);
        match *self {
            Self::Nine(name, sliced, repeat) => {
                raster.nine(skin.bitmap(name), skin.insets(sliced), PIXEL * scale, repeat, all);
            }
            Self::Tile { name, tile, at, repeat } => {
                let tile = (tile.0 as f32 * scale, tile.1 as f32 * scale);
                let at = (at.0 as f32 * scale, at.1 as f32 * scale);
                raster.tile(skin.bitmap(name), tile, at, repeat, all);
            }
            Self::Stretch(name) => {
                let bitmap = skin.bitmap(name);
                raster.draw(bitmap, Part::whole(bitmap), all);
            }
            Self::Bright(name) => {
                let bitmap = skin.bitmap(name);
                raster.draw(bitmap, Part::whole(bitmap), all);
                raster.brightness(BRIGHT);
            }
            Self::Part(name, part) => raster.draw(skin.bitmap(name), part, all),
            Self::Icon(ref id, quiet) => {
                if let Some(icon) = icons.get(id) {
                    raster.draw(icon, Part::whole(icon), all);
                    if quiet {
                        raster.gray(0.45);
                    }
                }
            }
            Self::Graph { ref rows, first, on } => {
                let graph = graph_bitmap(skin, rows, first, on);
                raster.draw(&graph, Part::whole(&graph), all);
            }
            Self::Shade(hue) => {
                let pure = stentor_core::Hsv { h: hue as f32 / 100., s: 1., v: 1. }.color().rgb();
                for y in 0..h {
                    // `to top`: black at the bottom, see-through at the top.
                    let black = (y as f32 + 0.5) / h as f32;
                    for x in 0..w {
                        let t = (x as f32 + 0.5) / w as f32;
                        let c = pure.map(|p| (255. + (f32::from(p) - 255.) * t) * (1. - black));
                        raster.px[(y * w + x) as usize] = [c[0], c[1], c[2], 255.].map(|v| v.round() as u8);
                    }
                }
            }
            Self::Hues => {
                const STOPS: [u32; 7] =
                    [0xff0000, 0xffff00, 0x00ff00, 0x00ffff, 0x0000ff, 0xff00ff, 0xff0000];
                let rgb = |hex: u32| [(hex >> 16) as f32, (hex >> 8 & 255) as f32, (hex & 255) as f32];
                for x in 0..w {
                    let t = (x as f32 + 0.5) / w as f32 * 6.;
                    let i = (t.floor() as usize).min(5);
                    let (a, b, f) = (rgb(STOPS[i]), rgb(STOPS[i + 1]), t - i as f32);
                    let c = [0, 1, 2].map(|k| (a[k] + (b[k] - a[k]) * f).round() as u8);
                    for y in 0..h {
                        raster.px[(y * w + x) as usize] = [c[0], c[1], c[2], 255];
                    }
                }
            }
            Self::Shadow => {
                let margin = SHADOW * scale;
                let drop = 10. * scale;
                let inner = Area::new(margin, margin + drop, w as f32 - 2. * margin, h as f32 - 2. * margin);
                raster.nine(
                    skin.bitmap("settings-frame"),
                    skin.insets("settings-frame"),
                    PIXEL * scale,
                    Repeat::Round,
                    inner,
                );
                // The plate fills the frame's middle.
                let border = 14. * PIXEL * scale;
                let (x0, y0) = ((inner.x + border) as u32, (inner.y + border) as u32);
                let (x1, y1) = ((inner.x + inner.w - border) as u32, (inner.y + inner.h - border) as u32);
                for y in y0..y1.min(h) {
                    for x in x0..x1.min(w) {
                        raster.px[(y * w + x) as usize][3] = 255;
                    }
                }
                raster.shadow_only(16. * scale, [0, 0, 0], 0.6);
            }
            Self::Chevron(color) => {
                // Distance from the path `m4.5 6.5 3.5 3.5 3.5-3.5`, sampled 4 x 4 times a pixel.
                let unit = w as f32 / 16.;
                let segments = [((4.5, 6.5), (8., 10.)), ((8., 10.), (11.5, 6.5))];
                let near = |px: f32, py: f32| {
                    segments.iter().any(|&((ax, ay), (bx, by))| {
                        let (dx, dy) = (bx - ax, by - ay);
                        let t = (((px - ax) * dx + (py - ay) * dy) / (dx * dx + dy * dy)).clamp(0., 1.);
                        (px - ax - t * dx).hypot(py - ay - t * dy) <= 0.75
                    })
                };
                for y in 0..h {
                    for x in 0..w {
                        let mut inside = 0;
                        for k in 0..16 {
                            let sx = (x as f32 + (k % 4) as f32 / 4. + 0.125) / unit;
                            let sy = (y as f32 + (k / 4) as f32 / 4. + 0.125) / unit;
                            inside += u32::from(near(sx, sy));
                        }
                        let a = (inside * 255 / 16) as u8;
                        raster.px[(y * w + x) as usize] = [color[0], color[1], color[2], a];
                    }
                }
            }
            Self::Glow(name) => {
                let margin = GLOW * scale;
                let inner = Area::new(margin, margin, w as f32 - 2. * margin, h as f32 - 2. * margin);
                raster.nine(skin.bitmap(name), skin.insets(name), PIXEL * scale, Repeat::Round, inner);
                let accent = skin.color("accent");
                let accent = [
                    (accent.r * 255.).round() as u8,
                    (accent.g * 255.).round() as u8,
                    (accent.b * 255.).round() as u8,
                ];
                // CSS has 2 and 1 px. Chromium's blur reaches a little further than an exact Gaussian: 1.5 for the
                // second matches its pixels to within 3 levels of 255.
                raster.drop_shadow(scale, accent, &[2., 1.5]);
            }
        }
        raster
    }
}

/// The web window's `<canvas>` of the equalizer, one pixel per skin pixel, over the graph's background.
fn graph_bitmap(skin: &Skin, rows: &[i32], first: i32, on: bool) -> Bitmap {
    use crate::effects::{x_of, y_of, H, MARKS, W};
    use crate::ui::js_round;
    let rgb = |name: &str| {
        let c = skin.color(name);
        [(c.r * 255.).round() as u8, (c.g * 255.).round() as u8, (c.b * 255.).round() as u8]
    };
    // Transparent where nothing is drawn: the graph's background and the bezel's middle show through.
    let mut bitmap = Bitmap { w: W, h: H, px: vec![[0; 4]; (W * H) as usize] };
    let put = |x: i32, y: i32, color: [u8; 3], alpha: f32, bitmap: &mut Bitmap| {
        if x < 0 || y < 0 || x >= W as i32 || y >= H as i32 {
            return;
        }
        let p = &mut bitmap.px[(y as u32 * W + x as u32) as usize];
        *p = crate::raster::over([color[0], color[1], color[2], (alpha * 255.).round() as u8], *p);
    };
    let grid = rgb("graph-grid");
    for mark in MARKS {
        for y in (0..H as i32).step_by(2) {
            put(js_round(x_of(mark)) as i32, y, grid, 1., &mut bitmap);
        }
    }
    for db in [-12., -6., 6., 12.] {
        for x in (0..W as i32).step_by(2) {
            put(x, js_round(y_of(db)) as i32, grid, 1., &mut bitmap);
        }
    }
    let zero_color = rgb("graph-zero");
    let zero = js_round(y_of(0.)) as i32;
    for x in 0..W as i32 {
        put(x, zero, zero_color, 1., &mut bitmap);
    }
    let curve = rgb(if on { "accent" } else { "curve-off" });
    let mut last = first;
    for (x, &y) in rows.iter().enumerate() {
        let x = x as i32;
        for fill in y.min(zero)..y.max(zero) {
            put(x, fill, curve, 0.22, &mut bitmap);
        }
        for fill in y.min(last)..=y.max(last) {
            put(x, fill, curve, 1., &mut bitmap);
        }
        last = y;
    }
    bitmap
}

/// The skin and the pictures made from it.
pub struct Gallery {
    pub skin: Arc<Skin>,
    /// Programs' icons at skin size, by program.
    icons: HashMap<String, Bitmap>,
    images: HashMap<(Art, u32, u32), (Arc<RenderImage>, u64)>,
    texts: HashMap<TextKey, (Option<TextImage>, u64)>,
    frame: u64,
}

/// A line of text by its content, font size and color, all in screen pixels.
pub type TextKey = (String, u32, [u8; 4]);

/// A line of text drawn: the picture and its top left corner from the baseline origin, in screen pixels.
#[derive(Clone)]
pub struct TextImage {
    pub image: Arc<RenderImage>,
    pub left: i32,
    pub top: i32,
    pub w: u32,
    pub h: u32,
}

impl Global for Gallery {}

impl Gallery {
    pub fn new(skin: Skin) -> Self {
        Self {
            skin: Arc::new(skin),
            icons: HashMap::new(),
            images: HashMap::new(),
            texts: HashMap::new(),
            frame: 0,
        }
    }

    /// Another main color: every picture is made again.
    pub fn set_skin(&mut self, skin: Skin, window: &mut Window) {
        self.skin = Arc::new(skin);
        for (_, (image, _)) in self.images.drain() {
            let _ = window.drop_image(image);
        }
    }

    /// Called once a frame, before painting: pictures nobody painted in the last frames leave the GPU.
    pub fn next_frame(&mut self, window: &mut Window) {
        self.frame += 1;
        let keep_after = self.frame.saturating_sub(3);
        let old: Vec<_> =
            self.images.iter().filter(|(_, (_, used))| *used < keep_after).map(|(k, _)| k.clone()).collect();
        for key in old {
            if let Some((image, _)) = self.images.remove(&key) {
                let _ = window.drop_image(image);
            }
        }
        let old: Vec<_> =
            self.texts.iter().filter(|(_, (_, used))| *used < keep_after).map(|(k, _)| k.clone()).collect();
        for key in old {
            if let Some((Some(text), _)) = self.texts.remove(&key) {
                let _ = window.drop_image(text.image);
            }
        }
    }

    /// A line of text drawn as Chromium draws it; `glyphs` are glyph ids and their x in screen pixels.
    pub fn text(&mut self, key: TextKey, glyphs: &[(u16, f32)]) -> Option<TextImage> {
        let frame = self.frame;
        let entry = self.texts.entry(key).or_insert_with_key(|(_, size, [r, g, b, a])| {
            let picture = crate::type_::draw(glyphs, *size as f32 / 64., [*r, *g, *b]);
            let text = picture.map(|mut p| {
                if *a < 255 {
                    for px in &mut p.bitmap.px {
                        px[3] = (u32::from(px[3]) * u32::from(*a) / 255) as u8;
                    }
                }
                let (w, h) = (p.bitmap.w, p.bitmap.h);
                TextImage { image: Raster::from(p.bitmap).into_image(), left: p.left, top: p.top, w, h }
            });
            (text, frame)
        });
        entry.1 = frame;
        entry.0.clone()
    }

    pub fn has_icon(&self, program: &str) -> bool {
        self.icons.contains_key(program)
    }

    /// The icon as the web window showed it: raw RGBA drawn smoothly into 16 skin pixels.
    pub fn add_icon(&mut self, program: &str, rgba: Option<Vec<u8>>) {
        let icon = rgba.and_then(|rgba| crate::raster::shrink(&rgba, 16)).unwrap_or(Bitmap {
            w: 1,
            h: 1,
            px: vec![[0; 4]],
        });
        self.icons.insert(program.to_owned(), icon);
    }

    fn image(&mut self, art: &Art, w: u32, h: u32, scale: f32) -> Arc<RenderImage> {
        let frame = self.frame;
        let skin = self.skin.clone();
        let icons = &self.icons;
        let entry = self
            .images
            .entry((art.clone(), w, h))
            .or_insert_with(|| (art.draw(&skin, icons, w, h, scale).into_image(), frame));
        entry.1 = frame;
        entry.0.clone()
    }
}

/// Screen pixels of a box, rounded as GPUI rounds the image it paints there.
fn screen_size(bounds: Bounds<Pixels>, scale: f32) -> (u32, u32) {
    let w = (f32::from(bounds.size.width) * scale).round().max(0.) as u32;
    let h = (f32::from(bounds.size.height) * scale).round().max(0.) as u32;
    (w, h)
}

/// Paints `art` over `bounds`, from inside another element's paint.
pub fn paint_art(art: &Art, bounds: Bounds<Pixels>, window: &mut Window, cx: &mut App) {
    let scale = window.scale_factor();
    let (w, h) = screen_size(bounds, scale);
    if w == 0 || h == 0 {
        return;
    }
    let image = cx.global_mut::<Gallery>().image(art, w, h, scale);
    let _ = window.paint_image(bounds, bounds, Corners::default(), image, 0, false);
}

/// A box filled with `art`. Size and place it like any other element.
pub fn art(art: Art) -> impl IntoElement + Styled {
    canvas(
        |_, _, _| {},
        move |bounds, (), window: &mut Window, cx: &mut App| paint_art(&art, bounds, window, cx),
    )
}
