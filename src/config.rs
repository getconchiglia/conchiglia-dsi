//! What the launcher remembers, in `_nds/conchiglia` on the SD card.

use std::path::{Path, PathBuf};
use std::{fs, io};

use conchiglia_core::cloud::Account;
use conchiglia_core::library::{Game, SortMode};
use conchiglia_core::nds::{Console, Language};
use conchiglia_core::store;
use serde::{Deserialize, Serialize};

use crate::card::finish_writing;
use crate::update::{self, Updates};
use crate::{bootstrap, gba, homebrew, tweaks};

pub const DIR: &str = "_nds/conchiglia";

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Config {
    /// Where the DS games are, relative to the root of the card. `None` until the user has
    /// chosen.
    pub folder: Option<PathBuf>,
    /// The same for the GBA games.
    pub gba_folder: Option<PathBuf>,
    /// Whose games were opened the last time.
    pub console: Console,
    /// `None` follows the console.
    pub language: Option<Language>,
    pub sort: SortMode,
    pub sounds: bool,
    /// Shows the programs that are not commercial games too.
    pub homebrew: bool,
    /// The database of cheats, relative to the root of the card. `None` looks for it in
    /// the usual places.
    pub cheats: Option<PathBuf>,
    /// Where the saves are shared with other devices.
    pub cloud: Account,
    /// The address of the same server with HTTPS if that one has HTTP, or the other way
    /// round: see [`crate::address`].
    pub other_server: String,
    /// New versions of the launcher.
    pub updates: Updates,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            folder: None,
            gba_folder: None,
            console: Console::default(),
            language: None,
            sort: SortMode::default(),
            sounds: true,
            homebrew: false,
            cheats: None,
            cloud: Account::default(),
            other_server: String::new(),
            updates: Updates::default(),
        }
    }
}

impl Config {
    pub fn load(root: &Path) -> Self {
        store::load(&file(root))
    }

    pub fn save(&self, root: &Path) -> io::Result<()> {
        store::save(&file(root), self)
    }

    /// Where the games of a console are, once the user has chosen.
    pub fn folder_of(&self, console: Console) -> Option<&Path> {
        match console {
            Console::Ds => self.folder.as_deref(),
            Console::Gba => self.gba_folder.as_deref(),
        }
    }

    pub fn set_folder(&mut self, console: Console, folder: PathBuf) {
        match console {
            Console::Ds => self.folder = Some(folder),
            Console::Gba => self.gba_folder = Some(folder),
        }
    }

    /// Where to begin choosing that folder. The first time, that is around the one of the
    /// other console, since the two are often side by side.
    pub fn folder_to_open(&self, console: Console) -> Option<&Path> {
        let other = match console {
            Console::Ds => Console::Gba,
            Console::Gba => Console::Ds,
        };
        let around = || self.folder_of(other).and_then(Path::parent);
        self.folder_of(console).or_else(around)
    }
}

fn file(root: &Path) -> PathBuf {
    root.join(DIR).join("config.json")
}

/// Rescues what the program and those that run the games remember, if the console was turned off while
/// it was written. To call before reading any of it.
pub fn recover(root: &Path) {
    // The rest of a new version. If it cannot be done, this one goes on.
    let _ = update::finish(root);
    let files = [
        file(root),
        stats_file(root),
        cloud_file(root),
        names_file(root),
        tweaks::file(root),
        playing_file(root),
        root.join(bootstrap::SETTINGS),
        root.join(gba::SETTINGS),
    ];
    files.iter().for_each(|file| finish_writing(file));
}

/// When each game was started.
pub fn stats_file(root: &Path) -> PathBuf {
    root.join(DIR).join("stats.json")
}

/// What was shared with the server the last time.
pub fn cloud_file(root: &Path) -> PathBuf {
    root.join(DIR).join("cloud.json")
}

/// Copies of the saves that are on the server, so that only what changes has to travel.
pub fn copies_folder(root: &Path) -> PathBuf {
    root.join(DIR).join("cloud")
}

/// What the user calls the save slots.
pub fn names_file(root: &Path) -> PathBuf {
    root.join(DIR).join("slots.json")
}

/// The picture of a game, if the user has added one. `None` if the game has no code.
pub fn cover_file(root: &Path, game: &Game) -> Option<PathBuf> {
    let code = Some(&game.info.game_code).filter(|code| !code.is_empty())?;
    let mut covers = root.join(DIR).join("covers");
    if game.is_gba() {
        covers.push("gba");
    }
    Some(covers.join(format!("{code}.png")))
}

/// The same picture at the size of the screen, which is much faster to read.
pub fn small_cover_file(root: &Path, game: &Game) -> Option<PathBuf> {
    let cover = cover_file(root, game)?;
    let name = cover.with_extension("img");
    Some(cover.with_file_name("cache").join(name.file_name()?))
}

/// The lists of what some games need, which are part of the package.
pub const COMPAT: &str = "_nds/conchiglia/compat.txt";

pub fn compat_file(root: &Path) -> PathBuf {
    root.join(COMPAT)
}

/// A file of the package that is not on the card. Without it, games do not start.
pub fn missing_file(root: &Path) -> Option<&'static str> {
    let package = [bootstrap::PROGRAM, homebrew::PROGRAM, gba::PROGRAM, COMPAT];
    package.into_iter().find(|file| !root.join(file).is_file())
}

/// Random numbers for the next time the program connects to something.
pub fn seed_file(root: &Path) -> PathBuf {
    root.join(DIR).join("seed.bin")
}

/// Mixes the random numbers kept from the last time into the others, and keeps new ones. The
/// same ones are never used twice, or somebody who had read them could tell what comes next.
pub fn renew_seed(root: &Path, mix: impl Fn(&[u8]), random: impl Fn(&mut [u8])) {
    let file = seed_file(root);
    if let Ok(kept) = fs::read(&file) {
        mix(&kept);
    }
    let mut next = [0; 32];
    random(&mut next);
    // Without a card to write to there is what the user has pressed.
    let _ = store::write_atomic(&file, &next);
}

/// The keys of the GBA games on the server, since each game has to be read whole for that.
pub fn keys_file(root: &Path) -> PathBuf {
    root.join(DIR).join("gba-keys.jsonl")
}

/// How long the save of each GBA game has to be, for the same reason.
pub fn sizes_file(root: &Path) -> PathBuf {
    root.join(DIR).join("gba-saves.jsonl")
}

/// Which saves are not in their places, because an early version has put others there to play them.
pub fn playing_file(root: &Path) -> PathBuf {
    root.join(DIR).join("playing.json")
}

/// Remembers the games already read.
pub fn index_file(root: &Path) -> PathBuf {
    root.join(DIR).join("index.jsonl")
}

#[cfg(test)]
mod tests {
    use super::*;
    use conchiglia_core::nds::synthetic_rom;
    use std::cell::RefCell;

    #[test]
    fn covers_go_by_the_code_of_the_game() {
        let card = tempfile::tempdir().unwrap();
        let root = card.path();
        let game = |code| {
            let rom = root.join("a.nds");
            fs::write(&rom, synthetic_rom("T", code, "A", 0)).unwrap();
            Game::load(rom).unwrap()
        };
        let inside = |file: Option<PathBuf>| {
            let file = file?.strip_prefix(root.join(DIR)).unwrap().to_owned();
            Some(file.to_str().unwrap().to_owned())
        };
        let known = game("ABCE");
        let covers = [cover_file(root, &known), small_cover_file(root, &known)].map(inside);
        let expected = ["covers/ABCE.png", "covers/cache/ABCE.img"];
        assert_eq!(covers, expected.map(|c| Some(c.to_owned())));
        let homebrew = game("####");
        assert_eq!(cover_file(root, &homebrew), None);
        assert_eq!(small_cover_file(root, &homebrew), None);
        // Those of another console may have the same code.
        let rom = root.join("a.gba");
        fs::write(&rom, conchiglia_core::gba::synthetic_rom("T", "ABCE")).unwrap();
        let known = Game::load(rom).unwrap();
        let covers = [cover_file(root, &known), small_cover_file(root, &known)].map(inside);
        let expected = ["covers/gba/ABCE.png", "covers/gba/cache/ABCE.img"];
        assert_eq!(covers, expected.map(|c| Some(c.to_owned())));
    }

    #[test]
    fn random_numbers_are_kept_for_the_next_time() {
        let card = tempfile::tempdir().unwrap();
        let renew = |new: u8| {
            let mixed = RefCell::new(Vec::new());
            let mix = |kept: &[u8]| mixed.borrow_mut().extend_from_slice(kept);
            renew_seed(card.path(), mix, |next| next.fill(new));
            mixed.into_inner()
        };
        assert!(renew(1).is_empty());
        assert_eq!(renew(2), [1; 32]);
        assert_eq!(renew(3), [2; 32]);
    }

    #[test]
    fn ignores_settings_that_are_gone() {
        let card = tempfile::tempdir().unwrap();
        fs::create_dir_all(card.path().join(DIR)).unwrap();
        let old = r#"{"folder":"roms/nds","gba_start":"Title","sounds":false}"#;
        fs::write(file(card.path()), old).unwrap();
        let config = Config::load(card.path());
        assert_eq!(config.folder, Some("roms/nds".into()));
        assert!(!config.sounds);
        // Those of early versions had one console.
        assert_eq!((config.gba_folder, config.console), (None, Console::Ds));
    }

    #[test]
    fn suggests_a_folder_beside_the_other() {
        let mut config = Config::default();
        let open = |config: &Config| {
            let of = |console| config.folder_to_open(console).map(Path::to_owned);
            [Console::Ds, Console::Gba].map(of)
        };
        assert_eq!(open(&config), [None, None]);
        config.set_folder(Console::Ds, "roms/nds".into());
        let expected = ["roms/nds", "roms"].map(|f| Some(PathBuf::from(f)));
        assert_eq!(open(&config), expected);
        config.set_folder(Console::Gba, "gba".into());
        let expected = ["roms/nds", "gba"].map(|f| Some(PathBuf::from(f)));
        assert_eq!(open(&config), expected);
    }

    #[test]
    fn settings_of_other_versions_are_read() {
        let card = tempfile::tempdir().unwrap();
        fs::create_dir_all(card.path().join(DIR)).unwrap();
        // One has a setting that is gone, and lacks those that are new.
        let settings = r#"{"folder":"roms/nds","sounds":false,"frontend":"Home"}"#;
        fs::write(file(card.path()), settings).unwrap();
        let expected = Config {
            folder: Some("roms/nds".into()),
            sounds: false,
            ..Config::default()
        };
        assert_eq!(Config::load(card.path()), expected);
    }

    #[test]
    fn round_trips() {
        let card = tempfile::tempdir().unwrap();
        assert_eq!(Config::load(card.path()), Config::default());
        let config = Config {
            folder: Some("roms/nds".into()),
            gba_folder: Some("roms/gba".into()),
            console: Console::Gba,
            language: Some(Language::Italian),
            sort: SortMode::Recent,
            sounds: false,
            homebrew: true,
            cheats: Some("cheats/usrcheat.dat".into()),
            cloud: Account {
                enabled: true,
                server: "192.168.1.5".into(),
                user: "ada".into(),
                token: "abcd".into(),
            },
            other_server: "https://192.168.1.5".into(),
            updates: Updates {
                automatic: true,
                checked: 1_700_000_000,
                latest: "1.2.3".into(),
            },
        };
        config.save(card.path()).unwrap();
        config.save(card.path()).unwrap();
        assert_eq!(Config::load(card.path()), config);
    }
}
