//! The games in frames, on pages side by side, with the round tools above them, and what is said
//! about the selected one on the upper screen.

use super::cards::grown;
use super::*;
use crate::ui::tools::{self, MARKS_TOP, MOST_MARKS, SIDE as DISC, TOP, TRACK, Tool};

/// Around a picture on the upper screen, and how much of it can be seen on every side.
const FRAME: [Color; 2] = [Color::rgb(224, 224, 229), Color::rgb(206, 207, 214)];
const BORDER: i32 = 4;
/// From the sides of the upper screen to what is written along them, and between two things.
const EDGE: i32 = 12;
const APART: i32 = 7;
/// Where the page beside the one that is shown begins.
const NEXT: i32 = 223;

const RED: Color = Color::rgb(218, 44, 52);
const INDIGO: Color = Color::rgb(82, 74, 206);

/// What is on a tool, and its color.
fn sign(tool: Tool, by_title: bool) -> (&'static Mask, Color) {
    match tool {
        Tool::Games(Console::Ds) => (&baked::DS_TOOL, RED),
        Tool::Games(_) => (&baked::GBA_TOOL, INDIGO),
        // The order that it changes to.
        Tool::Sort if by_title => (&baked::LARGE_CLOCK, Color::rgb(236, 132, 16)),
        Tool::Sort => (&baked::ORDER, Color::rgb(236, 132, 16)),
        Tool::Sync => (&baked::CLOUD, Color::rgb(0, 160, 196)),
        Tool::Slots => (&baked::DISK, Color::rgb(34, 160, 72)),
        Tool::Cheats => (&baked::STAR, Color::rgb(168, 66, 208)),
        Tool::Tweaks => (&baked::SLIDERS, Color::rgb(86, 90, 104)),
        Tool::Delete => (&baked::BIN, look::WARN),
        Tool::Settings => (&baked::GEAR, Color::rgb(52, 53, 60)),
    }
}

impl Stage {
    // ---- The upper screen -----------------------------------------------------------------

    /// The first line: what this is, the clock and the state of everything.
    pub(super) fn status(&mut self, app: &App, title: Option<&str>) {
        let middle = STATUS_MIDDLE;
        let minutes = app.system.now() / 60;
        let clock = format!("{:02}:{:02}", minutes / 60 % 24, minutes % 60);
        let mut x = 256 - EDGE;
        self.label(Font::Body, x, middle, look::TEXT, Align::Right, &clock);
        x -= Font::Body.width("00:00") + APART + baked::BATTERY.width;
        self.battery(app, x, middle);
        // The place of the cloud is always kept, so that nothing else depends on it.
        x -= APART + baked::CLOUD.width;
        if app.config.cloud.is_ready() {
            let color = match app.link {
                Link::Unknown => look::MUTED,
                Link::Good => look::ACCENT,
                Link::Down => look::WARN,
            };
            let y = middle - baked::CLOUD.height / 2;
            self.canvas().stencil(&baked::CLOUD, x, y, color);
        }
        if let Some(title) = title {
            let (font, lines) = self.fitted(status_room(), title);
            self.label(font, EDGE, middle, look::TEXT, Align::Left, &lines[0]);
        }
    }

    /// Where the selected game is among the others, and their order.
    pub(super) fn count(&mut self, app: &App) {
        const MIDDLE: i32 = 182;
        let text = app.text();
        let sort = match app.config.sort {
            SortMode::Recent => text.by_recent,
            _ => text.by_title,
        };
        let (at, len) = (app.games.selected + 1, app.library.games.len());
        let count = format!("{at} / {len} · {sort}");
        let right = 256 - EDGE;
        self.label(
            Font::Small,
            right,
            MIDDLE,
            look::MUTED,
            Align::Right,
            &count,
        );
    }

    /// The cover or the icon of a game in a frame. Returns the column beside it.
    pub(super) fn picture(&mut self, game: &Game, cover: Option<Arc<Image>>) -> Column {
        let middle = PANE.y + PANE.height / 2;
        let left = LEFT - 2 * BORDER;
        let (width, height) = match &cover {
            Some(cover) => (cover.width, cover.height),
            None => (72, 72),
        };
        // Taller ones leave more room beside them.
        let column = (width + 2 * BORDER).max(80);
        let area = Rect::new(
            left + (column - width) / 2,
            middle - height / 2,
            width,
            height,
        );
        self.raised(grown(area, BORDER), SMALL, FRAME);
        if let Some(cover) = cover {
            self.canvas().image(&cover, area.x, area.y, OPAQUE);
        } else {
            let icon = self.icon(game);
            if let Icon::Cartridge { initials, plastic } = &icon {
                self.cartridge(area, plastic, (Font::Title, initials), true);
            } else {
                self.canvas().fill(area, WHITE, OPAQUE);
                self.draw_icon(&icon, area.x + (width - 2 * ICON) / 2, middle, 2);
            }
        }
        let x = left + column + 12;
        Column::new(x, 0, LEFT + COLUMN + 4 - x)
    }

    /// What stands for a game without a cover: its frame is full of its color.
    fn cartridge(
        &mut self,
        area: Rect,
        plastic: &[Color; 2],
        (font, initials): (Font, &str),
        is_large: bool,
    ) {
        let mask = if is_large {
            self.canvas().patch(&baked::CARD_7, area, *plastic, OPAQUE);
            &baked::MEDIUM_CARTRIDGE
        } else {
            let (mask, width) = (&baked::COVER_4, area.width);
            self.canvas()
                .stretched(mask, area.x, area.y, width, *plastic, OPAQUE);
            &baked::SMALL_CARTRIDGE
        };
        let (x, y) = (
            area.x + (area.width - mask.width) / 2,
            area.y + (area.height - mask.height) / 2,
        );
        self.canvas().stencil(mask, x, y, WHITE);
        let (middle, label) = (area.x + area.width / 2, y + mask.height * 21 / 50);
        self.label(font, middle, label, plastic[1], Align::Center, initials);
    }

    // ---- The lower screen -----------------------------------------------------------------

    pub(super) fn tile(&mut self, icon: &Icon, x: i32, y: i32) {
        self.piece(|art| &art.frame, x, y);
        let (inner, middle) = (Rect::new(x + 3, y + 3, 34, 34), y + 20);
        if let Icon::Cartridge { initials, plastic } = icon {
            self.cartridge(inner, plastic, (Font::Small, initials), false);
        } else {
            self.draw_icon(icon, x + 4, middle, 1);
        }
    }

    /// The page with the selected game, and the beginning of the next one.
    pub(super) fn games(&mut self, app: &App) {
        let (grid, place, games) = (app.games_grid(), &app.games, &app.library.games);
        let (width, height) = (grid.cell.0 as i32, grid.cell.1 as i32);
        if games.is_empty() {
            // Where they will be.
            const FAINT: u8 = OPAQUE * 3 / 8;
            for index in 0..grid.columns * grid.visible_rows {
                let (x, y) = position(grid, index, 0.0);
                let Piece { image, margin } = &self.art.frame;
                let (image, margin) = (image.clone(), *margin);
                self.canvas().image(&image, x - margin, y - margin, FAINT);
            }
        }
        for index in grid.visible(games.len(), place.scroll, HINTS_TOP as f32) {
            let (x, y) = position(grid, index, place.scroll);
            if x < SCREEN.width && x + width > 0 {
                let icon = self.tile_of(&games[index]);
                self.tile(&icon, x, y);
            }
        }
        if let Some(ring) = place.ring.filter(|_| !games.is_empty()) {
            let (x, y) = grid.moved(ring, place.scroll);
            let area = Rect::new(x.round() as i32, y.round() as i32, width, height);
            if area.x < SCREEN.width && area.x + width > 0 {
                // The tools are about this game, even when one of them has the ring.
                let colors = match app.tool_selected() {
                    Some(_) => look::RESTING_RING,
                    None => look::RING,
                };
                self.halo(area, SMALL, colors);
            }
        }
        let last = grid.max_scroll(games.len());
        if let Some(pitch) = grid.pages.filter(|_| last > 0.0) {
            // What is on the next page is not as clear as the rest, until it gets closer.
            let page = (place.scroll / pitch).round();
            let away = (page * pitch - place.scroll).round() as i32;
            let shade = 13 - away.abs() * 26 / pitch as i32;
            if page * pitch < last && shade > 0 {
                let (left, height) = (NEXT + away, MARKS_TOP - DISC - 2);
                let area = Rect::new(left, DISC + 2, SCREEN.width - left, height);
                self.canvas().fill(area, look::PAPER, shade as u8);
            }
        }
        let page = if last > 0.0 { place.scroll / last } else { 0.0 };
        self.pages(grid.count(games.len()), page);
        self.tools(app);
    }

    /// Which page this is: the first for 0, and the last for 1.
    fn pages(&mut self, count: usize, at: f32) {
        if count < 2 {
            return;
        }
        let blue = look::RING[1];
        if count > MOST_MARKS {
            // There is no room for one each.
            const MARK: i32 = 14;
            let left = 128 - TRACK / 2;
            let line = Rect::new(left, MARKS_TOP + 2, TRACK, 1);
            self.canvas().fill(line, look::FAINT, OPAQUE);
            let x = left + (at * (TRACK - MARK) as f32).round() as i32;
            let mark = Rect::new(x, MARKS_TOP + 1, MARK, 3);
            return self.canvas().fill(mark, blue, OPAQUE);
        }
        let current = (at * (count - 1) as f32).round() as usize;
        for page in 0..count {
            let color = if page == current { blue } else { look::FAINT };
            let x = tools::mark(count, page);
            self.canvas().stencil(&baked::PAGE_DOT, x, MARKS_TOP, color);
        }
    }

    /// The round buttons above the games, and the name of the one in use.
    fn tools(&mut self, app: &App) {
        let by_title = app.config.sort == SortMode::Title;
        let (held, selected) = (app.tool_held(), app.tool_selected());
        let mut named = None;
        for (tool, x) in app.tools() {
            let (mask, color) = sign(tool, by_title);
            let is_held = held == Some(tool) && app.can_use(tool);
            // It goes down while it is pressed, and has no shadow then.
            let area = Rect::new(x, TOP + i32::from(is_held), DISC, DISC);
            // The one of the games that are shown is full of its color.
            let is_here = tool == Tool::Games(app.console_shown());
            let (paper, ink) = match tool {
                _ if is_here || is_held => (color, WHITE),
                _ if app.can_use(tool) => (WHITE, color),
                _ => (WHITE, look::FAINT),
            };
            if is_held {
                self.flat(area, MEDIUM, [paper; 2]);
            } else {
                self.raised(area, MEDIUM, [paper; 2]);
            }
            let left = area.x + (DISC - mask.width) / 2;
            let top = area.y + (DISC - mask.height) / 2;
            self.canvas().stencil(mask, left, top, ink);
            if selected == Some(tool) {
                self.halo(area, MEDIUM, look::RING);
            }
            if tool == Tool::Settings && app.config.updates.newer().is_some() {
                self.news(area.x + DISC - 5, area.y + 2);
            }
            if held == Some(tool) || held.is_none() && selected == Some(tool) {
                named = Some((tool, x));
            }
        }
        let Some((tool, x)) = named else {
            return;
        };
        const HEIGHT: i32 = 17;
        let (name, key) = (app.tool_name(tool), App::tool_key(tool));
        let key_width = key.map_or(0, |key| hints::key_width(key) + hints::GAP);
        let width = key_width + Font::Small.width(name) + 2 * SMALL;
        let left = (x + DISC / 2 - width / 2).clamp(4, SCREEN.width - 4 - width);
        let area = Rect::new(left, TOP + DISC + 4, width, HEIGHT);
        self.raised(area, SMALL, [look::TEXT; 2]);
        let (x, middle) = (left + SMALL, area.y + HEIGHT / 2);
        if let Some(key) = key {
            self.button(WHITE, key, x, middle);
        }
        self.label(Font::Small, x + key_width, middle, WHITE, Align::Left, name);
    }
}

/// What the clock and the rest leave for the title.
fn status_room() -> i32 {
    let state = Font::Body.width("00:00") + baked::BATTERY.width + baked::CLOUD.width;
    256 - 2 * EDGE - state - 3 * APART
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::consoles::CONSOLES;
    use crate::text::{LANGUAGES, of};

    #[test]
    fn titles_fit_beside_the_clock() {
        let mut long = Vec::new();
        for language in LANGUAGES {
            let text = of(language);
            let folders = CONSOLES.map(|c| fill(text.choose_folder, consoles::short(c)));
            let fixed = [
                text.cheats_choose,
                text.settings,
                text.tweaks,
                text.starting,
                text.slot_ask,
                text.slots,
                text.cloud,
                text.cloud_details,
                text.games,
                text.language_sounds,
                text.languages,
                text.speed,
                text.buttons,
                text.about,
                text.updates,
            ];
            let consoles = CONSOLES.map(consoles::name);
            let titles = folders.iter().map(String::as_str).chain(fixed);
            for title in titles.chain(consoles) {
                let width = Font::Small.width(title);
                if width > status_room() {
                    long.push(format!("{title} in {language:?}: {width}"));
                }
            }
        }
        assert!(long.is_empty(), "more than {}: {long:#?}", status_room());
    }
}
