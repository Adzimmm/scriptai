//! Pages are filled one after the other. What is on a page follows only from its [`Start`] and the paragraphs from
//! there on, up to [`Sheet::reach`]. That is what lets [`Engine::splice`] begin late and stop early and still give
//! the same pages as a full layout.

use crate::{COLS, LINES, Layout, Line, LineKind, Page, breaks, rule};
use sa_model::{Element, Para, caps};
use std::ops::Range;

/// A sentence end is preferred for a split only this near to the foot of the page: a bigger gap looks like a mistake.
const SENTENCE_BACK: usize = 4;

type Wrap = Vec<(usize, usize)>;

/// Keeps the pages of one script up to date.
#[derive(Clone, Debug)]
pub struct Engine {
    layout: Layout,
    /// The lines of each paragraph.
    wraps: Vec<Wrap>,
    /// One for each page.
    sheets: Vec<Sheet>,
}

/// Where a page begins, and all it needs to know of the pages before it.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
struct Start {
    para: usize,
    /// Which line of the paragraph.
    line: usize,
    /// Who is speaking, when the page begins inside a speech.
    cue: Option<Box<str>>,
    /// Has a "NAME (CONT'D)" line.
    contd: bool,
}

#[derive(Clone, Debug)]
struct Sheet {
    start: Start,
    /// The last paragraph that was looked at to fill the page (the number of paragraphs: the script's end was).
    reach: usize,
}

struct Filled {
    lines: Vec<Line>,
    reach: usize,
    next: Option<Start>,
}

/// A place where the page can end: before line `line` of paragraph `para`.
#[derive(Clone, Copy)]
struct Cut {
    /// How many of the page's lines stay.
    keep: usize,
    row: u16,
    para: usize,
    line: usize,
    /// Splits a speech, so it needs "(MORE)" and "(CONT'D)".
    marks: bool,
}

impl Engine {
    pub fn new(paras: &[Para]) -> Self {
        let mut e = Engine {
            layout: Layout { pages: Vec::new(), starts: vec![(0, 0); paras.len()] },
            wraps: paras.iter().map(wrap).collect(),
            sheets: Vec::new(),
        };
        let mut next = Some(Start::default());
        while let Some(start) = next {
            let f = fill(paras, &e.wraps, &start);
            e.layout.pages.push(Page { label: label(e.layout.pages.len()), lines: f.lines });
            e.sheets.push(Sheet { start, reach: f.reach });
            next = f.next;
        }
        e.index(0..e.layout.pages.len());
        e
    }

    pub fn layout(&self) -> &Layout {
        &self.layout
    }

    /// `removed` paragraphs at `at` were replaced by `inserted` new ones; `paras` is the script now. Lays out only what
    /// can have changed and returns the pages that did: a page outside the range is equal to the old page with the same
    /// index and shows the same text. The number of pages can change too (an empty range at the end: pages were only
    /// taken away).
    pub fn splice(&mut self, paras: &[Para], at: usize, removed: usize, inserted: usize) -> Range<usize> {
        let old_len = self.wraps.len();
        if at + removed > old_len || old_len - removed + inserted != paras.len() {
            debug_assert!(false, "the splice does not fit the script");
            *self = Engine::new(paras);
            return 0..self.layout.pages.len();
        }
        self.wraps.splice(at..at + removed, paras[at..at + inserted].iter().map(wrap));
        self.layout.starts.splice(at..at + removed, std::iter::repeat_n((0, 0), inserted));

        let old_count = self.sheets.len();
        let first = self.sheets.iter().position(|s| s.reach >= at).unwrap_or(0);
        let (mut pages, mut sheets) = (Vec::new(), Vec::new());
        // the old page that is the same as the next new one: from there on nothing changes
        let mut same = first;
        let mut start = self.sheets[first].start.clone();
        loop {
            let f = fill(paras, &self.wraps, &start);
            pages.push(Page { label: label(first + pages.len()), lines: f.lines });
            sheets.push(Sheet { start, reach: f.reach });
            let Some(next) = f.next else {
                same = old_count;
                break;
            };
            start = next;
            if start.para >= at + inserted {
                let was = (start.para - inserted + removed, start.line);
                while same < old_count && (self.sheets[same].start.para, self.sheets[same].start.line) < was {
                    same += 1;
                }
                if self.sheets.get(same).is_some_and(|s| {
                    (s.start.para, s.start.line) == was && s.start.cue == start.cue && s.start.contd == start.contd
                }) {
                    break;
                }
            }
        }

        let end = first + pages.len();
        self.sheets.splice(first..same, sheets);
        let old: Vec<Page> = self.layout.pages.splice(first..same, pages).collect();
        self.index(first..end);
        let moved = removed != inserted || end != same;
        if moved {
            for (i, (page, sheet)) in self.layout.pages.iter_mut().zip(&mut self.sheets).enumerate().skip(end) {
                if end != same {
                    page.label = label(i);
                }
                sheet.reach = sheet.reach - removed + inserted;
                sheet.start.para = sheet.start.para - removed + inserted;
                for l in &mut page.lines {
                    l.para = l.para - removed + inserted;
                }
            }
            self.index(end..self.layout.pages.len());
        }

        let now = &self.layout.pages;
        let (mut lo, mut hi) = (first, if moved { now.len() } else { end });
        while lo < end
            && old.get(lo - first).is_some_and(|p| *p == now[lo])
            && now[lo].lines.last().is_some_and(|l| l.para < at)
        {
            lo += 1;
        }
        while !moved && hi > lo && old[hi - 1 - first] == now[hi - 1] && now[hi - 1].lines[0].para >= at + inserted {
            hi -= 1;
        }
        lo..hi
    }

    /// Note where the paragraphs on these pages start.
    fn index(&mut self, pages: Range<usize>) {
        for pg in pages {
            for (n, l) in self.layout.pages[pg].lines.iter().enumerate() {
                if l.kind == LineKind::Text && l.start == 0 {
                    self.layout.starts[l.para] = (pg as u32, n as u32);
                }
            }
        }
    }
}

fn label(page: usize) -> String {
    (page + 1).to_string()
}

fn wrap(p: &Para) -> Wrap {
    breaks(&p.text, rule(p.element).width as usize)
}

/// Fill one page. It always takes at least one line of text, so the pages come to an end.
fn fill(paras: &[Para], wraps: &[Wrap], from: &Start) -> Filled {
    let mut lines: Vec<Line> = Vec::with_capacity(LINES as usize);
    let mut row = 0;
    let mut cue = from.cue.as_deref();
    if let (true, Some(name)) = (from.contd, cue) {
        let at = wraps[from.para][from.line].0;
        lines.push(made(0, from.para, at, LineKind::Contd, format!("{name} (CONT'D)")));
        row = 1;
    }
    let head = lines.len();
    // the last place that keeps the rules, the last such place at the end of a sentence, and the last place at all
    let (mut good, mut sentence, mut any) = (None::<Cut>, None::<Cut>, None::<Cut>);
    let mut full = None;

    'fill: for (i, p) in paras.iter().enumerate().skip(from.para) {
        let r = rule(p.element);
        let first = if i == from.para { from.line } else { 0 };
        if first == 0 {
            cue = match p.element {
                Element::Character => Some(name(&p.text)).filter(|n| !n.is_empty()),
                e if e.is_speech() => cue,
                _ => None,
            };
        }
        for (k, &(start, end)) in wraps[i].iter().enumerate().skip(first) {
            if lines.len() > head {
                let marks = cue.is_some()
                    && p.element != Element::Character
                    && (k > 0 || paras[i - 1].element != Element::Character);
                if row + u16::from(marks) <= LINES {
                    let cut = Cut { keep: lines.len(), row, para: i, line: k, marks };
                    any = Some(cut);
                    let ok = if k == 0 {
                        may_part(paras[i - 1].element, p.element)
                    } else {
                        may_split(p.element) && k - first >= 2 && wraps[i].len() - k >= 2
                    };
                    if ok {
                        good = any;
                        if k > 0 && p.element != Element::Dialogue && ends_sentence(&p.text[..start]) {
                            sentence = any;
                        }
                    }
                }
            }
            if k == 0 && row > 0 {
                row += r.before;
            }
            if row >= LINES {
                full = Some(i);
                break 'fill;
            }
            let col = if r.right {
                let len = p.text[start..end].trim_end().chars().count();
                COLS.saturating_sub(u16::try_from(len).unwrap_or(COLS))
            } else {
                r.left
            };
            lines.push(Line { row, col, para: i, start, end, kind: LineKind::Text, made: None });
            row += 1;
        }
    }

    let (Some(reach), Some(mut cut)) = (full, good.or(any)) else {
        return Filled { lines, reach: paras.len(), next: None };
    };
    if let Some(s) = sentence
        && s.para == cut.para
        && cut.line > 0
        && cut.line - s.line <= SENTENCE_BACK
    {
        cut = s;
    }
    lines.truncate(cut.keep);
    if cut.marks {
        // it belongs to the paragraph that is split; between two paragraphs, to the upper one
        let (para, at) = if cut.line > 0 {
            (cut.para, wraps[cut.para][cut.line].0)
        } else {
            (cut.para - 1, paras[cut.para - 1].text.len())
        };
        lines.push(made(cut.row, para, at, LineKind::More, "(MORE)".into()));
    }
    let cue = cue_at(paras, from, cut).map(shown_name);
    Filled { lines, reach, next: Some(Start { para: cut.para, line: cut.line, cue, contd: cut.marks }) }
}

fn made(row: u16, para: usize, at: usize, kind: LineKind, text: String) -> Line {
    let col = rule(Element::Character).left;
    Line { row, col, para, start: at, end: at, kind, made: Some(text.into()) }
}

/// May a page end between these two paragraphs?
fn may_part(above: Element, below: Element) -> bool {
    use Element::{Character, Parenthetical, SceneHeading, Shot, Transition};
    !matches!(above, SceneHeading | Shot | Character | Parenthetical) && below != Transition
}

fn may_split(e: Element) -> bool {
    matches!(e, Element::Action | Element::OnScreenText | Element::General | Element::Dialogue)
}

fn ends_sentence(text: &str) -> bool {
    text.trim_end().trim_end_matches(['"', '\'', '”', '’', ')']).ends_with(['.', '?', '!', '…'])
}

/// Who is speaking where the page ends.
fn cue_at<'a>(paras: &'a [Para], from: &'a Start, cut: Cut) -> Option<&'a str> {
    if cut.line == 0 && paras[cut.para].element == Element::Character {
        return None;
    }
    let from_line = |i: usize| if i == from.para { from.line } else { 0 };
    for i in (from.para..=cut.para).rev() {
        match paras[i].element {
            Element::Character if from_line(i) == 0 => return Some(name(&paras[i].text)).filter(|n| !n.is_empty()),
            e if e.is_speech() => {}
            _ => return None,
        }
    }
    from.cue.as_deref()
}

/// The name in a Character line, without "(V.O.)" or a "(CONT'D)" the writer typed.
fn name(text: &str) -> &str {
    text.trim_start().split(['(', '\n']).next().unwrap_or("").trim().trim_end_matches('^').trim_end()
}

/// In capitals, and short enough for "NAME (CONT'D)" to stay on one line.
fn shown_name(name: &str) -> Box<str> {
    let room = rule(Element::Character).width as usize - " (CONT'D)".len();
    let name = caps(name);
    match name.char_indices().nth(room) {
        Some(_) => name.chars().take(room - 1).chain(['…']).collect::<String>().into(),
        None => name.into(),
    }
}
