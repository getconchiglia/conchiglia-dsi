//! Stands in for the console on a computer, for the tests and for the pictures of the
//! interface.

use std::io;
use std::net::{SocketAddr, TcpStream};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard};
use std::thread::sleep;
use std::time::Duration;

use conchiglia_core::nds::Language;
use conchiglia_core::sound::Sound;

use super::{Battery, Input, System};
use crate::camera::{Lens, Size};
use crate::ui::canvas::{HEIGHT, WIDTH};

pub struct Desk {
    root: PathBuf,
    language: Language,
    now: u64,
    pub state: Mutex<State>,
}

/// What the program that takes the place of the launcher does to the card.
pub type Program = Box<dyn FnMut(&Path) + Send>;

/// What is in front of the camera, as pictures of each size.
pub type Scene = Arc<dyn Fn(Size) -> Vec<u16> + Send + Sync>;

struct Eye {
    scene: Scene,
    photo: Vec<u16>,
}

impl Lens for Eye {
    fn start(&mut self, size: Size) -> Result<(), String> {
        self.photo = (self.scene)(size);
        Ok(())
    }

    fn picture(&mut self) -> Option<&[u16]> {
        Some(&self.photo)
    }
}

/// What happens to it, and what it is told.
pub struct State {
    /// What the user is doing until this changes.
    pub input: Input,
    pub has_network: bool,
    pub covers: String,
    /// See [`System::updates`].
    pub updates: String,
    pub room: usize,
    pub sounds: Vec<Sound>,
    pub launched: Vec<PathBuf>,
    pub program: Option<Program>,
    /// `None` without a camera. If the scene has no pixels, it does not work.
    pub scene: Option<Scene>,
    pub screens: [Vec<u16>; 2],
    pub frames: usize,
}

impl Desk {
    /// `now` is what its clock always says.
    pub fn new(root: &Path, language: Language, now: u64) -> Self {
        let blank = || vec![0; (WIDTH * HEIGHT) as usize];
        Self {
            root: root.to_owned(),
            language,
            now,
            state: Mutex::new(State {
                input: Input {
                    battery: Battery {
                        level: 11,
                        is_charging: false,
                    },
                    ..Input::default()
                },
                has_network: true,
                covers: crate::boxart::SITE.to_owned(),
                updates: conchiglia_core::update::latest("conchiglia-dsi"),
                room: 32 << 20,
                sounds: Vec::new(),
                launched: Vec::new(),
                program: None,
                scene: None,
                screens: [blank(), blank()],
                frames: 0,
            }),
        }
    }

    pub fn state(&self) -> MutexGuard<'_, State> {
        self.state.lock().expect("no thread has failed")
    }
}

impl System for Desk {
    fn root(&self) -> &Path {
        &self.root
    }

    fn language(&self) -> Language {
        self.language
    }

    fn now(&self) -> u64 {
        self.now
    }

    fn input(&self) -> Input {
        self.state().input
    }

    fn show(&self, upper: Option<&[u16]>, lower: Option<&[u16]>) {
        let mut state = self.state();
        for (screen, pixels) in state.screens.iter_mut().zip([upper, lower]) {
            if let Some(pixels) = pixels {
                screen.copy_from_slice(pixels);
            }
        }
        state.frames += 1;
        drop(state);
        // Much faster than a console, but other threads get to work.
        sleep(Duration::from_micros(200));
    }

    fn covers(&self) -> String {
        self.state().covers.clone()
    }

    fn updates(&self) -> String {
        self.state().updates.clone()
    }

    fn play(&self, sound: Sound) {
        self.state().sounds.push(sound);
    }

    fn network(&self) -> bool {
        self.state().has_network
    }

    fn room(&self) -> usize {
        self.state().room
    }

    fn has_camera(&self) -> bool {
        self.state().scene.is_some()
    }

    fn camera(&self) -> Result<Box<dyn Lens>, String> {
        let scene = self.state().scene.clone();
        let scene = scene.filter(|scene| !scene(Size::Small).is_empty());
        let photo = Vec::new();
        let eye = scene.map(|scene| Box::new(Eye { scene, photo }) as Box<dyn Lens>);
        eye.ok_or_else(|| "0x780000".to_owned())
    }

    fn connect(&self, address: SocketAddr) -> io::Result<TcpStream> {
        TcpStream::connect_timeout(&address, Duration::from_secs(2))
    }

    /// Only for names that are short already, or nearly.
    fn short_name(&self, path: &Path) -> io::Result<String> {
        let part = |text: Option<&std::ffi::OsStr>, len| -> String {
            let text = text.unwrap_or_default().to_string_lossy().to_uppercase();
            text.chars()
                .filter(char::is_ascii_alphanumeric)
                .take(len)
                .collect()
        };
        path.symlink_metadata()?;
        let (stem, extension) = (part(path.file_stem(), 8), part(path.extension(), 3));
        Ok(match &*extension {
            "" => stem,
            extension => format!("{stem}.{extension}"),
        })
    }

    fn launch(&self, program: &Path) -> io::Error {
        let mut state = self.state();
        state.launched.push(program.to_owned());
        if let Some(run) = &mut state.program {
            run(&self.root);
        }
        io::ErrorKind::Unsupported.into()
    }
}
