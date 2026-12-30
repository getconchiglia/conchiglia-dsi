//! Draws `assets/icon.bmp`, the icon of Conchiglia as the console wants it: 32 pixels wide,
//! with 16 colors, of which the first is transparent. With `gba` and a file, it draws the one of
//! Conchiglia GBA there.

use std::path::PathBuf;
use std::{env, fs, io};

use conchiglia_core::icon::{SMALL, VIOLET, paint};

const SIDE: usize = 32;
const COLORS: usize = 16;

type Color = [f32; 3];

fn distance(a: &Color, b: &Color) -> f32 {
    a.iter().zip(b).map(|(a, b)| (a - b).powi(2)).sum()
}

fn nearest(colors: &[Color], to: &Color) -> usize {
    let distances = colors.iter().map(|color| distance(color, to));
    let nearest = distances.enumerate().min_by(|a, b| a.1.total_cmp(&b.1));
    nearest.expect("there are colors").0
}

/// The colors that change the picture the least.
fn palette(pixels: &[Color]) -> Vec<Color> {
    let mut colors = vec![pixels[0]];
    // Each new one is that of the pixel which is worst off without it.
    while colors.len() < COLORS - 1 {
        let miss = |pixel: &Color| distance(&colors[nearest(&colors, pixel)], pixel);
        let worst = pixels.iter().max_by(|a, b| miss(a).total_cmp(&miss(b)));
        colors.push(*worst.expect("there are pixels"));
    }
    // Then each moves to the middle of the pixels that have it.
    for _ in 0..50 {
        let mut sums = vec![([0.0; 3], 0.0); colors.len()];
        for pixel in pixels {
            let (sum, count) = &mut sums[nearest(&colors, pixel)];
            (0..3).for_each(|i| sum[i] += pixel[i]);
            *count += 1.0;
        }
        for (color, (sum, count)) in colors.iter_mut().zip(sums) {
            if count > 0.0 {
                *color = sum.map(|sum| sum / count);
            }
        }
    }
    colors
}

fn main() -> io::Result<()> {
    let arguments: Vec<_> = env::args().skip(1).collect();
    let (look, target) = match &arguments[..] {
        [] => (
            SMALL,
            concat!(env!("CARGO_MANIFEST_DIR"), "/assets/icon.bmp").into(),
        ),
        [name, file] if name == "gba" => (VIOLET, PathBuf::from(file)),
        _ => return Err(io::Error::other("icon [gba <bmp>]")),
    };
    let rgba = paint(SIDE, &look);
    let pixels = rgba.as_chunks::<4>().0;
    let opaque = |pixel: &[u8; 4]| (pixel[3] >= 128).then(|| [0, 1, 2].map(|i| pixel[i].into()));
    let colors = palette(&pixels.iter().filter_map(opaque).collect::<Vec<_>>());

    // A bitmap of Windows, with one byte for each pixel.
    const HEADERS: usize = 14 + 40;
    let start = HEADERS + COLORS * 4;
    let mut file = b"BM".to_vec();
    for number in [start + SIDE * SIDE, 0, start, 40, SIDE, SIDE] {
        file.extend((number as u32).to_le_bytes());
    }
    // Planes, bits for each pixel.
    file.extend([1, 0, 8, 0]);
    for number in [0, SIDE * SIDE, 0, 0, COLORS, 0] {
        file.extend((number as u32).to_le_bytes());
    }
    // The one of the transparent pixels is never seen.
    file.extend([255, 0, 255, 0]);
    for [red, green, blue] in &colors {
        file.extend([*blue as u8, *green as u8, *red as u8, 0]);
    }
    // From the bottom up.
    for row in pixels.chunks(SIDE).rev() {
        let place = |pixel| opaque(pixel).map_or(0, |pixel| nearest(&colors, &pixel) + 1);
        file.extend(row.iter().map(|pixel| place(pixel) as u8));
    }
    fs::write(target, file)
}
