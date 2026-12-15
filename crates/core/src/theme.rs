//! The ten themes. A theme colours the bar and its panel, and sets Windows' dark/light mode and
//! accent colour.

/// An sRGB colour.
pub type Rgb = [u8; 3];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Theme {
    pub id: &'static str,
    pub name: &'static str,
    /// Bar and panel background.
    pub bg: Rgb,
    /// Buttons, sliders, cards.
    pub surface: Rgb,
    /// Main text.
    pub fg: Rgb,
    /// Secondary text.
    pub muted: Rgb,
    /// Highlights; also Windows' accent colour.
    pub accent: Rgb,
    /// Windows dark mode on (true) or light mode (false).
    pub dark: bool,
}

pub const THEMES: [Theme; 10] = [
    Theme { id: "samurai", name: "Ronin", bg: [0x0a, 0x0a, 0x0c], surface: [0x17, 0x16, 0x1a], fg: [0xed, 0xe8, 0xdf], muted: [0x8f, 0x89, 0x7e], accent: [0xd1, 0x26, 0x3b], dark: true },
    Theme { id: "sakura", name: "Sakura Night", bg: [0x0f, 0x0c, 0x10], surface: [0x1d, 0x17, 0x1e], fg: [0xf5, 0xea, 0xf0], muted: [0xa3, 0x92, 0x9c], accent: [0xf2, 0x9b, 0xbd], dark: true },
    Theme { id: "neon-tokyo", name: "Neon Tokyo", bg: [0x07, 0x08, 0x0f], surface: [0x12, 0x14, 0x2a], fg: [0xe6, 0xe9, 0xff], muted: [0x8a, 0x91, 0xc2], accent: [0x27, 0xe1, 0xf2], dark: true },
    Theme { id: "midnight", name: "Midnight Gold", bg: [0x0a, 0x0d, 0x14], surface: [0x16, 0x1b, 0x27], fg: [0xe9, 0xe6, 0xde], muted: [0x8d, 0x91, 0x9e], accent: [0xcf, 0xa7, 0x5e], dark: true },
    Theme { id: "matcha", name: "Matcha Paper", bg: [0xf2, 0xef, 0xe6], surface: [0xe3, 0xdf, 0xd0], fg: [0x1c, 0x21, 0x17], muted: [0x5a, 0x61, 0x50], accent: [0x4b, 0x7a, 0x35], dark: false },
    // Added later; new themes always go at the end so saved choices keep their meaning.
    Theme { id: "ember", name: "Ember", bg: [0x0f, 0x0a, 0x08], surface: [0x1d, 0x15, 0x12], fg: [0xf3, 0xe9, 0xe1], muted: [0x9c, 0x8b, 0x80], accent: [0xff, 0x8a, 0x3d], dark: true },
    Theme { id: "oni", name: "Oni Violet", bg: [0x0c, 0x0a, 0x14], surface: [0x19, 0x15, 0x27], fg: [0xec, 0xe8, 0xf7], muted: [0x95, 0x8f, 0xb0], accent: [0xa7, 0x8b, 0xfa], dark: true },
    Theme { id: "jade", name: "Jade Temple", bg: [0x07, 0x11, 0x0e], surface: [0x12, 0x20, 0x1b], fg: [0xe3, 0xf1, 0xea], muted: [0x84, 0xa3, 0x96], accent: [0x3e, 0xcf, 0x8e], dark: true },
    Theme { id: "washi", name: "Washi", bg: [0xf6, 0xf1, 0xe7], surface: [0xe8, 0xe1, 0xd2], fg: [0x1f, 0x1a, 0x17], muted: [0x65, 0x5c, 0x52], accent: [0xb8, 0x32, 0x3a], dark: false },
    // Neutral graphite greys with a clear blue, in the manner of a modern native app; the default.
    Theme { id: "graphite", name: "Graphite", bg: [0x11, 0x11, 0x13], surface: [0x1c, 0x1c, 0x1f], fg: [0xed, 0xed, 0xef], muted: [0x8e, 0x8e, 0x93], accent: [0x3b, 0x82, 0xf6], dark: true },
];

/// Shared sizes for the whole interface, so every popup and control follows one rhythm
/// (spacing on a 4 px grid, radii nested: an inner corner is the outer one minus the padding).
pub mod tokens {
    /// Controls: buttons, inputs, rows, bar chips.
    pub const RADIUS_CONTROL: f32 = 8.0;
    /// Cards inside popups (notifications, media, tiles).
    pub const RADIUS_CARD: f32 = 12.0;
    /// Popup and panel windows (Windows 11 rounds windows at 8 px).
    pub const RADIUS_WINDOW: f32 = 8.0;
    /// Padding inside popups and the panel.
    pub const POPUP_PADDING: f32 = 16.0;
    /// How strong a hairline is: the text colour at this opacity.
    pub const HAIRLINE: f32 = 0.08;
    /// Motion: hover and toggles, and things that appear (seconds).
    pub const QUICK: f32 = 0.15;
    pub const ENTER: f32 = 0.2;
    /// How far a popup rises as it appears (points).
    pub const RISE: f32 = 8.0;
}

/// A colour `f` of the way from `a` to `b` (0 = a, 1 = b).
pub fn mix(a: Rgb, b: Rgb, f: f32) -> Rgb {
    let f = f.clamp(0.0, 1.0);
    let m = |x: u8, y: u8| (x as f32 + (y as f32 - x as f32) * f).round() as u8;
    [m(a[0], b[0]), m(a[1], b[1]), m(a[2], b[2])]
}

impl Theme {
    /// One step above the surface (hover, an active row): the surface nudged towards the text.
    pub fn raised(&self) -> Rgb { mix(self.surface, self.fg, 0.07) }
    /// A step below the surface, between it and the background (a pressed control).
    pub fn sunken(&self) -> Rgb { mix(self.surface, self.bg, 0.5) }
}

/// The easing used for every movement: fast start, soft landing (an ease-out cubic).
pub fn ease_out(t: f32) -> f32 { let t = t.clamp(0.0, 1.0); 1.0 - (1.0 - t).powi(3) }

/// The theme with this id, or the first one.
pub fn by_id(id: &str) -> &'static Theme {
    THEMES.iter().find(|t| t.id == id).unwrap_or(&THEMES[0])
}

/// The next theme after `id`, wrapping around.
pub fn next(id: &str) -> &'static Theme {
    let i = THEMES.iter().position(|t| t.id == id).unwrap_or(THEMES.len() - 1);
    &THEMES[(i + 1) % THEMES.len()]
}

#[cfg(test)]
mod tests {
    use super::*;

    /// WCAG relative luminance.
    fn lum(c: Rgb) -> f64 {
        let ch = |v: u8| { let s = v as f64 / 255.0; if s <= 0.039_28 { s / 12.92 } else { ((s + 0.055) / 1.055).powf(2.4) } };
        0.2126 * ch(c[0]) + 0.7152 * ch(c[1]) + 0.0722 * ch(c[2])
    }
    fn contrast(a: Rgb, b: Rgb) -> f64 { let (x, y) = (lum(a), lum(b)); (x.max(y) + 0.05) / (x.min(y) + 0.05) }

    #[test]
    fn ten_distinct_readable_themes() {
        assert_eq!(THEMES.len(), 10);
        for (i, t) in THEMES.iter().enumerate() {
            assert!(THEMES.iter().skip(i + 1).all(|o| o.id != t.id), "duplicate id {}", t.id);
            assert!(contrast(t.fg, t.bg) >= 7.0, "{}: text on bar must be easy to read", t.id);
            assert!(contrast(t.fg, t.surface) >= 4.5, "{}: text on buttons", t.id);
            assert!(contrast(t.muted, t.bg) >= 3.0, "{}: secondary text", t.id);
            assert_eq!(t.dark, lum(t.bg) < 0.2, "{}: dark flag matches the background", t.id);
        }
    }

    #[test]
    fn surface_steps_stay_readable_and_ordered() {
        for t in THEMES.iter() {
            // Text stays readable on the raised step, and the steps go bg → sunken → surface → raised.
            assert!(contrast(t.fg, t.raised()) >= 4.5, "{}: text on a raised surface", t.id);
            let (b, s, r) = (lum(t.bg), lum(t.surface), lum(t.raised()));
            let k = lum(t.sunken());
            if t.dark { assert!(b <= k && k <= s && s < r, "{}: dark steps rise", t.id) }
            else { assert!(b >= k && k >= s && s > r, "{}: light steps deepen", t.id) }
        }
    }

    #[test]
    fn mixing_and_easing() {
        assert_eq!(mix([0, 0, 0], [255, 255, 255], 0.0), [0, 0, 0]);
        assert_eq!(mix([0, 0, 0], [255, 255, 255], 1.0), [255, 255, 255]);
        assert_eq!(mix([0, 100, 200], [100, 100, 0], 0.5), [50, 100, 100]);
        assert_eq!(mix([10, 10, 10], [20, 20, 20], 7.0), [20, 20, 20]);
        assert_eq!(ease_out(0.0), 0.0);
        assert_eq!(ease_out(1.0), 1.0);
        assert!(ease_out(0.5) > 0.5, "eases out: more than half way at half time");
        assert_eq!(ease_out(-1.0), 0.0);
        assert_eq!(ease_out(2.0), 1.0);
    }

    #[test]
    fn lookup_and_cycle() {
        assert_eq!(by_id("matcha").name, "Matcha Paper");
        assert_eq!(by_id("nope").id, "samurai");
        assert_eq!(next("samurai").id, "sakura");
        assert_eq!(next("matcha").id, "ember");
        assert_eq!(next("washi").id, "graphite");
        assert_eq!(next("graphite").id, "samurai");
        // Saved theme ids must keep pointing at the same theme (and its built-in wallpaper).
        let ids: Vec<&str> = THEMES.iter().map(|t| t.id).collect();
        assert_eq!(ids[..5], ["samurai", "sakura", "neon-tokyo", "midnight", "matcha"]);
        assert_eq!(next("unknown").id, "samurai");
    }
}
