//! Goes through the complete program with recorded inputs: see `docs/TESTING.md`.
//!
//! On a computer it prints what the screens should be, and leaves a card for the emulator in
//! the folder it is given. On the console it prints what they are, and how long things take.

use std::io::{self, Read};
use std::net::{SocketAddr, TcpStream};
use std::path::Path;
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread;
use std::time::{Duration, Instant};

use conchiglia_core::nds::Language;
use conchiglia_core::sound::Sound;
use conchiglia_dsi::bootstrap::LAUNCHER;
use conchiglia_dsi::camera::Lens;
use conchiglia_dsi::system::{Battery, Input, System, key};
use conchiglia_dsi::ui::{App, Flow};
use conchiglia_dsi::{config, update};

/// The clock always says this: Thursday, 24 December 2026, 18:30.
const NOW: u64 = 1_798_137_000;

/// Where nds-bootstrap finds the cheats of the game it starts.
const CHEATS: &str = "_nds/nds-bootstrap/cheatData.bin";

/// The middles of the round buttons.
const DS: i32 = 18;
const GBA: i32 = 43;
const ORDER: i32 = 76;
const SLOTS: i32 = 126;
const CODES: i32 = 151;

/// The start of a FNV-1a checksum.
const FNV: u32 = 0x811C_9DC5;

fn add<T: Copy + Into<u32>>(sum: u32, values: &[T]) -> u32 {
    let mix = |sum: u32, value: &T| (sum ^ (*value).into()).wrapping_mul(0x0100_0193);
    values.iter().fold(sum, mix)
}

/// The length and the checksum of a file. A whole save does not fit in memory here.
fn sum_of_file(path: &Path) -> std::io::Result<(usize, u32)> {
    let mut file = std::fs::File::open(path)?;
    let (mut len, mut sum, mut piece) = (0, FNV, [0; 4096]);
    loop {
        match file.read(&mut piece)? {
            0 => return Ok((len, sum)),
            n => (len, sum) = (len + n, add(sum, &piece[..n])),
        }
    }
}

fn check(root: &Path, file: &str) {
    match sum_of_file(&root.join(file)) {
        Ok((len, sum)) => println!("@@ check {file} {len} {sum:08x}"),
        Err(error) => println!("@@ check {file} {:?}", error.kind()),
    }
}

/// Passes everything on, but what the user does is recorded.
struct Tour<'a> {
    system: &'a dyn System,
    input: Mutex<Input>,
    /// The checksums of what is on the screens.
    screens: Mutex<[u32; 2]>,
    /// Nothing is shown, which would wait for the next frame.
    is_measuring: AtomicBool,
}

impl System for Tour<'_> {
    fn root(&self) -> &Path {
        self.system.root()
    }

    fn language(&self) -> Language {
        Language::Italian
    }

    fn now(&self) -> u64 {
        NOW
    }

    fn input(&self) -> Input {
        *self.input.lock().unwrap()
    }

    fn show(&self, upper: Option<&[u16]>, lower: Option<&[u16]>) {
        if self.is_measuring.load(Ordering::Relaxed) {
            return;
        }
        self.system.show(upper, lower);
        let mut screens = self.screens.lock().unwrap();
        for (sum, pixels) in screens.iter_mut().zip([upper, lower]) {
            if let Some(pixels) = pixels {
                *sum = add(FNV, pixels);
            }
        }
    }

    fn play(&self, sound: Sound) {
        self.system.play(sound);
    }

    fn network(&self) -> bool {
        self.system.network()
    }

    /// Emulators have none, and what it sees is never the same.
    fn has_camera(&self) -> bool {
        false
    }

    fn camera(&self) -> Result<Box<dyn Lens>, String> {
        Err("0x1".to_owned())
    }

    /// Too little to recognize GBA games, as it is in the emulator.
    fn room(&self) -> usize {
        self.system.room().min(1 << 18)
    }

    fn connect(&self, address: SocketAddr) -> io::Result<TcpStream> {
        self.system.connect(address)
    }

    fn short_name(&self, path: &Path) -> io::Result<String> {
        self.system.short_name(path)
    }

    fn launch(&self, program: &Path) -> io::Error {
        let error = self.system.launch(program);
        let program = program.strip_prefix(self.root()).unwrap_or(program);
        println!("@@ launch {} {:?}", program.display(), error.kind());
        error
    }
}

struct Guide<'a> {
    app: App<'a>,
    tour: &'a Tour<'a>,
}

impl Guide<'_> {
    fn frame(&mut self, held: u32, pressed: u32, stylus: Option<(i32, i32)>) {
        let mut input = self.tour.input.lock().unwrap();
        (input.held, input.pressed, input.stylus) = (held, pressed, stylus);
        let now = *input;
        drop(input);
        if self.app.step(&now) == Flow::Quit {
            println!("@@ FAIL it has quit");
        }
    }

    fn rest(&mut self, frames: usize) {
        (0..frames).for_each(|_| self.frame(0, 0, None));
    }

    /// They come from another thread, one at a time.
    fn await_covers(&mut self) {
        for _ in 0..500 {
            self.rest(20);
            if !self.app.awaits_covers() {
                return;
            }
        }
        println!("@@ FAIL the covers do not come");
    }

    fn press(&mut self, keys: &[u32]) {
        for key in keys {
            self.frame(*key, *key, None);
            self.frame(0, 0, None);
        }
    }

    /// Uses one of the round buttons with the stylus.
    fn tool(&mut self, middle: i32) {
        self.frame(0, 0, Some((middle, 11)));
        self.frame(0, 0, None);
    }

    /// Everything that moves has arrived.
    fn shot(&mut self, name: &str) {
        self.rest(30);
        self.await_covers();
        let [upper, lower] = *self.tour.screens.lock().unwrap();
        println!("@@ shot {name} {upper:08x} {lower:08x}");
        report_memory(name);
    }

    /// How long the program needs for a frame while the selection moves, and while the games
    /// scroll: on average, and for the slowest.
    fn measure(&mut self) {
        self.rest(30);
        self.tour.is_measuring.store(true, Ordering::Relaxed);
        for what in ["moving", "scrolling"] {
            let mut times = Vec::new();
            for at in 0..40_i32 {
                let (key, stylus) = match what {
                    "moving" if at % 8 == 0 => (key::RIGHT, None),
                    "moving" => (0, None),
                    // Up and to the left, and back again.
                    _ => {
                        let by = 4 * (20 - (at - 20).abs());
                        (0, Some((200 - by, 130 - by)))
                    }
                };
                let begin = Instant::now();
                self.frame(key, key, stylus);
                times.push(begin.elapsed());
            }
            let all: Duration = times.iter().sum();
            let slowest = times.iter().max().map_or(0, Duration::as_micros);
            let average = all.as_micros() / times.len() as u128;
            println!("@@ time {what} {average} us, at most {slowest} us");
        }
        self.rest(60);
        self.tour.is_measuring.store(false, Ordering::Relaxed);
    }
}

/// How long something takes. It is not the same twice, unlike the rest.
fn timed<T>(name: &str, work: impl FnOnce() -> T) -> T {
    let begin = Instant::now();
    let result = work();
    println!("@@ time {name} {} ms", begin.elapsed().as_millis());
    result
}

fn open<'a>(tour: &'a Tour<'a>, name: &str) -> Guide<'a> {
    let mut app = App::new(tour);
    timed(name, || app.open());
    Guide { app, tour }
}

fn go(system: &dyn System) {
    let battery = Battery {
        level: 11,
        is_charging: false,
    };
    let tour = Tour {
        system,
        input: Mutex::new(Input {
            battery,
            ..Input::default()
        }),
        screens: Mutex::default(),
        is_measuring: AtomicBool::new(false),
    };
    let root = system.root();

    let mut guide = open(&tour, "first reading");
    guide.shot("library");
    guide.press(&[key::DOWN, key::DOWN, key::DOWN, key::RIGHT]);
    guide.shot("down");
    guide.press(&[key::R, key::Y]);
    guide.shot("recent");
    // The cover of the first one comes from another thread.
    let cache = root.join(config::DIR).join("covers/cache/AADE.img");
    timed("cover", || {
        for _ in 0..200 {
            guide.rest(10);
            if cache.is_file() {
                return;
            }
        }
        println!("@@ FAIL there is no cover");
    });
    guide.shot("cover");
    // It has two slots, and some cheats.
    guide.tool(SLOTS);
    guide.shot("slots");
    guide.press(&[key::DOWN, key::X]);
    guide.shot("typing");
    guide.press(&[key::B, key::B]);
    guide.tool(CODES);
    guide.shot("cheats");
    guide.press(&[key::DOWN, key::DOWN, key::A, key::A]);
    guide.shot("cheats-inside");
    guide.press(&[key::B, key::B]);
    // They are also among its settings.
    guide.press(&[key::B]);
    guide.shot("tweaks-cheats");
    guide.press(&[key::A]);
    guide.shot("cheats-again");
    guide.press(&[key::B, key::B]);
    timed("start with cheats", || guide.press(&[key::A]));
    check(root, "_nds/nds-bootstrap.ini");
    check(root, CHEATS);
    guide.press(&[key::A]);
    for y in (40..140).rev().step_by(6) {
        guide.frame(0, 0, Some((120, y)));
    }
    guide.rest(150);
    guide.shot("dragged");
    guide.frame(0, 0, Some((32, 60)));
    guide.shot("tapped");
    guide.press(&[key::SELECT]);
    guide.shot("delete");
    guide.press(&[key::B, key::B]);
    guide.shot("tweaks");
    guide.press(&[key::B, key::X]);
    guide.shot("settings");
    // English comes after the automatic one.
    guide.press(&[key::DOWN, key::DOWN, key::A, key::A]);
    guide.shot("choosing-language");
    guide.press(&[key::UP, key::RIGHT, key::A]);
    guide.shot("settings-english");
    guide.press(&[key::B, key::UP, key::A]);
    guide.shot("cloud");
    guide.press(&[key::B, key::DOWN, key::RIGHT, key::A]);
    guide.shot("about");
    guide.press(&[key::A]);
    guide.shot("updates");
    guide.press(&[key::X]);
    guide.measure();
    guide.press(&[key::START]);
    guide.shot("quit");
    guide.press(&[key::B]);
    guide.tool(ORDER);
    guide.shot("titles");
    timed("start", || guide.press(&[key::A]));
    guide.shot("started");
    check(root, "_nds/nds-bootstrap.ini");
    check(root, "Giochi DS/saves/015.sav");
    // Those of the other game are gone.
    check(root, CHEATS);

    // The games of the other console. Their folder is chosen now.
    guide.press(&[key::A]);
    guide.tool(GBA);
    guide.shot("gba-new");
    guide.press(&[key::A, key::DOWN, key::DOWN, key::A]);
    timed("reading GBA games", || guide.press(&[key::X]));
    timed("covers of GBA games", || guide.await_covers());
    guide.shot("gba");
    // There and back with the buttons, on the consoles alone.
    guide.tool(DS);
    guide.shot("gba-back");
    guide.press(&[key::UP, key::RIGHT]);
    guide.shot("gba-tool");
    guide.press(&[key::A, key::B]);
    guide.shot("gba-again");
    timed("start a GBA game", || guide.press(&[key::A]));
    guide.shot("gba-started");
    check(root, "_nds/conchiglia-gba.ini");
    check(root, "Giochi GBA/Biscuit Brigade (Europe).sav");
    // The next one has a save, and uses another slot.
    guide.press(&[key::A, key::RIGHT]);
    timed("start with a slot", || guide.press(&[key::A]));
    guide.shot("gba-slot");
    check(root, "_nds/conchiglia-gba.ini");
    check(root, "Giochi GBA/Echo Garden (USA).sav");
    check(root, "Giochi GBA/saves/Echo Garden (USA).sav1");
    // Now that it has a slot, it would have to be recognized.
    guide.press(&[key::A, key::A]);
    guide.shot("gba-memory");
    drop(guide);

    install(root);

    // Now the games are in the index.
    let mut guide = open(&tour, "second reading");
    guide.shot("again");
}

/// Where a new version is on the card, since it does not fit in the memory of the console.
const PACKAGE: &str = "new-version.zip";
const GBA_PROGRAM: &str = "_nds/conchiglia/conchiglia-gba.nds";

/// With files as large as the real ones.
#[cfg(not(feature = "console"))]
fn package() -> Vec<u8> {
    let noise = |seed: u32, len: usize| -> Vec<u8> {
        let next = |n: &u32| Some(n.wrapping_mul(1_664_525).wrapping_add(1_013_904_223));
        let numbers = std::iter::successors(Some(seed), next);
        // Half of it can be compressed.
        let bytes = numbers.map(|n| if n & 0x100 == 0 { 0 } else { (n >> 24) as u8 });
        bytes.take(len).collect()
    };
    update::synthetic_package(&[
        (LAUNCHER, &noise(1, 2_600_000)),
        (GBA_PROGRAM, &noise(2, 180_000)),
        ("_nds/conchiglia/bootstrap.nds", &noise(3, 1_710_000)),
        ("_nds/conchiglia/hb.nds", &noise(4, 520_000)),
    ])
}

/// Goes on from when it has been downloaded.
fn install(root: &Path) {
    let folder = root.join("_nds/conchiglia/update");
    std::fs::create_dir_all(&folder).expect("the card has room");
    let package = folder.join("package.zip");
    std::fs::rename(root.join(PACKAGE), package).expect("the package is there");
    let mut last = (0, 0);
    timed("install a new version", || {
        match update::install(root, |done, all| last = (done, all)) {
            Ok(()) => println!("@@ check installed {} of {}", last.0, last.1),
            Err(error) => println!("@@ check not installed: {error}"),
        }
    });
    report_memory("installing");
    check(root, LAUNCHER);
    check(root, GBA_PROGRAM);
    println!("@@ check left {}", folder.exists());
}

#[cfg(feature = "console")]
fn report_memory(name: &str) {
    #[repr(C)]
    struct Info {
        arena: usize,
        others: [usize; 6],
        used: usize,
        free: usize,
        top: usize,
    }
    unsafe extern "C" {
        fn mallinfo() -> Info;
        static fake_heap_start: *const u8;
        static fake_heap_end: *const u8;
    }
    // SAFETY: only reads counters, and addresses that the startup code has set.
    let (info, all) = unsafe {
        let all = fake_heap_end.addr() - fake_heap_start.addr();
        (mallinfo(), all)
    };
    let free = all.saturating_sub(info.arena) + info.free;
    println!(
        "@@ memory {name}: {} KB used, {} KB free",
        info.used / 1024,
        free / 1024
    );
}

#[cfg(not(feature = "console"))]
fn report_memory(_: &str) {}

#[cfg(feature = "console")]
fn main() {
    let work = || {
        let dsi = conchiglia_dsi::system::dsi::Dsi::new();
        dsi.light();
        go(&dsi);
    };
    let app = thread::Builder::new().stack_size(256 * 1024).spawn(work);
    app.unwrap().join().unwrap();
    println!("@@ END");
    loop {
        thread::sleep(std::time::Duration::from_secs(1));
    }
}

#[cfg(not(feature = "console"))]
fn main() {
    use conchiglia_core::library::Game;
    use conchiglia_dsi::tweaks::{AllTweaks, Tweaks};
    use conchiglia_dsi::{demo, system::desk::Desk};
    let card = std::env::args().nth(1).expect("the folder for the card");
    // What happens here must not change the card for the emulator.
    let folder = std::env::temp_dir().join(format!("conchiglia-tour-{}", std::process::id()));
    for root in [Path::new(&card), &folder] {
        demo::fill(root, 30);
        demo::history(root, Language::Italian);
        std::fs::write(root.join(PACKAGE), package()).expect("the card has room");
        demo::cheats(root, &demo::game_file(root, demo::VOYAGES));
        // Their dates are lost on the way to the emulator, and the order depends on them.
        for at in 0..30 {
            let _ = std::fs::remove_file(demo::game_file(root, at).with_extension("sav"));
        }
        let second = demo::game_file(root, demo::VOYAGES);
        let second = conchiglia_core::slots::file(&second, 2).unwrap();
        std::fs::remove_file(second).unwrap();

        demo::fill_gba(root, 6);
        demo::gba_covers(root, 6);
        for at in 0..6 {
            let save = demo::gba_file(root, at).with_extension("sav");
            let _ = std::fs::remove_file(save);
        }
        let game = demo::gba_file(root, 4);
        std::fs::write(game.with_extension("sav"), [7; 131_072]).unwrap();
        let game = Game::load(game).unwrap();
        let mut all = AllTweaks::load(root);
        let tweaks = Tweaks {
            save_slot: 1,
            ..Tweaks::default()
        };
        all.set(game.key(), tweaks);
        all.save(root).unwrap();
    }
    let desk = Desk::new(&folder, Language::English, NOW);
    let app = thread::spawn(move || go(&desk));
    app.join().unwrap();
    std::fs::remove_dir_all(folder).unwrap();
}
