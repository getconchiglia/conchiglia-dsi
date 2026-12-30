//! The colors of the interface.

use super::canvas::Color;
use crate::pastel;

pub const WHITE: Color = Color::rgb(255, 255, 255);
/// Behind everything.
pub const PAPER: Color = {
    let [red, green, blue] = pastel::PAPER;
    Color::rgb(
        (red * 255.0) as u8,
        (green * 255.0) as u8,
        (blue * 255.0) as u8,
    )
};
pub const TEXT: Color = Color::rgb(44, 45, 50);
pub const MUTED: Color = Color::rgb(108, 110, 120);
/// What can be changed, or stands out.
pub const ACCENT: Color = Color::rgb(24, 112, 232);
pub const GOOD: Color = Color::rgb(22, 142, 70);
pub const WARN: Color = Color::rgb(222, 56, 44);
/// What is done of something, from the left to the right.
pub const BAR: [Color; 2] = [Color::rgb(84, 190, 255), ACCENT];
/// Around what is selected.
pub const RING: [Color; 2] = [Color::rgb(56, 176, 255), Color::rgb(20, 112, 240)];
/// The same where a button would act on it, but something else is selected.
pub const RESTING_RING: [Color; 2] = [Color::rgb(176, 184, 198), Color::rgb(140, 148, 166)];
/// What cannot be used now, and the pages that are not shown.
pub const FAINT: Color = Color::rgb(176, 177, 184);
/// Over what is behind a window, and how much of it is left.
pub const SHADE: (Color, u8) = (Color::rgb(52, 54, 62), 15);
/// Something that is being pressed.
pub const PRESSED: [Color; 2] = [Color::rgb(214, 230, 252); 2];
/// A switch that is on.
pub const SWITCHED: Color = Color::rgb(48, 196, 104);
