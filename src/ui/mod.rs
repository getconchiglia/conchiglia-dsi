//! The interface. The games are on the lower screen, where they can be touched, and what is
//! selected is presented on the upper one.
//!
//! [`App::step`] takes what the user does in a frame, and draws the next one. What takes long
//! runs in another thread, while the screen shows how it goes: see [`App::wait`].

pub mod art;
pub mod canvas;
mod covers;
mod download;
mod draw;
pub mod font;
mod hints;
pub mod input;
mod launch;
mod libraries;
mod look;
mod online;
mod options;
mod place;
mod scan;
mod settings;
#[cfg(test)]
mod tests;
mod tools;
mod updates;
mod work;

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use conchiglia_core::cloud::sync::Difference;
use conchiglia_core::keys::Keys;
use conchiglia_core::library::{Game, SortMode};
use conchiglia_core::nds::{Console, Language};
use conchiglia_core::slots;
use conchiglia_core::sound::Sound;
use conchiglia_core::store::{self, Stats};
use conchiglia_core::update;

use crate::browser::Browser;
use crate::card::{self, Trouble};
use crate::cheats;
use crate::cloud::Shared;
use crate::config::{Config, index_file, keys_file, missing_file, stats_file};
use crate::consoles::CONSOLES;
use crate::gba;
use crate::grid::{Direction, Grid};
use crate::keyboard::{self, Key, Keyboard, Page};
use crate::library::Library;
use crate::system::{Battery, Input, System, key};
use crate::text::{self, LANGUAGES, Text, fill, fold};
use crate::tweaks::{AllTweaks, KEYS, Part, Row, Tweaks};

use canvas::Rect;
use draw::Stage;
use font::Font;
use input::{Action, Gestures};
use libraries::Parked;
use options::{CheatList, SlotList};
use place::Place;
use scan::Scan;
use settings::{Choice, Section, Setting};
use tools::Tool;
use updates::Offer;
pub use work::Progress;

/// Where the hints begin on the lower screen.
const HINTS_TOP: i32 = 156;

/// The games, below the tools. The next page can be seen beside the one that is shown.
const GAMES: Grid = Grid {
    columns: 5,
    visible_rows: 3,
    origin: (8.0, 25.0),
    cell: (40.0, 40.0),
    gap: 2.0,
    pages: Some(222.0),
};
/// If there is only one page, in the middle.
const GAMES_ALONE: Grid = Grid {
    origin: (24.0, GAMES.origin.1),
    ..GAMES
};
const LIST: Grid = Grid {
    columns: 1,
    visible_rows: 4,
    origin: (10.0, 6.0),
    cell: (236.0, 32.0),
    gap: 4.0,
    pages: None,
};
/// The settings that come first, each on a tile.
const TILES: Grid = Grid {
    columns: 2,
    visible_rows: 3,
    origin: (10.0, 6.0),
    cell: (116.0, 45.0),
    gap: 4.0,
    pages: None,
};
/// The buttons of the console.
const KEY_TILES: Grid = Grid {
    columns: 3,
    visible_rows: 4,
    origin: (10.0, 6.0),
    cell: (76.0, 32.0),
    gap: 4.0,
    pages: None,
};
/// How long X must be held to delete a game or a save.
const DELETE_FRAMES: u32 = 90;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Flow {
    Stay,
    Quit,
}

enum View {
    /// Before anything is known.
    Opening,
    /// There is nothing to do without a card.
    Blocked(Trouble),
    /// Choosing the one with the games, or a database of cheats.
    Folders(FolderList),
    Games,
    Settings(Section),
    /// Those of the selected game.
    Tweaks(Part, Vec<Row>),
    /// What its buttons do.
    Keys,
    Cheats(CheatList),
    /// Its saves.
    Slots(SlotList),
    /// The QR code of a connection, with the camera.
    Scan(Scan),
    Typing(Typing),
}

struct FolderList {
    browser: Browser,
    /// Where to go back to. Otherwise that is the games.
    from_settings: bool,
}

/// A window with a question.
enum Ask {
    Quit,
    /// To delete the selected game or slot, and for how many frames that has been confirmed.
    /// Any other may be selected only after answering.
    Delete(u32),
    /// The save of the selected game is another on the server, so the user has to say what to
    /// do before it starts.
    Sync(Difference),
    /// To download a new version of the launcher.
    Update(Offer),
}

#[derive(Clone, Copy)]
enum Typed {
    /// A part of the connection to the server.
    Account(Setting),
    /// The name of a slot, which may be a new one.
    Slot(u8),
}

struct Typing {
    what: Typed,
    keyboard: Keyboard,
    /// What fits around the caret on the lower screen.
    near: [String; 2],
    /// Everything, for the upper screen.
    lines: Vec<String>,
}

impl Typing {
    /// Room for the text on each screen.
    const NEAR: f32 = 232.0;
    const LINE: f32 = draw::COLUMN as f32;

    fn new(what: Typed, text: &str) -> Self {
        let mut keyboard = Keyboard::new(text, keyboard::MAX);
        if let Typed::Slot(_) = what {
            keyboard = Keyboard::new(text, slots::MAX_NAME);
            if text.is_empty() {
                keyboard.page = Page::Capital;
            }
        }
        let mut typing = Self {
            what,
            keyboard,
            near: Default::default(),
            lines: Vec::new(),
        };
        typing.measure();
        typing
    }

    /// Only when something changes.
    fn measure(&mut self) {
        let width = |text: &str| Font::Body.width(text) as f32;
        let near = self.keyboard.around_caret(Self::NEAR, width);
        self.near = near.map(str::to_owned);
        self.lines = fold(&self.keyboard.text(), Self::LINE, width);
    }
}

/// How sharing the saves has gone since the launcher opened.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum Link {
    #[default]
    Unknown,
    Good,
    /// Games start without trying again.
    Down,
}

pub struct App<'a> {
    system: &'a dyn System,
    root: PathBuf,
    config: Config,
    stats: Stats,
    tweaks: AllTweaks,
    shared: Shared,
    /// Of the GBA games on the server.
    keys: Keys,
    /// The GBA games are on the lower screen.
    is_gba_below: bool,
    /// Whose games are in the list. `None` if they have not been read, or there is no folder.
    console: Option<Console>,
    library: Library,
    parked: Vec<Parked>,
    /// The consoles whose saves were shared since the launcher opened.
    synced: Vec<Console>,
    /// Some save may not be where it belongs: see [`App::withdraw`].
    is_swapped: bool,
    view: View,
    games: Place,
    list: Place,
    /// The one above the games that has the ring, if it is not on a game.
    tool: Option<Tool>,
    gestures: Gestures,
    asking: Option<Ask>,
    /// The window with everything that a setting can be.
    choice: Option<Choice>,
    /// Something to read before going on.
    message: Option<String>,
    /// Whether what it says is what the user wanted.
    is_good_news: bool,
    battery: Battery,
    link: Link,
    /// A game is about to take the place of this program.
    is_starting: bool,
    /// The power button was pressed.
    is_closing: bool,
    /// Frames since the selected game or cheat changed, or since something was typed.
    still: u32,
    /// Only for the thread that draws.
    stage: Mutex<Stage>,
}

impl<'a> App<'a> {
    pub fn new(system: &'a dyn System) -> Self {
        let root = system.root().to_owned();
        crate::config::recover(&root);
        let config = Config::load(&root);
        let stage = Mutex::new(Stage::new(&root));
        Self {
            system,
            config,
            stats: store::load(&stats_file(&root)),
            tweaks: AllTweaks::load(&root),
            shared: Shared::load(&root),
            keys: Keys::load(keys_file(&root)),
            is_gba_below: gba::is_below(&root),
            console: None,
            library: Library::default(),
            parked: Vec::new(),
            synced: Vec::new(),
            // A GBA game may have been played.
            is_swapped: true,
            view: View::Opening,
            games: Place::default(),
            list: Place::default(),
            tool: None,
            gestures: Gestures::default(),
            asking: None,
            choice: None,
            message: None,
            is_good_news: false,
            battery: system.input().battery,
            link: Link::Unknown,
            is_starting: false,
            is_closing: false,
            still: 0,
            stage,
            root,
        }
    }

    /// What the user is being told, until a button is pressed.
    pub fn message(&self) -> Option<&str> {
        self.message.as_deref()
    }

    /// Looks at the card and reads the games. Call it before the first [`Self::step`].
    pub fn open(&mut self) {
        // There is something to see at once.
        self.draw(None);
        if let Err(trouble) = card::check(&self.root) {
            self.play(Sound::Error);
            self.view = View::Blocked(trouble);
            return;
        }
        if let Some(file) = missing_file(&self.root) {
            self.message = Some(fill(self.text().file_missing, file));
        }
        if let Err(problem) = self.withdraw() {
            self.complain(problem);
        }
        self.open_games(self.config.console);
        self.look_at_start();
    }

    /// One frame. The interface is gone after [`Flow::Quit`].
    pub fn step(&mut self, input: &Input) -> Flow {
        self.battery = input.battery;
        self.is_closing |= input.is_closing;
        if self.is_closing {
            return Flow::Quit;
        }
        let was_typing = matches!(self.view, View::Typing(_));
        self.gestures.is_sideways = self.cells().0.pages.is_some();
        let action = self.gestures.read(input);
        let flow = action.map_or(Flow::Stay, |action| self.act(action));
        if flow == Flow::Quit || self.is_closing {
            return Flow::Quit;
        }
        if was_typing && !matches!(self.view, View::Typing(_)) {
            // Lifting it must not select what was behind the keyboard.
            self.gestures.forget_stylus();
        }
        self.hold();
        self.scan();
        self.animate();
        self.draw(None);
        Flow::Stay
    }

    fn language(&self) -> Language {
        self.config
            .language
            .unwrap_or_else(|| self.system.language())
    }

    fn text(&self) -> &'static Text {
        text::of(self.language())
    }

    fn play(&self, sound: Sound) {
        if self.config.sounds {
            self.system.play(sound);
        }
    }

    fn complain(&mut self, message: String) {
        self.play(Sound::Error);
        self.is_good_news = false;
        self.message = Some(message);
    }

    /// Says that something went well, but not over a problem that is already there.
    fn announce(&mut self, message: String) {
        self.play(Sound::Ready);
        if self.message.is_none() {
            self.is_good_news = true;
            self.message = Some(message);
        }
    }

    fn show(&mut self, view: View) {
        self.view = view;
        self.list = Place::default();
        self.still = 0;
    }

    fn choose_folder(&mut self, console: Console) {
        let from_settings = matches!(self.view, View::Settings(_));
        let start = self.config.folder_to_open(console);
        match Browser::open(&self.root, start, console) {
            Ok(browser) => self.show(View::Folders(FolderList {
                browser,
                from_settings,
            })),
            Err(error) => self.complain(fill(self.text().folder_failed, error)),
        }
    }

    /// The database of cheats, from where it is now.
    fn choose_cheats(&mut self) {
        let chosen = self.config.cheats.as_deref();
        let database = cheats::database(&self.root, chosen);
        let start = database
            .as_ref()
            .and_then(|d| d.strip_prefix(&self.root).ok());
        match Browser::open_files(&self.root, start, "dat") {
            Ok(browser) => {
                let selected = browser.selected;
                self.show(View::Folders(FolderList {
                    browser,
                    from_settings: true,
                }));
                self.select_at_once(selected);
            }
            Err(error) => self.complain(fill(self.text().folder_failed, error)),
        }
    }

    /// `None` to look for it in the usual places.
    fn use_cheats(&mut self, file: Option<PathBuf>) {
        let is_wrong = |file: &PathBuf| !cheats::is_database(&self.root.join(file));
        if file.as_ref().is_some_and(is_wrong) {
            return self.complain(self.text().cheats_wrong.to_owned());
        }
        self.config.cheats = file;
        self.play(Sound::Click);
        self.show_settings(Setting::Cheats);
        self.save_config();
    }

    fn save_config(&mut self) {
        if let Err(error) = self.config.save(&self.root) {
            self.complain(fill(self.text().not_saved, error));
        }
    }

    /// The grid on the lower screen and the number of its cells.
    fn cells(&self) -> (&'static Grid, usize) {
        match &self.view {
            View::Games => (self.games_grid(), self.library.games.len()),
            View::Settings(Section::All) => (&TILES, self.settings().len()),
            View::Settings(_) => (&LIST, self.settings().len()),
            View::Tweaks(Part::All, rows) => (&TILES, rows.len()),
            View::Tweaks(_, rows) => (&LIST, rows.len()),
            View::Keys => (&KEY_TILES, KEYS.len()),
            View::Cheats(list) => (&LIST, list.len()),
            View::Slots(list) => (&LIST, list.len()),
            View::Folders(list) => (&LIST, list.browser.len()),
            View::Opening | View::Blocked(_) | View::Scan(_) | View::Typing(_) => (&LIST, 0),
        }
    }

    /// Where the games are.
    fn games_grid(&self) -> &'static Grid {
        self.grid_for(self.library.games.len())
    }

    /// The same for this many games.
    fn grid_for(&self, games: usize) -> &'static Grid {
        if GAMES.count(games) > 1 {
            &GAMES
        } else {
            &GAMES_ALONE
        }
    }

    /// Where the stylus rests, if that is not over a window.
    fn stylus_on_view(&self) -> Option<(i32, i32)> {
        let is_asking = self.message.is_some() || self.asking.is_some() || self.choice.is_some();
        self.gestures.stylus_held().filter(|_| !is_asking)
    }

    fn place(&mut self) -> &mut Place {
        match self.view {
            View::Games => &mut self.games,
            _ => &mut self.list,
        }
    }

    fn act(&mut self, action: Action) -> Flow {
        // The hints are buttons too.
        let action = match action {
            Action::Tap(x, y) => self.hints().at(x, y).unwrap_or(action),
            action => action,
        };
        if self.message.is_some() {
            if matches!(action, Action::Confirm | Action::Back) {
                self.message = None;
                self.is_good_news = false;
                self.play(Sound::Close);
            }
            return Flow::Stay;
        }
        if self.asking.is_some() {
            return self.answer(action);
        }
        if self.choice.is_some() {
            self.answer_choice(action);
            return Flow::Stay;
        }
        match self.view {
            View::Opening => return Flow::Stay,
            View::Blocked(_) if matches!(action, Action::Confirm | Action::Quit) => {
                return Flow::Quit;
            }
            // The keys act before the stylus leaves them: see `hold`.
            View::Typing(_) => {
                self.type_with_buttons(action);
                return Flow::Stay;
            }
            _ => {}
        }
        match action {
            Action::Tap(x, y) if let Some(tool) = self.tool_at(x, y) => {
                self.use_tool(tool);
                return Flow::Stay;
            }
            Action::Tap(x, y) if y < HINTS_TOP && self.turn_page(x, y) => return Flow::Stay,
            Action::Go(direction) if self.go_through_tools(direction) => return Flow::Stay,
            _ => {}
        }
        if let Some(tool) = self.tool_selected() {
            match action {
                Action::Confirm => {
                    self.use_tool(tool);
                    return Flow::Stay;
                }
                Action::Back => {
                    self.leave_tools();
                    return Flow::Stay;
                }
                _ => {}
            }
        }
        let (grid, len) = self.cells();
        match action {
            Action::Quit => {
                self.play(Sound::Open);
                self.asking = Some(Ask::Quit);
            }
            Action::Go(direction) => {
                let selected = self.place().selected;
                self.select(grid.step(selected, len, direction));
            }
            Action::Drag(by) => self.place().drag(grid, len, by as f32),
            Action::Fling(speed) => self.place().fling(grid, len, speed),
            Action::Tap(_, y) if y >= HINTS_TOP => {}
            Action::Tap(x, y) => {
                let scroll = self.place().scroll;
                let Some(index) = grid.at(x as f32, y as f32, scroll, len) else {
                    return Flow::Stay;
                };
                // Tapping a game only selects it, however many times, so that none is started
                // by mistake.
                if matches!(self.view, View::Games) {
                    self.tool = None;
                    self.select(index);
                } else {
                    self.place().select(grid, index);
                    self.press(Action::Confirm);
                }
            }
            Action::Confirm | Action::Back | Action::X | Action::Y | Action::Select => {
                self.press(action);
            }
        }
        Flow::Stay
    }

    /// Answers the question in the window.
    fn answer(&mut self, action: Action) -> Flow {
        let is_no = matches!(action, Action::Back | Action::Select | Action::Quit);
        match (&self.asking, action) {
            _ if is_no => {
                self.asking = None;
                self.play(Sound::Close);
            }
            (Some(Ask::Quit), Action::Confirm) => return Flow::Quit,
            (Some(Ask::Sync(_)), Action::Confirm) => {
                self.asking = None;
                self.sync_and_start();
            }
            (Some(Ask::Sync(_)), Action::X) => {
                self.asking = None;
                self.start_game();
            }
            (Some(Ask::Update(offer)), Action::Confirm) => {
                let offer = offer.clone();
                self.asking = None;
                self.update(offer);
            }
            // Only holding deletes: see `hold`. A is ignored, as it could have been pressed by
            // habit.
            _ => {}
        }
        Flow::Stay
    }

    fn select(&mut self, index: usize) {
        let (grid, _) = self.cells();
        if self.place().selected == index {
            return;
        }
        self.place().select(grid, index);
        if matches!(self.view, View::Games | View::Cheats(_)) {
            self.still = 0;
        }
        self.play(Sound::Move);
    }

    /// Without moving there.
    fn select_at_once(&mut self, index: usize) {
        let (grid, _) = self.cells();
        self.list.select(grid, index);
        self.list.settle();
    }

    fn press(&mut self, action: Action) {
        let has_games = !self.library.games.is_empty();
        match (&self.view, action) {
            (View::Games, Action::X) => {
                self.play(Sound::Open);
                self.show(View::Settings(Section::All));
            }
            (View::Games, Action::Confirm) if !has_games => {
                self.play(Sound::Open);
                self.choose_folder(self.console_shown());
            }
            (View::Games, _) if !has_games => {}
            (View::Games, Action::Confirm) => self.launch(false),
            (View::Games, Action::Back) => self.open_tweaks(),
            (View::Games, Action::Y) => {
                self.play(Sound::Click);
                self.config.sort = match self.config.sort {
                    SortMode::Title => SortMode::Recent,
                    _ => SortMode::Title,
                };
                self.sort(0);
                self.games = Place::default();
                self.still = 0;
                self.save_config();
            }
            (View::Games, Action::Select) => {
                self.play(Sound::Open);
                self.asking = Some(Ask::Delete(0));
            }
            (View::Settings(_), Action::Confirm) => self.change_setting(),
            (View::Settings(_), Action::Back) => self.leave_settings(),
            (View::Settings(_), Action::X) => {
                self.play(Sound::Close);
                self.show(View::Games);
            }
            (View::Tweaks(..) | View::Keys, Action::Y) if self.can_reset() => self.reset(),
            (View::Tweaks(..), Action::Confirm) => self.change_tweak(),
            (View::Tweaks(part, _), Action::Back) => {
                let part = *part;
                self.play(Sound::Close);
                if part == Part::All {
                    self.show(View::Games);
                } else {
                    self.show_tweaks(Part::All, Some(Row::Open(part)));
                }
            }
            (View::Keys, Action::Confirm) => self.change_key(),
            (View::Keys, Action::Back) => {
                self.play(Sound::Close);
                self.show_tweaks(Part::All, Some(Row::Keys));
            }
            (View::Cheats(_), _) => self.press_in_cheats(action),
            (View::Slots(_), _) => self.press_in_slots(action),
            (View::Scan(_), Action::Back) => {
                self.play(Sound::Close);
                self.leave_scan();
            }
            (View::Folders(_), _) => self.browse(action),
            _ => {}
        }
    }

    fn browse(&mut self, action: Action) {
        let selected = self.list.selected;
        let View::Folders(FolderList {
            browser,
            from_settings,
        }) = &mut self.view
        else {
            return;
        };
        let (console, from_settings) = (browser.console(), *from_settings);
        if action == Action::X {
            let Some(console) = console else {
                return self.use_cheats(None);
            };
            self.config
                .set_folder(console, browser.current().to_owned());
            self.play(Sound::Click);
            self.save_config();
            self.forget(console);
            return self.open_games(console);
        }
        if action == Action::Confirm
            && let Some(file) = browser.file(selected)
        {
            return self.use_cheats(Some(file));
        }
        browser.selected = selected;
        let (sound, moved) = match action {
            Action::Confirm if browser.folders.is_empty() => return,
            Action::Confirm => (Sound::Open, browser.enter().map(|()| true)),
            Action::Back => (Sound::Close, browser.leave()),
            _ => return,
        };
        let selected = browser.selected;
        match moved {
            Ok(true) => {
                self.list = Place::default();
                self.select_at_once(selected);
                self.play(sound);
            }
            // Nothing above the card: back to where we came from.
            Ok(false) if from_settings => {
                self.play(sound);
                self.show_settings(console.map_or(Setting::Cheats, Setting::Folder));
            }
            Ok(false) => {
                self.play(sound);
                self.show(View::Games);
            }
            Err(error) => self.complain(fill(self.text().folder_failed, error)),
        }
    }

    fn type_with_buttons(&mut self, action: Action) {
        let sound = match action {
            Action::Go(_) => Sound::Move,
            _ => Sound::Click,
        };
        self.change_typed(sound, |keyboard| match action {
            Action::Go(Direction::PageUp) => keyboard.press(Key::Left),
            Action::Go(Direction::PageDown) => keyboard.press(Key::Right),
            Action::Go(direction) => keyboard.step(direction),
            Action::Confirm => keyboard.press(keyboard.key(keyboard.selected)),
            Action::Y => keyboard.press(Key::Delete),
            Action::Select => keyboard.press(Key::Shift),
            _ => false,
        });
        match action {
            Action::Back => self.stop_typing(false),
            Action::X | Action::Quit => self.stop_typing(true),
            _ => {}
        }
    }

    /// `change` returns whether anything did.
    fn change_typed(&mut self, sound: Sound, change: impl FnOnce(&mut Keyboard) -> bool) {
        let View::Typing(typing) = &mut self.view else {
            return;
        };
        if change(&mut typing.keyboard) {
            typing.measure();
            self.still = 0;
            self.play(sound);
        }
    }

    /// Puts the keyboard away, and keeps what was typed only if asked.
    fn stop_typing(&mut self, keep: bool) {
        let View::Typing(Typing { what, keyboard, .. }) = &self.view else {
            return;
        };
        let (what, typed) = (*what, keyboard.text().trim().to_owned());
        self.play(Sound::Close);
        match what {
            Typed::Account(at) => self.stop_typing_account(at, keep.then_some(typed)),
            Typed::Slot(number) => {
                if keep {
                    self.name_slot(number, &typed);
                }
                self.show_slots(keep.then_some(number));
            }
        }
    }

    fn selected_game(&self) -> Option<&Game> {
        self.library.games.get(self.games.selected)
    }

    /// The settings of the selected game.
    fn selected_tweaks(&self) -> Tweaks {
        let game = self.selected_game();
        game.map(|g| self.tweaks.get(&g.key())).unwrap_or_default()
    }

    /// For what does not wait until the stylus or a button is lifted: the keyboard, and
    /// deleting something once that has been confirmed for long enough.
    fn hold(&mut self) {
        let stylus = self.gestures.stylus_held();
        self.change_typed(Sound::Click, |keyboard| {
            keyboard.touch(stylus.map(|(x, y)| (x as f32, y as f32)))
        });
        let Some(Ask::Delete(held)) = self.asking else {
            return;
        };
        let is_on_hint = stylus.is_some_and(|(x, y)| self.hints().at(x, y) == Some(Action::X));
        if !self.gestures.holds(key::X) && !is_on_hint {
            self.asking = Some(Ask::Delete(0));
            return;
        }
        if held + 1 < DELETE_FRAMES {
            self.asking = Some(Ask::Delete(held + 1));
            return;
        }
        self.asking = None;
        // Lifting it must not select what is behind the window.
        self.gestures.forget_stylus();
        if matches!(self.view, View::Slots(_)) {
            self.delete_slot();
        } else {
            self.delete_game();
        }
    }

    fn delete_game(&mut self) {
        let selected = self.games.selected;
        if let Err(problem) = self.withdraw() {
            return self.complain(problem);
        }
        if let Err(error) = self.library.delete(selected) {
            return self.complain(fill(self.text().delete_failed, error));
        }
        self.play(Sound::Close);
        self.still = 0;
        let (grid, left) = (self.games_grid(), self.library.games.len());
        self.games
            .select(grid, selected.min(left.saturating_sub(1)));
        self.games.limit(grid, left);
    }

    fn animate(&mut self) {
        let (grid, len) = self.cells();
        self.place().animate(grid, len);
        if let Some(choice) = &mut self.choice {
            choice.place.animate(&choice.grid, choice.names.len());
        }
        // Covers are read once the selection rests, to keep scrolling smooth.
        self.still = self.still.saturating_add(1);
        let stage = self.stage.get_mut().expect("no thread has failed");
        let game = self.library.games.get(self.games.selected);
        stage.follow_covers(game, self.still > 14);
    }

    /// Draws a frame and waits until it is shown. `progress` is that of what is going on.
    fn draw(&self, progress: Option<&Progress>) {
        let mut stage = self.stage.lock().expect("no thread has failed");
        let [upper, lower] = stage.paint(self, progress);
        self.system.show(upper, lower);
    }

    /// Whether there will be more to see without doing anything, because covers are being read.
    #[doc(hidden)]
    pub fn awaits_covers(&self) -> bool {
        let stage = self.stage.lock().expect("no thread has failed");
        stage.lacks_covers()
    }

    /// Which game is selected.
    #[doc(hidden)]
    pub fn games_at(&self) -> usize {
        self.games.selected
    }

    #[doc(hidden)]
    pub fn select_game(&mut self, index: usize) {
        self.tool = None;
        self.select(index);
    }

    /// Lifting the stylus does nothing.
    #[doc(hidden)]
    pub fn forget_stylus(&mut self) {
        self.gestures.forget_stylus();
    }

    /// Draws the interface as it is during a wait. For the pictures of the views.
    #[doc(hidden)]
    pub fn preview(&self, progress: &Progress) {
        self.draw(Some(progress));
    }

    /// The same, as it is when the save on the server is another.
    #[doc(hidden)]
    pub fn preview_difference(&mut self, difference: Difference) {
        self.asking = Some(Ask::Sync(difference));
        self.draw(None);
    }

    /// The same, as it is when there is a new version of so many bytes.
    #[doc(hidden)]
    pub fn preview_update(&mut self, version: &str, size: u64) {
        self.config.updates.checked = self.system.now();
        self.config.updates.latest = version.to_owned();
        let name = "package";
        let answer = update::synthetic_answer(version, name, "https://localhost", name.as_bytes());
        let release = update::Release::read(answer.as_ref(), name).expect("a release");
        let mut file = release.file.expect("a package");
        file.size = size;
        let version = release.version;
        self.asking = Some(Ask::Update(Offer { version, file }));
        self.draw(None);
    }

    /// And as it was before.
    #[doc(hidden)]
    pub fn preview_no_update(&mut self) {
        self.config.updates = Default::default();
    }

    /// The same, with something to read.
    #[doc(hidden)]
    pub fn preview_message(&mut self, message: String) {
        self.message = Some(message);
        self.is_good_news = false;
        self.draw(None);
    }

    /// The same, when all is well.
    #[doc(hidden)]
    pub fn preview_news(&mut self, message: String) {
        self.message = Some(message);
        self.is_good_news = true;
        self.draw(None);
    }

    /// The same, after a QR code of something else.
    #[doc(hidden)]
    pub fn preview_wrong_code(&mut self) {
        if let View::Scan(scan) = &mut self.view {
            scan.is_wrong = true;
        }
        self.draw(None);
    }

    /// Draws the interface as it is just before a game takes its place.
    #[doc(hidden)]
    pub fn preview_start(&mut self) {
        self.is_starting = true;
        self.draw(None);
        self.is_starting = false;
    }
}

/// A path relative to the root of the card, as shown to the user.
fn shown(folder: &Path) -> String {
    format!("SD:/{}", folder.display())
}

/// What the interface shares between threads has to allow it.
const _: () = {
    const fn is_shared<T: Sync>() {}
    is_shared::<App>();
    is_shared::<Arc<canvas::Image>>();
};
