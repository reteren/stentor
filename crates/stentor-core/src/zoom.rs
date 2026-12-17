//! The size of the whole window, on top of the scale Windows gives the screen.
//!
//! The window was drawn for a large screen: 1040 × 900 GPUI pixels. On a small one it does not fit, so by
//! default it takes the largest size up to 100 % at which it does. The user can pick a size instead.

/// The window's size at 100 %, in pixels of the screen's own scale.
pub const DESIGN: (f32, f32) = (1040., 900.);
/// The sizes the user can pick, in percent.
pub const MIN: u16 = 50;
pub const MAX: u16 = 150;
/// The step of the − and + buttons.
pub const STEP: u16 = 10;
/// Room kept between the window and the edges of the screen's work area, per side.
const MARGIN: f32 = 24.;

/// The largest size, in whole 5 %, at which the window fits a work area of `width` × `height` pixels
/// of the screen's own scale; never above 100 %, never below [`MIN`].
pub fn fit(width: f32, height: f32) -> u16 {
    let k = ((width - 2. * MARGIN) / DESIGN.0).min((height - 2. * MARGIN) / DESIGN.1).min(1.);
    let percent = (k * 100. + 1e-3).floor().max(0.) as u16;
    (percent / 5 * 5).clamp(MIN, 100)
}

/// The size in use: the user's, or `fit` when the user left it to the screen (`None`).
pub fn effective(chosen: Option<u16>, fit: u16) -> u16 {
    chosen.map_or(fit, |p| p.clamp(MIN, MAX))
}

/// The size after a press of − or +, from `current`: the next multiple of [`STEP`] that way.
pub fn step(current: u16, up: bool) -> u16 {
    let next = if up { (current / STEP + 1) * STEP } else { current.saturating_sub(1) / STEP * STEP };
    next.clamp(MIN, MAX)
}

/// The DPI the window is drawn at: the screen's DPI times the size.
pub fn dpi(screen: u32, percent: u16) -> u32 {
    ((screen * u32::from(percent)) as f32 / 100.).round().max(1.) as u32
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_large_screen_keeps_the_drawn_size() {
        // 2560 × 1440 at 100 %, taskbar 48.
        assert_eq!(fit(2560., 1392.), 100);
        // Full HD at 100 %.
        assert_eq!(fit(1920., 1032.), 100);
    }

    #[test]
    fn a_laptop_screen_gets_a_smaller_window() {
        // Full HD at 125 %: 1536 × 825.6 of work area.
        assert_eq!(fit(1536., 825.6), 85);
        // Full HD at 150 %.
        assert_eq!(fit(1280., 688.), 70);
        // Tiny screens stop at the smallest size.
        assert_eq!(fit(800., 400.), MIN);
    }

    #[test]
    fn the_users_size_wins_and_stays_in_range() {
        assert_eq!(effective(None, 85), 85);
        assert_eq!(effective(Some(120), 85), 120);
        assert_eq!(effective(Some(400), 85), MAX);
        assert_eq!(effective(Some(10), 85), MIN);
    }

    #[test]
    fn steps_land_on_tens() {
        assert_eq!(step(85, true), 90);
        assert_eq!(step(85, false), 80);
        assert_eq!(step(90, true), 100);
        assert_eq!(step(90, false), 80);
        assert_eq!(step(MAX, true), MAX);
        assert_eq!(step(MIN, false), MIN);
    }

    #[test]
    fn dpi_follows_the_size() {
        assert_eq!(dpi(120, 100), 120);
        assert_eq!(dpi(120, 85), 102);
        assert_eq!(dpi(96, 150), 144);
    }
}
