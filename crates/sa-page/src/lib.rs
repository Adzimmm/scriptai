//! The page engine: from paragraphs to pages of 54 lines.
//!
//! Everything is on a grid. Courier 12 pt is 10 letters an inch and 6 lines an inch, so a place on the page is a row
//! (0 is the first line under the top margin) and a column (0 is the Action margin, 1.5 inches from the paper's left
//! edge). The screen and the PDF draw the same [`Layout`].

use sa_model::{Element, Para, Pos};
use std::ops::Range;

/// Lines of text on a page, on A4 as on US Letter, so page numbers stay close when files change hands.
pub const LINES: u16 = 54;
/// Columns of the widest Elements (Action, Scene Heading): 6 inches.
pub const COLS: u16 = 60;
/// Column 0 in inches from the left edge of the paper; row 0 in inches from the top edge.
pub const LEFT_IN: f32 = 1.5;
pub const TOP_IN: f32 = 1.0;

/// How an Element sits on the grid.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Rule {
    /// First column.
    pub left: u16,
    /// Letters on a line.
    pub width: u16,
    /// Empty lines before it (none at the top of a page).
    pub before: u16,
    /// Pushed to the right edge (column 60).
    pub right: bool,
}

pub const fn rule(e: Element) -> Rule {
    let (left, width, before, right) = match e {
        Element::SceneHeading => (0, 60, 2, false),
        Element::Action | Element::Shot | Element::OnScreenText | Element::General => (0, 60, 1, false),
        Element::Character => (20, 37, 1, false),
        Element::Parenthetical => (15, 25, 0, false),
        Element::Dialogue => (10, 35, 0, false),
        Element::Transition => (40, 20, 1, true),
    };
    Rule { left, width, before, right }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum LineKind {
    /// The script's own text: `paras[para].shown()[start..end]`.
    Text,
    /// Made by the app: "(MORE)" under a speech that goes on overleaf. Not script text.
    More,
    /// Made by the app: "AINA (CONT'D)" at the top of the next page. The text is in [`Line::made`].
    Contd,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Line {
    /// 0 to 53.
    pub row: u16,
    /// The column of the first letter (right-aligned lines are already pushed over).
    pub col: u16,
    /// Index of the paragraph it belongs to.
    pub para: usize,
    /// Bytes of the paragraph's text. A soft break's space belongs to the line before it, so the lines of a paragraph
    /// cover its text with no gap. An empty paragraph has one line, 0..0.
    pub start: usize,
    pub end: usize,
    pub kind: LineKind,
    /// The text of a line made by the app.
    pub made: Option<Box<str>>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Page {
    /// "1", "2", and later "12A".
    pub label: String,
    pub lines: Vec<Line>,
}

/// Where a cursor position is drawn.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Place {
    pub page: usize,
    /// Index into the page's `lines`.
    pub line: usize,
    pub row: u16,
    pub col: u16,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Layout {
    /// Never empty.
    pub pages: Vec<Page>,
    /// For each paragraph: the page and the line index of its first line.
    pub starts: Vec<(u32, u32)>,
}

impl Layout {
    /// Where a position is. At a soft break the position belongs to the start of the lower line.
    pub fn place(&self, paras: &[Para], pos: Pos) -> Place {
        let Some(&(page, line)) = self.starts.get(pos.para) else { return Place::default() };
        let (mut pg, mut ln) = (page as usize, line as usize);
        let mut best = (pg, ln);
        'walk: while let Some(p) = self.pages.get(pg) {
            while let Some(l) = p.lines.get(ln) {
                if l.kind == LineKind::Text {
                    if l.para != pos.para {
                        break 'walk;
                    }
                    if l.start <= pos.at {
                        best = (pg, ln);
                    }
                    if pos.at < l.end {
                        break 'walk;
                    }
                }
                ln += 1;
            }
            (pg, ln) = (pg + 1, 0);
        }
        let l = &self.pages[best.0].lines[best.1];
        let text = paras.get(pos.para).map_or("", |p| p.text.as_str());
        let upto = pos.at.clamp(l.start, text.len().max(l.start));
        let col = l.col + text.get(l.start..upto).map_or(0, |s| s.chars().count() as u16);
        Place { page: best.0, line: best.1, row: l.row, col }
    }

    /// The position nearest to a point of the grid (rows and columns may be outside the text).
    pub fn hit(&self, paras: &[Para], page: usize, row: f32, col: f32) -> Pos {
        let page = &self.pages[page.min(self.pages.len() - 1)];
        let Some(l) = page
            .lines
            .iter()
            .filter(|l| l.kind == LineKind::Text)
            .min_by(|a, b| (f32::from(a.row) + 0.5 - row).abs().total_cmp(&(f32::from(b.row) + 0.5 - row).abs()))
        else {
            return Pos::default();
        };
        let text = &paras[l.para].text[l.start..l.end];
        let want = (col - f32::from(l.col)).round().max(0.0) as usize;
        // a wrapped line's last space is not a place of its own: the cursor would jump to the next line
        let wrapped = l.end < paras[l.para].text.len();
        let n = text.chars().count().saturating_sub(usize::from(wrapped && text.ends_with(' ')));
        let at = text.char_indices().nth(want.min(n)).map_or(text.len(), |(i, _)| i);
        Pos::new(l.para, l.start + at)
    }

    /// The page a paragraph starts on.
    pub fn page_of(&self, para: usize) -> usize {
        self.starts.get(para).map_or(0, |s| s.0 as usize)
    }

    /// A scene's length in eighths of a page, at least 1.
    pub fn eighths(&self, paras: Range<usize>) -> u32 {
        let row = |para: usize| -> Option<u32> {
            let &(p, l) = self.starts.get(para)?;
            Some(p * u32::from(LINES) + u32::from(self.pages[p as usize].lines[l as usize].row))
        };
        let from = row(paras.start).unwrap_or(0);
        let to = row(paras.end).unwrap_or_else(|| {
            let last = self.pages.len() - 1;
            let used = self.pages[last].lines.last().map_or(0, |l| u32::from(l.row) + 1);
            last as u32 * u32::from(LINES) + used
        });
        ((to.saturating_sub(from) * 8 + u32::from(LINES) / 2) / u32::from(LINES)).max(1)
    }
}

/// "5 2/8", "3/8", "4": how a scene's length is written.
pub fn eighths_text(e: u32) -> String {
    match (e / 8, e % 8) {
        (0, r) => format!("{r}/8"),
        (w, 0) => w.to_string(),
        (w, r) => format!("{w} {r}/8"),
    }
}

/// Keeps the pages of one script up to date.
#[derive(Clone, Debug)]
pub struct Engine {
    layout: Layout,
}

impl Engine {
    pub fn new(paras: &[Para]) -> Self {
        Engine { layout: whole(paras) }
    }

    pub fn layout(&self) -> &Layout {
        &self.layout
    }

    /// `removed` paragraphs at `at` were replaced by `inserted` new ones; `paras` is the script now. Lays out only what
    /// can have changed and returns the pages that did.
    pub fn splice(&mut self, paras: &[Para], at: usize, removed: usize, inserted: usize) -> Range<usize> {
        let _ = (at, removed, inserted);
        self.layout = whole(paras);
        0..self.layout.pages.len()
    }
}

/// STUB: lines only, no (MORE)/(CONT'D) or keep-together rules yet.
fn whole(paras: &[Para]) -> Layout {
    let mut pages = vec![Page { label: "1".into(), lines: Vec::new() }];
    let mut starts = Vec::with_capacity(paras.len());
    let mut row = 0u16;
    for (i, p) in paras.iter().enumerate() {
        let r = rule(p.element);
        if row > 0 {
            row += r.before;
        }
        for (n, (start, end)) in breaks(&p.text, r.width as usize).into_iter().enumerate() {
            if row >= LINES {
                pages.push(Page { label: (pages.len() + 1).to_string(), lines: Vec::new() });
                row = 0;
            }
            let pg = pages.len() - 1;
            if n == 0 {
                starts.push((pg as u32, pages[pg].lines.len() as u32));
            }
            let len = p.text[start..end].trim_end().chars().count() as u16;
            let col = if r.right { COLS.saturating_sub(len) } else { r.left };
            pages[pg].lines.push(Line { row, col, para: i, start, end, kind: LineKind::Text, made: None });
            row += 1;
        }
    }
    Layout { pages, starts }
}

/// The lines of a text, `width` letters at most: byte ranges that cover it with no gap.
pub fn breaks(text: &str, width: usize) -> Vec<(usize, usize)> {
    let mut out = Vec::new();
    let (mut start, mut n, mut space) = (0usize, 0usize, None::<usize>);
    for (i, c) in text.char_indices() {
        if n >= width && c != ' ' {
            let cut = space.filter(|s| *s > start).unwrap_or(i);
            out.push((start, cut));
            n = text[cut..i].chars().count();
            (start, space) = (cut, None);
        }
        n += 1;
        if c == ' ' {
            space = Some(i + 1);
        }
    }
    out.push((start, text.len()));
    out
}
