//! Cards with round corners, their shadows, and the ring around what is selected.

use super::*;

/// The radii of the corners, as in [`crate::pastel`].
pub const SMALL: i32 = 7;
pub const MEDIUM: i32 = 10;
pub const LARGE: i32 = 14;

const CARD: [Color; 2] = [WHITE; 2];
const SHADOW: Color = Color::rgb(34, 38, 62);

fn corners(radius: i32) -> [&'static Mask; 3] {
    match radius {
        SMALL => [&baked::CARD_7, &baked::SHADOW_7, &baked::HALO_7],
        MEDIUM => [&baked::CARD_10, &baked::SHADOW_10, &baked::HALO_10],
        _ => [&baked::CARD_14, &baked::SHADOW_14, &baked::HALO_14],
    }
}

/// The same with this much more on every side.
pub fn grown(area: Rect, by: i32) -> Rect {
    Rect::new(
        area.x - by,
        area.y - by,
        area.width + 2 * by,
        area.height + 2 * by,
    )
}

impl Stage {
    /// Something in one piece with rounded corners, without a shadow.
    pub(super) fn flat(&mut self, area: Rect, radius: i32, colors: [Color; 2]) {
        let [card, ..] = corners(radius);
        self.canvas().patch(card, area, colors, OPAQUE);
    }

    /// The same with one.
    pub(super) fn raised(&mut self, area: Rect, radius: i32, colors: [Color; 2]) {
        let [_, shadow, _] = corners(radius);
        let around = grown(area, crate::pastel::SHADOW as i32);
        self.canvas().patch(shadow, around, [SHADOW; 2], OPAQUE);
        self.flat(area, radius, colors);
    }

    pub(super) fn card(&mut self, area: Rect, radius: i32) {
        self.raised(area, radius, CARD);
    }

    /// The ring around something.
    pub(super) fn halo(&mut self, area: Rect, radius: i32, colors: [Color; 2]) {
        let [.., halo] = corners(radius);
        let around = grown(area, crate::pastel::GLOW as i32);
        self.canvas().patch(halo, around, colors, OPAQUE);
    }

    /// A row of a list, a key or the text being typed.
    pub(super) fn slab(&mut self, area: Rect, is_pressed: bool) {
        let radius = if area.height < 28 { SMALL } else { MEDIUM };
        self.raised(area, radius, if is_pressed { look::PRESSED } else { CARD });
    }

    /// The games and the rows disappear little by little before what is below them.
    pub(super) fn fade(&mut self) {
        const ROWS: i32 = 8;
        for row in 0..ROWS {
            let y = HINTS_TOP - ROWS + row;
            let alpha = (row + 1) * i32::from(OPAQUE) / ROWS;
            let line = Rect::new(0, y, SCREEN.width, 1);
            self.canvas().fill(line, look::PAPER, alpha as u8);
        }
    }
}
