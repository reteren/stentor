//! Skin bitmaps blown up to screen pixels on the processor.
//!
//! GPUI draws images with linear filtering (D3D11), which would blur the skin's 2×2 pixels. So every
//! picture is made here at the exact size it has on screen, nearest pixel, and the GPU draws it one
//! to one. The rules follow the CSS the web window used: `background` tiles and `border-image`.

use std::sync::Arc;

use gpui_kit::RenderImage;
use image::{Frame, RgbaImage};

use crate::skin::{Bitmap, Insets};

/// A rectangle in screen pixels, which may start between pixels.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Area {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
}

impl Area {
    pub const fn new(x: f32, y: f32, w: f32, h: f32) -> Self {
        Self { x, y, w, h }
    }
}

/// A part of a bitmap, in skin pixels.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Part {
    pub x: u32,
    pub y: u32,
    pub w: u32,
    pub h: u32,
}

impl Part {
    pub const fn new(x: u32, y: u32, w: u32, h: u32) -> Self {
        Self { x, y, w, h }
    }

    pub fn whole(bitmap: &Bitmap) -> Self {
        Self::new(0, 0, bitmap.w, bitmap.h)
    }
}

/// How the middle of a 9-slice and its edges fill their room, as in CSS `border-image-repeat`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Repeat {
    /// Repeated, each copy scaled so that a whole number of them fits.
    Round,
    /// One copy stretched over the whole room.
    Stretch,
}

/// Straight RGBA pixels of the screen.
pub struct Raster {
    pub w: u32,
    pub h: u32,
    pub px: Vec<[u8; 4]>,
}

impl From<Bitmap> for Raster {
    fn from(bitmap: Bitmap) -> Self {
        Self { w: bitmap.w, h: bitmap.h, px: bitmap.px }
    }
}

impl Raster {
    pub fn new(w: u32, h: u32) -> Self {
        Self { w, h, px: vec![[0; 4]; (w * h) as usize] }
    }

    pub fn at(&self, x: u32, y: u32) -> [u8; 4] {
        self.px[(y * self.w + x) as usize]
    }

    /// Draws `part` of `bitmap` stretched over `to`, nearest pixel, over what is there, clipped to `clip`.
    pub fn draw_clipped(&mut self, bitmap: &Bitmap, part: Part, to: Area, clip: Area) {
        if part.w == 0 || part.h == 0 || to.w <= 0. || to.h <= 0. {
            return;
        }
        let left = to.x.max(clip.x);
        let top = to.y.max(clip.y);
        let right = (to.x + to.w).min(clip.x + clip.w);
        let bottom = (to.y + to.h).min(clip.y + clip.h);
        // Pixels whose centres lie inside, as a rasterizer counts them.
        let columns = first_pixel(left).max(0)..first_pixel(right).min(self.w as i32);
        let rows = first_pixel(top).max(0)..first_pixel(bottom).min(self.h as i32);
        // Chromium first scales a picture to whole pixels, `ceil` of its size, then into its place: two
        // nearest-pixel steps, which matter when a 9-slice copy is a fraction of a pixel long. A screen
        // pixel whose centre falls exactly on the border of two pixels takes the first of them.
        let whole = |length: f32| (length - 1e-3).ceil().max(1.);
        let (iw, ih) = (whole(to.w), whole(to.h));
        let sample = |at: f32, length: f32, inner: f32, size: u32| {
            let j = ((at * inner / length - 1e-4).floor().clamp(0., inner - 1.) + 0.5) * size as f32 / inner;
            ((j - 1e-4).floor().max(0.) as u32).min(size - 1)
        };
        for y in rows {
            let v = sample(y as f32 + 0.5 - to.y, to.h, ih, part.h);
            for x in columns.clone() {
                let u = sample(x as f32 + 0.5 - to.x, to.w, iw, part.w);
                let source = bitmap.at(part.x + u, part.y + v);
                let i = (y as u32 * self.w + x as u32) as usize;
                self.px[i] = over(source, self.px[i]);
            }
        }
    }

    pub fn draw(&mut self, bitmap: &Bitmap, part: Part, to: Area) {
        let all = Area::new(0., 0., self.w as f32, self.h as f32);
        self.draw_clipped(bitmap, part, to, all);
    }

    /// CSS `background`: copies of `tile` size from `origin`, repeated along the axes asked, inside `room`.
    pub fn tile(
        &mut self,
        bitmap: &Bitmap,
        tile: (f32, f32),
        origin: (f32, f32),
        repeat: (bool, bool),
        room: Area,
    ) {
        let part = Part::whole(bitmap);
        let (tw, th) = tile;
        if tw <= 0. || th <= 0. {
            return;
        }
        let xs: Vec<f32> =
            if repeat.0 { steps(origin.0, tw, room.x, room.x + room.w) } else { vec![origin.0] };
        let ys: Vec<f32> =
            if repeat.1 { steps(origin.1, th, room.y, room.y + room.h) } else { vec![origin.1] };
        for &y in &ys {
            for &x in &xs {
                self.draw_clipped(bitmap, part, Area::new(x, y, tw, th), room);
            }
        }
    }

    /// CSS `border-image: <bitmap> <insets> fill <repeat>` with the border as wide as the insets times `scale`.
    pub fn nine(&mut self, bitmap: &Bitmap, insets: Insets, scale: f32, repeat: Repeat, to: Area) {
        let Insets { top, right, bottom, left } = insets;
        let (mw, mh) = (bitmap.w - left - right, bitmap.h - top - bottom);
        let (l, r, t, b) =
            (left as f32 * scale, right as f32 * scale, top as f32 * scale, bottom as f32 * scale);
        let (inner_w, inner_h) = ((to.w - l - r).max(0.), (to.h - t - b).max(0.));
        let (x0, x1, x2) = (to.x, to.x + l, to.x + to.w - r);
        let (y0, y1, y2) = (to.y, to.y + t, to.y + to.h - b);

        // Corners, at the border's own scale.
        self.draw(bitmap, Part::new(0, 0, left, top), Area::new(x0, y0, l, t));
        self.draw(bitmap, Part::new(bitmap.w - right, 0, right, top), Area::new(x2, y0, r, t));
        self.draw(bitmap, Part::new(0, bitmap.h - bottom, left, bottom), Area::new(x0, y2, l, b));
        self.draw(
            bitmap,
            Part::new(bitmap.w - right, bitmap.h - bottom, right, bottom),
            Area::new(x2, y2, r, b),
        );

        // Edges and middle: copies along their length, scaled like the border across it.
        let across_x = fit(mw as f32 * scale, inner_w, repeat);
        let across_y = fit(mh as f32 * scale, inner_h, repeat);
        let row = |raster: &mut Self, y: u32, h: u32, top: f32, height: f32| {
            raster.strip(
                bitmap,
                Part::new(left, y, mw, h),
                Area::new(x1, top, inner_w, height),
                across_x,
                true,
            );
        };
        row(self, 0, top, y0, t);
        row(self, bitmap.h - bottom, bottom, y2, b);
        self.strip(bitmap, Part::new(0, top, left, mh), Area::new(x0, y1, l, inner_h), across_y, false);
        self.strip(
            bitmap,
            Part::new(bitmap.w - right, top, right, mh),
            Area::new(x2, y1, r, inner_h),
            across_y,
            false,
        );
        // The middle repeats both ways.
        for y in starts(y1, across_y) {
            self.strip(
                bitmap,
                Part::new(left, top, mw, mh),
                Area::new(x1, y, inner_w, across_y.1),
                across_x,
                true,
            );
        }
    }

    /// Copies of `part` along one axis of `room`: `(count, length)` from [`fit`].
    fn strip(&mut self, bitmap: &Bitmap, part: Part, room: Area, copies: (u32, f32), horizontal: bool) {
        if part.w == 0 || part.h == 0 {
            return;
        }
        let (count, length) = copies;
        for i in 0..count {
            let step = i as f32 * length;
            let to = if horizontal {
                Area::new(room.x + step, room.y, length, room.h)
            } else {
                Area::new(room.x, room.y + step, room.w, length)
            };
            self.draw_clipped(bitmap, part, to, room);
        }
    }

    /// CSS `filter: grayscale(1)` and `opacity`.
    /// CSS `filter: brightness(k)`: every channel times `k`, alpha kept.
    pub fn brightness(&mut self, k: f32) {
        for p in &mut self.px {
            for c in &mut p[..3] {
                *c = (f32::from(*c) * k).round().min(255.) as u8;
            }
        }
    }

    pub fn gray(&mut self, opacity: f32) {
        for p in &mut self.px {
            let [r, g, b, a] = p.map(f32::from);
            let y = (0.2126 * r + 0.7152 * g + 0.0722 * b).round().clamp(0., 255.) as u8;
            *p = [y, y, y, (a * opacity).round() as u8];
        }
    }

    /// CSS `drop-shadow(0 0 <blur> color)` once for each blur, in CSS pixels: what is drawn goes over its
    /// own blurred outline.
    pub fn drop_shadow(&mut self, scale: f32, color: [u8; 3], blurs: &[f32]) {
        for &blur in blurs {
            // In `drop-shadow` the blur is the standard deviation itself, unlike `box-shadow`.
            let sigma = blur * scale;
            let alpha: Vec<f32> = self.px.iter().map(|p| f32::from(p[3]) / 255.).collect();
            let shadow = gaussian(&alpha, self.w as usize, self.h as usize, sigma);
            for (p, s) in self.px.iter_mut().zip(shadow) {
                let below = [color[0], color[1], color[2], (s * 255.).round().clamp(0., 255.) as u8];
                *p = over(*p, below);
            }
        }
    }

    /// Only the blurred shadow of what is drawn, in `color` at `opacity`: what was drawn is gone.
    pub fn shadow_only(&mut self, sigma: f32, color: [u8; 3], opacity: f32) {
        let alpha: Vec<f32> = self.px.iter().map(|p| f32::from(p[3]) / 255.).collect();
        let shadow = gaussian(&alpha, self.w as usize, self.h as usize, sigma);
        for (p, s) in self.px.iter_mut().zip(shadow) {
            *p = [color[0], color[1], color[2], (s * opacity * 255.).round().clamp(0., 255.) as u8];
        }
    }

    /// The pixels for GPUI, which wants them blue first.
    pub fn into_image(self) -> Arc<RenderImage> {
        let mut bytes = Vec::with_capacity(self.px.len() * 4);
        for [r, g, b, a] in self.px {
            bytes.extend_from_slice(&[b, g, r, a]);
        }
        let buffer = RgbaImage::from_raw(self.w, self.h, bytes).expect("the size matches the pixels");
        Arc::new(RenderImage::new(vec![Frame::new(buffer)]))
    }

    /// The pixels as a picture, to compare with the web window.
    pub fn to_rgba(&self) -> RgbaImage {
        RgbaImage::from_raw(self.w, self.h, self.px.concat()).expect("the size matches the pixels")
    }
}

/// A square RGBA picture drawn smoothly into `size` pixels, as a canvas `drawImage` does (bilinear,
/// premultiplied).
pub fn shrink(rgba: &[u8], size: u32) -> Option<Bitmap> {
    let side = ((rgba.len() / 4) as f64).sqrt() as usize;
    if side == 0 || side * side * 4 != rgba.len() {
        return None;
    }
    let texel = |x: isize, y: isize| {
        let (x, y) = (x.clamp(0, side as isize - 1) as usize, y.clamp(0, side as isize - 1) as usize);
        let p = &rgba[(y * side + x) * 4..][..4];
        let a = f32::from(p[3]) / 255.;
        [f32::from(p[0]) * a, f32::from(p[1]) * a, f32::from(p[2]) * a, f32::from(p[3])]
    };
    let ratio = side as f32 / size as f32;
    let mut px = Vec::with_capacity((size * size) as usize);
    for y in 0..size {
        for x in 0..size {
            let (sx, sy) = ((x as f32 + 0.5) * ratio - 0.5, (y as f32 + 0.5) * ratio - 0.5);
            let (x0, y0) = (sx.floor(), sy.floor());
            let (fx, fy) = (sx - x0, sy - y0);
            let (x0, y0) = (x0 as isize, y0 as isize);
            let mut sum = [0f32; 4];
            for (dx, dy, wgt) in [
                (0, 0, (1. - fx) * (1. - fy)),
                (1, 0, fx * (1. - fy)),
                (0, 1, (1. - fx) * fy),
                (1, 1, fx * fy),
            ] {
                let t = texel(x0 + dx, y0 + dy);
                for c in 0..4 {
                    sum[c] += t[c] * wgt;
                }
            }
            let a = sum[3];
            let un = |c: f32| if a > 0. { (c * 255. / a).round().clamp(0., 255.) as u8 } else { 0 };
            px.push([un(sum[0]), un(sum[1]), un(sum[2]), a.round().clamp(0., 255.) as u8]);
        }
    }
    Some(Bitmap { w: size, h: size, px })
}

/// A separable Gaussian blur of a single channel.
fn gaussian(values: &[f32], w: usize, h: usize, sigma: f32) -> Vec<f32> {
    if sigma <= 0. {
        return values.to_vec();
    }
    let radius = (sigma * 3.).ceil() as isize;
    let mut kernel: Vec<f32> =
        (-radius..=radius).map(|i| (-((i * i) as f32) / (2. * sigma * sigma)).exp()).collect();
    let total: f32 = kernel.iter().sum();
    kernel.iter_mut().for_each(|k| *k /= total);
    let pass = |src: &[f32], horizontal: bool| {
        let mut out = vec![0f32; src.len()];
        for y in 0..h {
            for x in 0..w {
                let mut sum = 0.;
                for (k, weight) in kernel.iter().enumerate() {
                    let d = k as isize - radius;
                    let (sx, sy) =
                        if horizontal { (x as isize + d, y as isize) } else { (x as isize, y as isize + d) };
                    if sx >= 0 && sy >= 0 && (sx as usize) < w && (sy as usize) < h {
                        sum += src[sy as usize * w + sx as usize] * weight;
                    }
                }
                out[y * w + x] = sum;
            }
        }
        out
    };
    pass(&pass(values, true), false)
}

/// The first pixel whose centre is at or after `edge`.
fn first_pixel(edge: f32) -> i32 {
    (edge - 0.5).ceil() as i32
}

/// `src` over `dst`, straight alpha.
pub fn over(src: [u8; 4], dst: [u8; 4]) -> [u8; 4] {
    match src[3] {
        255 => src,
        0 => dst,
        a => {
            let a = f32::from(a) / 255.;
            let da = f32::from(dst[3]) / 255. * (1. - a);
            let out = a + da;
            let mix = |s: u8, d: u8| ((f32::from(s) * a + f32::from(d) * da) / out).round() as u8;
            [mix(src[0], dst[0]), mix(src[1], dst[1]), mix(src[2], dst[2]), (out * 255.).round() as u8]
        }
    }
}

/// How many copies of `length` fill `room`, and how long each one is.
fn fit(length: f32, room: f32, repeat: Repeat) -> (u32, f32) {
    if room <= 0. || length <= 0. {
        return (0, 0.);
    }
    match repeat {
        Repeat::Stretch => (1, room),
        Repeat::Round => {
            let count = ((room / length).round() as u32).max(1);
            (count, room / count as f32)
        }
    }
}

fn starts(from: f32, copies: (u32, f32)) -> impl Iterator<Item = f32> {
    (0..copies.0).map(move |i| from + i as f32 * copies.1)
}

/// Starts of tiles of `length` laid from `origin` that touch `start..end`.
fn steps(origin: f32, length: f32, start: f32, end: f32) -> Vec<f32> {
    let first = origin + ((start - origin) / length).floor() * length;
    let mut at = first;
    let mut out = Vec::new();
    while at < end {
        out.push(at);
        at += length;
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn bitmap(w: u32, h: u32) -> Bitmap {
        let px = (0..w * h).map(|i| [i as u8, 0, 0, 255]).collect();
        Bitmap { w, h, px }
    }

    #[test]
    fn a_skin_pixel_becomes_a_square_of_screen_pixels() {
        let b = bitmap(2, 1);
        let mut r = Raster::new(4, 2);
        r.draw(&b, Part::whole(&b), Area::new(0., 0., 4., 2.));
        let row: Vec<u8> = (0..4).map(|x| r.at(x, 1)[0]).collect();
        assert_eq!(row, [0, 0, 1, 1]);
    }

    #[test]
    fn round_fits_a_whole_number_of_copies() {
        assert_eq!(fit(10., 34., Repeat::Round), (3, 34. / 3.));
        assert_eq!(fit(10., 4., Repeat::Round), (1, 4.));
        assert_eq!(fit(10., 34., Repeat::Stretch), (1, 34.));
    }

    #[test]
    fn tiles_start_at_their_origin_even_before_the_room() {
        assert_eq!(steps(10., 4., 12., 20.), vec![10., 14., 18.]);
    }

    #[test]
    fn nine_keeps_the_corners_at_scale() {
        // 3×3 bitmap, one pixel per slice, blown up to 8×8 at scale 2.
        let b = bitmap(3, 3);
        let mut r = Raster::new(8, 8);
        let insets = Insets { top: 1, right: 1, bottom: 1, left: 1 };
        r.nine(&b, insets, 2., Repeat::Round, Area::new(0., 0., 8., 8.));
        assert_eq!(r.at(0, 0)[0], 0);
        assert_eq!(r.at(1, 1)[0], 0);
        assert_eq!(r.at(7, 7)[0], 8);
        assert_eq!(r.at(4, 4)[0], 4);
        assert_eq!(r.at(4, 0)[0], 1);
    }
}
