//! The Storyline under the board: a ruler, the Acts as the writer plans them, the scenes as they really are.

use crate::Event;
use crate::drafts::{ActPart, Drafts, Place};
use crate::parts::{Now, Said, at, beside_pointer, inside, now, paper, popover, right_menu, say, wrapped};
use crate::storyline::{Measure, Unit, acts, landing, step, target, three};
use egui::{Align, CornerRadius, CursorIcon, Id as Slot, Key, Layout, Pos2, Rect, Response, Role, Sense, Stroke};
use egui::{StrokeKind, Ui, WidgetInfo, pos2, vec2};
use sa_element::clock;
use sa_kit::{Button, Face, Field, Icon, Kind, font, line, menu_item, note, pal, segmented, tr, trf};
use sa_model::{Act, Id};
use sa_page::eighths_text;
use sa_session::Session;
use std::rc::Rc;

pub const HEIGHT: f32 = 184.0;
/// The names of the lanes stand left of this.
const GUTTER: f32 = 76.0;

#[derive(Clone, Copy, Debug, PartialEq)]
enum Drag {
    /// The end of an Act: its target now.
    Act { id: Id, pages: f32 },
    /// A scene, and the scene it would stand before.
    Scene { from: usize, to: usize },
}

pub struct Lane {
    unit: Unit,
    measure: Option<(Now, Unit, Rc<Measure>)>,
    /// 1 shows the whole story.
    scale: f32,
    /// Points scrolled to the right.
    off: f32,
    drag: Option<(Drag, Now)>,
    /// The Act whose details are open, and where.
    open: Option<(Id, Pos2)>,
    pub drafts: Drafts,
}

impl Default for Lane {
    fn default() -> Self {
        Lane {
            unit: Unit::Pages,
            measure: None,
            scale: 1.0,
            off: 0.0,
            drag: None,
            open: None,
            drafts: Drafts::default(),
        }
    }
}

/// From the unit to the screen.
#[derive(Clone, Copy)]
struct Scale {
    left: f32,
    points: f32,
}

impl Scale {
    fn x(self, at: f32) -> f32 {
        self.left + at * self.points
    }
    fn at(self, x: f32) -> f32 {
        (x - self.left) / self.points
    }
}

fn pages_text(pages: f32) -> String {
    let e = (pages * 8.0).round().max(0.0) as u32;
    trf(if e <= 8 { "{} page" } else { "{} pages" }, &[&eighths_text(e)])
}

impl Lane {
    fn measure(&mut self, s: &Session) -> Rc<Measure> {
        let key = now(s);
        match &self.measure {
            Some((k, u, m)) if *k == key && *u == self.unit => m.clone(),
            _ => {
                let m = Rc::new(Measure::new(s, self.unit));
                self.measure = Some((key, self.unit, m.clone()));
                m
            }
        }
    }

    fn length(&self, x: f32) -> String {
        match self.unit {
            Unit::Pages => pages_text(x),
            Unit::Minutes => clock(x * 60.0),
        }
    }

    /// `linked`: the scene of the chosen card.
    pub fn show(
        &mut self,
        ui: &mut Ui,
        s: &mut Session,
        rect: Rect,
        linked: Option<Id>,
        said: &mut Option<Said>,
        out: &mut Vec<Event>,
    ) {
        let p = pal(ui);
        ui.painter().rect_filled(rect, 0.0, p.panel);
        ui.painter().hline(rect.x_range(), rect.top() + 0.5, Stroke::new(1.0, p.line));
        if self.drag.is_some_and(|d| d.1 != now(s)) || ui.input(|i| i.key_pressed(Key::Escape)) {
            self.drag = None;
        }
        let locked = s.is_read_only();
        self.top(ui, s, Rect::from_min_size(rect.min + vec2(0.0, 6.0), vec2(rect.width(), 34.0)), locked);

        let m = self.measure(s);
        let mut list = s.side().acts.clone();
        if let Some((Drag::Act { id, pages }, _)) = self.drag {
            list.iter_mut().filter(|a| a.id == id).for_each(|a| a.pages = pages);
        }
        let plan = acts(&list, m.page);
        let track = Rect::from_min_max(
            pos2(rect.left() + GUTTER, rect.top() + 44.0),
            pos2(rect.right() - 24.0, rect.bottom() - 10.0),
        );
        // the ruler stands still while an Act is being stretched past its end
        let planned = acts(&s.side().acts, m.page).last().map_or(0.0, |x| x.1);
        let whole = m.end.max(planned).max(m.page);
        self.travel(ui, track);
        let points = track.width() / whole * self.scale;
        self.off = self.off.clamp(0.0, (whole * points - track.width()).max(0.0));
        let sc = Scale { left: track.left() - self.off, points };

        let row = |y: f32, h: f32| Rect::from_min_size(pos2(track.left(), track.top() + y), vec2(track.width(), h));
        let (ruler, act_row, scene_row) = (row(0.0, 18.0), row(24.0, 44.0), row(76.0, 46.0));
        for (t, r) in [(tr("Act"), act_row), (tr("Scene"), scene_row)] {
            at(ui, rect.left() + 24.0, r.top() + 13.0, false, line(ui, t, font(Face::Regular, 12.0), p.ink2, 50.0));
        }
        let clip = ui.clip_rect();
        ui.set_clip_rect(clip.intersect(track.expand2(vec2(2.0, 4.0))));
        self.ruler(ui, s, ruler, sc, whole);
        ui.add_enabled_ui(!locked, |ui| {
            if list.is_empty() {
                self.offer_acts(ui, s, act_row, m.end / m.page);
            }
            for (i, a) in list.iter().enumerate() {
                self.act(ui, s, a, plan[i], act_row, sc, m.page);
            }
            self.scenes(ui, s, &m, scene_row, sc, linked, out);
        });
        ui.set_clip_rect(clip);
        self.let_go(ui, s, said);
        self.details(ui, s);
        self.drafts.end_frame(s);
    }

    fn top(&mut self, ui: &mut Ui, s: &mut Session, rect: Rect, locked: bool) {
        let p = pal(ui);
        let room = rect.shrink2(vec2(24.0, 0.0));
        let w = at(
            ui,
            room.left(),
            room.center().y,
            false,
            line(ui, tr("Storyline"), font(Face::Semibold, 13.0), p.ink, 200.0),
        );
        let n = s.layout().pages.len();
        let t = format!("{}, {}", crate::parts::many(n, "{} page", "{} pages"), clock(s.total_seconds()));
        let g = line(ui, &t, font(Face::Regular, 12.0), p.ink2, 200.0);
        at(ui, room.left() + w + 10.0, room.center().y, false, g);
        inside(ui, "storyline-tools", room, Layout::right_to_left(Align::Center), |ui| {
            ui.spacing_mut().item_spacing.x = 8.0;
            segmented(ui, &mut self.unit, &[(Unit::Pages, tr("Pages")), (Unit::Minutes, tr("Minutes"))]);
            if !s.side().acts.is_empty() {
                let b = Button::new(tr("Act")).icon(Icon::Plus).kind(Kind::Quiet).enabled(!locked);
                if b.tip(tr("Add an Act at the end"), "").show(ui).clicked() {
                    let id = s.new_id();
                    let name = trf("Act {}", &[&(s.side().acts.len() + 1)]);
                    s.edit_side("Add Act", |x| x.acts.push(Act { id, name, text: String::new(), pages: 5.0 }));
                }
            }
            if self.scale > 1.01 {
                let b = Button::new(tr("Show all")).kind(Kind::Quiet).tip(tr("The whole story in the window"), "");
                if b.show(ui).clicked() {
                    (self.scale, self.off) = (1.0, 0.0);
                }
            }
        });
    }

    /// Two fingers move along the story, a pinch looks closer.
    fn travel(&mut self, ui: &Ui, track: Rect) {
        if self.drag.is_some() || !ui.rect_contains_pointer(track) {
            return;
        }
        let (by, zoom, q) = ui.input(|i| (i.smooth_scroll_delta(), i.zoom_delta(), i.pointer.hover_pos()));
        if zoom != 1.0
            && let Some(q) = q
        {
            let old = self.scale;
            self.scale = (self.scale * zoom).clamp(1.0, 30.0);
            let from = q.x - track.left();
            self.off = (self.off + from) * self.scale / old - from;
        }
        self.off -= if by.x.abs() > by.y.abs() { by.x } else { by.y };
    }

    fn ruler(&self, ui: &Ui, s: &Session, rect: Rect, sc: Scale, whole: f32) {
        let p = pal(ui);
        ui.painter().hline(rect.x_range(), rect.bottom() - 0.5, Stroke::new(1.0, p.line));
        let step = step(sc.points, if self.unit == Unit::Pages { 30.0 } else { 44.0 });
        let mut n = (sc.at(rect.left()) / step).floor().max(0.0) * step;
        while n < whole - 0.01 && sc.x(n) < rect.right() {
            let x = sc.x(n);
            let t = match self.unit {
                // page 1 begins at 0
                Unit::Pages => {
                    s.layout().pages.get(n as usize).map_or_else(|| (n as usize + 1).to_string(), |x| x.label.clone())
                }
                Unit::Minutes => clock(n * 60.0),
            };
            ui.painter().vline(x + 0.5, rect.bottom() - 6.0..=rect.bottom(), Stroke::new(1.0, p.edge));
            at(ui, x + 4.0, rect.top() + 7.0, false, line(ui, &t, font(Face::Regular, 11.0), p.ink3, 60.0));
            n += step;
        }
    }

    // ---- acts ----------------------------------------------------------------------------------------------------

    fn offer_acts(&self, ui: &mut Ui, s: &mut Session, rect: Rect, pages: f32) {
        inside(ui, "no-acts", rect.with_max_y(rect.top() + 28.0), Layout::left_to_right(Align::Center), |ui| {
            if Button::new(tr("Plan three Acts"))
                .tip(tr("A quarter, a half and a quarter of the story"), "")
                .show(ui)
                .clicked()
            {
                let limit = s.side().settings.time_limit.map_or(0.0, |t| t as f32 / 60.0);
                let long = three(pages.max(limit));
                let ids = [s.new_id(), s.new_id(), s.new_id()];
                s.edit_side("Plan Acts", |x| {
                    x.acts = (0..3)
                        .map(|i| Act {
                            id: ids[i],
                            name: trf("Act {}", &[&(i + 1)]),
                            text: String::new(),
                            pages: long[i],
                        })
                        .collect();
                });
            }
            note(ui, tr("How long each part should be. The script is not changed."));
        });
    }

    #[allow(clippy::too_many_arguments)]
    fn act(&mut self, ui: &mut Ui, s: &mut Session, a: &Act, span: (f32, f32), rect: Rect, sc: Scale, page: f32) {
        let p = pal(ui);
        let (x0, x1) = (sc.x(span.0), sc.x(span.1));
        if x1 < rect.left() - 8.0 || x0 > rect.right() + 8.0 {
            return;
        }
        let slot = Slot::unique(("plan-act", a.id.0));
        let body = Rect::from_min_max(pos2(x0, rect.top()), pos2((x1 - 5.0).max(x0 + 1.0), rect.bottom()));
        let r = ui.interact(body, slot, Sense::click());
        let long = self.length(a.pages * page);
        r.widget_info(|| WidgetInfo::labeled(Role::Button, true, format!("{}, {long}. {}", a.name, a.text)));
        let end = Rect::from_min_max(pos2(x1 - 6.0, rect.top() - 4.0), pos2(x1 + 6.0, rect.bottom()));
        let e = ui.interact(end, slot.with("end"), Sense::click_and_drag());
        e.widget_info(|| WidgetInfo::labeled(Role::Slider, true, trf("Target length of {}: {}", &[&a.name, &long])));
        let held = matches!(self.drag, Some((Drag::Act { id, .. }, _)) if id == a.id);
        if e.hovered() || held {
            ui.ctx().set_cursor_icon(CursorIcon::ResizeHorizontal);
        }
        let mine = self.open.is_some_and(|o| o.0 == a.id);
        if r.hovered() || r.has_focus() || mine {
            ui.painter().rect_filled(body, CornerRadius::same(4), p.hover);
        }
        // the span as a line with its end marked, not one more box
        let y = rect.top() + 0.5;
        let c = if held || e.hovered() || e.has_focus() { p.ink } else { p.ink2 };
        ui.painter().hline(x0..=x1 - 3.0, y, Stroke::new(1.5, p.ink2));
        ui.painter().vline(x1 - 3.0, y - 4.0..=y + 9.0, Stroke::new(if c == p.ink { 3.0 } else { 1.5 }, c));
        let w = x1 - x0 - 16.0;
        if w > 14.0 {
            let x = x0 + 4.0;
            let name = if a.name.trim().is_empty() { tr("Act") } else { &a.name };
            let g = line(ui, name, font(Face::Medium, 13.0), p.ink, w);
            let nw = at(ui, x, rect.top() + 14.0, false, g);
            if w - nw > 70.0 {
                let g = line(ui, &long, font(Face::Regular, 11.0), p.ink3, 80.0);
                at(ui, x + nw + 8.0, rect.top() + 14.5, false, g);
            }
            at(ui, x, rect.top() + 32.0, false, line(ui, &a.text, font(Face::Regular, 12.0), p.ink2, w));
        }

        if e.drag_started() {
            self.drag = Some((Drag::Act { id: a.id, pages: a.pages }, now(s)));
        }
        if let Some((Drag::Act { id, pages }, _)) = &mut self.drag
            && *id == a.id
            && let Some(q) = ui.input(|i| i.pointer.interact_pos())
        {
            *pages = target(span.0, sc.at(q.x), page);
            let t = pages_text(*pages);
            let t = if self.unit == Unit::Minutes { format!("{t}, {}", clock(*pages * page * 60.0)) } else { t };
            beside_pointer(ui.ctx(), &a.name, false, &t);
        }
        // the same with the keyboard
        if e.has_focus() {
            let by = ui.input(|i| i.num_presses(Key::ArrowRight) as f32 - i.num_presses(Key::ArrowLeft) as f32);
            self.stretch(s, a.id, by);
        }
        if r.clicked() {
            self.open = Some((a.id, pos2(body.left().max(rect.left()), rect.top() - 188.0)));
        }
        right_menu(&r, 180.0, |ui| {
            if menu_item(ui, tr("Edit…"), "", None, true) {
                self.open = Some((a.id, pos2(body.left().max(rect.left()), rect.top() - 188.0)));
            }
            if menu_item(ui, tr("Delete Act"), "", None, true) {
                s.edit_side("Delete Act", |x| x.acts.retain(|o| o.id != a.id));
            }
        });
        if self.open.is_none() && self.drag.is_none() {
            let t = if a.text.is_empty() { a.name.clone() } else { format!("{}: {}", a.name, a.text) };
            sa_kit::tip(r, &t, &long);
        }
    }

    fn stretch(&self, s: &mut Session, id: Id, by: f32) {
        if by != 0.0 {
            s.edit_side("Act length", |x| {
                x.acts.iter_mut().filter(|a| a.id == id).for_each(|a| a.pages = (a.pages + by / 8.0).max(0.125));
            });
        }
    }

    fn details(&mut self, ui: &mut Ui, s: &mut Session) {
        let Some((id, to)) = self.open else { return };
        let Some(a) = s.side().acts.iter().find(|a| a.id == id).cloned() else {
            self.open = None;
            return;
        };
        let ctx = ui.ctx().clone();
        let (delete, out) = popover(&ctx, Slot::unique("plan-act-details"), to, 280.0, |ui| {
            ui.spacing_mut().item_spacing.y = 8.0;
            let name = Place::Act(id, ActPart::Name);
            self.drafts.field(ui, s, &name, |ui, t, slot| Field::new(t).id(slot).name(tr("Name of the Act")).show(ui));
            let text = Place::Act(id, ActPart::Text);
            self.drafts.field(ui, s, &text, |ui, t, slot| {
                Field::new(t).id(slot).rows(2).hint(tr("What happens in it")).show(ui)
            });
            ui.horizontal(|ui| {
                note(ui, tr("Target"));
                let less = Button::icon_only(Icon::Minus, tr("Shorter")).show(ui).clicked();
                sa_kit::text(ui, &pages_text(a.pages));
                let more = Button::icon_only(Icon::Plus, tr("Longer")).show(ui).clicked();
                self.stretch(s, id, f32::from(i8::from(more) - i8::from(less)) * 8.0);
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    Button::icon_only(Icon::Trash, tr("Delete Act")).show(ui).clicked()
                })
                .inner
            })
            .inner
        });
        if delete {
            s.edit_side("Delete Act", |x| x.acts.retain(|o| o.id != id));
        }
        if delete || out || ctx.input(|i| i.key_pressed(Key::Escape)) {
            self.open = None;
        }
    }

    // ---- scenes --------------------------------------------------------------------------------------------------

    #[allow(clippy::too_many_arguments)]
    fn scenes(
        &mut self,
        ui: &mut Ui,
        s: &mut Session,
        m: &Measure,
        rect: Rect,
        sc: Scale,
        linked: Option<Id>,
        out: &mut Vec<Event>,
    ) {
        let p = pal(ui);
        if m.scenes.is_empty() {
            let t = tr("The scenes of the script stand here, each as wide as it is long.");
            let g = line(ui, t, font(Face::Regular, 12.0), p.ink2, rect.width());
            at(ui, rect.left(), rect.top() + 13.0, false, g);
            say(ui, rect, ui.scope_id().with("no-scenes"), t);
            return;
        }
        let first = m.scenes.partition_point(|x| sc.x(x.1) < rect.left());
        let mut go = None;
        for (i, &(from, to)) in m.scenes.iter().enumerate().skip(first) {
            let (x0, x1) = (sc.x(from), sc.x(to));
            if x0 > rect.right() {
                break;
            }
            let block = Rect::from_min_max(pos2(x0, rect.top()), pos2((x1 - 2.0).max(x0 + 1.0), rect.bottom()));
            let scene = &s.scenes()[i];
            let (id, head) = (scene.id, &s.paras()[scene.paras.start]);
            let shown = head.shown();
            let name = if shown.trim().is_empty() { tr("Empty Scene Heading") } else { shown.trim() };
            let long = self.length(to - from);
            let r = ui.interact(block, Slot::unique(("plan-scene", id.0)), Sense::click_and_drag());
            r.widget_info(|| {
                WidgetInfo::labeled(Role::Button, true, trf("Scene {}, {}, {}", &[&scene.number, &name, &long]))
            });
            let dim = matches!(self.drag, Some((Drag::Scene { from, .. }, _)) if from == i);
            let k = if dim { 0.4 } else { 1.0 };
            let color = head.scene.as_ref().map_or_else(Default::default, |x| x.color);
            let round = CornerRadius::same(2);
            ui.painter().rect_filled(block, round, paper(ui, color).gamma_multiply(k));
            let edge = if r.has_focus() {
                Stroke::new(2.0, p.app)
            } else if linked == Some(id) {
                Stroke::new(1.5, p.ink)
            } else if r.hovered() {
                Stroke::new(1.0, p.ink3)
            } else {
                Stroke::new(1.0, p.edge)
            };
            ui.painter().rect_stroke(block, round, edge, StrokeKind::Inside);
            let w = block.width() - 14.0;
            if w > 30.0 {
                let ink = |c: egui::Color32| c.gamma_multiply(k);
                let n = line(ui, &scene.number, font(Face::Medium, 12.0), ink(p.ink2), w);
                let nw = at(ui, block.left() + 8.0, block.top() + 14.0, false, n) + 8.0;
                if w - nw > 30.0 {
                    let g = line(ui, name, font(Face::ScriptBold, 12.0), ink(p.ink), w - nw);
                    at(ui, block.left() + 8.0 + nw, block.top() + 14.5, false, g);
                }
                let g = line(ui, &long, font(Face::Regular, 11.0), ink(p.ink2), w);
                at(ui, block.left() + 8.0, block.top() + 32.0, false, g);
            } else if w > -2.0 {
                let g = wrapped(ui, &scene.number, font(Face::Medium, 11.0), p.ink2, 60.0, 1, 14.0);
                if g.size().x < block.width() - 3.0 {
                    let x = block.center().x - g.size().x / 2.0;
                    at(ui, x, block.top() + 14.0, false, g);
                }
            }
            if r.double_clicked() || (r.has_focus() && ui.input(|i| i.key_pressed(Key::Enter))) {
                go = Some(id);
            }
            if r.drag_started() {
                self.drag = Some((Drag::Scene { from: i, to: i }, now(s)));
            }
            let tip = format!("{} {name}", scene.number);
            if self.drag.is_none() {
                self.scene_menu(s, &r, i, id, &mut go);
                sa_kit::tip(r, &tip, &long);
            }
        }
        if let Some(id) = go {
            s.go_to(id);
            out.push(Event::Reveal);
        }
        self.carry(ui, s, m, rect, sc);
    }

    /// The same moves for the keyboard and VoiceOver.
    fn scene_menu(&self, s: &mut Session, r: &Response, i: usize, id: Id, go: &mut Option<Id>) {
        right_menu(r, 190.0, |ui| {
            if menu_item(ui, tr("Open in the script"), "", None, true) {
                *go = Some(id);
            }
            if menu_item(ui, tr("Move earlier"), "", None, i > 0) {
                s.move_scene(i, i - 1);
            }
            if menu_item(ui, tr("Move later"), "", None, i + 1 < s.scenes().len()) {
                s.move_scene(i, i + 2);
            }
        });
    }

    fn carry(&mut self, ui: &Ui, s: &Session, m: &Measure, rect: Rect, sc: Scale) {
        let Some((Drag::Scene { from, to }, _)) = &mut self.drag else { return };
        let Some(q) = ui.input(|i| i.pointer.interact_pos()) else { return };
        ui.ctx().set_cursor_icon(CursorIcon::Grabbing);
        *to = landing(&m.scenes, sc.at(q.x));
        let moves = *to != *from && *to != *from + 1;
        let Some(me) = s.scenes().get(*from) else { return };
        if moves {
            let x = sc.x(m.scenes.get(*to).map_or(m.end, |x| x.0)) - 1.0;
            ui.painter().vline(x, rect.top() - 4.0..=rect.bottom() + 4.0, Stroke::new(2.0, pal(ui).app));
        }
        let effect = if moves {
            trf("Becomes scene {}.", &[&number_after(s, *from, *to)])
        } else {
            trf("Stays scene {}.", &[&me.number])
        };
        beside_pointer(ui.ctx(), s.paras()[me.paras.start].shown().trim(), true, &effect);
    }

    fn let_go(&mut self, ui: &Ui, s: &mut Session, said: &mut Option<Said>) {
        let (up, down) = ui.input(|i| (i.pointer.primary_released(), i.pointer.primary_down()));
        if down {
            return;
        }
        let Some((d, _)) = self.drag.take() else { return };
        if !up {
            return;
        }
        match d {
            Drag::Act { id, pages } => s.edit_side("Act length", |x| {
                x.acts.iter_mut().filter(|a| a.id == id).for_each(|a| a.pages = pages);
            }),
            Drag::Scene { from, to } if to != from && to != from + 1 => {
                let n = number_after(s, from, to);
                let old = s.scenes()[from].number.clone();
                s.move_scene(from, to);
                *said = Some(Said::new(trf("Scene {} is now scene {}.", &[&old, &n]), s));
            }
            Drag::Scene { .. } => {}
        }
    }
}

/// The number a scene gets when it stands before scene `to`. Fixed numbers do not move up.
fn number_after(s: &Session, from: usize, to: usize) -> String {
    let mut heads: Vec<_> = s.scenes().iter().map(|x| s.paras()[x.paras.start].clone()).collect();
    let head = heads.remove(from);
    let lands = if to > from { to - 1 } else { to };
    heads.insert(lands, head);
    sa_model::scenes(&heads)[lands].number.clone()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn says_the_number_it_will_have() {
        let mut s = Session::sample();
        let ids: Vec<Id> = s.scenes().iter().map(|x| x.id).collect();
        s.edit_scene(ids[1], |i| i.number = Some("7A".into()));
        for (from, to) in [(0, 3), (0, 2), (1, 0), (1, 3), (2, 0), (2, 1)] {
            let said = number_after(&s, from, to);
            s.move_scene(from, to);
            assert_eq!(s.scenes()[if to > from { to - 1 } else { to }].number, said, "{from} {to}");
            s.undo();
        }
    }

    #[test]
    fn lengths_in_words() {
        assert_eq!(
            (pages_text(0.5), pages_text(1.0), pages_text(3.75)),
            ("4/8 page".into(), "1 page".into(), "3 6/8 pages".into())
        );
    }
}
