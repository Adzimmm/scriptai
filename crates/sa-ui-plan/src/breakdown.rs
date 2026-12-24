//! Breakdown: what a scene needs for the shoot, marked on the words of the script, and its Shot List.

use crate::Event;
use crate::ai::{Ai, Job, MaybeTag};
use crate::drafts::{Drafts, ItemPart, Place};
use crate::parts::{self, HEAD, Now, Said, at, inside, many, now, painted_row, popover, say, show_said};
use crate::shotlist::ShotList;
use egui::text::CCursor;
use egui::{Align, Color32, CornerRadius, Galley, Id as Slot, Key, Layout, Rect, Response, Role, ScrollArea, Sense};
use egui::{Stroke, Ui, WidgetInfo, pos2, vec2};
use sa_kit::{Button, Face, Field, Icon, Kind, Palette, font, line, link, menu, menu_item, note, pal, script};
use sa_kit::{strong, tr, trf};
use sa_model::{BreakdownItem, Element, Id, Pos, Selection, TagCategory};
use sa_page::{breaks, rule};
use sa_session::Session;
use std::ops::Range;
use std::sync::Arc;
use unicode_segmentation::UnicodeSegmentation;

const LEFT: f32 = 196.0;
const RIGHT: f32 = 276.0;
/// Script text: one letter is 0.6 of the size wide.
const SIZE: f32 = 14.0;
const LETTER: f32 = SIZE * 0.6;
const LINE: f32 = 20.0;
/// Under a line with tagged words, for the names of their categories.
const NAMES: f32 = 15.0;

#[derive(Clone, Copy, Debug, PartialEq)]
enum Chosen {
    Item(Id),
    Maybe(u64),
}

#[derive(Default)]
pub struct Breakdown {
    uid: String,
    filter: Option<TagCategory>,
    /// Words picked with the mouse, waiting for a category.
    picked: Option<(Id, Range<usize>)>,
    /// Where the mouse went down.
    press: Option<(Id, usize)>,
    chosen: Option<Chosen>,
    drafts: Drafts,
    shots: ShotList,
    said: Option<Said>,
    /// The scenes of each item, for one state of the script.
    places: Option<(Now, Vec<(Id, Vec<Id>)>)>,
}

/// A tag as it is drawn: confirmed, or waiting.
struct Drawn {
    para: usize,
    range: Range<usize>,
    category: TagCategory,
    what: Chosen,
}

/// One line of the scene.
struct Row {
    para: usize,
    range: Range<usize>,
    x: f32,
    y: f32,
    g: Arc<Galley>,
}

/// The whole words a piece of text touches. A place between two words touches none.
pub fn whole_words(text: &str, a: usize, b: usize) -> Option<Range<usize>> {
    let (a, b) = (a.min(b), a.max(b));
    let mut hit = text.unicode_word_indices().filter(|(i, w)| {
        let end = i + w.len();
        if a == b { *i <= a && a < end } else { *i < b && a < end }
    });
    let (from, first) = hit.next()?;
    let (last, w) = hit.last().unwrap_or((from, first));
    Some(from..last + w.len())
}

/// Every item with a tag, and the scenes it is needed in.
fn places(s: &Session) -> Vec<(Id, Vec<Id>)> {
    let mut out: Vec<(Id, Vec<Id>)> = Vec::new();
    for x in s.scenes() {
        for (_, _, item) in s.tags(x.paras.clone()) {
            match out.iter_mut().find(|o| o.0 == item) {
                Some((_, list)) if list.contains(&x.id) => {}
                Some((_, list)) => list.push(x.id),
                None => out.push((item, vec![x.id])),
            }
        }
    }
    out
}

impl Breakdown {
    pub fn show(&mut self, ui: &mut Ui, s: &mut Session, ai: &mut Ai) -> Vec<Event> {
        let mut out = Vec::new();
        let p = pal(ui);
        let all = ui.available_rect_before_wrap();
        ui.allocate_rect(all, Sense::hover());
        if self.uid != s.project().uid {
            *self = Breakdown { uid: s.project().uid.clone(), ..Breakdown::default() };
        }
        ui.painter().rect_filled(all, 0.0, p.panel);
        let top = Rect::from_min_size(all.min, vec2(all.width(), HEAD));
        ui.painter().hline(all.x_range(), top.bottom() - 0.5, Stroke::new(1.0, p.line));
        let body = all.with_min_y(top.bottom());
        if s.scenes().is_empty() {
            parts::head(ui, top, tr("Breakdown"), "", |_| {});
            parts::empty(ui, body, tr("No scenes yet. Each Scene Heading in the script makes one."));
            return out;
        }
        // the scene with the cursor, as in the other views
        let scene = s.scene_here().unwrap_or(0);
        self.top(ui, s, ai, top, scene, &mut out);
        // a click there may have changed the scene
        let scene = s.scene_here().unwrap_or(0);

        let low = (body.height() * 0.42).round().max(150.0);
        let table = body.with_min_y(body.bottom() - low);
        let upper = body.with_max_y(table.top());
        let left = upper.with_max_x(upper.left() + LEFT);
        let right = upper.with_min_x(upper.right() - RIGHT);
        let text = Rect::from_x_y_ranges(left.right()..=right.left(), upper.y_range());

        let paras = s.scenes()[scene].paras.clone();
        let side = s.project().side.clone();
        let tags = s.tags(paras.clone());
        let mut here: Vec<&BreakdownItem> = Vec::new();
        for (_, _, item) in &tags {
            if let Some(x) = side.items.iter().find(|x| x.id == *item)
                && !here.iter().any(|h| h.id == x.id)
            {
                here.push(x);
            }
        }
        here.sort_by_key(|x| x.category);
        let maybe = ai.tags_in(s, &paras);
        let mut drawn: Vec<Drawn> = tags
            .iter()
            .filter_map(|(para, m, item)| {
                let category = side.items.iter().find(|x| x.id == *item)?.category;
                Some(Drawn { para: s.index_of(*para)?, range: m.start..m.end, category, what: Chosen::Item(*item) })
            })
            .collect();
        drawn.extend(maybe.iter().map(|(t, para, range)| Drawn {
            para: *para,
            range: range.clone(),
            category: t.category,
            what: Chosen::Maybe(t.id),
        }));
        drawn.sort_by_key(|d| (d.para, d.range.start));
        // a chosen thing that is gone
        self.chosen = self.chosen.filter(|c| match c {
            Chosen::Item(id) => side.items.iter().any(|x| x.id == *id),
            Chosen::Maybe(id) => maybe.iter().any(|m| m.0.id == *id),
        });

        inside(ui, "categories", left.shrink2(vec2(12.0, 12.0)), Layout::top_down(Align::Min), |ui| {
            self.categories(ui, &here);
        });
        ui.painter().rect_filled(text, 0.0, p.paper);
        ui.painter().vline(text.left() + 0.5, text.y_range(), Stroke::new(1.0, p.line));
        ui.painter().vline(text.right() - 0.5, text.y_range(), Stroke::new(1.0, p.line));
        let page = text.with_max_y(text.bottom() - 42.0);
        inside(ui, "scene-text", page, Layout::top_down(Align::Min), |ui| {
            ui.shrink_clip_rect(page);
            self.text(ui, s, page, scene, &drawn);
        });
        self.foot(ui, s, ai, text.with_min_y(page.bottom()), &maybe);
        inside(ui, "details", right.shrink2(vec2(16.0, 14.0)), Layout::top_down(Align::Min), |ui| {
            ui.add_enabled_ui(!s.is_read_only(), |ui| match self.chosen {
                Some(Chosen::Item(id)) => self.details(ui, s, id, scene, &mut out),
                Some(Chosen::Maybe(id)) => {
                    if let Some(t) = maybe.iter().find(|t| t.0.id == id) {
                        self.maybe(ui, s, ai, &t.0);
                    }
                }
                None => self.items(ui, s, &here, scene),
            });
        });
        inside(ui, "shot-list", table, Layout::top_down(Align::Min), |ui| {
            self.shots.show(ui, s, ai, table, scene, &mut self.said);
        });
        self.drafts.end_frame(s);
        show_said(ui, &mut self.said, table, s);
        out
    }

    /// Put what is being typed into the script now (before the app saves, closes or shows another screen).
    pub fn finish(&mut self, s: &mut Session) {
        self.drafts.finish(s);
        self.shots.drafts.finish(s);
    }

    fn top(&mut self, ui: &mut Ui, s: &mut Session, ai: &mut Ai, rect: Rect, scene: usize, out: &mut Vec<Event>) {
        let id = s.scenes()[scene].id;
        let used = parts::head(ui, rect, tr("Breakdown"), "", |ui| {
            let tip = tr("The breakdown and Shot List of all scenes as .xlsx");
            if Button::new(tr("Send to GridAI")).icon(Icon::Export).tip(tip, "").show(ui).clicked() {
                self.finish(s);
                out.push(Event::SendToGridAi);
            }
            if ai.offers(s) {
                ai.button(ui, s, Job::Tags(id), tr("The AI finds what this scene needs"));
            }
            ui.min_rect().left()
        });
        // which scene, and the ones beside it
        let place = Rect::from_min_max(pos2(rect.left() + 132.0, rect.top()), pos2(used - 12.0, rect.bottom()));
        let mut go = None;
        inside(ui, "which-scene", place, Layout::left_to_right(Align::Center), |ui| {
            ui.spacing_mut().item_spacing.x = 2.0;
            let last = s.scenes().len() - 1;
            let b = Button::icon_only(Icon::Left, tr("Previous scene"));
            if b.enabled(scene > 0).show(ui).clicked() {
                go = Some(scene - 1);
            }
            let b = Button::icon_only(Icon::Right, tr("Next scene"));
            if b.enabled(scene < last).show(ui).clicked() {
                go = Some(scene + 1);
            }
            ui.add_space(4.0);
            let name = |i: usize| {
                let x = &s.scenes()[i];
                format!("{}  {}", x.number, s.paras()[x.paras.start].shown().trim())
            };
            let most = (ui.available_width() - 130.0).max(60.0);
            let t = short(ui, &name(scene), most);
            let b = Button::new(&t).kind(Kind::Quiet).menu().tip(tr("Go to another scene"), "").show(ui);
            menu(&b, 360.0, |ui| {
                let all = s.scenes().len();
                ScrollArea::vertical().max_height(360.0).show_rows(ui, 24.0, all, |ui, rows| {
                    for i in rows {
                        if menu_item(ui, &name(i), "", Some(i == scene), true) {
                            go = Some(i);
                        }
                    }
                });
            });
            let n = s.scenes().len();
            if n > 1 {
                note(ui, &trf("{} of {}", &[&(scene + 1), &n]));
            }
        });
        if let Some(i) = go {
            self.finish(s);
            let id = s.scenes()[i].id;
            s.go_to(id);
            (self.picked, self.press, self.chosen) = (None, None, None);
        }
    }

    // ---- left ----------------------------------------------------------------------------------------------------

    fn categories(&mut self, ui: &mut Ui, here: &[&BreakdownItem]) {
        let p = pal(ui);
        ui.spacing_mut().item_spacing.y = 1.0;
        let mut one = |ui: &mut Ui, key: &str, name: &str, n: usize, c: Option<TagCategory>| {
            let on = self.filter == c;
            let slot = ui.scope_id().with(("category", name));
            let r = painted_row(ui, slot, 28.0, on, |ui, room| {
                let (y, a) = (room.center().y, room.left());
                let ink = if n == 0 && c.is_some() { p.ink3 } else { p.ink };
                at(ui, a, y, false, line(ui, key, font(Face::Regular, 12.0), p.ink3, 16.0));
                let face = if on { Face::Medium } else { Face::Regular };
                at(ui, a + 18.0, y, false, line(ui, name, font(face, 13.0), ink, 110.0));
                at(ui, room.right(), y, true, line(ui, &n.to_string(), font(Face::Regular, 12.0), p.ink2, 40.0));
            });
            r.widget_info(|| WidgetInfo::selected(Role::RadioButton, true, on, format!("{name}, {n}")));
            if r.clicked() {
                self.filter = if on { None } else { c };
            }
        };
        one(ui, "", tr("All"), here.len(), None);
        for (i, c) in TagCategory::ALL.into_iter().enumerate() {
            let n = here.iter().filter(|x| x.category == c).count();
            one(ui, &(i + 1).to_string(), tr(c.name()), n, Some(c));
        }
    }

    // ---- the scene's text ----------------------------------------------------------------------------------------

    fn rows(&self, ui: &Ui, s: &Session, scene: usize, left: f32, drawn: &[Drawn]) -> (Vec<Row>, f32) {
        let p = pal(ui);
        let mut out = Vec::new();
        let mut y = 20.0;
        for para in s.scenes()[scene].paras.clone() {
            let q = &s.paras()[para];
            let r = rule(q.element);
            if para > s.scenes()[scene].paras.start {
                y += f32::from(r.before) * 12.0;
            }
            let shown = q.shown();
            let f = if q.element == Element::SceneHeading { font(Face::ScriptBold, SIZE) } else { script(SIZE) };
            for (a, b) in breaks(&shown, usize::from(r.width)) {
                let g = line(ui, shown[a..b].trim_end(), f.clone(), p.type_ink, f32::INFINITY);
                let col = f32::from(r.left) * LETTER;
                let x = if r.right { left + 60.0 * LETTER - g.size().x } else { left + col };
                out.push(Row { para, range: a..b, x, y, g });
                y += LINE;
                let named =
                    drawn.iter().any(|d| d.para == para && a <= d.range.start && d.range.start < b && self.is_shown(d));
                if named {
                    y += NAMES;
                }
            }
        }
        (out, y + 24.0)
    }

    fn is_shown(&self, d: &Drawn) -> bool {
        self.filter.is_none_or(|c| c == d.category)
    }

    fn text(&mut self, ui: &mut Ui, s: &mut Session, page: Rect, scene: usize, drawn: &[Drawn]) {
        let id = s.scenes()[scene].id;
        ScrollArea::vertical().id_salt(("scene-text", id.0)).auto_shrink([false, false]).show(ui, |ui| {
            let origin = ui.max_rect().min;
            // a page's column in the middle of the room, but never far from the left
            let left = origin.x + ((page.width() - 60.0 * LETTER) / 2.0).clamp(24.0, 72.0);
            let (rows, tall) = self.rows(ui, s, scene, left, drawn);
            let (rect, _) = ui.allocate_exact_size(vec2(page.width(), tall.max(page.height())), Sense::hover());
            let slot = Slot::unique("plan-scene-text");
            let r = ui.interact(rect, slot, Sense::click_and_drag());
            r.widget_info(|| {
                let t = tr("The scene's text. The arrow keys choose a word, 1 to 7 tag it.");
                WidgetInfo::labeled(Role::Document, true, t)
            });
            self.mouse(ui, s, &r, &rows, origin.y, drawn);
            for row in &rows {
                let y = origin.y + row.y;
                if y > page.bottom() || y + LINE + NAMES < page.top() {
                    continue;
                }
                self.line(ui, s, row, y, drawn);
            }
            self.pick(ui, s, &r, scene, &rows, origin.y);
        });
    }

    fn line(&self, ui: &Ui, s: &Session, row: &Row, y: f32, drawn: &[Drawn]) {
        let p = pal(ui);
        let id = s.paras()[row.para].id;
        // where bytes of the paragraph are in this line
        let span = |r: &Range<usize>| -> Option<(f32, f32)> {
            let (a, b) = (r.start.max(row.range.start), r.end.min(row.range.end));
            (a < b).then(|| (x_of(s, row, a), x_of(s, row, b)))
        };
        let round = CornerRadius::same(2);
        if let Some((para, r)) = &self.picked
            && *para == id
            && let Some((a, b)) = span(r)
        {
            ui.painter().rect_filled(Rect::from_x_y_ranges(a..=b, y..=y + LINE - 1.0), round, p.selection);
        }
        // names stand under their words, moved along when two would touch
        let mut free = f32::MIN;
        for d in drawn.iter().filter(|d| d.para == row.para) {
            let Some((a, b)) = span(&d.range) else { continue };
            let on = self.chosen == Some(d.what);
            let maybe = matches!(d.what, Chosen::Maybe(_));
            let shown = self.is_shown(d);
            let c = match (maybe, on, shown) {
                (_, _, false) => p.edge,
                (true, ..) => p.ai,
                (_, true, _) => p.ink,
                _ => p.ink2,
            };
            if on {
                let soft = if maybe { p.ai_soft } else { p.chosen };
                ui.painter().rect_filled(Rect::from_x_y_ranges(a..=b, y..=y + LINE - 1.0), round, soft);
            }
            let under = y + LINE - 1.5;
            if maybe {
                let path = [pos2(a, under), pos2(b, under)];
                ui.painter().extend(egui::Shape::dashed_line(&path, Stroke::new(1.5, c), 4.0, 3.0));
            } else {
                ui.painter().hline(a..=b, under, Stroke::new(if on { 2.0 } else { 1.0 }, c));
            }
            if shown && d.range.start >= row.range.start {
                let t = if maybe { format!("{}?", tr(d.category.name())) } else { tr(d.category.name()).to_owned() };
                let g = line(ui, &t, font(Face::Regular, 11.0), c, 90.0);
                let x = a.max(free);
                free = x + at(ui, x, under + 8.5, false, g) + 8.0;
            }
        }
        ui.painter().galley(pos2(row.x, y + (LINE - row.g.size().y) / 2.0 - 1.0), row.g.clone(), p.type_ink);
    }

    fn mouse(&mut self, ui: &Ui, s: &Session, r: &Response, rows: &[Row], top: f32, drawn: &[Drawn]) {
        if r.hovered() {
            ui.ctx().set_cursor_icon(egui::CursorIcon::Text);
        }
        let hit = |q: egui::Pos2| -> Option<(usize, usize)> {
            let row = rows.iter().rev().find(|x| top + x.y <= q.y).or(rows.first())?;
            let c = row.g.cursor_from_pos(vec2(q.x - row.x, 1.0));
            let text = &s.paras()[row.para].text[row.range.clone()];
            let byte = text.char_indices().nth(c.index.0).map_or(text.trim_end().len(), |x| x.0);
            Some((row.para, row.range.start + byte))
        };
        let on_words = |q: egui::Pos2| {
            rows.iter().any(|x| {
                let y = top + x.y;
                Rect::from_min_size(pos2(x.x, y), vec2(x.g.size().x, LINE + NAMES)).contains(q)
            })
        };
        let (pressed, q) = ui.input(|i| (i.pointer.primary_pressed(), i.pointer.interact_pos()));
        let Some(q) = q else { return };
        if pressed && r.contains_pointer() {
            self.press = hit(q).map(|(para, at)| (s.paras()[para].id, at));
            ui.memory_mut(|m| m.request_focus(r.id));
        }
        let Some((para, from)) = self.press else { return };
        let Some(i) = s.index_of(para) else { return };
        if r.dragged() {
            // the words stay inside the paragraph where they began
            let to = match hit(q) {
                Some((p, at)) if p == i => at,
                Some((p, _)) if p < i => 0,
                _ => s.paras()[i].text.len(),
            };
            if let Some(range) = whole_words(&s.paras()[i].text, from, to) {
                self.picked = Some((para, range));
                self.chosen = None;
            }
        }
        if r.clicked() {
            let on = on_words(q);
            let tag = drawn.iter().find(|d| on && d.para == i && d.range.start <= from && from < d.range.end);
            self.picked = None;
            self.chosen = tag.map(|d| d.what);
            if tag.is_none() && on {
                self.picked = whole_words(&s.paras()[i].text, from, from).map(|r| (para, r));
            }
        }
    }

    /// The category for the words that are picked: with 1 to 7, or from the list under them.
    fn pick(&mut self, ui: &mut Ui, s: &mut Session, r: &Response, scene: usize, rows: &[Row], top: f32) {
        if r.has_focus() {
            let filter = egui::EventFilter { horizontal_arrows: true, escape: true, ..Default::default() };
            ui.memory_mut(|m| m.set_focus_lock_filter(r.id, filter));
            let by = ui.input(|i| i.num_presses(Key::ArrowRight) as isize - i.num_presses(Key::ArrowLeft) as isize);
            if by != 0 {
                self.picked = next_word(s, scene, self.picked.as_ref(), by);
                self.chosen = None;
            }
            if ui.input(|i| i.key_pressed(Key::Escape)) {
                self.picked = None;
            }
        }
        let Some((para, range)) = self.picked.clone() else { return };
        let Some(i) = s.index_of(para).filter(|i| s.paras()[*i].text.get(range.clone()).is_some()) else {
            self.picked = None;
            return;
        };
        if s.is_read_only() {
            return;
        }
        let mut to = None;
        if r.has_focus() {
            let typed = ui.input(|i| {
                i.events.iter().find_map(|e| match e {
                    egui::Event::Text(t) => t.parse::<usize>().ok(),
                    _ => None,
                })
            });
            to = typed.and_then(|n| TagCategory::ALL.get(n.wrapping_sub(1))).copied();
        }
        // not while the words are still being selected
        let down = r.is_pointer_button_down_on();
        let last = rows.iter().rev().find(|x| x.para == i && x.range.start < range.end);
        if let Some(x) = last.filter(|_| to.is_none() && !down) {
            let from = range.start.max(x.range.start);
            let at_ = pos2(x_of(s, x, from) - 6.0, top + x.y + LINE + 4.0);
            let ctx = ui.ctx().clone();
            let hidden = !ui.clip_rect().expand(40.0).contains(at_);
            if !hidden {
                let (hit, out) = popover(&ctx, Slot::unique("plan-tag-as"), at_, 150.0, |ui| {
                    ui.spacing_mut().item_spacing.y = 0.0;
                    let mut hit = None;
                    for (n, c) in TagCategory::ALL.into_iter().enumerate() {
                        if menu_item(ui, tr(c.name()), &(n + 1).to_string(), None, true) {
                            hit = Some(c);
                        }
                    }
                    hit
                });
                to = hit;
                if out && hit.is_none() {
                    self.picked = None;
                }
            }
        }
        if let Some(c) = to {
            self.tag(s, para, range, c);
        }
    }

    fn tag(&mut self, s: &mut Session, para: Id, range: Range<usize>, c: TagCategory) {
        let made = s.add_tags(&[(para, range, c)]);
        self.picked = None;
        let all = s.index_of(para).map(|i| s.tags(i..i + 1)).unwrap_or_default();
        self.chosen = all.iter().find(|t| made.contains(&t.1.id)).map(|t| Chosen::Item(t.2));
        if self.filter.is_some_and(|f| f != c) {
            self.filter = None;
        }
    }

    fn foot(
        &mut self,
        ui: &mut Ui,
        s: &mut Session,
        ai: &mut Ai,
        rect: Rect,
        maybe: &[(MaybeTag, usize, Range<usize>)],
    ) {
        let p = pal(ui);
        ui.painter().hline(rect.x_range().shrink(24.0), rect.top() + 0.5, Stroke::new(1.0, p.line));
        let room = rect.shrink2(vec2(24.0, 0.0));
        let ids: Vec<u64> = maybe.iter().map(|m| m.0.id).collect();
        let mut end = room.right();
        if !ids.is_empty() {
            end = inside(ui, "maybe-tools", room, Layout::right_to_left(Align::Center), |ui| {
                ui.spacing_mut().item_spacing.x = 8.0;
                if Button::new(tr("Discard all")).kind(Kind::Quiet).show(ui).clicked() {
                    ai.discard_tags(&ids);
                }
                let b = Button::new(tr("Confirm all")).kind(Kind::Ai).enabled(!s.is_read_only());
                if b.tip(tr("They go on the list as one step"), "").show(ui).clicked() {
                    let n = ai.confirm_tags(s, &ids);
                    self.said = Some(Said::new(many(n, "{} item confirmed.", "{} items confirmed."), s));
                }
                ui.min_rect().left()
            });
        }
        let (t, c) = if ids.is_empty() {
            (tr("Click a word or select several, then press 1 to 7.").to_owned(), p.ink2)
        } else {
            (many(ids.len(), "{} suggestion waits", "{} suggestions wait"), p.ai)
        };
        let g = line(ui, &t, font(Face::Regular, 12.0), c, end - room.left() - 12.0);
        at(ui, room.left(), room.center().y, false, g);
        say(ui, room.with_max_x(end - 8.0), ui.scope_id().with("foot"), &t);
    }

    // ---- right ---------------------------------------------------------------------------------------------------

    fn items(&mut self, ui: &mut Ui, s: &Session, here: &[&BreakdownItem], scene: usize) {
        let p = pal(ui);
        ui.spacing_mut().item_spacing.y = 1.0;
        strong(ui, &trf("Needed in Scene {}", &[&s.scenes()[scene].number]));
        ui.add_space(6.0);
        let list: Vec<_> = here.iter().filter(|x| self.filter.is_none_or(|c| c == x.category)).collect();
        if list.is_empty() {
            sa_kit::paragraph(ui, tr("Nothing yet. Tagged words are listed here."), 12.0, p.ink2);
        }
        ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
            ui.set_width(ui.available_width());
            for x in list {
                let r = painted_row(ui, ui.scope_id().with(("item", x.id.0)), 28.0, false, |ui, room| {
                    let few = if x.quantity.trim().is_empty() { tr(x.category.name()) } else { x.quantity.trim() };
                    let g = line(ui, few, font(Face::Regular, 12.0), p.ink2, room.width() * 0.45);
                    let w = at(ui, room.right(), room.center().y, true, g);
                    let g = line(ui, &x.name, font(Face::Regular, 13.0), p.ink, room.width() - w - 10.0);
                    at(ui, room.left(), room.center().y, false, g);
                });
                r.widget_info(|| WidgetInfo::labeled(Role::Button, true, &x.name));
                if r.clicked() {
                    self.chosen = Some(Chosen::Item(x.id));
                }
            }
        });
    }

    fn details(&mut self, ui: &mut Ui, s: &mut Session, id: Id, scene: usize, out: &mut Vec<Event>) {
        let Some(item) = s.side().items.iter().find(|x| x.id == id).cloned() else { return };
        ui.spacing_mut().item_spacing.y = 8.0;
        ui.horizontal(|ui| {
            if link(ui, tr("All items")).clicked() {
                self.chosen = None;
            }
        });
        ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
            let mut field = |ui: &mut Ui, s: &mut Session, name: &'static str, part, hint: &'static str| {
                labelled(ui, name, |ui| {
                    self.drafts.field(ui, s, &Place::Item(id, part), |ui, t, slot| {
                        let rows = if part == ItemPart::Notes { 3 } else { 1 };
                        Field::new(t).id(slot).name(name).hint(hint).rows(rows).show(ui)
                    });
                });
            };
            field(ui, s, tr("Item"), ItemPart::Name, "");
            let mut to = None;
            labelled(ui, tr("Category"), |ui| to = category(ui, item.category));
            field(ui, s, tr("Quantity"), ItemPart::Quantity, tr("2, one spare"));
            field(ui, s, tr("Status"), ItemPart::Status, tr("Borrow, buy, found…"));
            field(ui, s, tr("Notes"), ItemPart::Notes, "");
            if let Some(c) = to {
                self.chosen = Some(Chosen::Item(s.set_item_category(id, c)));
                return;
            }
            self.appears(ui, s, id, scene, out);
        });
    }

    fn appears(&mut self, ui: &mut Ui, s: &mut Session, id: Id, scene: usize, out: &mut Vec<Event>) {
        let key = now(s);
        if self.places.as_ref().is_none_or(|x| x.0 != key) {
            self.places = Some((key, places(s)));
        }
        let list = self.places.iter().flat_map(|x| &x.1).find(|x| x.0 == id).map(|x| x.1.clone()).unwrap_or_default();
        let mut go = None;
        if list.len() > 1 {
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing.x = 6.0;
                note(ui, tr("Also in"));
                for x in s.scenes().iter().filter(|x| list.contains(&x.id) && x.id != s.scenes()[scene].id) {
                    if link(ui, &trf("Scene {}", &[&x.number])).clicked() {
                        go = Some(x.id);
                    }
                }
            });
            note(ui, tr("These details are the same in every scene."));
        }
        if let Some(x) = go {
            self.finish(s);
            s.go_to(x);
            return;
        }
        let paras = s.scenes()[scene].paras.clone();
        let tags: Vec<_> = s.tags(paras).into_iter().filter(|t| t.2 == id).collect();
        let Some((para, mark, _)) = tags.first().cloned() else { return };
        ui.add_space(4.0);
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 14.0;
            if link(ui, tr("Show in the script")).clicked()
                && let Some(i) = s.index_of(para)
            {
                s.select(Selection { anchor: Pos::new(i, mark.start), head: Pos::new(i, mark.end) });
                out.push(Event::Reveal);
            }
            if link(ui, tr("Remove tag")).on_hover_text(tr("The words stay in the script")).clicked() {
                let ids: Vec<Id> = tags.iter().map(|t| t.1.id).collect();
                self.drafts.finish(s);
                s.remove_tags(&ids);
                self.chosen = None;
                self.said = Some(Said::new(tr("Tag removed.").into(), s));
            }
        });
    }

    fn maybe(&mut self, ui: &mut Ui, s: &mut Session, ai: &mut Ai, t: &MaybeTag) {
        let p = pal(ui);
        ui.spacing_mut().item_spacing.y = 8.0;
        let g = line(ui, tr("Suggested by the AI"), font(Face::Medium, 12.0), p.ai, 220.0);
        let (r, _) = ui.allocate_exact_size(g.size(), Sense::hover());
        ui.painter().galley(r.min, g, p.ai);
        sa_kit::title(ui, &t.words);
        labelled(ui, tr("Category"), |ui| {
            if let Some(c) = category(ui, t.category) {
                ai.tags.iter_mut().filter(|x| x.id == t.id).for_each(|x| x.category = c);
            }
        });
        ui.add_space(4.0);
        ui.horizontal(|ui| {
            if Button::new(tr("Confirm")).kind(Kind::Ai).show(ui).clicked() {
                if let Some((_, range)) = t.find(s) {
                    ai.discard_tags(&[t.id]);
                    self.tag(s, t.para, range, t.category);
                }
            }
            if Button::new(tr("Discard")).kind(Kind::Quiet).show(ui).clicked() {
                ai.discard_tags(&[t.id]);
                self.chosen = None;
            }
        });
        sa_kit::paragraph(ui, tr("It is on no list or report until you confirm it."), 12.0, p.ink2);
    }
}

/// The word after (or before) the picked one, in the whole scene.
fn next_word(s: &Session, scene: usize, now: Option<&(Id, Range<usize>)>, by: isize) -> Option<(Id, Range<usize>)> {
    let mut all: Vec<(Id, Range<usize>)> = Vec::new();
    for p in &s.paras()[s.scenes()[scene].paras.clone()] {
        all.extend(p.text.unicode_word_indices().map(|(i, w)| (p.id, i..i + w.len())));
    }
    let last = all.len().checked_sub(1)?;
    let i = match now.and_then(|n| all.iter().position(|w| w.0 == n.0 && w.1.end > n.1.start)) {
        Some(i) => i.saturating_add_signed(by).min(last),
        None => 0,
    };
    all.get(i).cloned()
}

fn x_of(s: &Session, row: &Row, byte: usize) -> f32 {
    let text = &s.paras()[row.para].text;
    let n = text.get(row.range.start..byte).map_or(0, |t| t.chars().count());
    row.x + row.g.pos_from_cursor(CCursor::new(n)).left()
}

/// A name with its field beside it; all the fields share one left edge.
fn labelled(ui: &mut Ui, name: &str, add: impl FnOnce(&mut Ui)) {
    ui.horizontal_top(|ui| {
        let (r, _) = ui.allocate_exact_size(vec2(62.0, 26.0), Sense::hover());
        let c: Color32 = pal(ui).ink2;
        at(ui, r.left(), r.center().y, false, line(ui, name, font(Face::Regular, 12.0), c, 62.0));
        ui.vertical(add);
    });
}

fn category(ui: &mut Ui, now: TagCategory) -> Option<TagCategory> {
    let b = Button::new(tr(now.name())).menu().tip(tr("Change the category"), "").show(ui);
    let mut hit = None;
    menu(&b, 150.0, |ui| {
        for c in TagCategory::ALL {
            if menu_item(ui, tr(c.name()), "", Some(c == now), true) && c != now {
                hit = Some(c);
            }
        }
    });
    hit
}

/// A name cut with "…" by the font it is drawn in.
fn short(ui: &Ui, t: &str, width: f32) -> String {
    let p: Palette = pal(ui);
    let fits = |t: &str| line(ui, t, font(Face::Regular, 13.0), p.ink, f32::INFINITY).size().x <= width;
    if fits(t) {
        return t.to_owned();
    }
    let letters: Vec<char> = t.chars().collect();
    let cut = |n: usize| format!("{}…", letters[..n].iter().collect::<String>().trim_end());
    let (mut a, mut b) = (0, letters.len());
    while b - a > 1 {
        let m = (a + b) / 2;
        if fits(&cut(m)) { a = m } else { b = m }
    }
    cut(a)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn picks_whole_words() {
        let t = "Lampu é tua’s 🌧 padam.";
        let word = |a: usize, b: usize| whole_words(t, a, b).map(|r| &t[r]);
        assert_eq!(word(2, 2), Some("Lampu"));
        assert_eq!(word(5, 5), None);
        assert_eq!(word(7, 3), Some("Lampu é"));
        let s = t.find('’').unwrap();
        assert_eq!(word(s, s), Some("tua’s"));
        assert_eq!(word(0, t.len()), Some(&t[..t.len() - 1]));
        assert_eq!((whole_words("", 0, 0), whole_words("…", 0, 3)), (None, None));
    }

    #[test]
    fn arrows_go_from_word_to_word() {
        let s = Session::sample();
        let a = next_word(&s, 0, None, 1).unwrap();
        assert_eq!((a.0, a.1.clone()), (s.paras()[0].id, 0..3));
        let b = next_word(&s, 0, Some(&a), 1).unwrap();
        assert_eq!(&s.paras()[0].text[b.1.clone()], "lighthouse");
        assert_eq!(next_word(&s, 0, Some(&a), -1), Some(a));
        // past the end of a paragraph, to the next one
        let c = next_word(&s, 0, Some(&b), 2).unwrap();
        assert_eq!((c.0, &s.paras()[1].text[c.1]), (s.paras()[1].id, "Rain"));
    }
}
