//! The first screen: recover, start new, import, open.

mod own;
mod pages;
mod recent;
mod welcome;

use egui::{
    Align, Event as Input, Frame, Id, Key, Layout, Margin, Modifiers, Rect, Sense, Stroke, Ui, UiBuilder,
    ViewportCommand, pos2, vec2,
};
pub use own::Peeks;
pub use pages::Peek;
use pages::Preview;
use sa_file::{Own, Recent, Unsaved};
use sa_kit::{Button, Face, Icon, Kind, Language, Who, font, language, line, pal, tr, trf};
use sa_model::Template;
use std::path::{Path, PathBuf};
pub use welcome::Welcome;

pub enum Event {
    New(Template),
    /// One of the writer's own templates.
    NewFrom(Own),
    /// The dialog that picks templates to add.
    AddTemplates,
    RemoveTemplate(PathBuf),
    /// The Open dialog; also what "Choose file…" does (the app sorts out import or open by the file's type).
    Choose,
    Open(PathBuf),
    /// Text the writer pasted, to become a new script.
    PasteText(String),
    Recover(usize),
    Ignore(usize),
    /// The BM / English switch.
    Language(sa_kit::Language),
    ShowFolder,
}

/// Kept free at the top: the Mac's window buttons, and where the window is dragged.
const TOP: f32 = 52.0;
const FOOT: f32 = 44.0;
/// Over the pages.
const HEAD: f32 = 38.0;
/// The super's place over the templates, in a window high enough for it.
const SUPER: f32 = 58.0;
const SUPER_FROM: f32 = 640.0;
/// What is seen of the row under the four pages.
const PEEP: f32 = 56.0;
/// The least there is under the strips: small pages with their names, and two old scripts.
const LEAST: f32 = PEEP + HEAD + pages::LEAST * pages::A4 + pages::CAPTION + 112.0 + FOOT;
/// Unsaved scripts shown before the list scrolls.
const STRIPS: usize = 3;

#[derive(Default)]
pub struct Start {
    paste: Option<String>,
    /// The writer's own templates; the app keeps this right.
    pub templates: Vec<Own>,
    /// What each of them begins with, as far as it is read.
    pub peeks: Peeks,
    /// What is typed in the search box over the pages.
    find: String,
    /// What came of adding templates.
    said: Option<String>,
    /// Put the keyboard in the box when it is next drawn.
    to_box: bool,
    /// The problem the writer has closed.
    seen: Option<String>,
    /// Height of what is above the pages, as it was drawn last.
    top: f32,
    /// The super has come to rest: it is part of the page.
    pub arrived: bool,
    /// The middle of its place, as it was drawn last.
    pub rest: Option<egui::Pos2>,
}

impl Start {
    pub fn with(templates: Vec<Own>) -> Start {
        Start { templates, ..Default::default() }
    }

    /// The writer's own templates that are not read yet.
    pub fn unread(&self) -> Vec<PathBuf> {
        let new = self.templates.iter().map(|t| &t.path).filter(|p| !self.peeks.contains_key(*p));
        new.cloned().collect()
    }

    /// Say what came of adding templates.
    pub fn say(&mut self, said: String) {
        self.find.clear();
        self.said = Some(said);
    }

    /// `problem`: why the last file could not be opened, in plain words.
    pub fn show(&mut self, ui: &mut Ui, unsaved: &[Unsaved], recent: &[Recent], problem: Option<&str>) -> Vec<Event> {
        let mut out = Vec::new();
        let all = ui.max_rect();
        sa_kit::area(ui, all, sa_kit::Area::Panel);
        // a low window with many strips scrolls
        let need = self.top.max(TOP) + LEAST;
        if need > all.height() {
            egui::ScrollArea::vertical().id_salt("start").auto_shrink(false).show(ui, |ui| {
                let (rect, _) = ui.allocate_exact_size(vec2(all.width(), need), Sense::hover());
                self.page(ui, rect, unsaved, recent, problem, &mut out);
            });
        } else {
            self.page(ui, all, unsaved, recent, problem, &mut out);
        }
        title_bar(ui, Rect::from_min_size(all.min, vec2(all.width(), TOP)));
        self.paste_keys(ui);
        self.paste_sheet(ui, &mut out);
        drop_hint(ui, all);
        out
    }

    fn page(
        &mut self,
        ui: &mut Ui,
        all: Rect,
        unsaved: &[Unsaved],
        recent: &[Recent],
        problem: Option<&str>,
        out: &mut Vec<Event>,
    ) {
        let p = pal(ui);
        let desk = ui.painter().add(egui::Shape::Noop);
        let width = (all.width() - 96.0).clamp(300.0, 980.0);
        let left = (all.center().x - width / 2.0).round();
        let column = |top: f32, bottom: f32| Rect::from_min_max(pos2(left, top), pos2(left + width, bottom.max(top)));

        // what went wrong last time
        let mut y = all.top() + TOP;
        let area = column(y, all.bottom());
        let r = ui.scope_builder(UiBuilder::new().max_rect(area).layout(Layout::top_down(Align::Min)), |ui| {
            ui.spacing_mut().item_spacing.y = 8.0;
            self.problem(ui, problem);
            recover(ui, unsaved, out);
        });
        if r.response.rect.height() > 1.0 {
            y = r.response.rect.bottom() + 20.0;
        }
        let top = y - all.top();
        if (top - self.top).abs() > 0.5 {
            self.top = top;
            ui.ctx().request_repaint();
        }

        // four pages on the desk, and under them the writer's own
        let more = !self.templates.is_empty();
        let first = recent.is_empty();
        let gap = if width < 860.0 { 32.0 } else { 44.0 };
        let cell = (width - 3.0 * gap) / 4.0;
        let floor = all.bottom() - FOOT - if first { 118.0 } else { 210.0 };
        let over = if all.height() >= SUPER_FROM { SUPER } else { 0.0 };
        // the next row looks out from below, so that one sees there is more
        let room = floor - (y + over + HEAD + pages::CAPTION) - if more { PEEP } else { 0.0 };
        let least = vec2(pages::LEAST, pages::LEAST * pages::A4);
        let page = vec2(cell, cell * pages::A4).min(vec2(room / pages::A4, room)).max(least);
        // narrow: only the names, the rest is in the tip
        let detail = cell > 160.0;
        let end = y + over + HEAD + page.y + pages::CAPTION - if detail { 0.0 } else { 16.0 };
        // with no old scripts the desk takes the room of their list
        let band = match (more, first) {
            (true, _) => floor.max(end + PEEP),
            (_, true) => floor.max(end),
            _ => end,
        };
        if !more {
            y += ((band - end) * 0.42).round();
        }
        self.rest = (over > 0.0).then(|| pos2(all.center().x, y + SUPER / 2.0 - 8.0));
        if let Some(at) = self.rest.filter(|_| self.arrived) {
            welcome::words(ui, at);
        }
        y += over;
        self.head(ui, column(y, y + HEAD), more, out);
        y += HEAD;
        let want = self.find.trim().to_lowercase();
        let own: Vec<&Own> = self.templates.iter().filter(|t| own::fits(t, &want)).collect();
        let four = |ui: &mut Ui, y: f32, out: &mut Vec<Event>| {
            let all = [Template::Film, Template::Episode, Template::Social, Template::Blank];
            let fits = |t: &Template| want.is_empty() || pages::words(*t).0.to_lowercase().contains(&want);
            let mut n = 0;
            for t in all.into_iter().filter(fits) {
                let at = pos2(left + n as f32 * (cell + gap), y);
                let words = if n < 3 { cell + gap - 12.0 } else { cell };
                if pages::show(ui, Preview { template: t, at, page, cell: words, detail }) {
                    out.push(Event::New(t));
                }
                n += 1;
            }
            n
        };
        if more {
            // beside the pages there is room for their shadows and the scroll bar
            let view = Rect::from_min_max(pos2(left - 20.0, y - 8.0), pos2(left + width + 20.0, band));
            if sa_kit::glass().is_some() {
                // on glass there is no other edge that the pages go under
                ui.painter().hline(all.x_range(), band, Stroke::new(1.0, p.line));
            }
            ui.scope_builder(UiBuilder::new().max_rect(view), |ui| {
                // the fade has the panel's colour, not the desk's
                ui.spacing_mut().scroll.fade.strength = 0.0;
                egui::ScrollArea::vertical().id_salt(("pages", &want)).auto_shrink(false).show(ui, |ui| {
                    ui.spacing_mut().item_spacing.y = 0.0;
                    let origin = ui.max_rect().min + vec2(20.0, 8.0);
                    let area = Rect::from_min_size(origin, vec2(width, f32::INFINITY));
                    ui.scope_builder(UiBuilder::new().max_rect(area), |ui| {
                        let n = four(ui, origin.y, out);
                        if n > 0 {
                            ui.allocate_exact_size(vec2(width, page.y + pages::CAPTION), Sense::hover());
                        } else if own.is_empty() {
                            sa_kit::note(ui, tr("Nothing has that name."));
                        }
                        own::rows(ui, &own, &self.peeks, page, cell + gap, detail, out);
                    });
                });
            });
        } else {
            four(ui, y, out);
        }
        let ground = Rect::from_min_max(all.min, pos2(all.right(), band));
        ui.painter().set(
            desk,
            egui::epaint::RectShape::filled(
                ground,
                0.0,
                if sa_kit::glass().is_some() { egui::Color32::TRANSPARENT } else { p.desk },
            ),
        );

        // old scripts, and bringing one in
        let low = column(band + 22.0, all.bottom() - FOOT);
        if first {
            let two = (width - gap) / 2.0;
            for (i, side) in [low.left(), low.left() + two + gap].into_iter().enumerate() {
                let r = Rect::from_min_size(pos2(side, low.top()), vec2(two, low.height()));
                ui.scope_builder(UiBuilder::new().max_rect(r), |ui| {
                    if i == 0 { self.import(ui, false, out) } else { self.pasting(ui, false) }
                });
            }
        } else {
            let wide = 3.0 * cell + 2.0 * gap;
            let r = Rect::from_min_size(low.min, vec2(wide, low.height()));
            ui.scope_builder(UiBuilder::new().max_rect(r), |ui| recent::show(ui, recent, out));
            let r = Rect::from_min_max(pos2(low.left() + wide + gap, low.top()), low.max);
            let tight = r.height() < 186.0 || r.width() < 180.0;
            ui.scope_builder(UiBuilder::new().max_rect(r), |ui| {
                self.import(ui, tight, out);
                ui.add_space(if tight { 4.0 } else { 18.0 });
                self.pasting(ui, tight);
            });
        }

        let foot = Rect::from_min_max(pos2(left, all.bottom() - FOOT), pos2(left + width, all.bottom() - 12.0));
        ui.scope_builder(UiBuilder::new().max_rect(foot).layout(Layout::left_to_right(Align::Center)), |ui| {
            footer(ui, out);
        });
    }

    /// Over the pages: what they are, what came of adding some, the search box, and adding.
    fn head(&mut self, ui: &mut Ui, area: Rect, more: bool, out: &mut Vec<Event>) {
        ui.scope_builder(UiBuilder::new().max_rect(area), |ui| sa_kit::title(ui, tr("New script")));
        let right =
            Rect::from_min_max(pos2(area.left() + 130.0, area.top() - 2.0), pos2(area.right(), area.top() + 26.0));
        ui.scope_builder(UiBuilder::new().max_rect(right).layout(Layout::right_to_left(Align::Center)), |ui| {
            let tell = tr("Final Draft templates (.fdxt), one by one or many in a zip. They stay on this computer.");
            if sa_kit::tip(sa_kit::link(ui, tr("Add templates…")), tell, "").clicked() {
                out.push(Event::AddTemplates);
            }
            if more {
                ui.add_space(10.0);
                let (r, _) = ui.allocate_exact_size(vec2(200.0, 28.0), Sense::hover());
                ui.scope_builder(UiBuilder::new().max_rect(r), |ui| {
                    let field = sa_kit::Field::new(&mut self.find).id(Id::unique("start-find")).icon(Icon::Search);
                    field.hint(tr("Find a template")).show(ui);
                });
            }
            if let Some(t) = &self.said {
                ui.add_space(10.0);
                sa_kit::note(ui, t);
            }
        });
    }

    fn problem(&mut self, ui: &mut Ui, problem: Option<&str>) {
        let Some(why) = problem else {
            self.seen = None;
            return;
        };
        if self.seen.as_deref() == Some(why) {
            return;
        }
        let p = pal(ui);
        let f = Frame::new().fill(p.problem_soft).corner_radius(8.0).inner_margin(Margin::symmetric(12, 6));
        f.show(ui, |ui| {
            let a = ui.available_rect_before_wrap();
            let w = a.width() - 27.0 - 40.0;
            // one line stands in the middle of the button's height, more start at the top
            let one = line(ui, why, font(Face::Regular, 13.0), p.ink, f32::INFINITY).size().x < w;
            let top = a.top() + if one { 3.5 } else { 2.0 };
            let words = Rect::from_min_size(pos2(a.left() + 27.0, top), vec2(w, 19.0));
            let words = ui.scope_builder(UiBuilder::new().max_rect(words), |ui| {
                sa_kit::paragraph(ui, why, 13.0, p.ink);
            });
            let mark = Rect::from_min_size(pos2(a.left(), top), vec2(19.0, 19.0));
            sa_kit::paint_icon(ui, Icon::Warning, mark, 14.0, p.problem);
            let y = words.response.rect.center().y;
            let close = Rect::from_min_size(pos2(a.right() - 28.0, y - 13.0), vec2(28.0, 26.0));
            ui.scope_builder(UiBuilder::new().max_rect(close), |ui| {
                if Button::icon_only(Icon::Close, tr("Close")).show(ui).clicked() {
                    self.seen = Some(why.to_owned());
                }
            });
        });
    }

    fn import(&self, ui: &mut Ui, tight: bool, out: &mut Vec<Event>) {
        let detail = tr("Drop it here or choose it: Final Draft, Fountain, PDF with text, Word, plain text.");
        let hit = if tight {
            sa_kit::tip(sa_kit::link(ui, tr("Import an old script…")), detail, "⌘O").clicked()
        } else {
            group(ui, tr("Import an old script"), detail, tr("Choose file…"), "⌘O")
        };
        if hit {
            out.push(Event::Choose);
        }
    }

    fn pasting(&mut self, ui: &mut Ui, tight: bool) {
        let detail = tr("From WhatsApp or Notes. It becomes a new script.");
        let hit = if tight {
            sa_kit::tip(sa_kit::link(ui, tr("Paste text…")), detail, "⌘V").clicked()
        } else {
            group(ui, tr("Paste text"), detail, tr("Paste…"), "⌘V")
        };
        if hit {
            self.paste = Some(String::new());
            self.to_box = true;
            // the box has the keyboard when the clipboard's text arrives, and takes it like any paste
            ui.ctx().send_viewport_cmd(ViewportCommand::RequestPaste);
        }
    }

    /// ⌘V anywhere on this screen.
    fn paste_keys(&mut self, ui: &Ui) {
        if self.paste.is_some() || ui.ctx().egui_wants_keyboard_input() {
            return;
        }
        // taken out of the input: the box, which opens in this same frame, would put it in a second time
        let text = ui.input_mut(|i| {
            let at = i.events.iter().position(|e| matches!(e, Input::Paste(t) if !t.trim().is_empty()))?;
            if let Input::Paste(t) = i.events.remove(at) { Some(t) } else { None }
        });
        if let Some(t) = text {
            self.paste = Some(t);
            self.to_box = true;
        }
    }

    fn paste_sheet(&mut self, ui: &Ui, out: &mut Vec<Event>) {
        let Some(mut text) = self.paste.take() else { return };
        let (mut open, mut done, mut cancel) = (true, false, false);
        sa_kit::sheet(ui.ctx(), "paste", vec2(640.0, 460.0), &mut open, |ui| {
            Frame::new().inner_margin(20.0).show(ui, |ui| {
                sa_kit::title(ui, tr("Paste text"));
                sa_kit::note(ui, tr("The app guesses each line's Element. You check it before it becomes a script."));
                ui.add_space(8.0);
                let h = ui.available_height() - 42.0;
                let p = pal(ui);
                let here = ui.memory(|m| m.has_focus(paste_id()));
                let edge = if here { Stroke::new(2.0, p.app) } else { Stroke::new(1.0, p.edge) };
                let field = ui.available_rect_before_wrap();
                let field = Rect::from_min_size(field.min, vec2(field.width(), h));
                ui.painter().rect(field, 6.0, p.field, edge, egui::StrokeKind::Inside);
                Frame::new().inner_margin(Margin::symmetric(10, 7)).show(ui, |ui| {
                    let scroll = egui::ScrollArea::vertical().id_salt("paste").max_height(h - 14.0);
                    scroll.auto_shrink(false).show(ui, |ui| {
                        let rows = ((h - 30.0) / 15.0) as usize;
                        let field = sa_kit::Field::new(&mut text).id(paste_id()).hint(tr("Paste or type here"));
                        let r = field.script().bare().rows(rows).show(ui);
                        if std::mem::take(&mut self.to_box) {
                            r.request_focus();
                        }
                    });
                });
                ui.add_space(6.0);
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    let some = !text.trim().is_empty();
                    let go = Button::new(tr("Check the lines")).kind(Kind::Primary).enabled(some);
                    let go = go.tip(tr("See what the app takes each line for"), "⌘Return");
                    let key = ui.input_mut(|i| i.consume_key(Modifiers::COMMAND, Key::Enter));
                    done = some && (go.show(ui).clicked() || key);
                    cancel = sa_kit::quiet(ui, tr("Cancel"));
                });
            });
        });
        if done {
            out.push(Event::PasteText(text));
        } else if open && !cancel {
            self.paste = Some(text);
        }
    }
}

fn paste_id() -> Id {
    Id::unique("start-paste")
}

/// The window's title bar: empty, but it moves the window.
fn title_bar(ui: &Ui, rect: Rect) {
    let r = ui.interact(rect, ui.scope_id().with("title-bar"), Sense::click_and_drag());
    if r.double_clicked() {
        let zoomed = ui.input(|i| i.viewport().maximized.unwrap_or(false));
        ui.ctx().send_viewport_cmd(ViewportCommand::Maximized(!zoomed));
    } else if r.drag_started_by(egui::PointerButton::Primary) {
        ui.ctx().send_viewport_cmd(ViewportCommand::StartDrag);
    }
}

/// A name, what it is for, and the words that do it. True when clicked.
fn group(ui: &mut Ui, name: &str, detail: &str, act: &str, keys: &str) -> bool {
    ui.spacing_mut().item_spacing.y = 4.0;
    sa_kit::strong(ui, name);
    let c = pal(ui).ink2;
    ui.scope(|ui| {
        ui.set_max_width(ui.available_width().min(320.0));
        sa_kit::paragraph(ui, detail, 12.0, c);
    });
    sa_kit::tip(sa_kit::link(ui, act), act, keys).clicked()
}

fn recover(ui: &mut Ui, unsaved: &[Unsaved], out: &mut Vec<Event>) {
    let Some(newest) = unsaved.iter().map(|u| u.last).max() else { return };
    let p = pal(ui);
    let f = Frame::new().fill(p.file_soft).corner_radius(8.0).inner_margin(Margin {
        left: 12,
        right: 12,
        top: 10,
        bottom: 8,
    });
    f.show(ui, |ui| {
        ui.spacing_mut().item_spacing.y = 4.0;
        ui.horizontal(|ui| {
            sa_kit::icon(ui, Icon::History, 14.0, p.who(Who::File));
            sa_kit::strong(ui, &trf("The app closed by itself {}. Some work was not saved yet.", &[&moment(newest)]));
        });
        let rows = unsaved.len().min(STRIPS) as f32;
        let list = egui::ScrollArea::vertical().id_salt("unsaved").max_height(rows * 34.0);
        list.auto_shrink([false, true]).show(ui, |ui| {
            for (i, u) in unsaved.iter().enumerate() {
                recover_row(ui, i, u, unsaved.len() == 1, out);
            }
        });
    });
}

fn recover_row(ui: &mut Ui, i: usize, u: &Unsaved, only: bool, out: &mut Vec<Event>) {
    let p = pal(ui);
    ui.allocate_ui_with_layout(vec2(ui.available_width(), 30.0), Layout::right_to_left(Align::Center), |ui| {
        // the ink button is the one thing to do; with several there is no such one
        let kind = if only { Kind::Primary } else { Kind::Plain };
        if Button::new(tr("Recover")).kind(kind).tip(tr("Open it with the unsaved work"), "").show(ui).clicked() {
            out.push(Event::Recover(i));
        }
        let ignore = if u.path.is_some() {
            tr("Open the last saved file. The unsaved work is kept in the Backups folder.")
        } else {
            tr("Leave it. The unsaved work is kept in the Backups folder.")
        };
        if Button::new(tr("Ignore")).kind(Kind::Quiet).tip(ignore, "").show(ui).clicked() {
            out.push(Event::Ignore(i));
        }
        let name = if u.title.trim().is_empty() { tr("Script with no name") } else { u.title.trim() };
        let detail = match (u.path.is_some(), u.paragraphs) {
            (true, 1) => trf("1 paragraph is newer than the file. Last journal entry {}.", &[&moment(u.last)]),
            (true, n) => trf("{} paragraphs are newer than the file. Last journal entry {}.", &[&n, &moment(u.last)]),
            (false, 1) => tr("1 paragraph, never saved. Rebuilt from the journal.").to_owned(),
            (false, n) => trf("{} paragraphs, never saved. Rebuilt from the journal.", &[&n]),
        };
        let rest = ui.available_rect_before_wrap();
        let x = rest.left() + 27.0;
        let wide = rest.right() - x - 12.0;
        let g = line(ui, name, font(Face::Medium, 13.0), p.ink, wide * 0.42);
        let second = x + (wide * 0.3).max(g.size().x + 16.0);
        let d = line(ui, &detail, font(Face::Regular, 12.0), p.ink2, rest.right() - 12.0 - second);
        let y = rest.center().y;
        let r = ui.interact(rest, ui.scope_id().with(("unsaved", i)), Sense::hover());
        r.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Label, true, format!("{name}. {detail}")));
        if g.elided || d.elided {
            sa_kit::tip(r, &format!("{name}. {detail}"), "");
        }
        ui.painter().galley(pos2(x, y - g.size().y / 2.0), g, p.ink);
        ui.painter().galley(pos2(second, y - d.size().y / 2.0), d, p.ink2);
    });
}

/// "at 22:41" today, otherwise with its day.
fn moment(time: i64) -> String {
    let (day, clock) = sa_session::when(time);
    match day.as_str() {
        "Today" => trf("at {}", &[&clock]),
        "Yesterday" => trf("yesterday at {}", &[&clock]),
        _ => trf("on {} at {}", &[&day, &clock]),
    }
}

fn footer(ui: &mut Ui, out: &mut Vec<Event>) {
    let p = pal(ui);
    let mut l = language();
    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
        if sa_kit::segmented(ui, &mut l, &[(Language::Malay, "BM"), (Language::English, "English")]) {
            out.push(Event::Language(l));
        }
        ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
            ui.spacing_mut().item_spacing.x = 5.0;
            sa_kit::note(ui, tr("Files are saved in"));
            let g = line(
                ui,
                if cfg!(windows) { "Documents\\ScriptAI" } else { "~/Documents/ScriptAI" },
                font(Face::Regular, 12.0),
                p.ink,
                ui.available_width(),
            );
            let (rect, r) = ui.allocate_exact_size(g.size(), Sense::click());
            if r.hovered() || r.has_focus() {
                ui.painter().hline(rect.x_range(), rect.bottom() - 1.0, Stroke::new(1.0, p.ink2));
            }
            ui.painter().galley(rect.min, g, p.ink);
            r.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Link, true, tr("Show in Finder")));
            if sa_kit::tip(r, tr("Show in Finder"), "").clicked() {
                out.push(Event::ShowFolder);
            }
        });
    });
}

/// What letting go of a dragged file would do.
fn drop_words(path: Option<&Path>) -> (bool, String) {
    let ext = path.and_then(Path::extension).map(|e| e.to_string_lossy().to_lowercase());
    match ext.as_deref() {
        Some("scriptai") => (true, tr("Let go to open it").into()),
        Some("fdx" | "fountain" | "pdf" | "docx" | "txt") => (true, tr("Let go to make a new script from it").into()),
        Some("fdxt" | "zip") => (true, tr("Let go to add it to my templates").into()),
        Some(e) => (false, trf("ScriptAI cannot read .{} files", &[&e])),
        None => (true, tr("Let go to open it").into()),
    }
}

fn drop_hint(ui: &Ui, all: Rect) {
    let files: Vec<Option<PathBuf>> = ui.input(|i| i.raw.hovered_files.iter().map(|f| f.path.clone()).collect());
    let Some(first) = files.first() else { return };
    let p = pal(ui);
    let (can, words) = drop_words(first.as_deref());
    let name = first.as_deref().and_then(Path::file_name).map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    let name = if files.len() > 1 { trf("{} and {} more", &[&name, &(files.len() - 1)]) } else { name };
    let room = (all.width() - 96.0).min(420.0);
    let a = line(ui, &words, font(Face::Semibold, 15.0), if can { p.ink } else { p.problem }, room);
    let b = line(ui, &name, font(Face::Regular, 12.0), p.ink2, room);
    // over everything, the way a sheet is
    let over = ui.ctx().layer_painter(egui::LayerId::new(egui::Order::Foreground, Id::unique("start-drop")));
    over.rect_filled(all, 0.0, egui::Color32::from_black_alpha(if p.dark { 120 } else { 60 }));
    let c = all.center();
    let size = vec2(a.size().x.max(b.size().x) + 64.0, a.size().y + b.size().y + 46.0);
    let sheet = Rect::from_center_size(c, size);
    over.add(p.popup_shadow().as_shape(sheet, 12.0));
    over.rect(sheet, 12.0, p.panel, Stroke::new(1.0, p.line), egui::StrokeKind::Inside);
    let y = sheet.top() + 20.0;
    over.galley(pos2(c.x - b.size().x / 2.0, y + a.size().y + 6.0), b, p.ink2);
    over.galley(pos2(c.x - a.size().x / 2.0, y), a, p.ink);
}

#[cfg(test)]
mod tests {
    use super::*;

    fn frame(ctx: &egui::Context, s: &mut Start, events: Vec<Input>) -> Vec<Event> {
        let screen_rect = Some(Rect::from_min_size(egui::Pos2::ZERO, vec2(900.0, 640.0)));
        let mut out = Vec::new();
        let raw = egui::RawInput { screen_rect, events, ..Default::default() };
        ctx.run_ui(raw, |ui| out.extend(s.show(ui, &[], &[], None))).textures_delta.clear();
        out
    }

    #[test]
    fn pasting_opens_the_box_with_the_text_once() {
        let ctx = egui::Context::default();
        sa_kit::setup(&ctx, false);
        let mut s = Start::default();
        frame(&ctx, &mut s, vec![]);
        frame(&ctx, &mut s, vec![Input::Paste("  \n".into())]);
        assert_eq!(s.paste, None);
        frame(&ctx, &mut s, vec![Input::Paste("AINA\nYa, kak’é 😀.".into())]);
        frame(&ctx, &mut s, vec![]);
        assert_eq!(s.paste.as_deref(), Some("AINA\nYa, kak’é 😀."));
        // the box is open now: a second paste is an ordinary one, at the cursor
        frame(&ctx, &mut s, vec![Input::Paste("ZUL".into())]);
        assert!(s.paste.as_ref().is_some_and(|t| t.matches("ZUL").count() == 1 && t.contains("Ya, kak’é 😀.")));
        let modifiers = Modifiers { mac_cmd: true, ..Modifiers::COMMAND };
        let key = Input::Key { key: Key::Enter, physical_key: None, pressed: true, repeat: false, modifiers };
        let out = frame(&ctx, &mut s, vec![Input::ModifiersChanged(modifiers), key]);
        assert!(matches!(&out[..], [Event::PasteText(t)] if t.contains("ZUL")) && s.paste.is_none());
    }

    #[test]
    fn what_a_dropped_file_becomes() {
        assert!(drop_words(Some(Path::new("/a/The Last Lamp.SCRIPTAI"))).1.contains("open"));
        assert!(drop_words(Some(Path::new("old.Fdx"))).1.contains("new script"));
        let (can, words) = drop_words(Some(Path::new("film.mp4")));
        assert!(!can && words.contains(".mp4"));
        assert!(drop_words(None).0);
    }
}
