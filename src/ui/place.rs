//! A position in a grid, and how it moves.

use crate::grid::Grid;

/// How many frames the ring takes to reach another cell.
const RING_FRAMES: u32 = 6;

#[derive(Default)]
pub struct Place {
    pub selected: usize,
    pub scroll: f32,
    /// Where the scroll is going, unless the stylus is in charge.
    target: f32,
    speed: f32,
    /// Position of the ring, relative to the content. `None` puts it straight on the
    /// selection.
    pub ring: Option<(f32, f32)>,
    /// How many frames it is still moving for.
    moving: u32,
}

impl Place {
    pub fn select(&mut self, grid: &Grid, index: usize) {
        self.selected = index;
        self.speed = 0.0;
        self.target = grid.reveal(index, self.target);
        self.moving = RING_FRAMES;
    }

    /// Goes at once where it was going.
    pub fn settle(&mut self) {
        self.scroll = self.target;
        self.ring = None;
    }

    pub fn drag(&mut self, grid: &Grid, len: usize, by: f32) {
        self.scroll = (self.scroll - by).clamp(0.0, grid.max_scroll(len));
        self.target = self.scroll;
        self.speed = 0.0;
    }

    /// The stylus has left while moving this fast.
    pub fn fling(&mut self, grid: &Grid, len: usize, speed: f32) {
        match grid.stop(len, self.scroll, speed) {
            Some(stop) => self.target = stop,
            None => self.speed = speed,
        }
    }

    /// There are only so many cells now.
    pub fn limit(&mut self, grid: &Grid, len: usize) {
        self.target = self.target.min(grid.max_scroll(len));
    }

    pub fn animate(&mut self, grid: &Grid, len: usize) {
        if self.speed.abs() > 0.3 {
            let speed = self.speed;
            self.drag(grid, len, speed);
            self.speed = speed * 0.94;
        } else {
            self.speed = 0.0;
            self.scroll = approach(self.scroll, self.target, 0.36);
        }
        let to = grid.position(self.selected, 0.0);
        self.moving = self.moving.saturating_sub(1);
        self.ring = Some(match self.ring {
            Some(at) if self.moving > 0 => (approach(at.0, to.0, 0.5), approach(at.1, to.1, 0.5)),
            _ => to,
        });
    }
}

fn approach(from: f32, to: f32, by: f32) -> f32 {
    if (to - from).abs() < 0.8 {
        to
    } else {
        from + (to - from) * by
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ui::GAMES;

    #[test]
    fn the_ring_arrives_in_time() {
        let mut place = Place::default();
        place.animate(&GAMES, 60);
        assert_eq!(place.ring, Some(GAMES.position(0, 0.0)));
        place.select(&GAMES, 58);
        let mut frames = 0;
        while place.ring != Some(GAMES.position(58, 0.0)) {
            place.animate(&GAMES, 60);
            frames += 1;
        }
        assert_eq!(frames, RING_FRAMES);
    }

    #[test]
    fn scrolls_with_inertia_and_stops_at_the_end() {
        let mut place = Place::default();
        place.drag(&GAMES, 60, 30.0);
        assert_eq!(place.scroll, 0.0);
        place.drag(&GAMES, 60, -30.0);
        assert_eq!(place.scroll, 30.0);
        place.fling(&GAMES, 60, -8.0);
        for _ in 0..400 {
            let before = place.scroll;
            place.animate(&GAMES, 60);
            assert!(place.scroll >= before);
        }
        assert!(place.scroll > 100.0 && place.scroll <= GAMES.max_scroll(60));
        let rest = place.scroll;
        place.animate(&GAMES, 60);
        assert_eq!(place.scroll, rest);
        // Selecting brings what is selected into view.
        place.select(&GAMES, 0);
        (0..100).for_each(|_| place.animate(&GAMES, 60));
        assert_eq!(place.scroll, 0.0);
    }
}
