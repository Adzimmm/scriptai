//! Script Info: the title page, how the script is set up, Private, and old versions.

use crate::{Event, labelled, part, short};
use egui::{
    Align, Align2, Context, Frame, Id, Key, Layout, Margin, Rect, Sense, Stroke, StrokeKind, Ui, UiBuilder, WidgetInfo,
    pos2, vec2,
};
use sa_kit::{Button, Face, Field, font, line, pal, tr, trf};
use sa_model::{Paper, Side, Template, TitlePage, caps};
use sa_session::Session;

const SIZE: egui::Vec2 = vec2(860.0, 600.0);
const HEAD: f32 = 56.0;
const RIGHT: f32 = 308.0;
/// The sheet's round corner: what scrolls stays off it.
const CORNER: f32 = 12.0;
const LABEL: f32 = 56.0;
const ROW: f32 = 46.0;
/// Private, with its line and the space over it.
const LOW: f32 = 92.0;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum Which {
    #[default]
    All,
    Named,
    Automatic,
}

/// The five fields of the title page, and the episode.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
enum Entry {
    Title,
    Episode,
    Writer,
    Draft,
    Date,
    Phone,
}

impl Entry {
    const ALL: [Entry; 6] = [Entry::Title, Entry::Episode, Entry::Writer, Entry::Draft, Entry::Date, Entry::Phone];

    fn name(self) -> &'static str {
        match self {
            Entry::Title => tr("Title"),
            Entry::Episode => tr("Episode"),
            Entry::Writer => tr("Writer"),
            Entry::Draft => tr("Draft"),
            Entry::Date => tr("Date"),
            Entry::Phone => tr("Phone"),
        }
    }
    /// The name of the Undo step. English: the menu translates it.
    fn step(self) -> &'static str {
        match self {
            Entry::Title => "Change title",
            Entry::Episode => "Change episode",
            Entry::Writer => "Change writer",
            Entry::Draft => "Change draft",
            Entry::Date => "Change date",
            Entry::Phone => "Change phone",
        }
    }
    fn of(self, t: &mut TitlePage) -> &mut String {
        match self {
            Entry::Title => &mut t.title,
            Entry::Episode => &mut t.episode,
            Entry::Writer => &mut t.writer,
            Entry::Draft => &mut t.draft,
            Entry::Date => &mut t.date,
            Entry::Phone => &mut t.phone,
        }
    }
}

#[derive(Default)]
pub struct ScriptInfo {
    pub open: bool,
    /// What is in the fields: ahead of the script only while the cursor is in one of them.
    typed: TitlePage,
    limit: [String; 2],
    which: Which,
    name: String,
    to_name: bool,
    /// The version the writer just went back to.
    restored: Option<String>,
    was_open: bool,
}

impl ScriptInfo {
    /// ⇧⌘S: open with the cursor in the version's name.
    pub fn name_version(&mut self) {
        self.open = true;
        self.to_name = true;
    }

    pub fn show(&mut self, ctx: &Context, s: &mut Session) -> Vec<Event> {
        let mut out = Vec::new();
        if !self.open {
            // closed by the app while the cursor was in a field
            if std::mem::take(&mut self.was_open) {
                self.keep(s);
            }
            return out;
        }
        if !std::mem::replace(&mut self.was_open, true) {
            self.typed = s.side().title_page.clone();
            self.limit = split_limit(s.side().settings.time_limit);
            self.restored = None;
        }
        let (mut open, mut done) = (true, false);
        sa_kit::sheet(ctx, "info", SIZE, &mut open, |ui| {
            let all = ui.max_rect();
            let p = pal(ui);
            let (top, body) = all.split_top_bottom_at_y(all.top() + HEAD);
            part(ui, top.shrink2(vec2(24.0, 14.0)), |ui| {
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    done = sa_kit::primary(ui, tr("Done"));
                    ui.with_layout(Layout::left_to_right(Align::Center), |ui| sa_kit::title(ui, tr("Script Info")));
                });
            });
            let split = body.right() - RIGHT;
            ui.painter().hline(all.x_range(), body.top(), Stroke::new(1.0, p.line));
            ui.painter().vline(split, body.y_range(), Stroke::new(1.0, p.line));
            let (left, right) = body.split_left_right_at_x(split);
            part(ui, left.with_min_x(left.left() + CORNER), |ui| {
                egui::ScrollArea::vertical().id_salt("info").auto_shrink(false).show(ui, |ui| {
                    if s.is_read_only() {
                        ui.disable();
                    }
                    self.left(ui, s, left.size() - vec2(48.0, 40.0));
                });
            });
            part(ui, right, |ui| self.versions(ui, s, &mut out));
        });
        self.open = open && !done;
        if !self.open {
            self.was_open = false;
            self.keep(s);
        }
        out
    }

    /// Before saving or closing: what is still being typed counts.
    pub fn finish(&mut self, s: &mut Session) {
        if self.was_open {
            self.keep(s);
        }
    }

    /// Put what is typed into the script, one Undo step for each field that changed.
    fn keep(&mut self, s: &mut Session) {
        if s.is_read_only() {
            return;
        }
        for e in Entry::ALL {
            self.keep_one(e, s);
        }
        self.keep_limit(s);
    }

    fn keep_one(&mut self, e: Entry, s: &mut Session) {
        let new = e.of(&mut self.typed).trim().to_owned();
        s.edit_side(e.step(), |side| *e.of(&mut side.title_page) = new);
    }

    fn keep_limit(&mut self, s: &mut Session) {
        if s.side().settings.time_limit.is_some()
            && let Some(sec) = join_limit(&self.limit)
        {
            s.edit_side("Change time limit", |side| side.settings.time_limit = Some(sec));
        }
    }

    /// `size`: what is in view without scrolling.
    fn left(&mut self, ui: &mut Ui, s: &mut Session, size: egui::Vec2) {
        let start = ui.cursor().min + vec2(24.0 - CORNER, 20.0);
        let (pw, ph) = inches(s.side().settings.paper);
        // the fields hold a whole date; the picture takes what they leave
        let wide = (size.x * 0.41).clamp(192.0, 206.0);
        let room = size.x - wide - 24.0;
        let tall = (size.y - LOW).clamp(150.0, 400.0).min(room * ph / pw);
        let page = vec2(tall * pw / ph, tall);
        let beside = room >= 110.0;
        let form = Rect::from_min_size(start, vec2(if beside { wide } else { size.x }, tall));
        let end = ui.scope_builder(UiBuilder::new().max_rect(form), |ui| self.form(ui, s)).response.rect.bottom();
        if beside {
            let at = pos2(start.x + size.x - page.x, start.y);
            preview(ui, Rect::from_min_size(at, page), &self.typed, pw);
        }
        let low = pos2(start.x, (end + 18.0).max(start.y + size.y - LOW + 18.0));
        let low = Rect::from_min_size(low, vec2(size.x, LOW - 18.0));
        part(ui, low, |ui| private(ui, s));
        ui.expand_to_include_rect(low.expand2(vec2(0.0, 18.0)));
    }

    fn form(&mut self, ui: &mut Ui, s: &mut Session) {
        ui.spacing_mut().item_spacing.y = 8.0;
        let episode = s.side().settings.template == Template::Episode || !s.side().title_page.episode.is_empty();
        for e in Entry::ALL.into_iter().filter(|e| *e != Entry::Episode || episode) {
            let r = labelled(ui, e.name(), LABEL, |ui| {
                let hint = if e == Entry::Title { tr("No name yet") } else { "" };
                let id = Id::unique(("info", e));
                Field::new(e.of(&mut self.typed)).id(id).name(e.name()).hint(hint).show(ui)
            });
            if r.lost_focus() {
                self.keep_one(e, s);
            }
            if !r.has_focus() {
                // Undo, a restored version
                let now = &s.side().title_page;
                let now = e.of(&mut now.clone()).clone();
                *e.of(&mut self.typed) = now;
            }
        }
        ui.add_space(12.0);
        let mut paper = s.side().settings.paper;
        let changed = labelled(ui, tr("Paper"), LABEL, |ui| {
            sa_kit::segmented(ui, &mut paper, &[(Paper::A4, "A4"), (Paper::Letter, "US Letter")])
        });
        if changed {
            s.edit_side("Change paper", |side| side.settings.paper = paper);
        }
        let wide = ui.available_width() - 34.0;
        let mut numbers = s.side().settings.scene_numbers;
        if labelled(ui, tr("Scene numbers"), wide, |ui| sa_kit::switch(ui, &mut numbers, tr("Scene numbers"))) {
            s.edit_side("Change scene numbers", |side| side.settings.scene_numbers = numbers);
        }
        self.time(ui, s, wide);
    }

    fn time(&mut self, ui: &mut Ui, s: &mut Session, wide: f32) {
        let mut on = s.side().settings.time_limit.is_some();
        if labelled(ui, tr("Time limit"), wide, |ui| sa_kit::switch(ui, &mut on, tr("Time limit"))) {
            let start = if s.side().settings.template == Template::Social { 30 } else { 15 * 60 };
            let sec = join_limit(&self.limit).unwrap_or(start);
            s.edit_side("Change time limit", |side: &mut Side| side.settings.time_limit = on.then_some(sec));
            self.limit = split_limit(Some(sec));
        }
        if !on {
            return;
        }
        ui.horizontal(|ui| {
            ui.add_space(LABEL);
            ui.spacing_mut().item_spacing.x = 5.0;
            let mut left = false;
            let mut here = false;
            for (i, (unit, name)) in [(tr("min"), tr("Minutes")), (tr("sec"), tr("Seconds"))].into_iter().enumerate() {
                let id = Id::unique(("info-limit", i));
                // a film can have three figures of minutes
                let r = Field::new(&mut self.limit[i]).id(id).name(name).width([42.0, 34.0][i]).show(ui);
                self.limit[i].retain(|c| c.is_ascii_digit());
                self.limit[i].truncate(3);
                left |= r.lost_focus();
                here |= r.has_focus();
                sa_kit::note(ui, unit);
                ui.add_space(2.0);
            }
            if left && !here {
                self.keep_limit(s);
            }
            if !here {
                self.limit = split_limit(s.side().settings.time_limit);
            }
        });
    }

    fn versions(&mut self, ui: &mut Ui, s: &mut Session, out: &mut Vec<Event>) {
        ui.spacing_mut().item_spacing.y = 0.0;
        let foot = 104.0;
        let area = ui.max_rect();
        Frame::new().inner_margin(Margin { left: 24, right: 24, top: 16, bottom: 8 }).show(ui, |ui| {
            sa_kit::strong(ui, tr("Versions"));
            ui.add_space(8.0);
            let all = [(Which::All, tr("All")), (Which::Named, tr("Named")), (Which::Automatic, tr("Automatic"))];
            sa_kit::segmented(ui, &mut self.which, &all);
        });
        let list = Rect::from_min_max(
            pos2(area.left() + 16.0, ui.cursor().top()),
            pos2(area.right() - 16.0, area.bottom() - foot),
        );
        let which = self.which;
        // newest first
        let shown: Vec<usize> = (0..s.versions().len())
            .rev()
            .filter(|i| which == Which::All || (which == Which::Automatic) == s.versions()[*i].auto)
            .collect();
        let mut restore = None;
        part(ui, list, |ui| {
            ui.spacing_mut().item_spacing.y = 0.0;
            now(ui, s);
            if shown.is_empty() {
                ui.add_space(8.0);
                ui.horizontal(|ui| {
                    ui.add_space(8.0);
                    let why = match which {
                        Which::Automatic => tr("The app keeps one before each big change."),
                        _ => tr("Versions you save are listed here."),
                    };
                    sa_kit::note(ui, why);
                });
            }
            let rows = egui::ScrollArea::vertical().id_salt("versions").auto_shrink(false);
            rows.show_rows(ui, ROW, shown.len(), |ui, seen| {
                for i in &shown[seen] {
                    let v = s.versions()[*i].clone();
                    match version(ui, &v, s.is_read_only()) {
                        Some(Act::Copy) => out.push(Event::OpenCopy(v.id)),
                        Some(Act::Restore) => restore = Some((v.id, version_name(&v))),
                        None => {}
                    }
                }
            });
        });
        if let Some((id, name)) = restore
            && s.restore_version(id)
        {
            self.restored = Some(name);
            self.typed = s.side().title_page.clone();
        }
        ui.painter().hline(area.x_range(), area.bottom() - foot, Stroke::new(1.0, pal(ui).line));
        let r = Rect::from_min_max(pos2(area.left() + 24.0, area.bottom() - foot + 12.0), area.max - vec2(24.0, 10.0));
        part(ui, r, |ui| {
            if s.is_read_only() {
                ui.disable();
            }
            self.save(ui, s);
        });
    }

    fn save(&mut self, ui: &mut Ui, s: &mut Session) {
        ui.spacing_mut().item_spacing.y = 8.0;
        let size = vec2(ui.available_width(), sa_kit::CONTROL);
        ui.allocate_ui_with_layout(size, Layout::right_to_left(Align::Center), |ui| {
            let some = !self.name.trim().is_empty();
            let hit =
                Button::new(tr("Save Version")).enabled(some).tip(tr("Keep the script as it is now"), "⇧⌘S").show(ui);
            let id = Id::unique("info-version");
            let r = Field::new(&mut self.name).id(id).name(tr("Version name")).hint(tr("Draft 2 done")).show(ui);
            if std::mem::take(&mut self.to_name) {
                r.request_focus();
            }
            let enter = r.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter));
            if some && (hit.clicked() || enter) {
                // the fields may hold words that are not in the script yet
                self.keep(s);
                s.keep_version(self.name.trim(), false);
                self.name.clear();
                self.which = if self.which == Which::Automatic { Which::All } else { self.which };
                self.restored = None;
            }
        });
        let say = match &self.restored {
            Some(n) => {
                trf("This is “{}” again. The script from before is in the list, and ⌘Z brings it back.", &[&short(n)])
            }
            None => tr("The last 50 automatic versions are kept. Named ones are never removed.").to_owned(),
        };
        let c = pal(ui).ink2;
        sa_kit::paragraph(ui, &say, 12.0, c);
    }
}

fn private(ui: &mut Ui, s: &mut Session) {
    sa_kit::hairline(ui);
    ui.add_space(6.0);
    ui.spacing_mut().item_spacing.y = 2.0;
    let mut on = s.is_private();
    let size = vec2(ui.available_width(), 22.0);
    ui.allocate_ui_with_layout(size, Layout::right_to_left(Align::Center), |ui| {
        if sa_kit::switch(ui, &mut on, tr("Private")) {
            s.edit_side("Change Private", |side| side.settings.private = on);
        }
        ui.with_layout(Layout::left_to_right(Align::Center), |ui| sa_kit::strong(ui, tr("Private")));
    });
    let what =
        tr("No text of this script goes to the AI: the Agent is off. Writing, export and versions work as usual.");
    ui.set_max_width(size.x - 60.0);
    let c = pal(ui).ink2;
    sa_kit::paragraph(ui, what, 12.0, c);
}

enum Act {
    Copy,
    Restore,
}

fn pages(n: u32) -> String {
    if n == 1 { tr("1 page").into() } else { trf("{} pages", &[&n]) }
}

fn stamp(time: i64) -> String {
    let (day, clock) = sa_session::when(time);
    let day = match day.as_str() {
        "Today" => tr("Today"),
        "Yesterday" => tr("Yesterday"),
        d => d,
    };
    format!("{day} {clock}")
}

/// The app's own reasons can be translated; the writer's names stay as they are.
fn version_name(v: &sa_file::Version) -> String {
    match v.name.as_str() {
        "Before accepting AI text" if v.auto => tr("Before accepting AI text").into(),
        "Before reordering scenes" if v.auto => tr("Before reordering scenes").into(),
        "Before restoring a version" if v.auto => tr("Before restoring a version").into(),
        n => n.into(),
    }
}

/// Two lines on the left, the time on the right.
fn lines(ui: &Ui, a: Rect, name: &str, detail: &str, right: &str, room: f32) {
    let p = pal(ui);
    let small = font(Face::Regular, 12.0);
    let t = line(ui, right, small.clone(), p.ink2, a.width());
    let g = line(ui, name, font(Face::Regular, 13.0), p.ink, a.width() - t.size().x.max(room) - 10.0);
    let d = line(ui, detail, small, p.ink2, a.width() - room);
    ui.painter().galley(pos2(a.left(), a.top() + 6.0), g, p.ink);
    ui.painter().galley(pos2(a.left(), a.top() + 25.0), d, p.ink2);
    ui.painter().galley(pos2(a.right() - t.size().x, a.top() + 7.0), t, p.ink2);
}

fn now(ui: &mut Ui, s: &Session) {
    let (rect, r) = ui.allocate_exact_size(vec2(ui.available_width(), ROW), Sense::hover());
    let n = pages(s.layout().pages.len() as u32);
    r.widget_info(|| WidgetInfo::labeled(egui::Role::Label, true, format!("{}, {n}", tr("Now"))));
    lines(ui, rect.shrink2(vec2(8.0, 0.0)), tr("Now"), &trf("The open script, {}", &[&n]), "", 0.0);
    ui.painter().hline(rect.x_range().shrink(8.0), rect.bottom(), Stroke::new(1.0, pal(ui).line));
}

fn version(ui: &mut Ui, v: &sa_file::Version, read_only: bool) -> Option<Act> {
    let id = ui.scope_id().with(("version", v.id));
    let mut act = None;
    let name = version_name(v);
    // a row that is read by keyboard or pointer shows what can be done with it
    let keys = [id.with("copy"), id.with("restore")];
    let row = sa_kit::row(ui, id, ROW, false, |ui| {
        ui.expand_to_include_rect(ui.max_rect());
        ui.max_rect()
    });
    let r = row.response;
    let inside = r.contains_pointer() || r.has_focus() || keys.iter().any(|k| ui.memory(|m| m.has_focus(*k)));
    let kind = if v.auto { tr("Automatic") } else { tr("Named") };
    let detail = format!("{kind}, {}", pages(v.pages));
    r.widget_info(|| WidgetInfo::labeled(egui::Role::Button, true, format!("{name}. {detail}. {}", stamp(v.time))));
    let a = row.inner;
    lines(ui, a, &name, if inside { "" } else { &detail }, &stamp(v.time), 0.0);
    if inside {
        let p = pal(ui);
        let mut x = a.left();
        let all = [(tr("Open a copy"), Act::Copy, true), (tr("Restore"), Act::Restore, !read_only)];
        for ((t, what, can), k) in all.into_iter().zip(keys).filter(|x| x.0.2) {
            let g = line(ui, t, font(Face::Regular, 12.0), p.app, f32::INFINITY);
            let at = Rect::from_min_size(pos2(x, a.top() + 25.0), g.size());
            x = at.right() + 16.0;
            let b = ui.interact(at.expand2(vec2(4.0, 3.0)), k, Sense::click());
            b.widget_info(|| WidgetInfo::labeled(egui::Role::Button, can, t));
            if b.hovered() || b.has_focus() {
                ui.painter().hline(at.x_range(), at.bottom() - 1.0, Stroke::new(1.0, p.app));
            }
            ui.painter().galley(at.min, g, p.app);
            if b.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                act = Some(what);
            }
        }
    }
    sa_kit::context_menu(&r, 160.0, |ui| {
        if sa_kit::menu_item(ui, tr("Open a copy"), "", None, true) {
            act = Some(Act::Copy);
        }
        if sa_kit::menu_item(ui, tr("Restore"), "", None, !read_only) {
            act = Some(Act::Restore);
        }
    });
    act
}

fn inches(p: Paper) -> (f32, f32) {
    match p {
        Paper::A4 => (8.27, 11.69),
        Paper::Letter => (8.5, 11.0),
    }
}

/// The PDF's title page, line for line (see `title_page` in sa-pdf).
fn preview(ui: &mut Ui, page: Rect, t: &TitlePage, width: f32) {
    let p = pal(ui);
    ui.painter().add(p.page_shadow().as_shape(page, 1.0));
    ui.painter().rect(page, 1.0, p.paper, Stroke::new(0.5, p.line), StrokeKind::Outside);
    let r = ui.interact(page, ui.scope_id().with("preview"), Sense::hover());
    r.widget_info(|| WidgetInfo::labeled(egui::Role::Label, true, tr("Title page preview")));
    let inch = page.width() / width;
    let step = inch / 6.0;
    let mut row = ((page.height() / inch * 0.32 - 1.0) * 6.0).max(0.0).floor();
    let mut centred = |ui: &Ui, before: f32, bold: bool, t: &str| {
        row += before;
        for l in t.lines().map(str::trim).filter(|l| !l.is_empty()) {
            for (a, b) in sa_page::breaks(l, 50) {
                let face = if bold { Face::ScriptBold } else { Face::Script };
                let at = pos2(page.center().x, page.top() + inch + row * step);
                sa_kit::paint_text(ui, at, Align2::CENTER_TOP, l[a..b].trim(), font(face, step), p.type_ink);
                row += 1.0;
            }
        }
    };
    centred(ui, 0.0, true, &caps(&t.title));
    let episode = !t.episode.trim().is_empty();
    if episode {
        centred(ui, 1.0, false, &t.episode);
    }
    if !t.writer.trim().is_empty() {
        centred(ui, if episode { 2.0 } else { 1.0 }, false, "written by");
        centred(ui, 1.0, false, &t.writer);
    }
    let foot: Vec<&str> =
        [&t.draft, &t.date, &t.phone].into_iter().map(|f| f.trim()).filter(|f| !f.is_empty()).collect();
    for (i, f) in foot.iter().rev().enumerate() {
        let at = pos2(page.left() + sa_page::LEFT_IN * inch, page.bottom() - inch - i as f32 * step);
        let g = line(ui, f, font(Face::Script, step), p.type_ink, page.right() - at.x);
        ui.painter().galley(pos2(at.x, at.y - g.size().y), g, p.type_ink);
    }
    if *t == TitlePage::default() {
        let at = page.center();
        sa_kit::paint_text(
            ui,
            at,
            Align2::CENTER_CENTER,
            tr("Empty: no title page"),
            font(Face::Regular, 12.0),
            p.ink3,
        );
    }
}

fn split_limit(sec: Option<u32>) -> [String; 2] {
    sec.map_or_else(Default::default, |s| [(s / 60).to_string(), format!("{:02}", s % 60)])
}

/// None when nothing usable is typed: the old limit stays.
fn join_limit(t: &[String; 2]) -> Option<u32> {
    let n = |s: &str| if s.is_empty() { Some(0) } else { s.parse::<u32>().ok() };
    Some(n(&t[0])? * 60 + n(&t[1])?).filter(|s| *s > 0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_time_limit_is_minutes_and_seconds() {
        let j = |a: &str, b: &str| join_limit(&[a.into(), b.into()]);
        assert_eq!((j("15", "00"), j("", "30"), j("1", "90")), (Some(900), Some(30), Some(150)));
        assert_eq!((j("", ""), j("0", "0")), (None, None));
        assert_eq!(split_limit(Some(905)), ["15", "05"]);
    }

    #[test]
    fn a_field_is_one_undo_step() {
        let mut s = Session::sample();
        let mut i = ScriptInfo { typed: s.side().title_page.clone(), ..Default::default() };
        i.typed.title = "  Lampu Terakhir é ".into();
        i.keep(&mut s);
        assert_eq!((s.title(), s.can_undo()), ("Lampu Terakhir é", Some("Change title")));
        // the same words again are no step
        i.keep(&mut s);
        s.undo();
        assert_eq!((s.title(), s.can_undo()), ("The Last Lamp", None));
    }
}
