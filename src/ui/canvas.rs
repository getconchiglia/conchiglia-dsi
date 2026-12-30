//! Drawing on one screen, without a graphics processor.
//!
//! The console takes longer than a frame to draw a whole screen. So what is drawn is only
//! noted down: at the end it is compared with what is already on the screen, and only the
//! places where something differs are drawn again. The interface can describe everything for
//! every frame, and never has to say what has changed.

use std::sync::Arc;

use super::font::Font;

pub const WIDTH: i32 = 256;
pub const HEIGHT: i32 = 192;
/// The whole screen.
pub const SCREEN: Rect = Rect::new(0, 0, WIDTH, HEIGHT);
/// Covers everything below.
pub const OPAQUE: u8 = 32;
const PIXELS: usize = (WIDTH * HEIGHT) as usize;

/// Five bits for each component, as the console wants them.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Color(u16);

impl Color {
    pub const fn rgb(red: u8, green: u8, blue: u8) -> Self {
        const fn part(value: u8) -> u16 {
            (value as u16 * 31 + 127) / 255
        }
        Self(0x8000 | part(blue) << 10 | part(green) << 5 | part(red))
    }

    /// The color at `at` of `len` steps from this one to another.
    pub fn toward(self, to: Self, at: usize, len: usize) -> Self {
        Self(blend(self.0, to.0, (at * 32 / len.max(1)) as u32))
    }
}

/// The color at `at` of `len` steps from one to another, for the even and for the odd pixels of
/// a row. They differ a little where 32 levels are too few, or there would be bands.
fn dithered([from, to]: [Color; 2], at: i32, len: i32, is_odd: bool) -> [u16; 2] {
    if from == to {
        return [from.0; 2];
    }
    // In quarters of a level.
    let exact = [0, 5, 10].map(|shift| {
        let [from, to] = [from.0, to.0].map(|c| i32::from(c >> shift & 31) * 4);
        (from + (to - from) * at / len.max(1), shift)
    });
    let thresholds = if is_odd { [3, 1] } else { [0, 2] };
    thresholds.map(|threshold| {
        let parts = exact.map(|(value, shift)| (((value + threshold) / 4) as u16) << shift);
        parts.into_iter().fold(0x8000, |color, part| color | part)
    })
}

/// Mixes two colors. `alpha` goes from 0 to 32, when only `over` is left.
fn blend(under: u16, over: u16, alpha: u32) -> u16 {
    // The three components at once, with room for the products between them.
    let spread = |c: u16| (u32::from(c) | u32::from(c) << 16) & 0x03E0_7C1F;
    let (under, over) = (spread(under), spread(over));
    let mixed = under.wrapping_add(over.wrapping_sub(under).wrapping_mul(alpha) >> 5) & 0x03E0_7C1F;
    0x8000 | (mixed | mixed >> 16) as u16
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Rect {
    pub x: i32,
    pub y: i32,
    pub width: i32,
    pub height: i32,
}

impl Rect {
    pub const fn new(x: i32, y: i32, width: i32, height: i32) -> Self {
        Self {
            x,
            y,
            width,
            height,
        }
    }

    pub fn contains(self, x: i32, y: i32) -> bool {
        (self.x..self.x + self.width).contains(&x) && (self.y..self.y + self.height).contains(&y)
    }

    pub fn is_empty(self) -> bool {
        self.width <= 0 || self.height <= 0
    }

    /// What is in both.
    pub fn and(self, other: Self) -> Self {
        let (x, y) = (self.x.max(other.x), self.y.max(other.y));
        let right = (self.x + self.width).min(other.x + other.width);
        let bottom = (self.y + self.height).min(other.y + other.height);
        Self::new(x, y, (right - x).max(0), (bottom - y).max(0))
    }

    /// The smallest one with both inside.
    fn around(self, other: Self) -> Self {
        let (x, y) = (self.x.min(other.x), self.y.min(other.y));
        let right = (self.x + self.width).max(other.x + other.width);
        let bottom = (self.y + self.height).max(other.y + other.height);
        Self::new(x, y, right - x, bottom - y)
    }

    fn area(self) -> i32 {
        self.width * self.height
    }
}

/// A picture in the format of the console.
#[derive(Debug, Default)]
pub struct Image {
    pub width: i32,
    pub height: i32,
    /// By rows from the top.
    pub pixels: Pixels,
    /// How much each pixel covers what is below, up to 32. Empty if all of them do fully.
    pub levels: Levels,
}

pub type Pixels = std::borrow::Cow<'static, [u16]>;
pub type Levels = std::borrow::Cow<'static, [u8]>;

/// Only the levels of a picture, to be drawn with any color.
#[derive(Debug)]
pub struct Mask {
    pub width: i32,
    pub height: i32,
    pub levels: &'static [u8],
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Align {
    Left,
    Center,
    Right,
}

#[derive(Clone, Debug)]
enum Shape {
    Fill(Color, u8),
    /// The number is how many pixels of the screen each one of the picture takes, in both
    /// directions.
    Image(Arc<Image>, i32, u8),
    /// From the left to the right.
    Stencil(&'static Mask, [Color; 2], u8),
    /// From the top to the bottom.
    Patch(&'static Mask, [Color; 2], u8),
    Text(Font, Color, String),
}

impl PartialEq for Shape {
    fn eq(&self, other: &Self) -> bool {
        match (self, other) {
            (Self::Fill(a, b), Self::Fill(c, d)) => (a, b) == (c, d),
            (Self::Image(a, b, c), Self::Image(d, e, f)) => Arc::ptr_eq(a, d) && (b, c) == (e, f),
            (Self::Stencil(a, b, c), Self::Stencil(d, e, f)) => {
                std::ptr::eq(*a, *d) && (b, c) == (e, f)
            }
            (Self::Patch(a, b, c), Self::Patch(d, e, f)) => {
                std::ptr::eq(*a, *d) && (b, c) == (e, f)
            }
            (Self::Text(a, b, c), Self::Text(d, e, f)) => (a, b, c) == (d, e, f),
            _ => false,
        }
    }
}

/// Something to draw.
#[derive(Clone, Debug, PartialEq)]
struct Item {
    shape: Shape,
    /// The place it takes, even where it cannot be seen.
    place: Rect,
    /// The part of it that can.
    seen: Rect,
}

#[repr(C, align(32))]
struct Buffer([u16; PIXELS]);

pub struct Canvas {
    /// What is behind everything. It never moves.
    backdrop: Arc<Image>,
    buffer: Box<Buffer>,
    /// What the buffer shows. `None` before the first time.
    shown: Option<Vec<Item>>,
    /// What it will.
    next: Vec<Item>,
    /// Nothing is seen outside.
    limits: Rect,
    /// The places that the last [`Self::finish`] has drawn.
    drawn: Vec<Rect>,
}

impl Canvas {
    /// The backdrop has to be as large as the screen.
    pub fn new(backdrop: Arc<Image>) -> Self {
        assert_eq!(backdrop.pixels.len(), PIXELS);
        // SAFETY: zeros are valid pixels.
        let buffer = unsafe { Box::<Buffer>::new_zeroed().assume_init() };
        Self {
            backdrop,
            buffer,
            shown: None,
            next: Vec::new(),
            limits: SCREEN,
            drawn: Vec::new(),
        }
    }

    /// Lets go of the backdrop, so that there is room for the next one. Nothing can be drawn
    /// until [`Self::put_backdrop`].
    pub fn drop_backdrop(&mut self) {
        self.backdrop = Arc::default();
    }

    /// Puts another one behind everything.
    pub fn put_backdrop(&mut self, backdrop: Arc<Image>) {
        assert_eq!(backdrop.pixels.len(), PIXELS);
        self.backdrop = backdrop;
        self.shown = None;
    }

    /// Limits what follows to a rectangle.
    pub fn clip(&mut self, area: Rect, draw: impl FnOnce(&mut Self)) {
        let before = self.limit(area);
        draw(self);
        self.unlimit(before);
    }

    /// The same until [`Self::unlimit`], which wants what this returns.
    pub fn limit(&mut self, area: Rect) -> Rect {
        let before = self.limits;
        self.limits = before.and(area);
        before
    }

    pub fn unlimit(&mut self, before: Rect) {
        self.limits = before;
    }

    fn add(&mut self, shape: Shape, place: Rect) {
        let seen = place.and(self.limits);
        if !seen.is_empty() {
            self.next.push(Item { shape, place, seen });
        }
    }

    pub fn fill(&mut self, area: Rect, color: Color, alpha: u8) {
        self.add(Shape::Fill(color, alpha), area);
    }

    pub fn image(&mut self, image: &Arc<Image>, x: i32, y: i32, alpha: u8) {
        self.enlarged(image, x, y, 1, alpha);
    }

    /// Each pixel becomes a square of this side.
    pub fn enlarged(&mut self, image: &Arc<Image>, x: i32, y: i32, times: i32, alpha: u8) {
        let place = Rect::new(x, y, image.width * times, image.height * times);
        self.add(Shape::Image(image.clone(), times, alpha), place);
    }

    pub fn stencil(&mut self, mask: &'static Mask, x: i32, y: i32, color: Color) {
        self.stretched(mask, x, y, mask.width, [color; 2], OPAQUE);
    }

    /// Repeats the middle of the mask to make it as wide as this, or leaves it out. The colors
    /// go from the left to the right.
    pub fn stretched(
        &mut self,
        mask: &'static Mask,
        x: i32,
        y: i32,
        width: i32,
        colors: [Color; 2],
        alpha: u8,
    ) {
        let place = Rect::new(x, y, width, mask.height);
        self.add(Shape::Stencil(mask, colors, alpha), place);
    }

    /// Something with rounded corners. The mask has them around its middle, which is repeated in
    /// both directions to fill the area. The colors go from the top to the bottom.
    pub fn patch(&mut self, mask: &'static Mask, area: Rect, colors: [Color; 2], alpha: u8) {
        self.add(Shape::Patch(mask, colors, alpha), area);
    }

    /// `y` is the top of the line.
    pub fn text(&mut self, font: Font, x: i32, y: i32, color: Color, align: Align, text: &str) {
        let width = font.width(text);
        let x = match align {
            Align::Left => x,
            Align::Center => x - width / 2,
            Align::Right => x - width,
        };
        // Some letters go a little beyond their own place.
        let place = Rect::new(x - 1, y, width + 2, font.line());
        self.add(Shape::Text(font, color, text.to_owned()), place);
    }

    /// The same, but `middle` is that of the capital letters.
    pub fn label(
        &mut self,
        font: Font,
        x: i32,
        middle: i32,
        color: Color,
        align: Align,
        text: &str,
    ) {
        self.text(font, x, middle - font.middle(), color, align, text);
    }

    /// Draws what has changed since the last time. `None` if nothing has.
    pub fn finish(&mut self) -> Option<&[u16]> {
        self.drawn = match &self.shown {
            Some(shown) => damage(shown, &self.next),
            None => vec![SCREEN],
        };
        for area in &self.drawn {
            restore(&mut self.buffer.0, &self.backdrop, *area);
            for item in &self.next {
                let area = item.seen.and(*area);
                if !area.is_empty() {
                    item.draw(&mut self.buffer.0, area);
                }
            }
        }
        // The old list is kept for its room.
        let old = std::mem::take(&mut self.next);
        self.next = self.shown.replace(old).unwrap_or_default();
        self.next.clear();
        (!self.drawn.is_empty()).then_some(&self.buffer.0[..])
    }

    /// What is on the screen.
    pub fn pixels(&self) -> &[u16] {
        &self.buffer.0
    }

    /// What the last [`Self::finish`] has drawn.
    pub fn drawn(&self) -> &[Rect] {
        &self.drawn
    }
}

/// Where two pictures made of these may differ.
fn damage(old: &[Item], new: &[Item]) -> Vec<Rect> {
    let same = |(a, b): &(&Item, &Item)| a == b;
    let first = old.iter().zip(new).take_while(same).count();
    let (old, new) = (&old[first..], &new[first..]);
    let last = old.iter().rev().zip(new.iter().rev());
    let last = last.take_while(same).count();
    let (old, new) = (&old[..old.len() - last], &new[..new.len() - last]);

    let mut damaged = Damage::default();
    // What is in both, in the same order, makes no difference.
    let mut from = 0;
    for item in new {
        match old[from..].iter().position(|before| before == item) {
            Some(skipped) => {
                let gone = &old[from..from + skipped];
                gone.iter().for_each(|item| damaged.add(item.seen));
                from += skipped + 1;
            }
            None => damaged.add(item.seen),
        }
    }
    old[from..].iter().for_each(|item| damaged.add(item.seen));
    damaged.0
}

/// Rectangles to draw again.
#[derive(Default)]
struct Damage(Vec<Rect>);

impl Damage {
    fn add(&mut self, mut area: Rect) {
        // Those that together would not take much more are drawn as one.
        while let Some(at) = self.0.iter().position(|other| {
            let together = area.around(*other).area();
            together <= (area.area() + other.area()) * 9 / 8
        }) {
            area = area.around(self.0.swap_remove(at));
        }
        self.0.push(area);
    }
}

fn row(area: Rect, y: i32) -> std::ops::Range<usize> {
    let from = (y * WIDTH + area.x) as usize;
    from..from + area.width as usize
}

fn restore(buffer: &mut [u16; PIXELS], backdrop: &Image, area: Rect) {
    for y in area.y..area.y + area.height {
        buffer[row(area, y)].copy_from_slice(&backdrop.pixels[row(area, y)]);
    }
}

impl Item {
    /// Draws the part of it in `area`, which is inside [`Self::seen`].
    fn draw(&self, buffer: &mut [u16; PIXELS], area: Rect) {
        // From the corner of the whole.
        let (left, top) = (area.x - self.place.x, area.y - self.place.y);
        let rows = (0..area.height).map(|y| (row(area, area.y + y), top + y));
        match &self.shape {
            Shape::Fill(color, alpha) => {
                for (row, _) in rows {
                    let under = &mut buffer[row];
                    if *alpha >= OPAQUE {
                        under.fill(color.0);
                    } else {
                        for pixel in under {
                            *pixel = blend(*pixel, color.0, u32::from(*alpha));
                        }
                    }
                }
            }
            Shape::Image(image, 1, alpha) => {
                for (row, y) in rows {
                    let from = (y * image.width + left) as usize;
                    let part = from..from + area.width as usize;
                    let (under, over) = (&mut buffer[row], &image.pixels[part.clone()]);
                    match image.levels.get(part) {
                        Some(levels) => mix(under, over, levels, *alpha),
                        None if *alpha >= OPAQUE => under.copy_from_slice(over),
                        None => {
                            for (under, over) in under.iter_mut().zip(over) {
                                *under = blend(*under, *over, u32::from(*alpha));
                            }
                        }
                    }
                }
            }
            Shape::Image(image, times, alpha) => {
                // The processor cannot divide, so only once for each row.
                let (first, inside) = (left / times, left % times);
                for (row, y) in rows {
                    let mut at = (y / times * image.width + first) as usize;
                    let mut again = times - inside;
                    for under in &mut buffer[row] {
                        let level = image.levels.get(at).copied().unwrap_or(OPAQUE);
                        match u32::from(level) * u32::from(*alpha) / 32 {
                            0 => {}
                            32 => *under = image.pixels[at],
                            level => *under = blend(*under, image.pixels[at], level),
                        }
                        again -= 1;
                        if again == 0 {
                            (at, again) = (at + 1, *times);
                        }
                    }
                }
            }
            Shape::Stencil(mask, colors, alpha) => {
                let (width, plain) = (self.place.width, &colors[0]);
                // The same for every row. The processor cannot divide.
                let colors: Vec<Color> = if colors[0] == colors[1] {
                    Vec::new()
                } else {
                    let color = |x| colors[0].toward(colors[1], x as usize, width as usize);
                    (left..left + area.width).map(color).collect()
                };
                for (row, y) in rows {
                    let levels = &mask.levels[(y * mask.width) as usize..][..mask.width as usize];
                    for (x, under) in (left..).zip(&mut buffer[row]) {
                        // Both ends stay as they are.
                        let from_right = width - 1 - x;
                        let at = if x < from_right {
                            x.min(mask.width / 2)
                        } else {
                            mask.width - 1 - from_right.min((mask.width - 1) / 2)
                        };
                        let level = u32::from(levels[at as usize]) * u32::from(*alpha) / 32;
                        if level > 0 {
                            let color = colors.get((x - left) as usize).unwrap_or(plain);
                            *under = blend(*under, color.0, level);
                        }
                    }
                }
            }
            Shape::Patch(mask, colors, alpha) => {
                let (width, height) = (self.place.width, self.place.height);
                // The part of the mask at one of the ends, and what is between them.
                let (end, right) = (mask.width / 2, left + area.width);
                let middle = end.clamp(left, right)..(width - end).clamp(left, right);
                for (row, y) in rows {
                    let from_bottom = height - 1 - y;
                    let line = if y < from_bottom {
                        y.min(mask.height / 2)
                    } else {
                        mask.height - 1 - from_bottom.min(mask.height / 2)
                    };
                    let levels =
                        &mask.levels[(line * mask.width) as usize..][..mask.width as usize];
                    let is_odd = (area.y + y - top) % 2 != 0;
                    let shades = dithered(*colors, y, height, is_odd);
                    let shade = |x: i32| shades[(area.x + x - left) as usize % 2];
                    let level = |x: i32| u32::from(levels[x as usize]) * u32::from(*alpha) / 32;
                    let under = &mut buffer[row];
                    let mut mix = |x: i32, level: u32| {
                        let under = &mut under[(x - left) as usize];
                        match level {
                            0 => {}
                            32 => *under = shade(x),
                            _ => *under = blend(*under, shade(x), level),
                        }
                    };
                    (left..middle.start).for_each(|x| mix(x, level(x)));
                    (middle.end..right).for_each(|x| mix(x, level(x - width + mask.width)));
                    // Most of it is the same.
                    let part = (middle.start - left) as usize..(middle.end - left) as usize;
                    let (under, level) = (&mut under[part], level(end));
                    match level {
                        0 => {}
                        32 if shades[0] == shades[1] => under.fill(shades[0]),
                        32 => {
                            let two = [shade(middle.start), shade(middle.start + 1)];
                            let (pairs, last) = under.as_chunks_mut::<2>();
                            pairs.fill(two);
                            last.fill(two[0]);
                        }
                        _ => {
                            for (x, under) in (middle.start..).zip(under) {
                                *under = blend(*under, shade(x), level);
                            }
                        }
                    }
                }
            }
            Shape::Text(font, color, text) => {
                let base = self.place.y + font.baseline();
                for (glyph, x) in font.glyphs(text) {
                    let x = self.place.x + 1 + x + i32::from(glyph.x);
                    let y = base + i32::from(glyph.y);
                    let (width, height) = (i32::from(glyph.width), i32::from(glyph.height));
                    let part = Rect::new(x, y, width, height).and(area);
                    if part.is_empty() {
                        continue;
                    }
                    for line in part.y..part.y + part.height {
                        let from = ((line - y) * width + part.x - x) as usize;
                        let levels = &glyph.levels[from..from + part.width as usize];
                        for (under, level) in buffer[row(part, line)].iter_mut().zip(levels) {
                            if *level > 0 {
                                *under = blend(*under, color.0, u32::from(*level));
                            }
                        }
                    }
                }
            }
        }
    }
}

/// One row of a picture over what is there.
fn mix(under: &mut [u16], over: &[u16], levels: &[u8], alpha: u8) {
    for ((under, over), level) in under.iter_mut().zip(over).zip(levels) {
        let level = if alpha >= OPAQUE {
            u32::from(*level)
        } else {
            u32::from(*level) * u32::from(alpha) / 32
        };
        match level {
            // Most of a ring.
            0 => {}
            32 => *under = *over,
            _ => *under = blend(*under, *over, level),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ui::look::TEXT;

    const RED: Color = Color::rgb(255, 0, 0);
    const BLACK: Color = Color(0x8000);

    fn canvas() -> Canvas {
        Canvas::new(Arc::new(Image {
            width: WIDTH,
            height: HEIGHT,
            pixels: vec![BLACK.0; PIXELS].into(),
            levels: Levels::default(),
        }))
    }

    fn at(canvas: &Canvas, x: i32, y: i32) -> u16 {
        canvas.pixels()[(y * WIDTH + x) as usize]
    }

    fn square(side: i32, color: Color, level: u8) -> Arc<Image> {
        let count = (side * side) as usize;
        Arc::new(Image {
            width: side,
            height: side,
            pixels: vec![color.0; count].into(),
            levels: vec![level; count].into(),
        })
    }

    #[test]
    fn blends_every_component() {
        let white = Color::rgb(255, 255, 255).0;
        assert_eq!(white, 0xFFFF);
        assert_eq!(blend(BLACK.0, white, 0), BLACK.0);
        assert_eq!(blend(BLACK.0, white, 32), white);
        assert_eq!(blend(white, BLACK.0, 32), BLACK.0);
        for (under, over) in [(0, 31), (31, 0), (9, 20), (20, 9)] {
            for alpha in 0..=32 {
                // Each by itself, as if the others were not there.
                let exact = (under * (32 - alpha) + over * alpha) as f32 / 32.0;
                for shift in [0, 5, 10] {
                    let others = 0x7FFF & !(31 << shift);
                    let mixed = blend(
                        (under << shift | others) as u16,
                        (over << shift | others) as u16,
                        alpha as u32,
                    );
                    let part = i32::from(mixed) >> shift & 31;
                    assert!((part as f32 - exact).abs() <= 1.0, "{under} {over} {alpha}");
                    assert_eq!(i32::from(mixed) & others, others);
                }
            }
        }
    }

    #[test]
    fn patches_keep_their_corners() {
        // One pixel is missing at each corner, and the edges are half there.
        static MASK: Mask = Mask {
            width: 3,
            height: 3,
            levels: &[0, 16, 0, 16, 32, 16, 0, 16, 0],
        };
        let white = Color::rgb(255, 255, 255);
        let half = blend(BLACK.0, white.0, 16);
        let area = Rect::new(20, 30, 40, 10);
        let mut whole = canvas();
        whole.patch(&MASK, area, [white; 2], OPAQUE);
        whole.finish();
        for (x, y, color) in [
            (20, 30, BLACK.0),
            (59, 39, BLACK.0),
            (21, 30, half),
            (58, 39, half),
            (20, 31, half),
            (59, 38, half),
            (21, 31, white.0),
            (58, 38, white.0),
            (60, 35, BLACK.0),
            (40, 40, BLACK.0),
        ] {
            assert_eq!(at(&whole, x, y), color, "{x} {y}");
        }
        // Whatever part of it is drawn.
        for limits in [
            (20, 30, 1, 9),
            (33, 30, 4, 4),
            (50, 35, 30, 30),
            (59, 30, 1, 10),
        ] {
            let (x, y, width, height) = limits;
            let limits = Rect::new(x, y, width, height);
            let mut part = canvas();
            part.clip(limits, |canvas| {
                canvas.patch(&MASK, area, [white; 2], OPAQUE)
            });
            part.finish();
            for (x, y) in (0..HEIGHT).flat_map(|y| (0..WIDTH).map(move |x| (x, y))) {
                let is_inside = !limits.and(Rect::new(x, y, 1, 1)).is_empty();
                let color = if is_inside { at(&whole, x, y) } else { BLACK.0 };
                assert_eq!(at(&part, x, y), color, "{x} {y}");
            }
        }
        // From one color to the other.
        let mut mixed = canvas();
        mixed.patch(&MASK, Rect::new(0, 0, 9, 64), [BLACK, white], OPAQUE);
        mixed.finish();
        let red = |x, y| i32::from(at(&mixed, x, y) & 31);
        assert!(red(4, 1) <= 1 && red(4, 62) >= 30);
        for y in 1..62 {
            let exact = y as f32 / 64.0 * 31.0;
            let around = [red(4, y), red(5, y), red(4, y + 1), red(5, y + 1)];
            assert!(around.iter().all(|red| (*red as f32 - exact).abs() < 1.5));
            assert_eq!(red(4, y), red(6, y));
        }
    }

    #[test]
    fn another_backdrop_shows_everywhere() {
        let mut canvas = canvas();
        canvas.fill(Rect::new(0, 0, 9, 9), RED, OPAQUE);
        canvas.finish();
        canvas.drop_backdrop();
        canvas.put_backdrop(Arc::new(Image {
            width: WIDTH,
            height: HEIGHT,
            pixels: vec![0xFFFF; PIXELS].into(),
            levels: Levels::default(),
        }));
        canvas.fill(Rect::new(0, 0, 9, 9), RED, OPAQUE);
        assert!(canvas.finish().is_some());
        assert_eq!((at(&canvas, 0, 0), at(&canvas, 9, 9)), (RED.0, 0xFFFF));
    }

    #[test]
    fn draws_only_inside_the_limits() {
        let mut canvas = canvas();
        canvas.clip(Rect::new(10, 10, 20, 20), |canvas| {
            canvas.fill(Rect::new(0, 0, 100, 15), RED, OPAQUE);
            canvas.clip(Rect::new(0, 0, 12, 100), |canvas| {
                canvas.image(&square(40, RED, 32), 5, 12, OPAQUE);
            });
            canvas.text(Font::Title, 0, 0, RED, Align::Left, "outside");
        });
        // Also beyond the screen.
        canvas.image(&square(8, RED, 32), -4, -4, OPAQUE);
        canvas.enlarged(&square(8, RED, 32), WIDTH - 8, HEIGHT - 8, 2, OPAQUE);
        canvas.finish();
        for (x, y, is_red) in [
            (9, 12, false),
            (10, 9, false),
            (10, 10, true),
            (29, 14, true),
            (30, 14, false),
            (20, 15, false),
            (11, 29, true),
            (11, 30, false),
            (12, 20, false),
            (3, 3, true),
            (4, 3, false),
            (255, 191, true),
            (247, 191, false),
        ] {
            assert_eq!(at(&canvas, x, y) == RED.0, is_red, "{x} {y}");
        }
    }

    #[test]
    fn stencils_keep_their_ends() {
        static MASK: Mask = Mask {
            width: 4,
            height: 1,
            levels: &[8, 32, 32, 16],
        };
        let mut canvas = canvas();
        canvas.stretched(&MASK, 0, 0, 9, [RED; 2], OPAQUE);
        canvas.stretched(&MASK, 0, 2, 2, [RED; 2], OPAQUE);
        canvas.stretched(&MASK, 0, 4, 9, [BLACK, RED], OPAQUE);
        canvas.stencil(&MASK, 0, 6, RED);
        canvas.finish();
        let line = |y, len| -> Vec<u16> { (0..len).map(|x| at(&canvas, x, y) & 31).collect() };
        assert_eq!(line(0, 10), [7, 31, 31, 31, 31, 31, 31, 31, 15, 0]);
        assert_eq!(line(2, 3), [7, 15, 0]);
        assert_eq!(line(6, 5), [7, 31, 31, 15, 0]);
        let shades = line(4, 8);
        assert!(shades.is_sorted() && shades[7] > 20, "{shades:?}");
    }

    #[test]
    fn draws_again_only_what_has_changed() {
        let mut canvas = canvas();
        let (one, other) = (square(10, RED, 20), square(10, TEXT, 20));
        let draw = |canvas: &mut Canvas, x, with_other| {
            canvas.fill(Rect::new(0, 100, 256, 20), RED, 10);
            canvas.image(&one, x, 20, OPAQUE);
            if with_other {
                canvas.image(&other, 60, 25, OPAQUE);
            }
            canvas.text(Font::Body, 100, 100, TEXT, Align::Left, "hello");
            canvas.finish().is_some()
        };
        assert!(draw(&mut canvas, 0, false));
        assert_eq!(canvas.drawn(), [SCREEN]);
        assert!(!draw(&mut canvas, 0, false));
        assert!(canvas.drawn().is_empty());
        // Where it was and where it is.
        assert!(draw(&mut canvas, 50, false));
        let mut drawn = canvas.drawn().to_vec();
        drawn.sort_by_key(|area| area.x);
        assert_eq!(drawn, [Rect::new(0, 20, 10, 10), Rect::new(50, 20, 10, 10)]);
        assert!(draw(&mut canvas, 50, true));
        assert_eq!(canvas.drawn(), [Rect::new(60, 25, 10, 10)]);
        assert!(draw(&mut canvas, 52, true));
        // Close enough to be drawn as one.
        assert_eq!(canvas.drawn(), [Rect::new(50, 20, 12, 10)]);
    }

    #[test]
    fn gives_the_same_picture_as_drawing_everything() {
        // A simple series of numbers, always the same.
        let mut seed = 7u32;
        let mut random = move |below: i32| {
            seed = seed.wrapping_mul(1_103_515_245).wrapping_add(12_345);
            (seed >> 16) as i32 % below
        };
        let squares = [(30, 12), (50, 20), (24, 32)].map(|(side, level)| square(side, RED, level));
        let mut kept = canvas();
        let mut places = [(0, 0); 12];
        for round in 0..200 {
            // Some move, and the order may change too.
            for _ in 0..random(4) {
                places[random(12) as usize] = (random(280) - 20, random(210) - 20);
            }
            if round % 10 == 0 {
                places.swap(random(12) as usize, random(12) as usize);
            }
            let draw = |canvas: &mut Canvas| {
                for (i, (x, y)) in places.iter().enumerate() {
                    canvas.image(&squares[i % 3], *x, *y, OPAQUE);
                    if i % 4 == 0 {
                        canvas.text(Font::Small, *x, *y, TEXT, Align::Center, "text");
                    }
                }
                canvas.finish();
            };
            draw(&mut kept);
            let mut fresh = canvas();
            draw(&mut fresh);
            assert!(kept.pixels() == fresh.pixels(), "{round}");
        }
    }
}
