//! What every view looks like: white cards on light paper, with a blue ring around what is
//! selected. The games and what is above them are in `draw/games.rs`.

mod cards;
mod games;
mod settings;

use std::collections::HashMap;
use std::path::Path;
use std::sync::Arc;

use conchiglia_core::cloud::sync::Difference;
use conchiglia_core::library::{Game, SortMode};
use conchiglia_core::nds::Console;
use conchiglia_core::slots::{self, Slot};

use cards::{LARGE, MEDIUM, SMALL};

use super::art::{Art, Icon, Piece, baked};
use super::canvas::{Align, Canvas, Color, Image, Levels, Mask, OPAQUE, Rect, SCREEN};
use super::covers::{Answer, CoverReader, Size};
use super::font::Font;
use super::hints::{self, Hint, Hints};
use super::look::{self, WHITE};
use super::options::{About, CheatList, CheatRow, SlotList};
use super::scan::Scan;
use super::settings::{End, Item, METHODS, Setting};
use super::work::Kind;
use super::{
    App, Ask, DELETE_FRAMES, FolderList, HINTS_TOP, Link, Progress, Typed, Typing, View, shown,
};
use crate::address;
use crate::card::Trouble;
use crate::cheats::{self, Combo, Trigger};
use crate::consoles;
use crate::grid::Grid;
use crate::keyboard::{self, KEY, KEYS as KEYBOARD_KEYS, Key, Keyboard, Page};
use crate::text::{self, fill, wrap};
use crate::tweaks::{KEYS, Row};

/// The part of the upper screen below the first line.
const PANE: Rect = Rect::new(8, 26, 240, 158);
/// The sides of what is written in it.
const LEFT: i32 = PANE.x + 14;
pub const COLUMN: i32 = PANE.width - 28;
const STATUS_MIDDLE: i32 = 13;
const WINDOW: Rect = Rect::new(12, 24, 232, 144);
/// The sides of what is written in a window, and where it begins.
const WINDOW_LEFT: i32 = WINDOW.x + 16;
const WINDOW_COLUMN: i32 = WINDOW.width - 32;
const WINDOW_TOP: i32 = WINDOW.y + 11;
const BAR_TOP: i32 = 132;

const ICON: i32 = 32;
/// From the side of a row to what is in it, and from its top to its middle.
const ROW_MARGIN: i32 = 13;
const ROW_MIDDLE: i32 = 16;
const ROW_WIDTH: i32 = 236;

const UPPER: usize = 0;
const LOWER: usize = 1;

type Lines = Arc<Vec<String>>;

/// The two screens, and all that only the thread that draws needs.
pub struct Stage {
    art: Art,
    screens: [Canvas; 2],
    /// The one to draw on.
    on: usize,
    covers: CoverReader,
    cover: Option<Cover>,
    /// The covers of the games in the grid, by [`Game::key`]. `None` for those without one.
    tiles: HashMap<String, Option<Arc<Image>>>,
    /// The first game in the grid of which that is not known yet.
    unknown: Option<Game>,
    /// The icons of the games shown lately.
    icons: HashMap<String, Icon>,
    /// Lines already broken.
    wrapped: HashMap<(Font, String, i32, usize), Lines>,
}

struct Cover {
    /// [`Game::key`]
    game: String,
    picture: Option<Arc<Image>>,
}

/// Where the next line goes.
struct Column {
    x: i32,
    y: i32,
    width: i32,
}

impl Column {
    fn new(x: i32, y: i32, width: i32) -> Self {
        Self { x, y, width }
    }
}

/// What is said about a game.
struct Facts {
    title: String,
    publisher: String,
    /// Its code, and how much room it takes.
    size: String,
    has_save: bool,
    /// Whether there is one, or which slot is in use.
    save: String,
    /// When that was the last time, if ever.
    played: Option<String>,
}

impl Facts {
    fn of(app: &App, game: &Game) -> Self {
        let (text, language) = (app.text(), app.language());
        let slot = app.selected_tweaks().save_slot;
        let has_save = match slots::file(&game.path, slot) {
            None => game.save.is_some(),
            Some(file) => game.sidecars.contains(&file),
        };
        let save = match slot {
            0 if has_save => text.save_yes.to_owned(),
            0 => text.save_no.to_owned(),
            _ => app.slot_in_use(game, slot),
        };
        let megabytes = format!("{} MB", game.size.div_ceil(1 << 20));
        let mut size = vec![&*game.info.game_code, &megabytes];
        size.retain(|fact| !fact.is_empty());
        let played = app.stats.get(&game.key());
        Self {
            title: game.title(language),
            publisher: game.info.publisher(language).unwrap_or_default(),
            size: size.join(" · "),
            has_save,
            save,
            played: played.map(|s| text::date(language, s.last_played, app.system.now())),
        }
    }
}

impl Stage {
    pub fn new(root: &Path) -> Self {
        let art = Art::new();
        Self {
            screens: [0, 1].map(|_| Canvas::new(art.paper.clone())),
            on: UPPER,
            covers: CoverReader::new(root),
            cover: None,
            tiles: HashMap::new(),
            unknown: None,
            icons: HashMap::new(),
            wrapped: HashMap::new(),
            art,
        }
    }

    /// Draws both screens. `None` for one that has not changed.
    pub fn paint(&mut self, app: &App, progress: Option<&Progress>) -> [Option<&[u16]>; 2] {
        let progress = progress.filter(|p| p.kind == Kind::Reading || p.is_due());
        self.on = UPPER;
        self.upper(app, progress);
        self.on = LOWER;
        self.lower(app, progress);
        let [upper, lower] = &mut self.screens;
        [upper.finish(), lower.finish()]
    }

    /// Gets the cover of the selected game, once the selection rests, and those of the games
    /// in the grid.
    pub fn follow_covers(&mut self, selected: Option<&Game>, rests: bool) {
        let shape = &baked::COVER_4;
        let key = selected.map(Game::key);
        if let Some(Answer { game, size, image }) = self.covers.answer() {
            match size {
                // It may come too late, when another game is selected.
                Size::Whole if Some(&game) == key.as_ref() => {
                    let picture = image.map(Arc::new);
                    self.cover = Some(Cover { game, picture });
                }
                Size::Square(side) if side == shape.width => {
                    let round = |image| Image {
                        levels: Levels::Borrowed(shape.levels),
                        ..image
                    };
                    self.tiles.insert(game, image.map(round).map(Arc::new));
                }
                _ => {}
            }
        }
        if let Some((game, key)) = selected.zip(key)
            && self.cover.as_ref().is_none_or(|cover| cover.game != key)
        {
            self.cover = None;
            if rests {
                self.covers.ask(game, Size::Whole);
            }
        }
        if let Some(game) = self.unknown.take()
            && !self.covers.ask(&game, Size::Square(shape.width))
            && !self.covers.is_busy()
        {
            // It has no code to look for.
            self.tiles.insert(game.key(), None);
        }
    }

    /// Whether some covers of what is on the screens are still missing.
    pub fn lacks_covers(&self) -> bool {
        self.unknown.is_some() || self.covers.is_busy()
    }

    /// To call when there are other covers on the card.
    pub fn forget_covers(&mut self) {
        self.cover = None;
        self.tiles.clear();
    }

    // ---- What everything is made of -------------------------------------------------------

    fn canvas(&mut self) -> &mut Canvas {
        &mut self.screens[self.on]
    }

    fn piece(&mut self, piece: impl FnOnce(&Art) -> &Piece, x: i32, y: i32) {
        let piece = piece(&self.art);
        let (image, margin) = (piece.image.clone(), piece.margin);
        self.canvas().image(&image, x - margin, y - margin, OPAQUE);
    }

    /// `middle` is that of the capital letters.
    fn label(&mut self, font: Font, x: i32, middle: i32, color: Color, align: Align, text: &str) {
        self.canvas().label(font, x, middle, color, align, text);
    }

    fn lines(&mut self, font: Font, text: &str, width: i32, max: usize) -> Lines {
        let key = (font, text.to_owned(), width, max);
        if let Some(lines) = self.wrapped.get(&key) {
            return lines.clone();
        }
        let lines = wrap(text, width as f32, max, |t| font.width(t) as f32);
        if self.wrapped.len() > 100 {
            self.wrapped.clear();
        }
        let lines = Arc::new(lines);
        self.wrapped.insert(key, lines.clone());
        lines
    }

    fn write(&mut self, column: &mut Column, font: Font, max: usize, color: Color, text: &str) {
        let lines = self.lines(font, text, column.width, max);
        for line in lines.iter() {
            let (x, y) = (column.x, column.y);
            self.canvas().text(font, x, y, color, Align::Left, line);
            column.y += font.line();
        }
    }

    /// How tall it would be.
    fn height(&mut self, font: Font, max: usize, width: i32, text: &str) -> i32 {
        self.lines(font, text, width, max).len() as i32 * font.line()
    }

    /// One line, in smaller letters if there is no room otherwise.
    fn fitted(&mut self, room: i32, text: &str) -> (Font, Lines) {
        let font = if Font::Body.width(text) <= room {
            Font::Body
        } else {
            Font::Small
        };
        (font, self.lines(font, text, room, 1))
    }

    /// A dot beside a text with the same middle.
    fn dot(&mut self, x: i32, middle: i32, color: Color) {
        self.canvas().stencil(&baked::DOT, x, middle - 3, color);
    }

    /// Something short with a dot in its color.
    fn state(&mut self, column: &mut Column, color: Color, text: &str) {
        self.dot(column.x, column.y + Font::Small.middle(), color);
        let mut beside = Column::new(column.x + 10, column.y, column.width - 10);
        self.write(&mut beside, Font::Small, 1, color, text);
        column.y = beside.y;
    }

    fn bar(&mut self, x: i32, y: i32, width: i32, done: f32, colors: [Color; 2]) {
        let (height, text) = (baked::BAR.height, look::TEXT);
        self.canvas()
            .stretched(&baked::BAR, x, y, width, [text; 2], 5);
        if done > 0.0 {
            // Never shorter than it is tall, or its ends would be squashed.
            let done = (width as f32 * done.min(1.0)) as i32;
            self.canvas()
                .stretched(&baked::BAR, x, y, done.max(height), colors, OPAQUE);
        }
    }

    /// Returns the width of the button.
    fn button(&mut self, color: Color, key: &str, x: i32, middle: i32) -> i32 {
        let width = hints::key_width(key);
        if let Some(symbol) = hints::symbol(key) {
            self.label(Font::Keys, x, middle, color, Align::Left, symbol);
            return width;
        }
        let mask = &baked::WIDE_KEY;
        let y = middle - mask.height / 2;
        self.canvas()
            .stretched(mask, x, y, width, [color; 2], OPAQUE);
        let ink = if color == WHITE { look::TEXT } else { WHITE };
        self.label(Font::Small, x + width / 2, middle, ink, Align::Center, key);
        width
    }

    /// `is_pressed` tells which of them stand out, as they are being used.
    fn hints(&mut self, hints: &Hints, is_pressed: impl Fn(&Hint) -> bool) {
        for (hint, x, _) in &hints.items {
            let color = if is_pressed(hint) {
                look::ACCENT
            } else {
                look::TEXT
            };
            let x = x + self.button(color, hint.key, *x, hints.middle) + hints::GAP;
            self.label(hints.font, x, hints.middle, color, Align::Left, hint.label);
        }
    }

    fn icon(&mut self, game: &Game) -> Icon {
        let key = game.key();
        if self.icons.len() > 80 && !self.icons.contains_key(&key) {
            self.icons.clear();
        }
        let icon = self.icons.entry(key).or_insert_with(|| Icon::of(game));
        icon.clone()
    }

    /// What stands for a game in the grid.
    fn tile_of(&mut self, game: &Game) -> Icon {
        if game.is_gba() {
            let key = game.key();
            match self.tiles.get(&key) {
                Some(Some(cover)) => return Icon::Cover(cover.clone()),
                Some(None) => {}
                None => {
                    // They are few enough to keep them all for most cards.
                    if self.tiles.len() > 80 {
                        self.tiles.clear();
                    }
                    self.unknown.get_or_insert_with(|| game.clone());
                }
            }
        }
        self.icon(game)
    }

    /// Draws an icon, twice as large for the upper screen. Returns how wide it is.
    fn draw_icon(&mut self, icon: &Icon, x: i32, middle: i32, times: i32) -> i32 {
        let image = match icon {
            Icon::Picture(image) => image.clone(),
            Icon::Cover(image) => {
                let x = x + (ICON - image.width) / 2;
                self.canvas()
                    .image(image, x, middle - image.height / 2, OPAQUE);
                return image.width;
            }
            Icon::Missing => self.art.unknown.clone(),
            Icon::Cartridge { .. } => return 0,
        };
        let y = middle - ICON * times / 2;
        self.canvas().enlarged(&image, x, y, times, OPAQUE);
        ICON * times
    }

    // ---- The upper screen -----------------------------------------------------------------

    /// Where a text begins there.
    fn page(&mut self) -> Column {
        Column::new(LEFT, PANE.y + 12, COLUMN)
    }

    fn upper(&mut self, app: &App, progress: Option<&Progress>) {
        let text = app.text();
        let is_reading = progress.is_some_and(|p| p.kind == Kind::Reading);
        if let Some(progress) = progress.filter(|_| is_reading) {
            self.status(app, Some("Conchiglia"));
            return self.reading(progress);
        }
        if let View::Scan(Scan {
            seen: Some(seen), ..
        }) = &app.view
        {
            return self.viewfinder(seen);
        }
        let choose;
        let title = match &app.view {
            _ if app.is_starting => Some(text.starting),
            View::Games => Some(consoles::name(app.console_shown())),
            View::Opening | View::Blocked(_) => Some("Conchiglia"),
            View::Settings(section) => Some(app.section_name(*section)),
            View::Tweaks(part, _) => Some(app.part_name(*part)),
            View::Keys => Some(text.buttons),
            View::Cheats(_) => Some(text.cheats),
            View::Slots(_) => Some(text.slot_ask),
            View::Typing(Typing {
                what: Typed::Slot { .. },
                ..
            }) => Some(text.slots),
            View::Scan(_) | View::Typing(_) => Some(text.cloud),
            View::Folders(list) => match list.browser.console() {
                Some(console) => {
                    choose = fill(text.choose_folder, consoles::short(console));
                    Some(&*choose)
                }
                None => Some(text.cheats_choose),
            },
        };
        self.status(app, title);
        let game = app.selected_game();
        match &app.view {
            _ if app.is_starting => {
                if let Some(game) = game {
                    self.game(app, game);
                }
            }
            View::Opening => {}
            View::Blocked(trouble) => {
                let mut column = self.page();
                let (title, why) = match trouble {
                    Trouble::Missing => (text.no_card, text.no_card_why),
                    Trouble::Locked => (text.locked, text.locked_why),
                };
                self.write(&mut column, Font::Title, 2, look::WARN, title);
                column.y += 4;
                self.write(&mut column, Font::Body, 5, look::TEXT, why);
            }
            View::Folders(FolderList { browser, .. }) => {
                let mut column = self.page();
                let folder = shown(browser.current());
                self.write(&mut column, Font::Title, 2, look::TEXT, &folder);
                column.y += 2;
                let (count, here, help) = match browser.console() {
                    Some(_) => (browser.roms, text.roms_here, text.folder_help),
                    None => (browser.files.len(), text.cheats_here, text.cheats_help),
                };
                let color = if count > 0 { look::GOOD } else { look::MUTED };
                self.write(&mut column, Font::Body, 1, color, &fill(here, count));
                column.y += 4;
                self.write(&mut column, Font::Small, 4, look::MUTED, help);
            }
            View::Typing(typing) => {
                let mut column = self.page();
                self.write(&mut column, Font::Title, 1, look::TEXT, typed(app, typing));
                column.y += 4;
                for line in typing.lines.iter().take(5) {
                    let (y, color) = (column.y, look::ACCENT);
                    self.canvas()
                        .text(Font::Body, LEFT, y, color, Align::Left, line);
                    column.y += Font::Body.line();
                }
            }
            View::Slots(list) => {
                if let Some(game) = game {
                    self.slot(app, game, list.slots.get(app.list.selected));
                }
            }
            View::Settings(section) => self.setting(app, *section),
            View::Scan(_) => {
                let (x, y) = (SCREEN.width / 2, PANE.y + PANE.height / 2);
                let opens = text.cloud_camera_opens;
                self.label(Font::Body, x, y, look::MUTED, Align::Center, opens);
            }
            View::Cheats(list) if list.about(app.list.selected).is_some() => {
                if let Some(about) = list.about(app.list.selected) {
                    self.about(app, &about);
                }
            }
            // Its settings do not hide the game: it is still there behind them.
            _ => match game {
                Some(game) => {
                    self.game(app, game);
                    if matches!(app.view, View::Games) {
                        self.count(app);
                    }
                }
                None => self.about_console(app),
            },
        }
    }

    fn battery(&mut self, app: &App, x: i32, middle: i32) {
        let y = middle - baked::BATTERY.height / 2;
        let level = i32::from(app.battery.level.min(15));
        let color = if level <= 3 { look::WARN } else { look::GOOD };
        self.canvas().stencil(&baked::BATTERY, x, y, look::TEXT);
        // Something is always there, as long as the console is on.
        let width = (14 * level / 15).max(1);
        self.canvas()
            .fill(Rect::new(x + 2, y + 2, width, 6), color, OPAQUE);
        if app.battery.is_charging {
            let bolt = &baked::SMALL_BOLT;
            self.canvas().stencil(bolt, x + 5, y + 1, look::TEXT);
        }
    }

    fn cover_of(&self, game: &Game) -> Option<Arc<Image>> {
        let key = game.key();
        let cover = self.cover.as_ref().filter(|cover| cover.game == key);
        cover.and_then(|cover| cover.picture.clone())
    }

    /// A console whose games are not there, and how to choose them.
    fn about_console(&mut self, app: &App) {
        let text = app.text();
        let console = app.console_shown();
        let image = self.art.consoles[consoles::place(console)].clone();
        let y = PANE.y + (PANE.height - image.height) / 2;
        self.canvas().image(&image, LEFT, y, OPAQUE);
        let x = LEFT + image.width + 12;
        let mut column = Column::new(x, 0, LEFT + COLUMN + 4 - x);

        let width = column.width;
        let folder = app.config.folder_of(console).map(shown);
        let (font, what) = match &folder {
            Some(folder) => (Font::Body, &**folder),
            None => (Font::Title, consoles::name(console)),
        };
        let help = match &folder {
            Some(_) => fill(text.no_games, consoles::short(console)),
            None => text.folder_none.to_owned(),
        };
        let mut height = self.height(font, 3, width, what) + 5;
        height += self.height(Font::Small, 6, width, &help);
        column.y = PANE.y + (PANE.height - height) / 2;
        self.write(&mut column, font, 3, look::TEXT, what);
        column.y += 5;
        self.write(&mut column, Font::Small, 6, look::MUTED, &help);
    }

    fn game(&mut self, app: &App, game: &Game) {
        let facts = Facts::of(app, game);
        let cover = self.cover_of(game);
        let mut column = self.picture(game, cover);
        let width = column.width;
        let (title, publisher) = (&facts.title, &facts.publisher);
        // Long titles get smaller letters rather than being cut.
        let font = if self.lines(Font::Title, title, width, 4).len() > 3 {
            Font::Body
        } else {
            Font::Title
        };
        let played = facts.played.as_ref();
        let played = played.map(|date| fill(app.text().played, date.replace(' ', "\u{A0}")));

        let small = Font::Small;
        let mut height = self.height(font, 3, width, title) + 2 * small.line() + 5;
        if !publisher.is_empty() {
            height += small.line();
        }
        if let Some(played) = &played {
            height += self.height(small, 2, width, played);
        }
        column.y = PANE.y + ((PANE.height - height) / 2).max(4);
        self.write(&mut column, font, 3, look::TEXT, title);
        if !publisher.is_empty() {
            self.write(&mut column, small, 1, look::MUTED, publisher);
        }
        column.y += 5;
        self.write(&mut column, small, 1, look::MUTED, &facts.size);
        if let Some(played) = &played {
            self.write(&mut column, small, 2, look::MUTED, played);
        }
        let color = if facts.has_save {
            look::GOOD
        } else {
            look::MUTED
        };
        self.state(&mut column, color, &facts.save);
    }

    /// What is in a slot, or what a new one is for.
    fn slot(&mut self, app: &App, game: &Game, slot: Option<&Slot>) {
        let text = app.text();
        let mut column = self.picture(game, None);
        let width = column.width;
        let name = match slot {
            Some(slot) => app.slot_name(slot.number, slot.name.as_deref()),
            None => text.slot_new.to_owned(),
        };
        // A long word goes on one line, rather than being cut.
        let is_long = |word| Font::Title.width(word) > width;
        let font = if name.split_whitespace().any(is_long) {
            Font::Body
        } else {
            Font::Title
        };
        let mut lines = Vec::new();
        match slot {
            None => lines.push((look::MUTED, text.slot_new_help.to_owned())),
            Some(slot) => {
                lines.push((look::TEXT, fill(text.here, date(app, slot.here))));
                if slot.there.is_some() || app.config.cloud.is_ready() {
                    lines.push((look::TEXT, fill(text.there, date(app, slot.there))));
                }
            }
        }
        let is_shared = slot.is_some_and(|s| s.is_shared);
        let small = Font::Small;
        let mut height = small.line() + self.height(font, 2, width, &name) + 4;
        for (_, line) in &lines {
            height += self.height(small, 5, width, line);
        }
        if is_shared {
            height += 4 + small.line();
        }
        column.y = PANE.y + ((PANE.height - height) / 2).max(4);
        self.write(
            &mut column,
            small,
            1,
            look::MUTED,
            &game.title(app.language()),
        );
        self.write(&mut column, font, 2, look::TEXT, &name);
        column.y += 4;
        for (color, line) in &lines {
            self.write(&mut column, small, 5, *color, line);
        }
        if is_shared {
            column.y += 4;
            self.state(&mut column, look::GOOD, text.slot_shared);
        }
    }

    /// Two ways to do something and what they are good for, with the chosen one in evidence.
    fn ways(&mut self, mut column: Column, title: &str, ways: [(&str, &str, bool); 2]) {
        self.write(&mut column, Font::Title, 1, look::TEXT, title);
        column.y += 3;
        for (name, help, is_chosen) in ways {
            let (color, about) = if is_chosen {
                (look::ACCENT, look::TEXT)
            } else {
                (look::MUTED, look::MUTED)
            };
            self.dot(column.x, column.y + Font::Body.middle(), color);
            let mut beside = Column::new(column.x + 12, column.y, column.width - 12);
            self.write(&mut beside, Font::Body, 1, color, name);
            self.write(&mut beside, Font::Small, 2, about, help);
            column.y = beside.y + 2;
        }
    }

    /// Where the saves are shared, or what is needed for it.
    fn cloud_state(&mut self, app: &App, mut column: Column) {
        let text = app.text();
        let account = &app.config.cloud;
        self.write(&mut column, Font::Title, 2, look::TEXT, text.cloud);
        column.y += 4;
        if !account.is_complete() {
            return self.write(&mut column, Font::Body, 5, look::MUTED, text.cloud_missing);
        }
        let server = address::shown(&account.server);
        self.write(&mut column, Font::Body, 2, look::ACCENT, &server);
        self.write(&mut column, Font::Small, 1, look::MUTED, &account.user);
        column.y += 4;
        match app.link {
            _ if !account.enabled => self.state(&mut column, look::MUTED, text.off),
            Link::Good => self.state(&mut column, look::GOOD, text.slot_shared),
            _ => {}
        }
    }

    /// What a cheat does and the buttons it wants. Notes too long for the pane are shown one
    /// page after another.
    fn about(&mut self, app: &App, about: &About) {
        /// Frames for each page, enough to read it.
        const TURN: usize = 8 * 60;
        /// Far more than any note.
        const MOST: usize = 30;
        let mut column = self.page();
        column.y -= 3;
        if Font::Title.width(about.name) <= COLUMN {
            self.write(&mut column, Font::Title, 1, look::TEXT, about.name);
        } else {
            self.write(&mut column, Font::Body, 2, look::ACCENT, about.name);
        }
        column.y += 2;

        let middle = PANE.y + PANE.height - 14;
        let room = middle - 10 - column.y;
        let mut font = Font::Body;
        let (mut fit, mut lines) = (0, Vec::new());
        for smaller in [Font::Body, Font::Small] {
            font = smaller;
            fit = (room / font.line()) as usize;
            lines.clear();
            for note in about.notes.into_iter().filter(|note| !note.is_empty()) {
                lines.extend_from_slice(&self.lines(font, note, COLUMN, MOST));
            }
            if lines.len() <= fit {
                break;
            }
        }
        let pages = lines.len().div_ceil(fit).max(1);
        let page = app.still as usize / TURN % pages;
        for line in lines.iter().skip(page * fit).take(fit) {
            let (y, color) = (column.y, look::TEXT);
            self.canvas().text(font, LEFT, y, color, Align::Left, line);
            column.y += font.line();
        }

        let mut right = LEFT + COLUMN;
        if pages > 1 {
            let count = format!("{} / {pages}", page + 1);
            self.label(
                Font::Small,
                right,
                middle,
                look::MUTED,
                Align::Right,
                &count,
            );
            right -= Font::Small.width(&count) + 8;
        }
        match &about.trigger {
            Some(Trigger::None) => {
                let (font, lines) = self.fitted(right - LEFT, app.text().cheats_alone);
                self.label(font, LEFT, middle, look::MUTED, Align::Left, &lines[0]);
            }
            Some(Trigger::Combos(combos)) => self.combos(app, combos, right, middle),
            Some(Trigger::Unknown) | None => {}
        }
    }

    /// The buttons to hold, up to `right`. An ellipsis stands for those that do not fit.
    fn combos(&mut self, app: &App, combos: &[Combo], right: i32, middle: i32) {
        const BETWEEN: i32 = 3;
        let font = Font::Small;
        let label = app.text().buttons;
        self.label(font, LEFT, middle, look::MUTED, Align::Left, label);
        let mut x = LEFT + font.width(label) + 8;
        let [plus, or, more] = ["+", "/", "…"].map(|sign| font.width(sign));
        for (i, combo) in combos.iter().enumerate() {
            let buttons = Vec::from_iter(combo.buttons());
            let keys: i32 = buttons.iter().map(|key| hints::key_width(key)).sum();
            let width = keys + (buttons.len() as i32 - 1) * (plus + 2 * BETWEEN);
            let is_last = i + 1 == combos.len();
            let after = if is_last { 0 } else { or + more + 4 * BETWEEN };
            if x + width + after > right {
                return self.label(font, x, middle, look::MUTED, Align::Left, "…");
            }
            for (i, key) in buttons.into_iter().enumerate() {
                if i > 0 {
                    self.label(font, x + BETWEEN, middle, look::MUTED, Align::Left, "+");
                    x += plus + 2 * BETWEEN;
                }
                x += self.button(look::TEXT, key, x, middle);
            }
            if !is_last {
                self.label(font, x + 2 * BETWEEN, middle, look::MUTED, Align::Left, "/");
                x += or + 4 * BETWEEN;
            }
        }
    }

    /// How far reading the games is.
    fn reading(&mut self, progress: &Progress) {
        self.page();
        let step = progress.step();
        let center = PANE.x + PANE.width / 2;
        self.label(
            Font::Title,
            center,
            70,
            look::TEXT,
            Align::Center,
            step.what,
        );
        let part = step.done as f32 / step.total.max(1) as f32;
        self.bar(LEFT + 6, 92, COLUMN - 12, part, look::BAR);
        if step.total > 0 {
            let count = format!("{} / {}", step.done, step.total);
            self.label(Font::Body, center, 114, look::MUTED, Align::Center, &count);
        }
    }

    // ---- The lower screen -----------------------------------------------------------------

    fn lower(&mut self, app: &App, progress: Option<&Progress>) {
        let is_reading = progress.is_some_and(|p| p.kind == Kind::Reading);
        if let Some(progress) = progress.filter(|_| is_reading) {
            let step = progress.step();
            for (cell, icon) in step.icons.iter().enumerate() {
                let (x, y) = position(app.grid_for(step.total), cell, 0.0);
                self.tile(icon, x, y);
            }
            if step.total > 0 {
                self.footer(app, &hints::reading(app.text()));
                if let Some(left) = &step.left {
                    self.time_left(app, left.as_secs(), 244, 175);
                }
            }
            return;
        }
        if app.is_starting {
            return self.starting(app);
        }
        match &app.view {
            View::Opening => {}
            View::Blocked(_) => self.console(Console::Ds),
            View::Games => self.games(app),
            View::Settings(section) => self.settings(app, *section),
            View::Tweaks(part, rows) => self.tweaks(app, *part, rows),
            View::Keys => self.keys(app),
            View::Cheats(list) => self.cheats(app, list),
            View::Slots(list) => self.slots(app, list),
            View::Scan(scan) => self.scan(app, scan),
            View::Typing(typing) => self.typing(app, typing),
            View::Folders(list) => self.folders(app, list),
        }
        let window = progress.map(|p| (p, p.kind));
        if let Some((progress, Kind::Window { can_stop })) = window {
            return self.work(app, progress, can_stop);
        }
        let hints = app.hints();
        if let Some(message) = &app.message {
            self.message(message, app.is_good_news);
        } else if let Some(ask) = &app.asking {
            match ask {
                Ask::Quit => {
                    let mut column = self.window(Some(look::WARN));
                    let text = app.text();
                    self.write(&mut column, Font::Body, 2, look::TEXT, text.quit_ask);
                    column.y += 4;
                    self.write(&mut column, Font::Small, 3, look::MUTED, text.quit_restarts);
                }
                Ask::Delete(held) => self.deletion(app, *held),
                Ask::Sync(difference) => self.difference(app, difference),
                Ask::Update(offer) => self.offer(app, offer),
            }
        } else if let Some(choice) = &app.choice {
            self.choosing(app, choice);
        }
        if app.message.is_some() || app.asking.is_some() || app.choice.is_some() {
            return self.hints(&hints, |hint| app.is_pressed(&hints, hint));
        }
        self.footer(app, &hints);
    }

    /// The hints below a view.
    fn footer(&mut self, app: &App, hints: &Hints) {
        const EDGE: i32 = 8;
        let line = Rect::new(EDGE, HINTS_TOP, SCREEN.width - 2 * EDGE, 1);
        self.canvas().fill(line, look::TEXT, OPAQUE);
        self.hints(hints, |hint| app.is_pressed(hints, hint));
    }

    /// A console, when nothing else can be done.
    fn console(&mut self, console: Console) {
        let image = self.art.consoles[consoles::place(console)].clone();
        let x = (SCREEN.width - image.width) / 2;
        let y = (HINTS_TOP - image.height) / 2;
        self.canvas().image(&image, x, y, OPAQUE);
    }

    /// What to know before the launcher is gone.
    fn starting(&mut self, app: &App) {
        let text = app.text();
        let mut column = self.window(None);
        self.write(&mut column, Font::Title, 1, look::TEXT, text.starting);
        column.y += 6;
        self.write(&mut column, Font::Body, 5, look::MUTED, text.come_back);
    }

    /// An empty window over everything else, and where to write in it. With a dot of
    /// this color beside the first line, if there is one.
    fn window(&mut self, mark: Option<Color>) -> Column {
        let (color, alpha) = look::SHADE;
        self.canvas().fill(SCREEN, color, alpha);
        self.card(WINDOW, LARGE);
        let mut column = Column::new(WINDOW_LEFT, WINDOW_TOP, WINDOW_COLUMN);
        if let Some(color) = mark {
            let middle = WINDOW_TOP + Font::Body.middle();
            self.dot(WINDOW_LEFT - 2, middle, color);
            column.x += 10;
            column.width -= 10;
        }
        column
    }

    fn message(&mut self, message: &str, is_good: bool) {
        let mark = if is_good { look::GOOD } else { look::WARN };
        let mut column = self.window(Some(mark));
        // Long ones get smaller letters rather than being cut.
        let is_long = self.lines(Font::Body, message, column.width, 7).len() > 6;
        let font = if is_long { Font::Small } else { Font::Body };
        self.write(&mut column, font, 8, look::TEXT, message);
    }

    /// Asks whether to share the save before the game starts.
    fn difference(&mut self, app: &App, difference: &Difference) {
        let text = app.text();
        let mut column = self.window(Some(look::WARN));
        self.write(&mut column, Font::Body, 2, look::WARN, text.sync_ask);
        column.y += 2;
        // The one that stays is green.
        let sides = [
            (text.here, difference.here, difference.is_newer_here),
            (text.there, difference.there, !difference.is_newer_here),
        ];
        for (label, when, stays) in sides {
            let color = if stays { look::GOOD } else { look::TEXT };
            let line = fill(label, date(app, when));
            self.write(&mut column, Font::Small, 1, color, &line);
        }
        let what = match difference {
            Difference {
                is_newer_here: false,
                there: None,
                ..
            } => text.sync_gone,
            Difference {
                is_conflict: true, ..
            } => text.sync_both,
            Difference {
                is_newer_here: true,
                ..
            } => text.sync_sends,
            _ => text.sync_replaces,
        };
        column.y += 2;
        self.write(&mut column, Font::Small, 4, look::MUTED, what);
    }

    /// Asks whether to delete the selected game, or the selected slot.
    fn deletion(&mut self, app: &App, held: u32) {
        let text = app.text();
        let mut facts = Vec::new();
        let (ask, name) = if let View::Slots(list) = &app.view {
            let Some(slot) = list.slots.get(app.list.selected) else {
                return;
            };
            if slot.there.is_some() {
                facts.push((look::MUTED, text.slot_delete_all.to_owned()));
            }
            if slot.here.is_some() {
                facts.push((look::GOOD, text.slot_delete_keeps.to_owned()));
            }
            let name = app.slot_name(slot.number, slot.name.as_deref());
            (text.slot_delete_ask, name)
        } else {
            let Some(game) = app.selected_game() else {
                return;
            };
            let megabytes = game.size.div_ceil(1 << 20);
            facts.push((look::MUTED, fill(text.delete_frees, megabytes)));
            if game.save.is_some() {
                facts.push((look::GOOD, text.delete_keeps.to_owned()));
            }
            (text.delete_ask, game.title(app.language()))
        };
        let mut column = self.window(Some(look::WARN));
        self.write(&mut column, Font::Body, 1, look::WARN, ask);
        self.write(&mut column, Font::Body, 2, look::TEXT, &name);
        column.y += 2;
        for (color, fact) in &facts {
            self.write(&mut column, Font::Small, 2, *color, fact);
        }
        // Fills up while it is held.
        let part = held as f32 / DELETE_FRAMES as f32;
        self.bar(WINDOW_LEFT, BAR_TOP, WINDOW_COLUMN, part, [look::WARN; 2]);
    }

    /// Something long that is going on.
    fn work(&mut self, app: &App, progress: &Progress, can_stop: bool) {
        let mut column = self.window(None);
        let step = progress.step();
        self.write(&mut column, Font::Body, 3, look::TEXT, step.what);
        if !step.line.is_empty() {
            column.y += 2;
            self.write(&mut column, Font::Small, 2, look::MUTED, &step.line);
        }
        if !step.why.is_empty() {
            column.y += 4;
            self.write(&mut column, Font::Small, 3, look::MUTED, step.why);
        }
        if step.total > 0 {
            let part = step.done as f32 / step.total as f32;
            self.bar(WINDOW_LEFT, BAR_TOP, WINDOW_COLUMN, part, look::BAR);
        } else {
            // Something moves, so that nobody takes it for a crash.
            const LENGTH: i32 = 46;
            let track = WINDOW_COLUMN - LENGTH;
            let at = progress.frames() as i32 * 2 % (2 * track);
            let x = WINDOW_LEFT + at.min(2 * track - at);
            let colors = look::BAR;
            self.bar(WINDOW_LEFT, BAR_TOP, WINDOW_COLUMN, 0.0, colors);
            self.canvas()
                .stretched(&baked::BAR, x, BAR_TOP, LENGTH, colors, OPAQUE);
        }
        let hints = hints::wait(app.text());
        if let Some(left) = &step.left {
            let right = WINDOW_LEFT + WINDOW_COLUMN;
            self.time_left(app, left.as_secs(), right, hints.middle);
        }
        if can_stop {
            self.hints(&hints, |hint| app.is_pressed(&hints, hint));
        }
    }

    fn time_left(&mut self, app: &App, seconds: u64, right: i32, middle: i32) {
        let text = app.text();
        let left = match seconds {
            0..=1 => text.time_soon.to_owned(),
            2..60 => fill(text.time_left, format!("{seconds} s")),
            _ => fill(text.time_left, format!("{} min", seconds.div_ceil(60))),
        };
        self.label(Font::Small, right, middle, look::MUTED, Align::Right, &left);
    }

    /// Draws in the part of the screen above the hints.
    fn above_hints(&mut self, draw: impl FnOnce(&mut Self)) {
        let area = Rect::new(0, 0, SCREEN.width, HINTS_TOP);
        let before = self.canvas().limit(area);
        draw(self);
        self.fade();
        self.canvas().unlimit(before);
    }

    /// Shows how much more there is, if not everything fits.
    fn scroll_bar(&mut self, grid: &Grid, len: usize, scroll: f32) {
        let hidden = grid.max_scroll(len);
        if hidden > 0.0 {
            // Taller when there is less to scroll.
            let track = HINTS_TOP as f32 - 14.0;
            let bar = (track * track / (track + hidden)).max(20.0);
            let y = 7.0 + (track - bar) * scroll / hidden;
            let area = Rect::new(251, y.round() as i32, 3, bar.round() as i32);
            let color = look::TEXT;
            self.canvas().fill(area, color, 13);
        }
    }

    /// Draws the cells of a list that can be seen, and the ring around the selected one. `draw`
    /// gets the place of each.
    fn list(&mut self, app: &App, len: usize, mut draw: impl FnMut(&mut Self, usize, Rect)) {
        let (place, (grid, _)) = (&app.list, app.cells());
        let held = app.stylus_on_view().filter(|(_, y)| *y < HINTS_TOP);
        let (width, height) = (grid.cell.0 as i32, grid.cell.1 as i32);
        let mut draw_all = |stage: &mut Self| {
            for index in grid.visible(len, place.scroll, HINTS_TOP as f32) {
                let (x, y) = position(grid, index, place.scroll);
                let area = Rect::new(x, y, width, height);
                stage.slab(area, held.is_some_and(|(x, y)| area.contains(x, y)));
                draw(stage, index, area);
            }
            if let Some((x, y)) = place.ring.filter(|_| len > 0) {
                let y = (y - place.scroll).round() as i32;
                let area = Rect::new(x.round() as i32, y, width, height);
                stage.halo(area, MEDIUM, look::RING);
            }
        };
        if grid.max_scroll(len) == 0.0 {
            return draw_all(self);
        }
        self.above_hints(|stage| {
            draw_all(stage);
            stage.scroll_bar(grid, len, place.scroll);
        });
    }

    /// A row with a name and a value. If they do not fit, the name is cut.
    fn choice(&mut self, (x, y): (i32, i32), margin: i32, name: &str, value: &str) {
        const APART: i32 = 10;
        let middle = y + ROW_MIDDLE;
        let room = ROW_WIDTH - margin - ROW_MARGIN;
        let whole = Font::Small.width(value) + APART;
        let whole = if value.is_empty() { 0 } else { whole };
        let font = Font::Body;
        let name = self.lines(font, name, room - whole, 1);
        self.label(font, x + margin, middle, look::TEXT, Align::Left, &name[0]);
        if !value.is_empty() {
            let right = x + ROW_WIDTH - ROW_MARGIN;
            self.label(
                Font::Small,
                right,
                middle,
                look::ACCENT,
                Align::Right,
                value,
            );
        }
    }

    /// What the camera sees, and where the code should be.
    fn viewfinder(&mut self, seen: &Arc<Image>) {
        const SIDE: i32 = 168;
        const ARM: i32 = 24;
        const WIDTH: i32 = 3;
        self.canvas().image(seen, 0, 0, OPAQUE);
        let (left, top) = ((SCREEN.width - SIDE) / 2, (SCREEN.height - SIDE) / 2);
        // The dark edge keeps them visible over something white.
        for (more, color, alpha) in [(1, look::TEXT, OPAQUE / 2), (0, WHITE, OPAQUE)] {
            let mut fill = |x: i32, y: i32, width: i32, height: i32| {
                let area = Rect::new(x - more, y - more, width + 2 * more, height + 2 * more);
                self.canvas().fill(area, color, alpha);
            };
            for (x, along) in [(left, left), (left + SIDE - WIDTH, left + SIDE - ARM)] {
                for (y, down) in [(top, top), (top + SIDE - WIDTH, top + SIDE - ARM)] {
                    fill(along, y, ARM, WIDTH);
                    fill(x, down, WIDTH, ARM);
                }
            }
        }
    }

    /// What to do with the camera.
    fn scan(&mut self, app: &App, scan: &Scan) {
        const CARD: Rect = Rect::new(12, 12, 232, 136);
        const MARGIN: i32 = 14;
        let text = app.text();
        self.card(CARD, LARGE);
        let width = CARD.width - 2 * MARGIN;
        let parts = [
            (Font::Body, 4, look::TEXT, text.cloud_scan_how),
            (Font::Small, 3, look::MUTED, text.cloud_scan_focus),
            (Font::Small, 2, look::WARN, text.cloud_scan_wrong),
        ];
        let parts = &parts[..if scan.is_wrong { 3 } else { 2 }];
        const APART: i32 = 7;
        let heights = parts
            .iter()
            .map(|(font, lines, _, text)| self.height(*font, *lines, width, text) + APART);
        let height = heights.sum::<i32>() - APART;
        let y = CARD.y + (CARD.height - height) / 2;
        let mut column = Column::new(CARD.x + MARGIN, y, width);
        for (font, lines, color, text) in parts {
            self.write(&mut column, *font, *lines, *color, text);
            column.y += APART;
        }
    }

    /// Cheats and their folders, with how many are on in each.
    fn cheats(&mut self, app: &App, list: &CheatList) {
        let selected = app.selected_tweaks().cheats;
        let is_on = |cheat: &&cheats::Cheat| selected.contains(&cheat.id);
        self.list(app, list.len(), |stage, index, area| {
            match list.entry(index) {
                Some(CheatRow::Folder(folder)) => {
                    let on = folder.cheats.iter().filter(is_on).count();
                    let count = format!("{on} / {}", folder.cheats.len());
                    let image = stage.art.folder.clone();
                    let (x, y) = (area.x, area.y);
                    let top = y + ROW_MIDDLE - image.height / 2;
                    stage.canvas().image(&image, x + ROW_MARGIN, top, OPAQUE);
                    stage.choice((x, y), ROW_MARGIN + 26, &folder.name, &count);
                }
                Some(CheatRow::Cheat(cheat)) => {
                    stage.row(
                        &Item::new(&cheat.name, "", End::Switch(is_on(&cheat))),
                        area,
                    );
                }
                None => {}
            }
        });
    }

    /// The save slots with their dates, and one to add another. A dot marks the one in use.
    fn slots(&mut self, app: &App, list: &SlotList) {
        const MARGIN: i32 = ROW_MARGIN + 14;
        let text = app.text();
        let chosen = app.selected_tweaks().save_slot;
        self.list(app, list.len(), |stage, index, Rect { x, y, .. }| {
            let middle = y + ROW_MIDDLE;
            let Some(slot) = list.slots.get(index) else {
                // A plus sign.
                let (left, top) = (x + ROW_MARGIN - 1, middle - 4);
                let canvas = stage.canvas();
                canvas.fill(Rect::new(left, top + 3, 8, 2), look::ACCENT, OPAQUE);
                canvas.fill(Rect::new(left + 3, top, 2, 8), look::ACCENT, OPAQUE);
                let (x, new) = (x + MARGIN, text.slot_new);
                return stage.label(Font::Body, x, middle, look::ACCENT, Align::Left, new);
            };
            if slot.number == chosen {
                stage.dot(x + ROW_MARGIN, middle, look::GOOD);
            }
            let value = match (slot.here, slot.there) {
                (Some(_), _) => date(app, slot.here),
                (None, Some(_)) => text.slot_there_only.to_owned(),
                (None, None) => text.slot_empty.to_owned(),
            };
            let name = app.slot_name(slot.number, slot.name.as_deref());
            stage.choice((x, y), MARGIN, &name, &value);
        });
    }

    fn folders(&mut self, app: &App, list: &FolderList) {
        const MARGIN: i32 = ROW_MARGIN + 26;
        let browser = &list.browser;
        if browser.is_empty() {
            let text = app.text().no_folders;
            return self.label(Font::Body, 128, 78, look::MUTED, Align::Center, text);
        }
        self.list(app, browser.len(), |stage, index, Rect { x, y, .. }| {
            let (left, middle) = (x + ROW_MARGIN, y + ROW_MIDDLE);
            let name = if let Some(name) = browser.folders.get(index) {
                let image = stage.art.folder.clone();
                let top = middle - image.height / 2;
                stage.canvas().image(&image, left, top, OPAQUE);
                name
            } else {
                // A sheet with some lines.
                let (paper, ink) = (look::TEXT, look::BAR[1]);
                let (canvas, top) = (stage.canvas(), middle - 7);
                canvas.fill(Rect::new(left + 3, top, 12, 14), paper, OPAQUE);
                for line in [3, 6, 9] {
                    let line = Rect::new(left + 5, top + line, 8, 1);
                    canvas.fill(line, ink, OPAQUE);
                }
                &browser.files[index - browser.folders.len()]
            };
            stage.choice((x, y), MARGIN, name, "");
        });
    }

    fn typing(&mut self, app: &App, typing: &Typing) {
        // Where the text is.
        let (left, middle) = (12, 14);
        self.slab(Rect::new(4, 3, 248, 22), false);
        let [before, after] = &typing.near;
        let caret = left + Font::Body.width(before);
        self.label(Font::Body, left, middle, look::TEXT, Align::Left, before);
        self.label(Font::Body, caret, middle, look::TEXT, Align::Left, after);
        if typing.lines.iter().all(String::is_empty) {
            let name = typed(app, typing);
            self.label(Font::Body, left + 4, middle, look::MUTED, Align::Left, name);
        }
        if app.still % 60 < 36 {
            let caret = Rect::new(caret, middle - 7, 1, 14);
            self.canvas().fill(caret, look::ACCENT, OPAQUE);
        }

        let keyboard = &typing.keyboard;
        for index in 0..KEYBOARD_KEYS {
            let (x, y, columns) = keyboard::position(index);
            let (x, y) = (x as i32, y as i32);
            let width = keyboard::width(columns) as i32;
            self.slab(Rect::new(x, y, width, KEY.1 as i32), false);
            let middle = x + (keyboard::width(columns) / 2.0) as i32;
            self.key(keyboard, keyboard.key(index), middle, y);
        }
        let (x, y, columns) = keyboard::position(keyboard.selected);
        let width = keyboard::width(columns) as i32;
        let area = Rect::new(x as i32, y as i32, width, KEY.1 as i32);
        self.halo(area, SMALL, look::RING);
    }

    /// What is written on a key. `x` is its middle, and `y` its top.
    fn key(&mut self, keyboard: &Keyboard, key: Key, x: i32, y: i32) {
        let middle = y + KEY.1 as i32 / 2;
        let mut write =
            |text: &str| self.label(Font::Body, x, middle, look::TEXT, Align::Center, text);
        let (mask, color): (&'static Mask, _) = match key {
            Key::Char(' ') => {
                let line = Rect::new(x - 12, y + 14, 24, 2);
                return self.canvas().fill(line, look::MUTED, OPAQUE);
            }
            Key::Char(c) => return write(c.encode_utf8(&mut [0; 4])),
            Key::Symbols if keyboard.page == Page::Symbols => return write("abc"),
            Key::Symbols => return write("#+="),
            Key::Shift => {
                let color = match keyboard.page {
                    Page::Small => look::TEXT,
                    Page::Capital | Page::Capitals => look::ACCENT,
                    Page::Symbols => look::MUTED,
                };
                if keyboard.page == Page::Capitals {
                    let line = Rect::new(x - 6, y + 19, 12, 1);
                    self.canvas().fill(line, look::ACCENT, OPAQUE);
                }
                (&baked::SHIFT, color)
            }
            Key::Delete => (&baked::ERASE, look::TEXT),
            Key::Left => (&baked::LEFT, look::TEXT),
            Key::Right => (&baked::RIGHT, look::TEXT),
        };
        let (x, y) = (x - mask.width / 2, middle - mask.height / 2);
        self.canvas().stencil(mask, x, y, color);
    }
}

/// Upper left corner of a cell.
fn position(grid: &Grid, index: usize, scroll: f32) -> (i32, i32) {
    let (x, y) = grid.position(index, scroll);
    (x.round() as i32, y.round() as i32)
}

/// What is being typed.
fn typed(app: &App, typing: &Typing) -> &'static str {
    let text = app.text();
    match typing.what {
        Typed::Slot { .. } => text.slot_name,
        Typed::Account(Setting::Server) => text.cloud_server,
        Typed::Account(Setting::User) => text.cloud_user,
        Typed::Account(_) => text.cloud_token,
    }
}

/// When a save was made, if there is one.
fn date(app: &App, seconds: Option<u64>) -> String {
    match seconds {
        Some(seconds) => text::date(app.language(), seconds, app.system.now()),
        None => app.text().nothing.to_owned(),
    }
}
