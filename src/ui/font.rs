//! The letters, drawn by `build.rs`.

use super::art::baked::{
    BODY_GLYPHS, BODY_LEVELS, KEYS_GLYPHS, KEYS_LEVELS, SMALL_GLYPHS, SMALL_LEVELS, TITLE_GLYPHS,
    TITLE_LEVELS,
};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Font {
    Small,
    Body,
    Title,
    /// Only the symbols of the buttons, from U+E0A0 on.
    Keys,
}

/// How many pictures there are of each letter, each a little more to the right.
const PARTS: usize = 3;
/// A letter, its width in parts of [`UNIT`], and its pictures: where they begin in the
/// levels, where they go, and their size.
pub type Entry = (char, u16, [(u32, i8, i8, u8, u8); PARTS]);
/// Of a pixel.
const UNIT: i32 = 64;

/// The picture of a letter.
pub struct Glyph {
    /// From where the letter begins, and down from the line it stands on.
    pub x: i8,
    pub y: i8,
    pub width: u8,
    pub height: u8,
    pub levels: &'static [u8],
}

impl Font {
    /// Distance between two lines.
    pub fn line(self) -> i32 {
        match self {
            Self::Small => 13,
            Self::Body | Self::Keys => 16,
            Self::Title => 21,
        }
    }

    /// From the top of a line to where its letters stand.
    pub fn baseline(self) -> i32 {
        match self {
            Self::Small => 10,
            Self::Body => 13,
            Self::Title => 17,
            Self::Keys => 13,
        }
    }

    /// From the top of a line to the middle of its capital letters, or of the symbols.
    pub fn middle(self) -> i32 {
        match self {
            Self::Small => 7,
            Self::Body => 9,
            Self::Title => 11,
            Self::Keys => 8,
        }
    }

    fn data(self) -> (&'static [Entry], &'static [u8]) {
        match self {
            Self::Small => (&SMALL_GLYPHS, SMALL_LEVELS),
            Self::Body => (&BODY_GLYPHS, BODY_LEVELS),
            Self::Title => (&TITLE_GLYPHS, TITLE_LEVELS),
            Self::Keys => (&KEYS_GLYPHS, KEYS_LEVELS),
        }
    }

    /// What there is for a character: the font has no Japanese, for example.
    fn entry(self, c: char) -> &'static Entry {
        let (entries, _) = self.data();
        // Most characters are where they are in every font.
        let at = (c as usize).wrapping_sub(usize::from(b' '));
        if let Some(entry) = entries.get(at).filter(|entry| entry.0 == c) {
            return entry;
        }
        let find = |c: char| entries.binary_search_by_key(&c, |entry| entry.0);
        &entries[find(c).or_else(|_| find('?')).unwrap_or(0)]
    }

    /// How many pixels a text takes, without going to a new line.
    pub fn width(self, text: &str) -> i32 {
        let units = text.chars().map(|c| i32::from(self.entry(c).1));
        (units.sum::<i32>() + UNIT / 2) / UNIT
    }

    /// The pictures of a text, and where each goes from its beginning.
    pub fn glyphs(self, text: &str) -> impl Iterator<Item = (Glyph, i32)> {
        let (_, levels) = self.data();
        let mut at = 0;
        text.chars().map(move |c| {
            let (_, advance, parts) = self.entry(c);
            let (x, part) = (at / UNIT, at % UNIT * PARTS as i32 / UNIT);
            at += i32::from(*advance);
            let (from, left, top, width, height) = parts[part as usize];
            let len = usize::from(width) * usize::from(height);
            let glyph = Glyph {
                x: left,
                y: top,
                width,
                height,
                levels: &levels[from as usize..][..len],
            };
            (glyph, x)
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::text::{LANGUAGES, is_in_font, of, wrap};

    const TEXTS: [Font; 3] = [Font::Small, Font::Body, Font::Title];

    #[test]
    fn has_every_letter_that_is_shown() {
        for font in TEXTS {
            let (entries, _) = font.data();
            assert!(entries.is_sorted_by_key(|entry| entry.0));
            for c in (' '..='ÿ').chain("œŒ–—‘’“”„…™€".chars()) {
                if is_in_font(c.encode_utf8(&mut [0; 4])) {
                    assert_eq!(font.entry(c).0, c, "{c} in {font:?}");
                }
            }
            assert_eq!(font.entry('語').0, '?');
        }
        for c in "\u{E0A0}\u{E0A1}\u{E0A2}\u{E0A3}\u{E0B9}\u{E0BA}\u{E0BB}\u{E0BC}\u{E0C0}\u{E0C1}"
            .chars()
        {
            assert_eq!(Font::Keys.entry(c).0, c);
        }
    }

    #[test]
    fn letters_stay_in_their_line() {
        for font in [Font::Small, Font::Body, Font::Title, Font::Keys] {
            let mut entries = font.data().0.iter();
            let is_usual = |c: char| c.is_ascii() || c > '\u{E000}' || "èàòùéäöüßçñ¿¡".contains(c);
            for (c, _, parts) in entries.by_ref().filter(|e| is_usual(e.0)) {
                for (_, _, y, _, height) in parts {
                    let top = font.baseline() + i32::from(*y);
                    let bottom = top + i32::from(*height);
                    assert!(
                        top >= 0 && bottom <= font.line(),
                        "{c} in {font:?}: {top} {bottom}"
                    );
                }
            }
        }
    }

    #[test]
    fn capital_letters_have_their_height() {
        for (font, capital, small) in [
            (Font::Small, 7, 5),
            (Font::Body, 9, 7),
            (Font::Title, 12, 9),
        ] {
            for (c, height) in [('H', capital), ('O', capital), ('x', small), ('o', small)] {
                let (_, _, parts) = font.entry(c);
                for (_, _, y, _, tall) in parts {
                    assert_eq!(
                        (i32::from(*y), *tall),
                        (-height, height as u8),
                        "{c} {font:?}"
                    );
                }
            }
        }
    }

    #[test]
    fn measures_and_shortens() {
        for font in TEXTS {
            assert_eq!(font.width(""), 0);
            let (one, two) = (font.width("n"), font.width("nn"));
            assert!((2 * one - two).abs() <= 1);
            let last = font.glyphs("nn").last().unwrap();
            assert!(last.1 + i32::from(last.0.x) + i32::from(last.0.width) <= two + 1);
        }
        let width = |text: &str| Font::Small.width(text) as f32;
        let lines = wrap("a sentence that does not fit", 60.0, 1, width);
        assert!(lines[0].ends_with('…') && width(&lines[0]) <= 60.0);
        for language in LANGUAGES {
            let lines = wrap(of(language).cloud_https, 200.0, 9, width);
            assert!(lines.iter().all(|line| width(line) <= 200.0));
        }
    }
}
