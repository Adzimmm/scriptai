//! Script Map: the scenes, who speaks, and the notes, on the left of the page.

use crate::Event;
use crate::drag::{self, Drag};
use crate::note::{Done, NoteEdit, place};
use crate::parts::{
    Said, Seen, at, many, menu_name, paper, popover, row_menu, show_said, swatches, take_over, wrapped,
};
use egui::scroll_area::ScrollSource;
use egui::{Align, Id, Key, Layout, Pos2, Rect, Response, Role, ScrollArea, Sense, Stroke, StrokeKind, Ui, UiBuilder};
use egui::{WidgetInfo, pos2, vec2};
use sa_element::{CastMember, clock, cue_name, heading};
use sa_kit::{Button, Face, Field, Icon, Kind, font, line, menu_item, menu_line, paint_icon, pal, tip, tr, trf};
use sa_model::{Element, Id as ScriptId, Pos, Selection, caps, eq_ignore_case};
use sa_session::{NoteAt, SceneRow, Session};
use std::rc::Rc;

const HEAD: f32 = 30.0;
const SCENE: f32 = 42.0;
const PERSON: f32 = 24.0;
const EMPTY: f32 = 42.0;
/// Left of the text of every row.
const TEXT: f32 = 38.0;

#[derive(Default)]
pub struct ScriptMap {
    seen: Seen,
    notes: Rc<Vec<NoteAt>>,
    /// Heights of the note rows, and the width they were worked out for.
    tall: Rc<Vec<f32>>,
    tall_for: f32,
    folded: [bool; 3],
    /// The scene the list was last scrolled to.
    here: Option<ScriptId>,
    drag: Option<Drag>,
    said: Option<Said>,
    note: Option<NoteEdit>,
    /// Another note was opened over this one: what was typed in it is not in the script yet.
    left: Option<NoteEdit>,
    /// Scroll to the open note once.
    find_note: bool,
    rename: Option<Rename>,
}

struct Rename {
    old: String,
    new: String,
    at: Pos2,
    started: bool,
}

/// Heights for the three lists when they do not all fit: the scenes keep about half, the others share the rest. A list
/// that is cut ends in the middle of a row, or nobody would see that it goes on.
fn share(room: f32, want: [f32; 3]) -> [f32; 3] {
    let room = room.max(0.0);
    if want.iter().sum::<f32>() <= room {
        return want;
    }
    let cut = |h: f32, want: f32, row: f32| {
        if h >= want || room < 6.0 * SCENE { h.min(want) } else { ((h / row - 0.5).floor() + 0.5) * row }
    };
    let rest = room - want[0].min(room * 0.5);
    let people = cut((rest / 2.0).max(rest - want[2]), want[1], PERSON);
    let notes = want[2].min(rest - people);
    let scenes = cut(room - people - notes, want[0], SCENE);
    [scenes, people, want[2].min(room - people - scenes)]
}

/// Who speaks. A new name is left out while it is being typed: it would come and go with every letter.
fn speakers(s: &Session) -> Vec<&CastMember> {
    let typed = (s.element() == Element::Character).then(|| cue_name(&s.para().text));
    let half = |c: &CastMember| c.lines == 1 && typed.is_some_and(|t| eq_ignore_case(t, &c.name));
    s.cast().iter().filter(|c| !half(c)).collect()
}

/// The next speech of this character after the cursor, going round.
fn next_speech(s: &Session, name: &str) -> Option<ScriptId> {
    let theirs = |p: &&sa_model::Para| p.element == Element::Character && eq_ignore_case(cue_name(&p.text), name);
    let (before, after) = s.paras().split_at((s.cursor().para + 1).min(s.paras().len()));
    after.iter().find(theirs).or_else(|| before.iter().find(theirs)).map(|p| p.id)
}

impl ScriptMap {
    /// Show this note for editing.
    pub fn open_note(&mut self, id: ScriptId) {
        if self.note.as_ref().is_some_and(|n| n.id == id) {
            return;
        }
        self.left = self.note.replace(NoteEdit::new(id));
        self.folded[2] = false;
        self.find_note = true;
    }

    /// The left panel, about 220 points wide.
    pub fn show(&mut self, ui: &mut Ui, s: &mut Session) -> Vec<Event> {
        let mut out = Vec::new();
        let p = pal(ui);
        let panel = ui.available_rect_before_wrap();
        ui.allocate_rect(panel, Sense::hover());
        ui.painter().rect_filled(panel, 0.0, p.panel);
        ui.spacing_mut().scroll.fade.strength = 0.0;
        if let Some(mut n) = self.left.take() {
            n.close(s);
        }
        self.refresh(ui, s, panel.width());

        let bottom = if self.said.is_some() { 30.0 } else { 0.0 };
        let list = Rect::from_min_max(panel.min + vec2(0.0, 6.0), panel.max - vec2(0.0, 4.0 + bottom));
        let rows = self.seen.rows.clone();
        let people = speakers(s).len();
        let body = |n: usize, h: f32| if n == 0 { EMPTY } else { h };
        let mut want = [
            body(rows.len(), rows.len() as f32 * SCENE),
            body(people, people as f32 * PERSON),
            body(self.notes.len(), self.tall.iter().sum()),
        ];
        for (w, f) in want.iter_mut().zip(self.folded) {
            if f {
                *w = 0.0;
            }
        }
        // a little air under each open list
        let air = 8.0;
        let got = share(list.height() - 3.0 * (HEAD + air), want);
        let mut y = list.top();
        for (i, h) in got.into_iter().enumerate() {
            let head = Rect::from_min_size(pos2(list.left(), y), vec2(list.width(), HEAD));
            self.head(ui, s, i, head, &mut out);
            let place = Rect::from_min_size(head.left_bottom(), vec2(list.width(), h.max(0.0)));
            y = place.bottom() + air;
            if h > 0.0 {
                let b = UiBuilder::new().id_salt(("map-part", i)).max_rect(place).layout(Layout::top_down(Align::Min));
                ui.scope_builder(b, |ui| {
                    ui.shrink_clip_rect(place);
                    ui.spacing_mut().item_spacing.y = 0.0;
                    match i {
                        0 => self.scenes(ui, s, &rows, &mut out),
                        1 => self.people(ui, s, &mut out),
                        _ => self.note_rows(ui, s, &mut out),
                    }
                });
            }
        }

        if let Some(d) = self.drag {
            drag::beside_pointer(ui, s, d, rows.get(d.from).map_or("", |r| &r.heading));
        }
        if drag::finish(ui, &mut self.drag, s).is_some() {
            out.push(Event::Reveal);
        }
        self.note_box(ui, s, panel, &mut out);
        self.rename_box(ui, s, &mut out);
        let foot = panel.with_min_y(panel.bottom() - 30.0);
        show_said(ui, &mut self.said, foot, s);
        out
    }

    fn refresh(&mut self, ui: &Ui, s: &Session, width: f32) {
        let new = self.seen.read(s);
        if new {
            let mut n = s.notes();
            n.sort_by_key(|n| n.note.done);
            self.notes = Rc::new(n);
        }
        if new || self.tall_for != width {
            self.tall_for = width;
            let tall = |n: &NoteAt| note_text(ui, n, width).size().y + 16.0 + 12.0;
            self.tall = Rc::new(self.notes.iter().map(tall).collect());
        }
    }

    fn head(&mut self, ui: &mut Ui, s: &mut Session, i: usize, rect: Rect, out: &mut Vec<Event>) {
        let p = pal(ui);
        let name = [tr("Scenes"), tr("Characters"), tr("Notes")][i];
        let id = ui.scope_id().with(("map-head", i));
        let r = ui.interact(rect, id, Sense::click());
        let open = !self.folded[i];
        r.widget_info(|| WidgetInfo::selected(Role::Button, true, open, name));
        if r.clicked() {
            self.folded[i] = open;
        }
        let y = rect.center().y + 1.0;
        let over = ui.rect_contains_pointer(rect);
        let g = line(ui, name, font(Face::Medium, 12.0), p.ink2, 120.0);
        let w = at(ui, rect.left() + 16.0, y, false, g);
        if over || !open || r.has_focus() {
            let icon = if open { Icon::Down } else { Icon::Right };
            let b = Rect::from_center_size(pos2(rect.left() + 16.0 + w + 11.0, y), vec2(12.0, 12.0));
            paint_icon(ui, icon, b, 9.0, if r.has_focus() { p.app } else { p.ink3 });
        }
        if i == 2 {
            let n = self.notes.iter().filter(|n| !n.note.done).count();
            if n > 0 {
                let t = trf("{} open", &[&n]);
                at(ui, rect.right() - 16.0, y, true, line(ui, &t, font(Face::Regular, 12.0), p.ink3, 80.0));
            }
        }
        if i == 0 && over && !s.is_read_only() {
            let b = Rect::from_center_size(pos2(rect.right() - 22.0, y), vec2(26.0, 26.0));
            let hit = ui.scope_builder(UiBuilder::new().id_salt("map-new").max_rect(b), |ui| {
                Button::icon_only(Icon::Plus, tr("New scene")).show(ui).clicked()
            });
            if hit.inner {
                new_scene(s, s.scene_here());
                out.push(Event::Reveal);
            }
        }
    }

    fn scenes(&mut self, ui: &mut Ui, s: &mut Session, rows: &[SceneRow], out: &mut Vec<Event>) {
        if rows.is_empty() {
            return empty(ui, tr("Scenes show here. Type INT. or EXT. to begin one."));
        }
        let here = s.scene_here();
        let free = !s.is_read_only();
        let mut todo = None;
        let list = scroll("map-scenes").show_viewport(ui, |ui, view| {
            ui.set_height(rows.len() as f32 * SCENE);
            let (top, x) = (ui.max_rect().top(), ui.max_rect().x_range());
            let row_rect =
                |i: usize| Rect::from_x_y_ranges(x.shrink(8.0), top + i as f32 * SCENE..=top + (i + 1) as f32 * SCENE);
            let id_here = here.map(|i| rows[i].id);
            if id_here != self.here {
                self.here = id_here;
                if let Some(i) = here {
                    // with the scenes around it
                    ui.scroll_to_rect(row_rect(i).expand2(vec2(0.0, SCENE * 1.5)), None);
                }
            }
            for i in visible(view, SCENE, rows.len()) {
                let (row, rect) = (&rows[i], row_rect(i));
                let r = row_at(ui, rect, ("map-scene", row.id.0), here == Some(i));
                r.widget_info(|| {
                    let name = format!("{} {}, {}", row.number, row.heading, trf("page {}", &[&row.page]));
                    WidgetInfo::selected(Role::Button, true, here == Some(i), name)
                });
                paint_scene(ui, row, rect, self.drag.is_some_and(|d| d.from == i));
                if r.clicked() {
                    s.go_to(row.id);
                    out.push(Event::Reveal);
                }
                if free && r.drag_started_by(egui::PointerButton::Primary) {
                    self.drag = Some(Drag::new(i, s));
                }
                row_menu(&r, 206.0, |ui| {
                    if menu_item(ui, tr("New scene after"), "", None, free) {
                        todo = Some((i, Todo::New));
                    }
                    menu_line(ui);
                    menu_name(ui, tr("Colour"));
                    ui.horizontal(|ui| {
                        ui.add_space(8.0);
                        if let Some(c) = swatches(ui, row.info.color, free) {
                            todo = Some((i, Todo::Color(c)));
                            ui.close();
                        }
                    });
                    menu_line(ui);
                    if menu_item(ui, tr("Delete scene"), "", None, free) {
                        todo = Some((i, Todo::Delete));
                    }
                });
            }
            if let Some(d) = &mut self.drag {
                if let Some(q) = ui.input(|i| i.pointer.interact_pos()) {
                    d.to = (((q.y - top) / SCENE).round().max(0.0) as usize).min(rows.len());
                }
                if d.moves() {
                    let y =
                        (top + d.to as f32 * SCENE).clamp(ui.clip_rect().top() + 3.0, ui.clip_rect().bottom() - 3.0);
                    drag::drop_line(ui, pos2(x.min + 12.0, y), pos2(x.max - 10.0, y));
                }
                drag::scroll_near_edge(ui, ui.clip_rect());
            }
        });
        rule(ui, list.state.clamped_offset().y);
        match todo {
            Some((i, Todo::New)) => {
                new_scene(s, Some(i));
                out.push(Event::Reveal);
            }
            Some((i, Todo::Color(c))) => s.edit_scene(rows[i].id, |x| x.color = c),
            Some((i, Todo::Delete)) => {
                s.delete_scene(i);
                self.said = Some(Said::new(trf("Scene {} deleted", &[&rows[i].number]), s));
                out.push(Event::Reveal);
            }
            None => {}
        }
    }

    fn people(&mut self, ui: &mut Ui, s: &mut Session, out: &mut Vec<Event>) {
        let cast = speakers(s);
        if cast.is_empty() {
            return empty(ui, tr("Everyone who speaks shows here."));
        }
        let p = pal(ui);
        let n = cast.len();
        let mut go = None;
        let list = scroll("map-people").show_viewport(ui, |ui, view| {
            ui.set_height(n as f32 * PERSON);
            let (top, x) = (ui.max_rect().top(), ui.max_rect().x_range());
            for i in visible(view, PERSON, n) {
                let c = cast[i];
                let y = top + i as f32 * PERSON;
                let rect = Rect::from_x_y_ranges(x.shrink(8.0), y..=y + PERSON);
                let r = row_at(ui, rect, ("map-person", &c.name), false);
                let lines = many(c.lines as usize, "{} line", "{} lines");
                r.widget_info(|| WidgetInfo::labeled(Role::Button, true, format!("{}, {lines}", c.name)));
                let right = line(ui, &lines, font(Face::Regular, 12.0), p.ink2, 90.0);
                let w = at(ui, rect.right() - 8.0, rect.center().y, true, right);
                let g = line(ui, &c.name, font(Face::Regular, 13.0), p.ink, rect.width() - w - 28.0);
                at(ui, rect.left() + 8.0, rect.center().y, false, g);
                if r.clicked() {
                    go = next_speech(s, &c.name);
                }
                row_menu(&r, 206.0, |ui| {
                    if menu_item(ui, tr("Rename everywhere…"), "", None, !s.is_read_only()) {
                        let at = pos2(rect.right() + 14.0, rect.top() - 8.0);
                        self.rename = Some(Rename { old: c.name.clone(), new: c.name.clone(), at, started: false });
                    }
                });
                tip(r, tr("Go to the next line of this character"), "");
            }
        });
        rule(ui, list.state.clamped_offset().y);
        if let Some(id) = go {
            s.go_to(id);
            out.push(Event::Reveal);
        }
    }

    fn note_rows(&mut self, ui: &mut Ui, s: &mut Session, out: &mut Vec<Event>) {
        if self.notes.is_empty() {
            return empty(ui, tr("Notes you pin to the text show here."));
        }
        let p = pal(ui);
        let (notes, tall) = (self.notes.clone(), self.tall.clone());
        let free = !s.is_read_only();
        let mut edit = None;
        let list = scroll("map-notes").show_viewport(ui, |ui, view| {
            ui.set_height(tall.iter().sum());
            let (top, x) = (ui.max_rect().top(), ui.max_rect().x_range());
            let mut y = 0.0;
            for (n, h) in notes.iter().zip(tall.iter()) {
                let rect = Rect::from_x_y_ranges(x.shrink(8.0), top + y..=top + y + h);
                let seen = y < view.max.y && y + h > view.min.y;
                y += h;
                let mine = self.note.as_ref().is_some_and(|e| e.id == n.id);
                if mine && std::mem::take(&mut self.find_note) {
                    ui.scroll_to_rect(rect, None);
                }
                if !seen {
                    continue;
                }
                let r = row_at(ui, rect, ("map-note", n.id.0), mine);
                let where_ = place(n);
                r.widget_info(|| WidgetInfo::labeled(Role::Button, true, format!("{}, {where_}", n.note.text.trim())));
                let ink = if n.note.done { p.ink3 } else { p.ink };
                let g = note_text(ui, n, self.tall_for);
                let left = x.min + TEXT;
                let line_y = rect.top() + 6.0 + g.size().y;
                ui.painter().galley_with_override_text_color(pos2(left, rect.top() + 6.0), g, ink);
                let small = line(ui, &where_, font(Face::Regular, 11.0), p.ink2, rect.right() - left - 34.0);
                at(ui, left, line_y + 8.0, false, small);

                let b = Rect::from_center_size(pos2(x.min + 23.0, rect.top() + 15.0), vec2(15.0, 15.0));
                let t =
                    ui.interact(b.expand(4.0), r.id.with("tick"), if free { Sense::click() } else { Sense::hover() });
                t.widget_info(|| WidgetInfo::selected(Role::CheckBox, free, n.note.done, tr("Done")));
                let on = free && (t.hovered() || t.has_focus());
                let fill = if n.note.done { p.ink3 } else { paper_or(n, &p) };
                ui.painter().rect(b, 4.0, fill, Stroke::new(1.0, if on { p.ink2 } else { p.edge }), StrokeKind::Inside);
                if n.note.done || on {
                    // on a paper colour the ink stays dark at night too
                    let plain = n.note.color == Default::default();
                    let c = match n.note.done {
                        true => p.panel,
                        false if plain => p.ink2,
                        false => sa_kit::theme::LIGHT.ink2,
                    };
                    paint_icon(ui, Icon::Check, b, 9.0, c);
                }
                if t.clicked() {
                    s.edit_note(n.id, |x| x.done = !x.done);
                }
                let mut open = r.double_clicked();
                if ui.rect_contains_pointer(rect) || mine {
                    let b = Rect::from_center_size(pos2(rect.right() - 15.0, line_y + 4.0), vec2(26.0, 26.0));
                    let hit = ui.scope_builder(UiBuilder::new().id_salt(("pen", n.id.0)).max_rect(b), |ui| {
                        Button::icon_only(Icon::Pencil, tr("Edit note")).show(ui).clicked()
                    });
                    open |= hit.inner;
                }
                row_menu(&r, 206.0, |ui| {
                    open |= menu_item(ui, tr("Edit note…"), "", None, true);
                    let t = if n.note.done { tr("Open again") } else { tr("Done") };
                    if menu_item(ui, t, "", None, free) {
                        s.edit_note(n.id, |x| x.done = !x.done);
                    }
                    menu_line(ui);
                    if menu_item(ui, tr("Delete note"), "", None, free) {
                        s.delete_note(n.id);
                        self.said = Some(Said::new(tr("Note deleted").into(), s));
                    }
                });
                if open {
                    edit = Some(n.id);
                } else if r.clicked()
                    && let Some(i) = s.index_of(n.para)
                {
                    s.select(Selection::at(Pos::new(i, n.start)));
                    out.push(Event::Reveal);
                }
                if let Some(e) = self.note.as_mut().filter(|_| mine) {
                    e.at = Some(pos2(rect.right() + 14.0, rect.top().max(ui.clip_rect().top()) - 8.0));
                }
            }
        });
        rule(ui, list.state.clamped_offset().y);
        if let Some(id) = edit {
            self.open_note(id);
        }
    }

    fn note_box(&mut self, ui: &Ui, s: &mut Session, panel: Rect, out: &mut Vec<Event>) {
        let Some(e) = &mut self.note else { return };
        // it was made in this very frame when it is not in the list yet
        if self.seen.read(s) {
            let mut n = s.notes();
            n.sort_by_key(|n| n.note.done);
            self.notes = Rc::new(n);
            self.tall_for = 0.0;
        }
        let Some(n) = self.notes.iter().find(|n| n.id == e.id) else {
            self.note = None;
            return;
        };
        let to = e.at.unwrap_or(pos2(panel.right() + 6.0, panel.center().y));
        match e.show(ui, s, n, to) {
            None => return,
            Some(Done::Left) => out.push(Event::Reveal),
            Some(Done::Closed) => {}
            Some(Done::Deleted) => {
                self.said = Some(Said::new(tr("Note deleted").into(), s));
                out.push(Event::Reveal);
            }
        }
        self.note = None;
    }

    fn rename_box(&mut self, ui: &Ui, s: &mut Session, out: &mut Vec<Event>) {
        let Some(r) = &mut self.rename else { return };
        let p = pal(ui);
        let ctx = ui.ctx().clone();
        let id = Id::unique("sa-rename");
        let field = id.with("name");
        let new = r.new.trim().to_owned();
        let same = |c: &&CastMember, n: &str| eq_ignore_case(&c.name, n);
        let taken = !eq_ignore_case(&new, &r.old) && s.cast().iter().any(|c| same(&c, &new));
        let lines = s.cast().iter().find(|c| same(c, &r.old)).map_or(0, |c| c.lines) as usize;
        let can = !new.is_empty() && new != r.old && !s.is_read_only();
        let enter = r.started && ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, Key::Enter));
        let (go, outside) = popover(&ctx, id, r.at, 256.0, |ui| {
            ui.spacing_mut().item_spacing.y = 8.0;
            sa_kit::strong(ui, &trf("Rename {}", &[&r.old]));
            Field::new(&mut r.new).id(field).name(tr("New name")).script().show(ui);
            let what = if taken {
                trf("{} is already in the script. The two become one character.", &[&caps(&new)])
            } else {
                trf("Changes {} and the name in every other line.", &[&many(lines, "{} speech", "{} speeches")])
            };
            sa_kit::paragraph(ui, &what, 12.0, p.ink2);
            ui.with_layout(Layout::right_to_left(Align::Min), |ui| {
                let b = Button::new(tr("Rename")).kind(Kind::Primary).enabled(can);
                let mut go = if b.show(ui).clicked() || (enter && can) { Some(true) } else { None };
                if sa_kit::quiet(ui, tr("Cancel")) {
                    go = Some(false);
                }
                go
            })
            .inner
        });
        if !r.started {
            r.started = true;
            take_over(&ctx, field, &r.new);
        }
        let esc = ctx.input(|i| i.key_pressed(Key::Escape));
        if go == Some(true) {
            let old = r.old.clone();
            let n = s.rename_character(&old, &new);
            let t =
                if n == 1 { trf("{} in 1 place", &[&caps(&new)]) } else { trf("{} in {} places", &[&caps(&new), &n]) };
            self.said = Some(Said::new(t, s));
        }
        if go.is_some() || esc || outside {
            self.rename = None;
        }
        if esc || go.is_some() {
            out.push(Event::Reveal);
        }
    }
}

enum Todo {
    New,
    Color(sa_model::PaperColor),
    Delete,
}

/// In a script with nothing in it the empty line becomes the first heading.
pub fn new_scene(s: &mut Session, after: Option<usize>) {
    if s.paras().len() == 1 && s.paras()[0].is_blank() {
        s.select(Selection::at(Pos::default()));
        s.set_element(Element::SceneHeading);
    } else {
        s.new_scene(after);
    }
}

fn paint_scene(ui: &Ui, row: &SceneRow, rect: Rect, dragged: bool) {
    let p = pal(ui);
    let fade = |c: egui::Color32| if dragged { c.gamma_multiply(0.4) } else { c };
    let left = rect.left() - 8.0 + TEXT;
    let right = rect.right() - 8.0;
    let (y1, y2) = (rect.top() + 14.0, rect.top() + 30.0);
    let n = line(ui, &row.number, font(Face::Regular, 12.0), fade(p.ink2), TEXT - 20.0);
    at(ui, rect.left() + 8.0, y1, false, n);
    let h = heading(&row.heading);
    let mut end = right;
    if row.info.color != Default::default() {
        let b = Rect::from_center_size(pos2(right - 4.5, y1), vec2(9.0, 9.0));
        let c = fade(paper(row.info.color, p.dark));
        ui.painter().rect(b, 2.0, c, Stroke::new(1.0, fade(p.edge)), StrokeKind::Inside);
        end -= 16.0;
    }
    let first = row.heading[..h.place.end].trim();
    let first = if first.is_empty() { tr("Empty Scene Heading") } else { first };
    at(ui, left, y1, false, line(ui, first, font(Face::Medium, 13.0), fade(p.ink), end - left));
    let time = line(ui, &clock(row.seconds), font(Face::Regular, 11.0), fade(p.ink2), 60.0);
    let w = at(ui, right, y2, true, time);
    let page = trf("page {}", &[&row.page]);
    let when = row.heading[h.time].trim();
    let second = if when.is_empty() { page } else { format!("{when}, {page}") };
    at(ui, left, y2, false, line(ui, &second, font(Face::Regular, 11.0), fade(p.ink2), right - w - 8.0 - left));
}

fn paper_or(n: &NoteAt, p: &sa_kit::Palette) -> egui::Color32 {
    if n.note.color == Default::default() { p.field } else { paper(n.note.color, p.dark) }
}

fn note_text(ui: &Ui, n: &NoteAt, width: f32) -> std::sync::Arc<egui::Galley> {
    let t = n.note.text.trim();
    let t = if t.is_empty() { tr("Empty note") } else { t };
    wrapped(ui, t, font(Face::Regular, 13.0), egui::Color32::PLACEHOLDER, width - TEXT - 18.0, 2)
}

fn empty(ui: &mut Ui, t: &str) {
    let b = ui.available_rect_before_wrap().shrink2(vec2(16.0, 0.0));
    ui.scope_builder(UiBuilder::new().max_rect(b), |ui| sa_kit::paragraph(ui, t, 12.0, pal(ui).ink3));
}

/// A line under the heading while there is more of the list above.
fn rule(ui: &Ui, offset: f32) {
    if offset > 0.5 {
        let r = ui.clip_rect();
        ui.painter().hline(r.x_range().shrink(16.0), r.top() + 0.5, Stroke::new(1.0, pal(ui).line));
    }
}

pub fn scroll(name: &'static str) -> ScrollArea {
    // dragging moves scenes, so it must not scroll
    let by = ScrollSource { drag: egui::scroll_area::DragScroll::Never, ..ScrollSource::ALL };
    ScrollArea::vertical().id_salt(name).auto_shrink(false).scroll_source(by)
}

/// The rows of one height that can be seen.
pub fn visible(view: Rect, h: f32, n: usize) -> std::ops::Range<usize> {
    let a = (view.min.y / h).floor().max(0.0) as usize;
    let b = (view.max.y / h).ceil().max(0.0) as usize;
    a.min(n)..b.min(n)
}

fn row_at(ui: &mut Ui, rect: Rect, id: impl std::hash::Hash + std::fmt::Debug, chosen: bool) -> Response {
    let id = Id::unique(id);
    ui.scope_builder(UiBuilder::new().id_salt(id).max_rect(rect), |ui| {
        sa_kit::row(ui, id, rect.height(), chosen, |_| ()).response
    })
    .inner
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn long_lists_share_the_panel() {
        assert_eq!(share(600.0, [126.0, 72.0, 90.0]), [126.0, 72.0, 90.0]);
        // nine scenes and a half: what is under them stays whole
        assert_eq!(share(600.0, [2520.0, 72.0, 90.0]), [9.5 * SCENE, 72.0, 90.0]);
        assert_eq!(share(600.0, [2520.0, 912.0, 900.0]), [6.5 * SCENE, 5.5 * PERSON, 195.0]);
        // few scenes, many notes: no room is wasted
        assert_eq!(share(600.0, [84.0, 48.0, 2000.0]), [84.0, 48.0, 468.0]);
        for room in [-40.0, 0.0, 20.0, 200.0, 253.0, 300.0, 471.0, 900.0] {
            for want in [[500.0; 3], [2520.0, 24.0, 42.0], [42.0, 2400.0, 42.0], [84.0, 480.0, 60.0]] {
                let g = share(room, want);
                let all: f32 = g.iter().sum();
                assert!(all <= room.max(0.0) + 0.01 && g.iter().all(|h| *h >= 0.0), "{room} {want:?}: {g:?}");
            }
        }
    }

    #[test]
    fn a_click_steps_through_the_speeches_and_goes_round() {
        let mut s = Session::sample();
        let all: Vec<_> = s
            .paras()
            .iter()
            .filter(|p| p.text.starts_with("AINA") && p.element == Element::Character)
            .map(|p| p.id)
            .collect();
        s.go_to(s.paras()[0].id);
        for id in all.iter().chain([&all[0]]) {
            let next = next_speech(&s, "aina").unwrap();
            assert_eq!(next, *id);
            s.go_to(next);
        }
        assert_eq!(next_speech(&s, "NOBODY"), None);
        s.step(sa_session::Step::DocEnd, false);
        assert_eq!(next_speech(&s, "AINA"), Some(all[0]));
    }

    #[test]
    fn a_new_name_shows_when_it_is_written() {
        let mut s = Session::sample();
        let n = speakers(&s).len();
        s.step(sa_session::Step::DocEnd, false);
        s.enter();
        s.set_element(Element::Character);
        s.insert_text("PENGHULU");
        assert_eq!(speakers(&s).len(), n, "still being typed");
        s.enter();
        assert_eq!((s.element(), speakers(&s).len()), (Element::Dialogue, n + 1));
        // a cue of somebody who has spoken before hides nobody
        s.go_to(next_speech(&s, "AINA").unwrap());
        assert_eq!(speakers(&s).len(), n + 1);
    }

    #[test]
    fn the_first_scene_takes_the_empty_line() {
        let mut s = Session::new(sa_model::Project::blank("t"));
        new_scene(&mut s, None);
        assert_eq!((s.paras().len(), s.element()), (1, Element::SceneHeading));
        s.insert_text("INT. LAMP ROOM");
        new_scene(&mut s, Some(0));
        assert_eq!(s.scenes().len(), 2);
    }
}
