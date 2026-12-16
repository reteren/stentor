//! A scroll bar as Chromium draws and drives one: the thumb's place and length, how far the content moves
//! for a pixel of the thumb's travel, and how far a press on the track pages it.

/// A scroll bar over `view` pixels of `content` pixels, scrolled by `scrolled`; its thumb is at least `min`
/// long.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ScrollBar {
    pub view: f32,
    pub content: f32,
    pub scrolled: f32,
    pub min: f32,
}

/// Which way a press on the bar goes.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum BarPress {
    /// On the thumb: the hand takes it.
    Thumb,
    /// On the track: the content pages to this offset.
    Page(f32),
}

impl ScrollBar {
    /// Whether the content does not fit and the bar shows.
    pub fn shows(&self) -> bool {
        self.content > self.view + 0.5
    }

    /// The thumb's length along the track.
    pub fn length(&self) -> f32 {
        (self.view * self.view / self.content.max(1.)).round().max(self.min).min(self.view)
    }

    /// Where the thumb starts along the track.
    pub fn at(&self) -> f32 {
        if self.content <= self.view {
            return 0.;
        }
        (self.scrolled / (self.content - self.view) * (self.view - self.length())).round()
    }

    /// The farthest the content scrolls.
    pub fn most(&self) -> f32 {
        (self.content - self.view).max(0.)
    }

    /// How far the content scrolls for a pixel of the thumb's travel.
    pub fn rate(&self) -> f32 {
        let travel = self.view - self.length();
        if travel <= 0. {
            0.
        } else {
            self.most() / travel
        }
    }

    /// A press `along` pixels from the start of the track.
    pub fn press(&self, along: f32) -> BarPress {
        let (at, length) = (self.at(), self.length());
        let page = self.view * 0.875;
        if along < at {
            BarPress::Page((self.scrolled - page).clamp(0., self.most()))
        } else if along > at + length {
            BarPress::Page((self.scrolled + page).clamp(0., self.most()))
        } else {
            BarPress::Thumb
        }
    }

    /// The offset after the thumb, taken at `from` scrolled, moved by `by` pixels.
    pub fn dragged(&self, from: f32, by: f32) -> f32 {
        (from + by * self.rate()).clamp(0., self.most())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn bar(scrolled: f32) -> ScrollBar {
        ScrollBar { view: 400., content: 1000., scrolled, min: 14. }
    }

    #[test]
    fn the_thumb_is_as_long_as_the_view_is_of_the_content() {
        assert_eq!(bar(0.).length(), 160.);
        assert_eq!(bar(0.).at(), 0.);
        assert_eq!(bar(600.).at(), 240.);
        assert_eq!(ScrollBar { view: 400., content: 100_000., scrolled: 0., min: 14. }.length(), 14.);
    }

    #[test]
    fn dragging_the_thumb_across_its_travel_scrolls_all_the_way() {
        let b = bar(0.);
        assert_eq!(b.dragged(0., 240.), 600.);
        assert_eq!(b.dragged(0., 120.), 300.);
        assert_eq!(b.dragged(300., -1000.), 0.);
        assert_eq!(b.dragged(300., 1000.), 600.);
    }

    #[test]
    fn a_press_beside_the_thumb_pages() {
        let b = bar(300.);
        assert_eq!(b.at(), 120.);
        assert_eq!(b.press(50.), BarPress::Page(0.));
        assert_eq!(b.press(390.), BarPress::Page(600.));
        assert_eq!(b.press(200.), BarPress::Thumb);
        assert_eq!(bar(0.).press(390.), BarPress::Page(350.));
    }

    #[test]
    fn content_that_fits_shows_no_bar() {
        let b = ScrollBar { view: 400., content: 400., scrolled: 0., min: 14. };
        assert!(!b.shows());
        assert_eq!(b.rate(), 0.);
        assert_eq!(b.dragged(0., 50.), 0.);
    }
}
