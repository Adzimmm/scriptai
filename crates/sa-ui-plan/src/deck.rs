//! Where cards are on the table.

use egui::{Pos2, Rect, Vec2, pos2, vec2};

/// An index card, in points on the board. Longer text makes it taller.
pub const CARD: Vec2 = vec2(220.0, 132.0);
pub const GAP: f32 = 20.0;
const ZOOM: std::ops::RangeInclusive<f32> = 0.3..=2.0;

/// What part of the table is seen.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct View {
    /// The board's 0,0 from the top left of the canvas, in points on the screen.
    pub pan: Vec2,
    zoom: f32,
}

impl Default for View {
    fn default() -> Self {
        View { pan: vec2(24.0, 24.0), zoom: 1.0 }
    }
}

impl View {
    /// In steps of 5%, so that the letters come in few sizes.
    pub fn zoom(&self) -> f32 {
        (self.zoom * 20.0).round() / 20.0
    }
    pub fn to_screen(self, room: Rect, p: Pos2) -> Pos2 {
        room.min + self.pan + p.to_vec2() * self.zoom()
    }
    pub fn to_board(self, room: Rect, p: Pos2) -> Pos2 {
        ((p - room.min - self.pan) / self.zoom()).to_pos2()
    }
    /// Zoom by a factor; the place under `at` stays there.
    pub fn zoom_at(&mut self, room: Rect, at: Pos2, by: f32) {
        let fixed = self.to_board(room, at);
        self.zoom = (self.zoom * by).clamp(*ZOOM.start(), *ZOOM.end());
        self.pan = at - room.min - fixed.to_vec2() * self.zoom();
    }
    /// All of `cards` in the room, at most at full size.
    pub fn show_all(&mut self, room: Vec2, cards: Rect) {
        let side = 24.0;
        if !cards.is_finite() || cards.width() <= 0.0 {
            *self = View::default();
            return;
        }
        let fit = ((room.x - 2.0 * side) / cards.width()).min((room.y - 2.0 * side) / cards.height());
        // down to a whole step, or the last card would touch the edge
        self.zoom = ((fit * 20.0).floor() / 20.0).clamp(*ZOOM.start(), 1.0);
        let free = (room - cards.size() * self.zoom()) / 2.0;
        self.pan = free.max(vec2(side, side)) - cards.min.to_vec2() * self.zoom();
    }
    /// Move the table just so far that `r` is in the room.
    pub fn see(&mut self, room: Rect, r: Rect) {
        let on = Rect::from_min_size(self.to_screen(room, r.min), r.size() * self.zoom());
        let by = |room: egui::Rangef, on: egui::Rangef| {
            if on.min < room.min || on.span() > room.span() { room.min - on.min } else { (room.max - on.max).min(0.0) }
        };
        let room = room.shrink(16.0);
        self.pan += vec2(by(room.x_range(), on.x_range()), by(room.y_range(), on.y_range()));
    }
}

/// Free places for `n` cards, in rows from the top left of `seen` and going on below it.
pub fn free_places(taken: &[Rect], seen: Rect, n: usize) -> Vec<Pos2> {
    let step = CARD + vec2(GAP, GAP);
    let cols = (((seen.width() + GAP) / step.x).floor() as usize).max(1);
    let mut taken = taken.to_vec();
    let mut out = Vec::with_capacity(n);
    let mut i = 0;
    while out.len() < n {
        let at = seen.min + vec2((i % cols) as f32 * step.x, (i / cols) as f32 * step.y);
        let r = Rect::from_min_size(at, CARD);
        i += 1;
        // a table so full that no place is found: on the pile
        if i > 2000 || !taken.iter().any(|t| t.intersects(r.expand(GAP / 2.0 - 1.0))) {
            taken.push(r);
            out.push(pos2(at.x.round(), at.y.round()));
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn zooming_keeps_the_place_under_the_pointer() {
        let room = Rect::from_min_size(pos2(10.0, 50.0), vec2(1000.0, 500.0));
        let mut v = View::default();
        let at = pos2(400.0, 300.0);
        let before = v.to_board(room, at);
        for by in [1.3, 1.5, 9.0, 0.2, 0.01] {
            v.zoom_at(room, at, by);
            assert!((v.to_board(room, at) - before).length() < 0.01, "{v:?}");
            assert!(ZOOM.contains(&v.zoom()));
            assert!((v.to_screen(room, before) - at).length() < 0.01);
        }
    }

    #[test]
    fn all_cards_fit() {
        let room = Rect::from_min_size(pos2(0.0, 52.0), vec2(1280.0, 480.0));
        let cards = Rect::from_min_max(pos2(-300.0, -80.0), pos2(1900.0, 700.0));
        let mut v = View::default();
        v.show_all(room.size(), cards);
        assert!(room.contains(v.to_screen(room, cards.min)) && room.contains(v.to_screen(room, cards.max)));
        v.show_all(room.size(), Rect::NOTHING);
        assert_eq!(v, View::default());
        // a few cards stand in the middle, at full size
        v.show_all(room.size(), Rect::from_min_size(pos2(500.0, 0.0), CARD));
        assert_eq!(v.zoom(), 1.0);
        assert!((v.to_screen(room, pos2(500.0, 0.0) + CARD / 2.0) - room.center()).length() < 0.6);
    }

    #[test]
    fn a_card_out_of_sight_comes_into_view() {
        let room = Rect::from_min_size(pos2(0.0, 52.0), vec2(1280.0, 480.0));
        for at in [pos2(-900.0, 100.0), pos2(3000.0, -500.0), pos2(1100.0, 2000.0)] {
            let mut v = View::default();
            v.see(room, Rect::from_min_size(at, CARD));
            let on = Rect::from_min_size(v.to_screen(room, at), CARD);
            assert!(room.contains_rect(on), "{on:?}");
            let still = v;
            v.see(room, Rect::from_min_size(at, CARD));
            assert_eq!(v, still);
        }
    }

    #[test]
    fn kept_cards_cover_nothing() {
        let mut taken: Vec<Rect> = (0..3).map(|i| Rect::from_min_size(pos2(i as f32 * 150.0, 20.0), CARD)).collect();
        let seen = Rect::from_min_size(pos2(0.0, 0.0), vec2(1000.0, 480.0));
        for at in free_places(&taken.clone(), seen, 12) {
            let r = Rect::from_min_size(at, CARD);
            assert!(!taken.iter().any(|t| t.intersects(r)), "{at:?}");
            taken.push(r);
        }
        assert_eq!(free_places(&[Rect::EVERYTHING], seen, 2).len(), 2);
    }
}
