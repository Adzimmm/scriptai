//! The Scenes view: the script as a list of scenes, as cards, or both.

use crate::Event;
use crate::drag::{self, Drag};
use crate::map::{new_scene, scroll};
use crate::parts::{Said, Seen, at, many, menu_name, paper, row_menu, say, show_said, swatches, time_to_keep, wrapped};
use egui::{Align, Color32, CursorIcon, Id, Key, Layout, Modifiers, Rect, Response, Role, Sense, Stroke, StrokeKind};
use egui::{Popup, TextEdit, Ui, UiBuilder, Vec2, WidgetInfo, pos2, vec2};
use sa_element::clock;
use sa_kit::{Button, Face, Field, Icon, font, line, menu_item, menu_line, paint_icon, pal, segmented, tr, trf};
use sa_model::{Id as ScriptId, PaperColor};
use sa_page::eighths_text;
use sa_session::{SceneRow, Session};
use std::rc::Rc;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum Mode {
    #[default]
    List,
    Cards,
    Both,
}

/// The Scenes view: List, Cards or Both.
#[derive(Default)]
pub struct Scenes {
    mode: Mode,
    seen: Seen,
    tall: Rc<Vec<f32>>,
    /// What `tall` was worked out for: the rows and the width.
    tall_for: (usize, f32),
    /// The scene the list and the cards were last scrolled to.
    here: [Option<ScriptId>; 2],
    drag: Option<Drag>,
    /// The drag began on a card.
    on_card: bool,
    said: Option<Said>,
    summary: Option<Summary>,
    label: Option<Label>,
}

/// The summary being written.
struct Summary {
    id: ScriptId,
    card: bool,
    text: String,
    base: String,
    typed: f64,
    started: bool,
}

/// The label in an open menu.
struct Label {
    id: ScriptId,
    text: String,
    shown: bool,
}

enum Todo {
    Open,
    New,
    Color(PaperColor),
    /// On its card, not in the list.
    Summary(bool),
    Up,
    Down,
    Delete,
}

/// A scene and where it is drawn.
struct Spot<'a> {
    row: &'a SceneRow,
    i: usize,
    rect: Rect,
    chosen: bool,
    over: bool,
}

const HEAD: f32 = 56.0;
/// The left edge of the title, the numbers and the cards, and the right edge of the times.
const SIDE: f32 = 24.0;
/// Left of a row's text, after its number.
const TEXT: f32 = 60.0;
const LINE: f32 = 18.0;
const CARD: Vec2 = vec2(216.0, 172.0);
const GAP: f32 = 20.0;

/// Where the columns of a row of this width are, from its left edge.
struct Cols {
    text: f32,
    /// Left edge and width. Names and pages are left out when it is narrow (the cards show them).
    names: Option<(f32, f32)>,
    pages: Option<f32>,
    time: f32,
}

impl Cols {
    fn new(w: f32) -> Cols {
        let time = w - SIDE;
        let pages = (w >= 420.0).then_some(time - 60.0);
        let room = pages.unwrap_or(time) - 66.0 - TEXT;
        if w < 700.0 {
            return Cols { text: room, names: None, pages, time };
        }
        // longer lines are hard to read
        let text = (room * 0.66).min(680.0);
        Cols { text, names: Some((TEXT + text + SIDE, room - text - SIDE)), pages, time }
    }
}

/// How the cards stand: as many in a line as fit, made wider to fill it.
struct Grid {
    cols: usize,
    card: Vec2,
    step: Vec2,
}

impl Grid {
    fn new(w: f32) -> Grid {
        let room = w - 2.0 * SIDE + GAP;
        let cols = ((room / (CARD.x + GAP)) as usize).max(1);
        let card = vec2(room / cols as f32 - GAP, CARD.y);
        Grid { cols, card, step: card + vec2(GAP, GAP) }
    }
    fn at(&self, i: usize) -> Rect {
        let min = pos2((i % self.cols) as f32 * self.step.x, (i / self.cols) as f32 * self.step.y);
        Rect::from_min_size(min, self.card)
    }
    /// Where a card let go here would stand: before the one whose left edge is nearest (`n` = last).
    fn before(&self, x: f32, y: f32, n: usize) -> usize {
        let row = (y / self.step.y).floor().max(0.0) as usize;
        let col = (x / self.step.x).round().clamp(0.0, self.cols as f32) as usize;
        (row * self.cols + col).min(n)
    }
}

impl Scenes {
    pub fn show(&mut self, ui: &mut Ui, s: &mut Session) -> Vec<Event> {
        let mut out = Vec::new();
        let p = pal(ui);
        let all = ui.available_rect_before_wrap();
        ui.allocate_rect(all, Sense::hover());
        ui.painter().rect_filled(all, 0.0, p.panel);
        ui.spacing_mut().scroll.fade.strength = 0.0;
        undo_keys(ui, s);
        self.seen.read(s);
        let rows = self.seen.rows.clone();
        let mut todo = None;

        let head = Rect::from_min_size(all.min, vec2(all.width(), HEAD));
        self.head(ui, s, &rows, head, &mut out);
        let foot = if self.said.is_some() { 30.0 } else { 0.0 };
        let body = Rect::from_min_max(pos2(all.left(), head.bottom()), pos2(all.right(), all.bottom() - foot));
        if let Some(l) = &mut self.label {
            l.shown = false;
        }
        if rows.is_empty() {
            let mid = pos2(body.center().x, body.top() + (body.height() * 0.38).min(220.0));
            let t = tr("No scenes yet. Each Scene Heading in the script makes one.");
            let rect = sa_kit::paint_text(ui, mid, egui::Align2::CENTER_CENTER, t, font(Face::Regular, 13.0), p.ink2);
            say(ui, rect, ui.scope_id().with("no-scenes"), t);
        } else {
            let (list, cards) = match self.mode {
                Mode::List => (Some(body), None),
                Mode::Cards => (None, Some(body)),
                // one above the other when there is no room side by side
                Mode::Both if body.width() < 640.0 => {
                    let y = body.top() + (body.height() * 0.5).round();
                    (Some(body.with_max_y(y)), Some(body.with_min_y(y)))
                }
                Mode::Both => {
                    let x = body.left() + (body.width() * 0.5).round();
                    (Some(body.with_max_x(x)), Some(body.with_min_x(x)))
                }
            };
            if let Some(r) = list {
                let b = UiBuilder::new().id_salt("scene-list").max_rect(r).layout(Layout::top_down(Align::Min));
                todo = ui.scope_builder(b, |ui| self.list(ui, s, &rows, r)).inner;
            }
            if let Some(r) = cards {
                let b = UiBuilder::new().id_salt("scene-cards").max_rect(r).layout(Layout::top_down(Align::Min));
                todo = ui.scope_builder(b, |ui| self.cards(ui, s, &rows, r)).inner.or(todo);
                if r.left() > body.left() {
                    ui.painter().vline(r.left() + 0.5, r.y_range(), Stroke::new(1.0, p.line));
                }
            }
            todo = todo.or_else(|| self.keys(ui, s, &rows));
        }
        self.keep_label(ui, s);
        if let Some((i, t)) = todo {
            self.run(s, &rows, i, t, &mut out);
        }
        if let Some(d) = self.drag {
            drag::beside_pointer(ui, s, d, rows.get(d.from).map_or("", |r| &r.heading));
        }
        drag::finish(ui, &mut self.drag, s);
        show_said(ui, &mut self.said, all.with_min_y(all.bottom() - 30.0), s);
        out
    }

    fn head(&mut self, ui: &mut Ui, s: &mut Session, rows: &[SceneRow], rect: Rect, out: &mut Vec<Event>) {
        let p = pal(ui);
        let inside = rect.shrink2(vec2(SIDE, 0.0));
        let b = UiBuilder::new().id_salt("scenes-tools").max_rect(inside).layout(Layout::right_to_left(Align::Center));
        let tools = ui.scope_builder(b, |ui| {
            ui.spacing_mut().item_spacing.x = 12.0;
            let new = if rect.width() < 520.0 {
                Button::icon_only(Icon::Plus, tr("New scene"))
            } else {
                Button::new(tr("New scene")).icon(Icon::Plus)
            };
            let new = new.enabled(!s.is_read_only()).tip(tr("New scene after the chosen one"), "");
            if new.show(ui).clicked() {
                self.commit(s);
                new_scene(s, s.scene_here());
                out.push(Event::Reveal);
            }
            let kinds = [(Mode::List, tr("List")), (Mode::Cards, tr("Cards")), (Mode::Both, tr("Both"))];
            if segmented(ui, &mut self.mode, &kinds) {
                self.commit(s);
                self.summary = None;
                self.here = [None, None];
            }
        });
        let room = tools.response.rect.left() - inside.left() - 16.0;
        let name = line(ui, tr("Scenes"), font(Face::Semibold, 17.0), p.ink, room);
        let y = rect.center().y + 1.0;
        let w = at(ui, inside.left(), y, false, name);
        if !rows.is_empty() {
            let all = [
                many(rows.len(), "{} scene", "{} scenes"),
                many(s.layout().pages.len(), "{} page", "{} pages"),
                clock(s.total_seconds()),
            ];
            let x = inside.left() + w + 12.0;
            // as many of them as fit, none cut
            for n in [3, 2, 1] {
                let t = all[..n].join(", ");
                let g = line(ui, &t, font(Face::Regular, 13.0), p.ink2, f32::INFINITY);
                if w + 12.0 + g.size().x <= room {
                    let gw = at(ui, x, y, false, g);
                    let rect = Rect::from_min_size(pos2(x, y - 10.0), vec2(gw, 20.0));
                    say(ui, rect, ui.scope_id().with("totals"), &t);
                    break;
                }
            }
        }
    }

    // ---- the list ------------------------------------------------------------------------------------------------

    fn heights(&mut self, ui: &Ui, rows: &Rc<Vec<SceneRow>>, w: f32) {
        let now = (Rc::as_ptr(rows) as usize, w);
        // the draft of a summary may be taller than what the script has
        let writing = self.summary.as_ref().filter(|e| !e.card);
        if self.tall_for == now && writing.is_none() {
            return;
        }
        let cols = Cols::new(w);
        let tall = |r: &SceneRow| {
            let (text, most) = match writing.filter(|e| e.id == r.id) {
                Some(e) => (e.text.as_str(), usize::MAX),
                None if r.summary.is_empty() => (r.first_action.as_str(), 1),
                None => (r.summary.as_str(), usize::MAX),
            };
            let h = wrapped(ui, text, font(Face::Regular, 13.0), pal(ui).ink, cols.text, most).size().y.max(LINE);
            (12.0 + LINE + 3.0 + h + 13.0).round()
        };
        self.tall = Rc::new(rows.iter().map(tall).collect());
        // worked out once more when the writing ends
        self.tall_for = if writing.is_some() { (0, 0.0) } else { now };
    }

    fn list(&mut self, ui: &mut Ui, s: &mut Session, rows: &Rc<Vec<SceneRow>>, rect: Rect) -> Option<(usize, Todo)> {
        let p = pal(ui);
        let cols = Cols::new(rect.width());
        // names of the columns
        let top = Rect::from_min_size(rect.min, vec2(rect.width(), 22.0));
        let small = |t: &'static str| line(ui, t, font(Face::Regular, 11.0), p.ink3, 120.0);
        let y = top.center().y - 3.0;
        at(ui, rect.left() + SIDE, y, false, small(tr("Scene")));
        if let Some((x, _)) = cols.names {
            at(ui, rect.left() + x, y, false, small(tr("Characters")));
        }
        if let Some(x) = cols.pages {
            at(ui, rect.left() + x, y, true, small(tr("Pages")));
        }
        at(ui, rect.left() + cols.time, y, true, small(tr("Time")));
        ui.painter().hline(rect.x_range().shrink(SIDE), top.bottom() - 0.5, Stroke::new(1.0, p.line));

        self.heights(ui, rows, rect.width());
        let tall = self.tall.clone();
        let below = rect.with_min_y(top.bottom());
        let mut todo = None;
        let b = UiBuilder::new().id_salt("list-body").max_rect(below).layout(Layout::top_down(Align::Min));
        ui.scope_builder(b, |ui| {
            ui.shrink_clip_rect(below);
            scroll("scene-rows").show_viewport(ui, |ui, view| {
                ui.set_height(tall.iter().sum::<f32>() + SIDE);
                let origin = ui.max_rect().min;
                let here = s.scene_here();
                let mut edges = Vec::with_capacity(tall.len() + 1);
                edges.push(0.0);
                for h in tall.iter() {
                    edges.push(edges[edges.len() - 1] + h);
                }
                let of = |i: usize| Rect::from_min_size(origin + vec2(0.0, edges[i]), vec2(rect.width(), tall[i]));
                self.follow(ui, 0, here.map(|i| (rows[i].id, of(i))));
                let first = edges.partition_point(|e| *e <= view.min.y).saturating_sub(1);
                let last = edges.partition_point(|e| *e < view.max.y).min(rows.len());
                let over = (first..last).find(|i| self.drag.is_none() && ui.rect_contains_pointer(of(*i)));
                let filled = |i: usize| here == Some(i) || over == Some(i);
                for i in first..last {
                    let spot = Spot { row: &rows[i], i, rect: of(i), chosen: here == Some(i), over: over == Some(i) };
                    if let Some(t) = self.row(ui, s, &spot, &cols) {
                        todo = Some((i, t));
                    }
                    if i + 1 < rows.len() && !filled(i) && !filled(i + 1) {
                        let x = rect.x_range().shrink(SIDE);
                        ui.painter().hline(x, spot.rect.bottom() - 0.5, Stroke::new(1.0, p.line));
                    }
                }
                if let Some(d) = self.drag.as_mut().filter(|_| !self.on_card) {
                    if let Some(q) = ui.input(|i| i.pointer.interact_pos()) {
                        let y = q.y - origin.y;
                        d.to = (0..rows.len()).filter(|i| edges[*i] + tall[*i] / 2.0 < y).count();
                    }
                    if d.moves() {
                        let clip = ui.clip_rect();
                        let y = (origin.y + edges[d.to]).clamp(clip.top() + 3.0, clip.bottom() - 3.0);
                        drag::drop_line(ui, pos2(rect.left() + SIDE, y), pos2(rect.right() - SIDE, y));
                    }
                    drag::scroll_near_edge(ui, ui.clip_rect());
                }
            });
        });
        todo
    }

    /// Keep the chosen scene in view when it becomes another one, with a little of what is around it.
    fn follow(&mut self, ui: &Ui, which: usize, now: Option<(ScriptId, Rect)>) {
        let id = now.map(|n| n.0);
        if self.here[which] != id {
            self.here[which] = id;
            if let Some((_, r)) = now {
                ui.scroll_to_rect(r.expand2(vec2(0.0, 48.0)), None);
            }
        }
    }

    fn row(&mut self, ui: &mut Ui, s: &mut Session, spot: &Spot<'_>, cols: &Cols) -> Option<Todo> {
        let p = pal(ui);
        let Spot { row, i, rect, chosen, over } = *spot;
        let free = !s.is_read_only();
        let id = Id::unique(("scene-row", row.id.0));
        let r = ui.interact(rect, id, Sense::click_and_drag());
        r.widget_info(|| WidgetInfo::selected(Role::Button, true, chosen, row_name(row)));
        let back = rect.shrink2(vec2(8.0, 2.0));
        if chosen || over {
            ui.painter().rect_filled(back, 6.0, if chosen { p.chosen } else { p.hover });
        }
        if r.has_focus() {
            ui.painter().rect_stroke(back, 6.0, Stroke::new(2.0, p.app), StrokeKind::Inside);
        }
        let dim = self.drag.is_some_and(|d| d.from == i);
        let ink = |c: Color32| if dim { c.gamma_multiply(0.35) } else { c };
        let (x, y) = (rect.left(), rect.top() + 12.0 + LINE / 2.0);

        if free && over {
            let grip = Rect::from_center_size(pos2(x + 16.0, y), vec2(16.0, 26.0));
            paint_icon(ui, Icon::Grip, grip, 9.0, p.ink3);
            if ui.rect_contains_pointer(grip) {
                ui.ctx().set_cursor_icon(CursorIcon::Grab);
            }
        }
        let n = line(ui, &row.number, font(Face::Regular, 13.0), ink(p.ink2), TEXT - SIDE - 4.0);
        at(ui, x + SIDE, y, false, n);
        // colours stand under each other, and so do the ends of the labels, whether a row has both or not
        let mut end = x + TEXT + cols.text;
        if row.info.color != PaperColor::White {
            let b = Rect::from_center_size(pos2(end - 5.0, y), vec2(10.0, 10.0));
            let c = ink(paper(row.info.color, p.dark));
            ui.painter().rect(b, 2.0, c, Stroke::new(1.0, ink(p.edge)), StrokeKind::Inside);
        }
        // when it is narrow the heading needs the room more
        let label = !row.info.label.is_empty() && cols.text >= 220.0;
        if row.info.color != PaperColor::White || label {
            end -= 18.0;
        }
        if label {
            let g = line(ui, &row.info.label, font(Face::Regular, 12.0), ink(p.ink2), (cols.text * 0.4).min(160.0));
            end -= at(ui, end, y, true, g) + 6.0;
        }
        let g = line(ui, heading_of(row), font(Face::ScriptBold, 13.0), ink(p.ink), end - 6.0 - x - TEXT);
        at(ui, x + TEXT, y, false, g);
        if let Some((nx, w)) = cols.names {
            at(ui, x + nx, y, false, wrapped(ui, &row.names.join(", "), font(Face::Regular, 12.0), ink(p.ink2), w, 2));
        }
        let num = |t: &str| line(ui, t, font(Face::Regular, 13.0), ink(p.ink2), 70.0);
        if let Some(px) = cols.pages {
            at(ui, x + px, y, true, num(&eighths_text(row.eighths)));
        }
        at(ui, x + cols.time, y, true, num(&clock(row.seconds)));

        let text = Rect::from_min_max(
            pos2(x + TEXT, rect.top() + 12.0 + LINE + 3.0),
            pos2(x + TEXT + cols.text, rect.bottom() - 13.0),
        );
        if self.summary.as_ref().is_some_and(|e| e.id == row.id && !e.card) {
            self.write(ui, s, i, text);
        } else {
            let t = if row.summary.is_empty() {
                let t = if over && free { tr("Write a summary") } else { row.first_action.as_str() };
                wrapped(ui, t, font(Face::Regular, 13.0), ink(p.ink3), text.width(), 1)
            } else {
                wrapped(ui, &row.summary, font(Face::Regular, 13.0), ink(p.ink), text.width(), usize::MAX)
            };
            // only the words and a little around them: the rest of the row picks and drags it
            let hot = Rect::from_min_size(text.min, vec2((t.size().x + 40.0).min(text.width()), text.height()));
            let e = ui.interact(hot, id.with("summary"), if free { Sense::click() } else { Sense::hover() });
            e.widget_info(|| WidgetInfo::labeled(Role::Button, free, trf("Summary of scene {}", &[&row.number])));
            ui.painter().galley(text.min, t, p.ink);
            if e.has_focus() {
                ui.painter().rect_stroke(hot.expand(2.0), 4.0, Stroke::new(2.0, p.app), StrokeKind::Outside);
            }
            if e.clicked() {
                self.begin(s, row.id, false);
            }
            if free {
                e.on_hover_cursor(CursorIcon::Text);
            }
        }
        self.common(s, &r, spot, false)
    }

    /// Choosing, opening, dragging and the menu: the same for rows and cards.
    fn common(&mut self, s: &mut Session, r: &Response, spot: &Spot<'_>, card: bool) -> Option<Todo> {
        let Spot { row, i, .. } = *spot;
        let free = !s.is_read_only();
        let mut todo = None;
        // Return on a scene the keyboard chose opens it
        if r.double_clicked() || (r.clicked() && r.has_focus()) {
            todo = Some(Todo::Open);
        } else if r.clicked() || r.secondary_clicked() || r.gained_focus() {
            choose(s, i, row.id);
            if !r.has_focus() {
                // it is under the pointer: nothing may move
                self.here[usize::from(card)] = Some(row.id);
            }
        }
        if free && r.drag_started_by(egui::PointerButton::Primary) {
            self.commit(s);
            self.summary = None;
            // the revision may be new after the commit
            self.drag = Some(Drag::new(i, s));
            self.on_card = card;
        }
        let n = self.seen.rows.len();
        row_menu(r, 216.0, |ui| {
            let mut item = |ui: &mut Ui, t: &str, keys: &str, on: bool, what: Todo| {
                if menu_item(ui, t, keys, None, on) {
                    todo = Some(what);
                }
            };
            item(ui, tr("Open in Script"), "⏎", true, Todo::Open);
            item(ui, tr("New scene after"), "", free, Todo::New);
            item(ui, tr("Edit summary"), "", free, Todo::Summary(card));
            menu_line(ui);
            menu_name(ui, tr("Label"));
            if self.label.as_ref().is_none_or(|l| l.id != row.id) {
                self.label = Some(Label { id: row.id, text: row.info.label.clone(), shown: true });
            }
            if let Some(l) = &mut self.label {
                l.shown = true;
                egui::Frame::new().inner_margin(egui::Margin { left: 7, right: 7, top: 1, bottom: 5 }).show(ui, |ui| {
                    let f = Field::new(&mut l.text).name(tr("Label")).hint(tr("Fix dialogue, Done…"));
                    let f = ui.add_enabled_ui(free, |ui| f.show(ui)).inner;
                    if f.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter)) {
                        ui.close();
                    }
                });
            }
            menu_name(ui, tr("Colour"));
            ui.horizontal(|ui| {
                ui.add_space(8.0);
                if let Some(c) = swatches(ui, row.info.color, free) {
                    todo = Some(Todo::Color(c));
                    ui.close();
                }
            });
            menu_line(ui);
            let mut item = |ui: &mut Ui, t: &str, keys: &str, on: bool, what: Todo| {
                if menu_item(ui, t, keys, None, on) {
                    todo = Some(what);
                }
            };
            item(ui, tr("Move up"), "⌥↑", free && i > 0, Todo::Up);
            item(ui, tr("Move down"), "⌥↓", free && i + 1 < n, Todo::Down);
            item(ui, tr("Delete scene"), "⌘⌫", free, Todo::Delete);
        });
        todo
    }

    fn run(&mut self, s: &mut Session, rows: &[SceneRow], i: usize, t: Todo, out: &mut Vec<Event>) {
        self.commit(s);
        let row = &rows[i];
        match t {
            Todo::Open => {
                s.go_to(row.id);
                self.summary = None;
                out.push(Event::Reveal);
            }
            Todo::New => {
                new_scene(s, Some(i));
                out.push(Event::Reveal);
            }
            Todo::Color(c) => s.edit_scene(row.id, |x| x.color = c),
            Todo::Summary(card) => self.begin(s, row.id, card),
            Todo::Up | Todo::Down => {
                self.summary = None;
                s.move_scene(i, if matches!(t, Todo::Up) { i.saturating_sub(1) } else { i + 2 });
                self.here = [None, None];
            }
            Todo::Delete => {
                self.summary = None;
                s.delete_scene(i);
                self.said = Some(Said::new(trf("Scene {} deleted. ⌘Z brings it back.", &[&row.number]), s));
            }
        }
    }

    /// What was typed as the label is kept when the menu closes.
    fn keep_label(&mut self, ui: &Ui, s: &mut Session) {
        let Some(l) = &self.label else { return };
        let done = !l.shown;
        if (done || ui.input(|i| i.modifiers.command)) && !s.is_read_only() {
            let t = l.text.trim();
            s.edit_scene(l.id, |x| x.label = t.to_owned());
        }
        if done {
            self.label = None;
        }
    }

    // ---- summaries -----------------------------------------------------------------------------------------------

    fn begin(&mut self, s: &mut Session, id: ScriptId, card: bool) {
        self.commit(s);
        if let Some(i) = s.scenes().iter().position(|x| x.id == id) {
            choose(s, i, id);
        }
        let text = summary_of(s, id).to_owned();
        self.summary = Some(Summary { id, card, base: text.clone(), text, typed: 0.0, started: false });
    }

    fn commit(&mut self, s: &mut Session) {
        if let Some(e) = &mut self.summary
            && e.text.trim() != e.base
            && !s.is_read_only()
        {
            let t = e.text.trim().to_owned();
            s.edit_scene(e.id, |x| x.summary.clone_from(&t));
            e.base = t;
        }
    }

    fn write(&mut self, ui: &mut Ui, s: &mut Session, i: usize, rect: Rect) {
        let p = pal(ui);
        let private = s.is_private();
        let Some(e) = &mut self.summary else { return };
        if summary_of(s, e.id) != e.base {
            // Undo, or a change from elsewhere
            e.text = summary_of(s, e.id).to_owned();
            e.base.clone_from(&e.text);
        }
        let id = Id::unique(("summary", e.id.0, e.card));
        let had = e.started && ui.memory(|m| m.has_focus(id));
        // these keys end the line, the field must not see them
        let key = |m: Modifiers, k: Key| had && ui.input_mut(|i| i.consume_key(m, k));
        let back = key(Modifiers::SHIFT, Key::Tab);
        let on = !back && key(Modifiers::NONE, Key::Tab);
        let done = key(Modifiers::NONE, Key::Enter);
        let esc = e.started && ui.input(|i| i.key_pressed(Key::Escape));
        let size = if e.card { 12.0 } else { 13.0 };
        let hint = if private {
            tr("What happens here. It is not in the PDF.")
        } else {
            tr("What happens here. The AI reads it, the PDF leaves it out.")
        };
        if e.text.is_empty() {
            let g = wrapped(ui, hint, font(Face::Regular, size), p.ink3, rect.width(), 2);
            ui.painter().galley(rect.min, g, p.ink3);
        }
        let mut lay = |ui: &Ui, t: &dyn egui::TextBuffer, w: f32| {
            wrapped(ui, t.as_str(), font(Face::Regular, size), p.ink, w, usize::MAX)
        };
        let field = TextEdit::multiline(&mut e.text)
            .id(id)
            .desired_rows(1)
            .desired_width(rect.width())
            .lock_focus(true)
            .frame(egui::Frame::NONE)
            .layouter(&mut lay);
        let b = UiBuilder::new().id_salt(id).max_rect(rect).layout(Layout::top_down(Align::Min));
        let r = ui.scope_builder(b, |ui| field.show(ui).response.response).inner;
        ui.ctx().accesskit_node_builder(id, |n| n.set_label(tr("Summary")));
        ui.painter().hline(rect.x_range(), rect.bottom() + 4.0, Stroke::new(1.0, p.ink3));
        if r.changed() {
            if e.text.contains(['\n', '\r']) {
                e.text = e.text.replace("\r\n", " ").replace(['\n', '\r'], " ");
            }
            e.typed = ui.input(|i| i.time);
        }
        if !e.started {
            e.started = true;
            r.request_focus();
            let mut st = egui::text_edit::TextEditState::load(ui.ctx(), id).unwrap_or_default();
            let end = egui::text::CCursor::new(e.text.chars().count());
            st.cursor.set_char_range(Some(egui::text::CCursorRange::one(end)));
            st.store(ui.ctx(), id);
            return;
        }
        if esc {
            // what was kept while typing stays, the rest goes
            self.summary = None;
        } else if done || on || back || r.lost_focus() || !r.has_focus() {
            let card = e.card;
            self.commit(s);
            self.summary = None;
            let next = if on { Some(i + 1) } else { i.checked_sub(1).filter(|_| back) };
            if let Some(id) = next.and_then(|n| s.scenes().get(n)).map(|x| x.id) {
                self.begin(s, id, card);
            }
        } else if e.text.trim() != e.base && time_to_keep(ui.ctx(), e.typed) {
            self.commit(s);
        }
    }

    // ---- the cards -----------------------------------------------------------------------------------------------

    fn cards(&mut self, ui: &mut Ui, s: &mut Session, rows: &Rc<Vec<SceneRow>>, rect: Rect) -> Option<(usize, Todo)> {
        let p = pal(ui);
        ui.painter().rect_filled(rect, 0.0, p.desk);
        ui.painter().hline(rect.x_range(), rect.top() + 0.5, Stroke::new(1.0, p.line));
        ui.shrink_clip_rect(rect.with_min_y(rect.top() + 1.0));
        let grid = Grid::new(rect.width());
        let mut todo = None;
        scroll("scene-grid").show_viewport(ui, |ui, view| {
            let lines = rows.len().div_ceil(grid.cols);
            ui.set_height(2.0 * SIDE + lines as f32 * grid.step.y - GAP);
            let origin = ui.max_rect().min + vec2(SIDE, SIDE);
            let of = |i: usize| grid.at(i).translate(origin.to_vec2());
            let here = s.scene_here();
            self.follow(ui, 1, here.map(|i| (rows[i].id, of(i))));
            let first = ((view.min.y - SIDE) / grid.step.y).floor().max(0.0) as usize * grid.cols;
            let last = ((view.max.y - SIDE) / grid.step.y).ceil().max(0.0) as usize * grid.cols;
            for (i, row) in rows.iter().enumerate().take(last).skip(first) {
                let spot = Spot { row, i, rect: of(i), chosen: here == Some(i), over: false };
                if let Some(t) = self.card(ui, s, &spot) {
                    todo = Some((i, t));
                }
            }
            if let Some(d) = self.drag.as_mut().filter(|_| self.on_card) {
                if let Some(q) = ui.input(|i| i.pointer.interact_pos()) {
                    d.to = grid.before(q.x - origin.x, q.y - origin.y, rows.len());
                    if d.moves() {
                        // at the end of a line it is drawn there, not at the start of the next one
                        let turn = d.to % grid.cols == 0 && d.to > 0 && q.x > of(d.to - 1).center().x;
                        let end = turn || d.to == rows.len();
                        let r = of(if end { d.to - 1 } else { d.to });
                        let x = if end { r.right() + GAP / 2.0 } else { r.left() - GAP / 2.0 };
                        drag::drop_line(ui, pos2(x, r.top()), pos2(x, r.bottom()));
                    }
                }
                drag::scroll_near_edge(ui, ui.clip_rect());
            }
        });
        todo
    }

    fn card(&mut self, ui: &mut Ui, s: &mut Session, spot: &Spot<'_>) -> Option<Todo> {
        let p = pal(ui);
        let Spot { row, i, rect, chosen, .. } = *spot;
        let id = Id::unique(("scene-card", row.id.0));
        let r = ui.interact(rect, id, Sense::click_and_drag());
        r.widget_info(|| WidgetInfo::selected(Role::Button, true, chosen, row_name(row)));
        let dim = self.drag.is_some_and(|d| d.from == i);
        let ink = |c: Color32| if dim { c.gamma_multiply(0.35) } else { c };
        let round = egui::CornerRadius::same(3);
        let up = r.hovered() && self.drag.is_none();
        let shade = egui::Shadow {
            offset: [0, 1],
            blur: if up { 8 } else { 4 },
            spread: 0,
            color: Color32::from_black_alpha(if p.dark { 120 } else { 45 }),
        };
        if !dim {
            ui.painter().add(shade.as_shape(rect, round));
        }
        ui.painter().rect_filled(rect, round, ink(p.paper));
        if row.info.color != PaperColor::White {
            let top = egui::CornerRadius { nw: 3, ne: 3, sw: 0, se: 0 };
            let band = Rect::from_min_size(rect.min, vec2(rect.width(), 4.0));
            ui.painter().rect_filled(band, top, ink(paper(row.info.color, p.dark)));
        }
        if chosen || r.has_focus() {
            let c = if r.has_focus() { p.app } else { p.ink2 };
            ui.painter().rect_stroke(rect, round, Stroke::new(1.5, c), StrokeKind::Outside);
        }

        let inside = rect.shrink2(vec2(14.0, 0.0));
        let y = rect.top() + 21.0;
        let n = line(ui, &row.number, font(Face::Regular, 12.0), ink(p.ink2), 40.0);
        let room = inside.width() - at(ui, inside.right(), y, true, n) - 10.0;
        let g = wrapped(ui, heading_of(row), font(Face::ScriptBold, 12.0), ink(p.ink), room, 2);
        let top = y - 8.0 + g.size().y + 6.0;
        at(ui, inside.left(), y, false, g);

        let text = Rect::from_min_max(pos2(inside.left(), top), pos2(inside.right(), rect.bottom() - 46.0));
        if self.summary.as_ref().is_some_and(|e| e.id == row.id && e.card) {
            let clip = ui.clip_rect();
            ui.set_clip_rect(clip.intersect(text.expand2(vec2(2.0, 5.0))));
            self.write(ui, s, i, text);
            ui.set_clip_rect(clip);
        } else {
            let (t, c) = if row.summary.is_empty() { (&row.first_action, p.ink3) } else { (&row.summary, p.ink) };
            let most = (text.height() / 17.0).floor().max(1.0) as usize;
            let g = wrapped(ui, t, font(Face::Regular, 12.0), ink(c), text.width(), most);
            ui.painter().galley(text.min, g, c);
        }
        let small = |t: &str, w: f32| line(ui, t, font(Face::Regular, 11.0), ink(p.ink2), w);
        at(ui, inside.left(), rect.bottom() - 33.0, false, small(&row.names.join(", "), inside.width()));
        let long = if row.eighths <= 8 { "{} page, {}" } else { "{} pages, {}" };
        let long = trf(long, &[&eighths_text(row.eighths), &clock(row.seconds)]);
        let w = at(ui, inside.left(), rect.bottom() - 17.0, false, small(&long, inside.width()));
        if !row.info.label.is_empty() {
            let g = line(ui, &row.info.label, font(Face::Medium, 11.0), ink(p.ink), inside.width() - w - 12.0);
            at(ui, inside.right(), rect.bottom() - 17.0, true, g);
        }
        self.common(s, &r, spot, true)
    }

    /// Keys act on the chosen scene while no field or other control has the keyboard.
    fn keys(&mut self, ui: &Ui, s: &mut Session, rows: &[SceneRow]) -> Option<(usize, Todo)> {
        let now = s.scene_here();
        let on = ui.memory(|m| m.focused());
        let mine = |i: usize| [("scene-row", rows[i].id.0), ("scene-card", rows[i].id.0)].map(Id::unique);
        let other = on.is_some_and(|f| now.is_none_or(|i| !mine(i).contains(&f)));
        if other || self.summary.is_some() || self.drag.is_some() || Popup::is_any_open(ui.ctx()) {
            return None;
        }
        let key = |m: Modifiers, k: Key| ui.input_mut(|i| i.consume_key(m, k));
        if let Some(i) = now.filter(|_| !s.is_read_only()) {
            if key(Modifiers::ALT, Key::ArrowUp) {
                return Some((i, Todo::Up));
            }
            if key(Modifiers::ALT, Key::ArrowDown) {
                return Some((i, Todo::Down));
            }
            if key(Modifiers::COMMAND, Key::Backspace) {
                return Some((i, Todo::Delete));
            }
        }
        // these move the keyboard by themselves when it is on a row
        if on.is_some() {
            return None;
        }
        let sideways = self.mode == Mode::Cards;
        let next = key(Modifiers::NONE, Key::ArrowDown) | (sideways && key(Modifiers::NONE, Key::ArrowRight));
        let back = key(Modifiers::NONE, Key::ArrowUp) | (sideways && key(Modifiers::NONE, Key::ArrowLeft));
        if next || back {
            let to = match now {
                None => 0,
                Some(i) if next => (i + 1).min(rows.len() - 1),
                Some(i) => i.saturating_sub(1),
            };
            choose(s, to, rows[to].id);
            return None;
        }
        now.filter(|_| key(Modifiers::NONE, Key::Enter)).map(|i| (i, Todo::Open))
    }
}

/// ⌘Z and ⇧⌘Z: the page is not there to take them.
fn undo_keys(ui: &Ui, s: &mut Session) {
    if ui.ctx().text_edit_focused() || s.is_read_only() {
        return;
    }
    if ui.input_mut(|i| i.consume_key(Modifiers::COMMAND | Modifiers::SHIFT, Key::Z)) {
        s.redo();
    } else if ui.input_mut(|i| i.consume_key(Modifiers::COMMAND, Key::Z)) {
        s.undo();
    }
}

/// Make it the current scene. The cursor stays where it is when it is in there already.
fn choose(s: &mut Session, i: usize, id: ScriptId) {
    if s.scene_here() != Some(i) {
        s.go_to(id);
    }
}

/// As it is in the script now; the rows may be from before a change in this very frame.
fn summary_of(s: &Session, id: ScriptId) -> &str {
    let info = s.index_of(id).and_then(|i| s.paras()[i].scene.as_deref());
    info.map_or("", |x| x.summary.as_str())
}

fn heading_of(row: &SceneRow) -> &str {
    if row.heading.is_empty() { tr("Empty Scene Heading") } else { &row.heading }
}

fn row_name(row: &SceneRow) -> String {
    format!("{} {}. {}", row.number, row.heading, row.summary)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_card_lands_between_the_two_it_is_nearest_to() {
        let g = Grid::new(3.0 * (CARD.x + GAP) + 2.0 * SIDE - GAP);
        assert_eq!((g.cols, g.card), (3, CARD));
        let (w, h) = (g.step.x, g.step.y);
        assert_eq!(g.before(0.0, 10.0, 8), 0);
        assert_eq!(g.before(w * 0.6, 10.0, 8), 1);
        assert_eq!(g.before(w * 2.9, 10.0, 8), 3, "end of the first line");
        assert_eq!(g.before(w * 0.1, h + 5.0, 8), 3, "start of the second");
        assert_eq!(g.before(w * 9.0, h * 9.0, 8), 8);
        assert_eq!(g.before(-50.0, -50.0, 8), 0);
    }

    #[test]
    fn cards_fill_the_line_and_columns_stay_apart() {
        for w in [240.0, 442.0, 632.0, 884.0, 1264.0, 1900.0] {
            let g = Grid::new(w);
            let right = SIDE + g.at(g.cols - 1).right();
            assert!((right - (w - SIDE)).abs() < 0.1, "{w}: {right}");
            assert!(g.card.x >= CARD.x.min(w - 2.0 * SIDE) - 0.1 && g.card.x < 2.0 * CARD.x + GAP, "{w}: {}", g.card.x);
            let c = Cols::new(w.max(340.0));
            let end = c.pages.unwrap_or(c.time) - 60.0;
            assert!(c.text > 180.0 && TEXT + c.text < end, "{w}");
            if let Some((x, n)) = c.names {
                assert!(x >= TEXT + c.text + 12.0 && n > 150.0 && x + n < end, "{w}");
            }
        }
    }
}
