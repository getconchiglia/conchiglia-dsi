//! The round buttons above the games. They can be touched, or reached with the directions: up
//! from the first row of games.

use conchiglia_core::library::SortMode;
use conchiglia_core::nds::Console;
use conchiglia_core::sound::Sound;

use super::input::Action;
use super::{App, View};
use crate::consoles::{self, CONSOLES};
use crate::grid::Direction;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tool {
    /// The games of a console.
    Games(Console),
    /// The order of the games.
    Sort,
    /// The save of the selected game with those of other devices.
    Sync,
    Slots,
    Cheats,
    Tweaks,
    Delete,
    Settings,
}

/// Where they are, and how wide each is with the space around it.
pub const TOP: i32 = 1;
pub const SIDE: i32 = 21;
const PITCH: i32 = 25;
const LEFT: i32 = 8;
/// Between those of the consoles and those of the selected game.
const APART: i32 = 8;
/// The settings are at the end.
const LAST: i32 = 227;

/// The marks of the pages, below the games: where they are, and how far from each other.
pub const MARKS_TOP: i32 = 150;
const MARK: i32 = 5;
const MARK_PITCH: i32 = 9;
/// With more pages than these there is a line instead, this long.
pub const MOST_MARKS: usize = 24;
pub const TRACK: i32 = 200;

/// The left side of the first mark.
pub fn marks_left(pages: usize) -> i32 {
    128 - (pages as i32 * MARK_PITCH - (MARK_PITCH - MARK)) / 2
}

/// That of any other.
pub fn mark(pages: usize, page: usize) -> i32 {
    marks_left(pages) + page as i32 * MARK_PITCH
}

/// The page whose mark is here.
fn page_at(pages: usize, x: i32) -> Option<usize> {
    let (left, width) = if pages > MOST_MARKS {
        (128 - TRACK / 2, TRACK)
    } else {
        let between = (MARK_PITCH - MARK) / 2;
        (marks_left(pages) - between, pages as i32 * MARK_PITCH)
    };
    let along = (x - left) * pages as i32 / width;
    (pages > 1 && (left..left + width).contains(&x)).then_some(along as usize)
}

impl App<'_> {
    /// Those on the screen, with their left sides.
    pub(super) fn tools(&self) -> Vec<(Tool, i32)> {
        if !matches!(self.view, View::Games) {
            return Vec::new();
        }
        let mut x = LEFT;
        let mut next = |tool, apart| {
            let at = x + apart;
            x = at + PITCH;
            (tool, at)
        };
        let mut tools = Vec::with_capacity(9);
        tools.extend(CONSOLES.map(|console| next(Tool::Games(console), 0)));
        tools.push(next(Tool::Sort, APART));
        tools.push(next(Tool::Sync, 0));
        tools.push(next(Tool::Slots, 0));
        // For the GBA there is nothing else to choose.
        if self.console_shown() == Console::Ds {
            tools.push(next(Tool::Cheats, 0));
            tools.push(next(Tool::Tweaks, 0));
        }
        tools.push(next(Tool::Delete, 0));
        tools.push((Tool::Settings, LAST));
        tools
    }

    pub(super) fn tool_at(&self, x: i32, y: i32) -> Option<Tool> {
        const AROUND: i32 = (PITCH - SIDE) / 2;
        let is_there = |left: i32| (left - AROUND..left + SIDE + AROUND).contains(&x);
        let mut tools = self.tools().into_iter();
        let found = tools.find(|(_, left)| is_there(*left) && y < TOP + SIDE + AROUND);
        found.map(|(tool, _)| tool)
    }

    /// The one below the stylus.
    pub(super) fn tool_held(&self) -> Option<Tool> {
        let (x, y) = self.stylus_on_view()?;
        self.tool_at(x, y)
    }

    /// The one that the buttons act on, if not on the games.
    pub(super) fn tool_selected(&self) -> Option<Tool> {
        self.tool.filter(|_| matches!(self.view, View::Games))
    }

    /// Whether it can be used now: most are about the selected game.
    pub(super) fn can_use(&self, tool: Tool) -> bool {
        matches!(tool, Tool::Games(_) | Tool::Settings) || !self.library.games.is_empty()
    }

    pub(super) fn tool_name(&self, tool: Tool) -> &'static str {
        let text = self.text();
        match tool {
            Tool::Games(console) => consoles::name(console),
            Tool::Sort => match self.config.sort {
                SortMode::Title => text.by_recent,
                _ => text.by_title,
            },
            Tool::Sync => text.synchronize,
            Tool::Slots => text.slots,
            Tool::Cheats => text.cheats,
            Tool::Tweaks => text.tweaks,
            Tool::Delete => text.delete,
            Tool::Settings => text.settings,
        }
    }

    /// The button that does the same without going there.
    pub(super) fn tool_key(tool: Tool) -> Option<&'static str> {
        match tool {
            Tool::Sort => Some("Y"),
            Tool::Tweaks => Some("B"),
            Tool::Delete => Some("SELECT"),
            Tool::Settings => Some("X"),
            _ => None,
        }
    }

    /// Goes from the games to the closest tool that can be used, and from there to the others or
    /// back. Returns whether that was meant.
    pub(super) fn go_through_tools(&mut self, direction: Direction) -> bool {
        if !matches!(self.view, View::Games) {
            return false;
        }
        let mut tools = self.tools();
        tools.retain(|(tool, _)| self.can_use(*tool));
        let Some(selected) = self.tool else {
            let grid = self.games_grid();
            let is_top = grid.is_first_row(self.games.selected);
            if direction != Direction::Up || !is_top {
                return false;
            }
            let (left, _) = grid.position(self.games.selected % grid.columns, 0.0);
            let middle = (left + grid.cell.0 / 2.0) as i32;
            let away = |(_, x): &(Tool, i32)| (x + SIDE / 2 - middle).abs();
            self.tool = tools.into_iter().min_by_key(away).map(|(tool, _)| tool);
            self.play(Sound::Move);
            return true;
        };
        let at = tools.iter().position(|(tool, _)| *tool == selected);
        let at = at.unwrap_or_default();
        let to = match direction {
            Direction::Left => at.saturating_sub(1),
            Direction::Right => (at + 1).min(tools.len() - 1),
            Direction::Up => at,
            Direction::Down => {
                self.leave_tools();
                return true;
            }
            Direction::PageUp | Direction::PageDown => {
                self.tool = None;
                return false;
            }
        };
        if to != at {
            self.tool = Some(tools[to].0);
            self.play(Sound::Move);
        }
        true
    }

    pub(super) fn leave_tools(&mut self) {
        if self.tool.take().is_some() {
            self.play(Sound::Move);
        }
    }

    pub(super) fn use_tool(&mut self, tool: Tool) {
        if !self.can_use(tool) {
            return;
        }
        match tool {
            Tool::Games(console) => {
                self.tool = None;
                if self.console_shown() != console {
                    self.play(Sound::Open);
                    self.open_games(console);
                }
            }
            Tool::Sort => self.press(Action::Y),
            Tool::Sync => self.sync_game(),
            Tool::Slots => self.launch(true),
            Tool::Cheats => self.open_cheats(),
            Tool::Tweaks => self.press(Action::Back),
            Tool::Delete => self.press(Action::Select),
            Tool::Settings => self.press(Action::X),
        }
    }

    /// Goes to the page whose mark was touched. Returns whether there is one.
    pub(super) fn turn_page(&mut self, x: i32, y: i32) -> bool {
        const AROUND: i32 = 1;
        if !matches!(self.view, View::Games) || y < MARKS_TOP - AROUND {
            return false;
        }
        let (grid, len) = self.cells();
        let Some(page) = page_at(grid.count(len), x) else {
            return false;
        };
        self.tool = None;
        self.select(grid.first_of(page));
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_page_has_a_mark() {
        for pages in [2, 7, MOST_MARKS] {
            for page in 0..pages {
                let middle = mark(pages, page) + MARK / 2;
                assert_eq!(page_at(pages, middle), Some(page), "{page} of {pages}");
            }
        }
        assert_eq!(page_at(1, 128), None);
        assert_eq!(page_at(3, 40), None);
        // Along the line.
        let left = 128 - TRACK / 2;
        assert_eq!(page_at(60, left), Some(0));
        assert_eq!(page_at(60, left + TRACK - 1), Some(59));
        assert_eq!(page_at(60, left + TRACK), None);
    }
}
