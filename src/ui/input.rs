//! Turns buttons and stylus into actions.

use crate::grid::Direction;
use crate::system::{Input, key};

/// What the user did since the last frame.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Action {
    Go(Direction),
    Confirm,
    Back,
    X,
    Y,
    Select,
    Quit,
    /// The stylus touched and left the same place.
    Tap(i32, i32),
    /// The stylus moved by this much, down or to the right.
    Drag(i32),
    /// The stylus left the screen while moving this fast, in pixels per frame.
    Fling(f32),
}

const BUTTONS: [(u32, Action); 6] = [
    (key::START, Action::Quit),
    (key::A, Action::Confirm),
    (key::B, Action::Back),
    (key::X, Action::X),
    (key::SELECT, Action::Select),
    (key::Y, Action::Y),
];
const DIRECTIONS: [(u32, Direction); 6] = [
    (key::UP, Direction::Up),
    (key::DOWN, Direction::Down),
    (key::LEFT, Direction::Left),
    (key::RIGHT, Direction::Right),
    (key::R, Direction::PageDown),
    (key::L, Direction::PageUp),
];

#[derive(Default)]
pub struct Gestures {
    /// Frames since a direction was pressed.
    held: u32,
    keys: u32,
    stylus: Option<Stylus>,
    /// Until it leaves the screen.
    is_ignored: bool,
    /// Dragging goes to the sides, rather than up and down.
    pub is_sideways: bool,
}

struct Stylus {
    start: (i32, i32),
    last: (i32, i32),
    speed: f32,
    is_dragging: bool,
}

impl Gestures {
    pub fn read(&mut self, input: &Input) -> Option<Action> {
        self.keys = input.held;
        if let Some(action) = self.touch(input.stylus) {
            return Some(action);
        }
        let pressed = |(key, _): &&(u32, Action)| input.pressed & key != 0;
        if let Some((_, action)) = BUTTONS.iter().find(pressed) {
            return Some(*action);
        }
        let direction = |keys: u32| {
            let found = DIRECTIONS.iter().find(|(key, _)| keys & key != 0);
            found.map(|(_, direction)| *direction)
        };
        direction(input.pressed)
            .inspect(|_| self.held = 0)
            .or_else(|| self.repeat(direction(input.held)))
            .map(Action::Go)
    }

    pub fn holds(&self, key: u32) -> bool {
        self.keys & key != 0
    }

    /// Where the stylus has been resting since it touched the screen.
    pub fn stylus_held(&self) -> Option<(i32, i32)> {
        let stylus = self.stylus.as_ref().filter(|s| !s.is_dragging)?;
        Some(stylus.start)
    }

    /// Ignores the stylus until it touches the screen again.
    pub fn forget_stylus(&mut self) {
        self.is_ignored |= self.stylus.take().is_some();
    }

    /// The same, even if it has not been noticed yet.
    pub fn ignore_stylus(&mut self) {
        self.stylus = None;
        self.is_ignored = true;
    }

    /// Repeats a direction while it is held.
    fn repeat(&mut self, held: Option<Direction>) -> Option<Direction> {
        const DELAY: u32 = 18;
        const INTERVAL: u32 = 5;
        let direction = held?;
        self.held += 1;
        (self.held >= DELAY && self.held.is_multiple_of(INTERVAL)).then_some(direction)
    }

    fn touch(&mut self, now: Option<(i32, i32)>) -> Option<Action> {
        /// Less than this is a shaky hand.
        const SLACK: i32 = 7;
        self.is_ignored &= now.is_some();
        if self.is_ignored {
            return None;
        }
        let Some(now) = now else {
            let stylus = self.stylus.take()?;
            return Some(if stylus.is_dragging {
                Action::Fling(stylus.speed)
            } else {
                Action::Tap(stylus.start.0, stylus.start.1)
            });
        };
        let along = |(x, y): (i32, i32)| if self.is_sideways { x } else { y };
        let Some(stylus) = &mut self.stylus else {
            self.stylus = Some(Stylus {
                start: now,
                last: now,
                speed: 0.0,
                is_dragging: false,
            });
            return None;
        };
        if !stylus.is_dragging {
            if (along(now) - along(stylus.start)).abs() < SLACK {
                return None;
            }
            stylus.is_dragging = true;
        }
        let moved = along(now) - along(stylus.last);
        stylus.last = now;
        stylus.speed = stylus.speed * 0.6 + moved as f32 * 0.4;
        Some(Action::Drag(moved))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn keys(held: u32, pressed: u32) -> Input {
        Input {
            held,
            pressed,
            ..Input::default()
        }
    }

    fn touch(x: i32, y: i32) -> Input {
        Input {
            stylus: Some((x, y)),
            ..Input::default()
        }
    }

    #[test]
    fn buttons_are_read_once() {
        let mut gestures = Gestures::default();
        let mut read = |held, pressed| gestures.read(&keys(held, pressed));
        let go = |to| Some(Action::Go(to));
        assert_eq!(read(key::UP, key::UP), go(Direction::Up));
        assert_eq!(read(key::R, key::R), go(Direction::PageDown));
        assert_eq!(read(key::L, key::L), go(Direction::PageUp));
        assert_eq!(read(key::A, key::A), Some(Action::Confirm));
        assert_eq!(read(key::A, 0), None);
    }

    #[test]
    fn directions_repeat_while_held() {
        let mut gestures = Gestures::default();
        gestures.read(&keys(key::DOWN, key::DOWN));
        let mut count = |frames| {
            let read = (0..frames).filter_map(|_| gestures.read(&keys(key::DOWN, 0)));
            read.count()
        };
        assert_eq!(count(17), 0);
        assert_eq!(count(20), 4);
    }

    #[test]
    fn the_stylus_taps_or_drags() {
        let mut gestures = Gestures::default();
        let mut read = |input| gestures.read(&input);
        let away = Input::default();
        assert_eq!(read(touch(20, 30)), None);
        assert_eq!(read(touch(22, 34)), None);
        assert_eq!(read(away), Some(Action::Tap(20, 30)));
        assert_eq!(read(away), None);
        assert_eq!(read(touch(20, 30)), None);
        assert_eq!(read(touch(20, 20)), Some(Action::Drag(-10)));
        assert_eq!(read(touch(20, 15)), Some(Action::Drag(-5)));
        // Coming back does not make it a tap.
        assert_eq!(read(touch(20, 30)), Some(Action::Drag(15)));
        assert!(matches!(read(away), Some(Action::Fling(speed)) if speed > 0.0));
    }

    #[test]
    fn dragging_may_go_to_the_sides() {
        let mut gestures = Gestures {
            is_sideways: true,
            ..Gestures::default()
        };
        let mut read = |input| gestures.read(&input);
        read(touch(20, 30));
        assert_eq!(read(touch(20, 60)), None);
        assert_eq!(read(touch(5, 60)), Some(Action::Drag(-15)));
    }

    #[test]
    fn a_forgotten_stylus_has_to_be_lifted() {
        let mut gestures = Gestures::default();
        gestures.read(&touch(20, 30));
        assert_eq!(gestures.stylus_held(), Some((20, 30)));
        gestures.forget_stylus();
        assert_eq!(gestures.read(&touch(20, 60)), None);
        assert_eq!(gestures.read(&Input::default()), None);
        gestures.read(&touch(5, 5));
        assert_eq!(gestures.stylus_held(), Some((5, 5)));
    }
}
