//! Typing, Return, Tab, deleting, Elements and styles.

use crate::{Session, TYPING_PAUSE, Typing};
use sa_element::{AfterReturn, AfterTab, Completion, after_return, after_tab, next_part, recognise};
use sa_model::{Change, Element, Para, Paragraph, Pos, Selection, Splice, Style};
use std::sync::Arc;
use std::time::Instant;
use unicode_segmentation::UnicodeSegmentation;

/// What a key did, for the screen.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Did {
    Nothing,
    Edited,
    /// Return on an empty line: open the Element Menu here.
    OpenElementMenu,
}

/// How much Backspace or Delete takes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Unit {
    Letter,
    Word,
    /// To the start (or end) of the paragraph.
    Line,
}

/// Empty for the writer: no text, or a Parenthetical that is only its brackets.
pub(crate) fn blank(p: &Paragraph) -> bool {
    let t = p.text.trim();
    t.is_empty() || (p.element == Element::Parenthetical && matches!(t, "(" | ")" | "()"))
}

/// The text and cursor of a new empty paragraph.
fn fresh(e: Element) -> (&'static str, usize) {
    if e == Element::Parenthetical { ("()", 1) } else { ("", 0) }
}

/// Change the Element, putting on or taking off a Parenthetical's brackets. Returns how far text moved at the start.
fn become_element(p: &mut Paragraph, e: Element) -> isize {
    let (old, had) = (p.element, p.text.len());
    p.element = e;
    if e == old {
        return 0;
    }
    if e == Element::Parenthetical {
        let mut moved = 0;
        if !p.text.starts_with('(') {
            p.replace(0..0, "(");
            moved = 1;
        }
        if !p.text.ends_with(')') || p.text.len() == 1 {
            let n = p.text.len();
            p.replace(n..n, ")");
        }
        return moved;
    }
    if old == Element::Parenthetical {
        if p.text.ends_with(')') {
            p.replace(had - 1..had, "");
        }
        if p.text.starts_with('(') {
            p.replace(0..1, "");
            return -1;
        }
    }
    0
}

impl Session {
    pub(crate) fn editable(&self) -> bool {
        !self.read_only
    }

    /// Type (or dictate) text without line breaks at the cursor, in place of the selection.
    pub fn insert_text(&mut self, text: &str) -> Did {
        let text: String = sa_model::join_accents(text).chars().filter(|c| !c.is_control()).collect();
        if text.is_empty() || !self.editable() {
            return Did::Nothing;
        }
        if !self.selection.is_empty() {
            self.delete_selection("Typing");
        }
        let at = self.cursor();
        let mut p = (*self.paras()[at.para]).clone();
        // only at the letter that makes it one: after ⌘Z the writer's choice stays
        let was = recognise(p.element, &p.text);
        p.replace(at.at..at.at, &text);
        p.versions = None;
        let after = Pos::new(at.para, at.at + text.len());
        let join =
            self.typing.as_ref().is_some_and(|t| t.para == p.id && t.at == at.at && t.last.elapsed() < TYPING_PAUSE);
        let id = p.id;
        let turned = if was.is_none() { recognise(p.element, &p.text) } else { None };
        self.put("Typing", at.para, 1, vec![Arc::new(p)], after, join);
        self.typing = Some(Typing { para: id, at: after.at, last: Instant::now() });
        if let Some(e) = turned {
            // its own Undo step, so one ⌘Z takes back only the change of type
            self.change_para("Change Element", at.para, |p| {
                become_element(p, e);
            });
        }
        Did::Edited
    }

    /// Replace `removed` paragraphs at `at`.
    pub(crate) fn put(&mut self, label: &str, at: usize, removed: usize, new: Vec<Para>, after: Pos, join: bool) {
        let old = self.project.paras[at..at + removed].to_vec();
        let c = Change::Paras(Splice { at, removed: old, inserted: new });
        self.commit(label, vec![c], Selection::at(after), join);
    }

    /// Take the selected text out. The first paragraph keeps its Element.
    pub fn delete_selection(&mut self, label: &str) -> Did {
        if self.selection.is_empty() || !self.editable() {
            return Did::Nothing;
        }
        let (a, b) = (self.selection.start(), self.selection.end());
        let mut first = (*self.paras()[a.para]).clone();
        if a.para == b.para {
            first.replace(a.at..b.at, "");
        } else {
            let mut last = (*self.paras()[b.para]).clone();
            last.replace(0..b.at, "");
            let end = first.text.len();
            first.replace(a.at..end, "");
            // everything before the cut is gone: what is left is the last paragraph
            if a.at == 0 && !last.is_blank() {
                (last.id, last.scene) =
                    if last.element == Element::SceneHeading { (last.id, last.scene) } else { (first.id, None) };
                first = last;
            } else {
                first.append(&last);
            }
        }
        first.versions = None;
        self.put(label, a.para, b.para - a.para + 1, vec![Arc::new(first)], a, false);
        Did::Edited
    }

    pub fn backspace(&mut self, unit: Unit) -> Did {
        if !self.editable() {
            return Did::Nothing;
        }
        if !self.selection.is_empty() {
            return self.delete_selection("Delete");
        }
        let at = self.cursor();
        if at.at > 0 {
            // the opening bracket of an empty "()": the pair goes, and the line becomes Dialogue
            let p = self.para().clone();
            if p.element == Element::Parenthetical && blank(&p) {
                self.set_element(Element::Dialogue);
                return Did::Edited;
            }
            let text = &p.text[..at.at];
            let from = match unit {
                Unit::Letter => text.grapheme_indices(true).next_back().map_or(0, |(i, _)| i),
                Unit::Word => word_left(text),
                Unit::Line => 0,
            };
            return self.cut_out(at.para, from, at.at, unit == Unit::Letter);
        }
        if at.para == 0 {
            return Did::Nothing;
        }
        self.join(at.para - 1)
    }

    pub fn delete_forward(&mut self, unit: Unit) -> Did {
        if !self.editable() {
            return Did::Nothing;
        }
        if !self.selection.is_empty() {
            return self.delete_selection("Delete");
        }
        let at = self.cursor();
        let text = &self.para().text;
        if at.at < text.len() {
            let rest = &text[at.at..];
            let to = at.at
                + match unit {
                    Unit::Letter => rest.graphemes(true).next().map_or(0, str::len),
                    Unit::Word => word_right(rest),
                    Unit::Line => rest.len(),
                };
            return self.cut_out(at.para, at.at, to, unit == Unit::Letter);
        }
        if at.para + 1 >= self.paras().len() {
            return Did::Nothing;
        }
        self.join(at.para)
    }

    fn cut_out(&mut self, para: usize, from: usize, to: usize, join: bool) -> Did {
        let mut p = (*self.paras()[para]).clone();
        p.replace(from..to, "");
        p.versions = None;
        let id = p.id;
        let here = self.cursor().at;
        let join = join
            && self.typing.as_ref().is_some_and(|t| t.para == id && t.at == here && t.last.elapsed() < TYPING_PAUSE);
        self.put("Delete", para, 1, vec![Arc::new(p)], Pos::new(para, from), join);
        self.typing = Some(Typing { para: id, at: from, last: Instant::now() });
        Did::Edited
    }

    /// Paragraph `i` and the one after it become one. An empty one simply goes.
    fn join(&mut self, i: usize) -> Did {
        let (a, b) = (self.paras()[i].clone(), self.paras()[i + 1].clone());
        let (one, at) = if blank(&a) {
            (b, 0)
        } else if blank(&b) {
            let n = a.text.len();
            (a, n)
        } else {
            let (mut p, n) = ((*a).clone(), a.text.len());
            p.append(&b);
            (Arc::new(p), n)
        };
        self.put("Delete", i, 2, vec![one], Pos::new(i, at), false);
        Did::Edited
    }

    pub fn enter(&mut self) -> Did {
        if !self.editable() {
            return Did::Nothing;
        }
        if !self.selection.is_empty() {
            self.delete_selection("Delete");
        }
        let at = self.cursor();
        let p = self.para().clone();
        let AfterReturn::New(next) = after_return(p.element, blank(&p)) else { return Did::OpenElementMenu };
        let rest = p.text[at.at..].trim();
        let done = rest.is_empty() || (p.element == Element::Parenthetical && rest == ")");
        if done {
            return self.new_after(at.para, next);
        }
        let id = self.new_id();
        if at.at == 0 {
            // at the start: an empty line above, the text moves down with its cursor
            let above = Arc::new(Paragraph::new(id, p.element, fresh(p.element).0));
            self.put("New line", at.para, 0, vec![above], Pos::new(at.para + 1, 0), false);
            return Did::Edited;
        }
        let same = matches!(p.element, Element::Action | Element::Dialogue | Element::General);
        let mut head = (*p).clone();
        let mut tail = head.split_off(at.at, id, if same { p.element } else { next });
        if tail.text.starts_with(' ') {
            tail.replace(0..1, "");
        }
        let n = head.text.trim_end().len();
        let len = head.text.len();
        head.replace(n..len, "");
        self.put("New line", at.para, 1, vec![Arc::new(head), Arc::new(tail)], Pos::new(at.para + 1, 0), false);
        Did::Edited
    }

    /// An empty paragraph of this Element under paragraph `i`, with the cursor in it.
    pub fn new_after(&mut self, i: usize, e: Element) -> Did {
        let id = self.new_id();
        let (text, at) = fresh(e);
        self.put("New line", i + 1, 0, vec![Arc::new(Paragraph::new(id, e, text))], Pos::new(i + 1, at), false);
        Did::Edited
    }

    pub fn tab(&mut self) -> Did {
        if !self.editable() {
            return Did::Nothing;
        }
        let at = self.cursor();
        let p = self.para().clone();
        match after_tab(p.element, blank(&p)) {
            AfterTab::Become(e) => {
                self.set_element(e);
                Did::Edited
            }
            AfterTab::HeadingPart => match next_part(&p.text, at.at) {
                Some((text, to)) => {
                    let mut q = (*p).clone();
                    if q.text != text {
                        q.text = text;
                        q.styles.clear();
                    }
                    self.put("Typing", at.para, 1, vec![Arc::new(q)], Pos::new(at.para, to), false);
                    Did::Edited
                }
                None => self.new_after(at.para, Element::Action),
            },
            AfterTab::New(e) => {
                let inside = p.element == Element::Dialogue && at.at > 0 && !p.text[at.at..].trim().is_empty();
                if !inside {
                    return self.new_after(at.para, e);
                }
                // in the middle of a speech: a Parenthetical between the two halves
                let (mid, last) = (self.new_id(), self.new_id());
                let mut head = (*p).clone();
                let mut tail = head.split_off(at.at, last, Element::Dialogue);
                let lead = tail.text.len() - tail.text.trim_start().len();
                tail.replace(0..lead, "");
                let (keep, len) = (head.text.trim_end().len(), head.text.len());
                head.replace(keep..len, "");
                let (text, c) = fresh(e);
                let new = vec![Arc::new(head), Arc::new(Paragraph::new(mid, e, text)), Arc::new(tail)];
                self.put("New line", at.para, 1, new, Pos::new(at.para + 1, c), false);
                Did::Edited
            }
        }
    }

    /// Change the Element of every selected paragraph.
    pub fn set_element(&mut self, e: Element) {
        if !self.editable() {
            return;
        }
        let (a, b) = (self.selection.start().para, self.selection.end().para);
        let old = self.paras()[a..=b].to_vec();
        let mut sel = self.selection;
        let mut new = Vec::with_capacity(old.len());
        for (k, p) in old.iter().enumerate() {
            let mut q = (**p).clone();
            let moved = become_element(&mut q, e);
            for s in [&mut sel.anchor, &mut sel.head] {
                if s.para == a + k {
                    s.at = s.at.saturating_add_signed(moved).min(q.text.len());
                    if e == Element::Parenthetical && q.text == "()" {
                        s.at = 1;
                    }
                }
            }
            new.push(Arc::new(q));
        }
        if new != old {
            let c = Change::Paras(Splice { at: a, removed: old, inserted: new });
            self.commit("Change Element", vec![c], sel, false);
        }
    }

    /// Bold, italic or underline for the selection: on unless all of it has it already.
    pub fn toggle_style(&mut self, style: Style) {
        if self.selection.is_empty() || !self.editable() {
            return;
        }
        let (a, b) = (self.selection.start(), self.selection.end());
        let piece = |i: usize, p: &Paragraph| {
            (if i == a.para { a.at } else { 0 })..(if i == b.para { b.at } else { p.text.len() })
        };
        let old = self.paras()[a.para..=b.para].to_vec();
        let all = old.iter().enumerate().all(|(k, p)| {
            let r = piece(a.para + k, p);
            r.is_empty() || p.has_style(r, style)
        });
        let new: Vec<Para> = old
            .iter()
            .enumerate()
            .map(|(k, p)| {
                let mut q = (**p).clone();
                q.set_style(piece(a.para + k, p), style, !all);
                Arc::new(q)
            })
            .collect();
        let c = Change::Paras(Splice { at: a.para, removed: old, inserted: new });
        self.commit("Style", vec![c], self.selection, false);
    }

    /// True when all selected text (or the letter before the cursor) has the style.
    pub fn style_is_on(&self, style: Style) -> bool {
        let (a, b) = (self.selection.start(), self.selection.end());
        if a == b {
            return a.at > 0 && self.para().style_at(a.at - 1).has(style);
        }
        let first = &self.paras()[a.para];
        first.has_style(a.at..if a.para == b.para { b.at } else { first.text.len() }, style)
    }

    /// Put an Autocomplete line in.
    pub fn accept_completion(&mut self, c: &Completion) {
        let i = self.cursor().para;
        let mut p = (**self.para()).clone();
        p.replace(c.range.clone(), &c.text);
        self.put("Autocomplete", i, 1, vec![Arc::new(p)], Pos::new(i, c.range.start + c.text.len()), false);
    }
}

/// The start of the word before the end of `t` (⌥← and ⌥⌫).
pub(crate) fn word_left(t: &str) -> usize {
    t.unicode_word_indices().next_back().map_or(0, |(i, _)| i)
}

/// The end of the next word of `t`.
pub(crate) fn word_right(t: &str) -> usize {
    t.unicode_word_indices().next().map_or(t.len(), |(i, w)| i + w.len())
}
