//! The talk: the four features while it is empty, then questions and answers, and what is going on now.

use crate::send::State;
use crate::view::{Act, INSET, PAD, behind, follow, jump, reaching, wrapped};
use crate::waiting::Waiting;
use crate::{Answer, Assistant, Event, Found, Place, Trouble, Turn, words};
use egui::text::LayoutJob;
use egui::{Align, CursorIcon, Id, Rect, Role, ScrollArea, Sense, Ui, WidgetInfo, pos2, vec2};
use sa_ai::{Feature, Problem};
use sa_kit::*;
use sa_model::{PaperColor, Pos, Selection, scene_at};
use sa_session::Session;
use std::time::Duration;

impl Assistant {
    /// `column`: the width of the words. What the space has more is for the scroll bar.
    pub(crate) fn talk(
        &mut self,
        ui: &mut Ui,
        column: f32,
        s: &mut Session,
        out: &mut Vec<Event>,
        act: &mut Option<Act>,
    ) {
        let area = ScrollArea::vertical().id_salt("talk").auto_shrink(false).min_scrolled_height(0.0);
        area.show(ui, |ui| {
            ui.set_max_width(column);
            // what lies behind a row reaches into the margin
            ui.set_clip_rect(ui.clip_rect().expand2(vec2(PAD, 0.0)));
            ui.spacing_mut().item_spacing.y = 4.0;
            ui.add_space(4.0);
            let now = self.busy() || self.trouble.is_some();
            if self.turns.is_empty() && !now {
                self.features(ui, s);
                return;
            }
            let to_answer = std::mem::take(&mut self.view.to_answer);
            let count = self.turns.len();
            for (i, t) in self.turns.iter_mut().enumerate() {
                if i > 0 {
                    between(ui);
                }
                let top = ui.cursor().min;
                let room = Rect::from_min_size(top, t.size);
                let seen = ui.is_rect_visible(room) || t.size == egui::Vec2::ZERO;
                t.size = ui.scope(|ui| turn(ui, i, t, seen, &self.waiting, s, out)).response.rect.size();
                if to_answer && i + 1 == count {
                    let first = Rect::from_min_size(top - vec2(0.0, 4.0), vec2(1.0, 1.0));
                    ui.scroll_to_rect(first, Some(Align::TOP));
                }
            }
            if now {
                if count > 0 {
                    between(ui);
                }
                self.now(ui, s, act);
            }
            ui.add_space(12.0);
            if std::mem::take(&mut self.view.to_end) {
                ui.scroll_to_cursor(Some(Align::BOTTOM));
            }
        });
    }

    fn features(&mut self, ui: &mut Ui, s: &Session) {
        self.view.to_end = false;
        let p = pal(ui);
        ui.add_space(4.0);
        paragraph(ui, tr("Pick one, or type below."), 13.0, p.ink2);
        ui.add_space(8.0);
        for (f, detail) in [
            (Feature::Continue, tr("Writes on, up to half a page")),
            (Feature::Rewrite, tr("Up to 3 new wordings for your text")),
            (Feature::CleanUp, tr("Gives raw text its Elements")),
            (Feature::Ask, tr("Answers with the lines that prove it")),
        ] {
            let on = self.feature == Some(f);
            let detail = match on.then(|| self.target(s)) {
                Some(t) if !t.is_empty() => t,
                _ => detail.to_owned(),
            };
            let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), 44.0), Sense::hover());
            let r = ui.interact(rect, Id::unique(("assistant-feature", f)), Sense::click());
            let name = words::feature(f);
            r.widget_info(|| WidgetInfo::selected(Role::RadioButton, true, on, format!("{name}. {detail}")));
            behind(ui, &r, rect, on, r.hovered());
            let a = line(ui, name, font(Face::Medium, 13.0), p.ink, rect.width());
            let b = line(ui, &detail, font(Face::Regular, 12.0), p.ink2, rect.width());
            ui.painter().galley(pos2(rect.left(), rect.top() + 5.0), a, p.ink);
            ui.painter().galley(pos2(rect.left(), rect.top() + 23.0), b, p.ink2);
            if r.clicked() {
                match on {
                    true => self.feature = None,
                    false => self.choose(f),
                }
            }
        }
    }

    /// The question that is on its way, or what stopped it.
    fn now(&mut self, ui: &mut Ui, s: &Session, act: &mut Option<Act>) {
        let p = pal(ui);
        let can_send = self.trouble.is_some() && self.can_send(s);
        match &self.state {
            State::Working(w) => {
                you(ui, w.sent.feature, &w.sent.message, &w.sent.what);
                ui.add_space(8.0);
                let since = w.since.elapsed();
                let status = if w.status.is_empty() { tr("Starting") } else { tr(w.status) };
                match words::elapsed(since.as_secs()) {
                    e if e.is_empty() => text(ui, status),
                    e => text(ui, &format!("{status}, {e}")),
                };
                paragraph(ui, &w.sent.line(&w.built, s), 12.0, p.ink2);
                // only the seconds move
                let next = 1_005 - since.subsec_millis() as u64;
                ui.ctx().request_repaint_after(Duration::from_millis(next));
            }
            State::Asks(a) => {
                you(ui, a.sent.feature, &a.sent.message, &a.sent.what);
                ui.add_space(12.0);
                let numbers = a.numbers(s);
                let which = words::scenes(&numbers);
                wrapped(ui, &trf("{} asks to read {}.", &[&a.sent.brain.name(), &which]), Face::Semibold, p.ink);
                if !a.why.is_empty() {
                    paragraph(ui, &a.why, 13.0, p.ink);
                }
                let t = match numbers.len() {
                    1 => trf("{} has not been sent.", &[&which]),
                    _ => trf("{} have not been sent.", &[&which]),
                };
                paragraph(ui, &t, 12.0, p.ink2);
                if let Some(n) = a.big {
                    let t = trf("With it, this is a lot of text: about {} tokens.", &[&words::tokens(n)]);
                    paragraph(ui, &t, 12.0, p.ink);
                }
                ui.add_space(4.0);
                ui.horizontal(|ui| {
                    if Button::new(tr("Allow")).kind(Kind::Ai).show(ui).clicked() {
                        *act = Some(Act::Answer(true));
                    }
                    if Button::new(tr("No")).tip(tr("Go on without it"), "").show(ui).clicked() {
                        *act = Some(Act::Answer(false));
                    }
                });
            }
            State::Idle | State::Big(_) => {
                if let Some(t) = &self.trouble {
                    trouble(ui, t, can_send, act);
                }
            }
        }
    }
}

// ---- a question and its answer ---------------------------------------------------------------------------------------

fn between(ui: &mut Ui) {
    ui.add_space(12.0);
    hairline(ui);
    ui.add_space(12.0);
}

/// The writer's side of a question.
fn you(ui: &mut Ui, f: Feature, message: &str, what: &str) {
    section(ui, tr("You"));
    let t = match (f, message.is_empty()) {
        (Feature::Ask, _) => message.to_owned(),
        (_, true) => words::feature(f).to_owned(),
        (_, false) => format!("{}: {message}", words::feature(f)),
    };
    paragraph(ui, &t, 13.0, pal(ui).ink);
    if !what.is_empty() {
        note(ui, what);
    }
}

/// `seen`: it is in view. Where its lines are now is only worked out then.
fn turn(ui: &mut Ui, n: usize, t: &mut Turn, seen: bool, w: &Waiting, s: &mut Session, out: &mut Vec<Event>) {
    let p = pal(ui);
    you(ui, t.feature, &t.message, &t.what);
    ui.add_space(8.0);
    let name = line(ui, t.brain.name(), font(Face::Medium, 12.0), p.ai, ui.available_width());
    let (rect, r) = ui.allocate_exact_size(name.size(), Sense::hover());
    ui.painter().galley(rect.min, name, p.ai);
    r.widget_info(|| WidgetInfo::labeled(Role::Label, true, t.brain.name()));
    match &mut t.answer {
        Answer::Words { text, places, found } => {
            paragraph(ui, text, 13.0, p.ink);
            if found.1.len() != places.len() || (seen && found.0 != s.revision()) {
                *found = (s.revision(), places.iter().map(|x| find(s, x)).collect());
            }
            if !places.is_empty() {
                ui.add_space(4.0);
            }
            for (i, (place, f)) in places.iter().zip(&found.1).enumerate() {
                if evidence(ui, Id::unique(("evidence", n, i)), place, f)
                    && let Some(para) = f.index.filter(|i| *i < s.paras().len())
                {
                    s.select(quoted(s, para, &place.quote));
                    out.push(Event::Reveal);
                }
            }
            ui.add_space(2.0);
            reaching(ui, INSET, 0.0, |ui| {
                ui.spacing_mut().item_spacing.x = 0.0;
                let copy = Button::new(tr("Copy")).kind(Kind::Quiet).show(ui);
                follow(&copy);
                if copy.clicked() {
                    ui.ctx().copy_text(copied(text, places, &found.1));
                }
                let made = t.note.is_some_and(|(para, id)| {
                    s.project().find(para).is_some_and(|p| p.marks.iter().any(|m| m.id == id))
                });
                let label = if made { tr("Note added") } else { tr("Make a Note") };
                let b = Button::new(label).kind(Kind::Quiet).enabled(!made && !s.is_read_only()).show(ui);
                follow(&b);
                if b.clicked() {
                    t.note = Some(pin(s, text, places));
                }
            });
        }
        Answer::Left { count, job } => {
            let mut left = w.on_page.iter().filter(|x| x.job == *job);
            let first = left.next().map(|x| x.para);
            let still = first.map_or(0, |_| 1 + left.count());
            let t = match (*count, still) {
                (1, 1) => tr("1 suggestion is on the page. Nothing changes until you accept it.").to_owned(),
                (n, k) if n == k => {
                    trf("{} suggestions are on the page. Nothing changes until you accept them.", &[&n])
                }
                (1, _) => tr("It left 1 suggestion. It is not waiting any more.").to_owned(),
                (n, 0) => trf("It left {} suggestions. None is waiting any more.", &[&n]),
                (n, k) => trf("{} of {} suggestions are still on the page.", &[&k, &n]),
            };
            paragraph(ui, &t, 13.0, p.ink);
            if let Some(i) = first {
                let r = link(ui, tr("Show"));
                follow(&r);
                if r.clicked() {
                    jump(s, i, out);
                }
            }
        }
        Answer::Nothing => {
            let adds = t.feature == Feature::Continue;
            let t = if adds { tr("It had nothing to add.") } else { tr("It found nothing to change.") };
            paragraph(ui, t, 13.0, p.ink);
        }
    }
    ui.add_space(4.0);
    folded(ui, &t.sent, &mut t.sent_open);
}

/// The answer as a note on the first line that proves it, or at the cursor.
fn pin(s: &mut Session, text: &str, places: &[Place]) -> (sa_model::Id, sa_model::Id) {
    let page_first = places.iter().filter(|x| !x.summary).chain(places);
    let at = page_first.into_iter().find_map(|x| Some(quoted(s, s.index_of(x.para?)?, &x.quote)));
    let i = at.map_or(s.cursor().para, |x| x.head.para);
    let whole = (0, s.paras()[i].text.len());
    let (a, b) = at.filter(|x| !x.is_empty()).map_or(whole, |x| (x.start().at, x.end().at));
    let para = s.paras()[i].id;
    (para, s.add_note_at(para, a, b, text, PaperColor::Green))
}

/// "Sent: …" in one line; a click opens the rest.
fn folded(ui: &mut Ui, t: &str, open: &mut bool) {
    let p = pal(ui);
    let mut job = LayoutJob::simple(t.to_owned(), font(Face::Regular, 11.0), p.ink3, ui.available_width());
    job.wrap.max_rows = if *open { usize::MAX } else { 1 };
    let g = ui.fonts_mut(|f| f.layout_job(job));
    let more = *open || g.elided;
    let (rect, r) = ui.allocate_exact_size(g.size(), if more { Sense::click() } else { Sense::hover() });
    r.widget_info(|| WidgetInfo::labeled(if more { Role::Button } else { Role::Label }, true, t));
    follow(&r);
    let c = if more && (r.hovered() || r.has_focus()) { p.ink } else { p.ink3 };
    ui.painter().galley_with_override_text_color(rect.min, g, c);
    if r.clicked() {
        *open = !*open;
    }
    if more {
        r.on_hover_cursor(CursorIcon::PointingHand);
    }
}

/// Where a place is now, and who says it.
fn find(s: &Session, place: &Place) -> Found {
    let quote = match place.quote.is_empty() {
        true => String::new(),
        false => format!("“{}”", place.quote),
    };
    let Some(i) = place.para.and_then(|id| s.index_of(id)) else {
        return Found { label: trf("Scene {}, no longer there", &[&place.scene]), quote, index: None };
    };
    let page = &s.layout().pages[s.layout().page_of(i)].label;
    let label = match scene_at(s.scenes(), i).map(|x| &s.scenes()[x].number) {
        Some(n) if place.summary => trf("Scene {}, summary", &[n]),
        Some(n) => trf("Scene {}, page {}", &[n, page]),
        None => trf("Page {}", &[page]),
    };
    let quote = match words::speaker(s, i) {
        Some(who) => format!("{who}: {quote}"),
        None => quote,
    };
    Found { label, quote, index: Some(i) }
}

/// The quote inside its paragraph, or just the start of it. The AI may write other quote marks or capitals.
pub(crate) fn quoted(s: &Session, para: usize, quote: &str) -> Selection {
    let same = |a: char, b: char| {
        let f = |c| match c {
            '’' | '‘' => '\'',
            '“' | '”' => '"',
            c => c,
        };
        f(a) == f(b) || a.to_lowercase().eq(b.to_lowercase())
    };
    let (text, q) = (&s.paras()[para].text, quote.trim());
    let ends = |from: usize| {
        let mut left = text[from..].chars();
        q.chars().all(|c| left.next().is_some_and(|x| same(x, c))).then(|| text.len() - left.as_str().len())
    };
    let hit = text.char_indices().find_map(|(i, _)| Some((i, ends(i)?))).filter(|_| !q.is_empty());
    match hit {
        Some((a, b)) => Selection { anchor: Pos::new(para, a), head: Pos::new(para, b) },
        None => Selection::at(Pos::new(para, 0)),
    }
}

fn copied(text: &str, places: &[Place], found: &[Found]) -> String {
    let mut t = text.to_owned();
    for (_, f) in places.iter().zip(found) {
        t.push_str(&format!("\n{}", f.label));
        if !f.quote.is_empty() {
            t.push_str(&format!(". {}", f.quote));
        }
    }
    t
}

/// "Scene 2, page 7" and the line itself. True when it was clicked.
fn evidence(ui: &mut Ui, id: Id, place: &Place, f: &Found) -> bool {
    let p = pal(ui);
    let w = ui.available_width();
    let on = f.index.is_some();
    let head = line(ui, &f.label, font(Face::Medium, 12.0), if on { p.app } else { p.ink3 }, w);
    let c = if on { p.ink } else { p.ink2 };
    let mut job = LayoutJob::simple(f.quote.clone(), script(12.0), c, w);
    job.wrap.max_rows = 4;
    let quote = (!place.quote.is_empty()).then(|| ui.fonts_mut(|f| f.layout_job(job)));
    let h = 4.0 + head.size().y + quote.as_ref().map_or(0.0, |q| 2.0 + q.size().y) + 5.0;
    let (rect, _) = ui.allocate_exact_size(vec2(w, h), Sense::hover());
    let r = ui.interact(rect, id, if on { Sense::click() } else { Sense::hover() });
    r.widget_info(|| WidgetInfo::labeled(Role::Link, on, format!("{}. {}", f.label, f.quote)));
    behind(ui, &r, rect, false, on && r.hovered());
    let y = rect.top() + 4.0;
    let below = y + head.size().y + 2.0;
    ui.painter().galley(pos2(rect.left(), y), head, p.app);
    if let Some(q) = quote {
        ui.painter().galley(pos2(rect.left(), below), q, c);
    }
    r.on_hover_cursor(if on { CursorIcon::PointingHand } else { CursorIcon::Default }).clicked()
}

// ---- what stopped it -------------------------------------------------------------------------------------------------

fn trouble(ui: &mut Ui, t: &Trouble, can_send: bool, act: &mut Option<Act>) {
    let p = pal(ui);
    let kept = tr("Your message is kept below.");
    let (title, body) = match &t.problem {
        Problem::Offline => (tr("No internet").to_owned(), format!("{} {kept}", tr("You can still write."))),
        Problem::NotInstalled(b) => (
            trf("{} is not on this Mac", &[&b.name()]),
            trf(
                "ScriptAI uses your own {} plan through its program, {}. Install it, sign in, then try again.",
                &[&b.name(), &words::install(*b).0],
            ),
        ),
        Problem::SignedOut(b) if t.signing_in => {
            (trf("Signing in to {}", &[&b.name()]), tr("Finish in your browser, then try again.").to_owned())
        }
        Problem::SignedOut(b) => {
            (trf("Not signed in to {}", &[&b.name()]), format!("{} {kept}", tr("Signing in opens your browser.")))
        }
        Problem::Quota { brain, opens } => (
            trf("{}'s limit is used up", &[&brain.name()]),
            match opens {
                // "02:30" or "26 Dec 02:30"
                Some(at) => trf("Opens again: {}. Your suggestions stay. {}", &[at, &kept]),
                None => trf("It opens again later. Your suggestions stay. {}", &[&kept]),
            },
        ),
        Problem::TimedOut => (tr("It took too long").to_owned(), format!("{} {kept}", tr("Stopped after 10 minutes."))),
        Problem::BadAnswer => {
            (tr("The answer could not be used").to_owned(), format!("{} {kept}", tr("Nothing was changed.")))
        }
        Problem::Other(why) => (tr("It did not work").to_owned(), format!("{why} {kept}")),
        Problem::Cancelled => (tr("Cancelled").to_owned(), kept.to_owned()),
    };
    wrapped(ui, &title, Face::Semibold, if t.signing_in { p.ink } else { p.problem });
    paragraph(ui, &body, 13.0, p.ink);
    ui.add_space(4.0);
    ui.horizontal_wrapped(|ui| {
        let more = match &t.problem {
            Problem::SignedOut(b) if !t.signing_in => button(ui, tr("Sign in")).then_some(Act::SignIn(*b)),
            Problem::Quota { brain, .. } => {
                button(ui, &trf("Switch to {}", &[&brain.other().name()])).then_some(Act::Switch)
            }
            Problem::NotInstalled(b) => {
                let (program, page) = words::install(*b);
                let r = Button::new(&trf("Get {}", &[&program])).tip(tr("Opens in your browser"), "").show(ui);
                if r.clicked() {
                    ui.ctx().open_url(egui::OpenUrl::new_tab(page));
                }
                None
            }
            _ => None,
        };
        let again = Button::new(tr("Try again")).enabled(can_send).show(ui).clicked();
        *act = more.or(again.then_some(Act::Send)).or(act.take());
    });
}
