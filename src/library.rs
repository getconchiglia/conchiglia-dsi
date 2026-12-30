//! Finds the games of a console in the folder that the user has chosen for them.

use std::collections::{HashMap, HashSet};
use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use conchiglia_core::gba;
use conchiglia_core::index::{Index, Stamp};
use conchiglia_core::library::{self, Game, Listing, SortMode, arrange, stem};
use conchiglia_core::nds::{Console, Language, RomInfo};
use conchiglia_core::saves::Format;
use conchiglia_core::slots::{self, Place};
use conchiglia_core::store::Stats;

use crate::bootstrap::{LAUNCHER, save_file};
use crate::gba::save_file as gba_save_file;
use crate::tweaks::Tweaks;

/// Folders that never hold games: the programs of nds-bootstrap and of other launchers,
/// and the applications of a 3DS, which may use the same card and has thousands of
/// encrypted files there.
const SKIPPED: [&str; 2] = ["Nintendo 3DS", "_nds"];
/// Not games either: the menu that flash cards start, and this program.
const PROGRAMS: [&str; 2] = ["boot.nds", LAUNCHER];

#[derive(Default)]
pub struct Library {
    pub games: Vec<Game>,
    /// Files and folders that could not be read.
    pub unreadable: Vec<PathBuf>,
    /// There are more games, but reading them was stopped.
    pub is_partial: bool,
}

/// Whether this is a program of the launcher and not a game.
pub fn is_ours(rom: &Path) -> bool {
    PROGRAMS.iter().any(|name| is_named(rom, name))
}

impl Library {
    /// Reads every game for `console` in `folder` and in the folders inside it.
    /// `progress` gets the number of files read, their total, and the game just found. While
    /// looking for them, there is no total. It returns whether to go on.
    /// Programs that are not games only count with `homebrew`.
    pub fn load(
        folder: &Path,
        console: Console,
        homebrew: bool,
        index: &mut Index<RomInfo>,
        mut progress: impl FnMut(usize, usize, Option<&Game>) -> bool,
    ) -> io::Result<Self> {
        let mut library = Self::default();
        let mut roms = Vec::new();
        let mut saves: HashMap<PathBuf, Vec<PathBuf>> = HashMap::new();
        let mut pending = vec![Listing::read(folder)?];
        while let Some(listing) = pending.pop() {
            library.is_partial |= !progress(0, 0, None);
            if library.is_partial {
                return Ok(library);
            }
            for path in listing.folders {
                if SKIPPED.iter().any(|s| is_named(&path, s)) {
                    continue;
                }
                match Listing::read(&path) {
                    Ok(inside) => pending.push(inside),
                    Err(_) => library.unreadable.push(path),
                }
            }
            for path in listing.sidecars {
                saves.entry(game_of(&path)).or_default().push(path);
            }
            match console {
                Console::Ds => roms.extend(listing.roms.into_iter().filter(|rom| !is_ours(rom))),
                Console::Gba => roms.extend(listing.gba),
            }
        }
        roms.sort();

        let total = roms.len();
        for (done, path) in roms.into_iter().enumerate() {
            let mut found = None;
            match read(&path, index) {
                Ok((size, info)) if homebrew || info.is_game() => {
                    let mut saves = saves.remove(&game_of(&path)).unwrap_or_default();
                    if console == Console::Gba {
                        saves.retain(|save| is_gba_save(&path, save));
                    }
                    library.games.push(Game::new(path, size, info, saves));
                    found = library.games.last();
                }
                Ok(_) => {}
                Err(_) => library.unreadable.push(path),
            }
            if !progress(done + 1, total, found) {
                library.is_partial = done + 1 < total;
                break;
            }
        }
        Ok(library)
    }

    /// Deletes a game from the card, for good. Its saves stay.
    pub fn delete(&mut self, index: usize) -> io::Result<()> {
        let game = &self.games[index];
        // Not if another file has taken its place since it was read.
        let file = fs::symlink_metadata(&game.path)?;
        if !file.is_file() || file.len() != game.size {
            return Err(io::Error::new(io::ErrorKind::InvalidData, "file changed"));
        }
        fs::remove_file(&game.path)?;
        self.games.remove(index);
        Ok(())
    }

    /// Where the saves of a game are. `None` for homebrew for the DS, whose keys mean little,
    /// and for GBA games beside a DS game with the same name, since nobody can tell whose the
    /// saves are. Those of downloadable games have other names, but it takes a look at the file
    /// to tell which they are.
    pub fn place(&self, game: &Game) -> Option<Place> {
        if game.is_gba() {
            return (!library::has_twin(game)).then(|| Place {
                first: gba_save_file(&game.path),
                format: Format::Emulator,
            });
        }
        game.info.is_game().then(|| Place {
            first: save_file(&game.path, &Tweaks::default()),
            format: Format::Plain,
        })
    }

    /// Looks for the saves of some games again: those with one of these, or of these slots.
    pub fn refresh_saves<'a>(&mut self, changed: impl IntoIterator<Item = &'a PathBuf>) {
        let games: HashSet<_> = changed.into_iter().map(|save| game_of(save)).collect();
        for game in &mut self.games {
            if games.contains(&game_of(&game.path)) {
                let mut saves = library::sidecars(&game.path);
                if game.is_gba() {
                    saves.retain(|save| is_gba_save(&game.path, save));
                }
                game.set_sidecars(saves);
            }
        }
    }

    /// Puts the games in order and returns the new position of `selected`.
    pub fn sort(
        &mut self,
        sort: SortMode,
        stats: &Stats,
        language: Language,
        selected: usize,
    ) -> usize {
        let order = arrange(&self.games, stats, sort, language, "");
        let mut games: Vec<_> = std::mem::take(&mut self.games)
            .into_iter()
            .map(Some)
            .collect();
        self.games = order.iter().filter_map(|i| games[*i].take()).collect();
        order.iter().position(|i| *i == selected).unwrap_or(0)
    }
}

fn read(path: &Path, index: &mut Index<RomInfo>) -> io::Result<(u64, RomInfo)> {
    let stamp = Stamp::of(&fs::metadata(path)?);
    if let Some(info) = index.get(path, stamp) {
        return Ok((stamp.size, info));
    }
    let info = if has_extension(path, "gba") {
        gba::read(path)?
    } else {
        RomInfo::read(path)?
    };
    index.insert(path.to_owned(), stamp, info.clone());
    Ok((stamp.size, info))
}

/// Whether this is a save that a GBA game uses here: the one beside it, or that of another
/// slot. `save` is one of its [`sidecars`](library::sidecars).
fn is_gba_save(rom: &Path, save: &Path) -> bool {
    let is_beside = save.parent() == rom.parent() && has_extension(save, "sav");
    is_beside || slots::number(save).is_some()
}

/// What a game and its saves have in common: the folder and the name. Saves may
/// also be in a folder of their own, `saves`.
fn game_of(path: &Path) -> PathBuf {
    let mut folder = path.parent().unwrap_or(Path::new(""));
    let is_game = ["nds", "gba"].iter().any(|e| has_extension(path, e));
    if is_named(folder, "saves") && !is_game {
        folder = folder.parent().unwrap_or(folder);
    }
    folder.join(stem(path))
}

fn has_extension(path: &Path, extension: &str) -> bool {
    path.extension()
        .is_some_and(|e| e.eq_ignore_ascii_case(extension))
}

fn is_named(path: &Path, name: &str) -> bool {
    path.file_name()
        .is_some_and(|n| n.eq_ignore_ascii_case(name))
}

#[cfg(test)]
mod tests {
    use super::*;
    use conchiglia_core::nds::synthetic_rom;

    #[test]
    fn deletes_only_the_game_itself() {
        let card = tempfile::tempdir().unwrap();
        let file = |name: &str| card.path().join(name);
        for name in ["a", "b", "c"] {
            let rom = synthetic_rom("T", "AAAE", name, 0);
            fs::write(file(&format!("{name}.nds")), rom).unwrap();
            fs::write(file(&format!("{name}.sav")), "x").unwrap();
        }
        let mut index = Index::load(file("index.jsonl"));
        let mut library =
            Library::load(card.path(), Console::Ds, false, &mut index, |_, _, _| true).unwrap();

        library.delete(1).unwrap();
        let left: Vec<_> = library.games.iter().map(|g| g.path.clone()).collect();
        assert_eq!(left, [file("a.nds"), file("c.nds")]);
        assert!(!file("b.nds").exists() && file("b.sav").exists());

        fs::write(file("c.nds"), "something else").unwrap();
        assert!(library.delete(1).is_err());
        assert!(file("c.nds").exists());
        fs::remove_file(file("a.nds")).unwrap();
        assert!(library.delete(0).is_err());
        assert_eq!(library.games.len(), 2);
    }

    #[test]
    fn lists_games_in_every_folder_with_their_saves() {
        let card = tempfile::tempdir().unwrap();
        let root = card.path();
        for (file, code, title) in [
            ("b.nds", "BBBE", "Éclair"),
            ("sub/deep/a.nds", "AAAE", "Zoo"),
            ("sub/b.nds", "CCCE", "Moon"),
            ("tool.nds", "####", "Tool"),
            ("BOOT.NDS", "SRLA", "Menu"),
            ("Conchiglia-DSi.nds", "", "Us"),
            ("_nds/x.nds", "XXXE", "Skipped"),
        ] {
            let path = root.join(file);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(path, synthetic_rom("T", code, title, 0)).unwrap();
        }
        fs::write(root.join("short.nds"), "x").unwrap();
        fs::create_dir(root.join("sub/deep/Saves")).unwrap();
        fs::write(root.join("sub/deep/Saves/a.sav"), "x").unwrap();
        fs::write(root.join("sub/b.sav"), "x").unwrap();

        let file = root.join("index.jsonl");
        for round in ["reading", "remembering"] {
            let mut index = Index::load(file.clone());
            let mut seen = (0, 0);
            let mut library = Library::load(root, Console::Ds, false, &mut index, |n, of, _| {
                seen = (n, of);
                true
            })
            .unwrap();
            library.sort(SortMode::Title, &Stats::default(), Language::English, 0);
            let found: Vec<_> = library
                .games
                .iter()
                .map(|g| (g.title(Language::English), g.save.is_some()))
                .collect();
            let expected = [("Éclair", false), ("Moon", true), ("Zoo", true)];
            assert_eq!(found, expected.map(|(t, s)| (t.to_owned(), s)), "{round}");
            assert_eq!(library.unreadable, [root.join("short.nds")]);
            assert_eq!(seen, (5, 5));
        }
        let mut index = Index::load(file);
        let mut library =
            Library::load(root, Console::Ds, false, &mut index, |_, _, _| true).unwrap();
        let zoo = |l: &Library| l.games.iter().position(|g| g.info.game_code == "AAAE");
        let before = zoo(&library).unwrap();
        let mut stats = Stats::default();
        stats.record(
            &library.games[before].key(),
            9_999_999_999,
            Default::default(),
        );
        let after = library.sort(SortMode::Recent, &stats, Language::English, before);
        assert_eq!((after, zoo(&library)), (0, Some(0)));

        let all = Library::load(root, Console::Ds, true, &mut index, |_, _, _| true).unwrap();
        let tool = |g: &&Game| !g.info.is_game();
        let tools: Vec<_> = all.games.iter().filter(tool).map(|g| &g.path).collect();
        assert_eq!(tools, [&root.join("tool.nds")]);

        assert!(
            Library::load(
                &root.join("gone"),
                Console::Ds,
                false,
                &mut index,
                |_, _, _| true
            )
            .is_err()
        );
    }
    #[test]
    fn lists_gba_games_with_the_saves_they_use() {
        let card = tempfile::tempdir().unwrap();
        let root = card.path();
        for file in ["a.gba", "deep/B (Europe).GBA", "twin.gba"] {
            let path = root.join(file);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(path, gba::synthetic_rom("T", "ABCE")).unwrap();
        }
        fs::write(root.join("twin.nds"), synthetic_rom("T", "AAAE", "DS", 0)).unwrap();
        fs::create_dir(root.join("saves")).unwrap();
        // Only beside the game: `saves` is for the other slots.
        for save in [
            "saves/a.sav",
            "saves/a.sav2",
            "deep/B (Europe).sav",
            "twin.sav",
        ] {
            fs::write(root.join(save), [1; 512]).unwrap();
        }
        let mut index = Index::load(root.join("index.jsonl"));
        let mut load =
            |console| Library::load(root, console, false, &mut index, |_, _, _| true).unwrap();
        assert_eq!(load(Console::Ds).games.len(), 1);
        let mut library = load(Console::Gba);
        let language = Language::English;
        library.sort(SortMode::Title, &Stats::default(), language, 0);
        let seen = |library: &Library| -> Vec<_> {
            let games = library.games.iter();
            let count = |g: &Game| (g.title(language), g.save.is_some(), g.sidecars.len());
            games.map(count).collect()
        };
        let expected = [("a", false, 1), ("B (Europe)", true, 1), ("twin", true, 1)];
        assert_eq!(
            seen(&library),
            expected.map(|(t, s, n)| (t.to_owned(), s, n))
        );

        let place = library.place(&library.games[0]).unwrap();
        assert_eq!(place.first, root.join("a.sav"));
        assert_eq!(place.format, Format::Emulator);
        assert_eq!(
            place.file(&library.games[0].path, 2),
            root.join("saves/a.sav2")
        );
        assert_eq!(library.place(&library.games[2]), None);

        fs::write(&place.first, [1; 512]).unwrap();
        library.refresh_saves([&place.first]);
        assert_eq!(seen(&library)[0], ("a".to_owned(), true, 2));
    }
}
