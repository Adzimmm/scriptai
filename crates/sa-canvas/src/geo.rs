//! Where the pages and their lines are on the desk, in points from the top left corner of the scrolled area.

use egui::{Rect, Vec2, pos2, vec2};
use sa_model::Paper;
use sa_page::{LEFT_IN, TOP_IN};

/// Desk between two pages, and above the first.
const GAP: f32 = 20.0;
/// Desk at the sides when there is room.
const SIDE: f32 = 24.0;

/// A sheet, in inches.
pub fn sheet(p: Paper) -> Vec2 {
    match p {
        Paper::A4 => vec2(210.0 / 25.4, 297.0 / 25.4),
        Paper::Letter => vec2(8.5, 11.0),
    }
}

/// Room under a line for a suggestion. Only on screen: the script's own lines and pages know nothing of it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Slot {
    pub page: usize,
    pub row: u16,
    pub h: f32,
}

#[derive(Clone, Debug)]
pub struct Geo {
    pub zoom: f32,
    pub inch: f32,
    /// One letter wide, one line high.
    pub cell: f32,
    pub row: f32,
    pub paper: Vec2,
    pub pages: usize,
    /// Left edge of the pages.
    pub left: f32,
    pub size: Vec2,
    pad: f32,
    /// Sorted by page and row.
    slots: Vec<Slot>,
    /// `sums[i]`: the height of all slots before `i`.
    sums: Vec<f32>,
}

impl Geo {
    /// `centre_line`: desk enough above and below to bring any line to the middle.
    pub fn new(paper: Paper, zoom: f32, pages: usize, view: Vec2, centre_line: bool, slots: Vec<Slot>) -> Geo {
        let inch = 90.0 * zoom;
        let paper = inch * sheet(paper);
        let mut sums = vec![0.0];
        for s in &slots {
            sums.push(sums[sums.len() - 1] + s.h);
        }
        let width = view.x.max(paper.x + 2.0 * SIDE);
        let pad = if centre_line { GAP.max(view.y * 0.45) } else { GAP };
        let mut g = Geo {
            zoom,
            inch,
            cell: inch / 10.0,
            row: inch / 6.0,
            paper,
            pages,
            left: ((width - paper.x) / 2.0).round(),
            size: Vec2::ZERO,
            pad,
            slots,
            sums,
        };
        let last = pages.saturating_sub(1);
        g.size = vec2(width, g.page_top(last) + g.page_height(last) + pad.max(GAP * 2.0));
        g
    }

    /// The height of the slots above a row.
    fn above(&self, page: usize, row: u16) -> f32 {
        self.sums[self.slots.partition_point(|s| (s.page, s.row) < (page, row))]
    }

    pub fn page_top(&self, page: usize) -> f32 {
        self.pad + page as f32 * (self.paper.y + GAP) + self.above(page, 0)
    }

    pub fn page_height(&self, page: usize) -> f32 {
        self.paper.y + self.above(page + 1, 0) - self.above(page, 0)
    }

    pub fn page_rect(&self, page: usize) -> Rect {
        Rect::from_min_size(pos2(self.left, self.page_top(page)), vec2(self.paper.x, self.page_height(page)))
    }

    /// The top of a line.
    pub fn row_y(&self, page: usize, row: u16) -> f32 {
        self.pad
            + page as f32 * (self.paper.y + GAP)
            + self.above(page, row)
            + TOP_IN * self.inch
            + f32::from(row) * self.row
    }

    pub fn x(&self, col: f32) -> f32 {
        self.left + LEFT_IN * self.inch + col * self.cell
    }

    pub fn col(&self, x: f32) -> f32 {
        (x - self.x(0.0)) / self.cell
    }

    /// The top of slot `i`.
    pub fn slot_y(&self, i: usize) -> f32 {
        let s = self.slots[i];
        let first = self.slots.partition_point(|o| (o.page, o.row) < (s.page, s.row));
        self.row_y(s.page, s.row) + self.row + self.sums[i] - self.sums[first]
    }

    /// The page at a height, the nearest one on the desk between two.
    pub fn page_at(&self, y: f32) -> usize {
        let (mut a, mut b) = (0, self.pages.max(1));
        while b - a > 1 {
            let mid = (a + b) / 2;
            if self.page_top(mid) - GAP / 2.0 <= y { a = mid } else { b = mid }
        }
        a
    }

    /// Page and row (with its fraction) at a height. Inside a slot: the line above it.
    pub fn at(&self, y: f32) -> (usize, f32) {
        let page = self.page_at(y);
        let y = y - self.page_top(page) - TOP_IN * self.inch;
        let mut room = 0.0;
        for s in self.slots.iter().filter(|s| s.page == page) {
            let foot = (f32::from(s.row) + 1.0) * self.row + room;
            if y < foot {
                break;
            }
            if y < foot + s.h {
                return (page, f32::from(s.row) + 0.5);
            }
            room += s.h;
        }
        (page, (y - room) / self.row)
    }

    /// The same place of the paper in another geometry (after a zoom).
    pub fn carry(&self, p: Vec2, to: &Geo) -> Vec2 {
        let page = self.page_at(p.y);
        let scale = to.zoom / self.zoom;
        let y = to.page_top(page) + (p.y - self.page_top(page)) * scale;
        vec2(to.left + (p.x - self.left) * scale, y)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn geo(slots: Vec<Slot>) -> Geo {
        Geo::new(Paper::A4, 1.0, 3, vec2(1000.0, 700.0), false, slots)
    }

    #[test]
    fn a_slot_moves_only_what_is_under_it() {
        let plain = geo(vec![]);
        let g = geo(vec![Slot { page: 1, row: 4, h: 100.0 }, Slot { page: 1, row: 4, h: 30.0 }]);
        assert_eq!(g.row_y(1, 4), plain.row_y(1, 4));
        assert_eq!(g.row_y(1, 5), plain.row_y(1, 5) + 130.0);
        assert_eq!(g.page_top(2), plain.page_top(2) + 130.0);
        assert_eq!(g.page_height(1), plain.page_height(1) + 130.0);
        assert_eq!(g.size.y, plain.size.y + 130.0);
        assert_eq!(g.slot_y(1), g.slot_y(0) + 100.0);
        assert_eq!(g.slot_y(0), g.row_y(1, 5) - 130.0);
    }

    #[test]
    fn a_height_finds_its_row_again() {
        let g = geo(vec![Slot { page: 0, row: 10, h: 77.0 }, Slot { page: 2, row: 0, h: 9.0 }]);
        for page in 0..3 {
            for row in 0..54 {
                let (p, r) = g.at(g.row_y(page, row) + g.row / 2.0);
                assert_eq!((p, r.floor() as u16), (page, row));
            }
        }
        assert_eq!(g.at(g.slot_y(0) + 40.0), (0, 10.5));
        assert_eq!(g.at(-50.0).0, 0);
        assert_eq!(g.at(1e6).0, 2);
    }

    #[test]
    fn a_zoom_keeps_the_place() {
        let (a, b) = (geo(vec![]), Geo::new(Paper::A4, 2.0, 3, vec2(1000.0, 700.0), false, vec![]));
        let p = vec2(a.x(7.0), a.row_y(2, 30));
        let q = a.carry(p, &b);
        assert!((q - vec2(b.x(7.0), b.row_y(2, 30))).length() < 1.0, "{q:?}");
    }
}
