//! The Idea Board: index cards on a table. A card is not in the script until it is sent there.

use crate::Event;
use crate::ai::{Ai, Job};
use crate::deck::{CARD, GAP, View, free_places};
use crate::lane::{self, Lane};
use crate::parts::{self, HEAD, Now, Said, dashed, inside, many, now, paper, put_cursor, right_menu, say};
use crate::parts::{Lined, show_said, swatches, wrapped};
use crate::pictures::{Pictures, is_picture, shrink};
use crate::pointer;
use egui::{Align, Color32, CornerRadius, CursorIcon, Galley, Id as Slot, Key, Layout, Pos2, Rect, Response};
use egui::{Role, ScrollArea, Sense, Stroke, StrokeKind, Ui, Vec2, WidgetInfo, pos2, vec2};
use sa_kit::{Button, Face, Icon, Kind, font, menu, menu_item, menu_line, note, pal, tr, trf};
use sa_model::{Card, Id, PaperColor};
use sa_session::Session;
use std::collections::HashMap;
use std::sync::Arc;

/// The pause after which a card being written goes into the script's file.
const PAUSE: f64 = 1.5;
const PAD: f32 = 14.0;
/// Between the ruled lines of a card.
const RULE: f32 = 20.0;
const TRAY: f32 = 280.0;
/// The tallest picture on a card.
const TALL: f32 = 260.0;

#[derive(Default)]
pub struct Board {
    /// The script this was drawn for: another one starts with a fresh table.
    uid: String,
    view: View,
    pictures: Pictures,
    chosen: Option<Id>,
    drag: Option<Carried>,
    edit: Option<Edit>,
    /// Heights of the cards at full size.
    tall: HashMap<Id, f32>,
    tall_for: Option<Now>,
    said: Option<Said>,
    problem: Option<String>,
    lane: Lane,
    /// The canvas in the last frame: where a picture lands that came from the file dialog.
    room: Option<Rect>,
}

struct Carried {
    id: Id,
    /// From where it was picked up, in points on the board.
    by: Vec2,
    from: Pos2,
    now: Now,
}

/// The card being written.
struct Edit {
    card: Card,
    /// It is not in the script yet.
    fresh: bool,
    base: (String, String),
    typed: f64,
    /// Its fields have been given the keyboard.
    started: bool,
    /// Give it to the text instead of the title.
    text_first: bool,
    now: Now,
}

/// A card's text, laid out for one zoom.
struct Laid {
    size: Vec2,
    picture: Option<Vec2>,
    title: Arc<Galley>,
    title_y: f32,
    /// The line under the title.
    rule_y: f32,
    text: Arc<Galley>,
    /// Which scene has it as its summary.
    foot: Option<(f32, Arc<Galley>)>,
}

impl Board {
    pub fn show(&mut self, ui: &mut Ui, s: &mut Session, ai: &mut Ai) -> Vec<Event> {
        let mut out = Vec::new();
        let all = ui.available_rect_before_wrap();
        ui.allocate_rect(all, Sense::hover());
        let new = self.uid != s.project().uid;
        if new {
            *self = Board { uid: s.project().uid.clone(), ..Board::default() };
        }
        self.pictures.load(ui.ctx(), s);

        let top = Rect::from_min_size(all.min, vec2(all.width(), HEAD));
        let low = lane::HEIGHT.min((all.height() - HEAD) * 0.6);
        let line = all.with_min_y(all.bottom() - low);
        let table = Rect::from_min_max(top.left_bottom(), line.right_top());
        let waiting = !ai.cards.is_empty();
        let room = if waiting { table.with_max_x(table.right() - TRAY) } else { table };
        self.room = Some(room);
        self.measure(ui, s);
        if new {
            self.view.show_all(room.size(), self.bounds(s));
        }

        ui.painter().rect_filled(top, 0.0, pal(ui).panel);
        self.top(ui, s, ai, top, &mut out);
        inside(ui, "table", room, Layout::top_down(Align::Min), |ui| {
            ui.shrink_clip_rect(room);
            self.table(ui, s, room, &mut out);
        });
        if waiting {
            let tray = table.with_min_x(room.right());
            inside(ui, "tray", tray, Layout::top_down(Align::Min), |ui| self.tray(ui, s, ai, tray));
        }
        let linked = self.chosen.and_then(|id| s.side().cards.iter().find(|c| c.id == id)).and_then(|c| c.scene);
        inside(ui, "storyline", line, Layout::top_down(Align::Min), |ui| {
            self.lane.show(ui, s, line, linked, &mut self.said, &mut out);
        });
        show_said(ui, &mut self.said, room, s);
        out
    }

    /// Put what is being typed into the script now (before the app saves, closes or shows another screen).
    pub fn finish(&mut self, s: &mut Session) {
        self.write(s);
        self.edit = None;
        self.lane.drafts.finish(s);
    }

    /// A picture card in the middle of what is seen. PNG or JPEG; a smaller copy is kept in the script's file.
    pub fn add_picture(&mut self, s: &mut Session, name: &str, bytes: Vec<u8>) -> Result<(), String> {
        self.put_picture(s, name, bytes, None)
    }

    fn put_picture(&mut self, s: &mut Session, name: &str, bytes: Vec<u8>, at: Option<Pos2>) -> Result<(), String> {
        if s.is_read_only() {
            return Err(tr("This script is read-only.").into());
        }
        let (name, bytes) = shrink(name, bytes)?;
        let picture = Some(s.add_picture(&name, bytes));
        let at = match (at, self.room) {
            (Some(p), _) => p,
            (None, Some(room)) => self.free(s, room, 1)[0],
            (None, None) => self.free(s, Rect::from_min_size(Pos2::ZERO, vec2(1000.0, 400.0)), 1)[0],
        };
        let id = s.new_id();
        s.edit_side("Add picture", |x| {
            x.cards.push(Card { id, picture, x: at.x, y: at.y, ..Card::default() });
        });
        self.chosen = Some(id);
        if let Some(room) = self.room {
            self.view.see(room, Rect::from_min_size(at, CARD));
        }
        Ok(())
    }

    /// Free places on the table, in points on the board.
    fn free(&self, s: &Session, room: Rect, n: usize) -> Vec<Pos2> {
        let seen = Rect::from_min_max(
            self.view.to_board(room, room.min + vec2(GAP, GAP)),
            self.view.to_board(room, room.max - vec2(GAP, GAP)),
        );
        let taken: Vec<Rect> = s.side().cards.iter().map(|c| self.rect(c)).collect();
        free_places(&taken, seen, n)
    }

    fn rect(&self, c: &Card) -> Rect {
        Rect::from_min_size(pos2(c.x, c.y), vec2(CARD.x, self.tall.get(&c.id).copied().unwrap_or(CARD.y)))
    }

    fn bounds(&self, s: &Session) -> Rect {
        s.side().cards.iter().fold(Rect::NOTHING, |r, c| r.union(self.rect(c)))
    }

    /// The heights are worked out only when the cards or the pictures changed.
    fn measure(&mut self, ui: &Ui, s: &Session) {
        let key = now(s);
        let loading = s.side().cards.iter().filter_map(|c| c.picture.as_ref()).any(|n| self.pictures.get(n).is_none());
        if self.tall_for != Some(key) || loading {
            self.tall = s.side().cards.iter().map(|c| (c.id, self.lay(ui, s, c, 1.0).size.y)).collect();
            self.tall_for = (!loading).then_some(key);
        }
    }

    // ---- the strip above -----------------------------------------------------------------------------------------

    fn top(&mut self, ui: &mut Ui, s: &mut Session, ai: &mut Ai, rect: Rect, out: &mut Vec<Event>) {
        let n = s.side().cards.len();
        let detail = if n == 0 { String::new() } else { many(n, "{} card", "{} cards") };
        let open = !s.is_read_only();
        parts::head(ui, rect, tr("Board"), &detail, |ui| {
            let b = Button::new(tr("New card")).icon(Icon::Plus).enabled(open);
            if b.tip(tr("Or double-click an empty place"), "").show(ui).clicked()
                && let Some(room) = self.room
            {
                self.write(s);
                let at = self.free(s, room, 1)[0];
                self.begin(ui, s, at);
                self.view.see(room, Rect::from_min_size(at, CARD));
            }
            let b = Button::new(tr("Picture…")).icon(Icon::Picture).enabled(open);
            if b.tip(tr("Or drag one here from Finder"), "").show(ui).clicked() {
                out.push(Event::PickPicture);
            }
            if ai.offers(s) {
                let job = Job::Cards { idea: ai.idea.clone(), length: ai.length.clone() };
                ai.button(ui, s, job, tr("Up to 12 cards from one idea"));
            }
        });
    }

    // ---- the table -----------------------------------------------------------------------------------------------

    fn table(&mut self, ui: &mut Ui, s: &mut Session, room: Rect, out: &mut Vec<Event>) {
        let p = pal(ui);
        ui.painter().rect_filled(room, 0.0, p.desk);
        ui.painter().hline(room.x_range(), room.top() + 0.5, Stroke::new(1.0, p.line));
        let desk = ui.interact(room, ui.scope_id().with("desk"), Sense::click_and_drag());
        desk.widget_info(|| WidgetInfo::labeled(Role::ScrollView, true, tr("Idea Board")));
        self.travel(ui, &desk, room);
        if desk.clicked() {
            self.chosen = None;
            self.problem = None;
        }
        if desk.double_clicked()
            && !s.is_read_only()
            && let Some(q) = desk.interact_pointer_pos()
        {
            let at = self.view.to_board(room, q) - vec2(PAD, 20.0);
            self.begin(ui, s, at);
        }
        self.dropped(ui, s, room);

        if s.side().cards.is_empty() && self.edit.is_none() {
            parts::empty(
                ui,
                room,
                tr("Double-click to write a card. Cards stay here until you send one to the script."),
            );
        }
        let side = s.project().side.clone();
        let mut todo = None;
        let editing = self.edit.as_ref().map(|e| e.card.id);
        let carried = self.drag.as_ref().map(|d| d.id);
        let zoom = self.view.zoom();
        for c in side.cards.iter().filter(|c| Some(c.id) != editing && Some(c.id) != carried) {
            let r = self.rect(c);
            let r = Rect::from_min_size(self.view.to_screen(room, r.min), r.size() * zoom);
            if r.expand(12.0).intersects(room) {
                self.card(ui, s, c, r, room, &mut todo);
            }
        }
        if let Some(d) = &self.drag
            && let Some(c) = side.cards.iter().find(|c| c.id == d.id)
        {
            let r = self.rect(c).translate(d.by);
            let r = Rect::from_min_size(self.view.to_screen(room, r.min), r.size() * zoom);
            self.card(ui, s, c, r, room, &mut todo);
        }
        self.carry(ui, s, room);
        self.writing(ui, s, room);
        if self.edit.is_none()
            && self.drag.is_none()
            && let Some(c) = side.cards.iter().find(|c| Some(c.id) == self.chosen)
        {
            self.tools(ui, s, c, room, &mut todo);
        }
        if let Some((id, t)) = todo {
            self.run(ui, s, id, t, out);
        }
        self.corner(ui, s, room);
        if let Some(t) = &self.problem {
            let g = wrapped(ui, t, font(Face::Regular, 13.0), p.problem, room.width() - 48.0, 2, 18.0);
            let at = pos2(room.left() + 24.0, room.bottom() - 16.0 - g.size().y);
            let place = Rect::from_min_size(at, g.size());
            ui.painter().rect_filled(place.expand2(vec2(10.0, 6.0)), CornerRadius::same(6), p.problem_soft);
            ui.painter().galley(at, g, p.problem);
            say(ui, place, ui.scope_id().with("problem"), t);
        }
    }

    fn travel(&mut self, ui: &Ui, desk: &Response, room: Rect) {
        if desk.dragged() {
            self.view.pan += desk.drag_delta();
            ui.ctx().set_cursor_icon(CursorIcon::Grabbing);
        }
        if ui.rect_contains_pointer(room) {
            let (by, zoom, q) = ui.input(|i| (i.smooth_scroll_delta(), i.zoom_delta(), i.pointer.hover_pos()));
            self.view.pan += by;
            if zoom != 1.0
                && let Some(q) = q
            {
                self.view.zoom_at(room, q, zoom);
            }
        }
    }

    /// Pictures from Finder land where they are let go.
    fn dropped(&mut self, ui: &Ui, s: &mut Session, room: Rect) {
        let (over, files) = ui.input(|i| {
            let picture = |p: &std::path::Path| is_picture(&p.to_string_lossy());
            let over = i.raw.hovered_files.iter().any(|f| f.path.as_deref().is_some_and(picture));
            let files = i.raw.dropped_files.iter().map(|f| f.path().to_path_buf()).filter(|p| picture(p));
            (over, files.collect::<Vec<_>>())
        });
        if over && !s.is_read_only() {
            let edge = Stroke::new(2.0, pal(ui).app);
            ui.painter().rect_stroke(room.shrink(4.0), CornerRadius::same(6), edge, StrokeKind::Inside);
        }
        if files.is_empty() {
            return;
        }
        let q = pointer::now(ui.ctx()).filter(|q| room.contains(*q));
        let mut at = q.map(|q| self.view.to_board(room, q) - vec2(CARD.x / 2.0, 24.0));
        for f in files {
            let name = f.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
            let read = std::fs::read(&f).map_err(|_| trf("{} could not be read.", &[&name]));
            self.problem = read.and_then(|b| self.put_picture(s, &name, b, at)).err();
            at = at.map(|a| a + vec2(GAP, GAP));
        }
    }

    /// Zoom, quiet in the corner.
    fn corner(&mut self, ui: &mut Ui, s: &Session, room: Rect) {
        let rect = Rect::from_min_max(room.max - vec2(260.0, 38.0), room.max - vec2(12.0, 8.0));
        let at = room.center();
        inside(ui, "zoom", rect, Layout::right_to_left(Align::Center), |ui| {
            ui.spacing_mut().item_spacing.x = 2.0;
            if Button::icon_only(Icon::Plus, tr("Closer")).show(ui).clicked() {
                self.view.zoom_at(room, at, 1.25);
            }
            let t = format!("{}%", (self.view.zoom() * 100.0).round());
            if Button::new(&t).kind(Kind::Quiet).tip(tr("Real size"), "").show(ui).clicked() {
                self.view.zoom_at(room, at, 1.0 / self.view.zoom());
            }
            if Button::icon_only(Icon::Minus, tr("Further away")).show(ui).clicked() {
                self.view.zoom_at(room, at, 0.8);
            }
            let bounds = self.bounds(s);
            let seen = Rect::from_min_max(self.view.to_board(room, room.min), self.view.to_board(room, room.max));
            if bounds.is_finite()
                && !seen.contains_rect(bounds)
                && Button::new(tr("Show all"))
                    .kind(Kind::Quiet)
                    .tip(tr("All cards in the window"), "")
                    .show(ui)
                    .clicked()
            {
                self.view.show_all(room.size(), bounds);
            }
        });
    }

    // ---- one card ------------------------------------------------------------------------------------------------

    fn lay(&self, ui: &Ui, s: &Session, c: &Card, z: f32) -> Laid {
        let p = pal(ui);
        let w = (CARD.x - 2.0 * PAD) * z;
        let picture = c.picture.as_ref().map(|n| self.pictures.size(n, (CARD.x - 16.0) * z, TALL * z));
        let title_y = picture.map_or(11.0 * z, |s| s.y + 18.0 * z);
        let title = wrapped(ui, &c.title, font(Face::Semibold, 13.0 * z), p.ink, w, 3, 19.0 * z);
        let text = wrapped(ui, &c.text, font(Face::Regular, 13.0 * z), p.ink, w, 14, RULE * z);
        let rule_y = title_y + title.size().y.max(19.0 * z) + 5.0 * z;
        let mut h = match (picture.is_some(), c.title.is_empty(), c.text.is_empty()) {
            (true, true, true) => title_y - 10.0 * z,
            (true, false, true) => rule_y,
            _ => rule_y + 3.0 * z + text.size().y,
        } + 12.0 * z;
        let number = c.scene.and_then(|id| scene_number(s, id));
        if number.is_some() {
            h += 20.0 * z;
        }
        if picture.is_none() {
            h = h.max(CARD.y * z);
        }
        let foot = number.map(|n| {
            let g = sa_kit::line(ui, &trf("In Scene {}", &[&n]), font(Face::Regular, 11.0 * z), p.ink2, w);
            (h - 23.0 * z, g)
        });
        Laid { size: vec2(CARD.x * z, h), picture, title, title_y, rule_y, text, foot }
    }

    fn sheet(&self, ui: &Ui, rect: Rect, color: PaperColor, up: bool, l: &Laid, c: &Card) {
        let p = pal(ui);
        let z = self.view.zoom();
        let round = CornerRadius::same((2.5 * z).round() as u8);
        let dark = if p.dark { 2.4 } else { 1.0 };
        let shade = |y: i8, blur: u8, a: f32| {
            let color = Color32::from_black_alpha((a * dark) as u8);
            ui.painter().add(egui::Shadow { offset: [0, y], blur, spread: 0, color }.as_shape(rect, round));
        };
        shade(1, 2, 42.0);
        if up {
            shade(8, 22, 52.0);
        } else {
            shade(2, 7, 22.0);
        }
        ui.painter().rect_filled(rect, round, paper(ui, color));
        if let (Some(size), Some(name)) = (l.picture, &c.picture) {
            let at = Rect::from_center_size(pos2(rect.center().x, rect.top() + 8.0 * z + size.y / 2.0), size);
            match self.pictures.get(name) {
                Some(t) => {
                    let uv = Rect::from_min_max(Pos2::ZERO, pos2(1.0, 1.0));
                    ui.painter().image(t.id(), at, uv, Color32::WHITE);
                }
                None => {
                    ui.painter().rect_filled(at, 0.0, p.hover);
                    sa_kit::paint_icon(ui, Icon::Picture, at, 20.0 * z, p.ink3);
                }
            }
        } else {
            // an index card is ruled: a stronger line under the title, faint ones for the text
            let ink = |a: f32| p.ink.gamma_multiply(a);
            let x = rect.x_range();
            let mut y = rect.top() + l.rule_y;
            ui.painter().hline(x, y, Stroke::new(1.0, ink(0.26)));
            let low = rect.top() + l.foot.as_ref().map_or(l.size.y - 8.0 * z, |f| f.0);
            loop {
                y += RULE * z;
                if y > low {
                    break;
                }
                ui.painter().hline(x, y, Stroke::new(1.0, ink(0.07)));
            }
        }
    }

    fn card(&mut self, ui: &mut Ui, s: &Session, c: &Card, rect: Rect, room: Rect, todo: &mut Option<(Id, Todo)>) {
        let p = pal(ui);
        let z = self.view.zoom();
        let r = ui.interact(rect, Slot::unique(("plan-card", c.id.0)), Sense::click_and_drag());
        let name = match (&c.title, &c.text, &c.picture) {
            (t, x, _) if !t.is_empty() || !x.is_empty() => format!("{t}. {x}"),
            (_, _, Some(n)) => trf("Picture: {}", &[n]),
            _ => tr("Empty card").to_owned(),
        };
        r.widget_info(|| WidgetInfo::selected(Role::Button, true, self.chosen == Some(c.id), &name));
        let l = self.lay(ui, s, c, z);
        let up = self.drag.as_ref().is_some_and(|d| d.id == c.id);
        self.sheet(ui, rect, c.color, up, &l, c);
        if self.chosen == Some(c.id) || r.has_focus() {
            let k = if r.has_focus() && self.chosen != Some(c.id) { p.app } else { p.ink };
            ui.painter().rect_stroke(rect, CornerRadius::same(3), Stroke::new(1.5, k), StrokeKind::Outside);
        }
        let x = rect.left() + PAD * z;
        ui.painter().galley(pos2(x, rect.top() + l.title_y), l.title, p.ink);
        ui.painter().galley(pos2(x, rect.top() + l.rule_y + 3.0 * z), l.text, p.ink);
        if let Some((y, g)) = l.foot {
            let foot = Rect::from_min_size(pos2(x, rect.top() + y), g.size());
            let r = ui.interact(foot.expand(3.0 * z), r.id.with("scene"), Sense::click());
            r.widget_info(|| WidgetInfo::labeled(Role::Link, true, tr("Show the scene in the script")));
            let color = if r.hovered() || r.has_focus() { p.app } else { p.ink2 };
            ui.painter().galley_with_override_text_color(foot.min, g, color);
            if r.clicked() {
                *todo = Some((c.id, Todo::Open));
            }
            r.on_hover_cursor(CursorIcon::PointingHand);
        }

        if s.is_read_only() {
            return;
        }
        if r.clicked() {
            self.chosen = Some(c.id);
            ui.ctx().memory_mut(|m| m.request_focus(r.id));
        }
        if r.double_clicked() {
            let low = r.interact_pointer_pos().is_some_and(|q| q.y > rect.top() + l.rule_y);
            *todo = Some((c.id, Todo::Edit { text: low }));
        }
        if r.drag_started()
            && let Some(from) = ui.input(|i| i.pointer.press_origin())
        {
            self.chosen = Some(c.id);
            let from = self.view.to_board(room, from);
            self.drag = Some(Carried { id: c.id, by: Vec2::ZERO, from, now: now(s) });
        }
        if r.has_focus() {
            let (enter, gone, by) = ui.input(|i| {
                let n = |k| i.num_presses(k) as f32;
                let by = vec2(n(Key::ArrowRight) - n(Key::ArrowLeft), n(Key::ArrowDown) - n(Key::ArrowUp));
                (i.key_pressed(Key::Enter), i.key_pressed(Key::Backspace) || i.key_pressed(Key::Delete), by * 10.0)
            });
            // the arrows move the card, not the keyboard to the next one
            ui.memory_mut(|m| m.set_focus_lock_filter(r.id, arrows()));
            if by != Vec2::ZERO {
                *todo = Some((c.id, Todo::Move(by)));
            } else if enter {
                *todo = Some((c.id, Todo::Edit { text: false }));
            } else if gone {
                *todo = Some((c.id, Todo::Delete));
            }
        }
        right_menu(&r, 212.0, |ui| {
            ui.horizontal(|ui| {
                ui.add_space(6.0);
                if let Some(k) = swatches(ui, c.color) {
                    *todo = Some((c.id, Todo::Color(k)));
                    ui.close();
                }
            });
            menu_line(ui);
            if menu_item(ui, tr("Edit"), "⏎", None, true) {
                *todo = Some((c.id, Todo::Edit { text: false }));
            }
            if menu_item(ui, tr("Make a copy"), "", None, true) {
                *todo = Some((c.id, Todo::Copy));
            }
            if c.scene.is_some_and(|id| scene_number(s, id).is_some())
                && menu_item(ui, tr("Show the scene in the script"), "", None, true)
            {
                *todo = Some((c.id, Todo::Open));
            }
            if menu_item(ui, tr("Delete card"), "⌫", None, true) {
                *todo = Some((c.id, Todo::Delete));
            }
        });
    }

    /// Under the chosen card: its paper, and where it can go.
    fn tools(&mut self, ui: &mut Ui, s: &Session, c: &Card, room: Rect, todo: &mut Option<(Id, Todo)>) {
        if s.is_read_only() {
            return;
        }
        let p = pal(ui);
        let r = self.rect(c);
        let card = Rect::from_min_size(self.view.to_screen(room, r.min), r.size() * self.view.zoom());
        if !card.intersects(room) {
            return;
        }
        let size = vec2(392.0, 38.0);
        let below = card.bottom() + 8.0;
        let y = if below + size.y < room.bottom() - 4.0 { below } else { card.top() - 8.0 - size.y };
        let x = card.left().min(room.right() - size.x - 8.0).max(room.left() + 8.0);
        let bar = Rect::from_min_size(pos2(x, y.max(room.top() + 4.0)), size);
        // over the cards beneath it
        ui.interact(bar, ui.scope_id().with("tools"), Sense::click_and_drag());
        let round = CornerRadius::same(8);
        ui.painter().add(p.popup_shadow().as_shape(bar, round));
        ui.painter().rect(bar, round, p.raised, Stroke::new(1.0, p.line), StrokeKind::Inside);
        inside(ui, "card-tools", bar.shrink2(vec2(8.0, 0.0)), Layout::left_to_right(Align::Center), |ui| {
            ui.spacing_mut().item_spacing.x = 4.0;
            if let Some(k) = swatches(ui, c.color) {
                *todo = Some((c.id, Todo::Color(k)));
            }
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                ui.spacing_mut().item_spacing.x = 2.0;
                if Button::icon_only(Icon::Trash, tr("Delete card")).show(ui).clicked() {
                    *todo = Some((c.id, Todo::Delete));
                }
                let words = !(c.title.trim().is_empty() && c.text.trim().is_empty());
                let b = Button::new(tr("Send to script")).kind(Kind::Quiet).menu().enabled(words);
                let b = b.tip(tr("The card's text becomes the summary of a scene"), "").show(ui);
                menu(&b, 330.0, |ui| {
                    if menu_item(ui, tr("A new scene at the end"), "", None, true) {
                        *todo = Some((c.id, Todo::Send(None)));
                    }
                    if s.scenes().is_empty() {
                        return;
                    }
                    menu_line(ui);
                    ui.horizontal(|ui| {
                        ui.add_space(8.0);
                        note(ui, tr("The summary of"));
                    });
                    ScrollArea::vertical().max_height(260.0).show_rows(ui, 24.0, s.scenes().len(), |ui, rows| {
                        for x in &s.scenes()[rows] {
                            let head = &s.paras()[x.paras.start];
                            let has = head.scene.as_ref().is_some_and(|i| !i.summary.trim().is_empty());
                            let t = format!("{}  {}", x.number, head.shown().trim());
                            let hint = if has { tr("has one") } else { "" };
                            if menu_item(ui, &t, hint, Some(c.scene == Some(x.id)), true) {
                                *todo = Some((c.id, Todo::Send(Some(x.id))));
                            }
                        }
                    });
                });
            });
        });
    }

    fn run(&mut self, ui: &Ui, s: &mut Session, id: Id, t: Todo, out: &mut Vec<Event>) {
        let Some(c) = s.side().cards.iter().find(|c| c.id == id).cloned() else { return };
        match t {
            Todo::Edit { text } => {
                self.write(s);
                self.come_near(&c);
                let base = (c.title.clone(), c.text.clone());
                let typed = ui.input(|i| i.time);
                self.chosen = Some(id);
                self.edit =
                    Some(Edit { card: c, fresh: false, base, typed, started: false, text_first: text, now: now(s) });
            }
            Todo::Color(k) => s.edit_side("Card colour", |x| {
                x.cards.iter_mut().filter(|c| c.id == id).for_each(|c| c.color = k);
            }),
            Todo::Move(by) => s.edit_side("Move card", |x| {
                x.cards.iter_mut().filter(|c| c.id == id).for_each(|c| (c.x, c.y) = (c.x + by.x, c.y + by.y));
            }),
            Todo::Copy => {
                let new = s.new_id();
                s.edit_side("Copy card", |x| {
                    x.cards.push(Card { id: new, x: c.x + GAP, y: c.y + GAP, scene: None, ..c });
                });
                self.chosen = Some(new);
            }
            Todo::Delete => {
                s.edit_side("Delete card", |x| x.cards.retain(|c| c.id != id));
                self.said = Some(Said::new(tr("Card deleted.").into(), s));
            }
            Todo::Send(to) => {
                let had = to
                    .and_then(|id| s.project().find(id))
                    .and_then(|p| p.scene.as_ref())
                    .is_some_and(|i| !i.summary.is_empty());
                let Some(scene) = s.send_card(id, to) else { return };
                let n = scene_number(s, scene).unwrap_or_default();
                let t = match (to, had) {
                    (None, _) => trf("Scene {} is new at the end, with this card as its summary.", &[&n]),
                    (_, true) => trf("This card replaced the summary of Scene {}.", &[&n]),
                    _ => trf("This card is the summary of Scene {}.", &[&n]),
                };
                self.said = Some(Said::new(t, s));
            }
            Todo::Open => {
                if c.scene.is_some_and(|x| s.go_to(x)) {
                    out.push(Event::Reveal);
                }
            }
        }
    }

    fn carry(&mut self, ui: &Ui, s: &mut Session, room: Rect) {
        let Some(d) = &mut self.drag else { return };
        let (esc, up, down, q) = ui.input(|i| {
            (
                i.key_pressed(Key::Escape),
                i.pointer.primary_released(),
                i.pointer.primary_down(),
                i.pointer.interact_pos(),
            )
        });
        if esc || d.now != now(s) {
            self.drag = None;
            return;
        }
        ui.ctx().set_cursor_icon(CursorIcon::Grabbing);
        if let Some(q) = q {
            // held at the edge, the table moves on under the card
            let edge = |low: f32, high: f32, at: f32| (low + 28.0 - at).max(0.0) - (at - high + 28.0).max(0.0);
            let to = vec2(edge(room.left(), room.right(), q.x), edge(room.top(), room.bottom(), q.y));
            if down && to != Vec2::ZERO && d.by.length() > 8.0 {
                let time = ui.input(|i| i.stable_dt).min(0.05);
                self.view.pan += to.clamp(Vec2::splat(-40.0), Vec2::splat(40.0)) * 18.0 * time;
                ui.ctx().request_repaint();
            }
            d.by = self.view.to_board(room, q) - d.from;
        }
        if up {
            let (id, by) = (d.id, d.by);
            self.drag = None;
            if by.length() < 0.5 {
                return;
            }
            s.edit_side("Move card", |x| {
                // the card that was moved lies on top
                if let Some(i) = x.cards.iter().position(|c| c.id == id) {
                    let mut c = x.cards.remove(i);
                    (c.x, c.y) = ((c.x + by.x).round(), (c.y + by.y).round());
                    x.cards.push(c);
                }
            });
        } else if !down {
            self.drag = None;
        }
    }

    // ---- writing on a card ---------------------------------------------------------------------------------------

    /// So close that the text on a card can be read, with all of the card in view.
    fn come_near(&mut self, c: &Card) {
        let Some(room) = self.room else { return };
        let r = self.rect(c);
        if self.view.zoom() < 0.75 {
            let at = self.view.to_screen(room, r.center());
            self.view.zoom_at(room, at, 1.0 / self.view.zoom());
        }
        self.view.see(room, r);
    }

    fn begin(&mut self, ui: &Ui, s: &mut Session, at: Pos2) {
        self.write(s);
        let card = Card { id: s.new_id(), x: at.x.round(), y: at.y.round(), ..Card::default() };
        self.come_near(&card);
        let typed = ui.input(|i| i.time);
        let base = Default::default();
        self.chosen = None;
        self.edit = Some(Edit { card, fresh: true, base, typed, started: false, text_first: false, now: now(s) });
    }

    /// What is on the card so far goes into the script, as one Undo step. An empty new card is not kept.
    fn write(&mut self, s: &mut Session) {
        let Some(e) = &mut self.edit else { return };
        let text = (e.card.title.trim().to_owned(), e.card.text.trim_end().to_owned());
        if text == e.base || s.is_read_only() {
            return;
        }
        let c = Card { title: text.0.clone(), text: text.1.clone(), ..e.card.clone() };
        if e.fresh {
            s.edit_side("New card", |x| x.cards.push(c));
        } else {
            s.edit_side("Edit card", |x| {
                x.cards.iter_mut().filter(|o| o.id == c.id).for_each(|o| {
                    (o.title, o.text) = (c.title.clone(), c.text.clone());
                });
            });
        }
        (e.fresh, e.base, e.now) = (false, text, now(s));
    }

    fn writing(&mut self, ui: &mut Ui, s: &mut Session, room: Rect) {
        let Some(e) = &mut self.edit else { return };
        if e.now != now(s) {
            // Undo, or a change from elsewhere: what the script has is right
            let there = s.side().cards.iter().find(|c| c.id == e.card.id);
            if !e.fresh && there.is_none_or(|c| (&c.title, &c.text) != (&e.base.0, &e.base.1)) {
                self.edit = None;
                return;
            }
            e.now = now(s);
        }
        let p = pal(ui);
        let z = self.view.zoom();
        let (slot, mut card) = (Slot::unique(("plan-card-edit", e.card.id.0)), e.card.clone());
        // the hints take room too
        if card.title.is_empty() {
            card.title = " ".into();
        }
        let l = self.lay(ui, s, &card, z);
        let rect = Rect::from_min_size(self.view.to_screen(room, pos2(card.x, card.y)), l.size);
        self.sheet(ui, rect, card.color, true, &l, &card);
        ui.painter().rect_stroke(rect, CornerRadius::same(3), Stroke::new(1.5, p.app), StrokeKind::Outside);
        ui.interact(rect, slot, Sense::click_and_drag());

        let Some(e) = &mut self.edit else { return };
        let (title, text) = (slot.with("title"), slot.with("text"));
        let left = rect.left() + PAD * z;
        let w = (CARD.x - 2.0 * PAD) * z;
        let place = |ui: &mut Ui, y: f32, h: f32, t: &mut String, f: Lined| {
            let r = Rect::from_min_size(pos2(left, y), vec2(w, h));
            inside(ui, f.name, r, Layout::top_down(Align::Min), |ui| f.show(ui, t))
        };
        let lined = |id: Slot, face: Face, line: f32, name: &'static str| {
            let (font, line_height) = (font(face, 13.0 * z), line * z);
            Lined { id, font, line_height, name, hint: name, enter: true }
        };
        // Return in the title goes on to the text
        let next =
            ui.memory(|m| m.has_focus(title)) && ui.input_mut(|i| i.consume_key(egui::Modifiers::NONE, Key::Enter));
        let f = lined(title, Face::Semibold, 19.0, tr("Title"));
        let a = place(ui, rect.top() + l.title_y, l.rule_y - l.title_y, &mut e.card.title, f);
        let f = lined(text, Face::Regular, RULE, tr("What happens"));
        let b = place(ui, rect.top() + l.rule_y + 3.0 * z, l.text.size().y, &mut e.card.text, f);
        let time = ui.input(|i| i.time);
        if a.changed() || b.changed() {
            e.typed = time;
            self.view.see(room, Rect::from_min_size(pos2(e.card.x, e.card.y), l.size / z));
        }
        if !e.started {
            e.started = true;
            let (id, t) = if e.text_first { (text, &e.card.text) } else { (title, &e.card.title) };
            put_cursor(ui.ctx(), id, t);
        } else if next {
            put_cursor(ui.ctx(), text, &e.card.text);
        }
        let (away, out) = ui.input(|i| {
            let away = i.pointer.any_pressed() && i.pointer.interact_pos().is_some_and(|q| !rect.contains(q));
            (away, i.key_pressed(Key::Escape) || (i.modifiers.command && i.key_pressed(Key::Enter)))
        });
        let open = (e.card.title.trim(), e.card.text.trim_end()) != (&e.base.0, &e.base.1);
        if away || out {
            let id = e.card.id;
            self.write(s);
            self.edit = None;
            self.chosen = (!away && s.side().cards.iter().any(|c| c.id == id)).then_some(id);
        } else if open && time - e.typed > PAUSE {
            self.write(s);
        } else if open {
            ui.ctx().request_repaint_after_secs(PAUSE as f32 + 0.05);
        }
    }

    // ---- what the AI made ----------------------------------------------------------------------------------------

    fn tray(&mut self, ui: &mut Ui, s: &mut Session, ai: &mut Ai, rect: Rect) {
        let p = pal(ui);
        ui.painter().rect_filled(rect, 0.0, p.panel);
        ui.painter().vline(rect.left() + 0.5, rect.y_range(), Stroke::new(1.0, p.line));
        ui.painter().hline(rect.x_range(), rect.top() + 0.5, Stroke::new(1.0, p.line));
        let ticked = ai.cards.iter().filter(|c| c.keep).count();
        let top = Rect::from_min_size(rect.min + vec2(16.0, 10.0), vec2(rect.width() - 32.0, 40.0));
        inside(ui, "tray-top", top, Layout::top_down(Align::Min), |ui| {
            ui.spacing_mut().item_spacing.y = 2.0;
            let g = sa_kit::line(
                ui,
                &many(ai.cards.len(), "{} card from the AI", "{} cards from the AI"),
                font(Face::Semibold, 13.0),
                p.ai,
                240.0,
            );
            let (r, _) = ui.allocate_exact_size(g.size(), Sense::hover());
            say(ui, r, ui.scope_id().with("n"), tr("Cards from the AI"));
            ui.painter().galley(r.min, g, p.ai);
            note(ui, tr("Tick the ones to keep."));
        });
        let foot = Rect::from_min_max(pos2(rect.left() + 16.0, rect.bottom() - 46.0), rect.max - vec2(16.0, 6.0));
        let list =
            Rect::from_min_max(pos2(rect.left() + 1.0, top.bottom() + 6.0), pos2(rect.right(), foot.top() - 4.0));
        inside(ui, "tray-list", list, Layout::top_down(Align::Min), |ui| {
            ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
                ui.spacing_mut().item_spacing.y = 10.0;
                for c in &mut ai.cards {
                    let w = rect.width() - 32.0;
                    let title = wrapped(ui, &c.title, font(Face::Semibold, 13.0), p.ink, w - 50.0, 3, 18.0);
                    let text = wrapped(ui, &c.text, font(Face::Regular, 13.0), p.ink, w - 50.0, 12, 18.0);
                    let h = title.size().y + text.size().y + 24.0;
                    let (row, r) = ui.allocate_exact_size(vec2(rect.width() - 1.0, h), Sense::click());
                    let card = Rect::from_min_size(row.min + vec2(15.0, 0.0), vec2(w, h));
                    r.widget_info(|| {
                        WidgetInfo::selected(Role::CheckBox, true, c.keep, format!("{}. {}", c.title, c.text))
                    });
                    if r.clicked() {
                        c.keep = !c.keep;
                    }
                    ui.painter().rect_filled(
                        card,
                        CornerRadius::same(3),
                        if r.hovered() { p.ai_soft } else { p.paper },
                    );
                    dashed(ui, card);
                    if r.has_focus() {
                        ui.painter().rect_stroke(
                            card,
                            CornerRadius::same(3),
                            Stroke::new(2.0, p.app),
                            StrokeKind::Outside,
                        );
                    }
                    tick(ui, card.min + vec2(20.0, 20.0), c.keep);
                    let at = card.min + vec2(38.0, 11.0);
                    let th = title.size().y;
                    ui.painter().galley(at, title, p.ink);
                    ui.painter().galley(at + vec2(0.0, th + 2.0), text, p.ink);
                }
                ui.add_space(4.0);
            });
        });
        inside(ui, "tray-foot", foot, Layout::left_to_right(Align::Center), |ui| {
            let t = if ticked == 0 { tr("Keep").to_owned() } else { many(ticked, "Keep {} card", "Keep {} cards") };
            if Button::new(&t).kind(Kind::Ai).enabled(ticked > 0 && !s.is_read_only()).show(ui).clicked() {
                self.keep_cards(s, ai);
            } else if ticked == 0 {
                if Button::new(tr("Tick all")).kind(Kind::Quiet).show(ui).clicked() {
                    ai.cards.iter_mut().for_each(|c| c.keep = true);
                }
            }
            if Button::new(tr("Discard all")).kind(Kind::Quiet).show(ui).clicked() {
                ai.cards.clear();
            }
        });
    }

    /// The ticked cards go on the table, in one Undo step; the others wait on.
    fn keep_cards(&mut self, s: &mut Session, ai: &mut Ai) {
        let (keep, rest): (Vec<_>, Vec<_>) = std::mem::take(&mut ai.cards).into_iter().partition(|c| c.keep);
        ai.cards = rest;
        let room = self.room.unwrap_or(Rect::from_min_size(Pos2::ZERO, vec2(1000.0, 400.0)));
        let places = self.free(s, room, keep.len());
        let n = keep.len();
        let new: Vec<Card> = keep
            .into_iter()
            .zip(places)
            .map(|(c, at)| Card { id: s.new_id(), title: c.title, text: c.text, x: at.x, y: at.y, ..Card::default() })
            .collect();
        let kept = new.iter().fold(Rect::NOTHING, |r, c| r.union(self.rect(c)));
        s.edit_side("Keep cards", |x| x.cards.extend(new));
        let seen = Rect::from_min_max(self.view.to_board(room, room.min), self.view.to_board(room, room.max));
        if !seen.contains_rect(kept) {
            self.view.show_all(room.size(), self.bounds(s));
        }
        self.said = Some(Said::new(many(n, "{} card is on the board.", "{} cards are on the board."), s));
    }
}

enum Todo {
    Edit {
        /// The text rather than the title.
        text: bool,
    },
    Color(PaperColor),
    Move(Vec2),
    Copy,
    Delete,
    Send(Option<Id>),
    Open,
}

fn arrows() -> egui::EventFilter {
    egui::EventFilter { horizontal_arrows: true, vertical_arrows: true, ..Default::default() }
}

fn scene_number(s: &Session, id: Id) -> Option<String> {
    s.scenes().iter().find(|x| x.id == id).map(|x| x.number.clone())
}

/// The box of a tick, centred on a point.
fn tick(ui: &Ui, at: Pos2, on: bool) {
    let p = pal(ui);
    let b = Rect::from_center_size(at, vec2(15.0, 15.0));
    let (fill, edge) = if on { (p.ai, p.ai) } else { (p.field, p.ink3) };
    ui.painter().rect(b, CornerRadius::same(4), fill, Stroke::new(1.0, edge), StrokeKind::Inside);
    if on {
        sa_kit::paint_icon(ui, Icon::Check, b, 9.0, if p.dark { p.desk } else { Color32::WHITE });
    }
}

#[cfg(test)]
impl Board {
    pub fn keep(&mut self, s: &mut Session, ai: &mut Ai) {
        self.keep_cards(s, ai);
    }
}
