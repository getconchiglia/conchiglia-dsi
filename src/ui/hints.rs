//! What the buttons do now, and where that is written. Touching it does the same.

use super::font::Font;
use super::input::Action;
use super::options::can_delete;
use super::settings::End;
use super::{App, Ask, FolderList, HINTS_TOP, View};
use crate::system::key;
use crate::text::Text;

/// The middle of what is written below the views, and in the windows.
const FOOTER_MIDDLE: i32 = 175;
const WINDOW_MIDDLE: i32 = 152;
/// Where the windows begin and end, and where their hints begin.
const WINDOW: (i32, i32) = (12, 244);
const WINDOW_TOP: i32 = 138;
/// Between a button and what it does.
pub const GAP: i32 = 4;

pub struct Hint {
    pub key: &'static str,
    pub label: &'static str,
    pub action: Action,
}

pub fn hint(key: &'static str, label: &'static str, action: Action) -> Hint {
    Hint { key, label, action }
}

/// Some hints beside each other.
pub struct Hints {
    pub font: Font,
    pub middle: i32,
    top: i32,
    /// Each with its left side, and how wide it is.
    pub items: Vec<(Hint, i32, i32)>,
}

impl Hints {
    /// Puts hints at the same distance from each other and from both sides, in smaller letters
    /// if there is no room otherwise.
    pub fn spread(hints: Vec<Hint>, (left, right): (i32, i32), (top, middle): (i32, i32)) -> Self {
        /// The least that keeps them apart.
        const APART: i32 = 7;
        let count = hints.len() as i32 + 1;
        let room = |font| {
            let widths = hints.iter().map(|h| width(font, h.key, h.label));
            right - left - widths.sum::<i32>()
        };
        let font = if room(Font::Body) >= APART * count {
            Font::Body
        } else {
            Font::Small
        };
        let room = room(font);
        let (mut x, mut items) = (left, Vec::with_capacity(hints.len()));
        for (i, hint) in hints.into_iter().enumerate() {
            // What cannot be divided goes to the first ones.
            x += room / count + i32::from((i as i32) < room % count);
            let width = width(font, hint.key, hint.label);
            items.push((hint, x, width));
            x += width;
        }
        Self {
            font,
            middle,
            top,
            items,
        }
    }

    fn footer(hints: Vec<Hint>) -> Self {
        Self::spread(hints, (0, 256), (HINTS_TOP, FOOTER_MIDDLE))
    }

    fn window(hints: Vec<Hint>) -> Self {
        Self::spread(hints, WINDOW, (WINDOW_TOP, WINDOW_MIDDLE))
    }

    /// The same in a window that goes down to `bottom`.
    fn window_to(bottom: i32, hints: Vec<Hint>) -> Self {
        Self::spread(hints, WINDOW, (bottom - 26, bottom - 14))
    }

    /// What touching this place does. The space around a hint belongs to it too.
    pub fn at(&self, x: i32, y: i32) -> Option<Action> {
        const AROUND: i32 = 6;
        // Nothing is behind the window that could be meant, and below it there is little room.
        if !(self.top..192).contains(&y) {
            return None;
        }
        let is_there = |(_, left, width): &&(Hint, i32, i32)| {
            (left - AROUND..left + width + AROUND).contains(&x)
        };
        self.items.iter().find(is_there).map(|(h, ..)| h.action)
    }
}

/// The symbol of a button. The others have their name written on them.
pub fn symbol(key: &str) -> Option<&'static str> {
    Some(match key {
        "A" => "\u{E0A0}",
        "B" => "\u{E0A1}",
        "X" => "\u{E0A2}",
        "Y" => "\u{E0A3}",
        "UP" => "\u{E0B9}",
        "DOWN" => "\u{E0BA}",
        "LEFT" => "\u{E0BB}",
        "RIGHT" => "\u{E0BC}",
        "L" => "\u{E0C0}",
        "R" => "\u{E0C1}",
        _ => return None,
    })
}

/// Those with their name on them are as wide as it needs.
pub fn key_width(key: &str) -> i32 {
    let named = Font::Small.width(key) + 10;
    symbol(key).map_or(named, |symbol| Font::Keys.width(symbol))
}

pub fn width(font: Font, key: &str, label: &str) -> i32 {
    key_width(key) + GAP + font.width(label)
}

/// While something is going on.
pub fn wait(text: &Text) -> Hints {
    let mut hints = Hints::window(vec![hint("B", text.cancel, Action::Back)]);
    // On the left, since the time is on the right.
    hints.items[0].1 = 28;
    hints
}

/// While the games are read.
pub fn reading(text: &Text) -> Hints {
    let mut hints = Hints::footer(vec![hint("B", text.cancel, Action::Back)]);
    hints.items[0].1 = 12;
    hints
}

impl App<'_> {
    pub(super) fn hints(&self) -> Hints {
        let text = self.text();
        if self.message.is_some() {
            return Hints::window(vec![hint("A", text.close, Action::Confirm)]);
        }
        match &self.asking {
            Some(Ask::Quit) => {
                return Hints::window(vec![
                    hint("A", text.quit, Action::Confirm),
                    hint("B", text.cancel, Action::Back),
                ]);
            }
            Some(Ask::Delete(_)) => {
                return Hints::window(vec![
                    hint("B", text.cancel, Action::Back),
                    hint("X", text.delete_hold, Action::X),
                ]);
            }
            Some(Ask::Sync(_)) => {
                return Hints::window(vec![
                    hint("A", text.synchronize, Action::Confirm),
                    hint("X", text.carry_on, Action::X),
                    hint("B", text.back, Action::Back),
                ]);
            }
            Some(Ask::Update(_)) => {
                return Hints::window(vec![
                    hint("A", text.download, Action::Confirm),
                    hint("B", text.later, Action::Back),
                ]);
            }
            None => {}
        }
        if let Some(choice) = &self.choice {
            let bottom = choice.window.y + choice.window.height;
            let hints = vec![
                hint("A", text.choose, Action::Confirm),
                hint("B", text.cancel, Action::Back),
            ];
            return Hints::window_to(bottom, hints);
        }
        let change = || hint("A", text.change, Action::Confirm);
        // What it does depends on what is selected.
        let use_item = |end| {
            let label = match end {
                End::Fact => return None,
                End::Open => text.open,
                End::Act => text.close,
                End::Choose | End::Switch(_) => text.change,
            };
            Some(hint("A", label, Action::Confirm))
        };
        let back = || hint("B", text.back, Action::Back);
        Hints::footer(match &self.view {
            View::Opening => Vec::new(),
            View::Blocked(_) => vec![hint("A", text.quit, Action::Confirm)],
            View::Games => {
                let confirm = match self.tool_selected() {
                    Some(_) => text.use_it,
                    None if self.library.games.is_empty() => text.pick_folder,
                    None => text.play,
                };
                let mut hints = vec![hint("A", confirm, Action::Confirm)];
                hints.push(match self.tool_selected() {
                    Some(_) => back(),
                    None => hint("START", text.quit, Action::Quit),
                });
                hints
            }
            View::Settings(_) => {
                let end = self.setting().map(|setting| self.item(setting).end);
                let mut hints = Vec::from_iter(end.and_then(use_item));
                hints.push(back());
                hints
            }
            View::Tweaks(..) | View::Keys => {
                let mut hints = match &self.view {
                    View::Tweaks(_, rows) => {
                        let row = rows[self.list.selected];
                        let item = self.tweak(&self.selected_tweaks(), row);
                        Vec::from_iter(use_item(item.end))
                    }
                    _ => vec![change()],
                };
                if self.can_reset() {
                    hints.push(hint("Y", text.reset, Action::Y));
                }
                hints.push(back());
                hints
            }
            View::Cheats(list) if list.can_update() => {
                vec![change(), hint("Y", text.update, Action::Y), back()]
            }
            View::Cheats(_) => vec![change(), back()],
            View::Scan(_) => vec![back()],
            View::Typing(_) => vec![
                hint("B", text.cancel, Action::Back),
                hint("Y", text.delete, Action::Y),
                hint("X", text.done, Action::X),
            ],
            View::Slots(list) => match list.slots.get(self.list.selected) {
                None => vec![hint("A", text.create, Action::Confirm), back()],
                Some(slot) => {
                    let mut hints = vec![
                        hint("A", text.play, Action::Confirm),
                        hint("X", text.rename, Action::X),
                    ];
                    if can_delete(slot) {
                        hints.push(hint("Y", text.delete, Action::Y));
                    }
                    hints.push(back());
                    hints
                }
            },
            View::Folders(FolderList { browser, .. }) => {
                let is_file = browser.file(self.list.selected).is_some();
                let open = if is_file { text.use_it } else { text.open };
                let mut hints = Vec::new();
                if !browser.is_empty() {
                    hints.push(hint("A", open, Action::Confirm));
                }
                hints.push(back());
                let this = if browser.console().is_some() {
                    text.use_folder
                } else {
                    text.auto
                };
                hints.push(hint("X", this, Action::X));
                hints
            }
        })
    }

    /// Whether a hint is being used, with the stylus or with its button.
    pub(super) fn is_pressed(&self, hints: &Hints, hint: &Hint) -> bool {
        let stylus = self.gestures.stylus_held();
        let touched = stylus.and_then(|(x, y)| hints.at(x, y));
        let button = match hint.key {
            "A" => key::A,
            "B" => key::B,
            "X" => key::X,
            "Y" => key::Y,
            "START" => key::START,
            _ => 0,
        };
        touched == Some(hint.action) || self.gestures.holds(button)
    }
}
