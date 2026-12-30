//! Images in memory, before they become textures.

use std::io::{self, BufRead, Seek};

#[derive(Clone, Debug, PartialEq)]
pub struct Picture {
    pub width: usize,
    pub height: usize,
    /// Four bytes for each pixel, by rows from the top.
    pub rgba: Vec<u8>,
}

impl Picture {
    /// Calls `color` with the center of every pixel. Components go from 0 to 1.
    pub fn paint(width: usize, height: usize, color: impl Fn(f32, f32) -> [f32; 4]) -> Self {
        let mut rgba = Vec::with_capacity(width * height * 4);
        for y in 0..height {
            for x in 0..width {
                let pixel = color(x as f32 + 0.5, y as f32 + 0.5);
                rgba.extend(pixel.map(|c| (c.clamp(0.0, 1.0) * 255.0 + 0.5) as u8));
            }
        }
        Self {
            width,
            height,
            rgba,
        }
    }

    /// Reads a file, shrunk to fit in `side` by averaging the pixels it merges. Only one row at
    /// a time is in memory.
    pub fn from_png_small(mut source: impl BufRead + Seek, side: usize) -> io::Result<Self> {
        /// Larger files are not covers, and take too long.
        const MAX_SIDE: usize = 2048;
        let invalid = |problem| io::Error::new(io::ErrorKind::InvalidData, problem);
        if !has_room(needed(source.fill_buf()?)) {
            return Err(io::ErrorKind::OutOfMemory.into());
        }
        let mut decoder = png::Decoder::new(source);
        decoder.set_transformations(png::Transformations::ALPHA | png::Transformations::STRIP_16);
        let mut reader = decoder.read_info()?;
        let info = reader.info();
        let (from_width, from_height) = (info.width as usize, info.height as usize);
        let largest = from_width.max(from_height);
        if largest > MAX_SIDE {
            return Err(invalid("too large"));
        }
        if info.interlaced {
            return Err(invalid("interlaced"));
        }
        let scaled = |length: usize| match largest > side {
            true => (length * side / largest).max(1),
            false => length,
        };
        let (width, height) = (scaled(from_width), scaled(from_height));
        let is_gray = reader.output_color_type().0 == png::ColorType::GrayscaleAlpha;
        let mut rgba = Vec::with_capacity(width * height * 4);
        // The sums of the pixels merged into each one of the row, and how many they are.
        let mut sums = vec![[0u32; 5]; width];
        // Where each column goes. The console cannot divide, and there are too many pixels.
        let places: Vec<_> = (0..from_width).map(|x| x * width / from_width).collect();
        for y in 0..from_height {
            let row = reader.next_row()?.ok_or_else(|| invalid("too short"))?;
            let mut add = |place: usize, pixel: [u8; 4]| {
                let sum = &mut sums[place];
                for (total, value) in sum.iter_mut().zip(pixel) {
                    *total += u32::from(value);
                }
                sum[4] += 1;
            };
            if is_gray {
                let pixels = places.iter().zip(row.data().as_chunks::<2>().0);
                pixels.for_each(|(at, [gray, alpha])| add(*at, [*gray, *gray, *gray, *alpha]));
            } else {
                let pixels = places.iter().zip(row.data().as_chunks::<4>().0);
                pixels.for_each(|(at, pixel)| add(*at, *pixel));
            }
            // The last one of those merged into the same row.
            if (y + 1) * height / from_height > y * height / from_height {
                for sum in &mut sums {
                    let [red, green, blue, alpha, count] = std::mem::take(sum);
                    rgba.extend([red, green, blue, alpha].map(|s| (s / count.max(1)) as u8));
                }
            }
        }
        Ok(Self {
            width,
            height,
            rgba,
        })
    }
}

/// The decoder keeps the last rows in one block, which grows by doubling. This is how large it
/// gets for a file that begins like this. If it is not a picture, the decoder will say so.
fn needed(head: &[u8]) -> usize {
    const KB: usize = 1024;
    let number = |at: usize| {
        let bytes = head.get(at..at + 4)?.try_into().ok()?;
        Some(u32::from_be_bytes(bytes) as usize)
    };
    let (Some(width), Some(height), Some([depth, color])) =
        (number(16), number(20), head.get(24..26))
    else {
        return 0;
    };
    let parts = match color {
        2 => 3,
        4 => 2,
        6 => 4,
        _ => 1,
    };
    let row = width.saturating_mul(parts * usize::from(*depth)) / 8 + 2;
    let mut block = row.saturating_mul(height.min(128)).min(128 * KB) + 256;
    // What it still needs of the past, and what comes next.
    let most = row.saturating_mul(height).min(192 * KB) + 8 * KB;
    while block < most {
        block *= 2;
    }
    block
}

/// Whether there is memory for a block of this size, the one before it, and what else the
/// decoder uses. It would stop the whole program instead of returning an error.
fn has_room(block: usize) -> bool {
    let mut blocks = [Vec::<u8>::new(), Vec::new()];
    let sizes = [block, block / 2 + 64 * 1024];
    let mut both = blocks.iter_mut().zip(sizes);
    let is_there = both.all(|(memory, size)| memory.try_reserve_exact(size).is_ok());
    // Or the compiler leaves them out, since nobody uses them.
    std::hint::black_box(&mut blocks);
    is_there
}

#[cfg(test)]
mod tests {
    use super::*;

    fn png(color: png::ColorType, width: u32, height: u32, bytes: &[u8]) -> io::Cursor<Vec<u8>> {
        let mut file = Vec::new();
        let mut encoder = png::Encoder::new(&mut file, width, height);
        encoder.set_color(color);
        let mut writer = encoder.write_header().unwrap();
        writer.write_image_data(bytes).unwrap();
        writer.finish().unwrap();
        io::Cursor::new(file)
    }

    #[test]
    fn reads_every_kind_of_png() {
        for (color, bytes) in [
            (png::ColorType::Rgb, vec![9, 8, 7]),
            (png::ColorType::Rgba, vec![9, 8, 7, 255]),
            (png::ColorType::Grayscale, vec![9]),
        ] {
            let picture = Picture::from_png_small(png(color, 1, 1, &bytes), 96).unwrap();
            assert_eq!((picture.rgba[0], picture.rgba[3]), (9, 255), "{color:?}");
        }
        assert!(Picture::from_png_small(io::Cursor::new(b"nope"), 96).is_err());
        let wide = png(png::ColorType::Grayscale, 3000, 1, &[0; 3000]);
        assert!(Picture::from_png_small(wide, 96).is_err());
    }

    #[test]
    fn knows_how_much_memory_it_takes() {
        let needed = |color, width, height, parts: u32| {
            let bytes = vec![0; (width * height * parts) as usize];
            needed(png(color, width, height, &bytes).get_ref())
        };
        // The covers that can be downloaded.
        assert_eq!(
            needed(png::ColorType::Rgb, 512, 512, 3),
            2 * (128 * 1024 + 256)
        );
        // Small ones take less, but always more than they have.
        assert_eq!(needed(png::ColorType::Rgb, 96, 96, 3), 2 * (290 * 96 + 256));
        assert_eq!(needed(png::ColorType::Rgba, 1, 1, 4), 16 * (6 + 256) * 2);
        assert_eq!(super::needed(b"not a picture"), 0);
        assert!(has_room(0));
        assert!(!has_room(usize::MAX / 2));
    }

    #[test]
    fn fits_without_changing_colors() {
        let pixel = [10, 200, 30, 255];
        let small = |width, height, side| {
            let bytes = pixel.repeat((width * height) as usize);
            let picture = png(png::ColorType::Rgba, width, height, &bytes);
            Picture::from_png_small(picture, side).unwrap()
        };
        for ((width, height), expected) in [
            ((300, 150), (128, 64)),
            ((150, 301), (63, 128)),
            ((20, 10), (20, 10)),
            ((1000, 1), (128, 1)),
        ] {
            let picture = small(width, height, 128);
            assert_eq!((picture.width, picture.height), expected);
            assert_eq!(picture.rgba, pixel.repeat(expected.0 * expected.1));
        }
    }

    #[test]
    fn averages_what_it_merges() {
        let bytes = [0, 100, 200, 40, 20, 120, 0, 0];
        let picture = png(png::ColorType::Grayscale, 4, 2, &bytes);
        let small = Picture::from_png_small(picture, 2).unwrap();
        assert_eq!((small.width, small.height), (2, 1));
        assert_eq!((small.rgba[0], small.rgba[4]), (60, 60));
    }
}
