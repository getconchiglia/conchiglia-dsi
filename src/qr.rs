//! Reads QR codes in the pictures of the camera.
//!
//! Large pictures have the brightness of a pixel in the first of its two bytes. The second one
//! belongs to every two pixels: how much blue there is, and then how much red.

use std::array;

use quircs::Quirc;

use crate::camera::{Photo, Size};

/// The brightness of each pixel.
pub fn light(photo: &Photo) -> Vec<u8> {
    let pixels = photo.pixels.iter();
    match photo.size {
        Size::Large => pixels.map(|pixel| *pixel as u8).collect(),
        Size::Small => pixels
            .map(|pixel| {
                let part = |shift: u16| pixel >> shift & 31;
                ((part(0) * 5 + part(5) * 9 + part(10) * 2) / 2) as u8
            })
            .collect(),
    }
}

/// How to sharpen a large photo: how far around each pixel to look, and how much of the
/// difference to add, in halves. Which one is right depends on how much it is blurred, so the
/// photos that follow each other are tried in different ways.
const WAYS: [(usize, i32); 4] = [(5, 8), (3, 4), (7, 8), (0, 0)];

/// The lens of the console does not focus on what is near. This adds what a blur has taken away:
/// how different each pixel is from those around it.
fn sharpen(light: &[u8], width: usize, reach: usize, amount: i32) -> Vec<u8> {
    let last = light.len() / width - 1;
    let row = |y: usize| &light[y.min(last) * width..][..width];
    // The sum of each column, over the rows that are near. The first row stands for those
    // before it, and the last one for those after it. The columns at both ends do the same.
    let mut columns = vec![0_u16; reach + width + reach + 1];
    let middle = reach..reach + width;
    for y in 0..=reach {
        let times = if y == 0 { reach as u16 + 1 } else { 1 };
        for (sum, value) in columns[middle.clone()].iter_mut().zip(row(y)) {
            *sum += times * u16::from(*value);
        }
    }
    let side = 2 * reach + 1;
    // This processor cannot divide.
    let part = (1 << 16) / (side * side) as i32;
    let mut sharp = Vec::with_capacity(light.len());
    for y in 0..=last {
        let (first, end) = (columns[reach], columns[reach + width - 1]);
        columns[..reach].fill(first);
        columns[reach + width..].fill(end);
        let mut sum: i32 = columns[..side].iter().map(|sum| i32::from(*sum)).sum();
        let around = columns.iter().zip(&columns[side..]);
        sharp.extend(row(y).iter().zip(around).map(|(value, (old, new))| {
            let value = i32::from(*value);
            let more = ((value - ((sum * part) >> 16)) * amount) >> 1;
            sum += i32::from(*new) - i32::from(*old);
            (value + more).clamp(0, 255) as u8
        }));
        let around = row(y.saturating_sub(reach)).iter().zip(row(y + reach + 1));
        for (sum, (old, new)) in columns[middle.clone()].iter_mut().zip(around) {
            *sum = *sum + u16::from(*new) - u16::from(*old);
        }
    }
    sharp
}

/// Makes each pixel black or white, compared with those around it: one limit for all would only
/// tell a bright screen from a dark room.
fn separate(light: &mut [u8], width: usize) {
    const SIDE: usize = 8;
    /// Less than this is only noise.
    const LEAST: u8 = 24;
    let (columns, rows) = (width / SIDE, light.len() / width / SIDE);
    let mut limits: Vec<u32> = Vec::with_capacity(columns * rows);
    for row in 0..rows {
        for column in 0..columns {
            let (mut low, mut high, mut sum) = (255, 0, 0);
            for y in 0..SIDE {
                for value in &light[(row * SIDE + y) * width + column * SIDE..][..SIDE] {
                    (low, high) = (low.min(*value), high.max(*value));
                    sum += u32::from(*value);
                }
            }
            limits.push(if high - low > LEAST {
                sum / 64
            } else {
                // All of it is the same: white, unless what is above and before says otherwise.
                let low = u32::from(low);
                let at = limits.len();
                let near = (row > 0 && column > 0).then(|| {
                    (limits[at - columns] + 2 * limits[at - 1] + limits[at - columns - 1]) / 4
                });
                near.filter(|near| low < *near).unwrap_or(low / 2)
            });
        }
    }
    for row in 0..rows {
        for column in 0..columns {
            let (y, x) = (row.clamp(2, rows - 3) - 2, column.clamp(2, columns - 3) - 2);
            let near = (y..y + 5).flat_map(|y| &limits[y * columns + x..][..5]);
            let limit = near.sum::<u32>() / 25;
            for y in 0..SIDE {
                for value in &mut light[(row * SIDE + y) * width + column * SIDE..][..SIDE] {
                    *value = if u32::from(*value) <= limit { 0 } else { 255 };
                }
            }
        }
    }
}

/// The text of the first code that can be read, also from behind: nothing but trying tells
/// whether the camera shows things as in a mirror. `attempt` counts the photos.
pub fn read(size: Size, mut light: Vec<u8>, attempt: usize) -> Option<String> {
    let (width, height) = size.pixels();
    if light.len() != width * height {
        return None;
    }
    let (reach, amount) = WAYS[attempt % WAYS.len()];
    if amount > 0 {
        let reach = if size == Size::Large {
            reach
        } else {
            reach / 2
        };
        light = sharpen(&light, width, reach, amount);
    }
    separate(&mut light, width);
    let mut reader = Quirc::default();
    let mut text = |light: &[u8]| -> Result<String, bool> {
        let mut is_there = false;
        for code in reader.identify(width, height, light) {
            is_there = true;
            let data = code.ok().and_then(|code| code.decode().ok());
            if let Some(text) = data.and_then(|data| String::from_utf8(data.payload).ok()) {
                return Ok(text);
            }
        }
        Err(is_there)
    };
    match text(&light) {
        Ok(text) => Some(text),
        Err(false) => None,
        Err(true) => {
            for row in light.chunks_exact_mut(width) {
                row.reverse();
            }
            text(&light).ok()
        }
    }
}

/// The picture as a screen wants it.
pub fn preview(photo: &Photo) -> Vec<u16> {
    let (width, height) = photo.size.pixels();
    if photo.size == Size::Small {
        return photo.pixels.iter().map(|pixel| pixel | 0x8000).collect();
    }
    let (columns, rows) = Size::Small.pixels();
    let colors = Colors::new();
    // In parts of 256: a division for each pixel would take most of the time.
    let step = (width << 8) / columns;
    let mut pixels = Vec::with_capacity(columns * rows);
    for y in 0..rows {
        let row = &photo.pixels[y * height / rows * width..][..width];
        pixels.extend((0..columns).map(|x| {
            let at = (x * step) >> 8;
            let [blue, red] = [at & !1, at | 1].map(|at| usize::from(row[at] >> 8));
            colors.of(usize::from(row[at] & 0xFF), blue, red)
        }));
    }
    pixels
}

/// What each value of a large picture adds to the colors of a pixel. This is faster than to
/// multiply, and the search for a code needs the time.
struct Colors {
    red: [i16; 256],
    green: [[i16; 256]; 2],
    blue: [i16; 256],
    /// From a sum, which can be too small or too large, to the 5 bits of a color.
    parts: [u8; Self::LOWEST + 256 + Self::LOWEST],
}

impl Colors {
    /// No sum is further than this from what there is room for.
    const LOWEST: usize = 256;

    fn new() -> Self {
        let table =
            |times: i32| array::from_fn(|value| ((times * (value as i32 - 128)) >> 8) as i16);
        Self {
            red: table(359),
            green: [table(-88), table(-183)],
            blue: table(454),
            parts: array::from_fn(|sum| (sum.saturating_sub(Self::LOWEST).min(255) >> 3) as u8),
        }
    }

    fn of(&self, light: usize, blue: usize, red: usize) -> u16 {
        let part = |more: i16| {
            let sum = (light + Self::LOWEST).wrapping_add_signed(isize::from(more));
            u16::from(self.parts[sum])
        };
        let green = self.green[0][blue] + self.green[1][red];
        0x8000 | part(self.blue[blue]) << 10 | part(green) << 5 | part(self.red[red])
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::demo::{CONNECTION, noise, photo};
    use conchiglia_core::cloud::Account;

    fn read_photo(size: Size, pixels: &[u16]) -> Option<String> {
        // As many photos as it takes to try everything once.
        (0..WAYS.len()).find_map(|at| read(size, light(&Photo { size, pixels }), at))
    }

    #[test]
    fn reads_what_the_camera_sees() {
        for (size, module, turn, tilt, blur) in [
            (Size::Large, 4.0, 0.0, 0.0, 0),
            (Size::Large, 4.0, 0.2, 0.2, 1),
            (Size::Large, 6.0, -0.5, 0.3, 2),
            (Size::Large, 9.0, 3.0, -0.3, 3),
            // As blurred as they are near the lens, which one limit for all does not read.
            (Size::Large, 6.0, 0.3, 0.1, 3),
            (Size::Large, 4.0, 0.2, 0.1, 2),
            (Size::Small, 4.0, 0.0, 0.0, 0),
            (Size::Small, 4.0, 0.2, 0.1, 1),
            (Size::Small, 4.0, 0.1, 0.0, 2),
        ] {
            let mut pixels = photo(size, module, turn, tilt, blur);
            let name = format!("{size:?} {module} {turn} {tilt} {blur}");
            assert_eq!(
                read_photo(size, &pixels).as_deref(),
                Some(CONNECTION),
                "{name}"
            );
            // In a mirror.
            for row in pixels.chunks_exact_mut(size.pixels().0) {
                row.reverse();
            }
            assert_eq!(
                read_photo(size, &pixels).as_deref(),
                Some(CONNECTION),
                "{name}"
            );
        }
        let account = Account::from_code(CONNECTION).unwrap();
        assert_eq!(account.user, "ada");
    }

    #[test]
    fn survives_pictures_without_a_code() {
        let len = 640 * 480;
        assert_eq!(read(Size::Large, Vec::new(), 0), None);
        assert_eq!(read_photo(Size::Large, &vec![0; len]), None);
        let mut seed = 1;
        let snow: Vec<_> = (0..len)
            .map(|_| (noise(&mut seed) * 65535.0) as u16)
            .collect();
        assert_eq!(read_photo(Size::Large, &snow), None);
        // Half of a code, and one with a scratch across it.
        let whole = photo(Size::Large, 8.0, 0.1, 0.0, 0);
        let mut half = whole.clone();
        half[len / 2..].fill(0);
        assert_eq!(read_photo(Size::Large, &half), None);
        let mut scratched = whole;
        for row in scratched.as_chunks_mut::<640>().0 {
            row[300..340].fill(0xFF);
        }
        assert_eq!(read_photo(Size::Large, &scratched), None);
    }

    #[test]
    fn shows_the_colors() {
        // Red, green, blue and white, with a little more than there is room for.
        for (light, blue, red, expected) in [
            (76_u16, 85_u16, 255_u16, 0x001F),
            (150, 43, 21, 0x03E0),
            (29, 255, 107, 0x7C00),
            (255, 128, 128, 0x7FFF),
            (0, 128, 128, 0),
        ] {
            let pair = [light | blue << 8, light | red << 8];
            let pixels = pair.repeat(640 * 480 / 2);
            let shown = preview(&Photo {
                size: Size::Large,
                pixels: &pixels,
            });
            assert_eq!(shown.len(), 256 * 192);
            for shift in [0, 5, 10] {
                let part = |color: u16| i32::from(color >> shift & 31);
                let off = (part(shown[300]) - part(expected)).abs();
                assert!(off <= 1, "{:04x} is not {expected:04x}", shown[300]);
            }
        }
        let small = vec![0x1234; 256 * 192];
        let photo = Photo {
            size: Size::Small,
            pixels: &small,
        };
        assert_eq!(preview(&photo)[0], 0x9234);
    }
}
