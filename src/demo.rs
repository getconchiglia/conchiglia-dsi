//! A card with made-up games, and a hand that uses the interface: for the tests and for the
//! pictures of the views.

use std::fs::{self, File};
use std::path::{Path, PathBuf};
use std::time::{Duration, UNIX_EPOCH};

use conchiglia_core::gba;
use conchiglia_core::library::Game;
use conchiglia_core::nds::{Language, synthetic_rom};
use conchiglia_core::slots::{self, Names};
use conchiglia_core::store::{self, Stats};
use qrcodegen::{QrCode, QrCodeEcc};

use crate::camera::Size;
use crate::config::{self, Config};
use crate::system::Input;
use crate::system::desk::Desk;
use crate::ui::{App, Flow};
use crate::{bootstrap, homebrew};

/// Where the games are.
pub const FOLDER: &str = "Giochi DS";
pub const GBA_FOLDER: &str = "Giochi GBA";
/// Thursday, 24 December 2026, 18:30.
pub const NOW: u64 = 1_798_137_000;
const DAY: u64 = 24 * 60 * 60;

/// Title and publisher, as they are in a game.
pub const TITLES: [&str; 30] = [
    "Lantern Valley\nBrightwater",
    "Star Courier DX\nOrbit Nine",
    "Puzzle Orchard\nTin Robot",
    "The Extraordinary Voyages\nof Captain Marigold:\nThe Sunken Observatory\nPaper Whale Studios",
    "Kart Festival\nNorthbridge",
    "Clockwork Harbor\nBrightwater",
    "Dungeon Bakery\nTin Robot",
    "Pocket Botanist\nGreenhouse Media",
    "Tideglass\nPaper Whale Studios",
    "Moonlit Railway\nOrbit Nine",
    "Fossil Rangers\nNorthbridge",
    "Caffè Paradiso\nGelato Interactive",
    "Rhythm Alley 2\nLoud Cat",
    "Der Müßiggänger\nNebelhorn",
    "Pingu Pinball\nTin Robot",
    "Atlas of Small Islands\nGreenhouse Media",
    "Señor Cactus\nLoud Cat",
    "Winter Post Office\nBrightwater",
    "Quiz Académie\nPapillon",
    "Hexagon Knights\nOrbit Nine",
    "Beetle Grand Prix\nNorthbridge",
    "Origami Quest\nPaper Whale Studios",
    "Underground Orchestra\nLoud Cat",
    "Zeppelin Tycoon\nNebelhorn",
    "Ghost Hotel\nGelato Interactive",
    "Marble Monastery\nTin Robot",
    "Night Fishing\nBrightwater",
    "Juniper & the Fox\nGreenhouse Media",
    "Volcano Sisters\nPapillon",
    "Iron Dragonfly\nOrbit Nine",
];

/// The files of the GBA games, and the kind of save they have.
pub const GBA_GAMES: [(&str, &str); 14] = [
    ("Harbor Lights (Europe)", "FLASH_V126"),
    ("Tiny Glacier (USA, Europe)", "EEPROM_V124"),
    ("Biscuit Brigade (Europe)", "SRAM_V113"),
    ("Mole Patrol (Europe)", "EEPROM_V111"),
    ("Echo Garden (USA)", "FLASH1M_V103"),
    ("Paper Lagoon (Europe) (En,Fr,De,Es,It)", "FLASH512_V131"),
    ("Velvet Racer (Europe)", ""),
    ("Acorn Detectives (USA)", "SRAM_F_V102"),
    ("Kiwi Cartographer (Europe)", "EEPROM_V122"),
    ("Snowglobe Saga (Europe)", "FLASH1M_V102"),
    ("Umbrella Knights (Japan)", "EEPROM_V126"),
    ("Night Bus to Nowhere (Europe)", "SRAM_V112"),
    ("Dandelion Drift (Europe)", "FLASH_V124"),
    ("Robot Orchard 2 (USA)", "EEPROM_V120"),
];

/// The file of a GBA game. The mark of its save is not at the beginning.
pub fn gba_rom(at: usize) -> Vec<u8> {
    let code = format!(
        "Z{}{}P",
        (b'A' + (at / 26) as u8) as char,
        (b'A' + (at % 26) as u8) as char
    );
    let mut rom = gba::synthetic_rom(&format!("DEMO{at}"), &code);
    rom.resize(200_000, at as u8);
    let mark = GBA_GAMES[at].1.as_bytes();
    let place = 150_000 + 4 * at;
    rom[place..place + mark.len()].copy_from_slice(mark);
    rom[place + mark.len()..place + 20].fill(0);
    rom
}

/// The file of a game.
pub fn rom(at: usize) -> Vec<u8> {
    let title = TITLES[at % TITLES.len()];
    let code = [b'A' + (at / 676 % 26) as u8, b'A' + (at / 26 % 26) as u8];
    let code = [code[0], code[1], b'A' + (at % 26) as u8, b'E'];
    let code = std::str::from_utf8(&code).expect("letters");
    let title = match at / TITLES.len() {
        0 => title.to_owned(),
        series => title.replacen('\n', &format!(" {}\n", series + 1), 1),
    };
    let mut rom = synthetic_rom(&format!("DEMO{at}"), code, &title, 0);
    paint(&mut rom, at);
    rom
}

/// A round shape on a background, in colors that depend on `at`.
fn paint(rom: &mut [u8], at: usize) {
    const PICTURE: usize = 0x400 + 0x20;
    const PALETTE: usize = PICTURE + 0x200;
    let shade = |base: usize, light: usize| {
        let part = |shift: usize| (((base >> shift) & 7) * 3 + 4 + light).min(31) as u16;
        part(0) | part(3) << 5 | part(6) << 10
    };
    let base = at * 181 + 77;
    for color in 1..16 {
        let base = if color < 8 { base } else { !base };
        let bytes = shade(base, color % 8).to_le_bytes();
        let place = PALETTE + color * 2;
        rom[place..place + 2].copy_from_slice(&bytes);
    }
    let sides = 2 + at % 4;
    for y in 0..32_usize {
        for x in 0..32_usize {
            let (dx, dy) = (x.abs_diff(16), y.abs_diff(16));
            let from_middle = match sides {
                2 => dx.max(dy),
                3 => dx + dy,
                4 => (dx * dx + dy * dy).isqrt(),
                _ => dx.min(dy) * 3,
            };
            // Some have no background, as most of the real ones.
            let color = if from_middle < 11 {
                9 + (31 - y) / 6
            } else if at.is_multiple_of(3) {
                0
            } else {
                1 + (31 - y) / 5
            };
            let place = PICTURE + (y / 8 * 4 + x / 8) * 32 + y % 8 * 4 + x % 8 / 2;
            let half = if x % 2 == 0 { 0 } else { 4 };
            rom[place] = rom[place] & !(15 << half) | (color as u8) << half;
        }
    }
}

/// Writes a file that was there before today.
pub fn write(file: &Path, bytes: impl AsRef<[u8]>, days_ago: u64) {
    if let Some(folder) = file.parent() {
        fs::create_dir_all(folder).expect("the card is writable");
    }
    fs::write(file, bytes).expect("the card is writable");
    let when = UNIX_EPOCH + Duration::from_secs(NOW - days_ago * DAY - 1234);
    let file = File::options().write(true).open(file);
    let dated = file.and_then(|file| file.set_modified(when));
    dated.expect("the card keeps dates");
}

/// Puts the package on a card, and some games. Every third has a save.
pub fn fill(root: &Path, games: usize) {
    package(root);
    for at in 0..games {
        let file = game_file(root, at);
        write(&file, rom(at), 100);
        if at % 3 == 1 {
            write(&file.with_extension("sav"), [at as u8 + 1; 512], at as u64);
        }
    }
    fs::create_dir_all(root.join(FOLDER)).expect("the card is writable");
}

/// Puts some GBA games on a card. Every third has a save.
pub fn fill_gba(root: &Path, games: usize) {
    for at in 0..games {
        let file = gba_file(root, at);
        write(&file, gba_rom(at), 100);
        if at % 3 == 0 {
            write(
                &file.with_extension("sav"),
                [at as u8 + 1; 512],
                at as u64 + 1,
            );
        }
    }
}

pub fn gba_file(root: &Path, at: usize) -> PathBuf {
    root.join(GBA_FOLDER)
        .join(format!("{}.gba", GBA_GAMES[at].0))
}

pub fn game_file(root: &Path, at: usize) -> PathBuf {
    root.join(FOLDER).join(format!("{at:03}.nds"))
}

/// The game with the longest title. It is the one played last, and it has a cover.
pub const VOYAGES: usize = 3;

/// What someone has done with the games: some were played, and one has a second slot.
pub fn history(root: &Path, language: Language) {
    let mut config = Config {
        folder: Some(FOLDER.into()),
        language: Some(language),
        ..Config::default()
    };
    config.cloud.server = "http://192.168.1.20:8080".to_owned();
    config.save(root).expect("the card is writable");

    let rom = game_file(root, VOYAGES);
    write(&root.join(config::DIR).join("covers/AADE.png"), cover(), 50);
    write(&rom.with_extension("sav"), [1; 512], 2);
    let second = slots::file(&rom, 2).expect("games have slots");
    write(&second, [2; 512], 40);
    let game = Game::load(rom).expect("the game can be read");
    let mut names = Names::default();
    let shared = game.shared_key.as_deref().expect("it can be shared");
    names.set(&slots::key(shared, 2), "Anna");
    store::save(&config::names_file(root), &names).expect("the card is writable");
    let mut stats = Stats::default();
    stats.record(&game.key(), NOW - 3 * 60 * 60, Duration::ZERO);
    let other = Game::load(game_file(root, 11)).expect("the game can be read");
    stats.record(&other.key(), NOW - 400 * DAY, Duration::ZERO);
    store::save(&config::stats_file(root), &stats).expect("the card is writable");
}

/// Puts covers on a card for the first GBA games, but not for every fifth.
pub fn gba_covers(root: &Path, games: usize) {
    for at in (0..games).filter(|at| at % 5 != 4) {
        let game = Game::load(gba_file(root, at)).expect("the game can be read");
        let file = config::cover_file(root, &game).expect("it has a code");
        write(&file, gba_cover(at), 50);
    }
}

/// A box, with a name on it that nobody can read, and something round on hills.
pub fn gba_cover(at: usize) -> Vec<u8> {
    /// What it is drawn on. The picture itself is smaller, since an emulator has little memory.
    const SIDE: i32 = 160;
    const SMALL: i32 = 96;
    let shade = |number: usize| {
        let base = (number * 97 + 31) % 7;
        [
            [232, 84, 78],
            [244, 176, 60],
            [96, 190, 110],
            [64, 150, 220],
            [150, 104, 214],
            [240, 130, 170],
            [70, 196, 196],
        ][base]
    };
    let [sky, hill, ball] = [shade(at), shade(at + 2), shade(at + 5)];
    let mut rgb = Vec::new();
    for y in (0..SMALL).map(|y| y * SIDE / SMALL) {
        for x in (0..SMALL).map(|x| x * SIDE / SMALL) {
            let (from_x, from_y) = (x - 40 - at as i32 * 23 % 80, y - 84);
            let wave = ((x + at as i32 * 31) as f32 / 26.0).sin() * 10.0;
            let is_word = (18..40).contains(&y) && (20..140).contains(&x) && x % 20 > 3;
            let color = if is_word {
                [252, 250, 240]
            } else if from_x * from_x + from_y * from_y < 30 * 30 {
                ball
            } else if y as f32 > 112.0 + wave {
                hill
            } else {
                sky.map(|part: u8| part.saturating_add((SIDE - y) as u8 / 4))
            };
            rgb.extend(color);
        }
    }
    png(SMALL as u32, SMALL as u32, &rgb)
}

/// A picture with a gradient and a frame.
fn cover() -> Vec<u8> {
    const SIZE: (u32, u32) = (128, 115);
    let mut rgb = Vec::new();
    for y in 0..SIZE.1 {
        for x in 0..SIZE.0 {
            let is_frame = x < 4 || y < 4 || x >= SIZE.0 - 4 || y >= SIZE.1 - 4;
            let (from_x, from_y) = (x as i32 - 64, y as i32 - 50);
            let is_sun = from_x * from_x + from_y * from_y < 28 * 28;
            rgb.extend(match (is_frame, is_sun) {
                (true, _) => [245, 240, 230],
                (_, true) => [250, 210, 120],
                _ => [40 + (y / 2) as u8, 60 + y as u8, 140 + (x / 3) as u8],
            });
        }
    }
    png(SIZE.0, SIZE.1, &rgb)
}

pub fn png(width: u32, height: u32, rgb: &[u8]) -> Vec<u8> {
    let mut bytes = Vec::new();
    let mut encoder = png::Encoder::new(&mut bytes, width, height);
    encoder.set_color(png::ColorType::Rgb);
    let mut writer = encoder.write_header().expect("a valid size");
    writer.write_image_data(rgb).expect("there is memory");
    writer.finish().expect("there is memory");
    bytes
}

/// The files of the package, without anything in them that runs.
/// What the page of Conchiglia Cloud shows as a QR code.
pub const CONNECTION: &str =
    "conchiglia:http://192.168.1.5:8766#ada:abcde-fghij-kmnpq-rstuv-wxyz2-34567";

/// Random numbers, always the same.
pub fn noise(seed: &mut u32) -> f32 {
    *seed ^= *seed << 13;
    *seed ^= *seed >> 17;
    *seed ^= *seed << 5;
    *seed as f32 / u32::MAX as f32
}

/// The code of [`CONNECTION`] on a screen, as the camera may see it: turned, seen from one
/// side, out of focus, with little light and with noise. `module` is the size of one of its
/// squares, in pixels.
pub fn photo(size: Size, module: f32, turn: f32, tilt: f32, blur: i32) -> Vec<u16> {
    let code = QrCode::encode_text(CONNECTION, QrCodeEcc::Low).expect("it fits");
    let middle = code.size() as f32 / 2.0;
    let (width, height) = size.pixels();
    let (sin, cos) = turn.sin_cos();
    let light = |x: f32, y: f32| {
        let (x, y) = (x - width as f32 / 2.0, y - height as f32 / 2.0);
        let far = module * (1.0 + tilt * x / width as f32);
        let (x, y) = ((x * cos - y * sin) / far, (x * sin + y * cos) / far);
        let edge = middle + 4.0;
        if x.abs() > edge || y.abs() > edge {
            return 0.15;
        }
        let at = |v: f32| (v + middle).floor() as i32;
        if code.get_module(at(x), at(y)) {
            0.1
        } else {
            0.7
        }
    };
    let mut seed = 7;
    let mut pixels = Vec::with_capacity(width * height);
    for y in 0..height {
        for x in 0..width {
            let around = (-blur..=blur).flat_map(|v| (-blur..=blur).map(move |u| (u, v)));
            let sum: f32 = around
                .map(|(u, v)| light(x as f32 + u as f32, y as f32 + v as f32))
                .sum();
            let seen = sum / ((2 * blur + 1).pow(2) as f32);
            let value = (seen + noise(&mut seed) * 0.1).clamp(0.0, 1.0);
            pixels.push(match size {
                Size::Small => (value * 31.0) as u16 * 0x0421,
                // A little blue, as screens are.
                Size::Large => (value * 255.0) as u16 | if x % 2 == 0 { 0x8800 } else { 0x7C00 },
            });
        }
    }
    pixels
}

pub fn package(root: &Path) {
    write(&root.join(bootstrap::LAUNCHER), "conchiglia-dsi", 200);
    write(&root.join(bootstrap::PROGRAM), "nds-bootstrap", 200);
    write(&root.join(homebrew::PROGRAM), "hb", 200);
    write(&root.join(crate::gba::PROGRAM), "conchiglia-gba", 200);
    let compat = "save 8192 AABE\nslow-clock AAC\nno-card-dma AAD\n";
    write(&root.join(config::COMPAT), compat, 200);
}

/// A database with some cheats for one game. The third is a folder.
pub fn cheats(root: &Path, rom: &Path) {
    use cheat_file::{data_base, folder, game, item, key};
    let on = |buttons: u32| [0x9400_0130, buttons, 0x0200_0000, 1];
    let long = "Walk through walls. Turn it off before going through a door, or the next room \
                is not loaded and the game has to start again. It has no effect on boats, on \
                the balloon and in the caves of the northern islands, where the walls are part \
                of the ground. Save before using it for the first time, and keep a copy of the \
                save. Some of the characters stop talking until the next day begins. In the \
                observatory the stairs do not work while this is on: turn it off, take them, \
                and turn it on again. The treasure below the lighthouse cannot be reached.";
    let items = [
        item(
            false,
            b"Infinite coins",
            b"The counter stays at 999",
            &[0x0200_0000, 999],
        ),
        item(
            false,
            b"Walk through walls",
            long.as_bytes(),
            &on(0xFDFE_0000),
        ),
        folder(
            true,
            b"Speed of the ship",
            b"Choose only one",
            &[
                item(false, b"Twice as fast", b"", &on(0xFEFF_0000)),
                item(false, b"Four times as fast", b"", &[0x0200_0000, 4]),
            ],
        ),
        item(
            false,
            b"All maps of the archipelago and of the moon",
            b"",
            &[0x0200_0000, 5],
        ),
        item(false, b"Time stands still", b"", &[0x0200_0000, 5]),
    ];
    let section = game(7, &items);
    let file = data_base(&[(key(rom), &section)]);
    write(&root.join(config::DIR).join("usrcheat.dat"), file, 60);
}

/// Databases of cheats, in the format of `usrcheat.dat`.
pub mod cheat_file {
    use std::path::Path;

    use crate::cheats;

    fn pad(bytes: &mut Vec<u8>) {
        bytes.resize(bytes.len().next_multiple_of(4), 0);
    }

    fn strings(texts: &[&[u8]]) -> Vec<u8> {
        let mut bytes = Vec::new();
        for text in texts {
            bytes.extend(*text);
            bytes.push(0);
        }
        bytes
    }

    pub fn item(on: bool, name: &[u8], note: &[u8], codes: &[u32]) -> Vec<u8> {
        let mut content = strings(&[name, note]);
        pad(&mut content);
        content.extend((codes.len() as u32).to_le_bytes());
        content.extend(codes.iter().flat_map(|c| c.to_le_bytes()));
        let head = (content.len() / 4) as u32 | u32::from(on) << 24;
        [&head.to_le_bytes()[..], &content].concat()
    }

    pub fn folder(only_one: bool, name: &[u8], note: &[u8], items: &[Vec<u8>]) -> Vec<u8> {
        let head = items.len() as u32 | if only_one { 0x1100_0000 } else { 0x1000_0000 };
        let mut bytes = head.to_le_bytes().to_vec();
        bytes.extend(strings(&[name, note]));
        pad(&mut bytes);
        bytes.extend(items.concat());
        bytes
    }

    /// `count` includes the folders and what is in them.
    pub fn game(count: u32, items: &[Vec<u8>]) -> Vec<u8> {
        let mut bytes = strings(&[b"Title"]);
        pad(&mut bytes);
        bytes.extend((count | 0xF000_0000).to_le_bytes());
        bytes.extend([0; 32]);
        bytes.extend(items.concat());
        bytes
    }

    /// Each game with its key in the index.
    pub fn data_base(games: &[([u8; 8], &[u8])]) -> Vec<u8> {
        const INDEX: usize = 0x100;
        const INDEX_ENTRY: usize = 16;
        let mut bytes = b"R4 CheatCode".to_vec();
        bytes.resize(INDEX, 0);
        let mut position = (INDEX + (games.len() + 1) * INDEX_ENTRY) as u64;
        for (key, section) in games {
            bytes.extend(key);
            bytes.extend(position.to_le_bytes());
            position += section.len() as u64;
        }
        bytes.extend([0; INDEX_ENTRY]);
        for (_, section) in games {
            bytes.extend(*section);
        }
        bytes
    }

    /// The key of a game in the index.
    pub fn key(rom: &Path) -> [u8; 8] {
        // The name has the same numbers, as the server wants them.
        let name = cheats::name(rom).expect("the game can be read");
        let (code, sum) = name.split_once('-').expect("it has both parts");
        let sum = u32::from_str_radix(sum, 16).expect("a number");
        let mut key = [0; 8];
        key[..4].copy_from_slice(code.as_bytes());
        key[4..].copy_from_slice(&sum.to_le_bytes());
        key
    }
}

/// Someone with the console in their hands.
pub struct Hand<'a> {
    pub app: App<'a>,
    pub desk: &'a Desk,
}

impl<'a> Hand<'a> {
    /// Opens the program, as the console does.
    pub fn new(desk: &'a Desk) -> Self {
        let mut app = App::new(desk);
        app.open();
        Self { app, desk }
    }

    fn frame(&mut self, held: u32, pressed: u32, stylus: Option<(i32, i32)>) -> Flow {
        let mut state = self.desk.state();
        state.input = Input {
            held,
            pressed,
            stylus,
            ..state.input
        };
        let input = state.input;
        drop(state);
        self.app.step(&input)
    }

    /// Does nothing for some frames.
    pub fn rest(&mut self, frames: usize) {
        for _ in 0..frames {
            self.frame(0, 0, None);
        }
    }

    /// Waits until every cover on the screens has been read.
    pub fn await_covers(&mut self) {
        for _ in 0..5000 {
            // They are asked for one after the other, once the selection rests.
            self.rest(20);
            if !self.app.awaits_covers() {
                return;
            }
        }
        panic!("the covers do not come");
    }

    /// Presses a button for a moment.
    pub fn press(&mut self, key: u32) -> Flow {
        self.hold_and_press(0, key)
    }

    /// The same, while others are already held.
    pub fn hold_and_press(&mut self, held: u32, key: u32) -> Flow {
        if held != 0 {
            self.frame(held, held, None);
        }
        let flow = self.frame(held | key, key, None);
        if flow == Flow::Stay {
            self.frame(0, 0, None);
        }
        flow
    }

    pub fn hold(&mut self, keys: u32, frames: usize) {
        self.frame(keys, keys, None);
        for _ in 1..frames {
            self.frame(keys, 0, None);
        }
    }

    /// Touches a place for some frames, and leaves it.
    pub fn tap(&mut self, x: i32, y: i32, frames: usize) {
        self.frame(0, 0, None);
        for _ in 0..frames {
            self.frame(0, 0, Some((x, y)));
        }
        self.frame(0, 0, None);
    }

    /// Touches a place, and stays there.
    pub fn touch(&mut self, x: i32, y: i32) {
        self.frame(0, 0, None);
        self.frame(0, 0, Some((x, y)));
        self.frame(0, 0, Some((x, y)));
    }

    /// Moves the stylus to the left, `step` pixels in each frame, and leaves it if asked.
    pub fn swipe(&mut self, (from, y): (i32, i32), to: i32, step: i32, leave: bool) {
        self.frame(0, 0, None);
        let mut x = from;
        while x > to {
            self.frame(0, 0, Some((x, y)));
            x -= step;
        }
        if leave {
            self.frame(0, 0, None);
        }
    }

    /// Moves the stylus, `step` pixels in each frame.
    pub fn drag(&mut self, (x, from): (i32, i32), to: i32, step: i32) {
        let mut y = from;
        self.frame(0, 0, None);
        while y != to {
            self.frame(0, 0, Some((x, y)));
            y += (to - y).clamp(-step, step);
        }
        self.frame(0, 0, Some((x, to)));
        self.frame(0, 0, None);
    }
}
