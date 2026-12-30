//! GBA games: their library, how they start, and that no save is ever taken for another.

use std::cell::RefCell;
use std::sync::Mutex;

use conchiglia_core::playing;
use conchiglia_core::saves::Format;

use super::sharing::{done, server};
use super::*;
use crate::config::{playing_file, sizes_file};
use crate::demo::{GBA_FOLDER, GBA_GAMES, fill_gba, gba_file, gba_rom, write};
use crate::gba;

/// Two games, by their place in [`GBA_GAMES`]: one with a save of the largest kind and one with
/// a small one.
const LARGE: usize = 4;
const SMALL: usize = 8;

impl Card {
    /// With games for both consoles. The library of the GBA is the one that opens.
    fn gba(games: usize) -> Self {
        let card = Self::new(6);
        fill_gba(card.root(), games);
        card.configure(|config| {
            config.gba_folder = Some(GBA_FOLDER.into());
            config.console = Console::Gba;
        });
        card
    }

    /// The save of a game in a slot.
    fn slot(&self, at: usize, slot: u8) -> PathBuf {
        let rom = gba_file(self.root(), at);
        slots::file(&rom, slot).unwrap_or_else(|| rom.with_extension("sav"))
    }

    /// The first byte of each save of a game that is there: its own and those of three slots.
    fn saves(&self, at: usize) -> [Option<u8>; 4] {
        let first = |slot| Some(*fs::read(self.slot(at, slot)).ok()?.first()?);
        [0, 1, 2, 3].map(first)
    }
}

impl Hand<'_> {
    fn go_to_gba(&mut self, at: usize) {
        if self.app.message.is_some() {
            self.press(key::A);
        }
        self.go_to_file(&gba_file(&self.app.root, at));
    }

    fn choose_slot(&mut self, number: u8) {
        self.app.edit_tweaks(|tweaks| tweaks.save_slot = number);
    }
}

/// What Conchiglia GBA is told.
fn setting(root: &Path, name: &str) -> String {
    let settings = fs::read_to_string(root.join(gba::SETTINGS)).unwrap();
    let mut lines = settings.lines().filter_map(|line| line.split_once(" = "));
    lines.find(|(key, _)| *key == name).unwrap().1.to_owned()
}

fn told(card: &Card, name: &str) -> String {
    setting(card.root(), name)
}

/// Copies everything on a card, as it is when the console is turned off.
fn copy(from: &Path, to: &Path) {
    fs::create_dir_all(to).unwrap();
    for entry in fs::read_dir(from).unwrap() {
        let path = entry.unwrap().path();
        let to = to.join(path.file_name().unwrap());
        if path.is_dir() {
            copy(&path, &to);
        } else {
            fs::copy(&path, &to).unwrap();
            let date = fs::metadata(&path).unwrap().modified().unwrap();
            let file = fs::File::options().write(true).open(&to).unwrap();
            file.set_modified(date).unwrap();
        }
    }
}

/// A save with some progress.
fn progress(what: u8, len: usize) -> Vec<u8> {
    let mut save = vec![0xFF; len];
    save[..300].fill(what);
    save
}

// ---- The two libraries ------------------------------------------------------------------------

#[test]
fn each_console_has_its_library() {
    let card = Card::gba(9);
    let desk = card.desk();
    let mut hand = Hand::new(&desk);
    assert!(matches!(hand.app.view, View::Games));
    assert_eq!(hand.app.library.games.len(), 9);
    assert_eq!(hand.title(), "Acorn Detectives (USA)");
    hand.press(key::RIGHT);
    // The other one is the one that opens the next time.
    hand.use_tool(Tool::Games(Console::Ds));
    assert_eq!(hand.titles().len(), 6);
    assert_eq!(card.config().console, Console::Ds);
    // Back to the first one, which is as it was, even if the card is not.
    fs::remove_file(gba_file(card.root(), 0)).unwrap();
    hand.use_tool(Tool::Games(Console::Gba));
    assert_eq!((hand.titles().len(), hand.selected()), (9, 1));
    let hand = Hand::new(&desk);
    assert_eq!(hand.titles().len(), 8);
}

#[test]
fn the_folder_of_the_gba_games_is_beside_the_other() {
    let card = Card::gba(2);
    card.configure(|_| {});
    let desk = card.desk();
    let mut hand = Hand::new(&desk);
    hand.use_tool(Tool::Games(Console::Gba));
    assert!(hand.titles().is_empty());
    hand.press(key::A);
    let View::Folders(list) = &hand.app.view else {
        panic!("not asked");
    };
    assert_eq!(list.browser.folders, ["_nds", FOLDER, GBA_FOLDER]);
    hand.at_row(2, key::A);
    hand.press(key::X);
    assert_eq!(hand.titles().len(), 2);
    let config = card.config();
    assert_eq!(config.gba_folder.as_deref(), Some(Path::new(GBA_FOLDER)));
    assert_eq!(config.folder.as_deref(), Some(Path::new(FOLDER)));

    // The settings change either, and show the games in the new folder.
    hand.setting(Setting::Folder(Console::Ds));
    hand.press(key::X);
    assert_eq!(hand.titles().len(), 6);
}

// ---- Starting ---------------------------------------------------------------------------------

#[test]
fn starts_a_gba_game_with_the_save_it_wants() {
    let card = Card::gba(GBA_GAMES.len());
    let sizes = [
        65536, 8192, 32768, 512, 131_072, 65536, 65536, 32768, 8192, 131_072, 8192, 32768, 65536,
        8192,
    ];
    let desk = card.desk();
    let mut hand = Hand::new(&desk);
    for (at, size) in sizes.into_iter().enumerate() {
        let before = fs::read(card.slot(at, 0)).unwrap_or_default();
        desk.state().launched.clear();
        hand.go_to_gba(at);
        hand.press(key::A);
        let program = card.root().join(gba::PROGRAM);
        assert_eq!(desk.state().launched, [program], "{:?}", hand.app.message);
        hand.press(key::A);
        let game = format!("sd:/{GBA_FOLDER}/{}", GBA_GAMES[at].0);
        assert_eq!(told(&card, "GBA_PATH"), format!("{game}.gba"));
        assert_eq!(told(&card, "SAV_PATH"), format!("{game}.sav"));
        assert_eq!(told(&card, "QUIT_PATH"), "sd:/conchiglia-dsi.nds");
        // What was in the save is still there, and the rest looks unused.
        let save = fs::read(card.slot(at, 0)).unwrap();
        assert_eq!(save.len(), size, "{game}");
        let (old, new) = save.split_at(before.len());
        assert_eq!(old, before);
        assert!(new.iter().all(|byte| *byte == 0xFF));
    }
    assert!(!card.root().join(GBA_FOLDER).join("saves").exists());
}

#[test]
fn any_name_will_do() {
    let card = Card::gba(1);
    let rom = card.root().join(GBA_FOLDER).join("Città = d'oro é.gba");
    write(&rom, gba_rom(5), 3);
    let desk = card.desk();
    let mut hand = Hand::new(&desk);
    while hand.app.selected_game().unwrap().path != rom {
        hand.press(key::RIGHT);
    }
    hand.press(key::A);
    assert_eq!(desk.state().launched.len(), 1, "{:?}", hand.app.message);
    let path = format!("sd:/{GBA_FOLDER}/Città = d'oro é");
    assert_eq!(told(&card, "GBA_PATH"), format!("{path}.gba"));
    assert_eq!(told(&card, "SAV_PATH"), format!("{path}.sav"));
    assert!(rom.with_extension("sav").exists());
}

#[test]
fn explains_what_prevents_a_gba_game_from_starting() {
    let card = Card::gba(3);
    let twin = gba_file(card.root(), 0).with_extension("nds");
    write(&twin, demo::rom(9), 3);
    let desk = card.desk();
    let mut hand = Hand::new(&desk);
    let before = card.files();
    let text = hand.app.text();
    hand.go_to_gba(0);
    // It has no slots either, and is not shared.
    for tool in [None, Some(Tool::Slots), Some(Tool::Sync)] {
        match tool {
            Some(tool) => hand.use_tool(tool),
            None => _ = hand.press(key::A),
        }
        assert_eq!(hand.app.message.as_deref(), Some(text.gba_same_name));
        hand.press(key::A);
    }
    // Without a file of the package.
    let program = card.root().join(gba::PROGRAM);
    fs::remove_file(&program).unwrap();
    hand.go_to_gba(1);
    hand.press(key::A);
    let missing = fill(text.file_missing, gba::PROGRAM);
    assert_eq!(hand.app.message, Some(missing.clone()));
    // It says so at once the next time.
    assert_eq!(Hand::new(&desk).app.message, Some(missing));

    assert!(desk.state().launched.is_empty());
    write(&program, "conchiglia-gba", 200);
    let mut after = card.files();
    after.retain(|file, _| !file.ends_with("gba-saves.jsonl"));
    assert_eq!(after, before, "nothing has changed on the card");
}

#[test]
fn b_stops_looking_for_the_kind_of_save() {
    let card = Card::gba(1);
    // Large enough to give some time.
    let mut rom = conchiglia_core::gba::synthetic_rom("T", "ZZZE");
    rom.resize(32 << 20, 1);
    let file = gba_file(card.root(), 1);
    fs::write(&file, rom).unwrap();
    let desk = card.desk();
    let hand = RefCell::new(Hand::new(&desk));
    hand.borrow_mut().go_to_gba(1);
    with_b_meanwhile(&desk, || {
        // The hand would lift the button.
        let mut hand = hand.borrow_mut();
        hand.app.launch(false);
    });
    let mut hand = hand.into_inner();
    assert!(desk.state().launched.is_empty() && hand.app.message.is_none());
    assert!(!file.with_extension("sav").exists());
    hand.rest(2);
    hand.press(key::A);
    assert_eq!(desk.state().launched.len(), 1);
    assert_eq!(
        fs::metadata(file.with_extension("sav")).unwrap().len(),
        65536
    );
    // Now it is known.
    assert!(
        fs::read_to_string(sizes_file(card.root()))
            .unwrap()
            .contains("65536")
    );
}

#[test]
fn gba_games_can_be_on_the_lower_screen() {
    let card = Card::gba(2);
    let desk = card.desk();
    let mut hand = Hand::new(&desk);
    assert!(!hand.app.is_gba_below);
    hand.setting(Setting::Screen);
    hand.choose(hand.app.text().lower);
    assert!(hand.app.is_gba_below);
    assert_eq!(told(&card, "SCREEN"), "bottom");
    hand.press(key::X);
    hand.press(key::A);
    assert_eq!(desk.state().launched.len(), 1, "{:?}", hand.app.message);
    assert_eq!(told(&card, "SCREEN"), "bottom");
    // It is the same the next time.
    let mut hand = Hand::new(&desk);
    assert!(hand.app.is_gba_below);
    hand.setting(Setting::Screen);
    hand.choose(hand.app.text().upper);
    assert_eq!(told(&card, "SCREEN"), "top");
    assert!(told(&card, "GBA_PATH").ends_with(".gba"));

    // Nothing changes if it cannot be written.
    let settings = card.root().join(gba::SETTINGS);
    fs::remove_file(&settings).unwrap();
    fs::create_dir(&settings).unwrap();
    hand.press(key::A);
    hand.choose(hand.app.text().lower);
    let failed = hand.app.text().not_saved.split("{}").next().unwrap();
    assert!(hand.app.message.as_ref().unwrap().starts_with(failed));
    assert!(!hand.app.is_gba_below);
}

// ---- Slots ------------------------------------------------------------------------------------

/// Makes the card the same as a copy of it.
fn restore(card: &Card, copied: &Path) {
    fs::remove_dir_all(card.root()).unwrap();
    copy(copied, card.root());
}

/// Starts a game with a slot, and turns the console off after the game has written `what` in
/// its save.
fn turn_off_while_playing(card: &Card, at: usize, slot: u8, what: u8) {
    let desk = card.desk();
    let mut hand = Hand::new(&desk);
    hand.go_to_gba(at);
    hand.choose_slot(slot);
    let later = tempfile::tempdir().unwrap();
    let to = later.path().to_owned();
    desk.state().program = Some(Box::new(move |root| {
        copy(root, &to);
        // It writes in the file that is there.
        let save = setting(root, "SAV_PATH");
        let save = to.join(save.strip_prefix("sd:/").unwrap());
        let len = fs::metadata(&save).unwrap().len();
        fs::write(save, progress(what, len as usize)).unwrap();
    }));
    hand.app.compare_and_start();
    assert_eq!(desk.state().launched.len(), 1, "{:?}", hand.app.message);
    restore(card, later.path());
}

#[test]
fn slots_of_a_gba_game_never_mix() {
    let card = Card::gba(9);
    write(&card.slot(LARGE, 0), progress(10, 131_072), 5);
    // A new slot, then the first one, then a third, and the second again.
    let steps = [
        (2, 20, [Some(10), None, Some(20), None]),
        (0, 11, [Some(11), None, Some(20), None]),
        (3, 30, [Some(11), None, Some(20), Some(30)]),
        (2, 21, [Some(11), None, Some(21), Some(30)]),
    ];
    for (slot, what, saves) in steps {
        turn_off_while_playing(&card, LARGE, slot, what);
        // Each is in its place already, whatever opens the card next.
        assert_eq!(card.saves(LARGE), saves);
        assert!(!playing_file(card.root()).exists());
        let desk = card.desk();
        let hand = Hand::new(&desk);
        assert_eq!(hand.app.message, None);
        assert_eq!(card.saves(LARGE), saves);
        let game = hand.app.selected_game().unwrap();
        assert_eq!(game.path, gba_file(card.root(), LARGE));
        assert_eq!(game.sidecars.len(), saves.iter().flatten().count());
        assert_eq!(hand.app.selected_tweaks().save_slot, slot);
    }
    // Nothing was in doubt, so there are no copies.
    let copies = card.files().into_keys();
    let copies = copies.filter(|f| f.to_string_lossy().contains(".bak"));
    assert_eq!(copies.count(), 0);
}

/// What an early version left on the card when the console was turned off during a game.
fn turn_off_in_1_1(card: &Card, at: usize, slot: u8, what: u8) {
    let [place, home] = [0, slot].map(|slot| card.slot(at, slot));
    let notes = playing_file(card.root());
    playing::begin::<()>(&notes, "ZZZE", slot, &place, &home).unwrap();
    let len = fs::metadata(&place).unwrap().len();
    fs::write(place, progress(what, len as usize)).unwrap();
}

#[test]
fn a_slot_of_version_1_1_goes_back_wherever_it_was_interrupted() {
    let card = Card::gba(9);
    write(&card.slot(SMALL, 0), progress(10, 8192), 5);
    write(&card.slot(SMALL, 1), progress(20, 8192), 4);
    let before = tempfile::tempdir().unwrap();
    copy(card.root(), before.path());
    turn_off_in_1_1(&card, SMALL, 1, 21);
    assert_eq!(card.saves(SMALL)[..2], [Some(21), None]);
    let notes = fs::read(playing_file(card.root())).unwrap();
    // It is opened after the update.
    Hand::new(&card.desk());
    assert_eq!(card.saves(SMALL), [Some(10), Some(21), None, None]);
    let [first, second] = [0, 1].map(|slot| card.slot(SMALL, slot));
    let aside = PathBuf::from(format!("{}.bak", first.display()));

    // The notes were written, and then the files were moved one after the other.
    let moves = [(&first, &aside), (&second, &first)];
    for count in 0..=moves.len() {
        restore(&card, before.path());
        fs::write(playing_file(card.root()), &notes).unwrap();
        for (from, to) in &moves[..count] {
            fs::rename(from, to).unwrap();
        }
        Hand::new(&card.desk());
        let saves = [Some(10), Some(20), None, None];
        assert_eq!(card.saves(SMALL), saves, "after {count} moves");
        assert!(!aside.exists());
    }
}

#[test]
fn a_slot_that_cannot_go_back_is_told_about() {
    let card = Card::gba(9);
    write(&card.slot(SMALL, 0), progress(10, 8192), 5);
    write(&card.slot(SMALL, 1), progress(20, 8192), 4);
    turn_off_in_1_1(&card, SMALL, 1, 21);
    // Its folder is a file.
    let folder = card.root().join(GBA_FOLDER).join("saves");
    let _ = fs::remove_dir_all(&folder);
    fs::write(&folder, "").unwrap();
    let desk = card.desk();
    let mut hand = Hand::new(&desk);
    let stuck = hand.app.text().slot_stuck.split("{}").next().unwrap();
    let is_told = |hand: &mut Hand| {
        let message = hand.app.message.clone().unwrap_or_default();
        hand.press(key::A);
        message.starts_with(stuck)
    };
    assert!(is_told(&mut hand));
    hand.go_to_gba(SMALL);
    // Until then nothing is done with the saves of any game.
    hand.press(key::A);
    assert!(is_told(&mut hand));
    hand.use_tool(Tool::Slots);
    assert!(is_told(&mut hand));
    hand.press(key::SELECT);
    hand.hold(key::X, 90);
    assert!(is_told(&mut hand));
    assert!(desk.state().launched.is_empty());
    assert_eq!(card.saves(SMALL)[0], Some(21));

    fs::remove_file(&folder).unwrap();
    hand.press(key::A);
    assert!(
        matches!(hand.app.view, View::Slots(_)),
        "{:?}",
        hand.app.message
    );
    assert_eq!(card.saves(SMALL), [Some(10), Some(21), None, None]);
}

// ---- Sharing ----------------------------------------------------------------------------------

/// A card that shares its saves, with GBA games that were never played.
fn sharing(server: &server::Server) -> Card {
    let card = Card::sharing(server);
    fill_gba(card.root(), 9);
    for at in 0..9 {
        let _ = fs::remove_file(card.slot(at, 0));
    }
    let mut config = card.config();
    config.gba_folder = Some(GBA_FOLDER.into());
    config.console = Console::Gba;
    config.save(card.root()).unwrap();
    card
}

fn shared_key(at: usize) -> String {
    let rom = gba_rom(at);
    conchiglia_core::gba::key(&rom[..], |_| true)
        .unwrap()
        .unwrap()
}

#[test]
fn a_gba_save_travels_like_any_other() {
    let server = server();
    let [first, second] = [(); 2].map(|()| sharing(&server));
    let desks = [first.desk(), second.desk()];
    // As an emulator on a computer leaves it, with the time of a clock at the end.
    let mut save = progress(7, 131_072);
    save.extend([9; 16]);
    write(&first.slot(LARGE, 0), &save, 3);
    let hand = Hand::new(&desks[0]);
    assert_eq!(hand.app.message, Some(done(&hand, 1, 0)));
    let key = shared_key(LARGE);
    let sent = server.memory().last(&key).unwrap().1.clone();
    assert_eq!(sent, Format::Emulator.decode(save.clone()).unwrap());

    // The other one only reads the game that has something on the server.
    let mut hand = Hand::new(&desks[1]);
    assert_eq!(hand.app.message, Some(done(&hand, 0, 1)));
    hand.press(key::A);
    let known = hand.app.library.games.iter();
    assert_eq!(known.filter(|g| g.shared_key.is_some()).count(), 1);
    assert_eq!(second.saves(LARGE), [Some(7), None, None, None]);
    // It begins from there, with a file as long as the game wants.
    hand.go_to_gba(LARGE);
    hand.press(key::A);
    assert_eq!(desks[1].state().launched.len(), 1, "{:?}", hand.app.message);
    let there = fs::read(second.slot(LARGE, 0)).unwrap();
    assert_eq!(there, progress(7, 131_072));

    // Making it longer is no progress, so nothing is sent.
    let requests = |server: &server::Server| {
        let memory = server.memory();
        let sent = memory.requests.iter().filter(|r| !r.starts_with("GET"));
        sent.count()
    };
    let before = requests(&server);
    let hand = Hand::new(&desks[1]);
    assert_eq!((hand.app.message, requests(&server)), (None, before));
}

#[test]
fn slots_of_gba_games_are_shared_from_their_own_places() {
    let server = server();
    let card = sharing(&server);
    write(&card.slot(SMALL, 0), progress(10, 8192), 5);
    write(&card.slot(SMALL, 2), progress(20, 8192), 4);
    turn_off_while_playing(&card, SMALL, 2, 21);
    let key = shared_key(SMALL);
    let there = |slot| {
        let memory = server.memory();
        memory.last(&slots::key(&key, slot)).unwrap().1[0]
    };
    assert_eq!([there(0), there(2)], [10, 20]);
    // They are back before anything is sent.
    let desk = card.desk();
    let hand = Hand::new(&desk);
    assert_eq!(hand.app.message, Some(done(&hand, 1, 0)));
    assert_eq!([there(0), there(2)], [10, 21]);
    assert_eq!(card.saves(SMALL), [Some(10), None, Some(21), None]);
}

#[test]
fn synchronizing_now_is_for_both_consoles() {
    let server = server();
    let card = sharing(&server);
    let desk = card.desk();
    let mut hand = Hand::new(&desk);
    assert_eq!(hand.app.message, None);
    // Something new in both libraries.
    write(&card.slot(SMALL, 0), progress(10, 8192), 1);
    let ds = game_file(card.root(), 2).with_extension("sav");
    write(&ds, progress(5, 8192), 1);
    hand.setting(Setting::Now);
    // The games in the list are read again only when asked, but their saves are not known.
    assert_eq!(hand.app.message, Some(done(&hand, 1, 0)));
    hand.press(key::A);
    assert_eq!(hand.app.console, Some(Console::Gba));
    assert!(matches!(hand.app.view, View::Settings(Section::Cloud)));
    hand.press(key::B);
    // Reading them again also shares them.
    hand.setting(Setting::Reload);
    assert_eq!(hand.app.message, Some(done(&hand, 1, 0)));
    hand.press(key::A);
    hand.setting(Setting::Now);
    assert_eq!(
        hand.app.message.as_deref(),
        Some(hand.app.text().cloud_same)
    );
}

#[test]
fn b_stops_recognizing_a_gba_game() {
    let server = server();
    let card = sharing(&server);
    let mut rom = gba_rom(SMALL);
    rom.resize(24 << 20, 3);
    fs::write(gba_file(card.root(), SMALL), rom).unwrap();
    write(&card.slot(SMALL, 0), progress(10, 8192), 1);
    let desk = card.desk();
    desk.state().has_network = false;
    let mut hand = Hand::new(&desk);
    hand.press(key::A);
    desk.state().has_network = true;
    hand.go_to_gba(SMALL);
    let hand = Mutex::new(hand);
    with_b_meanwhile(&desk, || hand.lock().unwrap().app.sync_game());
    let mut hand = hand.into_inner().unwrap();
    let stopped = fill(hand.app.text().cloud_failed, hand.app.text().cloud_stopped);
    assert_eq!(hand.app.message, Some(stopped));
    assert!(server.memory().saves.is_empty());
    hand.press(key::A);
    // Without a key there are no slots to show.
    with_b_meanwhile(&desk, || hand.app.open_slots());
    assert!(matches!(hand.app.view, View::Games) && hand.app.message.is_none());
    hand.rest(1);
    hand.use_tool(Tool::Sync);
    assert_eq!(hand.app.message, Some(done(&hand, 1, 0)));
}

#[test]
fn recognizing_takes_memory() {
    let server = server();
    let card = sharing(&server);
    write(&card.slot(SMALL, 0), progress(10, 8192), 1);
    let desk = card.desk();
    desk.state().room = 400 << 10;
    let hand = Hand::new(&desk);
    let message = hand.app.message.unwrap();
    assert!(message.contains(GBA_GAMES[SMALL].0), "{message}");
    assert!(server.memory().saves.is_empty());
}

#[test]
fn a_launch_that_fails_leaves_the_saves_in_place() {
    let card = Card::gba(9);
    write(&card.slot(SMALL, 0), progress(10, 8192), 5);
    write(&card.slot(SMALL, 1), progress(20, 8192), 4);
    // The settings of Conchiglia GBA cannot be written.
    let settings = card.root().join(gba::SETTINGS);
    fs::create_dir(&settings).unwrap();
    let desk = card.desk();
    let mut hand = Hand::new(&desk);
    hand.go_to_gba(SMALL);
    hand.choose_slot(1);
    hand.app.compare_and_start();
    let failed = hand.app.text().launch_failed.split("{}").next().unwrap();
    assert!(hand.app.message.as_ref().unwrap().starts_with(failed));
    assert!(desk.state().launched.is_empty());
    assert_eq!(card.saves(SMALL), [Some(10), Some(20), None, None]);
}
