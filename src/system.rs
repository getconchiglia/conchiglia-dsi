//! What only the console provides. Tests have an implementation of their own.

#[cfg(not(target_os = "horizon"))]
pub mod desk;
#[cfg(feature = "console")]
pub mod dsi;

use std::io;
use std::net::{SocketAddr, TcpStream};
use std::path::Path;
use std::time::SystemTime;

use conchiglia_core::library::unix_seconds;
use conchiglia_core::nds::Language;
use conchiglia_core::sound::Sound;

use crate::camera::Lens;

/// The buttons in [`Input::held`] and [`Input::pressed`].
pub mod key {
    pub const A: u32 = 1;
    pub const B: u32 = 1 << 1;
    pub const SELECT: u32 = 1 << 2;
    pub const START: u32 = 1 << 3;
    pub const RIGHT: u32 = 1 << 4;
    pub const LEFT: u32 = 1 << 5;
    pub const UP: u32 = 1 << 6;
    pub const DOWN: u32 = 1 << 7;
    pub const R: u32 = 1 << 8;
    pub const L: u32 = 1 << 9;
    pub const X: u32 = 1 << 10;
    pub const Y: u32 = 1 << 11;
}

/// The charge of the battery, from 0 to 15.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Battery {
    pub level: u8,
    pub is_charging: bool,
}

/// What the user is doing.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Input {
    pub held: u32,
    /// Only since the last time.
    pub pressed: u32,
    /// Where the stylus touches the lower screen.
    pub stylus: Option<(i32, i32)>,
    pub battery: Battery,
    /// The power button was pressed: there is less than a second left.
    pub is_closing: bool,
}

/// All but [`Self::input`] and [`Self::show`] may be called by any thread.
pub trait System: Sync {
    /// `sd:/` on the console, a temporary folder in tests.
    fn root(&self) -> &Path;
    fn language(&self) -> Language;
    /// Local time, in seconds since 1970.
    fn now(&self) -> u64 {
        unix_seconds(SystemTime::now())
    }
    fn input(&self) -> Input;
    /// Waits for the next frame, and shows these on the upper and the lower screen. `None`
    /// leaves what is there.
    fn show(&self, upper: Option<&[u16]>, lower: Option<&[u16]>);
    fn play(&self, sound: Sound);
    /// Connects to the network set up in the console. It takes several seconds the first time.
    fn network(&self) -> bool;
    /// How much memory can be had at once, more or less.
    fn room(&self) -> usize {
        let is_free = |len: &usize| {
            let mut memory = Vec::<u8>::new();
            let result = memory.try_reserve_exact(*len);
            // Or the compiler leaves it out, since nobody uses it.
            std::hint::black_box(&mut memory);
            result.is_ok()
        };
        let mut sizes = (0..12).map(|half| (32 << 20) >> half);
        sizes.find(is_free).unwrap_or(0)
    }
    /// Whether [`Self::camera`] is worth a try.
    fn has_camera(&self) -> bool;
    /// Turns the outer camera on, which takes about a second. The error is only a number, for
    /// whoever has to find out more.
    fn camera(&self) -> Result<Box<dyn Lens>, String>;
    /// Gives up after some seconds.
    fn connect(&self, address: SocketAddr) -> io::Result<TcpStream>;
    /// Where the covers of GBA games are: see [`crate::boxart`].
    fn covers(&self) -> String {
        crate::boxart::SITE.to_owned()
    }
    /// Where to ask for new versions of the launcher.
    fn updates(&self) -> String {
        conchiglia_core::update::latest("conchiglia-dsi")
    }
    /// The short name that the card also has for a file, in capital letters.
    fn short_name(&self, path: &Path) -> io::Result<String>;
    /// Does not return on the console, unless it fails. The error is
    /// [`Unsupported`](io::ErrorKind::Unsupported) without the DSi mode, which it needs.
    fn launch(&self, program: &Path) -> io::Error;
}
