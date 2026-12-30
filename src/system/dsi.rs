//! The console itself: see `runtime/arm9.c`.

use std::ffi::{CStr, CString, c_char};
use std::io::{self, ErrorKind};
use std::net::{SocketAddr, TcpStream};
use std::path::Path;
use std::ptr::null;
use std::slice;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc;
use std::thread;
use std::time::Duration;

use conchiglia_core::nds::Language;
use conchiglia_core::sound::Sound;

use super::{Battery, Input, System};
use crate::autoload;
use crate::camera::{Lens, Size};
use crate::config::renew_seed;
use crate::ui::art;
use crate::ui::canvas::{HEIGHT, WIDTH};

/// How long a server may take to answer at all.
const PATIENCE: Duration = Duration::from_secs(8);
const TOUCH: u32 = 1 << 12;

#[repr(C)]
#[derive(Default)]
struct RawInput {
    held: u32,
    pressed: u32,
    repeated: u32,
    x: u16,
    y: u16,
    battery: u8,
    is_closing: bool,
}

unsafe extern "C" {
    fn runtime_start() -> bool;
    fn runtime_screens();
    fn runtime_show(top: *const u16, bottom: *const u16);
    fn runtime_input(out: *mut RawInput);
    fn runtime_language() -> i32;
    fn runtime_sound(samples: *const u8, size: u32, rate: u16);
    fn runtime_network() -> bool;
    fn runtime_entropy(data: *const u8, len: usize);
    fn getrandom(out: *mut u8, len: usize, flags: u32) -> isize;
    fn runtime_launch(block: *const u8) -> bool;
    fn runtime_short_name(path: *const c_char, out: *mut c_char) -> bool;
    fn runtime_raise_priority();
    fn runtime_has_camera() -> bool;
    fn runtime_camera_open() -> u32;
    fn runtime_camera_start(size: u8) -> u32;
    fn runtime_camera_photo() -> *const u16;
    fn runtime_camera_close();
}

/// The camera, as long as it is on: see `runtime/camera9.c`.
struct Outer {
    size: Size,
}

impl Lens for Outer {
    fn start(&mut self, size: Size) -> Result<(), String> {
        self.size = size;
        // The numbers are those of `runtime/camera.h`.
        let number = match size {
            Size::Small => 1,
            Size::Large => 2,
        };
        // SAFETY: it is on.
        match unsafe { runtime_camera_start(number) } {
            0 => Ok(()),
            failure => Err(format!("{failure:#x}")),
        }
    }

    fn picture(&mut self) -> Option<&[u16]> {
        // SAFETY: it is on.
        let photo = unsafe { runtime_camera_photo() };
        let (width, height) = self.size.pixels();
        // SAFETY: there are as many pixels as were asked for. They stay as they are until the
        // next `start`, which the borrow prevents.
        (!photo.is_null()).then(|| unsafe { slice::from_raw_parts(photo, width * height) })
    }
}

impl Drop for Outer {
    fn drop(&mut self) {
        // SAFETY: it is on.
        unsafe { runtime_camera_close() };
    }
}

pub struct Dsi {
    root: &'static Path,
    language: Language,
    is_connected: AtomicBool,
}

impl Dsi {
    /// Call it once, from the thread that draws.
    pub fn new() -> Self {
        // SAFETY: called once, before the others.
        let language = unsafe {
            runtime_start();
            runtime_raise_priority();
            runtime_language()
        };
        // Emulators have the card in another place.
        let root = ["sd:/", "fat:/"].map(Path::new);
        let root = root.into_iter().find(|root| root.is_dir());
        Self {
            root: root.unwrap_or(Path::new("sd:/")),
            language: match language {
                2 => Language::French,
                3 => Language::German,
                4 => Language::Italian,
                5 => Language::Spanish,
                _ => Language::English,
            },
            is_connected: AtomicBool::new(false),
        }
    }

    /// Turns the screens on. Not before that, so that a game which restarts shows nothing of
    /// ours.
    pub fn light(&self) {
        // SAFETY: called once, after `runtime_start`.
        unsafe { runtime_screens() };
    }
}

impl Default for Dsi {
    fn default() -> Self {
        Self::new()
    }
}

fn c_path(path: &Path) -> io::Result<CString> {
    let bytes = path.as_os_str().as_encoded_bytes();
    CString::new(bytes).map_err(|_| ErrorKind::InvalidInput.into())
}

impl System for Dsi {
    fn root(&self) -> &Path {
        self.root
    }

    fn language(&self) -> Language {
        self.language
    }

    fn input(&self) -> Input {
        let mut raw = RawInput::default();
        // SAFETY: the structure is the same on both sides.
        unsafe { runtime_input(&mut raw) };
        let is_touching = raw.held & TOUCH != 0;
        Input {
            held: raw.held,
            pressed: raw.pressed,
            stylus: is_touching.then(|| (raw.x.into(), raw.y.into())),
            battery: Battery {
                level: raw.battery & 15,
                is_charging: raw.battery & 0x80 != 0,
            },
            is_closing: raw.is_closing,
        }
    }

    fn show(&self, upper: Option<&[u16]>, lower: Option<&[u16]>) {
        let pointer = |pixels: Option<&[u16]>| {
            pixels.map_or(null(), |pixels| {
                assert_eq!(pixels.len(), (WIDTH * HEIGHT) as usize);
                pixels.as_ptr()
            })
        };
        // SAFETY: they have the size of a screen, and those of a canvas are aligned.
        unsafe { runtime_show(pointer(upper), pointer(lower)) };
    }

    fn play(&self, sound: Sound) {
        let (samples, rate) = art::samples(sound);
        // SAFETY: they are aligned, and there forever.
        unsafe { runtime_sound(samples.0.as_ptr(), samples.0.len() as u32, rate) };
    }

    fn network(&self) -> bool {
        if !self.is_connected.load(Ordering::Relaxed) {
            renew_seed(
                self.root,
                // SAFETY: the pointer and the length are those of the slice.
                |kept| unsafe { runtime_entropy(kept.as_ptr(), kept.len()) },
                // SAFETY: the same. It never fails.
                |next| unsafe {
                    getrandom(next.as_mut_ptr(), next.len(), 0);
                },
            );
            // SAFETY: a plain call. Only one thread at a time needs the network.
            let is_connected = unsafe { runtime_network() };
            self.is_connected.store(is_connected, Ordering::Relaxed);
        }
        self.is_connected.load(Ordering::Relaxed)
    }

    fn has_camera(&self) -> bool {
        // SAFETY: a plain call.
        unsafe { runtime_has_camera() }
    }

    fn camera(&self) -> Result<Box<dyn Lens>, String> {
        // SAFETY: only the interface asks, and not again before it has dropped the last one.
        match unsafe { runtime_camera_open() } {
            0 => Ok(Box::new(Outer { size: Size::Small })),
            failure => Err(format!("{failure:#x}")),
        }
    }

    fn connect(&self, address: SocketAddr) -> io::Result<TcpStream> {
        let (sender, receiver) = mpsc::channel();
        // It ends by itself later, if nobody waits for it any more.
        thread::Builder::new()
            .stack_size(16 * 1024)
            .spawn(move || {
                let _ = sender.send(TcpStream::connect(address));
            })?;
        let answer = receiver.recv_timeout(PATIENCE);
        answer.unwrap_or_else(|_| Err(ErrorKind::TimedOut.into()))
    }

    fn short_name(&self, path: &Path) -> io::Result<String> {
        let (path, mut name) = (c_path(path)?, [0; 13]);
        // SAFETY: there is room for the longest name and its end.
        if !unsafe { runtime_short_name(path.as_ptr(), name.as_mut_ptr()) } {
            return Err(io::Error::last_os_error());
        }
        // SAFETY: the function has written one.
        let name = unsafe { CStr::from_ptr(name.as_ptr()) };
        Ok(name.to_string_lossy().into_owned())
    }

    fn launch(&self, program: &Path) -> io::Error {
        let path = autoload::path(self.root, program, |path| self.short_name(path));
        match path.and_then(|path| autoload::block(&path)) {
            Ok(block) => {
                // SAFETY: the block has the right size. This only returns if there is no
                // DSi mode.
                unsafe { runtime_launch(block.as_ptr()) };
                ErrorKind::Unsupported.into()
            }
            Err(error) => error,
        }
    }
}
