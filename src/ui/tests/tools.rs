//! The pages of the games and the tools above them.

use super::*;
use crate::demo::{GBA_FOLDER, gba_file};
use crate::grid::Grid;
use crate::ui::tools::{MARKS_TOP, mark};

fn card(games: usize) -> Card {
    let card = Card::new(games);
    demo::fill_gba(card.root(), 4);
    card.configure(|config| {
        config.gba_folder = Some(GBA_FOLDER.into());
    });
    card
}

impl Hand<'_> {
    fn page(&self) -> f32 {
        self.app.games.scroll / GAMES.pages.unwrap()
    }
}

#[test]
fn pages_follow_the_selection_and_the_stylus() {
    let card = card(40);
    let desk = card.desk();
    let mut hand = Hand::new(&desk);
    // Along the second row, to the next page and back.
    for _ in 0..5 {
        hand.press(key::RIGHT);
    }
    assert_eq!(hand.selected(), 15);
    hand.rest(30);
    assert_eq!(hand.page(), 1.0);
    hand.press(key::LEFT);
    hand.rest(30);
    assert_eq!((hand.selected(), hand.page()), (4, 0.0));
    hand.press(key::R);
    hand.press(key::R);
    hand.rest(30);
    assert_eq!((hand.selected(), hand.page()), (34, 2.0));

    // A push is enough for the next page, but the selection stays.
    hand.press(key::L);
    hand.press(key::L);
    hand.rest(30);
    assert_eq!((hand.selected(), hand.page()), (4, 0.0));
    hand.swipe((200, 80), 140, 10, true);
    hand.rest(40);
    assert_eq!((hand.selected(), hand.page()), (4, 1.0));
    // A tap finds what is there now, also on the part of the next page.
    hand.tap(20, 40, 3);
    assert_eq!(hand.selected(), 15);
    hand.tap(240, 40, 3);
    hand.rest(30);
    assert_eq!((hand.selected(), hand.page()), (30, 2.0));
}

#[test]
fn the_marks_of_the_pages_are_buttons() {
    let card = card(40);
    let desk = card.desk();
    let mut hand = Hand::new(&desk);
    for page in [2, 0, 1] {
        hand.tap(mark(3, page) + 2, MARKS_TOP + 2, 3);
        hand.rest(30);
        assert_eq!((hand.selected(), hand.page()), (page * 15, page as f32));
    }
    // Beside them there is nothing.
    hand.tap(40, MARKS_TOP + 2, 3);
    assert_eq!(hand.selected(), 15);
}

#[test]
fn deleting_the_last_game_of_a_page_shows_the_one_before() {
    let card = card(31);
    let desk = card.desk();
    let mut hand = Hand::new(&desk);
    hand.press(key::R);
    hand.press(key::R);
    hand.rest(30);
    assert_eq!((hand.selected(), hand.page()), (30, 2.0));
    hand.press(key::SELECT);
    hand.hold(key::X, 100);
    hand.rest(40);
    assert_eq!((hand.selected(), hand.page()), (29, 1.0));
}

#[test]
fn tools_do_the_same_as_the_buttons() {
    let card = card(5);
    let desk = card.desk();
    let mut hand = Hand::new(&desk);
    hand.use_tool(Tool::Sort);
    assert_eq!(hand.app.config.sort, SortMode::Recent);
    hand.use_tool(Tool::Tweaks);
    assert!(matches!(hand.app.view, View::Tweaks(..)));
    // They are gone, so this is a row of the list.
    assert!(hand.app.tools().is_empty());
    hand.press(key::B);
    hand.use_tool(Tool::Slots);
    assert!(matches!(hand.app.view, View::Slots(_)));
    hand.press(key::B);
    hand.use_tool(Tool::Settings);
    assert!(matches!(hand.app.view, View::Settings(_)));
    hand.press(key::B);
    hand.use_tool(Tool::Delete);
    assert!(matches!(hand.app.asking, Some(Ask::Delete(0))));
    hand.press(key::B);
    hand.use_tool(Tool::Cheats);
    assert!(hand.app.message.take().is_some(), "there is no database");
    hand.use_tool(Tool::Sync);
    assert!(hand.app.message.take().is_some(), "there is no server");

    let ds = hand.titles();
    hand.use_tool(Tool::Games(Console::Gba));
    assert_eq!(hand.app.console, Some(Console::Gba));
    assert_eq!(card.config().console, Console::Gba);
    assert_eq!(hand.titles().len(), 4);
    // For the GBA there are no cheats and nothing to set.
    let there: Vec<_> = hand.app.tools().iter().map(|(tool, _)| *tool).collect();
    assert!(!there.contains(&Tool::Cheats) && !there.contains(&Tool::Tweaks));
    hand.press(key::B);
    assert!(matches!(hand.app.view, View::Games) && hand.app.message.is_none());
    hand.use_tool(Tool::Games(Console::Ds));
    assert_eq!(hand.titles(), ds);
}

#[test]
fn a_tool_says_what_it_does_before_doing_it() {
    let card = card(5);
    let desk = card.desk();
    let mut hand = Hand::new(&desk);
    hand.rest(30);
    let before = desk.state().screens[1].clone();
    let (_, x) = hand.app.tools()[2];
    hand.touch(x + 10, 10);
    assert_eq!(hand.app.tool_held(), Some(Tool::Sort));
    assert_ne!(desk.state().screens[1], before);
    assert_eq!(hand.app.config.sort, SortMode::Title);
}

#[test]
fn the_directions_reach_the_tools() {
    let card = card(20);
    let desk = card.desk();
    let mut hand = Hand::new(&desk);
    // Not from the second row.
    hand.press(key::DOWN);
    hand.press(key::UP);
    assert_eq!((hand.selected(), hand.app.tool), (0, None));
    // The one above, whatever it is.
    hand.press(key::UP);
    assert_eq!(hand.app.tool, Some(Tool::Games(Console::Ds)));
    assert_eq!(hand.labels(), ["Use", "Back"]);
    hand.press(key::RIGHT);
    assert_eq!(hand.app.tool, Some(Tool::Games(Console::Gba)));
    hand.press(key::LEFT);
    hand.press(key::LEFT);
    hand.press(key::UP);
    assert_eq!(hand.app.tool, Some(Tool::Games(Console::Ds)));
    // Down is back, and so is B.
    hand.press(key::DOWN);
    assert_eq!((hand.selected(), hand.app.tool), (0, None));
    assert_eq!(hand.labels(), ["Play", "Quit"]);
    hand.press(key::UP);
    hand.press(key::B);
    assert!(hand.app.tool.is_none() && matches!(hand.app.view, View::Games));

    // All of them, one after the other, and then each does what it says.
    hand.press(key::UP);
    let mut seen = Vec::new();
    for _ in 0..9 {
        seen.extend(hand.app.tool);
        hand.press(key::RIGHT);
    }
    let there: Vec<_> = hand.app.tools().iter().map(|(tool, _)| *tool).collect();
    assert_eq!(seen, there);
    hand.press(key::A);
    assert!(matches!(hand.app.view, View::Settings(_)));
    // The ring is where it was.
    hand.press(key::B);
    assert_eq!(hand.app.tool, Some(Tool::Settings));
    for _ in 0..6 {
        hand.press(key::LEFT);
    }
    hand.press(key::A);
    assert_eq!(hand.app.config.sort, SortMode::Recent);
    assert_eq!(hand.app.tool, Some(Tool::Sort));
    // With another library, on the games again.
    hand.press(key::LEFT);
    hand.press(key::A);
    assert_eq!(hand.titles().len(), 4);
    assert!(hand.app.tool.is_none());
}

#[test]
fn a_page_or_a_game_takes_the_ring_back() {
    let card = card(20);
    let desk = card.desk();
    let mut hand = Hand::new(&desk);
    hand.press(key::UP);
    hand.press(key::R);
    assert_eq!((hand.selected(), hand.app.tool), (15, None));
    hand.press(key::UP);
    assert!(hand.app.tool.is_some());
    hand.rest(60);
    let grid: &Grid = hand.app.games_grid();
    let (x, y) = grid.position(16, hand.app.games.scroll);
    hand.tap(x as i32 + 20, y as i32 + 20, 3);
    assert_eq!((hand.selected(), hand.app.tool), (16, None));
}

#[test]
fn without_games_only_some_tools_work() {
    let card = card(0);
    fs::remove_file(gba_file(card.root(), 0)).unwrap();
    let desk = card.desk();
    let mut hand = Hand::new(&desk);
    for tool in [
        Tool::Sort,
        Tool::Sync,
        Tool::Slots,
        Tool::Cheats,
        Tool::Tweaks,
        Tool::Delete,
    ] {
        hand.app.message = None;
        hand.use_tool(tool);
        assert!(matches!(hand.app.view, View::Games));
        assert!(hand.app.message.is_none(), "{tool:?}");
    }
    assert_eq!(hand.app.config.sort, SortMode::Title);
    // The directions only stop at those.
    hand.press(key::UP);
    assert_eq!(hand.app.tool, Some(Tool::Games(Console::Gba)));
    hand.press(key::RIGHT);
    assert_eq!(hand.app.tool, Some(Tool::Settings));
    hand.press(key::LEFT);
    hand.press(key::A);
    assert_eq!(hand.titles().len(), 3);
}

#[test]
fn tools_can_be_touched() {
    let card = card(3);
    let desk = card.desk();
    let hand = Hand::new(&desk);
    let mut end = 0;
    for (tool, x) in hand.app.tools() {
        assert!(x >= end, "{tool:?} is over another");
        end = x + 25;
        for (x, y) in [(x, 2), (x + 20, 21)] {
            assert_eq!(hand.app.tool_at(x, y), Some(tool));
        }
    }
    assert!(end <= 256);
    // The first row of games is not theirs.
    assert_eq!(hand.app.tool_at(20, 25), None);
}
