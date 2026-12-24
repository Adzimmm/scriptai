//! The AI's lines against the original, word by word. Capitals and punctuation are not counted.

use sa_model::{Element, caps};
use std::ops::Range;

pub type Parts = Vec<(Element, String)>;

#[derive(Clone, Debug, PartialEq)]
struct Word {
    part: usize,
    at: Range<usize>,
    key: String,
}

fn words(parts: &[(Element, String)]) -> Vec<Word> {
    let mut out = Vec::new();
    for (part, (_, t)) in parts.iter().enumerate() {
        let gap = |c: char| c.is_whitespace() || matches!(c, '-' | '–' | '—' | '/');
        let mut start = 0;
        for piece in t.split_inclusive(gap) {
            let end = start + piece.len();
            let word = piece.trim_end_matches(gap);
            let key: String = word.chars().filter(|c| c.is_alphanumeric()).flat_map(char::to_lowercase).collect();
            if !key.is_empty() {
                out.push(Word { part, at: start..start + word.len(), key });
            }
            start = end;
        }
    }
    out
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Op {
    Same(usize, usize),
    Lost(usize),
    Added(usize),
}

/// The longest run of words both have, in order.
fn compare(a: &[Word], b: &[Word]) -> Vec<Op> {
    let head = a.iter().zip(b).take_while(|(x, y)| x.key == y.key).count();
    let tail = a[head..].iter().rev().zip(b[head..].iter().rev()).take_while(|(x, y)| x.key == y.key).count();
    let (n, m) = (a.len() - head - tail, b.len() - head - tail);
    let mut ops: Vec<Op> = (0..head).map(|i| Op::Same(i, i)).collect();
    // a line of thousands of words is not worth the table
    if n * m > 4_000_000 {
        ops.extend((head..head + n).map(Op::Lost));
        ops.extend((head..head + m).map(Op::Added));
    } else {
        let mut t = vec![0u32; (n + 1) * (m + 1)];
        let w = m + 1;
        for i in (0..n).rev() {
            for j in (0..m).rev() {
                t[i * w + j] = if a[head + i].key == b[head + j].key {
                    t[(i + 1) * w + j + 1] + 1
                } else {
                    t[(i + 1) * w + j].max(t[i * w + j + 1])
                };
            }
        }
        let (mut i, mut j) = (0, 0);
        while i < n || j < m {
            if i < n && j < m && a[head + i].key == b[head + j].key {
                ops.push(Op::Same(head + i, head + j));
                (i, j) = (i + 1, j + 1);
            } else if j == m || (i < n && t[(i + 1) * w + j] >= t[i * w + j + 1]) {
                ops.push(Op::Lost(head + i));
                i += 1;
            } else {
                ops.push(Op::Added(head + j));
                j += 1;
            }
        }
    }
    ops.extend((0..tail).map(|i| Op::Same(head + n + i, head + m + i)));
    ops
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tone {
    /// New, or written another way (a capital, a full stop).
    New,
    Gone,
}

/// One paragraph as it is drawn.
#[derive(Clone, Debug, PartialEq)]
pub struct Shown {
    pub element: Element,
    pub text: String,
    pub marks: Vec<(Range<usize>, Tone)>,
}

/// A word the AI left out or put in.
#[derive(Clone, Debug, PartialEq)]
pub struct Change {
    pub word: String,
    pub added: bool,
    op: usize,
}

/// The AI's reading of one line.
#[derive(Clone, Debug, PartialEq)]
pub struct Cleaned {
    old: Parts,
    pub parts: Parts,
    a: Vec<Word>,
    b: Vec<Word>,
    ops: Vec<Op>,
}

impl Cleaned {
    pub fn new(old: Parts, parts: Parts) -> Cleaned {
        let (a, b) = (words(&old), words(&parts));
        let ops = compare(&a, &b);
        Cleaned { old, parts, a, b, ops }
    }

    fn old(&self, i: usize) -> &str {
        &self.old[self.a[i].part].1[self.a[i].at.clone()]
    }
    fn new_word(&self, i: usize) -> &str {
        &self.parts[self.b[i].part].1[self.b[i].at.clone()]
    }

    pub fn changes(&self) -> Vec<Change> {
        let bare = |w: &str| w.trim_matches(|c: char| !c.is_alphanumeric() && c != '.').to_owned();
        let of = |(op, o): (usize, &Op)| match *o {
            Op::Same(..) => None,
            Op::Lost(i) => Some(Change { word: bare(self.old(i)), added: false, op }),
            Op::Added(i) => Some(Change { word: bare(self.new_word(i)), added: true, op }),
        };
        self.ops.iter().enumerate().filter_map(of).collect()
    }

    /// Take one change back: the lost word returns to its place, the added one goes.
    pub fn undo(&mut self, c: &Change) {
        match self.ops.get(c.op) {
            Some(&Op::Lost(i)) => {
                let word = self.old(i).to_owned();
                let before = self.ops[..c.op].iter().rev().find_map(|o| match o {
                    Op::Same(_, j) | Op::Added(j) => Some(*j),
                    Op::Lost(_) => None,
                });
                match before {
                    Some(j) => {
                        let w = &self.b[j];
                        self.parts[w.part].1.insert_str(w.at.end, &format!(" {word}"));
                    }
                    None => self.parts[0].1.insert_str(0, &format!("{word} ")),
                }
            }
            Some(&Op::Added(i)) => {
                let w = self.b[i].clone();
                let t = &mut self.parts[w.part].1;
                let after = t[w.at.end..].len() - t[w.at.end..].trim_start().len();
                t.replace_range(w.at.start..w.at.end + after, "");
                t.truncate(t.trim_end().len());
                if t.is_empty() && self.parts.len() > 1 {
                    self.parts.remove(w.part);
                }
            }
            _ => return,
        }
        *self = Cleaned::new(std::mem::take(&mut self.old), std::mem::take(&mut self.parts));
    }

    pub fn shown(&self) -> Vec<Shown> {
        let mut out: Vec<Shown> =
            self.parts.iter().map(|(e, _)| Shown { element: *e, text: String::new(), marks: Vec::new() }).collect();
        // how much of each part is written so far
        let mut done = vec![0; self.parts.len()];
        let mut part = 0;
        for o in &self.ops {
            match *o {
                Op::Lost(i) => {
                    let s = &mut out[part];
                    if !s.text.is_empty() && !s.text.ends_with(' ') {
                        s.text.push(' ');
                    }
                    s.put(self.old(i), Some(Tone::Gone));
                }
                Op::Same(_, j) | Op::Added(j) => {
                    let w = &self.b[j];
                    part = w.part;
                    let (s, t) = (&mut out[part], &self.parts[part].1);
                    let gap = &t[done[part]..w.at.start];
                    let after_gone = s.marks.last().is_some_and(|m| m.1 == Tone::Gone && m.0.end == s.text.len());
                    if gap.is_empty() && after_gone {
                        s.text.push(' ');
                    }
                    s.put(gap, None);
                    let same = matches!(*o, Op::Same(i, _) if s.same(self.old(i), self.new_word(j)));
                    s.put(self.new_word(j), (!same).then_some(Tone::New));
                    done[part] = w.at.end;
                }
            }
        }
        for ((s, t), n) in out.iter_mut().zip(&self.parts).zip(done) {
            s.put(&t.1[n..], None);
        }
        out
    }
}

impl Shown {
    pub fn plain(element: Element, text: &str) -> Shown {
        let mut s = Shown { element, text: String::new(), marks: Vec::new() };
        s.put(text, None);
        s
    }
    fn put(&mut self, t: &str, tone: Option<Tone>) {
        let start = self.text.len();
        if self.element.is_caps() {
            self.text.push_str(&caps(t))
        } else {
            self.text.push_str(t)
        }
        if let Some(tone) = tone {
            self.marks.push((start..self.text.len(), tone));
        }
    }
    /// Would they look the same on the page?
    fn same(&self, a: &str, b: &str) -> bool {
        if self.element.is_caps() { caps(a) == caps(b) } else { a == b }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use Element::*;

    fn cleaned(old: &str, new: &[(Element, &str)]) -> Cleaned {
        Cleaned::new(vec![(Action, old.into())], new.iter().map(|(e, t)| (*e, t.to_string())).collect())
    }
    fn changes(c: &Cleaned) -> Vec<(String, bool)> {
        c.changes().into_iter().map(|c| (c.word, c.added)).collect()
    }

    #[test]
    fn capitals_and_punctuation_are_not_counted_but_shown() {
        let c = cleaned("rain hammers the windows", &[(Action, "Rain hammers the windows.")]);
        assert_eq!(changes(&c), []);
        let s = &c.shown()[0];
        assert_eq!(s.text, "Rain hammers the windows.");
        assert_eq!(s.marks, [(0..4, Tone::New), (17..25, Tone::New)]);
    }

    #[test]
    fn a_lost_word_is_named_and_can_be_kept() {
        let mut c = cleaned("pak man pours oil into an old lantern", &[(Action, "Pak Man pours oil into an lantern.")]);
        assert_eq!(changes(&c), [("old".into(), false)]);
        assert_eq!(c.shown()[0].text, "Pak Man pours oil into an old lantern.");
        c.undo(&c.changes()[0].clone());
        assert_eq!(c.parts[0].1, "Pak Man pours oil into an old lantern.");
        assert_eq!(changes(&c), []);
    }

    #[test]
    fn an_added_word_can_be_left_out() {
        let mut c = cleaned("jetty dawn", &[(SceneHeading, "ext. jetty - dawn")]);
        assert_eq!(changes(&c), [("ext.".into(), true)]);
        assert_eq!(c.shown()[0].text, "EXT. JETTY - DAWN");
        // only what is new on the page is green
        assert_eq!(c.shown()[0].marks, [(0..4, Tone::New)]);
        c.undo(&c.changes()[0].clone());
        assert_eq!(c.parts[0].1, "jetty - dawn");
    }

    #[test]
    fn a_line_cut_in_two_loses_nothing() {
        let c = cleaned("The phone rings. ZUL", &[(Action, "The phone rings."), (Character, "ZUL")]);
        assert_eq!(changes(&c), []);
        assert_eq!(c.shown().iter().map(|s| s.text.as_str()).collect::<Vec<_>>(), ["The phone rings.", "ZUL"]);
        assert!(c.shown().iter().all(|s| s.marks.is_empty()));
    }

    #[test]
    fn first_and_last_words_and_odd_letters() {
        let mut c = cleaned("eh kak’é 😀 tak", &[(Dialogue, "Kak’é 😀")]);
        assert_eq!(changes(&c), [("eh".into(), false), ("tak".into(), false)]);
        assert_eq!(c.shown()[0].text, "eh Kak’é tak 😀");
        c.undo(&c.changes()[0].clone());
        c.undo(&c.changes()[0].clone());
        assert_eq!((c.parts[0].1.as_str(), changes(&c).len()), ("eh Kak’é tak 😀", 0));
        let mut c = cleaned("a", &[(Action, "a"), (Character, "ZUL")]);
        c.undo(&c.changes()[0].clone());
        assert_eq!(c.parts.len(), 1);
        assert_eq!(cleaned("", &[(Action, "")]).shown()[0].text, "");
    }
}
