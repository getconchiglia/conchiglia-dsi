//! Renders every view of the interface to `build/screens`, with the code of the console:
//! see `docs/TESTING.md`. With the beginning of a name, such as `home-it`, only those views.

#[path = "../tests/gallery/mod.rs"]
mod gallery;

use std::fs::{self, File};
use std::io::BufWriter;
use std::path::Path;

use conchiglia_dsi::ui::canvas::{HEIGHT, WIDTH};

/// The upper screen above the lower one, twice as large.
fn save(file: &Path, screens: [&[u16]; 2]) {
    const TIMES: usize = 2;
    const GAP: usize = 8;
    let (width, height) = (WIDTH as usize, HEIGHT as usize);
    let mut rgb = Vec::new();
    for (i, screen) in screens.into_iter().enumerate() {
        for y in 0..height * TIMES {
            for x in 0..width * TIMES {
                let color = screen[y / TIMES * width + x / TIMES];
                rgb.extend([0, 5, 10].map(|shift| ((color >> shift & 31) * 255 / 31) as u8));
            }
        }
        if i == 0 {
            rgb.resize(rgb.len() + GAP * width * TIMES * 3, 0);
        }
    }
    let file = BufWriter::new(File::create(file).expect("build/screens is writable"));
    let tall = 2 * height * TIMES + GAP;
    let mut encoder = png::Encoder::new(file, (width * TIMES) as u32, tall as u32);
    encoder.set_color(png::ColorType::Rgb);
    let mut writer = encoder.write_header().expect("a valid size");
    writer.write_image_data(&rgb).expect("the disk has room");
}

fn main() {
    let folder = Path::new("build/screens");
    fs::create_dir_all(folder).expect("build is writable");
    let only = std::env::args().nth(1).unwrap_or_default();
    let mut count = 0;
    gallery::show(&only, &mut |name, screens| {
        save(&folder.join(format!("{name}.png")), screens);
        count += 1;
    });
    println!("{count} images in {}", folder.display());
}
