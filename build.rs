//! Paints everything that never changes, since the console is too slow for it: the paper, the
//! cards, the symbols and the letters. It also renders the sounds.
//!
//! `art.rs`, which it writes, has a constant for each picture: see `src/ui/art.rs` and
//! `src/ui/font.rs`.

#[path = "src/consoles.rs"]
#[allow(dead_code)]
mod consoles;
#[path = "src/glass.rs"]
#[allow(dead_code)]
mod glass;
#[path = "src/pastel.rs"]
#[allow(dead_code)]
mod pastel;
#[path = "src/picture.rs"]
#[allow(dead_code)]
mod picture;

use std::env;
use std::fmt::Write;
use std::fs;
use std::path::{Path, PathBuf};

use conchiglia_core::cloud::compress;
use conchiglia_core::nds::Console;
use conchiglia_core::sound::{SAMPLE_RATE, Sound, render};
use fontdue::{Font, FontSettings};
use glass::{pill, shape, solid};
use picture::Picture;

const PEACH: [u8; 3] = [255, 190, 140];
const ROSE: [u8; 3] = [244, 112, 128];

fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    println!("cargo:rerun-if-changed=assets");
    for module in ["consoles", "glass", "pastel", "picture"] {
        println!("cargo:rerun-if-changed=src/{module}.rs");
    }
    if env::var_os("CARGO_FEATURE_CONSOLE").is_some() {
        // What build.sh has compiled, which is linked with the program, and how.
        println!("cargo:rerun-if-changed=build/runtime9.o");
        println!("cargo:rerun-if-changed=runtime/arm9-gcc.sh");
    }
    let out = PathBuf::from(env::var_os("OUT_DIR").expect("set by Cargo"));
    let mut baker = Baker {
        out,
        code: String::new(),
    };
    baker.pastel();
    baker.symbols();
    baker.fonts();
    baker.sounds();
    baker.write("art.rs", baker.code.as_bytes());
}

struct Baker {
    out: PathBuf,
    /// The source with a constant for each result.
    code: String,
}

/// From 0 to 1, different for the pixels around each other: 32 levels for each color would
/// otherwise show bands.
fn threshold(x: usize, y: usize) -> f32 {
    let bit = |n: usize, i: usize| n >> i & 1;
    let order = (0..3).fold(0, |sum, i| {
        let (x, y) = (bit(x, i), bit(y, i));
        sum | (x ^ y) << (5 - 2 * i) | y << (4 - 2 * i)
    });
    (order as f32 + 0.5) / 64.0
}

/// One of `levels` steps for a value from 0 to 1.
fn quantize(value: f32, levels: f32, threshold: f32) -> u16 {
    (value.clamp(0.0, 1.0) * levels + threshold).floor() as u16
}

/// In the format of the console.
fn pixel(color: [f32; 4], threshold: f32) -> u16 {
    let [red, green, blue] = [0, 1, 2].map(|i| quantize(color[i], 31.0, threshold));
    0x8000 | blue << 10 | green << 5 | red
}

fn unit(color: [u8; 3], alpha: f32) -> [f32; 4] {
    let [red, green, blue] = color.map(|c| f32::from(c) / 255.0);
    [red, green, blue, alpha]
}

/// A color of a picture, from 0 to 1.
fn at(picture: &Picture, x: usize, y: usize) -> [f32; 4] {
    let from = (y * picture.width + x) * 4;
    [0, 1, 2, 3].map(|i| f32::from(picture.rgba[from + i]) / 255.0)
}

/// The colors in the format of the console, and how much each covers what is below.
fn split(picture: &Picture) -> (Vec<u8>, Vec<u8>) {
    let (mut pixels, mut levels) = (Vec::new(), Vec::new());
    for y in 0..picture.height {
        for x in 0..picture.width {
            let (color, threshold) = (at(picture, x, y), threshold(x, y));
            pixels.extend(pixel(color, threshold).to_le_bytes());
            levels.push(quantize(color[3], 32.0, threshold) as u8);
        }
    }
    (pixels, levels)
}

impl Baker {
    fn write(&self, name: impl AsRef<Path>, bytes: &[u8]) {
        fs::write(self.out.join(name), bytes).expect("the output folder is writable");
    }

    /// Something that covers what is below it, with 15 bits for each pixel.
    fn opaque(&mut self, name: &str, width: usize, height: usize, colors: &[[f32; 4]]) {
        let pixels = colors.iter().enumerate();
        let bytes: Vec<u8> = pixels
            .flat_map(|(i, color)| pixel(*color, threshold(i % width, i / width)).to_le_bytes())
            .collect();
        self.declare_packed(name, width, height, &bytes, &[]);
    }

    /// Also with how much each pixel covers what is below, up to 32.
    fn image(&mut self, name: &str, picture: &Picture) {
        let (width, height) = (picture.width, picture.height);
        let (pixels, levels) = split(picture);
        self.write(format!("{name}.px"), &pixels);
        self.write(format!("{name}.lv"), &levels);
        let constant = name.to_uppercase();
        writeln!(
            self.code,
            "pub static {constant}: Baked = Baked {{ width: {width}, height: {height}, \
             pixels: &Aligned(*include_bytes!(concat!(env!(\"OUT_DIR\"), \"/{name}.px\"))), \
             levels: include_bytes!(concat!(env!(\"OUT_DIR\"), \"/{name}.lv\")) }};"
        )
        .expect("a string");
    }

    /// The same for a large one. The console has little room for the program, but enough memory
    /// for these.
    fn packed(&mut self, name: &str, picture: &Picture) {
        let (pixels, levels) = split(picture);
        self.declare_packed(name, picture.width, picture.height, &pixels, &levels);
    }

    /// Compressed, the pixels apart from the levels: each goes straight to its place.
    fn declare_packed(
        &mut self,
        name: &str,
        width: usize,
        height: usize,
        pixels: &[u8],
        levels: &[u8],
    ) {
        for (kind, bytes) in [("px", pixels), ("lv", levels)] {
            let packed = if bytes.is_empty() {
                Vec::new()
            } else {
                compress(bytes, 10)
            };
            self.write(format!("{name}.{kind}.z"), &packed);
        }
        let constant = name.to_uppercase();
        writeln!(
            self.code,
            "pub static {constant}: Packed = Packed {{ width: {width}, height: {height}, \
             pixels: include_bytes!(concat!(env!(\"OUT_DIR\"), \"/{name}.px.z\")), \
             levels: include_bytes!(concat!(env!(\"OUT_DIR\"), \"/{name}.lv.z\")) }};"
        )
        .expect("a string");
    }

    /// Only how much each pixel covers what is below: the color comes later.
    fn mask(&mut self, name: &str, picture: &Picture) {
        let alphas = picture.rgba.as_chunks::<4>().0.iter();
        let levels: Vec<u8> = alphas
            .map(|pixel| quantize(f32::from(pixel[3]) / 255.0, 32.0, 0.5) as u8)
            .collect();
        self.write(format!("{name}.lv"), &levels);
        let (constant, width, height) = (name.to_uppercase(), picture.width, picture.height);
        writeln!(
            self.code,
            "pub static {constant}: Mask = Mask {{ width: {width}, height: {height}, \
             levels: include_bytes!(concat!(env!(\"OUT_DIR\"), \"/{name}.lv\")) }};"
        )
        .expect("a string");
    }

    /// The paper behind everything, the cards on it, the frames of the games and the signs of the
    /// tools. What is large is made of corners on the console.
    fn pastel(&mut self) {
        let each = (0..256 * 192).map(|i| pastel::paper(i % 256, i / 256));
        let paper = each.map(|[red, green, blue]| [red, green, blue, 1.0]);
        self.opaque("paper", 256, 192, &paper.collect::<Vec<_>>());
        for radius in pastel::RADII {
            self.mask(&format!("card_{radius}"), &pastel::card(radius));
            self.mask(&format!("shadow_{radius}"), &pastel::shadow(radius));
            self.mask(&format!("halo_{radius}"), &pastel::ring(radius));
        }
        self.packed("frame", &pastel::frame(40, 7, 3));
        self.mask("cover_4", &pastel::corners(34, 4));
        self.mask("small_cartridge", &cartridge(30.0));
        self.mask("medium_cartridge", &cartridge(54.0));
        self.mask("page_dot", &solid(5, 5, 1.5));
        for (place, name) in ["ds_tool", "gba_tool"].into_iter().enumerate() {
            self.mask(name, &pastel::console(place, 15));
        }
        self.mask("order", &pastel::order(13));
        self.mask("large_clock", &pastel::clock(13));
        self.mask("disk", &pastel::disk(13));
        self.mask("star", &pastel::star(15));
        self.mask("sliders", &pastel::sliders(15));
        self.mask("bin", &pastel::bin(13));
        self.mask("gear", &pastel::gear(15));
        // On the tiles of the settings.
        self.mask("sign_folder", &pastel::folder(16));
        self.mask("sign_ds", &pastel::console(0, 18));
        self.mask("sign_gba", &pastel::console(1, 18));
        self.mask("sign_cloud", &pastel::cloud(18));
        self.mask("sign_star", &pastel::star(18));
        self.mask("sign_globe", &pastel::globe(16));
        self.mask("sign_info", &pastel::info(17));
        self.mask("sign_bolt", &pastel::bolt(16));
        self.mask("sign_pad", &pastel::pad(16));
        self.mask("switch", &pill(28, 16));
        self.mask("knob", &pill(12, 12));
        // Where a row leads, and what is in use.
        self.mask("onward", &shape(9, 10, &[&ONWARD]));
        self.mask("below", &shape(10, 9, &[&ONWARD.map(|(x, y)| (y, x))]));
        self.mask("check", &shape(12, 10, &[&CHECK]));
        let bolt = BOLT.map(|(x, y)| (x * 9.0 / 16.0, y * 9.0 / 16.0));
        self.mask("small_bolt", &shape(9, 9, &[&bolt]));
    }

    fn symbols(&mut self) {
        // For an empty library.
        for (name, console) in [("ds", Console::Ds), ("gba", Console::Gba)] {
            self.image(name, &consoles::icon(console, 88));
        }
        // For games without an icon.
        let missing = pill(32, 16);
        self.image(
            "unknown",
            &Picture::paint(32, 32, |x, y| {
                let row = (y as usize).checked_sub(8).filter(|y| *y < 16);
                let alpha = row.map_or(0.0, |y| at(&missing, x as usize, y)[3]);
                let [from, to] = [PEACH, ROSE].map(|color| unit(color, alpha * 0.5));
                [0, 1, 2, 3].map(|i| from[i] + (to[i] - from[i]) * x / 32.0)
            }),
        );
        let folder = [
            (0.0, 1.5),
            (1.5, 0.0),
            (6.0, 0.0),
            (8.0, 2.5),
            (16.5, 2.5),
            (18.0, 4.0),
            (18.0, 12.5),
            (16.5, 14.0),
            (1.5, 14.0),
            (0.0, 12.5),
        ];
        let folder = shape(18, 14, &[&folder]);
        self.image(
            "folder",
            &Picture::paint(18, 14, |x, y| {
                let alpha = at(&folder, x as usize, y as usize)[3];
                let [from, to] = [PEACH, ROSE].map(|color| unit(color, alpha * 0.9));
                [0, 1, 2, 3].map(|i| from[i] + (to[i] - from[i]) * (y - 2.0).max(0.0) / 12.0)
            }),
        );

        self.mask("dot", &pill(6, 6));
        self.mask("wide_key", &pill(46, 13));
        self.mask("bar", &pill(16, 6));
        // In a square of 16, but drawn in one of 14.
        const SIDE: usize = 14;
        let scaled = |points: &[(f32, f32)]| -> Vec<(f32, f32)> {
            let scale = SIDE as f32 / 16.0;
            points.iter().map(|(x, y)| (x * scale, y * scale)).collect()
        };
        let mirrored: Vec<_> = ARROW.iter().map(|(x, y)| (16.0 - x, *y)).collect();
        for (name, outlines) in [
            ("shift", vec![scaled(&SHIFT)]),
            ("erase", vec![scaled(&TAG), scaled(&CROSS)]),
            ("left", vec![scaled(&ARROW)]),
            ("right", vec![scaled(&mirrored)]),
        ] {
            let outlines: Vec<&[_]> = outlines.iter().map(Vec::as_slice).collect();
            self.mask(name, &shape(SIDE, SIDE, &outlines));
        }

        let case = |inset: f32, corner: f32| {
            let (left, top) = (inset, inset);
            let (right, bottom) = (18.0 - inset, 10.0 - inset);
            [
                (left + corner, top),
                (right - corner, top),
                (right, top + corner),
                (right, bottom - corner),
                (right - corner, bottom),
                (left + corner, bottom),
                (left, bottom - corner),
                (left, top + corner),
            ]
        };
        let tip = [(18.5, 3.0), (20.0, 3.5), (20.0, 6.5), (18.5, 7.0)];
        let outlines: [&[_]; 3] = [&case(0.0, 2.0), &case(1.0, 1.0), &tip];
        self.mask("battery", &shape(20, 10, &outlines));
        self.mask("cloud", &cloud());
    }

    fn fonts(&mut self) {
        for (name, file, capital, small) in [
            ("SMALL", "small.ttf", 7.0, 5.0),
            ("BODY", "body.ttf", 9.0, 7.0),
            ("TITLE", "title.ttf", 12.0, 9.0),
        ] {
            self.font(name, file, Some((capital, small)));
        }
        self.font("KEYS", "keys.otf", None);
    }

    /// The letters of a font. Their edges are moved to whole pixels where it matters most:
    /// where they stand, and at the top of the small and of the capital ones.
    fn font(&mut self, name: &str, file: &str, heights: Option<(f32, f32)>) {
        let bytes = fs::read(Path::new("assets").join(file)).expect("a font in assets");
        // Large enough to measure it.
        const RULER: f32 = 1000.0;
        let settings = FontSettings {
            scale: RULER,
            ..FontSettings::default()
        };
        let font = Font::from_bytes(bytes, settings).expect("a font");
        let height = |c| font.metrics(c, RULER).bounds.height / RULER;
        let low = |c| font.metrics(c, RULER).bounds.ymin / RULER;
        let top = |c| low(c) + height(c);
        let (size, stretch) = match heights {
            Some((capital, small)) => {
                let size = capital / height('H');
                // The large picture of a letter may take one more row.
                let rounded = |height: f32| height * size + 1.0 / TIMES;
                let stretch = Stretch {
                    small: (height('x') * size, small),
                    capital: (capital, capital),
                    below: rounded(-low('o').min(low('O'))),
                    over: (rounded(top('o') - top('x')), rounded(top('O') - top('H'))),
                };
                (size, stretch)
            }
            None => (13.0 / height('\u{E0A0}'), Stretch::default()),
        };
        let mut characters: Vec<_> = font.chars().keys().copied().collect();
        characters.sort_unstable();
        let (mut levels, mut glyphs) = (Vec::new(), String::new());
        for c in &characters {
            let advance = font.metrics(*c, RULER).advance_width / RULER * size;
            write!(glyphs, "({:?}, {}, [", c, (advance * 64.0).round()).expect("a string");
            for part in 0..PARTS {
                let shape = draw(&font, *c, size, part as f32 / PARTS as f32, &stretch);
                let Shape {
                    x,
                    y,
                    width,
                    height,
                    ..
                } = shape;
                let at = levels.len();
                write!(glyphs, "({at}, {x}, {y}, {width}, {height}), ").expect("a string");
                levels.extend(shape.levels);
            }
            glyphs.push_str("]),\n");
        }
        let count = characters.len();
        self.write(format!("{name}.lv"), &levels);
        writeln!(
            self.code,
            "pub static {name}_GLYPHS: [Entry; {count}] = \
             [\n{glyphs}];\npub static {name}_LEVELS: &[u8] = \
             include_bytes!(concat!(env!(\"OUT_DIR\"), \"/{name}.lv\"));"
        )
        .expect("a string");
    }

    /// Of a single channel, for the speakers of the console.
    fn sounds(&mut self) {
        const RATE: u32 = 22_050;
        const GAIN: f32 = 3.0;
        for (name, sound) in [
            ("MOVE", Sound::Move),
            ("CLICK", Sound::Click),
            ("OPEN", Sound::Open),
            ("CLOSE", Sound::Close),
            ("READY", Sound::Ready),
            ("ERROR", Sound::Error),
            ("PLAY", Sound::Play),
        ] {
            let frames = render(sound);
            let frames: Vec<f32> = frames
                .as_chunks::<2>()
                .0
                .iter()
                .map(|f| f[0] + f[1])
                .collect();
            // Each sample is the average of those it takes the place of.
            let step = SAMPLE_RATE as f32 / RATE as f32;
            // As many as fill up numbers of 32 bits, as the console wants.
            let count = (frames.len() as f32 / step) as usize & !7;
            let samples = (0..count).map(|i| {
                let (from, to) = (i as f32 * step, (i + 1) as f32 * step);
                let covered = (from as usize)..(to.ceil() as usize).min(frames.len());
                let sum: f32 = covered
                    .map(|at| {
                        let part = to.min(at as f32 + 1.0) - from.max(at as f32);
                        frames[at] * part
                    })
                    .sum();
                let sample = (sum / step / 2.0 * GAIN).clamp(-1.0, 1.0);
                (sample * f32::from(i16::MAX)) as i32
            });
            self.write(format!("{name}.adpcm"), &adpcm(samples));
            writeln!(
                self.code,
                "pub static SOUND_{name}: &Aligned<[u8]> = \
                 &Aligned(*include_bytes!(concat!(env!(\"OUT_DIR\"), \"/{name}.adpcm\")));"
            )
            .expect("a string");
        }
        writeln!(self.code, "pub const SOUND_RATE: u16 = {RATE};").expect("a string");
    }
}

/// A cartridge for the GBA, with its shoulders.
fn cartridge(width: f32) -> Picture {
    const CORNERS: [(f32, f32); 12] = [
        (0.04, 0.0),
        (0.96, 0.0),
        (1.0, 0.04),
        (1.0, 0.46),
        (0.94, 0.52),
        (0.94, 0.62),
        (0.90, 0.66),
        (0.10, 0.66),
        (0.06, 0.62),
        (0.06, 0.52),
        (0.0, 0.46),
        (0.0, 0.04),
    ];
    let corners = CORNERS.map(|(x, y)| (x * width, y * width));
    let height = (width * 0.66).ceil();
    shape(width as usize, height as usize, &[&corners])
}

/// Letters may begin at this many places inside a pixel, or their distances would look uneven.
const PARTS: usize = 3;

/// Where the heights of the letters go: from, to.
#[derive(Default)]
struct Stretch {
    small: (f32, f32),
    capital: (f32, f32),
    /// How far round letters go beyond the others, below and above: small and capital. That is
    /// left out.
    below: f32,
    over: (f32, f32),
}

impl Stretch {
    /// The height above the line that ends up at `y`, for what is just above it or below.
    fn source(&self, y: f32, is_above: bool) -> f32 {
        let (small, capital, over) = (self.small, self.capital, self.over);
        let is_within = |height: f32| y < height || y == height && !is_above;
        if capital.1 == 0.0 {
            y
        } else if is_within(0.0) {
            y - self.below
        } else if is_within(small.1) {
            y * small.0 / small.1
        } else if is_within(capital.1) {
            let from = small.0 + over.0;
            from + (y - small.1) * (capital.0 - from) / (capital.1 - small.1)
        } else {
            y - capital.1 + capital.0 + over.1
        }
    }
}

struct Shape {
    /// From where the letter begins, and down from the line it stands on.
    x: i32,
    y: i32,
    width: usize,
    height: usize,
    levels: Vec<u8>,
}

/// How much larger.
const TIMES: f32 = 16.0;

/// Draws a letter much larger, then finds how much of each pixel it covers.
fn draw(font: &Font, c: char, size: f32, offset: f32, stretch: &Stretch) -> Shape {
    let (metrics, bitmap) = font.rasterize(c, size * TIMES);
    if metrics.width == 0 || metrics.height == 0 {
        return Shape {
            x: 0,
            y: 0,
            width: 0,
            height: 0,
            levels: Vec::new(),
        };
    }
    let left = metrics.xmin as f32 / TIMES + offset;
    let right = left + metrics.width as f32 / TIMES;
    // Above the line.
    let bottom = metrics.ymin as f32 / TIMES;
    let top = bottom + metrics.height as f32 / TIMES;
    let (x, end) = (left.floor() as i32, right.ceil() as i32);
    // One more on each side, for what is moved.
    let (high, low) = (top.ceil() as i32 + 1, bottom.floor() as i32 - 1);

    // The sum of a line between two points, where each value covers one unit.
    let sum = |value: &dyn Fn(usize) -> f32, len: usize, from: f32, to: f32| {
        let (from, to) = (from.max(0.0), to.min(len as f32));
        let covered = from as usize..(to.ceil().max(0.0) as usize).min(len);
        covered
            .map(|i| value(i) * (to.min(i as f32 + 1.0) - from.max(i as f32)).max(0.0))
            .sum::<f32>()
    };
    let mut rows = Vec::new();
    for y in (low..high).rev() {
        // Rows of the large picture go down.
        let place = |y: f32, is_above| (top - stretch.source(y, is_above)) * TIMES;
        let (from, to) = (place(y as f32 + 1.0, false), place(y as f32, true));
        let row = (x..end).map(|x| {
            let (a, b) = ((x as f32 - left) * TIMES, (x as f32 + 1.0 - left) * TIMES);
            let line = |row: usize| {
                let value = |i: usize| f32::from(bitmap[row * metrics.width + i]) / 255.0;
                sum(&value, metrics.width, a, b)
            };
            let covered = sum(&line, metrics.height, from, to) / TIMES / (to - from).max(0.001);
            (covered.clamp(0.0, 1.0) * 32.0 + 0.5) as u8
        });
        rows.push(row.collect::<Vec<_>>());
    }
    let is_empty = |row: &Vec<u8>| row.iter().all(|level| *level == 0);
    let above = rows.iter().take_while(|row| is_empty(row)).count();
    let below = rows.iter().rev().take_while(|row| is_empty(row)).count();
    let rows = &rows[above..(rows.len() - below).max(above)];
    Shape {
        x,
        y: above as i32 - high,
        width: (end - x) as usize,
        height: rows.len(),
        levels: rows.concat(),
    }
}

const ONWARD: [(f32, f32); 6] = [
    (1.5, 1.4),
    (3.0, 0.0),
    (8.0, 5.0),
    (3.0, 10.0),
    (1.5, 8.6),
    (5.2, 5.0),
];
const CHECK: [(f32, f32); 6] = [
    (0.4, 5.4),
    (2.1, 3.7),
    (4.3, 5.9),
    (9.7, 0.4),
    (11.4, 2.1),
    (4.3, 9.2),
];

// Symbols, in a square of 16. They are those of the launcher for the 3DS.
const SHIFT: [(f32, f32); 7] = [
    (8.0, 1.5),
    (15.0, 8.5),
    (11.0, 8.5),
    (11.0, 14.5),
    (5.0, 14.5),
    (5.0, 8.5),
    (1.0, 8.5),
];
const TAG: [(f32, f32); 5] = [
    (5.5, 2.5),
    (15.5, 2.5),
    (15.5, 13.5),
    (5.5, 13.5),
    (0.5, 8.0),
];
const CROSS: [(f32, f32); 12] = [
    (10.0, 6.9),
    (11.6, 5.3),
    (12.7, 6.4),
    (11.1, 8.0),
    (12.7, 9.6),
    (11.6, 10.7),
    (10.0, 9.1),
    (8.4, 10.7),
    (7.3, 9.6),
    (8.9, 8.0),
    (7.3, 6.4),
    (8.4, 5.3),
];
const ARROW: [(f32, f32); 3] = [(4.0, 8.0), (11.0, 3.5), (11.0, 12.5)];
/// Lightning, while the battery is charging.
const BOLT: [(f32, f32); 6] = [
    (10.5, 0.5),
    (3.0, 9.0),
    (7.3, 9.0),
    (5.5, 15.5),
    (13.0, 6.5),
    (8.7, 6.5),
];

/// Three round shapes on a flat bottom. Its color tells how sharing the saves goes.
fn cloud() -> Picture {
    const SIZE: (usize, usize) = (15, 10);
    /// Points in each direction, for every pixel.
    const FINE: usize = 8;
    let circles = [(3.5, 6.5, 3.5), (7.5, 4.0, 4.0), (11.75, 6.75, 3.25)];
    let is_inside = |x: f32, y: f32| {
        let is_round = |(cx, cy, r): (f32, f32, f32)| (x - cx).powi(2) + (y - cy).powi(2) < r * r;
        circles.into_iter().any(is_round) || (3.5..11.75).contains(&x) && (5.0..10.0).contains(&y)
    };
    let mut rgba = Vec::new();
    for y in 0..SIZE.1 {
        for x in 0..SIZE.0 {
            let points = (0..FINE * FINE).filter(|at| {
                let part = |n: usize| (n as f32 + 0.5) / FINE as f32;
                is_inside(x as f32 + part(at % FINE), y as f32 + part(at / FINE))
            });
            let alpha = points.count() * 255 / (FINE * FINE);
            rgba.extend([255, 255, 255, alpha as u8]);
        }
    }
    Picture {
        width: SIZE.0,
        height: SIZE.1,
        rgba,
    }
}

/// Four bits for each sample instead of 16, with little difference to the ear. The sound
/// hardware of the console decodes them by itself: IMA ADPCM, after the initial state.
fn adpcm(samples: impl Iterator<Item = i32>) -> Vec<u8> {
    const CHANGE: [i32; 8] = [-1, -1, -1, -1, 2, 4, 6, 8];
    // Each is about 1.1 times the one before.
    #[rustfmt::skip]
    const STEPS: [i32; 89] = [
        7, 8, 9, 10, 11, 12, 13, 14, 16, 17, 19, 21, 23, 25, 28, 31, 34, 37, 41, 45, 50, 55, 60,
        66, 73, 80, 88, 97, 107, 118, 130, 143, 157, 173, 190, 209, 230, 253, 279, 307, 337, 371,
        408, 449, 494, 544, 598, 658, 724, 796, 876, 963, 1060, 1166, 1282, 1411, 1552, 1707,
        1878, 2066, 2272, 2499, 2749, 3024, 3327, 3660, 4026, 4428, 4871, 5358, 5894, 6484, 7132,
        7845, 8630, 9493, 10442, 11487, 12635, 13899, 15289, 16818, 18500, 20350, 22385, 24623,
        27086, 29794, 32767,
    ];
    let (mut now, mut index) = (0, 0);
    let mut halves = Vec::new();
    for sample in samples {
        let step = STEPS[index as usize];
        let next = |half: i32| {
            let part = |bit, shift| if half & bit != 0 { step >> shift } else { 0 };
            let change = (step >> 3) + part(1, 2) + part(2, 1) + part(4, 0);
            let change = if half & 8 != 0 { -change } else { change };
            (now + change).clamp(-0x7FFF, 0x7FFF)
        };
        let best = (0..16).min_by_key(|half| (next(*half) - sample).abs());
        let best = best.expect("there are 16");
        now = next(best);
        index = (index + CHANGE[best as usize & 7]).clamp(0, 88);
        halves.push(best as u8);
    }
    // It begins from silence, with the smallest step.
    let mut bytes = vec![0; 4];
    bytes.extend(halves.chunks(2).map(|pair| pair[0] | pair[1] << 4));
    bytes
}
