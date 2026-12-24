//! Clicks and drags on the page, and the right-click menu.

use crate::geo::Geo;
use crate::view::State;
use crate::{Command, Event, page};
use egui::{CursorIcon, PointerButton, Pos2, Rect, Response, Ui, Vec2};
use sa_ai::Feature;
use sa_kit::{menu_item, menu_line, tr};
use sa_model::{Element, Pos, Selection};
use sa_page::LineKind;
use sa_session::Session;

/// A second press this soon and this near is a double click.
const AGAIN: f64 = 0.4;
const NEAR: f32 = 5.0;

/// A selection being dragged out. `base` is what the first press selected; 1, 2 or 3 presses go by letter, word or
/// paragraph.
pub(crate) struct Drag {
    base: Selection,
    presses: u32,
    from: Pos2,
    moved: bool,
}

/// The place in the text nearest to a point of the scrolled area.
fn hit(s: &Session, geo: &Geo, at: Vec2) -> Pos {
    let (page, row) = geo.at(at.y);
    s.layout().hit(s.paras(), page, row, geo.col(at.x))
}

/// The letter exactly under a point.
fn letter_at(s: &Session, geo: &Geo, at: Vec2) -> Option<Pos> {
    let (page, row) = geo.at(at.y);
    let col = geo.col(at.x);
    let lines = &s.layout().pages.get(page)?.lines;
    let l = lines.iter().find(|l| l.kind == LineKind::Text && (0.0..1.0).contains(&(row - f32::from(l.row))))?;
    let n = col - f32::from(l.col);
    if n < 0.0 {
        return None;
    }
    let text = &s.paras()[l.para].text[l.start..l.end];
    let i = text.char_indices().nth(n as usize).map(|x| x.0);
    // an empty note mark is one cell wide
    i.or((n < text.chars().count() as f32 + 1.0).then_some(text.len())).map(|i| Pos::new(l.para, l.start + i))
}

fn grown(s: &mut Session, p: Pos, presses: u32) -> Selection {
    match presses {
        1 => return Selection::at(p),
        2 => s.select_word(p),
        _ => s.select_para(p.para),
    }
    s.selection()
}

impl State {
    pub(crate) fn mouse(&mut self, ui: &Ui, s: &mut Session, geo: &Geo, r: &Response, view: Rect) {
        let origin = r.rect.min;
        let (now, pos, pressed, second, down, shift) = ui.input(|i| {
            let p = &i.pointer;
            (
                i.time,
                p.interact_pos(),
                p.button_pressed(PointerButton::Primary),
                p.button_pressed(PointerButton::Secondary),
                p.button_down(PointerButton::Primary),
                i.modifiers.shift,
            )
        });
        let Some(pos) = pos else { return };
        let mine = r.is_pointer_button_down_on() || r.clicked() || r.secondary_clicked();
        let at = pos - origin;
        if (pressed || second) && mine {
            self.want_focus = true;
            self.close_popups();
            if !self.preedit.is_empty() {
                self.preedit.clear();
                ui.memory_mut(|m| m.interrupt_ime());
            }
            self.touched = now;
        }
        let place = hit(s, geo, at);
        if second && mine {
            // a right click inside the selection keeps it
            let sel = s.selection();
            if sel.is_empty() || place < sel.start() || place > sel.end() {
                s.place_cursor(place, false);
            }
            return self.stay(s);
        }
        if pressed && mine {
            let again = now - self.press.0 < AGAIN && (pos - self.press.1).length() < NEAR;
            let presses = if again { self.press.2 % 3 + 1 } else { 1 };
            self.press = (now, pos, presses);
            let base = if shift && presses == 1 {
                s.place_cursor(place, true);
                Selection::at(s.selection().anchor)
            } else {
                let b = grown(s, place, presses);
                s.select(b);
                b
            };
            self.drag = Some(Drag { base, presses, from: pos, moved: false });
            self.stay(s);
        } else if down && let Some(d) = &mut self.drag {
            d.moved |= (pos - d.from).length() > NEAR;
            // past the edge the page comes along, faster the further out
            let out = (pos.y - view.bottom()).max(0.0) - (view.top() - pos.y).max(0.0);
            if out != 0.0 {
                self.pull = out.clamp(-60.0, 60.0) * 12.0 * ui.input(|i| i.stable_dt).min(0.05);
                ui.ctx().request_repaint();
            }
            if d.moved || out != 0.0 {
                let (base, presses) = (d.base, d.presses);
                let to = grown(s, place, presses);
                let sel = if to.start() < base.start() {
                    Selection { anchor: base.end(), head: to.start() }
                } else {
                    Selection { anchor: base.start(), head: to.end().max(base.end()) }
                };
                s.select(sel);
                self.touched = now;
                self.stay(s);
            }
        }
        if !down {
            let still = self.drag.take().is_some_and(|d| !d.moved && d.presses == 1);
            if still
                && !shift
                && let Some(id) = letter_at(s, geo, at).and_then(|p| page::note_at(s, p))
            {
                self.events.push(Event::OpenNote(id));
            }
        }
        if r.hovered() {
            let (page, _) = geo.at(at.y);
            if geo.page_rect(page).contains(at.to_pos2()) {
                ui.set_cursor_icon(CursorIcon::Text);
            }
            if !down && let Some((p, id)) = letter_at(s, geo, at).and_then(|p| Some((p, page::note_at(s, p)?))) {
                let note = s.paras()[p.para].notes().find(|(m, _)| m.id == id).map(|(_, n)| n.text.as_str());
                ui.set_cursor_icon(CursorIcon::PointingHand);
                let text = note.filter(|t| !t.trim().is_empty()).unwrap_or(tr("Empty note"));
                r.clone().on_hover_ui_at_pointer(|ui| {
                    ui.set_max_width(260.0);
                    let ink = sa_kit::pal(ui).ink;
                    sa_kit::paragraph(ui, text, 12.0, ink);
                });
            }
        }
    }

    pub(crate) fn context_menu(&mut self, r: &Response, s: &mut Session) {
        let ctx = r.ctx.clone();
        sa_kit::context_menu(r, 230.0, |ui| {
            let (can, some) = (!s.is_read_only(), !s.selection().is_empty());
            let mut do_ = None;
            let mut item = |ui: &mut Ui, text: &str, keys: &str, on: bool, c: Command| {
                if menu_item(ui, text, keys, Some(false), on) {
                    do_ = Some(c);
                }
            };
            item(ui, tr("Cut"), "⌘X", can && some, Command::Cut);
            item(ui, tr("Copy"), "⌘C", some, Command::Copy);
            item(ui, tr("Paste"), "⌘V", can, Command::Paste);
            menu_line(ui);
            for (i, e) in Element::PICK.into_iter().enumerate() {
                if menu_item(ui, e.name(), &format!("⌘{}", i + 1), Some(e == s.element()), can) {
                    do_ = Some(Command::Element(e));
                }
            }
            menu_line(ui);
            if menu_item(ui, tr("Add Note"), "⇧⌘N", Some(false), can) {
                do_ = Some(Command::AddNote);
            }
            if !s.is_private() {
                menu_line(ui);
                for (f, text, on) in [
                    (Feature::Rewrite, tr("Rewrite"), can && some),
                    (Feature::Continue, tr("Continue from here"), can),
                    (Feature::Ask, tr("Ask about this"), true),
                ] {
                    if menu_item(ui, text, "", Some(false), on) {
                        self.events.push(Event::Ask(f));
                    }
                }
            }
            if let Some(c) = do_ {
                self.command(c, s, &ctx);
                self.want_focus = true;
            }
        });
    }
}
