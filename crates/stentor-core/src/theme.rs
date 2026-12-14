use serde::{Deserialize, Serialize};

use crate::Color;

/// Follows the light or dark mode of Windows.
const WINDOWS: &str = "windows";
const LONGEST_NAME: usize = 36;

/// What the user picks. Everything else on screen is derived from it.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct ThemeColors {
    /// The window around the channels.
    pub background: Color,
    /// Behind the channels and in the settings.
    pub panel: Color,
    pub text: Color,
    /// Volume up to 100 %.
    pub accent: Color,
    /// Volume above 100 %.
    pub boost: Color,
}

#[derive(Debug, Clone, Copy, PartialEq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ThemeColor {
    Background,
    Panel,
    Text,
    Accent,
    Boost,
}

impl ThemeColors {
    const LIGHT: Self = Self::hex([0xf3f3f3, 0xfbfbfb, 0x1b1b1b, 0x005fb8, 0xb25000]);
    const DARK: Self = Self::hex([0x202020, 0x272727, 0xffffff, 0x60cdff, 0xffb04a]);

    const fn hex([background, panel, text, accent, boost]: [u32; 5]) -> Self {
        Self {
            background: Color::hex(background),
            panel: Color::hex(panel),
            text: Color::hex(text),
            accent: Color::hex(accent),
            boost: Color::hex(boost),
        }
    }

    fn set(&mut self, which: ThemeColor, color: Color) {
        *match which {
            ThemeColor::Background => &mut self.background,
            ThemeColor::Panel => &mut self.panel,
            ThemeColor::Text => &mut self.text,
            ThemeColor::Accent => &mut self.accent,
            ThemeColor::Boost => &mut self.boost,
        } = color;
    }

    /// All colors of the window. Text is readable whatever was picked.
    pub fn palette(&self) -> Palette {
        let Self { background, panel, text, accent, boost } = *self;
        let dark = panel.is_dark();
        // Recessed things go darker. Nothing is darker than a black panel, so
        // there they go towards the text.
        let recess = |by_text: f32, by_black: f32| {
            let deep = panel.mix(Color::BLACK, by_black);
            if dark && deep.contrast(panel) >= 1.1 {
                deep
            } else {
                panel.mix(text.readable(panel, 4.5), by_text)
            }
        };
        let panel_text = text.readable(panel, 4.5);
        let soft = if dark { 0.59 } else { 0.7 };
        let slot = recess(0.22, 0.49);
        let cap = if dark { panel.mix(panel_text, 0.088) } else { panel.mix(Color::WHITE, 1.0) };
        Palette {
            dark,
            ground: background,
            ground_text: text.readable(background, 4.5),
            ground_soft: background.mix(text.readable(background, 4.5), soft).readable(background, 4.5),
            ground_hot: boost.readable(background, 4.5),
            panel,
            text: panel_text,
            soft: panel.mix(panel_text, soft).readable(panel, 4.5),
            hot_text: boost.readable(panel, 4.5),
            line: recess(0.14, 0.36),
            slot,
            accent: accent.readable(slot, 3.0),
            hot: boost.readable(slot, 3.0),
            cap,
            cap_text: text.readable(cap, 4.5),
            cap_edge: panel.mix(panel_text, if dark { 0.245 } else { 0.37 }),
            cap_accent: accent.readable(cap, 3.0),
            cap_hot: boost.readable(cap, 3.0),
        }
    }
}

/// Every color of the window, ready to paint.
#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
pub struct Palette {
    /// For what Windows draws itself: title bar, lists, scroll bars.
    pub dark: bool,
    pub ground: Color,
    pub ground_text: Color,
    pub ground_soft: Color,
    pub ground_hot: Color,
    pub panel: Color,
    pub text: Color,
    pub soft: Color,
    pub hot_text: Color,
    pub line: Color,
    /// The groove of a fader.
    pub slot: Color,
    pub accent: Color,
    pub hot: Color,
    /// Fader caps and buttons.
    pub cap: Color,
    pub cap_text: Color,
    pub cap_edge: Color,
    pub cap_accent: Color,
    pub cap_hot: Color,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Theme {
    pub id: String,
    pub name: String,
    pub colors: ThemeColors,
}

/// The built-in themes besides the Windows one. The dark ones and Paper come
/// from morytools (same author).
const BUILT_IN: [(&str, &str, ThemeColors); 7] = [
    ("light", "Light", ThemeColors::LIGHT),
    ("dark", "Dark", ThemeColors::DARK),
    ("dark-blue", "Dark blue", ThemeColors::hex([0x0c0e13, 0x1b1e28, 0xe9ecf4, 0x7aa2ff, 0xffb04a])),
    ("ocean", "Ocean", ThemeColors::hex([0x0c171a, 0x13262c, 0xe2f2f7, 0x3ad6d6, 0xffb04a])),
    ("ember", "Ember", ThemeColors::hex([0x110d0b, 0x201915, 0xf5ece2, 0xffb36b, 0xff6a5e])),
    ("wine", "Wine", ThemeColors::hex([0x160d10, 0x26171b, 0xf7e8ec, 0xff86a8, 0xffc24a])),
    ("paper", "Paper", ThemeColors::hex([0xf7f5f0, 0xfefcf7, 0x2a2119, 0x2f6b5e, 0xb0400e])),
];

/// The chosen theme and the user's own ones. A built-in theme never changes:
/// changing its color makes an own copy.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Themes {
    chosen: String,
    own: Vec<Theme>,
}

impl Default for Themes {
    fn default() -> Self {
        Self { chosen: WINDOWS.into(), own: Vec::new() }
    }
}

impl Themes {
    /// All themes in display order. `dark` is the mode of Windows.
    pub fn all(&self, dark: bool) -> Vec<Theme> {
        let windows = if dark { ThemeColors::DARK } else { ThemeColors::LIGHT };
        std::iter::once((WINDOWS, "Windows", windows))
            .chain(BUILT_IN)
            .map(|(id, name, colors)| Theme { id: id.into(), name: name.into(), colors })
            .chain(self.own.iter().cloned())
            .collect()
    }

    /// The theme in use. One that no longer exists gives way to Windows.
    pub fn current(&self, dark: bool) -> Theme {
        let mut all = self.all(dark);
        let index = all.iter().position(|t| t.id == self.chosen).unwrap_or(0);
        all.swap_remove(index)
    }

    pub fn follows_windows(&self) -> bool {
        self.current(false).id == WINDOWS
    }

    /// Whether the theme in use can be renamed and deleted.
    pub fn is_own(&self) -> bool {
        self.own.iter().any(|t| t.id == self.chosen)
    }

    pub fn choose(&mut self, id: &str) {
        self.chosen = id.to_owned();
    }

    pub fn set_color(&mut self, which: ThemeColor, color: Color, dark: bool) {
        if !self.is_own() {
            let source = self.current(dark);
            let number = (1..).find(|n| self.own.iter().all(|t| t.id != own_id(*n))).unwrap_or(1);
            let name = format!("My {}", source.name);
            self.chosen = own_id(number);
            self.own.push(Theme { id: own_id(number), name: self.free_name(&name), colors: source.colors });
        }
        if let Some(theme) = self.own.iter_mut().find(|t| t.id == self.chosen) {
            theme.colors.set(which, color);
        }
    }

    /// Renames the theme in use. An empty name changes nothing.
    pub fn rename(&mut self, name: &str) {
        let name: String = name.trim().chars().take(LONGEST_NAME).collect();
        if let Some(theme) = self.own.iter_mut().find(|t| t.id == self.chosen && !name.is_empty()) {
            theme.name = name;
        }
    }

    /// Deletes the theme in use, if it is an own one.
    pub fn delete(&mut self) {
        if self.is_own() {
            self.own.retain(|t| t.id != self.chosen);
            self.chosen = WINDOWS.into();
        }
    }

    fn free_name(&self, name: &str) -> String {
        let taken = |name: &str| self.own.iter().any(|t| t.name == name);
        std::iter::once(name.to_owned())
            .chain((2..).map(|n| format!("{name} {n}")))
            .find(|n| !taken(n))
            .unwrap_or_default()
    }
}

fn own_id(number: u32) -> String {
    format!("own-{number}")
}

#[cfg(test)]
mod tests {
    use super::*;

    const RED: Color = Color::hex(0xff0000);

    fn near(a: Color, b: u32) -> bool {
        let b = Color::hex(b);
        let channels = |c: Color| u32::from_str_radix(&c.to_string()[1..], 16).unwrap().to_be_bytes();
        channels(a).iter().zip(channels(b)).all(|(a, b)| a.abs_diff(b) <= 2)
    }

    #[test]
    fn windows_themes_look_as_designed() {
        let light = ThemeColors::LIGHT.palette();
        assert!(!light.dark);
        assert_eq!((light.accent, light.hot), (Color::hex(0x005fb8), Color::hex(0xb25000)));
        assert!(near(light.soft, 0x5f5f5f), "{}", light.soft);
        assert!(near(light.line, 0xdcdcdc), "{}", light.line);
        assert!(near(light.slot, 0xc9c9c9), "{}", light.slot);
        assert!(near(light.cap_edge, 0xa8a8a8), "{}", light.cap_edge);

        let dark = ThemeColors::DARK.palette();
        assert!(dark.dark);
        assert!(near(dark.soft, 0xa6a6a6), "{}", dark.soft);
        assert!(near(dark.line, 0x191919), "{}", dark.line);
        assert!(near(dark.slot, 0x141414), "{}", dark.slot);
        assert!(near(dark.cap, 0x3a3a3a), "{}", dark.cap);
        assert!(near(dark.cap_edge, 0x5c5c5c), "{}", dark.cap_edge);
    }

    #[test]
    fn text_is_readable_whatever_is_picked() {
        let picks = [0x000000, 0x202020, 0x777777, 0xffffff, 0xff0000, 0x00ff00, 0x0000ff, 0xffff00];
        for background in picks {
            for panel in picks {
                for other in picks {
                    let p = ThemeColors::hex([background, panel, other, other, other]).palette();
                    for text in [p.ground_text, p.ground_soft, p.ground_hot] {
                        assert!(text.contrast(p.ground) >= 4.5, "{p:?}");
                    }
                    for text in [p.text, p.soft, p.hot_text] {
                        assert!(text.contrast(p.panel) >= 4.5, "{p:?}");
                    }
                    assert!(p.cap_text.contrast(p.cap) >= 4.5, "{p:?}");
                    assert!(p.accent.contrast(p.slot) >= 3.0 && p.hot.contrast(p.slot) >= 3.0, "{p:?}");
                    assert!(p.slot.contrast(p.panel) >= 1.1, "{p:?}");
                }
            }
        }
    }

    #[test]
    fn changing_a_built_in_theme_makes_one_own_copy() {
        let mut themes = Themes::default();
        themes.choose("ocean");
        themes.set_color(ThemeColor::Accent, RED, true);
        themes.set_color(ThemeColor::Boost, RED, true);
        assert!(themes.is_own());
        let current = themes.current(true);
        assert_eq!((current.name.as_str(), current.colors.accent), ("My Ocean", RED));
        assert_eq!(current.colors.panel, Color::hex(0x13262c));
        assert_eq!(themes.own.len(), 1);

        themes.choose("ocean");
        assert_ne!(themes.current(true).colors.accent, RED);
        themes.set_color(ThemeColor::Text, RED, true);
        assert_eq!(themes.current(true).name, "My Ocean 2");
    }

    #[test]
    fn copy_of_the_windows_theme_starts_from_what_is_on_screen() {
        let mut themes = Themes::default();
        themes.set_color(ThemeColor::Accent, RED, true);
        assert_eq!(themes.current(false).colors.panel, ThemeColors::DARK.panel);
        assert!(!themes.follows_windows());
    }

    #[test]
    fn only_own_themes_are_renamed_and_deleted() {
        let mut themes = Themes::default();
        themes.rename("Mine");
        themes.delete();
        assert_eq!(themes, Themes::default());

        themes.set_color(ThemeColor::Accent, RED, true);
        themes.rename("  Stage  ");
        themes.rename("   ");
        assert_eq!(themes.current(true).name, "Stage");
        themes.delete();
        assert_eq!(themes, Themes::default());
    }

    #[test]
    fn missing_theme_gives_way_to_windows() {
        let mut themes = Themes::default();
        themes.choose("gone");
        assert_eq!(themes.current(true).colors, ThemeColors::DARK);
        assert!(themes.follows_windows());
    }
}
