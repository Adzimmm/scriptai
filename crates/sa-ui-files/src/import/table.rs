//! The lines. Everything is in Courier on a grid, so a row's height is known without drawing it.

use super::ImportReview;
use super::words::{Shown, Tone};
use crate::part;
use egui::text::{LayoutJob, TextFormat};
use egui::{Rect, Role, Sense, Stroke, Ui, WidgetInfo, pos2, vec2};
use sa_kit::{Button, Face, Icon, Kind, font, line, paint_icon, pal, script, tr};
use sa_model::Element;

const SIZE: f32 = 12.0;
const LETTER: f32 = SIZE * 0.6;
const LINE: f32 = 17.0;
/// Over and under a row's text. The letters sit high in their lines, so there is more above.
const ABOVE: f32 = 8.0;
const BELOW: f32 = 4.0;
/// One Element of a line, with room for its button.
const PART: f32 = 24.0;
const NAMES: f32 = 28.0;
/// From a row's text down to where a button of 26 points has its words on the same line.
const LIFT: f32 = 4.0;
const ELEMENT: f32 = 164.0;

#[derive(Default)]
pub struct Table {
    /// Scroll to the chosen line at the next drawing.
    pub reveal: bool,
    /// Version, letters left and right: what the tops were worked out for.
    made: Option<(u64, usize, usize)>,
    /// Where each row starts, and the end of the last.
    tops: Vec<f32>,
}

/// Where a paragraph sits in the right column, in letters.
fn place(e: Element, cols: usize) -> (usize, usize) {
    let r = sa_page::rule(e);
    let (left, width, full) = (usize::from(r.left), usize::from(r.width), usize::from(sa_page::COLS));
    if cols >= full {
        (left, width)
    } else {
        // a narrow window: the same shape, closer together
        let left = left * cols / full;
        (left, (width * cols / full).max(16).min(cols.saturating_sub(left)).max(1))
    }
}

/// The column of the line numbers: the longest one starts on the screen's left edge.
fn number_width(lines: usize) -> f32 {
    52.0 + 8.0 * lines.max(10).ilog10() as f32
}

fn shown(r: &super::Row) -> Vec<Shown> {
    match &r.ai {
        Some(c) => c.shown(),
        None => r.guess.parts.iter().map(|(e, t)| Shown::plain(*e, t)).collect(),
    }
}

fn part_height(s: &Shown, cols: usize) -> f32 {
    (sa_page::breaks(&s.text, place(s.element, cols).1).len() as f32 * LINE + 7.0).max(PART)
}

fn row_height(r: &super::Row, left: usize, right: usize) -> f32 {
    let a = sa_page::breaks(&r.guess.raw.text, left).len() as f32 * LINE + 7.0;
    let b: f32 = shown(r).iter().map(|s| part_height(s, right)).sum();
    a.max(b).max(PART) + ABOVE + BELOW
}

impl ImportReview {
    pub(super) fn table(&mut self, ui: &mut Ui, rect: Rect) {
        let p = pal(ui);
        // the right side is the page: 60 letters when they fit
        let full = f32::from(sa_page::COLS) * LETTER + 48.0;
        let page = (rect.width() * 0.42).min(full).max(200.0).max(full.min(rect.width() - 660.0));
        let x_page = rect.right() - page;
        let x_element = x_page - ELEMENT;
        let x_text = rect.left() + number_width(self.rows.len());
        let left = ((x_element - 28.0 - x_text) / LETTER).max(8.0) as usize;
        let right = ((page - 48.0) / LETTER) as usize;

        ui.painter().rect_filled(Rect::from_min_max(pos2(x_page, rect.top()), rect.max), 0.0, p.paper);
        let names =
            [(x_text, tr("Original text")), (x_element + 11.0, tr("Element")), (x_page + 24.0, tr("In the script"))];
        for (x, t) in names {
            let g = line(ui, t, font(Face::Medium, 12.0), p.ink2, 200.0);
            ui.painter().galley(pos2(x, rect.top() + (NAMES - g.size().y) / 2.0), g, p.ink2);
        }
        let list = Rect::from_min_max(pos2(rect.left(), rect.top() + NAMES), rect.max);
        ui.painter().hline(rect.x_range(), list.top(), Stroke::new(1.0, p.line));

        if self.table.made != Some((self.version, left, right)) {
            let mut y = 0.0;
            self.table.tops.clear();
            self.table.tops.push(0.0);
            for r in &self.rows {
                y += row_height(r, left, right);
                self.table.tops.push(y);
            }
            self.table.made = Some((self.version, left, right));
        }
        let n = self.rows.len();
        let total = self.table.tops[n];
        let mut set = None;
        part(ui, list, |ui| {
            ui.spacing_mut().item_spacing = vec2(0.0, 0.0);
            egui::ScrollArea::vertical().id_salt("lines").auto_shrink(false).show_viewport(ui, |ui, seen| {
                ui.set_height(total);
                let origin = ui.min_rect().min;
                let row_at =
                    |t: &[f32], i: usize| Rect::from_x_y_ranges(rect.x_range(), origin.y + t[i]..=origin.y + t[i + 1]);
                if std::mem::take(&mut self.table.reveal) && self.at < n {
                    // a line of the neighbours stays in view
                    ui.scroll_to_rect(row_at(&self.table.tops, self.at).expand2(vec2(0.0, 70.0)), None);
                }
                let first = self.table.tops.partition_point(|t| *t <= seen.top()).saturating_sub(1);
                for i in first..n {
                    if self.table.tops[i] > seen.bottom() {
                        break;
                    }
                    let r = row_at(&self.table.tops, i);
                    if let Some(x) = self.row(ui, i, r, [x_text, x_element, x_page], [left, right]) {
                        set = Some(x);
                    }
                }
            });
        });
        if let Some((i, k, e)) = set {
            self.set(i, k, e);
        }
    }

    fn row(
        &mut self,
        ui: &mut Ui,
        i: usize,
        rect: Rect,
        [x_text, x_element, x_page]: [f32; 3],
        cols: [usize; 2],
    ) -> Option<(usize, usize, Element)> {
        let p = pal(ui);
        let row = &self.rows[i];
        let unsure = !row.guess.sure && row.ai.is_none();
        let r = ui.interact(rect, ui.scope_id().with(("line", i)), Sense::click());
        r.widget_info(|| WidgetInfo::selected(Role::Row, true, self.at == i, &row.guess.raw.text));
        let chosen = self.at == i;
        let ground = match (chosen, unsure) {
            (true, true) => p.problem_soft.lerp_to_gamma(p.problem, 0.10),
            (true, false) => p.chosen,
            (false, true) => p.problem_soft.gamma_multiply(0.6),
            _ if r.hovered() => p.hover.gamma_multiply(0.7),
            _ => egui::Color32::TRANSPARENT,
        };
        ui.painter().rect_filled(rect, 0.0, ground);
        let top = rect.top() + ABOVE + 4.0;

        // the original
        let (face, ink) = if chosen { (Face::Semibold, p.ink) } else { (Face::Regular, p.ink3) };
        let number = line(ui, &(i + 1).to_string(), font(face, 12.0), ink, x_text - rect.left());
        ui.painter().galley(pos2(x_text - 20.0 - number.size().x, top - 1.0), number, ink);
        let text = &row.guess.raw.text;
        for (n, (a, b)) in sa_page::breaks(text, cols[0]).into_iter().enumerate() {
            let g = line(ui, text[a..b].trim_end(), script(SIZE), p.ink2, x_element - x_text - 26.0);
            ui.painter().galley(pos2(x_text, top + n as f32 * LINE), g, p.ink2);
        }
        let mark = Rect::from_min_size(pos2(x_element - 24.0, top - 3.0), vec2(20.0, 18.0));
        if unsure {
            paint_icon(ui, Icon::Warning, mark, 12.0, p.problem);
        } else if row.ai.is_some() {
            sa_kit::paint_text(ui, mark.center(), egui::Align2::CENTER_CENTER, "AI", font(Face::Medium, 12.0), p.ai);
        }

        // what it becomes
        let mut out = None;
        let mut y = rect.top() + ABOVE;
        for (k, s) in shown(row).into_iter().enumerate() {
            let cell = Rect::from_min_size(pos2(x_element, y - LIFT), vec2(ELEMENT - 16.0, 26.0));
            let picked = ui
                .push_id(("part", i, k), |ui| {
                    part(ui, cell, |ui| {
                        // the one a number would change looks like a button
                        let kind = if chosen && self.part == k { Kind::Plain } else { Kind::Quiet };
                        let b = Button::new(s.element.name()).kind(kind).menu().show(ui);
                        sa_kit::menu(&b, 190.0, |ui| {
                            let mut hit = None;
                            for (n, e) in Element::PICK.into_iter().enumerate() {
                                if sa_kit::menu_item(ui, e.name(), &(n + 1).to_string(), Some(e == s.element), true) {
                                    hit = Some(e);
                                }
                            }
                            hit
                        })
                        .and_then(|m| m.inner)
                    })
                })
                .inner;
            if let Some(e) = picked {
                out = Some((i, k, e));
            }
            paint(ui, &s, pos2(x_page + 24.0, y + 4.0), cols[1]);
            y += part_height(&s, cols[1]);
        }
        if r.clicked() {
            self.at = i;
            self.part = 0;
        }
        out
    }
}

/// One paragraph on the page grid, new words on green, lost ones struck out.
fn paint(ui: &Ui, s: &Shown, at: egui::Pos2, cols: usize) {
    let p = pal(ui);
    let (left, width) = place(s.element, cols);
    let right = sa_page::rule(s.element).right;
    let bold = s.element == Element::SceneHeading;
    let face = font(if bold { Face::ScriptBold } else { Face::Script }, SIZE);
    for (n, (a, b)) in sa_page::breaks(&s.text, width).into_iter().enumerate() {
        let b = a + s.text[a..b].trim_end().len();
        let mut job = LayoutJob::default();
        let plain = TextFormat::simple(face.clone(), p.type_ink);
        let mut from = a;
        for (m, tone) in s.marks.iter().filter(|m| m.0.end > a && m.0.start < b) {
            let (start, end) = (m.start.max(a), m.end.min(b));
            job.append(&s.text[from..start], 0.0, plain.clone());
            let f = match tone {
                Tone::New => TextFormat { color: p.ai, background: p.ai_soft, ..plain.clone() },
                Tone::Gone => {
                    TextFormat { color: p.problem, strikethrough: Stroke::new(1.0, p.problem), ..plain.clone() }
                }
            };
            job.append(&s.text[start..end], 0.0, f);
            from = end;
        }
        job.append(&s.text[from..b], 0.0, plain);
        let g = ui.fonts_mut(|f| f.layout_job(job));
        let col = left as f32 * LETTER;
        let x = if right { (cols.min(60) as f32 * LETTER - g.size().x).max(0.0) } else { col };
        ui.painter().galley(pos2(at.x + x, at.y + n as f32 * LINE), g, p.type_ink);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_narrow_page_keeps_its_shape_and_never_runs_out() {
        assert_eq!(place(Element::Dialogue, 60), (10, 35));
        assert_eq!(place(Element::Dialogue, 90), (10, 35));
        for cols in [1, 8, 20, 40] {
            for e in Element::PICK {
                let (left, width) = place(e, cols);
                assert!(width >= 1 && left + width <= cols.max(1) + 1, "{e:?} {cols}");
            }
        }
    }
}
