//! The Shot List of one scene: a table to write in.

use crate::ai::{Ai, Job, MaybeShot};
use crate::drafts::{Drafts, Place, shot_part};
use crate::parts::{Lined, Said, at, dashed, inside, many, right_menu, say, wrapped};
use egui::{Align, CornerRadius, Id as Slot, Key, Layout, Popup, Rect, Role, ScrollArea, Sense, Stroke, StrokeKind};
use egui::{Ui, WidgetInfo, pos2, vec2};
use sa_element::clock;
use sa_kit::{Button, Face, Icon, Kind, font, line, menu, menu_item, paint_icon, pal, tr, trf};
use sa_model::{Id, Shot};
use sa_session::Session;

const HEAD: f32 = 44.0;
const LINE: f32 = 18.0;
const PAD: f32 = 7.0;

const SIZES: [&str; 8] =
    ["Extreme wide", "Wide", "Full", "Medium", "Medium close-up", "Close-up", "Extreme close-up", "Insert"];
const ANGLES: [&str; 6] = ["Eye level", "High", "Low", "Overhead", "Over the shoulder", "Point of view"];
const MOVES: [&str; 7] = ["Static", "Pan", "Tilt", "Dolly", "Tracking", "Handheld", "Zoom"];

/// A, B… Z, AA, AB…
pub fn letters(mut n: usize) -> String {
    let mut out = Vec::new();
    loop {
        out.push(char::from(b'A' + (n % 26) as u8));
        match n / 26 {
            0 => break,
            more => n = more - 1,
        }
    }
    out.iter().rev().collect()
}

/// Left edges of the columns and the width of each: number, five columns of text, source.
fn columns(rect: Rect) -> [(f32, f32); 7] {
    let fixed = [52.0, 124.0, 124.0, 124.0, 0.0, 170.0, 108.0];
    let whole = rect.width() - 48.0;
    let wide = (whole - fixed.iter().sum::<f32>()).max(140.0);
    // a narrow window takes a little from all of them
    let squeeze = (whole / (fixed.iter().sum::<f32>() + wide)).min(1.0);
    let mut x = rect.left() + 24.0;
    let mut out = [(0.0, 0.0); 7];
    for (i, w) in fixed.iter().enumerate() {
        let w = if i == 4 { wide } else { *w } * squeeze;
        out[i] = (x, w);
        x += w;
    }
    out
}

enum Todo {
    Add(Option<Id>),
    Delete(Id),
    Move(Id, isize),
    Set(Id, usize, &'static str),
    Keep(Vec<u64>),
    Drop(Vec<u64>),
}

#[derive(Default)]
pub struct ShotList {
    pub drafts: Drafts,
    /// A cell that gets the keyboard once it is there.
    focus: Option<Slot>,
}

impl ShotList {
    pub fn show(
        &mut self,
        ui: &mut Ui,
        s: &mut Session,
        ai: &mut Ai,
        rect: Rect,
        scene: usize,
        said: &mut Option<Said>,
    ) {
        let p = pal(ui);
        let id = s.scenes()[scene].id;
        let number = s.scenes()[scene].number.clone();
        ui.painter().rect_filled(rect, 0.0, p.panel);
        ui.painter().hline(rect.x_range(), rect.top() + 0.5, Stroke::new(1.0, p.line));
        let shots: Vec<Shot> = s.side().shots.iter().filter(|x| x.scene == id).cloned().collect();
        let waiting: Vec<u64> = ai.shots.iter().filter(|x| x.shot.scene == id).map(|x| x.id).collect();
        let mut todo = None;

        let top = Rect::from_min_size(rect.min, vec2(rect.width(), HEAD));
        self.top(ui, s, ai, top, scene, shots.len(), &waiting, &mut todo);

        let cols = columns(rect);
        let names = [tr("Shot"), tr("Size"), tr("Angle"), tr("Move"), tr("Content"), tr("Items"), tr("Source")];
        let y = top.bottom() + 6.0;
        for (t, (x, w)) in names.iter().zip(cols) {
            at(ui, x, y, false, line(ui, t, font(Face::Regular, 11.0), p.ink3, w - 8.0));
        }
        let body = rect.with_min_y(top.bottom() + 18.0);
        ui.painter().hline(rect.x_range().shrink(24.0), body.top() - 0.5, Stroke::new(1.0, p.line));
        if shots.is_empty() && waiting.is_empty() {
            crate::parts::empty(ui, body, tr("No shots for this scene yet."));
        }
        inside(ui, "shots", body, Layout::top_down(Align::Min), |ui| {
            ui.shrink_clip_rect(body);
            let area = ScrollArea::vertical().id_salt(("shots", id.0)).auto_shrink([false, false]);
            area.show(ui, |ui| {
                ui.spacing_mut().item_spacing.y = 0.0;
                ui.add_enabled_ui(!s.is_read_only(), |ui| {
                    for (i, x) in shots.iter().enumerate() {
                        let n = format!("{number}{}", letters(i));
                        self.row(ui, s, &n, x, i, shots.len(), &cols, &mut todo);
                    }
                    if !waiting.is_empty() {
                        ui.add_space(4.0);
                        let from = ui.cursor().top();
                        let mut n = shots.len();
                        for m in ai.shots.iter_mut().filter(|x| x.shot.scene == id) {
                            waiting_row(ui, &format!("{number}{}", letters(n)), m, &cols, &mut todo);
                            n += 1;
                        }
                        let all = Rect::from_x_y_ranges(rect.x_range().shrink(14.0), from..=ui.cursor().top());
                        dashed(ui, all);
                    }
                    ui.add_space(16.0);
                });
            });
        });
        self.drafts.end_frame(s);
        if let Some(t) = todo {
            self.run(s, ai, id, t, said);
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn top(
        &mut self,
        ui: &mut Ui,
        s: &mut Session,
        ai: &mut Ai,
        rect: Rect,
        scene: usize,
        n: usize,
        waiting: &[u64],
        todo: &mut Option<Todo>,
    ) {
        let p = pal(ui);
        let y = rect.center().y;
        let g = line(ui, tr("Shot List"), font(Face::Semibold, 13.0), p.ink, 200.0);
        let w = at(ui, rect.left() + 24.0, y, false, g);
        let long = clock(s.scene_seconds()[scene]);
        let t = trf("{}. The scene is about {}.", &[&many(n, "{} shot", "{} shots"), &long]);
        let g = line(ui, &t, font(Face::Regular, 12.0), p.ink2, 300.0);
        let x = rect.left() + 24.0 + w + 10.0;
        let w = at(ui, x, y, false, g);
        say(ui, Rect::from_min_size(pos2(x, y - 9.0), vec2(w, 18.0)), ui.scope_id().with("shot-count"), &t);
        let id = s.scenes()[scene].id;
        inside(ui, "shot-tools", rect.shrink2(vec2(24.0, 0.0)), Layout::right_to_left(Align::Center), |ui| {
            ui.spacing_mut().item_spacing.x = 8.0;
            let b = Button::new(tr("Shot")).icon(Icon::Plus).enabled(!s.is_read_only());
            if b.tip(tr("Add a shot at the end"), "").show(ui).clicked() {
                *todo = Some(Todo::Add(None));
            }
            if ai.offers(s) {
                ai.button(ui, s, Job::Shots(id), tr("The AI plans shots, you check them"));
            }
            if !waiting.is_empty() {
                if Button::new(tr("Discard all")).kind(Kind::Quiet).show(ui).clicked() {
                    *todo = Some(Todo::Drop(waiting.to_vec()));
                }
                let t = many(waiting.len(), "Keep {} shot", "Keep {} shots");
                if Button::new(&t).kind(Kind::Ai).enabled(!s.is_read_only()).show(ui).clicked() {
                    *todo = Some(Todo::Keep(waiting.to_vec()));
                }
            }
        });
    }

    #[allow(clippy::too_many_arguments)]
    fn row(
        &mut self,
        ui: &mut Ui,
        s: &mut Session,
        number: &str,
        x: &Shot,
        i: usize,
        n: usize,
        cols: &[(f32, f32); 7],
        todo: &mut Option<Todo>,
    ) {
        let p = pal(ui);
        // a cell being written in may be taller than what the script has
        let h = height(ui, x, cols).max(ui.data(|d| d.get_temp(Slot::unique(("shot-tall", x.id.0)))).unwrap_or(0.0));
        let (rect, r) = ui.allocate_exact_size(vec2(ui.available_width(), h), Sense::click());
        r.widget_info(|| WidgetInfo::labeled(Role::Row, true, trf("Shot {}", &[&number])));
        if !ui.is_rect_visible(rect) {
            return;
        }
        let y = rect.top() + PAD + LINE / 2.0;
        at(ui, cols[0].0, y, false, line(ui, number, font(Face::Medium, 13.0), p.ink, cols[0].1 - 6.0));
        let mut tall: f32 = 0.0;
        for (k, name) in PARTS.iter().enumerate() {
            let cell = cell_rect(rect, cols[k + 1]);
            let place = Place::Shot(x.id, k);
            let slot = place.slot();
            let enter = ui.memory(|m| m.has_focus(slot)) && ui.input_mut(|i| i.consume_key(NONE, Key::Enter));
            let r = self.drafts.field(ui, s, &place, |ui, t, slot| cell_field(ui, slot, t, cell, tr(name), number));
            if let Some(r) = r {
                tall = tall.max(r.rect.height() + 2.0 * PAD + 1.0);
                if self.focus == Some(slot) {
                    r.request_focus();
                    self.focus = None;
                }
            }
            if enter {
                // on to the next shot, and past the last one to a new shot
                let list: Vec<Id> = s.side().shots.iter().filter(|o| o.scene == x.scene).map(|o| o.id).collect();
                match list.get(i + 1) {
                    Some(id) => self.focus = Some(Place::Shot(*id, k).slot()),
                    None => *todo = Some(Todo::Add(None)),
                }
            }
            if let Some(v) = choices(ui, slot, cell, k) {
                *todo = Some(Todo::Set(x.id, k, v));
            }
        }
        ui.data_mut(|d| d.insert_temp(Slot::unique(("shot-tall", x.id.0)), tall));
        let (t, c) = if x.from_ai { (tr("AI, checked"), p.ai) } else { (tr("You"), p.ink2) };
        at(ui, cols[6].0, y, false, line(ui, t, font(Face::Regular, 12.0), c, cols[6].1 - 28.0));
        let bin = Rect::from_min_size(pos2(cols[6].0 + cols[6].1 - 26.0, y - 13.0), vec2(26.0, 26.0));
        let near = ui.rect_contains_pointer(rect);
        if icon_at(ui, slot_of(x, "bin"), bin, Icon::Trash, &trf("Delete shot {}", &[&number]), near) {
            *todo = Some(Todo::Delete(x.id));
        }
        ui.painter().hline(rect.x_range().shrink(24.0), rect.bottom() - 0.5, Stroke::new(1.0, p.line));
        right_menu(&r, 180.0, |ui| {
            if menu_item(ui, tr("New shot below"), "", None, true) {
                *todo = Some(Todo::Add(Some(x.id)));
            }
            if menu_item(ui, tr("Move up"), "", None, i > 0) {
                *todo = Some(Todo::Move(x.id, -1));
            }
            if menu_item(ui, tr("Move down"), "", None, i + 1 < n) {
                *todo = Some(Todo::Move(x.id, 1));
            }
            if menu_item(ui, tr("Delete shot"), "", None, true) {
                *todo = Some(Todo::Delete(x.id));
            }
        });
    }

    fn run(&mut self, s: &mut Session, ai: &mut Ai, scene: Id, t: Todo, said: &mut Option<Said>) {
        // what was being typed is part of the shots that move
        self.drafts.finish(s);
        match t {
            Todo::Add(after) => {
                let id = s.new_id();
                s.edit_side("Add shot", |x| {
                    let at =
                        after.and_then(|a| x.shots.iter().position(|o| o.id == a)).map_or(x.shots.len(), |i| i + 1);
                    x.shots.insert(at, Shot { id, scene, ..Shot::default() });
                });
                self.focus = Some(Place::Shot(id, 0).slot());
            }
            Todo::Delete(id) => {
                s.edit_side("Delete shot", |x| x.shots.retain(|o| o.id != id));
                *said = Some(Said::new(tr("Shot deleted.").into(), s));
            }
            Todo::Move(id, by) => move_shot(s, id, by),
            Todo::Set(id, k, v) => s.edit_side("Shot List", |x| {
                x.shots.iter_mut().filter(|o| o.id == id).for_each(|o| *shot_part(o, k) = v.to_owned());
            }),
            Todo::Keep(ids) => {
                let n = ai.keep_shots(s, &ids);
                *said = Some(Said::new(many(n, "{} shot is on the list.", "{} shots are on the list."), s));
            }
            Todo::Drop(ids) => ai.shots.retain(|x| !ids.contains(&x.id)),
        }
    }
}

const NONE: egui::Modifiers = egui::Modifiers::NONE;
const PARTS: [&str; 5] = ["Size", "Angle", "Move", "Content", "Items"];

/// Past the next shot of the same scene; the shots of other scenes stay where they are.
pub fn move_shot(s: &mut Session, id: Id, by: isize) {
    s.edit_side("Move shot", |x| {
        let Some(scene) = x.shots.iter().find(|o| o.id == id).map(|o| o.scene) else { return };
        let mine: Vec<usize> = (0..x.shots.len()).filter(|i| x.shots[*i].scene == scene).collect();
        let Some(at) = mine.iter().position(|i| x.shots[*i].id == id) else { return };
        if let Some(to) = at.checked_add_signed(by).and_then(|n| mine.get(n)) {
            x.shots.swap(mine[at], *to);
        }
    });
}

fn slot_of(x: &Shot, what: &str) -> Slot {
    Slot::unique(("plan-shot", x.id.0, what))
}

fn cell_rect(row: Rect, (x, w): (f32, f32)) -> Rect {
    Rect::from_min_max(pos2(x - 6.0, row.top() + 2.0), pos2(x + w - 10.0, row.bottom() - 3.0))
}

fn text_width(w: f32) -> f32 {
    w - 16.0
}

fn height(ui: &Ui, x: &Shot, cols: &[(f32, f32); 7]) -> f32 {
    let c = pal(ui).ink;
    let one = |t: &str, k: usize| {
        wrapped(ui, t, font(Face::Regular, 13.0), c, text_width(cols[k].1), usize::MAX, LINE).size().y
    };
    let all = [&x.size, &x.angle, &x.movement, &x.content, &x.items];
    all.iter().enumerate().map(|(k, t)| one(t, k + 1)).fold(LINE, f32::max) + 2.0 * PAD + 1.0
}

fn cell_field(ui: &mut Ui, slot: Slot, t: &mut String, cell: Rect, name: &str, number: &str) -> egui::Response {
    let p = pal(ui);
    let back = ui.painter().add(egui::Shape::Noop);
    let text = Rect::from_min_max(cell.min + vec2(6.0, PAD - 2.0), cell.max - vec2(0.0, 2.0));
    let r = ui.push_id(slot, |ui| {
        inside(ui, "cell", text, Layout::top_down(Align::Min), |ui| {
            let name = format!("{name}, {number}");
            let font = font(Face::Regular, 13.0);
            Lined { id: slot, font, line_height: LINE, name: &name, hint: "", enter: false }.show(ui, t)
        })
    });
    let r = r.inner;
    let round = CornerRadius::same(4);
    if r.has_focus() {
        let edge = Stroke::new(1.5, p.app);
        ui.painter().set(back, egui::epaint::RectShape::new(cell, round, p.field, edge, StrokeKind::Inside));
    } else if ui.is_enabled() && ui.rect_contains_pointer(cell) {
        ui.painter().set(back, egui::epaint::RectShape::filled(cell, round, p.hover));
    }
    r
}

/// The usual words for size, angle and move, behind an arrow that shows with the pointer.
fn choices(ui: &mut Ui, slot: Slot, cell: Rect, column: usize) -> Option<&'static str> {
    let list: &[&'static str] = match column {
        0 => &SIZES,
        1 => &ANGLES,
        2 => &MOVES,
        _ => return None,
    };
    let p = pal(ui);
    let rect = Rect::from_min_size(pos2(cell.right() - 20.0, cell.top() + 3.0), vec2(18.0, 20.0));
    let r = ui.interact(rect, slot.with("choices"), Sense::click());
    r.widget_info(|| WidgetInfo::labeled(Role::Button, true, trf("Choose: {}", &[&tr(PARTS[column])])));
    let open = Popup::is_id_open(ui.ctx(), Popup::default_response_id(&r));
    if ui.is_enabled() && (ui.rect_contains_pointer(cell) || open || r.has_focus()) {
        ui.painter().rect_filled(rect, CornerRadius::same(4), if r.hovered() || open { p.chosen } else { p.hover });
        paint_icon(ui, Icon::Down, rect, 8.0, p.ink2);
    }
    let mut hit = None;
    menu(&r, 170.0, |ui| {
        for v in list {
            if menu_item(ui, v, "", None, true) {
                hit = Some(*v);
            }
        }
    });
    hit
}

/// A small symbol in a row, painted only when `shown`. It can always be reached with the keyboard.
fn icon_at(ui: &mut Ui, slot: Slot, rect: Rect, icon: Icon, name: &str, shown: bool) -> bool {
    let p = pal(ui);
    let r = ui.interact(rect, slot, Sense::click());
    r.widget_info(|| WidgetInfo::labeled(Role::Button, true, name));
    if shown || r.has_focus() {
        if r.hovered() || r.has_focus() {
            ui.painter().rect_filled(rect, CornerRadius::same(6), p.chosen);
        }
        paint_icon(ui, icon, rect, 12.0, p.ink2);
    }
    let hit = r.clicked();
    sa_kit::tip(r, name, "");
    hit
}

/// A shot from the AI: it can be corrected here, and is on the list only once it is kept.
fn waiting_row(ui: &mut Ui, number: &str, m: &mut MaybeShot, cols: &[(f32, f32); 7], todo: &mut Option<Todo>) {
    let p = pal(ui);
    let h = height(ui, &m.shot, cols);
    let (rect, r) = ui.allocate_exact_size(vec2(ui.available_width(), h), Sense::hover());
    r.widget_info(|| WidgetInfo::labeled(Role::Row, true, trf("Suggested shot {}", &[&number])));
    if !ui.is_rect_visible(rect) {
        return;
    }
    let y = rect.top() + PAD + LINE / 2.0;
    at(ui, cols[0].0, y, false, line(ui, &format!("{number}?"), font(Face::Medium, 13.0), p.ai, cols[0].1 - 6.0));
    for (k, name) in PARTS.iter().enumerate() {
        let cell = cell_rect(rect, cols[k + 1]);
        let slot = Slot::unique(("plan-maybe-shot", m.id, k));
        cell_field(ui, slot, shot_part(&mut m.shot, k), cell, tr(name), number);
        if let Some(v) = choices(ui, slot, cell, k) {
            v.clone_into(shot_part(&mut m.shot, k));
        }
    }
    let x = cols[6].0 - 4.0;
    let place = Rect::from_min_size(pos2(x, y - 13.0), vec2(cols[6].1, 26.0));
    inside(ui, &format!("maybe-{}", m.id), place, Layout::left_to_right(Align::Center), |ui| {
        ui.spacing_mut().item_spacing.x = 2.0;
        if Button::new(tr("Keep")).kind(Kind::Quiet).show(ui).clicked() {
            *todo = Some(Todo::Keep(vec![m.id]));
        }
        if Button::icon_only(Icon::Close, tr("Discard")).show(ui).clicked() {
            *todo = Some(Todo::Drop(vec![m.id]));
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn letters_go_on_after_z() {
        let got: Vec<_> = [0, 1, 25, 26, 51, 52, 701, 702].map(letters).into();
        assert_eq!(got, ["A", "B", "Z", "AA", "AZ", "BA", "ZZ", "AAA"]);
    }

    #[test]
    fn moving_a_shot_stays_in_its_scene() {
        let mut s = Session::sample();
        let ids: Vec<Id> = s.scenes().iter().map(|x| x.id).collect();
        let shot = |id: u64, scene: usize| Shot { id: Id(id), scene: ids[scene], ..Shot::default() };
        s.edit_side("x", |x| x.shots = vec![shot(901, 0), shot(902, 1), shot(903, 0)]);
        let order = |s: &Session| s.side().shots.iter().map(|x| x.id.0).collect::<Vec<_>>();
        move_shot(&mut s, Id(903), -1);
        assert_eq!(order(&s), [903, 902, 901]);
        let r = s.revision();
        move_shot(&mut s, Id(903), -1);
        move_shot(&mut s, Id(902), 1);
        assert_eq!((order(&s), s.revision()), (vec![903, 902, 901], r));
    }
}
