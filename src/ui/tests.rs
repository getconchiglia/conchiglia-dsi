//! What the user can do, from the buttons and the stylus to what is on the card.

use std::cmp::Ordering;
use std::collections::BTreeSet;
use std::fs;
use std::path::{Path, PathBuf};
use std::thread;
use std::time::Duration;

use conchiglia_core::library::{SortMode, searchable};
use conchiglia_core::nds::{Language, synthetic_rom};
use conchiglia_core::sound::Sound;
use conchiglia_core::store::{self, Stats};
use tempfile::TempDir;

use super::*;
use crate::demo::{self, FOLDER, Hand, NOW, game_file};
use crate::system::desk::Desk;
use crate::tweaks;
use crate::ui::tools::Tool;

mod covers;
mod gba;
mod server;
mod sharing;
mod tools;
mod updates;

/// A card with the package and some games, that the launcher has already been told about.
struct Card(TempDir);

impl Card {
    fn new(games: usize) -> Self {
        let card = Self(tempfile::tempdir().unwrap());
        demo::fill(card.root(), games);
        card.configure(|_| {});
        card
    }

    fn root(&self) -> &Path {
        self.0.path()
    }

    fn configure(&self, change: impl FnOnce(&mut Config)) {
        let mut config = Config {
            folder: Some(FOLDER.into()),
            ..Config::default()
        };
        change(&mut config);
        config.save(self.root()).unwrap();
    }

    fn config(&self) -> Config {
        Config::load(self.root())
    }

    fn desk(&self) -> Desk {
        Desk::new(self.root(), Language::English, NOW)
    }
}

impl Hand<'_> {
    fn title(&self) -> String {
        let game = self.app.selected_game().expect("there are games");
        game.title(self.app.language()).lines().collect()
    }

    fn titles(&self) -> Vec<String> {
        let games = self.app.library.games.iter();
        games.map(|g| g.title(self.app.language())).collect()
    }

    fn selected(&self) -> usize {
        self.app.games.selected
    }

    /// The labels on the lower screen.
    fn labels(&self) -> Vec<&'static str> {
        let hints = self.app.hints();
        hints.items.iter().map(|(hint, ..)| hint.label).collect()
    }

    /// Touches the hint with this button, for some frames.
    fn tap_hint(&mut self, key: &str, frames: usize) {
        let hints = self.app.hints();
        let hint = hints.items.iter().find(|(hint, ..)| hint.key == key);
        let (_, left, width) = hint.expect("the button is there");
        self.tap(left + width / 2, hints.middle, frames);
    }

    fn use_tool(&mut self, tool: Tool) {
        let tools = self.app.tools();
        let found = tools.iter().find(|(there, _)| *there == tool);
        let (_, x) = found.unwrap_or_else(|| panic!("no {tool:?}: {:?}", self.app.message));
        self.tap(x + 10, 10, 3);
    }

    fn sounds(&self) -> Vec<Sound> {
        std::mem::take(&mut self.desk.state().sounds)
    }

    /// Goes to a place in what is shown, one direction after the other.
    fn move_to(&mut self, to: usize, at: impl Fn(&App) -> (usize, usize)) {
        for _ in 0..30 {
            let (selected, columns) = at(&self.app);
            let rows = (selected / columns).cmp(&(to / columns));
            let direction = match rows.then(selected.cmp(&to)) {
                Ordering::Equal => return,
                Ordering::Less if rows.is_eq() => key::RIGHT,
                Ordering::Greater if rows.is_eq() => key::LEFT,
                Ordering::Less => key::DOWN,
                Ordering::Greater => key::UP,
            };
            self.press(direction);
        }
        panic!("there is no place {to}: {:?}", self.app.message);
    }

    /// Goes to a row of a list, and presses a button there.
    fn at_row(&mut self, row: usize, key: u32) {
        self.move_to(row, |app| (app.list.selected, app.cells().0.columns));
        self.press(key);
    }

    /// Picks one of the names in the window that is open.
    fn choose(&mut self, name: &str) {
        let names = &self.app.choice.as_ref().expect("nothing to choose").names;
        let at = names.iter().position(|n| *n == name);
        let at = at.unwrap_or_else(|| panic!("{name} is not in {names:?}"));
        self.move_to(at, |app| {
            let choice = app.choice.as_ref().unwrap();
            (choice.place.selected, choice.grid.columns)
        });
        self.press(key::A);
        assert!(self.app.choice.is_none());
    }

    /// Selects the game in the file with this number.
    fn go_to(&mut self, at: usize) {
        self.go_to_file(&game_file(&self.app.root, at));
    }

    fn go_to_file(&mut self, file: &Path) {
        let mut games = self.app.library.games.iter();
        let index = games.position(|game| game.path == file);
        let index = index.unwrap_or_else(|| panic!("no such game: {:?}", self.app.message));
        self.app.select_game(index);
        self.rest(1);
    }

    /// Goes to a setting from wherever it is, through the pages.
    fn go_to_setting(&mut self, setting: Setting) {
        if matches!(self.app.view, View::Settings(_)) {
            self.press(key::X);
        }
        self.press(key::X);
        let mut path = vec![setting];
        while path[0].section() != Section::All {
            path.insert(0, Setting::Open(path[0].section()));
        }
        for (at, setting) in path.iter().enumerate() {
            let there = self.app.settings().iter().position(|s| s == setting);
            let there = there.unwrap_or_else(|| panic!("{setting:?} is not there"));
            let is_last = at + 1 == path.len();
            self.at_row(there, if is_last { 0 } else { key::A });
        }
    }

    /// The same, and uses it.
    fn setting(&mut self, setting: Setting) {
        self.go_to_setting(setting);
        self.press(key::A);
    }

    /// Goes to a setting of the selected game, from its first page.
    fn tweak(&mut self, row: tweaks::Row) {
        let rows = |hand: &Self| match &hand.app.view {
            View::Tweaks(_, rows) => rows.clone(),
            _ => panic!("not in the settings of a game"),
        };
        if !rows(self).contains(&row) {
            if !rows(self)
                .iter()
                .any(|row| matches!(row, tweaks::Row::Open(_)))
            {
                self.press(key::B);
            }
            let parts = [Part::Languages, Part::Speed];
            let part = parts
                .into_iter()
                .find(|p| tweaks::rows(*p, false).contains(&row));
            let open = tweaks::Row::Open(part.unwrap());
            let at = rows(self).iter().position(|r| *r == open);
            self.at_row(at.unwrap(), key::A);
        }
        let at = rows(self).iter().position(|r| *r == row);
        self.at_row(at.unwrap(), key::A);
    }
}

/// Presses B a few frames after some work has begun, and holds it until the end.
fn with_b_meanwhile<T>(desk: &Desk, work: impl FnOnce() -> T) -> T {
    let end = desk.state().frames + 3;
    thread::scope(|scope| {
        scope.spawn(|| {
            while desk.state().frames < end {
                thread::sleep(Duration::from_micros(100));
            }
            desk.state().input.held = key::B;
        });
        let result = work();
        desk.state().input.held = 0;
        result
    })
}

// ---- Opening the program --------------------------------------------------------------------

#[test]
fn asks_for_the_folder_the_first_time() {
    let card = Card::new(4);
    fs::remove_file(card.root().join("_nds/conchiglia/config.json")).unwrap();
    let desk = card.desk();
    let mut hand = Hand::new(&desk);
    assert!(matches!(hand.app.view, View::Games));
    assert_eq!(hand.labels(), ["Choose folder", "Quit"]);
    hand.press(key::A);
    let View::Folders(list) = &hand.app.view else {
        panic!("not asked");
    };
    assert_eq!(list.browser.folders, ["_nds", FOLDER]);
    assert_eq!(list.browser.roms, 0, "the launcher itself is not a game");
    assert_eq!(hand.labels(), ["Open", "Back", "Use this"]);
    hand.press(key::B);
    assert!(matches!(hand.app.view, View::Games));
    hand.press(key::A);
    hand.at_row(1, key::A);
    assert_eq!(hand.labels(), ["Back", "Use this"]);
    hand.press(key::X);
    assert!(matches!(hand.app.view, View::Games));
    assert_eq!(hand.app.library.games.len(), 4);
    assert_eq!(card.config().folder.as_deref(), Some(Path::new(FOLDER)));
}

#[test]
fn a_folder_that_is_gone_is_asked_for_again() {
    let card = Card::new(1);
    card.configure(|config| config.folder = Some("Gone".into()));
    let desk = card.desk();
    let mut hand = Hand::new(&desk);
    let missing = fill(hand.app.text().folder_missing, "DS");
    assert_eq!(hand.app.message, Some(missing));
    assert_eq!(hand.sounds(), [Sound::Error]);
    hand.press(key::A);
    assert!(hand.app.message.is_none());
    assert!(matches!(hand.app.view, View::Folders(_)));
}

#[test]
fn without_a_card_it_can_only_quit() {
    let folder = tempfile::tempdir().unwrap();
    let desk = Desk::new(&folder.path().join("none"), Language::English, NOW);
    let mut hand = Hand::new(&desk);
    assert!(matches!(hand.app.view, View::Blocked(Trouble::Missing)));
    assert_eq!(hand.labels(), ["Quit"]);
    for key in [key::B, key::X, key::Y, key::SELECT, key::DOWN, key::R] {
        assert_eq!(hand.press(key), Flow::Stay);
    }
    assert!(matches!(hand.app.view, View::Blocked(_)) && hand.app.asking.is_none());
    assert_eq!(hand.press(key::A), Flow::Quit);
}

#[test]
fn names_the_file_that_is_missing() {
    let card = Card::new(3);
    fs::remove_file(card.root().join(crate::bootstrap::PROGRAM)).unwrap();
    let desk = card.desk();
    let mut hand = Hand::new(&desk);
    let message = hand.app.message.clone().unwrap();
    assert!(
        message.contains("_nds/conchiglia/bootstrap.nds"),
        "{message}"
    );
    hand.press(key::A);
    // The library can still be viewed, but not played.
    hand.press(key::RIGHT);
    assert_eq!(hand.selected(), 1);
    hand.press(key::A);
    assert_eq!(hand.app.message, Some(message));
    assert!(desk.state().launched.is_empty());
}

#[test]
fn an_unreadable_game_does_not_prevent_using_the_others() {
    let card = Card::new(3);
    fs::write(game_file(card.root(), 7), [0; 100]).unwrap();
    let desk = card.desk();
    let mut hand = Hand::new(&desk);
    let message = hand.app.message.clone().unwrap();
    assert_eq!(message, fill(hand.app.text().unreadable, 1));
    hand.press(key::A);
    assert_eq!(hand.app.library.games.len(), 3);
    // It is still there: it may only be a card that is failing.
    assert!(game_file(card.root(), 7).is_file());
}

#[test]
fn b_stops_the_reading() {
    let card = Card::new(400);
    let desk = card.desk();
    let mut hand = with_b_meanwhile(&desk, || Hand::new(&desk));
    let found = hand.app.library.games.len();
    assert!(found < 400, "{found}");
    assert!(hand.app.message.is_some());
    hand.press(key::A);
    // The rest is read when asked again.
    hand.setting(Setting::Reload);
    assert_eq!(hand.app.library.games.len(), 400);
    assert!(hand.app.message.is_none());
}

#[test]
fn the_power_button_closes_at_once() {
    let card = Card::new(400);
    let desk = card.desk();
    // While the games are read, too.
    desk.state().input.is_closing = true;
    let mut hand = Hand::new(&desk);
    assert!(hand.app.library.games.is_empty());
    assert_eq!(hand.press(0), Flow::Quit);

    desk.state().input.is_closing = false;
    let mut hand = Hand::new(&desk);
    assert_eq!(hand.press(0), Flow::Stay);
    hand.press(key::X);
    desk.state().input.is_closing = true;
    assert_eq!(hand.press(0), Flow::Quit);
}

// ---- Library --------------------------------------------------------------------------------

#[test]
fn begins_with_the_first_game_or_with_the_last_played() {
    let card = Card::new(30);
    let desk = card.desk();
    let hand = Hand::new(&desk);
    assert_eq!(hand.selected(), 0);
    assert_eq!(hand.title(), "Atlas of Small Islands");
    let sorted = hand.titles();
    assert!(sorted.is_sorted_by_key(|title| searchable(title)));

    let mut stats = Stats::default();
    for (at, hours) in [(9, 50), (22, 1), (4, 20)] {
        let game = Game::load(game_file(card.root(), at)).unwrap();
        stats.record(&game.key(), NOW - hours * 3600, Duration::ZERO);
    }
    store::save(&stats_file(card.root()), &stats).unwrap();
    let hand = Hand::new(&desk);
    assert_eq!(hand.title(), "Underground Orchestra");
    // It is on the screen already.
    let (x, _) = GAMES.position(hand.selected(), hand.app.games.scroll);
    assert!((0.0..=200.0).contains(&x), "{x}");
}

#[test]
fn y_changes_the_order() {
    let card = Card::new(30);
    let mut stats = Stats::default();
    for (at, hours) in [(9, 50), (22, 1), (4, 20)] {
        let game = Game::load(game_file(card.root(), at)).unwrap();
        stats.record(&game.key(), NOW - hours * 3600, Duration::ZERO);
    }
    store::save(&stats_file(card.root()), &stats).unwrap();
    let desk = card.desk();
    let mut hand = Hand::new(&desk);
    assert_eq!(hand.app.tool_name(Tool::Sort), "Recent");
    hand.press(key::Y);
    assert_eq!(hand.selected(), 0);
    // A save written yesterday counts too.
    let first = ["Underground Orchestra", "Kart Festival", "Star Courier DX"];
    assert_eq!(hand.titles()[..3], first);
    assert_eq!(hand.app.tool_name(Tool::Sort), "A–Z");
    assert_eq!(card.config().sort, SortMode::Recent);
    hand.press(key::Y);
    assert_eq!(hand.title(), "Atlas of Small Islands");
    assert_eq!(card.config().sort, SortMode::Title);
}

#[test]
fn an_empty_folder_leads_to_another() {
    let card = Card::new(0);
    let desk = card.desk();
    let mut hand = Hand::new(&desk);
    assert_eq!(hand.labels(), ["Choose folder", "Quit"]);
    for key in [key::B, key::Y, key::SELECT, key::DOWN, key::R, key::L] {
        hand.press(key);
        assert!(matches!(hand.app.view, View::Games) && hand.app.asking.is_none());
        assert!(hand.app.message.is_none());
    }
    hand.tap_hint("A", 3);
    let View::Folders(list) = &hand.app.view else {
        panic!("not asked");
    };
    assert_eq!(list.browser.current(), Path::new(FOLDER));
}

#[test]
fn homebrew_is_hidden_until_asked_for() {
    let card = Card::new(3);
    let mut program = synthetic_rom("HOMEBREW", "####", "A tool\nSomeone", 0);
    let sum = crc(&program[..0x15E]).to_le_bytes();
    program[0x15E..0x160].copy_from_slice(&sum);
    let file = card.root().join(FOLDER).join("tool.nds");
    fs::write(&file, program).unwrap();
    let desk = card.desk();
    let mut hand = Hand::new(&desk);
    assert_eq!(hand.app.library.games.len(), 3);
    hand.setting(Setting::Homebrew);
    assert!(card.config().homebrew);
    assert_eq!(hand.app.library.games.len(), 4);
    while hand.title() != "A tool" {
        hand.press(key::RIGHT);
    }
    // It has no settings, no cheats and no slots.
    for tool in [Tool::Tweaks, Tool::Cheats] {
        hand.use_tool(tool);
        assert_eq!(
            hand.app.message.as_deref(),
            Some(hand.app.text().tweaks_homebrew)
        );
        hand.press(key::A);
        assert!(matches!(hand.app.view, View::Games));
    }
}

/// CRC-16 with the polynomial of the header.
fn crc(bytes: &[u8]) -> u16 {
    bytes.iter().fold(0xFFFF, |sum, byte| {
        (0..8).fold(sum ^ u16::from(*byte), |sum, _| {
            (sum >> 1) ^ if sum & 1 == 1 { 0xA001 } else { 0 }
        })
    })
}

// ---- Buttons and stylus -----------------------------------------------------------------------

#[test]
fn the_buttons_go_through_the_games() {
    let card = Card::new(30);
    let desk = card.desk();
    let mut hand = Hand::new(&desk);
    let steps = [
        (key::RIGHT, 1),
        (key::DOWN, 6),
        (key::LEFT, 5),
        (key::R, 20),
        (key::R, 29),
        (key::L, 14),
        (key::UP, 9),
        (key::UP, 4),
    ];
    for (key, to) in steps {
        hand.sounds();
        hand.press(key);
        assert_eq!(hand.selected(), to, "{key:#x}");
        assert_eq!(hand.sounds(), [Sound::Move]);
    }
    // Held, it goes on until the end of the row, across the pages, and stays there.
    hand.hold(key::RIGHT, 300);
    assert_eq!(hand.selected(), 19);
}

#[test]
fn a_tap_only_selects_a_game() {
    let card = Card::new(30);
    let desk = card.desk();
    let mut hand = Hand::new(&desk);
    let (x, y) = GAMES.position(8, 0.0);
    let middle = (x as i32 + 22, y as i32 + 22);
    for _ in 0..3 {
        hand.tap(middle.0, middle.1, 4);
        assert_eq!(hand.selected(), 8);
    }
    assert_eq!(hand.sounds(), [Sound::Ready, Sound::Move]);
    // Between two games there is nothing.
    hand.tap(48, 46, 4);
    assert_eq!(hand.selected(), 8);
    assert!(desk.state().launched.is_empty());
    assert!(matches!(hand.app.view, View::Games));
}

#[test]
fn the_hints_are_buttons() {
    let card = Card::new(30);
    let desk = card.desk();
    let mut hand = Hand::new(&desk);
    hand.press(key::X);
    hand.tap_hint("B", 3);
    assert!(matches!(hand.app.view, View::Games));
    hand.tap_hint("START", 3);
    assert!(matches!(hand.app.asking, Some(Ask::Quit)));
    hand.tap_hint("B", 3);
    assert!(hand.app.asking.is_none());
    hand.tap_hint("A", 3);
    assert_eq!(desk.state().launched.len(), 1);
}

#[test]
fn every_target_can_be_touched() {
    let card = Card::new(30);
    for language in LANGUAGES {
        card.configure(|config| config.language = Some(language));
        let desk = card.desk();
        let mut hand = Hand::new(&desk);
        let check = |hand: &Hand| {
            let hints = hand.app.hints();
            assert!((156..192).contains(&hints.middle) || hand.app.asking.is_some());
            let mut end = 0;
            for (hint, left, width) in &hints.items {
                let name = format!("{} in {language:?}", hint.label);
                assert!(*left >= end + 4, "{name} is too close");
                assert!(*width >= 24, "{name} is too narrow");
                assert_eq!(hints.at(left + width / 2, hints.middle), Some(hint.action));
                end = left + width;
            }
            assert!(end <= 252, "{language:?}: {end}");
        };
        check(&hand);
        hand.press(key::SELECT);
        check(&hand);
        hand.press(key::B);
        hand.press(key::X);
        check(&hand);
        hand.press(key::B);
        hand.press(key::START);
        check(&hand);
        hand.press(key::B);
        hand.use_tool(Tool::Slots);
        hand.press(key::DOWN);
        check(&hand);
    }
}

#[test]
fn quits_only_after_confirmation() {
    let card = Card::new(3);
    let desk = card.desk();
    let mut hand = Hand::new(&desk);
    for no in [key::B, key::START, key::SELECT] {
        assert_eq!(hand.press(key::START), Flow::Stay);
        assert!(matches!(hand.app.asking, Some(Ask::Quit)));
        assert_eq!(hand.press(no), Flow::Stay);
        assert!(hand.app.asking.is_none());
    }
    hand.press(key::START);
    assert_eq!(hand.press(key::A), Flow::Quit);
}

#[test]
fn deletes_only_after_holding_x() {
    let card = Card::new(6);
    let desk = card.desk();
    let mut hand = Hand::new(&desk);
    // The one at 1 has a save.
    let rom = game_file(card.root(), 1);
    hand.go_to(1);
    let at = hand.selected();
    let next = hand.titles().get(at + 1).cloned();
    hand.press(key::SELECT);
    assert!(matches!(hand.app.asking, Some(Ask::Delete(0))));
    // Pressing it by habit is not enough, nor is holding for less.
    hand.press(key::A);
    hand.hold(key::X, 89);
    assert!(rom.is_file() && matches!(hand.app.asking, Some(Ask::Delete(89))));
    hand.rest(1);
    assert!(matches!(hand.app.asking, Some(Ask::Delete(0))));
    hand.hold(key::X, 90);
    assert!(hand.app.asking.is_none());
    assert!(!rom.exists());
    assert!(rom.with_extension("sav").is_file());
    assert_eq!(hand.app.library.games.len(), 5);
    assert_eq!(Some(hand.title()), next);

    // The same with the stylus, and it does not touch what is behind.
    hand.press(key::SELECT);
    let selected = hand.selected();
    hand.tap_hint("X", 60);
    assert_eq!(hand.app.library.games.len(), 5);
    hand.tap_hint("X", 95);
    assert_eq!(hand.app.library.games.len(), 4);
    assert_eq!(hand.selected(), selected.min(3));
    assert!(matches!(hand.app.view, View::Games));

    // Down to the last one.
    for left in (0..4).rev() {
        hand.rest(1);
        hand.press(key::SELECT);
        hand.hold(key::X, 90);
        assert_eq!(hand.app.library.games.len(), left);
    }
    assert_eq!(hand.labels(), ["Choose folder", "Quit"]);
}

// ---- Starting a game --------------------------------------------------------------------------

/// A value in the settings of nds-bootstrap.
fn value(card: &Card, key: &str) -> String {
    let settings = fs::read_to_string(card.root().join("_nds/nds-bootstrap.ini")).unwrap();
    let mut found = settings.lines().filter_map(|line| line.split_once(" = "));
    let (_, value) = found.find(|(name, _)| *name == key).expect(key);
    value.to_owned()
}

#[test]
fn starts_a_game() {
    let card = Card::new(6);
    let desk = card.desk();
    let mut hand = Hand::new(&desk);
    hand.go_to(2);
    hand.sounds();
    hand.press(key::A);
    let program = card.root().join(crate::bootstrap::PROGRAM);
    assert_eq!(desk.state().launched, [program]);
    assert_eq!(hand.sounds(), [Sound::Play, Sound::Error]);
    // The only place where there is no DSi mode is an emulator.
    let text = hand.app.text();
    let message = fill(text.launch_failed, text.needs_dsi);
    assert_eq!(hand.app.message, Some(message));

    assert_eq!(value(&card, "NDS_PATH"), "sd:/Giochi DS/002.nds");
    assert_eq!(value(&card, "SAV_PATH"), "sd:/Giochi DS/saves/002.sav");
    assert_eq!(value(&card, "QUIT_PATH"), "sd:/conchiglia-dsi.nds");
    // From the list of games that fail with a faster processor.
    assert_eq!(value(&card, "DSI_MODE"), "0");
    let save = card.root().join(FOLDER).join("saves/002.sav");
    assert_eq!(fs::metadata(save).unwrap().len(), 512 * 1024);

    // Opened again, it begins from there.
    let hand = Hand::new(&desk);
    assert_eq!(hand.title(), "Puzzle Orchard");
    let stats: Stats = store::load(&stats_file(card.root()));
    let key = hand.app.selected_game().unwrap().key();
    assert_eq!(stats.get(&key).unwrap().last_played, NOW);
}

#[test]
fn homebrew_starts_by_itself_or_with_help() {
    let card = Card::new(0);
    card.configure(|config| config.homebrew = true);
    let file = |name: &str| card.root().join(FOLDER).join(name);
    for (name, for_dsi) in [("Old", 0), ("New", 2)] {
        let title = format!("{name}\nSomeone");
        let mut program = synthetic_rom("HOMEBREW", "####", &title, 0);
        program[0x12] = for_dsi;
        let sum = crc(&program[..0x15E]).to_le_bytes();
        program[0x15E..0x160].copy_from_slice(&sum);
        fs::write(file(&format!("{name}.nds")), program).unwrap();
    }
    let desk = card.desk();
    let mut hand = Hand::new(&desk);
    assert_eq!(hand.titles().len(), 2);
    hand.press(key::A);
    hand.press(key::A);
    hand.press(key::RIGHT);
    hand.press(key::A);
    let helper = card.root().join(crate::homebrew::PROGRAM);
    assert_eq!(desk.state().launched, [file("New.nds"), helper]);
    assert_eq!(value(&card, "NDS_PATH"), "sd:/Giochi DS/Old.nds");
    // No saves are made for them.
    assert!(!file("saves").exists());
}

// ---- Slots ------------------------------------------------------------------------------------

/// Types a name with the keys of the console, and confirms it.
fn type_name(hand: &mut Hand, keys: &[usize]) {
    assert!(matches!(hand.app.view, View::Typing(_)));
    for key in keys {
        let (x, y, _) = keyboard::position(*key);
        hand.tap(x as i32 + 11, y as i32 + 11, 3);
    }
    hand.press(key::X);
}

fn slot_names(hand: &Hand) -> Vec<String> {
    let View::Slots(list) = &hand.app.view else {
        panic!("not in the slots");
    };
    let names = list.slots.iter();
    names
        .map(|s| hand.app.slot_name(s.number, s.name.as_deref()))
        .collect()
}

#[test]
fn slots_keep_their_own_progress() {
    let card = Card::new(6);
    let desk = card.desk();
    let mut hand = Hand::new(&desk);
    let first = game_file(card.root(), 4).with_extension("sav");
    let second = slots::file(&first, 1).unwrap();
    hand.go_to(4);
    // Only one is in use, so nothing is asked, unless with its tool.
    hand.press(key::A);
    assert_eq!(desk.state().launched.len(), 1);
    assert_eq!(value(&card, "SAV_PATH"), "sd:/Giochi DS/004.sav");
    hand.press(key::A);
    hand.use_tool(Tool::Slots);
    assert_eq!(slot_names(&hand), ["Main"]);

    // A new one. It is the one in use from then on.
    hand.at_row(1, key::A);
    type_name(&mut hand, &[10, 11]);
    assert_eq!(slot_names(&hand), ["Main", "Qw"]);
    assert_eq!(hand.app.list.selected, 1);
    hand.press(key::A);
    assert_eq!(desk.state().launched.len(), 2);
    assert_eq!(value(&card, "SAV_PATH"), "sd:/Giochi DS/saves/004.sav1");
    assert_eq!(
        fs::read(&first).unwrap(),
        [5; 512],
        "the first is as it was"
    );
    assert_eq!(fs::metadata(&second).unwrap().len(), 512 * 1024);
    fs::write(&second, [9; 512]).unwrap();

    // Now there is a choice, and the last one is already selected.
    let mut hand = Hand::new(&desk);
    assert_eq!(hand.title(), "Kart Festival");
    hand.press(key::A);
    assert_eq!(slot_names(&hand), ["Main", "Qw"]);
    assert_eq!(hand.app.list.selected, 1);
    hand.press(key::UP);
    hand.press(key::A);
    assert_eq!(value(&card, "SAV_PATH"), "sd:/Giochi DS/004.sav");
    assert_eq!(fs::read(&first).unwrap(), [5; 512]);
    assert_eq!(fs::read(&second).unwrap(), [9; 512]);
}

#[test]
fn slots_can_be_named_and_deleted() {
    let card = Card::new(12);
    demo::history(card.root(), Language::English);
    let desk = card.desk();
    let mut hand = Hand::new(&desk);
    let second = slots::file(&game_file(card.root(), demo::VOYAGES), 2).unwrap();
    assert!(second.is_file());
    hand.use_tool(Tool::Slots);
    assert_eq!(slot_names(&hand), ["Main", "Anna"]);
    // The first can have a name too.
    hand.press(key::X);
    type_name(&mut hand, &[10]);
    assert_eq!(slot_names(&hand), ["Q", "Anna"]);

    // Deleting takes as long as for a game.
    hand.at_row(1, key::Y);
    hand.hold(key::X, 89);
    hand.rest(1);
    assert!(second.is_file());
    hand.hold(key::X, 90);
    assert!(!second.exists());
    // The progress is never gone for good.
    let backup = PathBuf::from(format!("{}.bak", second.display()));
    assert_eq!(fs::read(backup).unwrap(), [2; 512]);
    assert_eq!(slot_names(&hand), ["Q"]);
    assert_eq!(hand.app.selected_tweaks().save_slot, 0);
    hand.press(key::B);
    assert!(matches!(hand.app.view, View::Games));
    assert!(desk.state().launched.is_empty());
}

#[test]
fn there_are_at_most_ten_slots() {
    let card = Card::new(6);
    let desk = card.desk();
    let mut hand = Hand::new(&desk);
    hand.go_to(1);
    hand.use_tool(Tool::Slots);
    for number in 1..10 {
        hand.at_row(number, key::A);
        type_name(&mut hand, &[number - 1]);
    }
    let names = slot_names(&hand);
    assert_eq!(names[..3], ["Main", "1", "2"]);
    assert_eq!(names.len(), 10);
    // There is no row to add another.
    hand.press(key::DOWN);
    assert_eq!(hand.app.list.selected, 9);
    // One that was never played is there because of its name.
    hand.press(key::Y);
    hand.hold(key::X, 90);
    assert_eq!(slot_names(&hand).len(), 9);
}

// ---- Settings of a game -----------------------------------------------------------------------

fn row_of(row: tweaks::Row) -> usize {
    let rows = tweaks::rows(Part::All, false);
    rows.iter().position(|r| *r == row).unwrap()
}

#[test]
fn settings_of_a_game_are_its_own() {
    let card = Card::new(6);
    let desk = card.desk();
    let mut hand = Hand::new(&desk);
    hand.go_to(4);
    hand.press(key::B);
    let text = hand.app.text();
    let choices = [
        (tweaks::Row::Language, Language::Italian.label()),
        (tweaks::Row::Region, text.europe),
        (tweaks::Row::BoostCpu, text.on),
        (tweaks::Row::BoostVram, text.on),
        (tweaks::Row::CardReadDma, text.off),
        (tweaks::Row::AsyncCardRead, text.full),
    ];
    for (row, name) in choices {
        hand.tweak(row);
        hand.choose(name);
    }
    hand.press(key::B);
    hand.tweak(tweaks::Row::DsiMode);
    hand.choose(text.off);
    // A becomes B, and B becomes A.
    hand.tweak(tweaks::Row::Keys);
    assert!(matches!(hand.app.view, View::Keys));
    hand.press(key::A);
    hand.choose("B");
    hand.press(key::B);
    assert_eq!(hand.app.list.selected, row_of(tweaks::Row::Keys));
    hand.press(key::B);
    hand.press(key::A);
    let keys = [
        "LANGUAGE",
        "REGION",
        "USE_ROM_REGION",
        "DSI_MODE",
        "BOOST_CPU",
        "BOOST_VRAM",
        "CARD_READ_DMA",
        "ASYNC_CARD_READ",
        "REMAPPED_KEY_A",
        "REMAPPED_KEY_B",
    ];
    let values = || keys.map(|key| value(&card, key)).join(" ");
    assert_eq!(values(), "4 2 0 0 1 1 0 2 1 0");

    // Another game does not get them.
    let mut hand = Hand::new(&desk);
    hand.go_to(5);
    hand.press(key::A);
    let usual = "-1 -1 1 1 0 0 1 1 0 1";
    assert_eq!(values(), usual);

    // They are still there, until they are all put back.
    let mut hand = Hand::new(&desk);
    hand.go_to(4);
    hand.press(key::A);
    assert_eq!(values(), "4 2 0 0 1 1 0 2 1 0");
    hand.press(key::A);
    hand.press(key::B);
    assert_eq!(hand.labels(), ["Open", "Reset", "Back"]);
    hand.press(key::Y);
    assert_eq!(hand.labels(), ["Open", "Back"]);
    hand.press(key::B);
    hand.press(key::A);
    assert_eq!(values(), usual);
}

#[test]
fn everything_that_can_be_chosen_is_in_a_window() {
    let card = Card::new(3);
    let desk = card.desk();
    let mut hand = Hand::new(&desk);
    hand.press(key::B);
    hand.tweak(tweaks::Row::Language);
    let text = hand.app.text();
    let choice = hand.app.choice.as_ref().unwrap();
    assert_eq!((choice.names[0], choice.now), (text.auto, Some(0)));
    assert_eq!(choice.names.len(), 1 + tweaks::GameLanguage::ALL.len());
    assert_eq!(hand.labels(), ["Choose", "Cancel"]);
    // The one that is there already changes nothing, and neither does B.
    hand.press(key::A);
    assert!(hand.app.choice.is_none() && hand.app.selected_tweaks().is_automatic());
    hand.press(key::A);
    hand.press(key::DOWN);
    hand.press(key::B);
    assert!(hand.app.choice.is_none() && hand.app.selected_tweaks().is_automatic());
    // The stylus does the same, and beside the window it closes it.
    hand.press(key::A);
    let choice = hand.app.choice.as_ref().unwrap();
    let (window, (x, y)) = (choice.window, choice.grid.position(3, 0.0));
    hand.tap(window.x + 20, window.y + 6, 3);
    assert!(hand.app.choice.is_some());
    hand.tap(x as i32 + 30, y as i32 + 8, 3);
    let chosen = hand.app.selected_tweaks().value(tweaks::Row::Language);
    assert_eq!(chosen, tweaks::Row::Language.values(false)[3]);
    hand.press(key::A);
    assert_eq!(hand.app.choice.as_ref().unwrap().now, Some(3));
    hand.tap(4, window.y + 40, 3);
    assert!(hand.app.choice.is_none());
    assert_eq!(
        hand.app.selected_tweaks().value(tweaks::Row::Language),
        chosen
    );
}

#[test]
fn every_window_is_inside_the_screen() {
    let card = Card::new(3);
    let desk = card.desk();
    let hand = Hand::new(&desk);
    for count in 1..=12 {
        let names = vec![hand.app.text().auto; count];
        let what = settings::What::Key(0);
        let Choice { grid, window, .. } = Choice::new(what, names, Some(count - 1));
        assert!(
            window.y >= 4 && window.y + window.height <= 188,
            "{count}: {window:?}"
        );
        assert_eq!(grid.max_scroll(count), 0.0);
        let (x, y) = grid.position(count - 1, 0.0);
        let bottom = window.y + window.height - 26;
        assert!(y + grid.cell.1 <= bottom as f32, "{count}");
        assert!(
            x + grid.cell.0 <= (window.x + window.width - 9) as f32,
            "{count}"
        );
    }
}

#[test]
fn the_dsi_mode_is_forced_only_where_it_makes_sense() {
    let card = Card::new(3);
    let mut rom = demo::rom(20);
    rom[0x12] = 2;
    let file = game_file(card.root(), 20);
    demo::write(&file, rom, 1);
    let desk = card.desk();
    let mut hand = Hand::new(&desk);
    let mut seen = |at| {
        hand.go_to(at);
        hand.press(key::B);
        hand.tweak(tweaks::Row::DsiMode);
        let names = hand.app.choice.as_ref().unwrap().names.clone();
        hand.press(key::B);
        hand.press(key::B);
        names
    };
    let text = text::of(Language::English);
    assert_eq!(seen(1), [text.auto, text.forced, text.off]);
    // It already uses that mode, unless its file lacks a part.
    assert_eq!(seen(20), [text.auto, text.off]);
}

// ---- Cheats -----------------------------------------------------------------------------------

#[test]
fn cheats_reach_only_their_game() {
    let card = Card::new(6);
    let written = card.root().join("_nds/nds-bootstrap/cheatData.bin");
    let desk = card.desk();
    let mut hand = Hand::new(&desk);
    hand.go_to(3);
    // There is no database, and no server to ask.
    hand.use_tool(Tool::Cheats);
    let text = hand.app.text();
    assert_eq!(hand.app.message.as_deref(), Some(text.cheats_missing));
    hand.press(key::A);
    hand.press(key::B);
    hand.press(key::A);
    assert_eq!(hand.app.message.as_deref(), Some(text.cheats_missing));
    hand.press(key::A);
    assert!(matches!(hand.app.view, View::Tweaks(..)));
    hand.press(key::B);

    demo::cheats(card.root(), &game_file(card.root(), 3));
    hand.use_tool(Tool::Cheats);
    hand.press(key::A);
    // In the folder only one can be on.
    hand.at_row(2, key::A);
    hand.press(key::A);
    assert_eq!(hand.app.selected_tweaks().cheats.len(), 2);
    hand.at_row(1, key::A);
    assert_eq!(hand.app.selected_tweaks().cheats.len(), 2);
    // B leaves the folder, then the cheats.
    hand.press(key::B);
    assert_eq!(hand.app.list.selected, 2);
    hand.press(key::B);
    assert!(matches!(hand.app.view, View::Games));
    // They are also the first of its settings, and B leads back there.
    for key in [key::B, key::A] {
        hand.press(key);
    }
    assert!(matches!(hand.app.view, View::Cheats(_)));
    hand.at_row(2, key::A);
    hand.press(key::B);
    assert!(matches!(hand.app.view, View::Cheats(_)));
    hand.press(key::B);
    assert!(matches!(hand.app.view, View::Tweaks(..)));
    assert_eq!(hand.app.list.selected, row_of(tweaks::Row::Cheats));
    // To put the settings back leaves the cheats on.
    hand.tweak(tweaks::Row::BoostCpu);
    hand.choose(text.on);
    hand.press(key::B);
    hand.press(key::Y);
    assert!(hand.app.selected_tweaks().is_automatic());
    assert_eq!(hand.app.selected_tweaks().cheats.len(), 2);
    hand.press(key::B);
    assert!(matches!(hand.app.view, View::Games));

    hand.press(key::A);
    let bytes = fs::read(&written).unwrap();
    let words: Vec<_> = bytes.as_chunks().0.iter().collect();
    let words: Vec<_> = words.iter().map(|w| u32::from_le_bytes(**w)).collect();
    assert_eq!(words, [0x0200_0000, 999, 0x0200_0000, 4, 0xCF00_0000]);

    // Another game starts without, and that one says that it has none.
    let mut hand = Hand::new(&desk);
    hand.go_to(5);
    hand.press(key::A);
    assert!(!written.exists());
    hand.press(key::A);
    hand.use_tool(Tool::Cheats);
    assert_eq!(hand.app.message.as_deref(), Some(text.cheats_none));
}

#[test]
fn a_game_does_not_start_without_its_cheats() {
    let card = Card::new(6);
    demo::cheats(card.root(), &game_file(card.root(), 3));
    let desk = card.desk();
    let mut hand = Hand::new(&desk);
    hand.go_to(3);
    hand.use_tool(Tool::Cheats);
    hand.press(key::A);
    hand.press(key::B);
    fs::remove_file(card.root().join("_nds/conchiglia/usrcheat.dat")).unwrap();
    hand.press(key::A);
    let text = hand.app.text();
    assert_eq!(hand.app.message.as_deref(), Some(text.cheats_missing));
    assert!(desk.state().launched.is_empty());
}

// ---- Settings ---------------------------------------------------------------------------------

#[test]
fn changes_the_language() {
    let card = Card::new(5);
    let desk = card.desk();
    let mut hand = Hand::new(&desk);
    let game = hand.title();
    let mut seen = BTreeSet::new();
    for language in LANGUAGES.map(Some).into_iter().chain([None]) {
        hand.setting(Setting::Language);
        hand.choose(language.map_or(hand.app.text().automatic, Language::label));
        assert_eq!(hand.app.config.language, language);
        assert_eq!(card.config().language, language);
        seen.insert(hand.labels().concat());
    }
    assert_eq!(seen.len(), 5);
    assert_eq!(hand.title(), game);
}

#[test]
fn sounds_can_be_turned_off() {
    let card = Card::new(5);
    let desk = card.desk();
    let mut hand = Hand::new(&desk);
    hand.go_to_setting(Setting::Sounds);
    hand.sounds();
    hand.press(key::A);
    hand.press(key::X);
    hand.press(key::RIGHT);
    assert_eq!(hand.sounds(), []);
    assert!(!card.config().sounds);
    hand.setting(Setting::Sounds);
    assert_eq!(hand.sounds(), [Sound::Click]);
    assert!(card.config().sounds);
}

#[test]
fn chooses_another_folder() {
    let card = Card::new(5);
    let other = card.root().join("Others/Deep");
    demo::write(&other.join("one.nds"), demo::rom(12), 3);
    let desk = card.desk();
    let mut hand = Hand::new(&desk);
    hand.setting(Setting::Folder(Console::Ds));
    let current = |hand: &Hand| match &hand.app.view {
        View::Folders(list) => list.browser.current().to_owned(),
        _ => panic!("not choosing"),
    };
    // It begins where the games are, and going back selects the folder that was left.
    assert_eq!(current(&hand), Path::new(FOLDER));
    hand.press(key::B);
    assert_eq!(current(&hand), PathBuf::new());
    assert_eq!(hand.app.list.selected, 1);
    hand.press(key::B);
    assert!(matches!(hand.app.view, View::Settings(Section::Games)));
    assert_eq!(hand.app.list.selected, 0);
    assert_eq!(card.config().folder.as_deref(), Some(Path::new(FOLDER)));

    // With the stylus a tap opens.
    hand.setting(Setting::Folder(Console::Ds));
    hand.press(key::B);
    let (x, y) = LIST.position(2, 0.0);
    hand.tap(x as i32 + 40, y as i32 + 16, 3);
    assert_eq!(current(&hand), Path::new("Others"));
    hand.press(key::X);
    // Those in the folders inside count too.
    assert_eq!(hand.titles(), ["Rhythm Alley 2"]);
    assert_eq!(card.config().folder.as_deref(), Some(Path::new("Others")));
}

#[test]
fn reads_what_has_changed() {
    let card = Card::new(5);
    let desk = card.desk();
    let mut hand = Hand::new(&desk);
    demo::write(&game_file(card.root(), 9), demo::rom(9), 0);
    fs::remove_file(game_file(card.root(), 2)).unwrap();
    hand.setting(Setting::Reload);
    let titles = hand.titles();
    assert!(titles.contains(&"Moonlit Railway".to_owned()));
    assert!(!titles.contains(&"Puzzle Orchard".to_owned()));
}

#[test]
fn types_with_the_stylus_and_with_the_buttons() {
    let card = Card::new(1);
    let desk = card.desk();
    let mut hand = Hand::new(&desk);
    hand.setting(Setting::Server);
    let typed = |hand: &Hand| match &hand.app.view {
        View::Typing(typing) => typing.keyboard.text(),
        _ => panic!("not typing"),
    };
    let touch = |hand: &mut Hand, key: usize, frames| {
        let (x, y, _) = keyboard::position(key);
        hand.tap(x as i32 + 11, y as i32 + 11, frames);
    };
    // The keys of 1, 0, dot and 2.
    for key in [0, 9, 44, 1] {
        touch(&mut hand, key, 3);
    }
    assert_eq!(typed(&hand), "10.2");
    // Held, a letter is typed once, and the key that deletes goes on.
    touch(&mut hand, 11, 80);
    assert_eq!(typed(&hand), "10.2w");
    hand.press(key::Y);
    assert_eq!(typed(&hand), "10.2");
    hand.press(key::L);
    hand.press(key::A);
    // The key touched last is the selected one.
    assert_eq!(typed(&hand), "10.w2");
    touch(&mut hand, 39, 80);
    assert_eq!(typed(&hand), "2");
    // Cancelled, nothing is kept.
    hand.press(key::B);
    assert!(matches!(hand.app.view, View::Settings(Section::Account)));
    assert_eq!(card.config().cloud.server, "");
    hand.press(key::A);
    touch(&mut hand, 4, 3);
    hand.tap_hint("X", 3);
    assert!(matches!(hand.app.view, View::Settings(Section::Account)));
    assert!(card.config().cloud.server.ends_with('5'));
}

#[test]
fn b_goes_back_one_page_at_a_time() {
    let card = Card::new(2);
    let desk = card.desk();
    let mut hand = Hand::new(&desk);
    hand.go_to_setting(Setting::Token);
    for (section, from) in [
        (Section::Cloud, Section::Account),
        (Section::All, Section::Cloud),
    ] {
        hand.press(key::B);
        assert!(matches!(hand.app.view, View::Settings(shown) if shown == section));
        // It is where it was.
        assert_eq!(hand.app.setting(), Some(Setting::Open(from)));
    }
    hand.press(key::B);
    assert!(matches!(hand.app.view, View::Games));
    // X leaves them all at once.
    hand.go_to_setting(Setting::Token);
    hand.press(key::X);
    assert!(matches!(hand.app.view, View::Games));
}

#[test]
fn what_the_launcher_is_made_of_is_only_told() {
    let card = Card::new(2);
    let desk = card.desk();
    let mut hand = Hand::new(&desk);
    for setting in [Setting::Launcher, Setting::Bootstrap, Setting::Hypervisor] {
        hand.setting(setting);
        assert_eq!(hand.labels(), ["Back"]);
        assert!(matches!(hand.app.view, View::Settings(Section::About)));
        assert!(!hand.app.item(setting).value.is_empty());
    }
}
