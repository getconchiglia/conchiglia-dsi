//! The settings: large tiles, tall rows with what each one is now, and the window to choose.

use super::cards::grown;
use super::*;
use crate::tweaks::Part;
use crate::ui::settings::{Choice, Credits, Section, What};
use crate::ui::updates::{Offer, megabytes};
use crate::update;

/// Of the square on a tile, and from the sides of the tile to it.
const SQUARE: i32 = 26;
const INSET: i32 = 7;
/// The parts of a switch.
const SWITCH: i32 = baked::SWITCH.width;
/// Something that can be chosen, and what is in use.
const OPTION: [Color; 2] = [Color::rgb(240, 241, 245); 2];
const CHOSEN: [Color; 2] = [Color::rgb(218, 233, 254); 2];

/// What is drawn in a square, and the colors of the square from the top to the bottom.
type Emblem = (&'static Mask, [Color; 2]);

fn emblem(mask: &'static Mask, top: [u8; 3], bottom: [u8; 3]) -> Emblem {
    let color = |[red, green, blue]: [u8; 3]| Color::rgb(red, green, blue);
    (mask, [color(top), color(bottom)])
}

fn folder() -> Emblem {
    emblem(&baked::SIGN_FOLDER, [255, 178, 62], [240, 134, 24])
}

fn star() -> Emblem {
    emblem(&baked::SIGN_STAR, [202, 108, 236], [158, 62, 202])
}

fn globe() -> Emblem {
    emblem(&baked::SIGN_GLOBE, [84, 168, 255], [28, 112, 232])
}

fn emblem_of(setting: Setting) -> Emblem {
    match setting {
        Setting::Open(Section::Gba) => emblem(&baked::SIGN_GBA, [124, 116, 240], [82, 74, 206]),
        Setting::Open(Section::Cloud) => emblem(&baked::SIGN_CLOUD, [56, 200, 226], [0, 150, 190]),
        Setting::Cheats => star(),
        Setting::Open(Section::Console) => globe(),
        Setting::Open(Section::About) => emblem(&baked::SIGN_INFO, [82, 204, 128], [26, 154, 82]),
        _ => folder(),
    }
}

fn emblem_of_tweak(row: Row) -> Emblem {
    match row {
        Row::Cheats => star(),
        Row::Open(Part::Languages) => globe(),
        Row::DsiMode => emblem(&baked::SIGN_DS, [244, 92, 92], [214, 44, 58]),
        Row::Keys => emblem(&baked::SIGN_PAD, [128, 134, 150], [86, 90, 104]),
        _ => emblem(&baked::SIGN_BOLT, [255, 200, 60], [236, 146, 12]),
    }
}

/// How wide the symbol of a button is, or its name for those that have none.
fn key_name_width(key: usize) -> i32 {
    match hints::symbol(KEYS[key]) {
        Some(_) => hints::key_width(KEYS[key]),
        None => Font::Small.width(KEYS[key]),
    }
}

impl Stage {
    // ---- The lower screen -----------------------------------------------------------------

    pub(super) fn settings(&mut self, app: &App, section: Section) {
        let settings = app.settings();
        let is_news = app.config.updates.newer().is_some();
        self.list(app, settings.len(), |stage, index, area| {
            let setting = settings[index];
            let item = app.item(setting);
            if section != Section::All {
                return stage.row(&item, area);
            }
            stage.setting_tile(&item, emblem_of(setting), area);
            if is_news && setting == Setting::Open(Section::About) {
                let (x, middle) = (area.x + INSET + SQUARE - 4, area.y + area.height / 2);
                stage.news(x, middle - SQUARE / 2 + 1);
            }
        });
    }

    /// A dot over the corner of something, because there is a new version.
    pub(super) fn news(&mut self, x: i32, middle: i32) {
        let around = grown(Rect::new(x + 1, middle - 2, 4, 4), 2);
        self.canvas().fill(around, WHITE, OPAQUE);
        self.dot(x, middle, look::WARN);
    }

    pub(super) fn tweaks(&mut self, app: &App, part: Part, rows: &[Row]) {
        let tweaks = app.selected_tweaks();
        self.list(app, rows.len(), |stage, index, area| {
            let item = app.tweak(&tweaks, rows[index]);
            if part == Part::All {
                stage.setting_tile(&item, emblem_of_tweak(rows[index]), area);
            } else {
                stage.row(&item, area);
            }
        });
    }

    /// What is at the end of a row, which goes up to `right`. Returns where there still is room.
    fn end(&mut self, end: End, right: i32, middle: i32) -> i32 {
        const APART: i32 = 9;
        let mask = match end {
            End::Fact | End::Act => return right,
            End::Switch(on) => {
                self.switch(on, right - SWITCH, middle);
                return right - SWITCH - APART;
            }
            End::Open => &baked::ONWARD,
            End::Choose => &baked::BELOW,
        };
        let (x, y) = (right - mask.width, middle - mask.height / 2);
        self.canvas().stencil(mask, x, y, look::FAINT);
        x - APART
    }

    fn switch(&mut self, on: bool, x: i32, middle: i32) {
        let (track, knob) = (&baked::SWITCH, &baked::KNOB);
        let inset = (track.height - knob.height) / 2;
        let top = middle - track.height / 2;
        let color = if on { look::SWITCHED } else { look::FAINT };
        self.canvas().stencil(track, x, top, color);
        let away = if on {
            track.width - knob.width - inset
        } else {
            inset
        };
        self.canvas().stencil(knob, x + away, top + inset, WHITE);
    }

    /// A setting on a whole row, with what it is now below its name.
    pub(super) fn row(&mut self, item: &Item, area: Rect) {
        const BESIDE: i32 = 7;
        let (left, middle) = (area.x + ROW_MARGIN, area.y + area.height / 2);
        let right = area.x + area.width - ROW_MARGIN;
        let room = self.end(item.end, right, middle) - left;
        let (font, name) = self.fitted(room, &item.name);
        let above = if item.value.is_empty() { 0 } else { BESIDE };
        self.label(
            font,
            left,
            middle - above,
            look::TEXT,
            Align::Left,
            &name[0],
        );
        if !item.value.is_empty() {
            let value = self.lines(Font::Small, &item.value, room, 1);
            let color = if item.end == End::Fact {
                look::MUTED
            } else {
                look::ACCENT
            };
            let middle = middle + BESIDE + 1;
            self.label(Font::Small, left, middle, color, Align::Left, &value[0]);
        }
    }

    /// The same on a tile, beside what stands for it.
    fn setting_tile(&mut self, item: &Item, (mask, colors): Emblem, area: Rect) {
        let middle = area.y + area.height / 2;
        let square = Rect::new(area.x + INSET, middle - SQUARE / 2, SQUARE, SQUARE);
        self.flat(square, SMALL, colors);
        let (x, y) = (
            square.x + (SQUARE - mask.width) / 2,
            square.y + (SQUARE - mask.height) / 2,
        );
        self.canvas().stencil(mask, x, y, WHITE);

        let left = square.x + SQUARE + 6;
        let room = area.x + area.width - 4 - left;
        // Their names do not fit in larger letters, and all of them should look the same.
        let font = Font::Small;
        let name = self.lines(font, &item.name, room, 2);
        let value = if item.value.is_empty() {
            Lines::default()
        } else {
            self.lines(font, &item.value, room, 3 - name.len())
        };
        let height = (name.len() + value.len()) as i32 * font.line();
        let mut y = middle - height / 2;
        for (lines, color) in [(&name, look::TEXT), (&value, look::ACCENT)] {
            for line in lines.iter() {
                self.canvas().text(font, left, y, color, Align::Left, line);
                y += font.line();
            }
        }
    }

    /// A button as its symbol or, for those that have none, as its name.
    fn key_name(&mut self, key: usize, color: Color, x: i32, middle: i32) {
        let name = KEYS[key];
        if hints::symbol(name).is_some() {
            self.button(color, name, x, middle);
        } else {
            self.label(Font::Small, x, middle, color, Align::Left, name);
        }
    }

    /// Each button of the console, and the one it presses in the game.
    pub(super) fn keys(&mut self, app: &App) {
        const APART: i32 = 5;
        let keys = app.selected_tweaks().keys;
        self.list(app, KEYS.len(), |stage, key, area| {
            let function = keys.get(key);
            let color = if function == key {
                look::MUTED
            } else {
                look::ACCENT
            };
            let arrow = &baked::ONWARD;
            let (across, middle) = (area.x + area.width / 2, area.y + area.height / 2);
            let [name, other] = [key, function].map(key_name_width);
            let width = name + other + arrow.width + 2 * APART;
            if width > area.width - 2 * APART {
                // Two long names go below each other.
                stage.key_name(key, look::TEXT, across - name / 2, middle - 6);
                return stage.key_name(function, color, across - other / 2, middle + 7);
            }
            let mut x = across - width / 2;
            stage.key_name(key, look::TEXT, x, middle);
            x += name + APART;
            let top = middle - arrow.height / 2;
            stage.canvas().stencil(arrow, x, top, look::FAINT);
            stage.key_name(function, color, x + arrow.width + APART, middle);
        });
    }

    /// Everything that something can be. What it is now has a mark.
    pub(super) fn choosing(&mut self, app: &App, choice: &Choice) {
        const INSET: i32 = 9;
        const MARGIN: i32 = 13;
        let window = choice.window;
        let (color, alpha) = look::SHADE;
        self.canvas().fill(SCREEN, color, alpha);
        self.card(window, LARGE);
        let (left, middle) = (window.x + MARGIN, window.y + 14);
        let title = app.choice_title(choice.what);
        let (font, title) = self.fitted(window.width - 2 * MARGIN, &title);
        self.label(font, left, middle, look::TEXT, Align::Left, &title[0]);
        if let What::Key(key) = choice.what {
            let after = left + font.width(&title[0]) + 7;
            self.key_name(key, look::TEXT, after, middle);
        }
        let grid = &choice.grid;
        let (width, height) = (grid.cell.0 as i32, grid.cell.1 as i32);
        let held = app.gestures.stylus_held();
        for (index, name) in choice.names.iter().enumerate() {
            let (x, y) = position(grid, index, 0.0);
            let area = Rect::new(x, y, width, height);
            let is_now = choice.now == Some(index);
            let (paper, ink) = match held {
                Some((x, y)) if area.contains(x, y) => (look::PRESSED, look::TEXT),
                _ if is_now => (CHOSEN, look::ACCENT),
                _ => (OPTION, look::TEXT),
            };
            self.flat(area, SMALL, paper);
            let middle = y + height / 2;
            if let What::Key(_) = choice.what {
                let left = x + (width - key_name_width(index)) / 2;
                self.key_name(index, ink, left, middle);
                continue;
            }
            let mut right = x + width - INSET;
            if is_now {
                let check = &baked::CHECK;
                right -= check.width;
                let top = middle - check.height / 2;
                self.canvas().stencil(check, right, top, ink);
                right -= 3;
            }
            let (font, name) = self.fitted(right - x - INSET, name);
            self.label(font, x + INSET, middle, ink, Align::Left, &name[0]);
        }
        let ring = choice.place.ring;
        let (x, y) = ring.unwrap_or_else(|| grid.position(choice.place.selected, 0.0));
        let area = Rect::new(x.round() as i32, y.round() as i32, width, height);
        self.halo(area, SMALL, look::RING);
    }

    /// Asks whether to download a new version.
    pub(super) fn offer(&mut self, app: &App, offer: &Offer) {
        let text = app.text();
        let mut column = self.window(None);
        let found = fill(text.update_found, offer.version);
        self.write(&mut column, Font::Body, 2, look::TEXT, &found);
        column.y += 3;
        let facts = [
            fill(text.update_yours, update::current()),
            fill(text.update_size, megabytes(offer.file.size)),
        ];
        for fact in &facts {
            self.write(&mut column, Font::Small, 1, look::ACCENT, fact);
        }
        column.y += 3;
        self.write(&mut column, Font::Small, 4, look::MUTED, text.update_keeps);
    }

    // ---- The upper screen -----------------------------------------------------------------

    /// The selected setting: what it is now, and what there is to know about it.
    pub(super) fn setting(&mut self, app: &App, section: Section) {
        let text = app.text();
        let Some(setting) = app.setting() else {
            return;
        };
        let mut column = self.page();
        // While choosing, the one that would be chosen.
        let chosen = app.choice.as_ref().map(|choice| choice.place.selected);
        match setting {
            Setting::Method => {
                let now = usize::from(address::is_secure(&app.config.cloud.server));
                let now = chosen.unwrap_or(now);
                let ways = [
                    (METHODS[0], text.cloud_http, now == 0),
                    (METHODS[1], text.cloud_https, now == 1),
                ];
                return self.ways(column, text.cloud_method, ways);
            }
            Setting::Open(Section::Cloud) => return self.cloud_state(app, column),
            _ if matches!(section, Section::Cloud | Section::Account) => {
                return self.cloud_state(app, column);
            }
            Setting::Open(Section::Updates) | Setting::Look => return self.versions(app, column),
            Setting::Open(section) => return self.behind(app, section, column),
            _ => {}
        }
        let Item { name, value, end } = app.item(setting);
        let (color, value) = match end {
            End::Switch(true) => (look::GOOD, text.on.to_owned()),
            End::Switch(false) => (look::MUTED, text.off.to_owned()),
            _ => (look::ACCENT, value),
        };
        self.write(&mut column, Font::Title, 2, look::TEXT, &name);
        column.y += 3;
        if !value.is_empty() {
            self.write(&mut column, Font::Body, 2, color, &value);
            column.y += 5;
        }
        if let Some(about) = app.about(setting) {
            self.write(&mut column, Font::Body, 5, look::MUTED, about);
        }
        if let Some(credits) = app.credits(setting) {
            let Credits {
                what,
                license,
                address,
            } = credits;
            self.write(&mut column, Font::Body, 3, look::TEXT, what);
            column.y += 5;
            let license = fill(text.license, license);
            self.write(&mut column, Font::Small, 1, look::MUTED, &license);
            self.write(&mut column, Font::Small, 2, look::MUTED, address);
        }
    }

    /// What there is behind a tile.
    fn behind(&mut self, app: &App, section: Section, mut column: Column) {
        let text = app.text();
        let name = app.section_name(section);
        self.write(&mut column, Font::Title, 1, look::TEXT, name);
        column.y += 3;
        let mut items = Vec::new();
        for setting in app.settings_of(section) {
            let Item { name, value, end } = app.item(setting);
            let value = match end {
                End::Switch(true) => text.on.to_owned(),
                End::Switch(false) => text.off.to_owned(),
                _ => value,
            };
            if !value.is_empty() {
                items.push((name, value));
            }
        }
        // They have to fit.
        let apart = if items.len() > 3 { 0 } else { 5 };
        for (name, value) in &items {
            self.write(&mut column, Font::Small, 1, look::MUTED, name);
            self.write(&mut column, Font::Body, 1, look::TEXT, value);
            column.y += apart;
        }
    }

    /// This version and the last one.
    fn versions(&mut self, app: &App, mut column: Column) {
        let text = app.text();
        let updates = &app.config.updates;
        self.write(&mut column, Font::Title, 1, look::TEXT, text.updates);
        column.y += 3;
        let yours = fill(text.update_yours, update::current());
        self.write(&mut column, Font::Body, 1, look::TEXT, &yours);
        column.y += 3;
        match updates.newer() {
            Some(version) => {
                let found = fill(text.update_there, version);
                self.state(&mut column, look::ACCENT, &found);
            }
            None if updates.checked > 0 => {
                self.state(&mut column, look::GOOD, text.update_none);
            }
            None => self.state(&mut column, look::MUTED, text.update_never),
        }
        if updates.checked > 0 {
            self.write(&mut column, Font::Small, 1, look::MUTED, &app.last_look());
        }
        column.y += 6;
        self.write(&mut column, Font::Small, 4, look::MUTED, text.update_from);
    }
}
