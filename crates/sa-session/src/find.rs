//! Find, replace, and renaming a character in the whole script.

use crate::Session;
use sa_model::{Change, Element, Pos, Selection, Splice, caps};
use std::ops::Range;
use std::sync::Arc;

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Find {
    pub text: String,
    pub whole_words: bool,
    pub match_case: bool,
    /// Only in this Element.
    pub element: Option<Element>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Found {
    pub para: usize,
    pub range: Range<usize>,
}

/// Lower case that keeps byte offsets (as [`caps`] does).
fn low(s: &str) -> String {
    s.chars()
        .map(|c| {
            let mut l = c.to_lowercase();
            match (l.next(), l.next()) {
                (Some(x), None) if x.len_utf8() == c.len_utf8() => x,
                _ => c,
            }
        })
        .collect()
}

fn hits(text: &str, f: &Find) -> Vec<Range<usize>> {
    if f.text.is_empty() {
        return Vec::new();
    }
    let (hay, needle) = if f.match_case { (text.to_owned(), f.text.clone()) } else { (low(text), low(&f.text)) };
    let edge = |c: Option<char>| !c.is_some_and(char::is_alphanumeric);
    hay.match_indices(&needle)
        .map(|(i, m)| i..i + m.len())
        .filter(|r| !f.whole_words || (edge(hay[..r.start].chars().next_back()) && edge(hay[r.end..].chars().next())))
        .collect()
}

impl Session {
    pub fn find(&self, f: &Find) -> Vec<Found> {
        let paras = self.paras().iter().enumerate();
        paras
            .filter(|(_, p)| f.element.is_none_or(|e| e == p.element))
            .flat_map(|(para, p)| hits(&p.text, f).into_iter().map(move |range| Found { para, range }))
            .collect()
    }

    /// Select the next (or previous) match after the cursor, going round. Returns its index and the count.
    pub fn find_next(&mut self, f: &Find, back: bool) -> Option<(usize, usize)> {
        let all = self.find(f);
        let from = if back { self.selection.start() } else { self.selection.end() };
        let i = if back {
            all.iter().rposition(|h| Pos::new(h.para, h.range.end) <= from).unwrap_or(all.len().checked_sub(1)?)
        } else {
            all.iter().position(|h| Pos::new(h.para, h.range.start) >= from).unwrap_or(0)
        };
        let h = all.get(i)?;
        self.select(Selection { anchor: Pos::new(h.para, h.range.start), head: Pos::new(h.para, h.range.end) });
        Some((i, all.len()))
    }

    /// Replace the selected match, then select the next one.
    pub fn replace_one(&mut self, f: &Find, with: &str) -> bool {
        let (a, b) = (self.selection.start(), self.selection.end());
        let on = a.para == b.para && self.find(f).contains(&Found { para: a.para, range: a.at..b.at });
        if on {
            let mut p = (**self.para()).clone();
            p.replace(a.at..b.at, with);
            self.put("Replace", a.para, 1, vec![Arc::new(p)], Pos::new(a.para, a.at + with.len()), false);
        }
        self.find_next(f, false);
        on
    }

    /// Replace every match as one Undo step. Returns how many.
    pub fn replace_all(&mut self, f: &Find, with: &str) -> usize {
        self.replace_where("Replace all", |p| f.element.is_none_or(|e| e == p.element), f, with)
    }

    /// Rename a character everywhere: Character lines, and the name in Action and Dialogue. Returns how many places.
    pub fn rename_character(&mut self, old: &str, new: &str) -> usize {
        let f = Find { text: old.trim().to_owned(), whole_words: true, ..Default::default() };
        self.replace_where("Rename character", |_| true, &f, new.trim())
    }

    fn replace_where(
        &mut self,
        label: &str,
        keep: impl Fn(&sa_model::Paragraph) -> bool,
        f: &Find,
        with: &str,
    ) -> usize {
        if self.read_only {
            return 0;
        }
        let (mut changes, mut n) = (Vec::new(), 0);
        for (i, p) in self.paras().iter().enumerate() {
            let found = if keep(p) { hits(&p.text, f) } else { Vec::new() };
            if found.is_empty() {
                continue;
            }
            n += found.len();
            let mut q = (**p).clone();
            for r in found.into_iter().rev() {
                // "PAK MAN" in capitals stays in capitals
                let loud = !f.match_case && p.text[r.clone()] == *caps(&f.text) && *caps(&f.text) != f.text;
                q.replace(r, &if loud { caps(with).into_owned() } else { with.to_owned() });
            }
            changes.push(Change::Paras(Splice { at: i, removed: vec![p.clone()], inserted: vec![Arc::new(q)] }));
        }
        if n > 0 {
            self.commit(label, changes, self.selection, false);
        }
        n
    }
}
