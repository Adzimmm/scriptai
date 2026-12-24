//! Drawing the pages in view.

use crate::geo::Geo;
use crate::suggest::{self, Act};
use crate::text::{self, paint, pieces};
use crate::view::State;
use egui::{Align2, Color32, CornerRadius, Pos2, Rect, Stroke, Ui, pos2, vec2};
use sa_kit::{Face, font, pal, tr};
use sa_model::{Element, Id, Mark, PaperColor, Para, Pos, Style};
use sa_page::{COLS, Line, LineKind};
use sa_session::Session;
use std::time::Duration;

/// On, then off, for this long each.
const BLINK: f64 = 0.53;

/// A production's paper colours, strong enough for a small mark. Mix it into the ground for a tint.
pub fn paper_color(c: PaperColor) -> Color32 {
    let v: u32 = match c {
        PaperColor::White => 0xA9A9A4,
        PaperColor::Blue => 0x6C9FD6,
        PaperColor::Pink => 0xE48FB0,
        PaperColor::Yellow => 0xDDBB2A,
        PaperColor::Green => 0x7DB873,
        PaperColor::Goldenrod => 0xD4951A,
        PaperColor::Buff => 0xC6A268,
        PaperColor::Salmon => 0xE88B6E,
        PaperColor::Cherry => 0xD0566B,
    };
    Color32::from_rgb((v >> 16) as u8, (v >> 8) as u8, v as u8)
}

/// The note on a letter, the shortest one when several lie over each other.
pub(crate) fn note_at(s: &Session, p: Pos) -> Option<Id> {
    let on = s.paras()[p.para].notes().filter(|(m, _)| m.start <= p.at && p.at < m.end.max(m.start + 1));
    on.min_by_key(|(m, _)| m.end - m.start).map(|(m, _)| m.id)
}

/// An Element's name in the left margin, its right end at `at`. Cut off by a narrow window it would say nothing.
pub(crate) fn margin_name(ui: &Ui, at: Pos2, e: Element, zoom: f32, color: Color32) {
    let size = (11.0 * zoom.sqrt()).clamp(9.5, 14.0);
    let g = sa_kit::line(ui, e.name(), font(Face::Medium, size), color, f32::INFINITY);
    let r = Align2::RIGHT_CENTER.anchor_size(at, g.size());
    if r.left() >= ui.clip_rect().left() {
        ui.painter().galley(r.min, g, color);
    }
}

/// The columns a piece of the paragraph covers on a line.
fn span(p: &Para, l: &Line, from: usize, to: usize) -> Option<(f32, f32)> {
    let (a, b) = (from.max(l.start), to.min(l.end));
    if a > b || (a == b && from != to) {
        return None;
    }
    let n = |r: &str| r.trim_end_matches('\n').chars().count() as f32;
    let first = f32::from(l.col) + n(p.text.get(l.start..a)?);
    Some((first, first + n(p.text.get(a..b)?)))
}

/// What a note covers on a line. The space where the line breaks is left out.
pub(crate) fn noted(p: &Para, l: &Line, m: &Mark) -> Option<(f32, f32)> {
    let seen = l.start + p.text.get(l.start..l.end)?.trim_end().len();
    span(p, l, m.start, m.end.min(seen.max(m.start)))
}

impl State {
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn draw(
        &mut self,
        ui: &mut Ui,
        s: &Session,
        geo: &Geo,
        origin: Pos2,
        view: Rect,
        focused: bool,
        focus_mode: bool,
    ) -> Vec<Act> {
        let p = pal(ui);
        let size = 15.0 * geo.zoom;
        self.text.begin(ui, size);
        let seen = view.expand(4.0).translate(-origin.to_vec2());
        let layout = s.layout();
        let here = s.cursor().para;
        let sel = s.selection();
        let (from, to) = (sel.start(), sel.end());
        let numbers = s.side().settings.scene_numbers;
        let dim = p.ink3.lerp_to_gamma(p.paper, 0.35);
        let (first, last) = (geo.page_at(seen.top()), geo.page_at(seen.bottom()));
        self.anchor = None;

        for n in first..=last.min(layout.pages.len() - 1) {
            let page = &layout.pages[n];
            let rect = geo.page_rect(n).translate(origin.to_vec2());
            ui.painter().add(p.page_shadow().as_shape(rect, CornerRadius::same(1)));
            ui.painter().rect_filled(rect, CornerRadius::same(1), p.paper);
            if p.dark {
                let edge = Stroke::new(1.0, p.line);
                ui.painter().rect_stroke(rect, CornerRadius::same(1), edge, egui::StrokeKind::Inside);
            }
            if n > 0 {
                let label = format!("{}.", page.label);
                let t = pieces(ui, &label, size, |_| Style::NONE);
                let x = rect.left() + 7.5 * geo.inch - label.chars().count() as f32 * geo.cell;
                let ink = if focus_mode { dim } else { p.type_ink };
                paint(ui.painter(), &t, pos2(x, rect.top() + 0.5 * geo.inch), geo.cell, geo.row, ink);
            }
            for l in &page.lines {
                let y = geo.row_y(n, l.row);
                if y + geo.row < seen.top() {
                    continue;
                }
                if y > seen.bottom() {
                    break;
                }
                let at = origin + vec2(geo.x(f32::from(l.col)), y);
                let quiet = focus_mode && l.para != here;
                let ink = if quiet { dim } else { p.type_ink };
                if l.kind != LineKind::Text {
                    let t = pieces(ui, l.made.as_deref().unwrap_or("(MORE)"), size, |_| Style::NONE);
                    paint(ui.painter(), &t, at, geo.cell, geo.row, dim);
                    continue;
                }
                let para = &s.paras()[l.para];
                if self.anchor.is_none() || l.para == here {
                    self.anchor = Some(para.id);
                }
                self.notes(ui, para, l, geo, origin, y, if quiet { 0.4 } else { 1.0 });
                if !sel.is_empty() && l.para >= from.para && l.para <= to.para {
                    let a = if l.para == from.para { from.at } else { 0 };
                    let b = if l.para == to.para { to.at } else { usize::MAX };
                    if let Some((c0, mut c1)) = span(para, l, a, b) {
                        // a selected end of paragraph shows as a little more
                        if l.para < to.para && l.end >= para.text.len() {
                            c1 += 0.6;
                        }
                        let x = |c| origin.x + geo.x(c);
                        let r = Rect::from_min_max(pos2(x(c0), at.y), pos2(x(c1), at.y + geo.row));
                        ui.painter().rect_filled(r, CornerRadius::ZERO, p.selection);
                    }
                }
                self.line(ui, s, para, l, at, geo, ink, focused);
                for r in self.extras.struck(l.para) {
                    if let Some((c0, c1)) = span(para, l, r.start, r.end).filter(|(a, b)| a < b) {
                        let trail = para.text[l.start..r.end.min(l.end)].chars().rev().take_while(|c| *c == ' ');
                        let c1 = c1 - trail.count() as f32;
                        let from = pos2(origin.x + geo.x(c0), at.y + geo.row * 0.56);
                        suggest::strike(ui, from, origin.x + geo.x(c1), geo.zoom, p.problem);
                    }
                }
                if l.start == 0 && para.element == Element::SceneHeading {
                    self.heading(ui, s, l.para, numbers, rect.left(), at, geo, ink);
                }
            }
        }

        if focused {
            self.cursor(ui, s, geo, origin);
        }
        self.margin(ui, s, geo, origin);
        let blank = s.paras().len() == 1 && s.paras()[0].text.is_empty() && !s.is_read_only();
        if blank && self.preedit.is_empty() && self.menu.is_none() {
            let t = pieces(ui, tr("Type INT. for a scene, or just start writing."), size, |_| Style::NONE);
            let l = &layout.pages[0].lines[0];
            let at = origin + vec2(geo.x(f32::from(l.col)) + geo.cell * 0.7, geo.row_y(0, l.row));
            paint(ui.painter(), &t, at, geo.cell, geo.row, p.ink3);
        }

        self.on_screen.clear();
        let active = suggest::at_cursor(s);
        let mut acts = Vec::new();
        for (i, e) in self.extras.list.iter().enumerate() {
            let top = geo.slot_y(i);
            let part = (top + e.slot.h).min(seen.bottom()) - top.max(seen.top());
            if part < 0.0 {
                continue;
            }
            if seen.y_range().contains(top + e.buttons(geo) + suggest::CONTROLS / 2.0) || part > view.height() * 0.4 {
                self.on_screen.push(e.id);
            }
            acts.extend(suggest::draw(ui, geo, origin, i, e, active == Some(e.id), s.is_read_only()));
        }
        acts
    }

    /// One line of script, with the text being composed in its middle when the cursor is on it.
    #[allow(clippy::too_many_arguments)]
    fn line(&mut self, ui: &Ui, s: &Session, para: &Para, l: &Line, at: Pos2, geo: &Geo, ink: Color32, focused: bool) {
        let (size, cell, row) = (15.0 * geo.zoom, geo.cell, geo.row);
        let cursor = s.cursor();
        let composing = focused && !self.preedit.is_empty() && l.para == cursor.para && {
            let place = s.layout().place(s.paras(), cursor);
            std::ptr::eq(l, &s.layout().pages[place.page].lines[place.line])
        };
        if !composing {
            return paint(ui.painter(), self.text.line(ui, para, l.start, l.end), at, cell, row, ink);
        }
        let shown = para.shown();
        let cut = cursor.at.clamp(l.start, l.end);
        let mut x = at.x;
        for (t, from, composed) in
            [(&shown[l.start..cut], l.start, false), (self.preedit.as_str(), 0, true), (&shown[cut..l.end], cut, false)]
        {
            let style = |i: usize| if composed { Style::UNDERLINE } else { para.style_at(from + i) };
            paint(ui.painter(), &text::pieces(ui, t, size, style), pos2(x, at.y), cell, row, ink);
            x += t.chars().count() as f32 * cell;
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn notes(&self, ui: &Ui, para: &Para, l: &Line, geo: &Geo, origin: Pos2, y: f32, strength: f32) {
        for (m, n) in para.notes() {
            let Some((c0, c1)) = noted(para, l, m) else { continue };
            if m.start == m.end && !(l.start <= m.start && (m.start < l.end || l.end >= para.text.len())) {
                continue;
            }
            let c = paper_color(n.color).gamma_multiply(strength);
            let x = |c| origin.x + geo.x(c);
            let r = Rect::from_min_max(pos2(x(c0), origin.y + y), pos2(x(c1.max(c0 + 1.0)), origin.y + y + geo.row));
            if !n.done {
                ui.painter().rect_filled(r, CornerRadius::ZERO, c.gamma_multiply(0.22));
            }
            let c = if n.done { c.gamma_multiply(0.5) } else { c };
            let line = Rect::from_min_max(pos2(r.left(), r.bottom() - (1.5 * geo.zoom).max(1.0)), r.max);
            ui.painter().rect_filled(line, CornerRadius::ZERO, c);
        }
    }

    /// Scene numbers in both margins, and the scene's colour.
    #[allow(clippy::too_many_arguments)]
    fn heading(&self, ui: &Ui, s: &Session, para: usize, numbers: bool, left: f32, at: Pos2, geo: &Geo, ink: Color32) {
        let color = s.paras()[para].scene.as_ref().map_or(PaperColor::White, |i| i.color);
        if color != PaperColor::White {
            let w = (3.0 * geo.zoom).max(2.0);
            let r = Rect::from_min_size(pos2(at.x - geo.cell - w / 2.0, at.y + 0.5), vec2(w, geo.row - 1.0));
            ui.painter().rect_filled(r, CornerRadius::same(1), paper_color(color));
        }
        let scenes = s.scenes();
        if numbers && let Ok(i) = scenes.binary_search_by_key(&para, |x| x.paras.start) {
            let t = pieces(ui, &scenes[i].number, 15.0 * geo.zoom, |_| Style::BOLD);
            for x in [0.75, 7.6] {
                paint(ui.painter(), &t, pos2(left + x * geo.inch, at.y), geo.cell, geo.row, ink);
            }
        }
    }

    fn cursor(&self, ui: &Ui, s: &Session, geo: &Geo, origin: Pos2) {
        let (now, active) = ui.input(|i| (i.time, i.focused));
        if !active || !s.selection().is_empty() {
            return;
        }
        let since = now - self.touched;
        let turn = (since / BLINK).max(0.0);
        ui.ctx().request_repaint_after(Duration::from_secs_f64((1.0 - turn.fract()) * BLINK + 0.005));
        if (turn as u64) % 2 == 1 {
            return;
        }
        let place = s.layout().place(s.paras(), s.cursor());
        // at the very end of a full line the cursor stays inside the paper
        let col = f32::from(place.col).min(f32::from(COLS) + 8.0) + self.preedit.chars().count() as f32;
        let ppp = ui.ctx().pixels_per_point();
        let x = ((origin.x + geo.x(col)) * ppp).round() / ppp;
        let y = origin.y + geo.row_y(place.page, place.row);
        let w = 1.5 * geo.zoom.max(1.0).sqrt();
        let r = Rect::from_min_max(pos2(x - w / 2.0, y), pos2(x + w / 2.0, y + geo.row));
        ui.painter().rect_filled(r, CornerRadius::ZERO, pal(ui).ink);
    }

    /// The Element at the cursor, in the left margin.
    fn margin(&self, ui: &Ui, s: &Session, geo: &Geo, origin: Pos2) {
        let i = s.cursor().para;
        let (page, line) = s.layout().starts[i];
        let row = s.layout().pages[page as usize].lines[line as usize].row;
        // the scene's number stands there: the name goes over it, where a heading always has an empty line
        let number = s.element() == Element::SceneHeading && s.side().settings.scene_numbers;
        let y = geo.row_y(page as usize, row) + if number { -0.6 } else { 0.5 } * geo.row;
        margin_name(ui, origin + vec2(geo.x(-1.5), y), s.element(), geo.zoom, pal(ui).app);
    }
}
