//! Character Book: who they are, how they speak, and where they appear.

use crate::Event;
use crate::ai::{Ai, Job, speaker};
use crate::drafts::{Drafts, Place, ProfilePart, profile};
use crate::parts::{
    self, HEAD, Lined, Now, Said, at, dashed, inside, many, now, painted_row, popover, right_menu, say,
};
use crate::parts::{show_said, wrapped};
use egui::{Align, CornerRadius, Id as Slot, Key, Layout, Pos2, Rect, Role, ScrollArea, Sense, Stroke, StrokeKind};
use egui::{Ui, WidgetInfo, pos2, vec2};
use sa_ai::Feature;
use sa_kit::{Button, Face, Field, Icon, Kind, font, line, menu_item, note, paint_icon, pal, script, strong, tr, trf};
use sa_model::{CharacterProfile, Element, Id, eq_ignore_case, scene_at};
use sa_session::{Op, Session};
use std::rc::Rc;

const LEFT: f32 = 208.0;
const RIGHT: f32 = 304.0;
/// Ticked lines the AI gets at most.
const SAMPLES: usize = 15;
const LINE_ROW: f32 = 30.0;

/// Someone in the script, in the book, or both.
#[derive(Clone, Debug, PartialEq)]
struct Person {
    name: String,
    lines: u32,
    scenes: Vec<(Id, u32)>,
    first: Option<Id>,
}

/// One of their speeches: its Dialogue paragraph and the number of the scene.
struct Speech {
    para: Id,
    text: String,
    scene: String,
}

enum Ask {
    New(String),
    Rename(String),
}

#[derive(Default)]
pub struct Characters {
    uid: String,
    name: String,
    people: Option<(Now, Rc<Vec<Person>>)>,
    lines: Option<(Now, String, Rc<Vec<Speech>>)>,
    /// The line for Character Voice.
    line: Option<Id>,
    ask: Option<(Ask, Pos2, bool)>,
    drafts: Drafts,
    said: Option<Said>,
}

/// Those who speak, most lines first, then the profiles of those who do not (yet).
fn people(s: &Session) -> Vec<Person> {
    let mut out: Vec<Person> = s
        .cast()
        .iter()
        .map(|c| Person { name: c.name.clone(), lines: c.lines, scenes: c.scenes.clone(), first: Some(c.first) })
        .collect();
    for c in &s.side().characters {
        let name = sa_model::caps(c.name.trim()).into_owned();
        if !name.is_empty() && !out.iter().any(|p| eq_ignore_case(&p.name, &name)) {
            out.push(Person { name, lines: 0, scenes: Vec::new(), first: None });
        }
    }
    out
}

fn speeches(s: &Session, name: &str) -> Vec<Speech> {
    let mut out = Vec::new();
    let mut speaking = false;
    for (i, p) in s.paras().iter().enumerate() {
        match p.element {
            Element::Character => speaking = eq_ignore_case(sa_element::cue_name(&p.text), name),
            Element::Parenthetical => {}
            Element::Dialogue if speaking && !p.is_blank() => {
                let scene = scene_at(s.scenes(), i).map_or(String::new(), |k| s.scenes()[k].number.clone());
                out.push(Speech { para: p.id, text: p.text.trim().to_owned(), scene });
            }
            Element::Dialogue => {}
            _ => speaking = false,
        }
    }
    out
}

/// Tick a line, or take the tick off. At most [`SAMPLES`]; ticks of lines that are gone do not count.
fn tick_line(s: &mut Session, name: &str, para: Id) {
    let there: Vec<Id> = book(s, name).map_or(Vec::new(), |c| c.samples.clone());
    let live: Vec<Id> = there.iter().copied().filter(|id| s.index_of(*id).is_some()).collect();
    let on = live.contains(&para);
    if !on && live.len() >= SAMPLES {
        return;
    }
    let id = s.new_id();
    s.edit_side(if on { "Untick line" } else { "Tick line" }, |x| {
        let c = profile(&mut x.characters, name, id);
        c.samples = live;
        if on { c.samples.retain(|x| *x != para) } else { c.samples.push(para) }
    });
}

fn book<'a>(s: &'a Session, name: &str) -> Option<&'a CharacterProfile> {
    s.side().characters.iter().find(|c| eq_ignore_case(c.name.trim(), name))
}

impl Characters {
    fn people(&mut self, s: &Session) -> Rc<Vec<Person>> {
        let key = now(s);
        match &self.people {
            Some((k, list)) if *k == key => list.clone(),
            _ => {
                let list = Rc::new(people(s));
                self.people = Some((key, list.clone()));
                list
            }
        }
    }

    fn speeches(&mut self, s: &Session) -> Rc<Vec<Speech>> {
        let key = now(s);
        match &self.lines {
            Some((k, n, list)) if *k == key && *n == self.name => list.clone(),
            _ => {
                let list = Rc::new(speeches(s, &self.name));
                self.lines = Some((key, self.name.clone(), list.clone()));
                list
            }
        }
    }

    pub fn show(&mut self, ui: &mut Ui, s: &mut Session, ai: &mut Ai) -> Vec<Event> {
        let mut out = Vec::new();
        let p = pal(ui);
        let all = ui.available_rect_before_wrap();
        ui.allocate_rect(all, Sense::hover());
        if self.uid != s.project().uid {
            *self = Characters { uid: s.project().uid.clone(), ..Characters::default() };
        }
        ui.painter().rect_filled(all, 0.0, p.panel);
        let people = self.people(s);
        if !people.iter().any(|x| x.name == self.name) {
            self.name = people.first().map(|x| x.name.clone()).unwrap_or_default();
            self.line = None;
        }
        let top = Rect::from_min_size(all.min, vec2(all.width(), HEAD));
        let lines: u32 = people.iter().map(|x| x.lines).sum();
        let detail = match people.len() {
            0 => String::new(),
            n => {
                format!("{}, {}", many(n, "{} character", "{} characters"), many(lines as usize, "{} line", "{} lines"))
            }
        };
        parts::head(ui, top, tr("Characters"), &detail, |ui| {
            let b = Button::new(tr("New character")).icon(Icon::Plus).enabled(!s.is_read_only());
            let r = b.tip(tr("For someone who does not speak in the script yet"), "").show(ui);
            if r.clicked() {
                self.ask = Some((Ask::New(String::new()), r.rect.left_bottom() + vec2(-140.0, 6.0), true));
            }
        });
        ui.painter().hline(all.x_range(), top.bottom() - 0.5, Stroke::new(1.0, p.line));
        let body = all.with_min_y(top.bottom());
        let Some(me) = people.iter().find(|x| x.name == self.name).cloned() else {
            parts::empty(ui, body, tr("No characters yet. Everyone who speaks in the script is listed here."));
            self.asking(ui, s, &people);
            return out;
        };
        let left = body.with_max_x(body.left() + LEFT);
        let right = body.with_min_x(body.right() - RIGHT);
        let page = Rect::from_x_y_ranges(left.right()..=right.left(), body.y_range());

        inside(ui, "people", left.shrink2(vec2(12.0, 12.0)), Layout::top_down(Align::Min), |ui| {
            self.list(ui, s, &people);
        });
        ui.painter().rect_filled(page, 0.0, p.paper);
        ui.painter().vline(page.left() + 0.5, page.y_range(), Stroke::new(1.0, p.line));
        ui.painter().vline(page.right() - 0.5, page.y_range(), Stroke::new(1.0, p.line));
        inside(ui, "profile", page, Layout::top_down(Align::Min), |ui| {
            ui.shrink_clip_rect(page);
            self.profile(ui, s, &me, page, &mut out);
        });
        inside(ui, "where", right.shrink2(vec2(18.0, 16.0)), Layout::top_down(Align::Min), |ui| {
            self.appears(ui, s, &me, &mut out);
            self.voice(ui, s, ai, &me, &mut out);
        });
        self.asking(ui, s, &people);
        self.drafts.end_frame(s);
        show_said(ui, &mut self.said, page, s);
        out
    }

    /// Put what is being typed into the script now (before the app saves, closes or shows another screen).
    pub fn finish(&mut self, s: &mut Session) {
        self.drafts.finish(s);
    }

    // ---- left ----------------------------------------------------------------------------------------------------

    fn list(&mut self, ui: &mut Ui, s: &mut Session, people: &[Person]) {
        let p = pal(ui);
        ui.spacing_mut().item_spacing.y = 1.0;
        let area = ScrollArea::vertical().auto_shrink([false, false]);
        area.show_rows(ui, 46.0, people.len(), |ui, rows| {
            for x in &people[rows] {
                let on = x.name == self.name;
                let few = if x.lines == 0 {
                    tr("No lines yet").to_owned()
                } else {
                    let lines = many(x.lines as usize, "{} line", "{} lines");
                    format!("{lines}, {}", many(x.scenes.len(), "{} scene", "{} scenes"))
                };
                let r = painted_row(ui, ui.scope_id().with(("person", &x.name)), 46.0, on, |ui, room| {
                    let face = if on { Face::ScriptBold } else { Face::Script };
                    let g = line(ui, &x.name, font(face, 14.0), p.ink, room.width());
                    at(ui, room.left(), room.top() + 15.0, false, g);
                    let g = line(ui, &few, font(Face::Regular, 11.0), p.ink2, room.width());
                    at(ui, room.left(), room.top() + 33.0, false, g);
                });
                r.widget_info(|| WidgetInfo::selected(Role::Button, true, on, format!("{}, {few}", x.name)));
                if r.clicked() && !on {
                    self.drafts.finish(s);
                    self.name.clone_from(&x.name);
                    self.line = None;
                }
                right_menu(&r, 180.0, |ui| {
                    let ok = !s.is_read_only();
                    if menu_item(ui, tr("Rename…"), "", None, ok) {
                        self.name.clone_from(&x.name);
                        self.ask = Some((Ask::Rename(x.name.clone()), r.rect.right_top(), true));
                    }
                    if menu_item(ui, tr("Delete profile"), "", None, ok && book(s, &x.name).is_some()) {
                        s.edit_side("Delete profile", |side| {
                            side.characters.retain(|c| !eq_ignore_case(c.name.trim(), &x.name));
                        });
                        self.said = Some(Said::new(tr("Profile deleted. The script is the same.").into(), s));
                    }
                });
            }
        });
    }

    /// The small box for a name: a new character, or another name for this one.
    fn asking(&mut self, ui: &mut Ui, s: &mut Session, people: &[Person]) {
        let Some((ask, to, fresh)) = &mut self.ask else { return };
        let ctx = ui.ctx().clone();
        let slot = Slot::unique("plan-name");
        let old = self.name.clone();
        let new = matches!(ask, Ask::New(_));
        let (Ask::New(text) | Ask::Rename(text)) = ask;
        let (go, out) = popover(&ctx, Slot::unique("plan-name-box"), *to, 270.0, |ui| {
            ui.spacing_mut().item_spacing.y = 8.0;
            strong(ui, &if new { tr("New character").to_owned() } else { trf("Rename {}", &[&old]) });
            Field::new(text).id(slot).script().name(tr("Name")).show(ui);
            if *fresh && !ui.is_sizing_pass() {
                crate::parts::put_cursor(ui.ctx(), slot, text);
                *fresh = false;
            }
            let name = sa_ai::tidy(text);
            let taken = !eq_ignore_case(&name, &old) || new;
            let taken = taken && people.iter().any(|x| eq_ignore_case(&x.name, &name));
            let n = if new { 0 } else { s.count_name(&old) };
            let t = match (new, taken) {
                (true, true) => tr("This character is already here.").to_owned(),
                (true, false) => String::new(),
                (false, true) => trf("{} is already here. Their lines will become one character's.", &[&name]),
                (false, false) if n == 0 => tr("The name is not in the script yet.").to_owned(),
                _ => many(n, "Changes {} place in the script.", "Changes {} places in the script."),
            };
            if !t.is_empty() {
                sa_kit::paragraph(ui, &t, 12.0, pal(ui).ink2);
            }
            let ok = !name.is_empty() && !(new && taken) && (new || name != old);
            let b = Button::new(if new { tr("Add") } else { tr("Rename") }).kind(Kind::Primary).enabled(ok);
            let enter = ok && ui.input(|i| i.key_pressed(Key::Enter));
            (b.show(ui).clicked() || enter).then_some(name)
        });
        if let Some(name) = go {
            self.ask = None;
            self.drafts.finish(s);
            if new {
                let id = s.new_id();
                s.edit_side("New character", |x| {
                    x.characters.push(CharacterProfile { id, name: name.clone(), ..CharacterProfile::default() });
                });
            } else {
                let n = s.rename_in_book(&old, &name);
                let t = many(n, "Renamed in {} place.", "Renamed in {} places.");
                self.said = Some(Said::new(t, s));
            }
            self.name = sa_model::caps(&name).into_owned();
        } else if out || ctx.input(|i| i.key_pressed(Key::Escape)) {
            self.ask = None;
        }
    }

    // ---- the profile ---------------------------------------------------------------------------------------------

    fn profile(&mut self, ui: &mut Ui, s: &mut Session, me: &Person, page: Rect, out: &mut Vec<Event>) {
        let p = pal(ui);
        ScrollArea::vertical().id_salt(("profile", &me.name)).auto_shrink([false, false]).show(ui, |ui| {
            let side = 36.0;
            let width = (page.width() - 2.0 * side).min(660.0);
            let left = page.left() + side;
            ui.add_enabled_ui(!s.is_read_only(), |ui| {
                ui.spacing_mut().item_spacing.y = 0.0;
                ui.add_space(22.0);
                let (r, _) = ui.allocate_exact_size(vec2(page.width(), 32.0), Sense::hover());
                let g = line(ui, &me.name, font(Face::ScriptBold, 24.0), p.ink, width - 110.0);
                at(ui, left, r.center().y, false, g);
                say(ui, r.with_max_x(left + width - 110.0), ui.scope_id().with("name"), &me.name);
                let at_ = Rect::from_min_max(pos2(left + width - 100.0, r.top()), pos2(left + width, r.bottom()));
                inside(ui, "rename", at_, Layout::right_to_left(Align::Center), |ui| {
                    let b = Button::new(tr("Rename…")).kind(Kind::Quiet).show(ui);
                    if b.clicked() {
                        let to = b.rect.left_bottom() + vec2(-190.0, 6.0);
                        self.ask = Some((Ask::Rename(me.name.clone()), to, true));
                    }
                });
                ui.add_space(8.0);
                let who = [
                    (tr("Age"), ProfilePart::Age, tr("28")),
                    (tr("Role"), ProfilePart::Role, tr("What they do, and what they are to the story")),
                    (tr("Wants"), ProfilePart::Wants, tr("What they are after")),
                    (tr("Fears"), ProfilePart::Fears, tr("What they would rather not face")),
                    (tr("Relations"), ProfilePart::Relations, tr("Who they are to the others")),
                ];
                for (name, part, hint) in who {
                    self.field(ui, s, me, (left, width), name, part, hint);
                }
                heading(ui, left, width, tr("Way of speaking"), tr("The AI follows this in Character Voice."));
                let voice = [
                    (tr("Sounds"), ProfilePart::Sound, tr("Short sentences, direct")),
                    (tr("Dialect"), ProfilePart::Dialect, tr("Everyday spoken Malay")),
                    (tr("Calls others"), ProfilePart::Calls, tr("PAK MAN “Pak Man”, ZUL “dik”")),
                    (tr("Never says"), ProfilePart::Avoid, tr("Advice, flowery lines")),
                ];
                for (name, part, hint) in voice {
                    self.field(ui, s, me, (left, width), name, part, hint);
                }
                self.samples(ui, s, me, left, width, out);
                ui.add_space(60.0);
            });
        });
    }

    #[allow(clippy::too_many_arguments)]
    fn field(
        &mut self,
        ui: &mut Ui,
        s: &mut Session,
        me: &Person,
        (left, width): (f32, f32),
        name: &'static str,
        part: ProfilePart,
        hint: &str,
    ) {
        let p = pal(ui);
        let x = left + 104.0;
        let w = width - 104.0;
        let top = ui.cursor().top();
        let back = ui.painter().add(egui::Shape::Noop);
        let text = Rect::from_min_size(pos2(x + 2.0, top + 7.0), vec2(w - 10.0, 19.0));
        let place = Place::Profile(me.name.clone(), part);
        let r = self.drafts.field(ui, s, &place, |ui, t, slot| {
            inside(ui, name, text, Layout::top_down(Align::Min), |ui| {
                let font = font(Face::Regular, 13.0);
                Lined { id: slot, font, line_height: 19.0, name, hint, enter: false }.show(ui, t)
            })
        });
        let Some(r) = r else { return };
        let h = r.rect.height().max(19.0) + 14.0;
        let cell = Rect::from_min_size(pos2(x - 6.0, top + 1.0), vec2(w + 6.0, h - 2.0));
        at(ui, left, top + 16.5, false, line(ui, name, font(Face::Regular, 12.0), p.ink2, 96.0));
        let round = CornerRadius::same(5);
        if r.has_focus() {
            let edge = Stroke::new(1.5, p.app);
            ui.painter().set(back, egui::epaint::RectShape::new(cell, round, p.field, edge, StrokeKind::Inside));
        } else {
            if ui.is_enabled() && ui.rect_contains_pointer(cell) {
                ui.painter().set(back, egui::epaint::RectShape::filled(cell, round, p.hover));
            }
            ui.painter().hline(x..=x + w, top + h, Stroke::new(1.0, p.line));
        }
        let end = Rect::from_min_size(pos2(left, top), vec2(width, h + 1.0));
        ui.advance_cursor_after_rect(end);
    }

    fn samples(&mut self, ui: &mut Ui, s: &mut Session, me: &Person, left: f32, width: f32, out: &mut Vec<Event>) {
        let p = pal(ui);
        let lines = self.speeches(s);
        let ticked: Vec<Id> = book(s, &me.name).map_or(Vec::new(), |c| c.samples.clone());
        let n = lines.iter().filter(|x| ticked.contains(&x.para)).count();
        let detail = match n {
            0 => trf("Tick up to {} that sound the most like them.", &[&SAMPLES]),
            n => trf("{} of {} ticked. They show the AI how this character sounds.", &[&n, &SAMPLES]),
        };
        heading(ui, left, width, tr("Lines"), &detail);
        if lines.is_empty() {
            let (r, _) = ui.allocate_exact_size(vec2(width, 30.0), Sense::hover());
            let t = tr("Their dialogue is listed here once they speak in the script.");
            at(ui, left, r.center().y, false, line(ui, t, font(Face::Regular, 12.0), p.ink2, width));
            say(ui, r, ui.scope_id().with("no-lines"), t);
            return;
        }
        let from = ui.cursor().top();
        let (all, _) = ui.allocate_exact_size(
            vec2(left - ui.max_rect().left() + width, LINE_ROW * lines.len() as f32),
            Sense::hover(),
        );
        // a long script gives a character hundreds of lines: only the ones in view
        let clip = ui.clip_rect();
        let first = ((clip.top() - from) / LINE_ROW).floor().max(0.0) as usize;
        let last = (((clip.bottom() - from) / LINE_ROW).ceil().max(0.0) as usize).min(lines.len());
        let mut tick = None;
        for (i, x) in lines.iter().enumerate().take(last).skip(first) {
            let y = all.top() + LINE_ROW * i as f32;
            let rect = Rect::from_min_size(pos2(left - 8.0, y), vec2(width + 16.0, LINE_ROW));
            let r = ui.interact(rect, Slot::unique(("plan-line", x.para.0)), Sense::click());
            let chosen = self.line == Some(x.para);
            r.widget_info(|| WidgetInfo::selected(Role::Button, true, chosen, &x.text));
            let round = CornerRadius::same(5);
            if chosen || r.hovered() {
                ui.painter().rect_filled(rect, round, if chosen { p.chosen } else { p.hover });
            }
            if r.has_focus() {
                ui.painter().rect_stroke(rect, round, Stroke::new(2.0, p.app), StrokeKind::Inside);
            }
            if r.clicked() {
                self.line = (!chosen).then_some(x.para);
            }
            let on = ticked.contains(&x.para);
            let can = on || n < SAMPLES;
            let b = Rect::from_min_size(pos2(left - 8.0, y), vec2(30.0, LINE_ROW));
            let t = ui.interact(b, r.id.with("tick"), if can { Sense::click() } else { Sense::hover() });
            t.widget_info(|| {
                WidgetInfo::selected(Role::CheckBox, can, on, trf("Shows the AI how they sound: {}", &[&x.text]))
            });
            if t.clicked() {
                tick = Some(x.para);
            }
            let sq = Rect::from_center_size(pos2(left + 7.5, rect.center().y), vec2(15.0, 15.0));
            let (fill, edge) =
                if on { (p.ink, p.ink) } else { (p.field, if t.hovered() && can { p.ink3 } else { p.edge }) };
            ui.painter().rect(sq, CornerRadius::same(4), fill, Stroke::new(1.0, edge), StrokeKind::Inside);
            if on {
                paint_icon(ui, Icon::Check, sq, 9.0, p.panel);
            }
            if t.has_focus() {
                ui.painter().rect_stroke(
                    sq.expand(2.0),
                    CornerRadius::same(6),
                    Stroke::new(2.0, p.app),
                    StrokeKind::Outside,
                );
            }
            if !can {
                sa_kit::tip(t, &trf("{} lines are enough. Untick one first.", &[&SAMPLES]), "");
            }
            let name = if x.scene.is_empty() { tr("Start").to_owned() } else { trf("Scene {}", &[&x.scene]) };
            let g = line(ui, &name, font(Face::Regular, 12.0), p.ink2, 90.0);
            let hit = Rect::from_min_size(
                pos2(left + width - g.size().x - 8.0, y + 3.0),
                vec2(g.size().x + 12.0, LINE_ROW - 6.0),
            );
            let go = ui.interact(hit, r.id.with("go"), Sense::click()).on_hover_cursor(egui::CursorIcon::PointingHand);
            go.widget_info(|| WidgetInfo::labeled(Role::Link, true, &name));
            let c = if go.hovered() || go.has_focus() { p.app } else { p.ink2 };
            let g = line(ui, &name, font(Face::Regular, 12.0), c, 90.0);
            let gw = at(ui, left + width, rect.center().y, true, g);
            if go.clicked() && s.go_to(x.para) {
                out.push(Event::Reveal);
            }
            let g = line(ui, &x.text, script(13.0), p.type_ink, width - 28.0 - gw - 16.0);
            at(ui, left + 28.0, rect.center().y, false, g);
            ui.painter().hline(left..=left + width, rect.bottom() - 0.5, Stroke::new(1.0, p.line));
        }
        if let Some(id) = tick {
            tick_line(s, &me.name, id);
        }
    }

    // ---- right ---------------------------------------------------------------------------------------------------

    fn appears(&mut self, ui: &mut Ui, s: &mut Session, me: &Person, out: &mut Vec<Event>) {
        let p = pal(ui);
        ui.spacing_mut().item_spacing.y = 0.0;
        strong(ui, tr("Appearances"));
        ui.add_space(6.0);
        let (Some(first), Some(last)) = (me.first.and_then(|id| s.index_of(id)), me.scenes.last()) else {
            sa_kit::paragraph(ui, tr("Not in the script yet."), 12.0, p.ink2);
            return;
        };
        let page = |para: usize| s.layout().pages[s.layout().page_of(para)].label.clone();
        let lines = self.speeches(s);
        let end = lines.last().and_then(|x| s.index_of(x.para)).unwrap_or(first);
        let (a, b) = (page(first), page(end));
        let t = if a == b { trf("On page {}", &[&a]) } else { trf("First on page {}, last on page {}", &[&a, &b]) };
        note(ui, &t);
        ui.add_space(8.0);
        let most = me.scenes.iter().map(|x| x.1).max().unwrap_or(1).max(1);
        let _ = last;
        let mut go = None;
        let room = (ui.available_height() - 310.0).max(120.0);
        ScrollArea::vertical().id_salt(("appears", &me.name)).max_height(room).show_rows(
            ui,
            38.0,
            me.scenes.len(),
            |ui, rows| {
                for (id, n) in &me.scenes[rows] {
                    let (number, name) = match s.scenes().iter().find(|x| x.id == *id) {
                        Some(x) => (x.number.clone(), s.paras()[x.paras.start].shown().trim().to_owned()),
                        None => (String::new(), tr("Before the first scene").to_owned()),
                    };
                    let (rect, r) = ui.allocate_exact_size(vec2(ui.available_width(), 38.0), Sense::click());
                    let count = many(*n as usize, "{} line", "{} lines");
                    r.widget_info(|| WidgetInfo::labeled(Role::Button, true, format!("{number} {name}, {count}")));
                    if r.hovered() || r.has_focus() {
                        ui.painter().rect_filled(rect.expand2(vec2(6.0, 0.0)), CornerRadius::same(5), p.hover);
                    }
                    let y = rect.top() + 14.0;
                    let g = line(ui, &n.to_string(), font(Face::Regular, 12.0), p.ink2, 50.0);
                    let w = at(ui, rect.right(), y, true, g);
                    let g = line(ui, &number, font(Face::Medium, 12.0), p.ink2, 40.0);
                    let nw = if number.is_empty() { 0.0 } else { at(ui, rect.left(), y, false, g) + 8.0 };
                    let g = line(ui, &name, script(12.0), p.ink, rect.width() - w - nw - 10.0);
                    at(ui, rect.left() + nw, y, false, g);
                    let bar = Rect::from_min_size(pos2(rect.left(), rect.top() + 27.0), vec2(rect.width(), 3.0));
                    ui.painter().rect_filled(bar, CornerRadius::same(1), p.line);
                    let part = bar.with_max_x(bar.left() + bar.width() * *n as f32 / most as f32);
                    ui.painter().rect_filled(part, CornerRadius::same(1), p.ink2);
                    if r.clicked() {
                        go = Some(if id.is_none() { s.paras()[0].id } else { *id });
                    }
                }
            },
        );
        if let Some(id) = go
            && s.go_to(id)
        {
            out.push(Event::Reveal);
        }
    }

    fn voice(&mut self, ui: &mut Ui, s: &mut Session, ai: &mut Ai, me: &Person, out: &mut Vec<Event>) {
        let p = pal(ui);
        // the line may have been deleted or given to someone else
        let line_ = self.line.and_then(|id| s.index_of(id)).filter(|i| speaker(s, *i).as_deref() == Some(&me.name));
        if line_.is_none() {
            self.line = None;
        }
        let waits = line_.and_then(|i| {
            let id = s.paras()[i].id;
            s.suggestions().iter().rev().find(|x| x.feature == Feature::Voice && x.target() == id).cloned()
        });
        if me.lines == 0 || (waits.is_none() && !ai.offers(s)) {
            return;
        }
        ui.add_space(14.0);
        sa_kit::hairline(ui);
        ui.add_space(14.0);
        ui.spacing_mut().item_spacing.y = 6.0;
        strong(ui, tr("Character Voice"));
        let Some(i) = line_ else {
            sa_kit::paragraph(
                ui,
                &trf("Click one of the lines, and the AI rewrites it the way {} speaks.", &[&me.name]),
                12.0,
                p.ink2,
            );
            return;
        };
        let quote = |ui: &mut Ui, t: &str, c, rows| {
            let g = wrapped(ui, t, script(13.0), c, ui.available_width(), rows, 18.0);
            let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), g.size().y), Sense::hover());
            ui.painter().galley(r.min, g, c);
            say(ui, r, ui.scope_id().with(("quote", t)), t);
        };
        quote(ui, s.paras()[i].text.trim(), p.type_ink, 4);
        ui.add_space(4.0);
        if let Some(x) = waits {
            let Op::Rewrite { options, .. } = &x.op else { return };
            let from = ui.cursor().min;
            let w = ui.available_width();
            let inner = Rect::from_min_size(from + vec2(10.0, 10.0), vec2(w - 20.0, 200.0));
            let low = inside(ui, "wordings", inner, Layout::top_down(Align::Min), |ui| {
                ui.spacing_mut().item_spacing.y = 8.0;
                for o in options {
                    quote(ui, o, p.ai, 3);
                }
                ui.min_rect().bottom()
            });
            let edge = Rect::from_min_max(from, pos2(from.x + w, low + 10.0));
            dashed(ui, edge);
            ui.advance_cursor_after_rect(edge);
            ui.add_space(4.0);
            note(ui, tr("Waits on the page. The line is not changed."));
            ui.horizontal(|ui| {
                if Button::new(tr("Choose on the page")).show(ui).clicked() && s.go_to(x.target()) {
                    out.push(Event::Reveal);
                }
                if Button::new(tr("Discard")).kind(Kind::Quiet).show(ui).clicked() {
                    s.reject(x.id);
                }
            });
            return;
        }
        let job = Job::Voice(s.paras()[i].id);
        ai.ask(ui, s, &job);
    }
}

/// The name of a part of the page, with a few words beside it.
fn heading(ui: &mut Ui, left: f32, width: f32, name: &str, detail: &str) {
    let p = pal(ui);
    ui.add_space(26.0);
    let (r, _) = ui.allocate_exact_size(vec2(width, 22.0), Sense::hover());
    let w = at(ui, left, r.center().y, false, line(ui, name, font(Face::Semibold, 13.0), p.ink, width));
    let g = line(ui, detail, font(Face::Regular, 12.0), p.ink2, width - w - 12.0);
    at(ui, left + w + 10.0, r.center().y, false, g);
    say(
        ui,
        Rect::from_min_size(pos2(left, r.top()), vec2(width, 22.0)),
        ui.scope_id().with(name),
        &format!("{name}. {detail}"),
    );
    ui.add_space(2.0);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn everyone_is_listed_once() {
        let mut s = Session::sample();
        s.edit_side("x", |x| {
            for n in ["aina", "Captain", " "] {
                x.characters.push(CharacterProfile { name: n.into(), ..Default::default() });
            }
        });
        let got: Vec<_> = people(&s).into_iter().map(|p| (p.name, p.lines > 0)).collect();
        let names: Vec<_> = got.iter().map(|x| x.0.as_str()).collect();
        assert_eq!(names, ["AINA", "PAK MAN", "ZUL", "CAPTAIN"]);
        assert!(!got[3].1);
    }

    #[test]
    fn their_lines_and_scenes() {
        let s = Session::sample();
        let zul = speeches(&s, "ZUL");
        assert_eq!(zul.len(), 4);
        assert!(zul.iter().all(|x| x.scene == "2"));
        assert_eq!(zul[1].text, "From the office.");
        let n: usize = people(&s).iter().map(|p| speeches(&s, &p.name).len()).sum();
        assert_eq!(n, s.paras().iter().filter(|p| p.element == Element::Dialogue).count());
    }

    #[test]
    fn at_most_fifteen_samples() {
        let mut s = Session::sample();
        let ids: Vec<Id> = s.paras().iter().map(|p| p.id).collect();
        for id in &ids[..17] {
            tick_line(&mut s, "AINA", *id);
        }
        assert_eq!(book(&s, "aina").unwrap().samples.len(), SAMPLES);
        tick_line(&mut s, "AINA", ids[0]);
        assert_eq!(book(&s, "aina").unwrap().samples.len(), SAMPLES - 1);
        s.undo();
        assert_eq!(book(&s, "aina").unwrap().samples.len(), SAMPLES);
    }
}
