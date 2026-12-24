//! Export and Send to.

use crate::{Event, part};
use egui::{Align, Context, Layout, Rect, Role, Sense, Stroke, Ui, WidgetInfo, pos2, vec2};
use sa_element::IssueKind;
use sa_kit::{Button, Face, Field, Icon, Kind, font, line, pal, tr, trf};
use sa_model::{Id, Pos, caps};
use sa_session::{ExportJob, Format, NotCarried, SendTo, Session};
use std::collections::{BTreeSet, HashMap, HashSet};
use std::path::{Path, PathBuf};

/// The file types `Session::export_bytes` can make.
const READY: [Format; 6] = [Format::Pdf, Format::Fdx, Format::Fountain, Format::Txt, Format::Docx, Format::Xlsx];
const SIZE: egui::Vec2 = vec2(800.0, 580.0);
const HEAD: f32 = 56.0;
const FOOT: f32 = 60.0;
const LEFT: f32 = 256.0;
/// A row of Send to.
const SEND: f32 = 28.0;
/// A line of Format Check, and where its words start.
const LINE: f32 = 22.0;
const INDENT: f32 = 22.0;
/// Problems of one kind shown before "Show all", and at most.
const FEW: usize = 3;
const MOST: usize = 200;

fn name(f: Format) -> &'static str {
    match f {
        Format::Pdf => "PDF",
        Format::Fdx => "FDX",
        Format::Fountain => "Fountain",
        Format::Txt => tr("Text"),
        Format::Docx => "Word",
        Format::Xlsx => "Excel",
    }
}

fn purpose(f: Format) -> &'static str {
    match f {
        Format::Pdf => tr("For actors, clients and printing"),
        Format::Fdx => tr("For Final Draft"),
        Format::Fountain => tr("Plain text, many apps read it"),
        Format::Txt => tr("Plain text for PremiereAI"),
        Format::Docx => tr("The script as a document"),
        Format::Xlsx => tr("Breakdown, shot list, reports"),
    }
}

fn takes_scenes(f: Format) -> bool {
    matches!(f, Format::Fdx | Format::Fountain | Format::Txt)
}

/// A line of Format Check. The title page has no paragraph to show.
struct Problem {
    para: Option<Id>,
    detail: String,
    page: usize,
}

/// The problems of one kind.
struct Group {
    name: &'static str,
    rows: Vec<Problem>,
}

/// Worked out when the sheet opens, and again only if the script changes.
struct Checked {
    revision: u64,
    groups: Vec<Group>,
    /// Letters the PDF's font does not have. Only said of a PDF.
    missing: Option<Group>,
    notes: usize,
}

fn checked(s: &Session) -> Checked {
    let at: HashMap<Id, usize> = s.paras().iter().enumerate().map(|(i, p)| (p.id, i)).collect();
    let row = |id: Id, detail: String| {
        let i = at.get(&id).copied().unwrap_or(0);
        // an empty paragraph has no words to know it by
        let detail = if detail.is_empty() { s.paras()[i].element.name().to_owned() } else { detail };
        Problem { para: Some(id), detail, page: s.layout().page_of(i) + 1 }
    };
    let issues = sa_element::check(s.paras());
    let of = |k: IssueKind| issues.iter().filter(move |x| x.kind == k).map(|x| row(x.para, x.detail.clone())).collect();
    let groups = IssueKind::ALL.into_iter().map(|k| Group { name: k.name(), rows: of(k) });

    let letters: BTreeSet<char> = sa_pdf::missing_letters(s.project()).into_iter().collect();
    let mut rows = Vec::new();
    if !letters.is_empty() {
        let t = &s.side().title_page;
        let title = [&*caps(&t.title), &t.episode, &t.writer, &t.draft, &t.date, &t.phone].join(" ");
        if let Some(t) = boxed(&title, &letters) {
            rows.push(Problem { para: None, detail: format!("{}: {t}", tr("Title page")), page: 0 });
        }
        rows.extend(s.paras().iter().filter_map(|p| Some(row(p.id, boxed(&p.shown(), &letters)?))));
    }
    Checked {
        revision: s.revision(),
        groups: groups.filter(|g| !g.rows.is_empty()).collect(),
        missing: (!rows.is_empty()).then_some(Group { name: "Letters the PDF cannot draw", rows }),
        notes: s.paras().iter().map(|p| p.notes().count()).sum(),
    }
}

/// The words around the first letter the PDF lacks, with a box for each such letter, as the PDF shows them.
fn boxed(t: &str, letters: &BTreeSet<char>) -> Option<String> {
    let at = t.find(|c| letters.contains(&c))?;
    let from = t[..at].char_indices().rev().filter(|(_, c)| c.is_whitespace()).nth(3);
    let from = from.map_or(0, |(i, c)| i + c.len_utf8());
    let words = t[from..].chars().take(80).map(|c| if letters.contains(&c) { '□' } else { c });
    Some(if from > 0 { "…" } else { "" }.chars().chain(words).collect())
}

/// A file waiting for the writer's answer, because one with its name is there.
#[derive(Clone)]
struct Waiting {
    job: ExportJob,
    to: PathBuf,
    app: Option<SendTo>,
}

#[derive(Default)]
pub struct ExportSheet {
    pub open: bool,
    was_open: bool,
    format: Format,
    title_page: bool,
    scene_numbers: bool,
    notes: bool,
    scene_colors: bool,
    /// Only some scenes, and which.
    some_scenes: bool,
    scenes: HashSet<Id>,
    some_pages: bool,
    pages: [String; 2],
    marked: bool,
    watermark: String,
    folder: Option<PathBuf>,
    checked: Option<Checked>,
    left_out: Option<(ExportJob, u64, Vec<NotCarried>)>,
    /// The kind of problem that is shown whole.
    all_of: Option<&'static str>,
    waiting: Option<Waiting>,
    error: Option<String>,
}

impl ExportSheet {
    /// The answer to [`Event::PickFolder`].
    pub fn set_folder(&mut self, dir: PathBuf) {
        self.folder = Some(dir);
        self.error = None;
        self.waiting = None;
    }

    pub fn show(&mut self, ctx: &Context, s: &mut Session) -> Vec<Event> {
        let mut out = Vec::new();
        if !self.open {
            self.was_open = false;
            return out;
        }
        if !std::mem::replace(&mut self.was_open, true) {
            self.start(s);
        }
        if self.checked.as_ref().is_none_or(|c| c.revision != s.revision()) {
            self.checked = Some(checked(s));
        }
        let mut open = true;
        sa_kit::sheet(ctx, "export", SIZE, &mut open, |ui| {
            let all = ui.max_rect();
            let hair = Stroke::new(1.0, pal(ui).line);
            let (top, rest) = all.split_top_bottom_at_y(all.top() + HEAD);
            let (body, foot) = rest.split_top_bottom_at_y(rest.bottom() - FOOT);
            part(ui, top.shrink2(vec2(24.0, 14.0)), |ui| self.head(ui, s));
            ui.painter().hline(all.x_range(), body.top(), hair);
            ui.painter().hline(all.x_range(), body.bottom(), hair);
            ui.painter().vline(body.left() + LEFT, body.y_range(), hair);
            let (left, right) = body.split_left_right_at_x(body.left() + LEFT);
            part(ui, left, |ui| self.formats(ui, s, &mut out));
            // the scroll bar stays off the sheet's edge
            part(ui, right.with_max_x(right.right() - 3.0), |ui| {
                egui::ScrollArea::vertical().id_salt("options").auto_shrink(false).show(ui, |ui| {
                    let edge = egui::Margin { left: 24, right: 21, top: 18, bottom: 18 };
                    egui::Frame::new().inner_margin(edge).show(ui, |ui| {
                        self.options(ui, s);
                        ui.add_space(20.0);
                        self.format_check(ui, s, &mut out);
                        self.not_carried(ui, s);
                    });
                });
            });
            part(ui, foot.shrink2(vec2(24.0, 0.0)), |ui| self.foot(ui, s, &mut out));
        });
        self.open &= open;
        if !self.open {
            self.was_open = false;
        }
        out
    }

    fn start(&mut self, s: &Session) {
        *self = ExportSheet {
            open: true,
            was_open: true,
            format: self.format,
            title_page: true,
            scene_numbers: s.side().settings.scene_numbers,
            notes: true,
            scene_colors: true,
            scenes: s.scene_here().map(|i| s.scenes()[i].id).into_iter().collect(),
            pages: ["1".into(), s.layout().pages.len().to_string()],
            watermark: std::mem::take(&mut self.watermark),
            folder: self.folder.take(),
            ..Default::default()
        };
    }

    /// None when nothing would be in the file.
    fn job(&self, s: &Session) -> Option<ExportJob> {
        let mut j = ExportJob::new(self.format);
        j.title_page = self.title_page;
        j.scene_numbers = self.scene_numbers;
        j.notes = self.notes;
        j.scene_colors = self.scene_colors;
        if takes_scenes(self.format) && self.some_scenes {
            let picked: Vec<Id> = s.scenes().iter().map(|x| x.id).filter(|id| self.scenes.contains(id)).collect();
            if picked.is_empty() {
                return None;
            }
            j.scenes = Some(picked);
        }
        if self.format == Format::Pdf {
            if self.some_pages {
                j.pages = Some(page_range(&self.pages, s.layout().pages.len())?);
            }
            let w = self.watermark.trim();
            j.watermark = (self.marked && !w.is_empty()).then(|| w.to_owned());
        }
        Some(j)
    }

    fn path(&self, f: Format, s: &Session) -> PathBuf {
        let usual = s.export_path(f);
        match (&self.folder, usual.file_name()) {
            (Some(d), Some(n)) => d.join(n),
            _ => usual,
        }
    }

    fn head(&self, ui: &mut Ui, s: &Session) {
        ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
            sa_kit::title(ui, tr("Export"));
            let n = s.layout().pages.len();
            let pages = if n == 1 { tr("1 page").to_owned() } else { trf("{} pages", &[&n]) };
            let title = if s.title().trim().is_empty() { tr("Script with no name") } else { s.title() };
            let draft = s.side().title_page.draft.trim();
            let rest = if draft.is_empty() { pages } else { format!("{draft}, {pages}") };
            // the title gives way, the numbers do not
            let p = pal(ui);
            let g = line(ui, &rest, font(Face::Regular, 13.0), p.ink2, 240.0);
            let w = ui.available_width() - g.size().x - 12.0;
            ui.scope(|ui| {
                ui.set_max_width(w);
                sa_kit::text(ui, title)
            });
            sa_kit::note(ui, &rest);
        });
    }

    fn formats(&mut self, ui: &mut Ui, s: &mut Session, out: &mut Vec<Event>) {
        let mut send = None;
        egui::ScrollArea::vertical().id_salt("formats").auto_shrink(false).show(ui, |ui| {
            egui::Frame::new().inner_margin(egui::Margin::symmetric(24, 16)).show(ui, |ui| {
                ui.spacing_mut().item_spacing.y = 1.0;
                for f in READY {
                    if sa_kit::radio(ui, self.format == f, name(f), purpose(f)) {
                        self.format = f;
                        (self.waiting, self.error) = (None, None);
                    }
                }
                ui.add_space(10.0);
                sa_kit::hairline(ui);
                ui.add_space(10.0);
                sa_kit::strong(ui, tr("Send to"));
                ui.add_space(4.0);
                // the words stay on the column's edge, the ground of a row reaches past them
                let apps = SendTo::ALL.into_iter().filter(|a| READY.contains(&a.format()));
                let a = ui.available_rect_before_wrap();
                let size = vec2(a.width() + 16.0, SEND * apps.clone().count() as f32);
                part(ui, Rect::from_min_size(a.min - vec2(8.0, 0.0), size), |ui| {
                    ui.spacing_mut().item_spacing.y = 0.0;
                    for app in apps.filter(|a| send_row(ui, *a)) {
                        send = Some(app);
                    }
                });
            });
        });
        if let Some(app) = send {
            let to = self.path(app.format(), s);
            self.write(Waiting { job: ExportJob::new(app.format()), to, app: Some(app) }, false, s, out);
        }
    }

    fn options(&mut self, ui: &mut Ui, s: &Session) {
        ui.spacing_mut().item_spacing.y = 6.0;
        match self.format {
            Format::Pdf => {
                pair(ui, |ui| {
                    sa_kit::check(ui, &mut self.title_page, tr("Title page"));
                    sa_kit::check(ui, &mut self.scene_numbers, tr("Scene numbers"));
                });
                ui.horizontal(|ui| {
                    ui.set_min_height(26.0);
                    sa_kit::check(ui, &mut self.some_pages, tr("Only pages"));
                    if self.some_pages {
                        for (i, n) in [tr("First page"), tr("Last page")].into_iter().enumerate() {
                            if i == 1 {
                                sa_kit::note(ui, tr("to"));
                            }
                            Field::new(&mut self.pages[i]).name(n).width(48.0).show(ui);
                            self.pages[i].retain(|c| c.is_ascii_digit());
                        }
                        let n = s.layout().pages.len();
                        if page_range(&self.pages, n).is_none() {
                            sa_kit::note(ui, &trf("This script has pages 1 to {}.", &[&n]));
                        }
                    }
                });
                ui.horizontal(|ui| {
                    ui.set_min_height(26.0);
                    sa_kit::check(ui, &mut self.marked, tr("Watermark"));
                    if self.marked {
                        let f = Field::new(&mut self.watermark).name(tr("Watermark"));
                        f.hint(tr("A name on every page, such as ZUL")).show(ui);
                    }
                });
            }
            Format::Fdx => {
                pair(ui, |ui| {
                    sa_kit::check(ui, &mut self.title_page, tr("Title page"));
                    let n = self.checked.as_ref().map_or(0, |c| c.notes);
                    let t = if n == 0 { tr("Notes").to_owned() } else { trf("Notes ({})", &[&n]) };
                    sa_kit::check(ui, &mut self.notes, &t);
                    ui.end_row();
                    sa_kit::check(ui, &mut self.scene_colors, tr("Scene colors"));
                    if !s.scenes().is_empty() {
                        sa_kit::check(ui, &mut self.some_scenes, tr("Selected scenes only"));
                    }
                });
            }
            Format::Docx => {
                sa_kit::note(ui, tr("The whole script, with its title page."));
            }
            Format::Xlsx => {
                sa_kit::note(ui, tr("Lists made from the script, one sheet for each."));
            }
            Format::Fountain | Format::Txt => {
                if !s.scenes().is_empty() {
                    sa_kit::check(ui, &mut self.some_scenes, tr("Selected scenes only"));
                }
            }
        }
        if takes_scenes(self.format) && self.some_scenes && !s.scenes().is_empty() {
            self.pick_scenes(ui, s);
        }
    }

    fn pick_scenes(&mut self, ui: &mut Ui, s: &Session) {
        let n = s.scenes().len();
        let picked = s.scenes().iter().filter(|x| self.scenes.contains(&x.id)).count();
        ends(
            ui,
            |ui| sa_kit::note(ui, &trf("{} of {} scenes", &[&picked, &n])),
            |ui| {
                if sa_kit::link(ui, if picked == n { tr("None") } else { tr("All") }).clicked() {
                    self.scenes = if picked == n { HashSet::new() } else { s.scenes().iter().map(|x| x.id).collect() };
                }
            },
        );
        ui.spacing_mut().item_spacing.y = 0.0;
        let list = egui::ScrollArea::vertical().id_salt("scenes").max_height(132.0).auto_shrink([false, true]);
        list.show_rows(ui, 22.0, n, |ui, seen| {
            for x in &s.scenes()[seen] {
                let heading = &s.paras()[x.paras.start];
                let mut on = self.scenes.contains(&x.id);
                if sa_kit::check(ui, &mut on, &format!("{}  {}", x.number, heading.shown())) {
                    if on {
                        self.scenes.insert(x.id)
                    } else {
                        self.scenes.remove(&x.id)
                    };
                }
            }
        });
        ui.spacing_mut().item_spacing.y = 6.0;
    }

    fn format_check(&mut self, ui: &mut Ui, s: &mut Session, out: &mut Vec<Event>) {
        let Some(c) = &self.checked else { return };
        let missing = c.missing.as_ref().filter(|_| self.format == Format::Pdf);
        let groups: Vec<&Group> = missing.into_iter().chain(&c.groups).collect();
        ui.spacing_mut().item_spacing.y = 4.0;
        let count = groups.iter().map(|g| g.rows.len()).sum();
        counted(ui, tr("Format Check"), count);
        if groups.is_empty() {
            sa_kit::note(ui, tr("Nothing to fix."));
            return;
        }
        sa_kit::note(ui, tr("You can still export."));
        ui.add_space(4.0);
        ui.spacing_mut().item_spacing.y = 0.0;
        let mut show = None;
        for g in groups {
            if let [one] = &g.rows[..] {
                if problem(ui, tr(g.name), &one.detail, Some(one)) {
                    show = one.para;
                }
                continue;
            }
            let open = self.all_of == Some(g.name);
            let shown = if open { MOST } else { FEW };
            problem(ui, tr(g.name), &g.rows.len().to_string(), None);
            for x in g.rows.iter().take(shown) {
                if problem(ui, "", &x.detail, Some(x)) {
                    show = x.para;
                }
            }
            let more = g.rows.len().saturating_sub(shown);
            if more > 0 {
                ui.horizontal(|ui| {
                    ui.set_min_height(LINE);
                    ui.add_space(INDENT);
                    if open {
                        sa_kit::note(ui, &trf("and {} more", &[&more]));
                    } else if sa_kit::link(ui, &trf("Show all {}", &[&g.rows.len()])).clicked() {
                        self.all_of = Some(g.name);
                    }
                });
            }
            ui.add_space(6.0);
        }
        if let Some(i) = show.and_then(|id| s.index_of(id)) {
            s.place_cursor(Pos::new(i, 0), false);
            self.open = false;
            out.push(Event::Reveal);
        }
    }

    fn not_carried(&mut self, ui: &mut Ui, s: &Session) {
        let Some(job) = self.job(s) else { return };
        if self.left_out.as_ref().is_none_or(|l| l.0 != job || l.1 != s.revision()) {
            let rows = s.not_carried(&job);
            self.left_out = Some((job, s.revision(), rows));
        }
        let rows = self.left_out.as_ref().map_or(&[][..], |l| &l.2);
        if rows.is_empty() {
            return;
        }
        let p = pal(ui);
        ui.add_space(20.0);
        counted(ui, &trf("Not carried over to {}", &[&name(self.format)]), rows.len());
        for r in rows {
            ui.horizontal_top(|ui| {
                let w = 180.0;
                let g = line(ui, tr(r.what), font(Face::Regular, 13.0), p.ink, w - 8.0);
                let (rect, _) = ui.allocate_exact_size(vec2(w, 19.0), Sense::hover());
                ui.painter().galley(rect.min, g, p.ink);
                ui.spacing_mut().item_spacing.x = 0.0;
                sa_kit::paragraph(ui, &r.detail, 12.0, p.ink2);
            });
        }
        sa_kit::note(ui, tr("Everything stays in the .scriptai file."));
    }

    fn foot(&mut self, ui: &mut Ui, s: &mut Session, out: &mut Vec<Event>) {
        let p = pal(ui);
        let area = ui.max_rect();
        let layout = Layout::right_to_left(Align::Center);
        ui.allocate_ui_with_layout(area.size(), layout, |ui| {
            if let Some(w) = self.waiting.clone() {
                let other = free_name(&w.to);
                if sa_kit::primary(ui, tr("Keep both")) {
                    self.write(Waiting { to: other.clone(), ..w.clone() }, false, s, out);
                } else if Button::new(tr("Replace")).kind(Kind::Danger).show(ui).clicked() {
                    self.write(w.clone(), true, s, out);
                } else if sa_kit::quiet(ui, tr("Cancel")) {
                    self.waiting = None;
                }
                ui.with_layout(Layout::top_down(Align::Min), |ui| {
                    ui.spacing_mut().item_spacing.y = 2.0;
                    ui.add_space(12.0);
                    let file = |p: &Path| p.file_name().unwrap_or_default().to_string_lossy().into_owned();
                    sa_kit::strong(ui, &trf("“{}” is already there.", &[&file(&w.to)]));
                    sa_kit::note(ui, &trf("Keep both saves this one as “{}”.", &[&file(&other)]));
                });
                return;
            }
            let job = self.job(s);
            let label = trf("Export {}", &[&name(self.format)]);
            let go = Button::new(&label).kind(Kind::Primary).enabled(job.is_some()).show(ui).clicked();
            if sa_kit::quiet(ui, tr("Cancel")) {
                self.open = false;
            }
            let to = self.path(self.format, s);
            if let Some(job) = job.filter(|_| go) {
                self.write(Waiting { job, to: to.clone(), app: None }, false, s, out);
            }
            ui.add_space(8.0);
            ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                if let Some(e) = &self.error {
                    sa_kit::icon(ui, Icon::Warning, 13.0, p.problem);
                    let w = ui.available_width() - 70.0;
                    ui.allocate_ui(vec2(w, 40.0), |ui| {
                        ui.set_max_width(w);
                        sa_kit::paragraph(ui, e, 12.0, p.problem);
                    });
                } else {
                    let g = folder_line(ui, &to, ui.available_width() - 74.0);
                    let (r, _) = ui.allocate_exact_size(g.size(), Sense::hover());
                    ui.painter().galley(r.min, g, p.ink2);
                }
                if sa_kit::link(ui, tr("Change…")).clicked() {
                    out.push(Event::PickFolder);
                }
            });
        });
    }

    fn write(&mut self, w: Waiting, replace: bool, s: &Session, out: &mut Vec<Event>) {
        (self.waiting, self.error) = (None, None);
        match s.export(&w.job, &w.to, replace) {
            Ok(()) => {
                self.open = false;
                out.push(match w.app {
                    Some(a) => Event::SendTo(a, w.to),
                    None => Event::Written(w.to),
                });
            }
            Err(e) if e == "exists" => self.waiting = Some(w),
            Err(e) => self.error = Some(plain(&e)),
        }
    }
}

/// Two controls on one line, the second always at the same place.
fn pair(ui: &mut Ui, add: impl FnOnce(&mut Ui)) {
    egui::Grid::new(ui.next_auto_id()).min_col_width(200.0).spacing(vec2(0.0, 6.0)).show(ui, add);
}

/// A line with one thing at each end.
fn ends<L, R>(ui: &mut Ui, left: impl FnOnce(&mut Ui) -> L, right: impl FnOnce(&mut Ui) -> R) -> (L, R) {
    let size = vec2(ui.available_width(), LINE);
    ui.allocate_ui_with_layout(size, Layout::right_to_left(Align::Center), |ui| {
        let r = right(ui);
        (ui.with_layout(Layout::left_to_right(Align::Center), left).inner, r)
    })
    .inner
}

/// A heading with how many there are under it.
fn counted(ui: &mut Ui, name: &str, n: usize) {
    ui.horizontal(|ui| {
        sa_kit::strong(ui, name);
        if n > 0 {
            sa_kit::note(ui, &n.to_string());
        }
    });
}

/// A line of Format Check: a kind of problem, one problem of the kind above it, or both. True when Show was clicked.
fn problem(ui: &mut Ui, what: &str, detail: &str, row: Option<&Problem>) -> bool {
    let p = pal(ui);
    let page = row.filter(|x| x.page > 0).map(|x| trf("page {}", &[&x.page]));
    let words = |ui: &mut Ui| {
        ui.spacing_mut().item_spacing.x = 0.0;
        let (mark, _) = ui.allocate_exact_size(vec2(INDENT, LINE), Sense::hover());
        let room = ui.available_width() - 12.0;
        let a = line(ui, what, font(Face::Regular, 13.0), p.ink, room * 0.75);
        let gap = if what.is_empty() { 0.0 } else { 10.0 };
        let b = line(ui, detail, font(Face::Regular, 13.0), p.ink2, room - a.size().x - gap);
        let (rect, r) = ui.allocate_exact_size(vec2(a.size().x + gap + b.size().x, LINE), Sense::hover());
        let say = [what, detail, page.as_deref().unwrap_or("")].join(" ");
        r.widget_info(|| WidgetInfo::labeled(Role::Label, true, say.trim()));
        if !what.is_empty() {
            let at = Rect::from_center_size(pos2(mark.left() + 7.0, mark.center().y), vec2(14.0, 14.0));
            sa_kit::paint_icon(ui, Icon::Warning, at, 12.0, p.problem);
        }
        let y = rect.center().y;
        let x = rect.left() + a.size().x + gap;
        ui.painter().galley(pos2(rect.left(), y - a.size().y / 2.0), a, p.ink);
        ui.painter().galley(pos2(x, y - b.size().y / 2.0), b, p.ink2);
    };
    let place = |ui: &mut Ui| {
        let hit = row.is_some_and(|x| x.para.is_some()) && sa_kit::link(ui, tr("Show")).clicked();
        if let Some(t) = &page {
            // the numbers end on one edge, and are never cut
            let g = line(ui, t, font(Face::Regular, 12.0), p.ink2, 90.0);
            let (r, _) = ui.allocate_exact_size(vec2(g.size().x.max(56.0), LINE), Sense::hover());
            ui.painter().galley(pos2(r.right() - g.size().x, r.center().y - g.size().y / 2.0), g, p.ink2);
        }
        hit
    };
    ends(ui, words, place).1
}

/// True when clicked: writes the file and opens the app.
fn send_row(ui: &mut Ui, app: SendTo) -> bool {
    let id = ui.scope_id().with(("send", app));
    let what = match app {
        SendTo::PremiereAi => tr("Saves a text file and opens PremiereAI. There, press Import in the Script panel."),
        SendTo::GridAi => tr("Saves the breakdown, shot list and reports, and opens GridAI."),
        SendTo::WordAi => tr("Saves the script as a Word file and opens WordAI."),
        SendTo::AudioAi => tr("Saves a text file and opens AudioAI."),
    };
    let r = sa_kit::row(ui, id, SEND, false, |ui| {
        let p = pal(ui);
        let a = ui.max_rect();
        ui.expand_to_include_rect(a);
        let ext = line(ui, &format!(".{}", app.format().extension()), font(Face::Regular, 12.0), p.ink3, 60.0);
        let g = line(ui, app.name(), font(Face::Regular, 13.0), p.ink, a.width() - ext.size().x - 12.0);
        ui.painter().galley(pos2(a.left(), a.center().y - g.size().y / 2.0), g, p.ink);
        ui.painter().galley(pos2(a.right() - ext.size().x, a.center().y - ext.size().y / 2.0), ext, p.ink3);
    })
    .response;
    r.widget_info(|| WidgetInfo::labeled(Role::Button, true, trf("Send to {}", &[&app.name()])));
    sa_kit::tip(r, what, "").on_hover_cursor(egui::CursorIcon::PointingHand).clicked()
}

/// The path with "~", cut at the front so that the file's name stays.
fn folder_line(ui: &Ui, path: &Path, width: f32) -> std::sync::Arc<egui::Galley> {
    let p = pal(ui);
    let home = std::env::home_dir().filter(|h| !h.as_os_str().is_empty());
    let mut t = match home.and_then(|h| path.strip_prefix(h).ok().map(PathBuf::from)) {
        Some(r) if cfg!(windows) => r.display().to_string(),
        Some(r) => format!("~/{}", r.display()),
        None => path.display().to_string(),
    };
    let cut = std::path::MAIN_SEPARATOR;
    let f = font(Face::Regular, 12.0);
    loop {
        let g = line(ui, &t, f.clone(), p.ink2, f32::INFINITY);
        let rest = t.trim_start_matches('…').trim_start_matches(cut).split_once(cut).map(|x| x.1.to_owned());
        match rest {
            Some(r) if g.size().x > width => t = format!("…{cut}{r}"),
            _ => return line(ui, &t, f, p.ink2, width),
        }
    }
}

/// "2" and "5" typed are the pages 1..5. None when they make no sense for this script.
fn page_range(t: &[String; 2], count: usize) -> Option<std::ops::Range<usize>> {
    let (a, b) = (t[0].parse::<usize>().ok()?, t[1].parse::<usize>().ok()?);
    (a >= 1 && a <= b && b <= count).then(|| a - 1..b)
}

/// "name 2.pdf", or the next number that is free.
fn free_name(to: &Path) -> PathBuf {
    let stem = to.file_stem().unwrap_or_default().to_string_lossy();
    let ext = to.extension().unwrap_or_default().to_string_lossy();
    (2..).map(|n| to.with_file_name(format!("{stem} {n}.{ext}"))).find(|p| !p.exists()).unwrap_or_else(|| to.into())
}

/// macOS's errors in the writer's words.
fn plain(e: &str) -> String {
    let code = |n: u32| e.contains(&format!("(os error {n})"));
    if code(28) {
        tr("The disk is full. The script itself is safe.").into()
    } else if code(1) || code(13) || code(30) {
        tr("ScriptAI may not write in this folder. Choose another one.").into()
    } else if code(2) || code(20) || code(6) {
        tr("The folder is not there any more. Choose another one.").into()
    } else {
        trf("The file was not made. {}", &[&e])
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn folder(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("sa-export-{}-{name}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    #[test]
    fn a_file_is_never_replaced_without_asking() {
        let d = folder("ask");
        let s = Session::sample();
        let mut e = ExportSheet { format: Format::Txt, ..Default::default() };
        e.start(&s);
        e.set_folder(d.clone());
        let to = e.path(Format::Txt, &s);
        std::fs::write(&to, "mine").unwrap();
        let mut out = Vec::new();
        let w = Waiting { job: e.job(&s).unwrap(), to: to.clone(), app: None };
        e.write(w.clone(), false, &s, &mut out);
        assert!(e.waiting.is_some() && e.open && out.is_empty());
        assert_eq!(std::fs::read_to_string(&to).unwrap(), "mine");
        // keep both
        let other = free_name(&to);
        assert_eq!(other.file_name().unwrap().to_str(), Some("The Last Lamp 2.txt"));
        e.write(Waiting { to: other.clone(), ..w.clone() }, false, &s, &mut out);
        assert!(matches!(&out[..], [Event::Written(p)] if *p == other) && !e.open && e.waiting.is_none());
        assert_eq!(free_name(&to).file_name().unwrap().to_str(), Some("The Last Lamp 3.txt"));
        // replace
        e.write(w, true, &s, &mut out);
        assert!(std::fs::read_to_string(&to).unwrap().contains("Pak Man"));
        std::fs::remove_dir_all(d).unwrap();
    }

    #[test]
    fn every_listed_format_and_app_can_be_written() {
        let s = Session::sample();
        for f in READY {
            assert!(s.export_bytes(&ExportJob::new(f)).is_ok_and(|b| !b.is_empty()), "{f:?}");
        }
        assert!(SendTo::ALL.iter().all(|a| READY.contains(&a.format())));
    }

    #[test]
    fn what_goes_in_the_file() {
        let s = Session::sample();
        let mut e = ExportSheet { format: Format::Fdx, ..Default::default() };
        e.start(&s);
        e.some_scenes = true;
        // the scene with the cursor is ticked to begin with, and none at all is not a file
        assert_eq!(e.job(&s).unwrap().scenes, Some(vec![s.scenes()[0].id]));
        e.scenes.clear();
        assert!(e.job(&s).is_none());
        e.format = Format::Pdf;
        assert_eq!(e.job(&s).unwrap().scenes, None);
        e.some_pages = true;
        e.pages = ["2".into(), "1".into()];
        assert!(e.job(&s).is_none());
        let r = |a: &str, b: &str| page_range(&[a.into(), b.into()], 9);
        assert_eq!(
            (r("2", "5"), r("9", "9"), r("0", "2"), r("3", "10"), r("", "2")),
            (Some(1..5), Some(8..9), None, None, None)
        );
    }

    #[test]
    fn errors_in_plain_words() {
        assert!(plain("Permission denied (os error 13)").contains("Choose another"));
        assert!(plain("No space left on device (os error 28)").contains("full"));
        assert!(plain("odd").contains("odd"));
    }
}
