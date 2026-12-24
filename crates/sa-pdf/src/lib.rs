//! The script as a PDF: the same [`sa_page::Layout`] the screen shows, in Courier Prime.

mod font;

use font::{BOLD, Face, ITALIC, Step, invisible, is_combining, plain};
use pdf_writer::{Content, Date, Filter, Finish, Name, Pdf, Rect, Ref, Str, TextStr};
use sa_model::{Element, Paper, Paragraph, Project, Style, caps};
use sa_page::{LEFT_IN, Layout, LineKind, TOP_IN};
use std::collections::BTreeSet;
use std::ops::Range;
use std::time::{SystemTime, UNIX_EPOCH};

#[derive(Debug, thiserror::Error)]
pub enum PdfError {
    #[error("The PDF could not be made: {0}")]
    Font(String),
}

#[derive(Clone, Debug)]
pub struct PdfOptions {
    pub title_page: bool,
    pub scene_numbers: bool,
    /// Pages to include (indexes into the layout). None = all.
    pub pages: Option<Range<usize>>,
    /// A name printed large and light across every page.
    pub watermark: Option<String>,
}

impl Default for PdfOptions {
    fn default() -> Self {
        PdfOptions { title_page: true, scene_numbers: true, pages: None, watermark: None }
    }
}

const INCH: f32 = 72.0;
const SIZE: f32 = 12.0;
/// Ten letters an inch, six lines an inch.
const CELL: f32 = 7.2;
const ROW: f32 = 12.0;
/// From the top of a row down to its baseline.
const BASE: f32 = 9.0;

/// Text or a thin rule, in PDF points from the bottom left corner.
enum Op {
    Text {
        face: usize,
        x: f32,
        y: f32,
        glyphs: Vec<u8>,
    },
    Rule(Rect),
    /// The watermark: letters as shapes, so it is not read or copied as part of the script.
    Shape {
        matrix: [f32; 6],
        steps: Vec<Step>,
    },
}

struct Sheet {
    ops: Vec<Op>,
}

struct Draw {
    faces: [Face; 4],
    height: f32,
}

impl Draw {
    fn text(&mut self, s: &mut Sheet, face: usize, x: f32, y: f32, text: &str) {
        let glyphs = self.faces[face].encode(text);
        s.ops.push(Op::Text { face, x, y, glyphs });
    }

    /// Letters on the grid: one cell each, `x` being the first cell and `y` the baseline.
    fn run(&mut self, s: &mut Sheet, style: Style, x: f32, y: f32, text: &str) {
        let face = usize::from(style.has(Style::BOLD)) * BOLD + usize::from(style.has(Style::ITALIC)) * ITALIC;
        let mut buf = String::new();
        let (mut cell, mut from) = (0usize, 0usize);
        for c in text.chars() {
            if is_combining(c) && self.faces[face].has(c) {
                // the engine gave the mark a cell of its own; draw it over its letter and leave that cell empty
                self.text(s, face, x + from as f32 * CELL, y, &buf);
                self.text(s, face, x + cell.saturating_sub(1) as f32 * CELL, y, &c.to_string());
                buf.clear();
                cell += 1;
                from = cell;
                continue;
            }
            buf.push(if invisible(c) { ' ' } else { plain(c) });
            cell += 1;
        }
        if !buf.is_empty() {
            self.text(s, face, x + from as f32 * CELL, y, &buf);
        }
        let inked = text.trim_end().chars().count() as f32 * CELL;
        if inked > 0.0 {
            for (on, dy) in [(Style::UNDERLINE, -2.0), (Style::STRIKE, 3.0)] {
                if style.has(on) {
                    s.ops.push(Op::Rule(Rect::new(x, y + dy, x + inked, y + dy + 0.6)));
                }
            }
        }
    }

    /// The part `range` of a paragraph, cut where the style changes.
    fn styled(&mut self, s: &mut Sheet, p: &Paragraph, range: Range<usize>, mut x: f32, y: f32) {
        let shown = p.shown();
        let mut at = range.start;
        while at < range.end {
            let style = p.style_at(at);
            let end = shown[at..range.end]
                .char_indices()
                .find(|(i, _)| p.style_at(at + i) != style)
                .map_or(range.end, |(i, _)| at + i);
            let piece = &shown[at..end];
            let style = if p.element == Element::SceneHeading { style.with(Style::BOLD) } else { style };
            self.run(s, style, x, y, piece);
            x += piece.chars().count() as f32 * CELL;
            at = end;
        }
    }

    fn baseline(&self, row: u16) -> f32 {
        self.height - TOP_IN * INCH - f32::from(row) * ROW - BASE
    }

    /// One centred block of the title page; returns the next free row.
    fn centred(&mut self, s: &mut Sheet, width: f32, mut row: u16, style: Style, text: &str) -> u16 {
        for line in text.lines().map(str::trim).filter(|l| !l.is_empty()) {
            for (a, b) in sa_page::breaks(line, 50) {
                let part = line[a..b].trim();
                let x = (width - part.chars().count() as f32 * CELL) / 2.0;
                let y = self.baseline(row);
                self.run(s, style, x, y, part);
                row += 1;
            }
        }
        row
    }

    fn title_page(&mut self, p: &Project, width: f32) -> Sheet {
        let t = &p.side.title_page;
        let mut s = Sheet { ops: Vec::new() };
        // about a third of the way down the paper
        let top = ((self.height * 0.32 - TOP_IN * INCH) / ROW).max(0.0) as u16;
        let mut row = self.centred(&mut s, width, top, Style::BOLD, &caps(&t.title));
        if !t.episode.trim().is_empty() {
            row = self.centred(&mut s, width, row + 1, Style::NONE, &t.episode);
        }
        if !t.writer.trim().is_empty() {
            let gap = if t.episode.trim().is_empty() { 1 } else { 2 };
            row = self.centred(&mut s, width, row + gap, Style::NONE, "written by");
            self.centred(&mut s, width, row + 1, Style::NONE, &t.writer);
        }
        // draft, date, phone: the last one an inch above the bottom edge
        let foot: Vec<&str> =
            [&t.draft, &t.date, &t.phone].into_iter().map(|f| f.trim()).filter(|f| !f.is_empty()).collect();
        for (i, f) in foot.iter().enumerate() {
            let above = (foot.len() - 1 - i) as f32;
            self.run(&mut s, Style::NONE, LEFT_IN * INCH, INCH + above * ROW, f);
        }
        s
    }

    fn page(&mut self, p: &Project, layout: &Layout, index: usize, numbers: &[(usize, String)]) -> Sheet {
        let mut s = Sheet { ops: Vec::new() };
        let page = &layout.pages[index];
        if index > 0 {
            let label = format!("{}.", page.label);
            let x = 7.5 * INCH - label.chars().count() as f32 * CELL;
            self.run(&mut s, Style::NONE, x, self.height - 0.5 * INCH - BASE, &label);
        }
        for l in &page.lines {
            let x = LEFT_IN * INCH + f32::from(l.col) * CELL;
            let y = self.baseline(l.row);
            match l.kind {
                LineKind::Text => {
                    let Some(para) = p.paras.get(l.para) else { continue };
                    if para.element == Element::SceneHeading
                        && l.start == 0
                        && let Ok(n) = numbers.binary_search_by_key(&l.para, |n| n.0)
                    {
                        let number = &numbers[n].1;
                        self.run(&mut s, Style::BOLD, 0.75 * INCH, y, number);
                        self.styled(&mut s, para, l.start..l.end, x, y);
                        self.run(&mut s, Style::BOLD, 7.6 * INCH, y, number);
                    } else if para.text.get(l.start..l.end).is_some() {
                        self.styled(&mut s, para, l.start..l.end, x, y);
                    }
                }
                LineKind::More | LineKind::Contd => {
                    let made = l.made.as_deref().unwrap_or(if l.kind == LineKind::More { "(MORE)" } else { "" });
                    self.run(&mut s, Style::NONE, x, y, made);
                }
            }
        }
        s
    }

    /// Large, light and diagonal. It goes first in the page, so the script is printed over it.
    fn watermark(&mut self, name: &str, width: f32) -> Op {
        let name: String = name.trim().chars().map(plain).collect();
        let angle = (self.height / width).atan();
        let (sin, cos) = angle.sin_cos();
        let n = name.chars().count().max(1) as f32;
        let size = (0.75 * width.hypot(self.height) / (n * 0.6)).min(110.0);
        let (len, mid) = (n * 0.6 * size, size * 0.3);
        let x = width / 2.0 - cos * len / 2.0 + sin * mid;
        let y = self.height / 2.0 - sin * len / 2.0 - cos * mid;
        let steps = self.faces[BOLD].outline(&name, size);
        Op::Shape { matrix: [cos, sin, -sin, cos, x, y], steps }
    }
}

/// Every page worked out, before it becomes a file.
struct Sheets {
    d: Draw,
    sheets: Vec<Sheet>,
    width: f32,
    height: f32,
    /// The script pages drawn, and how many sheets come before them.
    range: Range<usize>,
    first: usize,
}

fn compose(p: &Project, layout: &Layout, o: &PdfOptions) -> Result<Sheets, PdfError> {
    let (width, height) = match p.side.settings.paper {
        Paper::A4 => (595.28, 841.89),
        Paper::Letter => (612.0, 792.0),
    };
    let mut d = Draw { faces: [Face::load(0)?, Face::load(1)?, Face::load(2)?, Face::load(3)?], height };

    let scenes = sa_model::scenes(&p.paras);
    let numbers: Vec<(usize, String)> =
        if o.scene_numbers { scenes.iter().map(|s| (s.paras.start, s.number.clone())).collect() } else { Vec::new() };

    let all = 0..layout.pages.len();
    let range = o.pages.clone().map_or(all.clone(), |r| r.start.min(all.end)..r.end.min(all.end));
    let mut sheets = Vec::new();
    if o.title_page && !p.side.title_page.is_empty() {
        sheets.push(d.title_page(p, width));
    }
    let first = sheets.len();
    for i in range.clone() {
        sheets.push(d.page(p, layout, i, &numbers));
    }
    if sheets.is_empty() {
        sheets.push(Sheet { ops: Vec::new() });
    }
    if let Some(name) = o.watermark.as_deref().filter(|n| !n.trim().is_empty()) {
        for s in &mut sheets {
            s.ops.insert(0, d.watermark(name, width));
        }
    }

    Ok(Sheets { d, sheets, width, height, range, first })
}

/// The paper size comes from the project's settings. Page numbers sit top right ("2."), none on the first page.
pub fn write(p: &Project, layout: &Layout, o: &PdfOptions) -> Result<Vec<u8>, PdfError> {
    let Sheets { d, sheets, width, height, range, first } = compose(p, layout, o)?;
    let scenes = sa_model::scenes(&p.paras);

    let mut next = 1;
    let mut alloc = |n: i32| {
        let id = Ref::new(next);
        next += n;
        id
    };
    let (catalog, tree, info) = (alloc(1), alloc(1), alloc(1));
    // five objects for each face that drew something
    let fonts: Vec<(usize, Ref)> = (0..4).filter(|&i| d.faces[i].used()).map(|i| (i, alloc(5))).collect();
    let page_ids: Vec<(Ref, Ref)> = sheets.iter().map(|_| (alloc(1), alloc(1))).collect();
    let marks: Vec<(String, Ref, f32)> = scenes
        .iter()
        .filter_map(|s| {
            let &(page, line) = layout.starts.get(s.paras.start)?;
            let (page, line) = (page as usize, line as usize);
            if !range.contains(&page) {
                return None;
            }
            let row = layout.pages[page].lines.get(line)?.row;
            let heading = p.paras[s.paras.start].shown();
            let title = format!("{}  {}", s.number, heading.trim());
            let sheet = first + page - range.start;
            Some((title, page_ids[sheet].0, height - TOP_IN * INCH - f32::from(row) * ROW + ROW))
        })
        .collect();
    let outline = alloc(1);
    let items: Vec<Ref> = marks.iter().map(|_| alloc(1)).collect();

    let mut pdf = Pdf::new();
    pdf.set_version(1, 7);
    let mut c = pdf.catalog(catalog);
    c.pages(tree);
    match malay(p) {
        true => c.lang(TextStr("ms")),
        false => c.lang(TextStr("en")),
    };
    if !items.is_empty() {
        c.outlines(outline);
    }
    c.viewer_preferences().display_doc_title(true);
    c.finish();

    pdf.pages(tree).kids(page_ids.iter().map(|p| p.0)).count(page_ids.len() as i32);
    for (sheet, &(page_id, content_id)) in sheets.iter().zip(&page_ids) {
        let mut page = pdf.page(page_id);
        page.parent(tree).media_box(Rect::new(0.0, 0.0, width, height)).contents(content_id);
        let mut res = page.resources();
        let mut dict = res.fonts();
        for &(i, id) in &fonts {
            dict.pair(Name(&[b'F', b'0' + i as u8]), id);
        }
        dict.finish();
        res.finish();
        page.finish();
        let packed = deflate(&content(sheet));
        pdf.stream(content_id, &packed).filter(Filter::FlateDecode);
    }
    for &(i, id) in &fonts {
        d.faces[i].embed(&mut pdf, id)?;
    }

    if let (Some(&first), Some(&last)) = (items.first(), items.last()) {
        pdf.outline(outline).first(first).last(last).count(items.len() as i32);
        for (n, (title, page, top)) in marks.iter().enumerate() {
            let mut item = pdf.outline_item(items[n]);
            item.title(TextStr(title)).parent(outline);
            if n > 0 {
                item.prev(items[n - 1]);
            }
            if let Some(&after) = items.get(n + 1) {
                item.next(after);
            }
            item.dest().page(*page).xyz(0.0, *top, None);
        }
    }

    let now = now();
    let writer = p.side.title_page.writer.trim();
    let mut meta = pdf.document_info(info);
    meta.title(TextStr(p.title())).creator(TextStr("ScriptAI")).producer(TextStr("ScriptAI"));
    meta.creation_date(now).modified_date(now);
    if !writer.is_empty() {
        meta.author(TextStr(writer));
    }
    meta.finish();
    Ok(pdf.finish())
}

fn content(sheet: &Sheet) -> Vec<u8> {
    let mut c = Content::new();
    for op in &sheet.ops {
        match op {
            Op::Text { face, x, y, glyphs } => {
                c.begin_text();
                c.set_font(Name(&[b'F', b'0' + *face as u8]), SIZE);
                c.set_text_matrix([1.0, 0.0, 0.0, 1.0, *x, *y]);
                c.show(Str(glyphs));
                c.end_text();
            }
            Op::Rule(r) => {
                c.rect(r.x1, r.y1, r.x2 - r.x1, r.y2 - r.y1);
                c.fill_nonzero();
            }
            Op::Shape { matrix, steps } => {
                c.save_state();
                c.transform(*matrix);
                c.set_fill_gray(0.87);
                for step in steps {
                    match *step {
                        Step::Move(x, y) => c.move_to(x, y),
                        Step::Line(x, y) => c.line_to(x, y),
                        Step::Curve([a, b, x, y, z, w]) => c.cubic_to(a, b, x, y, z, w),
                        Step::Close => c.close_path(),
                    };
                }
                c.fill_nonzero();
                c.restore_state();
            }
        }
    }
    c.finish().into_vec()
}

pub(crate) fn deflate(data: &[u8]) -> Vec<u8> {
    miniz_oxide::deflate::compress_to_vec_zlib(data, 6)
}

/// Letters in the script or title page that Courier Prime cannot draw, so the writer can be told before exporting.
/// The PDF shows a box in their place.
pub fn missing_letters(project: &Project) -> Vec<char> {
    let Ok(face) = Face::load(0) else { return Vec::new() };
    let t = &project.side.title_page;
    let title = caps(&t.title);
    let fields = [&*title, &t.writer, &t.draft, &t.date, &t.phone, &t.episode];
    let shown: Vec<_> = project.paras.iter().map(|p| p.shown()).collect();
    let set: BTreeSet<char> = fields
        .into_iter()
        .chain(shown.iter().map(|s| &**s))
        .flat_map(str::chars)
        .filter(|&c| !invisible(c) && !face.has(plain(c)))
        .collect();
    set.into_iter().collect()
}

/// Malay or English, for readers that speak the text aloud.
fn malay(p: &Project) -> bool {
    let mut score = 0i32;
    for w in p.paras.iter().flat_map(|p| p.text.split(|c: char| !c.is_alphabetic())) {
        match w.to_ascii_lowercase().as_str() {
            "yang" | "dan" | "tak" | "nak" | "ini" | "itu" | "di" | "dia" | "aku" | "kau" | "ke" => score += 1,
            "the" | "and" | "is" | "to" | "of" | "you" | "she" | "he" | "it" => score -= 1,
            _ => {}
        }
    }
    score > 0
}

/// Now, in UTC.
fn now() -> Date {
    let secs = SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs());
    let (days, time) = (secs / 86_400, secs % 86_400);
    // civil date from a day count (Howard Hinnant's method)
    let z = days + 719_468;
    let (era, doe) = (z / 146_097, z % 146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = doy - (153 * mp + 2) / 5 + 1;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = yoe + era * 400 + u64::from(month <= 2);
    Date::new(year as u16)
        .month(month as u8)
        .day(day as u8)
        .hour((time / 3600) as u8)
        .minute((time / 60 % 60) as u8)
        .second((time % 60) as u8)
        .utc_offset_hour(0)
}

#[cfg(test)]
mod tests;
