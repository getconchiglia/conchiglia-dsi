//! The pictures of the outer camera, one after the other, and the codes in them.
//!
//! The camera is tried in two ways. Small pictures come first, until it has got used to the
//! light. Then come large ones, where a code can be read from further away. If those do not
//! arrive, the small ones go on.

use std::sync::mpsc::{self, Receiver, Sender};
use std::thread;

use crate::qr;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Size {
    /// As large as a screen, with its colors.
    Small,
    /// 640 x 480: see [`qr`].
    Large,
}

impl Size {
    pub fn pixels(self) -> (usize, usize) {
        match self {
            Size::Small => (256, 192),
            Size::Large => (640, 480),
        }
    }
}

/// The outer camera of a console. Dropping it turns the camera off.
pub trait Lens: Send {
    /// Asks for one picture, which arrives by itself.
    fn start(&mut self, size: Size) -> Result<(), String>;
    /// The one that was asked for, if it is complete.
    fn picture(&mut self) -> Option<&[u16]>;
}

pub struct Photo<'a> {
    pub size: Size,
    pub pixels: &'a [u16],
}

/// How many small pictures come before the large ones.
const SMALL_ONES: usize = 12;
/// How many frames to wait after a picture. The search for a code only goes on while the
/// interface has nothing to draw.
const PAUSE: usize = 3;
/// How many times to look for a picture before giving it up. That is once in a frame.
const PATIENCE: usize = 90;
/// How many can stay away in a row.
const MISSING: usize = 3;

pub struct Camera {
    lens: Box<dyn Lens>,
    size: Size,
    is_coming: bool,
    /// How many times it was looked for.
    waited: usize,
    /// How many frames are left of [`PAUSE`].
    pause: usize,
    arrived: usize,
    /// In a row.
    missing: usize,
    has_large: bool,
}

impl Camera {
    pub fn new(lens: Box<dyn Lens>) -> Self {
        Self {
            lens,
            size: Size::Small,
            is_coming: false,
            waited: 0,
            pause: 0,
            arrived: 0,
            missing: 0,
            has_large: true,
        }
    }

    /// The next picture, if it is there. Call it once in a frame.
    pub fn look(&mut self) -> Result<Option<Photo<'_>>, String> {
        if self.pause > 0 {
            self.pause -= 1;
            return Ok(None);
        }
        if !self.is_coming {
            let is_ready = self.has_large && self.arrived >= SMALL_ONES;
            self.size = if is_ready { Size::Large } else { Size::Small };
            if let Err(error) = self.lens.start(self.size) {
                if self.size == Size::Small {
                    return Err(error);
                }
                self.has_large = false;
                return Ok(None);
            }
            (self.is_coming, self.waited) = (true, 0);
            return Ok(None);
        }
        self.waited += 1;
        let Some(pixels) = self.lens.picture() else {
            if self.waited < PATIENCE {
                return Ok(None);
            }
            self.is_coming = false;
            self.missing += 1;
            if self.missing == MISSING {
                self.missing = 0;
                if self.size == Size::Small {
                    return Err("0x4".to_owned());
                }
                self.has_large = false;
            }
            return Ok(None);
        };
        self.is_coming = false;
        self.pause = PAUSE;
        self.missing = 0;
        self.arrived += 1;
        Ok(Some(Photo {
            size: self.size,
            pixels,
        }))
    }
}

/// Looks for codes in the background, since that takes longer than a frame.
pub struct CodeReader {
    /// `None` if there is no memory for the thread.
    photos: Option<Sender<(Size, Vec<u8>, usize)>>,
    texts: Receiver<Option<String>>,
    is_busy: bool,
    /// How many photos it has got.
    asked: usize,
}

impl CodeReader {
    pub fn new() -> Self {
        let (photos, requests) = mpsc::channel::<(Size, Vec<u8>, usize)>();
        let (answers, texts) = mpsc::channel();
        // The library keeps what it reads on the stack.
        let thread = thread::Builder::new()
            .stack_size(128 * 1024)
            .spawn(move || {
                for (size, light, attempt) in requests {
                    if answers.send(qr::read(size, light, attempt)).is_err() {
                        break;
                    }
                }
            });
        Self {
            photos: thread.is_ok().then_some(photos),
            texts,
            is_busy: false,
            asked: 0,
        }
    }

    /// Skips the photo while another one is being read.
    pub fn ask(&mut self, photo: &Photo) {
        if let Some(photos) = self.photos.as_ref().filter(|_| !self.is_busy) {
            let request = (photo.size, qr::light(photo), self.asked);
            self.is_busy = photos.send(request).is_ok();
            self.asked += 1;
        }
    }

    /// The text of the last code, once.
    pub fn answer(&mut self) -> Option<String> {
        let answer = self.texts.try_recv().ok()?;
        self.is_busy = false;
        answer
    }
}

impl Default for CodeReader {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use std::sync::{Arc, Mutex};

    use super::*;

    /// What happens to the pictures of each size.
    struct Fake {
        small: Fate,
        large: Fate,
        asked: Arc<Mutex<Vec<Size>>>,
        pixels: Vec<u16>,
    }

    #[derive(Clone, Copy, PartialEq)]
    enum Fate {
        Good,
        Never,
        Refused,
    }

    impl Fake {
        fn fate(&self) -> Fate {
            match self.asked.lock().unwrap().last() {
                Some(Size::Large) => self.large,
                _ => self.small,
            }
        }
    }

    impl Lens for Fake {
        fn start(&mut self, size: Size) -> Result<(), String> {
            self.asked.lock().unwrap().push(size);
            let (width, height) = size.pixels();
            self.pixels.resize(width * height, 0);
            match self.fate() {
                Fate::Refused => Err("0x780018".to_owned()),
                _ => Ok(()),
            }
        }

        fn picture(&mut self) -> Option<&[u16]> {
            (self.fate() == Fate::Good).then_some(&*self.pixels)
        }
    }

    /// The sizes that arrive in so many frames, or why nothing does any more.
    fn look(small: Fate, large: Fate, frames: usize) -> Result<Vec<Size>, String> {
        let asked = Arc::default();
        let mut camera = Camera::new(Box::new(Fake {
            small,
            large,
            asked,
            pixels: Vec::new(),
        }));
        let mut seen = Vec::new();
        for _ in 0..frames {
            if let Some(photo) = camera.look()? {
                let (width, height) = photo.size.pixels();
                assert_eq!(photo.pixels.len(), width * height);
                seen.push(photo.size);
            }
        }
        Ok(seen)
    }

    #[test]
    fn large_pictures_come_after_some_small_ones() {
        let seen = look(Fate::Good, Fate::Good, 100 * (2 + PAUSE)).unwrap();
        assert_eq!(seen.len(), 100);
        let (small, large) = seen.split_at(SMALL_ONES);
        assert!(small.iter().all(|size| *size == Size::Small));
        assert!(large.iter().all(|size| *size == Size::Large));
    }

    #[test]
    fn small_pictures_go_on_without_the_large_ones() {
        for large in [Fate::Never, Fate::Refused] {
            let seen = look(Fate::Good, large, 1000).unwrap();
            assert!(seen.len() > 100 && !seen.contains(&Size::Large));
        }
    }

    #[test]
    fn a_camera_without_pictures_is_given_up() {
        for small in [Fate::Never, Fate::Refused] {
            // That takes five seconds at most.
            assert!(look(small, Fate::Good, 300).is_err());
        }
    }
}
