//! The pictures of the interface, painted by `build.rs`, and those of the games.

use std::iter::once;
use std::sync::Arc;

use conchiglia_core::library::Game;
use conchiglia_core::nds::{ICON_SIZE, Language};
use conchiglia_core::sound::Sound;
use miniz_oxide::inflate::decompress_slice_iter_to_slice;

use super::canvas::{Color, Image, Levels, Pixels};
use crate::picture::Picture;
use crate::text::initials;

/// Bytes in a place where they can also be read as numbers.
#[repr(C, align(4))]
pub struct Aligned<T: ?Sized>(pub T);

/// A picture in the program.
pub struct Baked {
    width: i32,
    height: i32,
    pixels: &'static Aligned<[u8]>,
    levels: &'static [u8],
}

impl Baked {
    /// Nothing is copied.
    fn image(&self) -> Arc<Image> {
        // SAFETY: any two bytes are a number.
        let (before, pixels, after) = unsafe { self.pixels.0.align_to::<u16>() };
        assert!(before.is_empty() && after.is_empty(), "aligned");
        Arc::new(Image {
            width: self.width,
            height: self.height,
            pixels: Pixels::Borrowed(pixels),
            levels: Levels::Borrowed(self.levels),
        })
    }
}

/// A large picture in the program, compressed.
pub struct Packed {
    width: i32,
    height: i32,
    pixels: &'static [u8],
    /// None for those that cover everything.
    levels: &'static [u8],
}

impl Packed {
    fn image(&self) -> Arc<Image> {
        let count = (self.width * self.height) as usize;
        // Where they stay: with a copy on the way, they would need more memory
        // in one place than there may be.
        let mut pixels = vec![0_u16; count];
        // SAFETY: any two bytes are a number, and the console has the lower one first too.
        let (_, bytes, _) = unsafe { pixels.align_to_mut::<u8>() };
        unpack(self.pixels, bytes);
        let mut levels = vec![0; if self.levels.is_empty() { 0 } else { count }];
        if !levels.is_empty() {
            unpack(self.levels, &mut levels);
        }
        Arc::new(Image {
            width: self.width,
            height: self.height,
            pixels: Pixels::Owned(pixels),
            levels: Levels::Owned(levels),
        })
    }
}

fn unpack(packed: &[u8], place: &mut [u8]) {
    let len = decompress_slice_iter_to_slice(place, once(packed), true, false);
    assert_eq!(len, Ok(place.len()), "compressed by build.rs");
}

/// What `build.rs` has written.
pub mod baked {
    use super::{Aligned, Baked, Packed};
    use crate::ui::canvas::Mask;
    use crate::ui::font::Entry;

    include!(concat!(env!("OUT_DIR"), "/art.rs"));
}

/// A sound as the console plays it, and how many samples there are in a second.
pub fn samples(sound: Sound) -> (&'static Aligned<[u8]>, u16) {
    let samples = match sound {
        Sound::Hover | Sound::Arrive(_) | Sound::Move => baked::SOUND_MOVE,
        Sound::Click => baked::SOUND_CLICK,
        Sound::Close => baked::SOUND_CLOSE,
        Sound::Open => baked::SOUND_OPEN,
        Sound::Ready => baked::SOUND_READY,
        Sound::Error => baked::SOUND_ERROR,
        Sound::Play => baked::SOUND_PLAY,
    };
    (samples, baked::SOUND_RATE)
}

/// A picture with a shadow.
pub struct Piece {
    pub image: Arc<Image>,
    /// How much of it there is on every side.
    pub margin: i32,
}

pub struct Art {
    /// Behind everything, on both screens.
    pub paper: Arc<Image>,
    /// What is around a game.
    pub frame: Piece,
    /// The drawings of [`CONSOLES`](crate::consoles::CONSOLES).
    pub consoles: [Arc<Image>; 2],
    /// Stands in for missing icons.
    pub unknown: Arc<Image>,
    pub folder: Arc<Image>,
}

impl Art {
    pub fn new() -> Self {
        Self {
            paper: baked::PAPER.image(),
            frame: Piece {
                image: baked::FRAME.image(),
                margin: crate::pastel::SHADOW as i32,
            },
            consoles: [baked::DS.image(), baked::GBA.image()],
            unknown: baked::UNKNOWN.image(),
            folder: baked::FOLDER.image(),
        }
    }
}

impl Default for Art {
    fn default() -> Self {
        Self::new()
    }
}

/// Makes a picture ready to be drawn.
pub fn image(picture: &Picture) -> Image {
    let pixels = picture.rgba.as_chunks::<4>().0.iter();
    let part = |value: u8| (u16::from(value) * 31 + 127) / 255;
    let colors = pixels
        .map(|[red, green, blue, _]| 0x8000 | part(*blue) << 10 | part(*green) << 5 | part(*red));
    let levels = picture.rgba.iter().skip(3).step_by(4);
    let is_opaque = levels.clone().all(|alpha| *alpha == 255);
    let levels = levels.map(|alpha| ((u16::from(*alpha) * 32 + 127) / 255) as u8);
    Image {
        width: picture.width as i32,
        height: picture.height as i32,
        pixels: colors.collect(),
        levels: if is_opaque {
            Levels::default()
        } else {
            levels.collect()
        },
    }
}

/// What stands for a game among the others.
#[derive(Clone, Debug)]
pub enum Icon {
    /// 32 pixels wide and tall.
    Picture(Arc<Image>),
    /// The cover of a GBA game, as a square that is a little larger.
    Cover(Arc<Image>),
    /// GBA games have no picture, so without a cover they get a cartridge with their initials.
    Cartridge {
        initials: Arc<str>,
        /// From the left to the right.
        plastic: [Color; 2],
    },
    Missing,
}

const PLASTIC: [[Color; 2]; 6] = [
    [Color::rgb(255, 176, 128), Color::rgb(226, 96, 104)],
    [Color::rgb(104, 206, 196), Color::rgb(36, 128, 146)],
    [Color::rgb(176, 160, 255), Color::rgb(108, 88, 200)],
    [Color::rgb(132, 196, 255), Color::rgb(58, 112, 204)],
    [Color::rgb(164, 220, 132), Color::rgb(66, 146, 92)],
    [Color::rgb(255, 214, 122), Color::rgb(208, 136, 56)],
];

impl Icon {
    pub fn of(game: &Game) -> Self {
        if game.is_gba() {
            // Always the same for a game.
            let number = |sum: u32, byte: u8| sum.wrapping_mul(31).wrapping_add(byte.into());
            let number = game.key().bytes().fold(0, number);
            return Self::Cartridge {
                initials: initials(&game.title(Language::English)).into(),
                plastic: PLASTIC[number as usize % PLASTIC.len()],
            };
        }
        let Some(icon) = &game.info.icon else {
            return Self::Missing;
        };
        Self::Picture(Arc::new(image(&Picture {
            width: ICON_SIZE,
            height: ICON_SIZE,
            rgba: icon.to_rgba(),
        })))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pictures_keep_their_colors() {
        let picture = Picture {
            width: 2,
            height: 1,
            rgba: vec![255, 0, 0, 255, 0, 255, 0, 0],
        };
        let mixed = image(&picture);
        assert_eq!(mixed.pixels[..], [0x801F, 0x83E0]);
        assert_eq!(mixed.levels[..], [32, 0]);
        let opaque = Picture {
            width: 1,
            height: 1,
            rgba: vec![0, 0, 255, 255],
        };
        assert!(image(&opaque).levels.is_empty());
    }

    #[test]
    fn everything_painted_is_complete() {
        let art = Art::new();
        assert_eq!(art.paper.pixels.len(), 256 * 192);
        assert!(art.paper.levels.is_empty());
        let [ds, gba] = &art.consoles;
        for image in [&art.frame.image, ds, gba, &art.unknown, &art.folder] {
            let count = (image.width * image.height) as usize;
            assert_eq!(image.pixels.len(), count);
            assert!(image.levels.is_empty() || image.levels.len() == count);
            assert!(image.levels.iter().all(|level| *level <= 32));
        }
        for sound in [Sound::Move, Sound::Click, Sound::Play] {
            let (samples, _) = samples(sound);
            let (start, rest) = samples.0.split_at(4);
            assert!(rest.len().is_multiple_of(4) && start == [0; 4]);
            // Something loud enough to be heard.
            assert!(rest.iter().any(|two| two & 7 > 5));
        }
    }
}
