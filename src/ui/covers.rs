//! Reads the covers on the card, while the interface keeps moving.

use std::fs::{self, File};
use std::io::{self, BufReader};
use std::path::{Path, PathBuf};
use std::sync::mpsc::{self, Receiver, Sender};
use std::thread;

use conchiglia_core::library::Game;
use conchiglia_core::store::{modified, write_atomic};

use super::art;
use super::canvas::{Image, Levels};
use crate::config::{cover_file, small_cover_file};
use crate::picture::Picture;

/// The longer side on the screen.
pub const SIDE: usize = 96;

/// How much of a cover is wanted.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Size {
    /// All of it, as large as it is shown.
    Whole,
    /// The middle, as a square with this side, for the grid.
    Square(i32),
}

struct Request {
    /// [`Game::key`]
    game: String,
    size: Size,
    /// The picture and its small copy.
    files: (PathBuf, PathBuf),
}

pub struct Answer {
    /// [`Game::key`]
    pub game: String,
    pub size: Size,
    /// `None` if the game has no cover.
    pub image: Option<Image>,
}

pub struct CoverReader {
    root: PathBuf,
    /// `None` if there is no memory for the thread.
    wanted: Option<Sender<Request>>,
    read: Receiver<Answer>,
    /// Only one at a time, so that old requests do not pile up.
    is_busy: bool,
}

impl CoverReader {
    pub fn new(root: &Path) -> Self {
        let (wanted, requests) = mpsc::channel::<Request>();
        let (answers, read) = mpsc::channel();
        let thread = thread::Builder::new().stack_size(48 * 1024).spawn(move || {
            for Request { game, size, files } in requests {
                let cover = read_cover(&files.0, &files.1).ok();
                let image = cover.map(|cover| match size {
                    Size::Whole => cover,
                    Size::Square(side) => square(&cover, side),
                });
                if answers.send(Answer { game, size, image }).is_err() {
                    break;
                }
            }
        });
        Self {
            root: root.to_owned(),
            wanted: thread.is_ok().then_some(wanted),
            read,
            is_busy: false,
        }
    }

    /// Asks for the cover of a game. While another one is being read it does nothing: ask
    /// again later. Returns whether there will be an answer.
    pub fn ask(&mut self, game: &Game, size: Size) -> bool {
        let files = cover_file(&self.root, game).zip(small_cover_file(&self.root, game));
        if let Some((wanted, files)) = self.wanted.as_ref().zip(files)
            && !self.is_busy
        {
            let game = game.key();
            self.is_busy = wanted.send(Request { game, size, files }).is_ok();
            return self.is_busy;
        }
        false
    }

    pub fn is_busy(&self) -> bool {
        self.is_busy
    }

    /// What was asked for.
    pub fn answer(&mut self) -> Option<Answer> {
        let answer = self.read.try_recv().ok()?;
        self.is_busy = false;
        Some(answer)
    }
}

/// The middle of a picture, shrunk by averaging what each pixel covers.
fn square(image: &Image, side: i32) -> Image {
    /// Parts of a pixel.
    const FINE: i32 = 16;
    let from = image.width.min(image.height);
    let corner = [image.width, image.height].map(|length| (length - from) / 2);
    let mut pixels = Vec::with_capacity((side * side) as usize);
    // For each pixel of a row or a column, the first one that it covers, and how much of that
    // and of the following ones.
    let covered: Vec<(i32, Vec<u32>)> = (0..side)
        .map(|at| {
            let [start, end] = [at, at + 1].map(|at| at * from * FINE / side);
            let end = end.max(start + 1);
            let last = (end - 1) / FINE;
            let parts = (start / FINE..=last).map(|pixel| {
                let (left, right) = (pixel * FINE, (pixel + 1) * FINE);
                (end.min(right) - start.max(left)) as u32
            });
            (start / FINE, parts.collect())
        })
        .collect();
    for (top, down) in &covered {
        for (left, across) in &covered {
            let (mut sums, mut total) = ([0; 3], 0);
            for (y, down) in (corner[1] + top..).zip(down) {
                for (x, across) in (corner[0] + left..).zip(across) {
                    let at = (y * image.width + x) as usize;
                    // What is behind is as light as the tile.
                    let level = image.levels.get(at).copied().unwrap_or(32);
                    let (color, part) = (u32::from(image.pixels[at]), down * across);
                    for (sum, shift) in sums.iter_mut().zip([0, 5, 10]) {
                        let light = (color >> shift & 31) * u32::from(level);
                        *sum += part * (light + 28 * (32 - u32::from(level)));
                    }
                    total += part * 32;
                }
            }
            let [red, green, blue] = sums.map(|sum| ((sum + total / 2) / total) as u16);
            pixels.push(0x8000 | blue << 10 | green << 5 | red);
        }
    }
    Image {
        width: side,
        height: side,
        pixels: pixels.into(),
        levels: Levels::default(),
    }
}

/// Reads the small copy, or makes it first.
pub fn read_cover(file: &Path, small: &Path) -> io::Result<Image> {
    let stamp = [fs::metadata(file)?.len(), modified(file)];
    if let Some(image) = fs::read(small).ok().and_then(|copy| unpack(&copy, stamp)) {
        return Ok(image);
    }
    let picture = Picture::from_png_small(BufReader::new(File::open(file)?), SIDE)?;
    let image = art::image(&picture);
    // Without it, the next time only takes longer.
    let _ = write_atomic(small, &pack(&image, stamp));
    Ok(image)
}

const MAGIC: [u8; 4] = *b"CVR1";
const HEAD: usize = 4 + 16 + 2;

/// The size and the date of the original, then the picture.
fn pack(image: &Image, stamp: [u64; 2]) -> Vec<u8> {
    let mut copy = MAGIC.to_vec();
    copy.extend(stamp.map(u64::to_le_bytes).as_flattened());
    copy.extend([image.width as u8, image.height as u8]);
    copy.extend(image.pixels.iter().flat_map(|pixel| pixel.to_le_bytes()));
    copy.extend(&image.levels[..]);
    copy
}

/// `None` if it is of another picture, or damaged.
fn unpack(copy: &[u8], stamp: [u64; 2]) -> Option<Image> {
    let (head, rest) = copy.split_at_checked(HEAD)?;
    let (width, height) = (usize::from(head[20]), usize::from(head[21]));
    let count = width * height;
    if head[..4] != MAGIC
        || head[4..20] != *stamp.map(u64::to_le_bytes).as_flattened()
        || count == 0
        || width.max(height) > SIDE
        || ![count * 2, count * 3].contains(&rest.len())
    {
        return None;
    }
    let (pixels, levels) = rest.split_at(count * 2);
    let pixels = pixels.as_chunks().0.iter().copied().map(u16::from_le_bytes);
    Some(Image {
        width: width as i32,
        height: height as i32,
        pixels: pixels.collect(),
        levels: Levels::Owned(levels.iter().map(|level| (*level).min(32)).collect()),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::thread::sleep;
    use std::time::Duration;

    use conchiglia_core::nds::synthetic_rom;

    fn png(width: u32, height: u32, color: [u8; 4]) -> Vec<u8> {
        let mut file = Vec::new();
        let mut encoder = png::Encoder::new(&mut file, width, height);
        encoder.set_color(png::ColorType::Rgba);
        let mut writer = encoder.write_header().unwrap();
        let pixels = color.repeat((width * height) as usize);
        writer.write_image_data(&pixels).unwrap();
        writer.finish().unwrap();
        file
    }

    #[test]
    fn covers_are_read_once() {
        let card = tempfile::tempdir().unwrap();
        let rom = card.path().join("a.nds");
        fs::write(&rom, synthetic_rom("T", "ABCE", "A", 0)).unwrap();
        let game = Game::load(rom).unwrap();
        let file = cover_file(card.path(), &game).unwrap();
        fs::create_dir_all(file.parent().unwrap()).unwrap();
        fs::write(&file, png(400, 200, [255, 0, 0, 255])).unwrap();

        let mut reader = CoverReader::new(card.path());
        let mut read = |game: &Game| {
            assert!(reader.ask(game, Size::Whole));
            assert!(!reader.ask(game, Size::Whole), "busy");
            loop {
                if let Some(answer) = reader.answer() {
                    assert_eq!((answer.game, answer.size), (game.key(), Size::Whole));
                    break answer.image;
                }
                sleep(Duration::from_millis(1));
            }
        };
        let image = read(&game).unwrap();
        assert_eq!((image.width, image.height), (96, 48));
        assert!(image.pixels.iter().all(|pixel| *pixel == 0x801F));
        assert!(image.levels.is_empty());

        // From now on from the small copy, unless the picture changes.
        let small = small_cover_file(card.path(), &game).unwrap();
        let mut copy = fs::read(&small).unwrap();
        copy[HEAD] = 0;
        fs::write(&small, &copy).unwrap();
        assert_eq!(read(&game).unwrap().pixels[0], 0x8000);
        fs::write(&file, png(30, 60, [0, 0, 255, 128])).unwrap();
        let image = read(&game).unwrap();
        assert_eq!((image.width, image.height), (30, 60));
        assert_eq!((image.pixels[9], image.levels[9]), (0xFC00, 16));
        fs::write(&small, "damaged").unwrap();
        assert_eq!(read(&game).unwrap().width, 30);
        fs::remove_file(&file).unwrap();
        assert!(read(&game).is_none());
    }

    #[test]
    fn squares_are_the_middle() {
        // Red, green and blue columns, with twice as much on the sides.
        let colors = [0x801F, 0x83E0, 0xFC00].map(|color| [color; 2]);
        let row = [&[0x8000; 3][..], colors.as_flattened(), &[0x8000; 3]].concat();
        let image = Image {
            width: 12,
            height: 6,
            pixels: row.repeat(6).into(),
            levels: Levels::default(),
        };
        let small = square(&image, 3);
        assert_eq!((small.width, small.height), (3, 3));
        assert_eq!(small.pixels[..3], [0x801F, 0x83E0, 0xFC00]);
        assert_eq!(small.pixels[6..], small.pixels[..3]);
        // One pixel covers one and a half of them.
        let small = square(&image, 4);
        assert_eq!(small.pixels[0], 0x801F);
        assert_eq!(small.pixels[1], 0x8000 | 21 << 5 | 10);
        // Smaller ones are enlarged.
        assert_eq!(square(&image, 36).pixels[35], 0xFC00);
    }
}
