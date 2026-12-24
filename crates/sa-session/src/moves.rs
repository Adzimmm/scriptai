//! The cursor and the selection.

use crate::Session;
use crate::edit::{word_left, word_right};
use sa_model::{Pos, Selection};
use sa_page::LineKind;
use unicode_segmentation::UnicodeSegmentation;

/// One cursor movement.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Step {
    Left,
    Right,
    WordLeft,
    WordRight,
    /// The start and end of the line as it is drawn.
    LineStart,
    LineEnd,
    Up,
    Down,
    /// The start of this paragraph, or of the one before; the end of this one, or of the next.
    ParaUp,
    ParaDown,
    /// Whole pages.
    PageUp,
    PageDown,
    DocStart,
    DocEnd,
}

impl Session {
    pub fn select(&mut self, s: Selection) {
        let s = self.clamp(s);
        if s != self.selection {
            self.selection = s;
            self.typing = None;
        }
        self.goal = None;
    }

    pub fn place_cursor(&mut self, p: Pos, extend: bool) {
        let anchor = if extend { self.selection.anchor } else { p };
        self.select(Selection { anchor, head: p });
    }

    pub fn select_all(&mut self) {
        let last = self.paras().len() - 1;
        let end = self.paras()[last].text.len();
        self.select(Selection { anchor: Pos::default(), head: Pos::new(last, end) });
    }

    /// Double click.
    pub fn select_word(&mut self, p: Pos) {
        let text = &self.paras()[p.para].text;
        let hit = text.split_word_bound_indices().find(|(i, w)| *i <= p.at && p.at < i + w.len());
        let hit = hit.or_else(|| text.split_word_bound_indices().next_back());
        let (a, b) = hit.map_or((0, 0), |(i, w)| (i, i + w.len()));
        self.select(Selection { anchor: Pos::new(p.para, a), head: Pos::new(p.para, b) });
    }

    /// Triple click.
    pub fn select_para(&mut self, para: usize) {
        let end = self.paras()[para].text.len();
        self.select(Selection { anchor: Pos::new(para, 0), head: Pos::new(para, end) });
    }

    /// Put the cursor at the start of a paragraph (Script Map, search, Show).
    pub fn go_to(&mut self, id: sa_model::Id) -> bool {
        let Some(i) = self.index_of(id) else { return false };
        self.select(Selection::at(Pos::new(i, 0)));
        true
    }

    pub fn step(&mut self, step: Step, extend: bool) {
        let head = self.selection.head;
        // a plain arrow on a selection goes to its edge
        if !extend && !self.selection.is_empty() {
            match step {
                Step::Left => return self.select(Selection::at(self.selection.start())),
                Step::Right => return self.select(Selection::at(self.selection.end())),
                _ => {}
            }
        }
        if let Step::Up | Step::Down | Step::PageUp | Step::PageDown = step {
            return self.vertical(step, extend);
        }
        let paras = self.paras();
        let text = paras[head.para].text.as_str();
        let last = paras.len() - 1;
        let before = || if head.para == 0 { head } else { Pos::new(head.para - 1, paras[head.para - 1].text.len()) };
        let next = || if head.para == last { head } else { Pos::new(head.para + 1, 0) };
        let to = match step {
            Step::Left if head.at == 0 => before(),
            Step::Left => Pos::new(head.para, text[..head.at].grapheme_indices(true).next_back().map_or(0, |(i, _)| i)),
            Step::Right if head.at >= text.len() => next(),
            Step::Right => Pos::new(head.para, head.at + text[head.at..].graphemes(true).next().map_or(0, str::len)),
            Step::WordLeft if head.at == 0 => before(),
            Step::WordLeft => Pos::new(head.para, word_left(&text[..head.at])),
            Step::WordRight if head.at >= text.len() => next(),
            Step::WordRight => Pos::new(head.para, head.at + word_right(&text[head.at..])),
            Step::LineStart | Step::LineEnd => {
                let place = self.layout().place(paras, head);
                let l = &self.layout().pages[place.page].lines[place.line];
                if step == Step::LineStart {
                    Pos::new(head.para, l.start)
                } else {
                    let wrapped = l.end < text.len();
                    let end = if wrapped { l.start + text[l.start..l.end].trim_end().len() } else { l.end };
                    Pos::new(head.para, end)
                }
            }
            Step::ParaUp if head.at == 0 && head.para > 0 => Pos::new(head.para - 1, 0),
            Step::ParaUp => Pos::new(head.para, 0),
            Step::ParaDown if head.at >= text.len() && head.para < last => {
                Pos::new(head.para + 1, paras[head.para + 1].text.len())
            }
            Step::ParaDown => Pos::new(head.para, text.len()),
            Step::DocStart => Pos::default(),
            Step::DocEnd => Pos::new(last, paras[last].text.len()),
            Step::Up | Step::Down | Step::PageUp | Step::PageDown => head,
        };
        self.place_cursor(to, extend);
    }

    fn vertical(&mut self, step: Step, extend: bool) {
        let from = match step {
            _ if extend => self.selection.head,
            Step::Up | Step::PageUp => self.selection.start(),
            _ => self.selection.end(),
        };
        let place = self.layout().place(self.paras(), from);
        let goal = self.goal.unwrap_or(place.col);
        let pages = &self.layout().pages;
        let col = f32::from(goal);
        let to = match step {
            Step::PageUp if place.page == 0 => Pos::default(),
            Step::PageUp => self.layout().hit(self.paras(), place.page - 1, f32::from(place.row) + 0.5, col),
            Step::PageDown if place.page + 1 >= pages.len() => {
                let last = self.paras().len() - 1;
                Pos::new(last, self.paras()[last].text.len())
            }
            Step::PageDown => self.layout().hit(self.paras(), place.page + 1, f32::from(place.row) + 0.5, col),
            _ => {
                let (mut pg, mut ln) = (place.page, place.line);
                loop {
                    if step == Step::Up {
                        if ln > 0 {
                            ln -= 1;
                        } else if pg > 0 {
                            pg -= 1;
                            ln = pages[pg].lines.len().saturating_sub(1);
                        } else {
                            break Pos::default();
                        }
                    } else if ln + 1 < pages[pg].lines.len() {
                        ln += 1;
                    } else if pg + 1 < pages.len() {
                        (pg, ln) = (pg + 1, 0);
                    } else {
                        let last = self.paras().len() - 1;
                        break Pos::new(last, self.paras()[last].text.len());
                    }
                    match pages[pg].lines.get(ln) {
                        Some(l) if l.kind == LineKind::Text => {
                            break self.layout().hit(self.paras(), pg, f32::from(l.row) + 0.5, col);
                        }
                        _ => {}
                    }
                }
            }
        };
        self.place_cursor(to, extend);
        self.goal = Some(goal);
    }
}
