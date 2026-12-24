//! Script letters on the grid: 0.6 of the size each, whatever font a letter comes from.

use egui::text::{LayoutJob, TextFormat};
use egui::{Color32, Galley, Painter, Pos2, Stroke, Ui, pos2};
use sa_kit::{Face, font};
use sa_model::{Element, Id, Para, Style};
use std::collections::HashMap;
use std::sync::Arc;
use unicode_segmentation::UnicodeSegmentation;

/// Some letters of a line that can be drawn in one go.
pub struct Piece {
    /// From the line's first cell, in cells.
    cell: f32,
    galley: Arc<Galley>,
    /// From the galley's top to its baseline.
    base: f32,
}

struct Held {
    /// The paragraph the lines were made from: a changed one is another `Arc`.
    para: Para,
    lines: Vec<(usize, usize, Vec<Piece>)>,
    used: u64,
}

/// Which picture of the letters a galley points into. egui makes a new one when it is full or the fonts change; a
/// galley kept from before would then draw other letters.
pub fn atlas(ui: &Ui) -> u64 {
    ui.fonts_mut(|f| f.atlas_generation())
}

/// The visible lines, laid out. Only a changed paragraph is laid out again.
#[derive(Default)]
pub struct TextCache {
    held: HashMap<Id, Held>,
    /// Letter size, pixels a point, atlas.
    made_for: (f32, f32, u64),
    frame: u64,
}

impl TextCache {
    pub fn begin(&mut self, ui: &Ui, size: f32) {
        let now = (size, ui.ctx().pixels_per_point(), atlas(ui));
        if self.made_for != now {
            self.made_for = now;
            self.held.clear();
        }
        self.frame += 1;
        if self.held.len() > 600 {
            let old = self.frame.saturating_sub(120);
            self.held.retain(|_, h| h.used > old);
        }
    }

    /// The pieces of one line of a paragraph.
    pub fn line(&mut self, ui: &Ui, p: &Para, start: usize, end: usize) -> &[Piece] {
        let (size, frame) = (self.made_for.0, self.frame);
        let h = self.held.entry(p.id).or_insert_with(|| Held { para: p.clone(), lines: Vec::new(), used: frame });
        h.used = frame;
        if !Arc::ptr_eq(&h.para, p) {
            h.para = p.clone();
            h.lines.clear();
        }
        let i = h.lines.iter().position(|l| (l.0, l.1) == (start, end)).unwrap_or_else(|| {
            let shown = p.shown();
            let bold = if p.element == Element::SceneHeading { Style::BOLD } else { Style::NONE };
            // an underline does not go on under the space where the line breaks
            let t = if end < shown.len() { shown[start..end].trim_end() } else { &shown[start..end] };
            let made = pieces(ui, t, size, |at| p.style_at(start + at).with(bold));
            h.lines.push((start, end, made));
            h.lines.len() - 1
        });
        &h.lines[i].2
    }
}

/// Lay out one line of script. `style` gets byte offsets into `text`.
pub fn pieces(ui: &Ui, text: &str, size: f32, style: impl Fn(usize) -> Style) -> Vec<Piece> {
    let text = text.trim_end_matches('\n');
    let cell = size * 0.6;
    let mut out = Vec::new();
    // letters of Courier's own width, one style: they keep the grid by themselves
    let (mut run, mut run_at, mut run_style) = (String::new(), 0usize, Style::NONE);
    let mut n = 0usize;
    let flush = |run: &mut String, at: usize, st: Style, out: &mut Vec<Piece>| {
        let seen = if st.has(Style::UNDERLINE) || st.has(Style::STRIKE) { run.as_str() } else { run.trim_end() };
        if !seen.is_empty() {
            out.push(piece(at as f32, lay(ui, seen, st, size)));
        }
        run.clear();
    };
    for (at, g) in text.grapheme_indices(true) {
        let st = style(at);
        let count = g.chars().count();
        let c = g.chars().next().unwrap_or(' ');
        let c = if c.is_whitespace() { ' ' } else { c };
        if count == 1 && on_grid(ui, c, st, size) {
            if st != run_style {
                flush(&mut run, run_at, run_style, &mut out);
            }
            if run.is_empty() {
                (run_at, run_style) = (n, st);
            }
            run.push(c);
        } else {
            flush(&mut run, run_at, run_style, &mut out);
            let room = count as f32 * cell;
            let mut galley = lay(ui, g, st, size);
            let mut w = galley.size().x;
            if w > room * 1.02 {
                galley = lay(ui, g, st, size * room / w);
                w = galley.size().x;
            }
            // an accent of its own sits on its letter; a wide letter goes in the middle of its cells
            let shift = if count > 1 && w <= cell * 1.1 { 0.0 } else { (room - w).max(0.0) / 2.0 };
            out.push(piece(n as f32 + shift / cell, galley));
        }
        n += count;
    }
    flush(&mut run, run_at, run_style, &mut out);
    out
}

fn on_grid(ui: &Ui, c: char, st: Style, size: f32) -> bool {
    (' '..='~').contains(&c) || {
        let w = ui.fonts_mut(|f| f.glyph_width(&font(face(st), size), c));
        (w - size * 0.6).abs() < size * 0.005
    }
}

fn face(st: Style) -> Face {
    match (st.has(Style::BOLD), st.has(Style::ITALIC)) {
        (false, false) => Face::Script,
        (true, false) => Face::ScriptBold,
        (false, true) => Face::ScriptItalic,
        (true, true) => Face::ScriptBoldItalic,
    }
}

/// The colour is left open, so that the same galley serves light, dark and dimmed text.
fn lay(ui: &Ui, text: &str, st: Style, size: f32) -> Arc<Galley> {
    let rule = Stroke::new((size / 15.0).max(0.75), Color32::PLACEHOLDER);
    // Courier Prime's letters are a hair narrower than 0.6: it adds up over a full line
    let id = font(face(st), size);
    let short = size * 0.6 - ui.fonts_mut(|f| f.glyph_width(&id, 'a'));
    let f = TextFormat {
        extra_letter_spacing: short,
        underline: if st.has(Style::UNDERLINE) { rule } else { Stroke::NONE },
        strikethrough: if st.has(Style::STRIKE) { rule } else { Stroke::NONE },
        ..TextFormat::simple(id, Color32::PLACEHOLDER)
    };
    let mut job = LayoutJob::single_section(text.to_owned(), f);
    job.wrap.max_width = f32::INFINITY;
    ui.fonts_mut(|f| f.layout_job(job))
}

fn piece(cell: f32, galley: Arc<Galley>) -> Piece {
    let base = galley.rows.first().map_or(0.0, |r| r.pos.y + r.glyphs.first().map_or(0.0, |g| g.pos.y));
    Piece { cell, galley, base }
}

/// From the top of a line down to its baseline, in lines: the same place as in the PDF.
const BASE: f32 = 0.75;

/// Draw a line whose first cell is at `at`.
pub fn paint(painter: &Painter, pieces: &[Piece], at: Pos2, cell: f32, row: f32, color: Color32) {
    let ppp = painter.pixels_per_point();
    let y = ((at.y + BASE * row) * ppp).round() / ppp;
    for p in pieces {
        painter.galley(pos2(at.x + p.cell * cell, y - p.base), p.galley.clone(), color);
    }
}

#[cfg(test)]
impl TextCache {
    /// Where the letters of the kept lines are in the atlas, by paragraph and first byte.
    pub fn letters(&self) -> Vec<(Para, usize, usize, Vec<[u16; 2]>)> {
        let all = self.held.values().flat_map(|h| h.lines.iter().map(|l| (h.para.clone(), l.0, l.1, letters(&l.2))));
        all.collect()
    }
}

#[cfg(test)]
pub fn letters(pieces: &[Piece]) -> Vec<[u16; 2]> {
    pieces.iter().flat_map(|p| p.galley.rows[0].glyphs.iter().map(|g| g.uv_rect.min)).collect()
}

#[cfg(test)]
pub fn spots(pieces: &[Piece], cell: f32) -> Vec<(char, f32)> {
    let glyphs = |p: &Piece| {
        let x = p.cell * cell;
        p.galley.rows[0].glyphs.iter().map(move |g| (g.chr, x + g.pos.x)).collect::<Vec<_>>()
    };
    pieces.iter().flat_map(glyphs).collect()
}
