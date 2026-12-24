//! The AI requests of these screens, one at a time. Everything that leaves the Mac goes through [`Ai::send`], and
//! what comes back waits here (Character Voice: on the page) until the writer keeps it.

use crate::parts::{self, Now, now, popover};
use egui::{Context, Id as Slot, Key, Ui, pos2, vec2};
use sa_ai::{ASK_ABOVE, Brain, Event, Feature, Problem, Reply, Runner, Running, tidy};
use sa_kit::{Button, Field, Kind, button, note, pal, paragraph, tr, trf};
use sa_model::{Element, Id, MarkKind, Pos, Selection, Shot, TagCategory, eq_ignore_case, scene_at};
use sa_session::{Asked, Built, Session, build_request, take_reply};
use std::ops::Range;
use std::sync::mpsc::TryRecvError;
use std::time::{Duration, Instant};

const IDEA: &str = "plan-idea";
/// How long "is the program on this Mac" is believed.
const LOOK_AGAIN: Duration = Duration::from_secs(30);

#[derive(Clone, Debug, PartialEq)]
pub enum Job {
    /// An idea and the length of the story, in the writer's words.
    Cards {
        idea: String,
        length: String,
    },
    /// A scene.
    Tags(Id),
    Shots(Id),
    /// A Dialogue paragraph.
    Voice(Id),
}

impl Job {
    pub fn feature(&self) -> Feature {
        match self {
            Job::Cards { .. } => Feature::IdeaToCards,
            Job::Tags(_) => Feature::Breakdown,
            Job::Shots(_) => Feature::ShotList,
            Job::Voice(_) => Feature::Voice,
        }
    }
}

pub fn feature_name(f: Feature) -> &'static str {
    match f {
        Feature::IdeaToCards => tr("Idea to Cards"),
        Feature::Breakdown => tr("Auto Breakdown"),
        Feature::ShotList => tr("Suggest shots"),
        _ => tr("Character Voice"),
    }
}

/// A card that waits.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MaybeCard {
    pub title: String,
    pub text: String,
    pub keep: bool,
}

/// Words that may be needed for the shoot. They are looked up again in the paragraph each time, so typing before
/// them does no harm.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MaybeTag {
    pub id: u64,
    pub para: Id,
    pub start: usize,
    pub words: String,
    pub category: TagCategory,
}

impl MaybeTag {
    /// Where the words are now. None when they are gone or have a tag already.
    pub fn find(&self, s: &Session) -> Option<(usize, Range<usize>)> {
        let i = s.index_of(self.para)?;
        let p = &s.paras()[i];
        let near = |at: &usize| at.abs_diff(self.start);
        let at = places(&p.text, &self.words).into_iter().min_by_key(near)?;
        let range = at..at + self.words.len();
        let taken = |m: &sa_model::Mark| {
            matches!(m.kind, MarkKind::Tag { sure: true, .. }) && m.start < range.end && range.start < m.end
        };
        (!p.marks.iter().any(taken)).then_some((i, range))
    }
}

/// Where words stand in a text: as whole words, or inside others when there are none of those.
fn places(text: &str, words: &str) -> Vec<usize> {
    let all: Vec<usize> = text.match_indices(words).map(|m| m.0).collect();
    let edge = |c: Option<char>| !c.is_some_and(char::is_alphanumeric);
    let whole = |at: &usize| edge(text[..*at].chars().next_back()) && edge(text[at + words.len()..].chars().next());
    let good: Vec<usize> = all.iter().copied().filter(whole).collect();
    if good.is_empty() { all } else { good }
}

#[derive(Clone, Debug, PartialEq)]
pub struct MaybeShot {
    pub id: u64,
    pub shot: Shot,
}

struct Work {
    job: Job,
    built: Built,
    running: Running,
    since: Instant,
    status: &'static str,
}

struct Trouble {
    job: Job,
    problem: Problem,
    /// The sign-in page was opened.
    signing_in: bool,
}

/// What a request would send, worked out once for a state of the script.
struct Look {
    job: Job,
    now: Now,
    /// In words, and tokens. None: nothing to work on.
    reads: Option<(String, usize)>,
}

/// Runs these screens' AI requests, one at a time.
pub struct Ai {
    pub brain: Brain,
    runner: Runner,
    /// The project all of the below belongs to.
    uid: String,
    here: Option<(Instant, bool)>,
    work: Option<Work>,
    trouble: Option<Trouble>,
    look: Option<Look>,
    /// The popover that asks before it sends.
    open: Option<Feature>,
    /// It just opened: its field gets the keyboard.
    fresh: bool,
    /// The request gave nothing, or something to know.
    said: Option<(Feature, String)>,
    next: u64,
    pub(crate) idea: String,
    pub(crate) length: String,
    pub(crate) cards: Vec<MaybeCard>,
    pub(crate) tags: Vec<MaybeTag>,
    pub(crate) shots: Vec<MaybeShot>,
}

impl Ai {
    pub fn new(runner: Runner, brain: Brain) -> Self {
        Ai {
            brain,
            runner,
            uid: String::new(),
            here: None,
            work: None,
            trouble: None,
            look: None,
            open: None,
            fresh: false,
            said: None,
            next: 1,
            idea: String::new(),
            length: String::new(),
            cards: Vec::new(),
            tags: Vec::new(),
            shots: Vec::new(),
        }
    }

    /// Collect finished work. Call every frame, whatever screen is open.
    pub fn tick(&mut self, s: &mut Session, ctx: &Context) {
        if self.uid != s.project().uid {
            // nothing of one script may be shown in another
            let (runner, brain) = (self.runner.clone(), self.brain);
            *self = Ai { uid: s.project().uid.clone(), here: self.here, ..Ai::new(runner, brain) };
        }
        if s.is_private() {
            (self.work, self.open, self.trouble) = (None, None, None);
        }
        while let Some(w) = &mut self.work {
            let end = match w.running.events.try_recv() {
                Ok(Event::Status(t)) => {
                    w.status = t;
                    continue;
                }
                Err(TryRecvError::Empty) => {
                    // the seconds beside "Claude is reading"
                    ctx.request_repaint_after(Duration::from_secs(1));
                    return;
                }
                Ok(Event::Done(r)) => Ok(r),
                Ok(Event::Failed(p)) => Err(p),
                Err(TryRecvError::Disconnected) => Err(Problem::BadAnswer),
            };
            let Some(Work { job, built, .. }) = self.work.take() else { return };
            match end {
                Err(Problem::Cancelled) => {}
                Err(problem) => self.failed(job, problem),
                Ok(r) => self.answered(job, &built, r, s),
            }
        }
    }

    /// A request is running.
    pub fn is_working(&self) -> bool {
        self.work.is_some()
    }

    #[cfg(test)]
    pub fn has_trouble(&self) -> bool {
        self.trouble.is_some()
    }

    fn failed(&mut self, job: Job, problem: Problem) {
        let f = job.feature();
        self.trouble = Some(Trouble { job, problem, signing_in: false });
        self.open = (f != Feature::Voice).then_some(f);
    }

    /// Buttons that ask the AI are shown: the script is not Private and there is a program to ask.
    pub(crate) fn offers(&mut self, s: &Session) -> bool {
        if s.is_private() || s.is_read_only() {
            return false;
        }
        match self.here {
            Some((at, yes)) if at.elapsed() < LOOK_AGAIN => yes,
            _ => {
                let yes = [Brain::Claude, Brain::ChatGpt].into_iter().any(|b| self.runner.installed(b));
                self.here = Some((Instant::now(), yes));
                yes
            }
        }
    }

    // ---- the request ---------------------------------------------------------------------------------------------

    /// The request for a job, and in words what is in it. No more goes than the screen needs.
    fn build(s: &mut Session, job: &Job) -> Option<(Built, String)> {
        let (place, instruction) = match job {
            Job::Cards { idea, length } => {
                let (idea, length) = (idea.trim(), length.trim());
                let long = if length.is_empty() { String::new() } else { format!("\nLength of the story: {length}") };
                (None, if idea.is_empty() { String::new() } else { format!("{idea}{long}") })
            }
            Job::Tags(id) | Job::Shots(id) | Job::Voice(id) => (Some(s.index_of(*id)?), String::new()),
        };
        let asked = Asked {
            feature: job.feature(),
            instruction,
            read_all: false,
            allowed: Vec::new(),
            refused: Vec::new(),
            history: Vec::new(),
        };
        // built for the place it is about, wherever the cursor is
        let then = s.selection();
        if let Some(i) = place {
            s.select(Selection::at(Pos::new(i, 0)));
        }
        let built = build_request(s, &asked);
        if s.selection() != then {
            s.select(then);
        }
        let mut b = built?;
        let r = &mut b.request;
        r.summaries.clear();
        let number = r.scenes.first().map(|x| x.number.clone()).unwrap_or_default();
        let words = match job {
            Job::Cards { .. } => tr("only what you type here").to_owned(),
            Job::Tags(_) => {
                let targets = r.targets.clone();
                r.scenes.iter_mut().for_each(|x| x.pieces.retain(|p| targets.contains(&p.key)));
                trf("the heading and Action of Scene {}", &[&number])
            }
            Job::Shots(id) => {
                let i = place.and_then(|i| scene_at(s.scenes(), i))?;
                let mut names: Vec<String> = Vec::new();
                for (_, _, item) in s.tags(s.scenes()[i].paras.clone()) {
                    let name = s.side().items.iter().find(|x| x.id == item).map(|x| tidy(&x.name));
                    names.extend(name.filter(|n| !names.contains(n)));
                }
                let shots: Vec<String> = s
                    .side()
                    .shots
                    .iter()
                    .filter(|x| x.scene == *id)
                    .map(|x| tidy(&[&x.size, &x.angle, &x.movement, &x.content].map(|t| t.trim()).join(", ")))
                    .collect();
                let mut words = vec![trf("Scene {}", &[&number])];
                if !names.is_empty() {
                    r.extra.push(("Items the production has listed for this scene".into(), names.join(", ")));
                    words.push(tr("its items").into());
                }
                if !shots.is_empty() {
                    r.extra.push(("Shots already on the list: suggest only what is missing".into(), shots.join("\n")));
                    words.push(tr("its shots so far").into());
                }
                words.join(", ")
            }
            Job::Voice(_) => {
                let targets = r.targets.clone();
                for x in &mut r.scenes {
                    x.pieces.retain(|p| targets.contains(&p.key));
                    x.heading.clear();
                }
                // without a profile there is no voice to learn
                let (_, book) = r.extra.first().filter(|x| !x.1.trim().is_empty())?;
                let ticked = book.lines().filter(|l| l.starts_with("Says: ")).count();
                let who = b.reads.characters.first().cloned().unwrap_or_default();
                match ticked {
                    0 => trf("this line and {}'s profile", &[&who]),
                    1 => trf("this line, {}'s profile and the ticked line", &[&who]),
                    n => trf("this line, {}'s profile and the {} ticked lines", &[&who, &n]),
                }
            }
        };
        b.reads.summaries = false;
        b.reads.tokens = sa_ai::tokens(&b.request);
        Some((b, words))
    }

    fn look(&mut self, s: &mut Session, job: &Job) -> Option<(String, usize)> {
        let at = now(s);
        if self.look.as_ref().is_none_or(|l| l.now != at || l.job != *job) {
            let reads = Ai::build(s, job).map(|(b, words)| (words, b.reads.tokens));
            self.look = Some(Look { job: job.clone(), now: at, reads });
        }
        self.look.as_ref().and_then(|l| l.reads.clone())
    }

    /// The only place where text leaves. False when there is nothing to send or something is running.
    pub(crate) fn send(&mut self, s: &mut Session, ctx: &Context, job: Job) -> bool {
        if self.work.is_some() || s.is_private() || s.is_read_only() {
            return false;
        }
        let Some((built, _)) = Ai::build(s, &job) else { return false };
        (self.trouble, self.open, self.said) = (None, None, None);
        self.uid.clone_from(&s.project().uid);
        let wake = ctx.clone();
        let running = self.runner.ask(self.brain, built.request.clone(), move || wake.request_repaint());
        self.work = Some(Work { job, built, running, since: Instant::now(), status: "" });
        true
    }

    fn id(&mut self) -> u64 {
        self.next += 1;
        self.next
    }

    fn answered(&mut self, job: Job, built: &Built, r: Reply, s: &mut Session) {
        let f = job.feature();
        let nothing = match (job, r) {
            (Job::Cards { .. }, Reply::Cards(list)) => {
                (self.idea, self.length) = (String::new(), String::new());
                self.cards.extend(list.into_iter().map(|(title, text)| MaybeCard { title, text, keep: false }));
                None
            }
            (Job::Tags(_), Reply::Tags(list)) => {
                let before = self.tags.len();
                for (key, words, category) in list {
                    let Some((para, _)) = built.keys.get(&key).copied() else { continue };
                    let Some(category) = TagCategory::ALL.into_iter().find(|c| eq_ignore_case(c.name(), &category))
                    else {
                        continue;
                    };
                    self.wait_tag(s, para, words, category);
                }
                (self.tags.len() == before).then(|| tr("Nothing new to tag in this scene."))
            }
            (Job::Shots(scene), Reply::Shots(list)) if s.index_of(scene).is_some() => {
                for [size, angle, movement, content, items] in list {
                    let shot = Shot { id: Id::NONE, scene, size, angle, movement, content, items, from_ai: true };
                    let id = self.id();
                    self.shots.push(MaybeShot { id, shot });
                }
                None
            }
            (Job::Voice(_), r @ Reply::Rewrites(_)) => {
                (take_reply(s, built, self.brain, &r) == 0).then(|| tr("It had no better wording for this line."))
            }
            // the scene went while the AI was reading it
            (Job::Shots(_), Reply::Shots(_)) => Some(tr("That scene is no longer in the script.")),
            (job, _) => {
                self.failed(job, Problem::BadAnswer);
                None
            }
        };
        self.said = nothing.map(|t| (f, t.to_owned()));
    }

    /// The same words twice mean the next place in the paragraph.
    fn wait_tag(&mut self, s: &Session, para: Id, words: String, category: TagCategory) {
        let Some(i) = s.index_of(para) else { return };
        let used = |at: usize, t: &[MaybeTag]| {
            t.iter().any(|o| o.para == para && o.start < at + words.len() && at < o.start + o.words.len())
        };
        for start in places(&s.paras()[i].text, &words) {
            if used(start, &self.tags) {
                continue;
            }
            let t = MaybeTag { id: self.next + 1, para, start, words: words.clone(), category };
            if t.find(s).is_some_and(|f| f.1.start == start) {
                self.id();
                self.tags.push(t);
                return;
            }
        }
    }

    // ---- what waits ----------------------------------------------------------------------------------------------

    /// The tags that wait in a scene, and where. Those whose words are gone are left out.
    pub(crate) fn tags_in(&self, s: &Session, paras: &Range<usize>) -> Vec<(MaybeTag, usize, Range<usize>)> {
        let here = |t: &MaybeTag| t.find(s).filter(|f| paras.contains(&f.0)).map(|f| (t.clone(), f.0, f.1));
        self.tags.iter().filter_map(here).collect()
    }

    /// Confirm: these go on the list, in one Undo step.
    pub(crate) fn confirm_tags(&mut self, s: &mut Session, ids: &[u64]) -> usize {
        let mine: Vec<_> = self.tags.iter().filter(|t| ids.contains(&t.id)).cloned().collect();
        let list: Vec<_> = mine.iter().filter_map(|t| t.find(s).map(|f| (t.para, f.1, t.category))).collect();
        self.discard_tags(ids);
        s.add_tags(&list).len()
    }

    pub(crate) fn discard_tags(&mut self, ids: &[u64]) {
        self.tags.retain(|t| !ids.contains(&t.id));
    }

    /// These join the Shot List, after its other shots and in one Undo step.
    pub(crate) fn keep_shots(&mut self, s: &mut Session, ids: &[u64]) -> usize {
        let (mine, rest) = std::mem::take(&mut self.shots).into_iter().partition(|x| ids.contains(&x.id));
        self.shots = rest;
        let mine: Vec<MaybeShot> = mine;
        let new: Vec<Shot> = mine.into_iter().map(|x| Shot { id: s.new_id(), ..x.shot }).collect();
        let n = new.len();
        s.edit_side("Keep shots", |side| side.shots.extend(new));
        n
    }

    // ---- on the screen -------------------------------------------------------------------------------------------

    /// The button of a feature. Pressed, it shows what will be read; while it works, how long, and Cancel.
    pub(crate) fn button(&mut self, ui: &mut Ui, s: &mut Session, job: Job, tip: &'static str) {
        let f = job.feature();
        if let Some(w) = &self.work
            && w.job.feature() == f
        {
            self.progress(ui);
            return;
        }
        let busy = self.work.is_some();
        let tip = if busy { tr("The AI is busy with something else. Wait for it or cancel it.") } else { tip };
        let open = self.open == Some(f);
        let r = Button::new(feature_name(f)).enabled(!busy).chosen(open).tip(tip, "").show(ui);
        if r.clicked() {
            self.open = (!open).then_some(f);
            self.fresh = !open;
        }
        if let Some((of, t)) = &self.said
            && *of == f
            && !open
        {
            note(ui, t);
        }
        if self.open != Some(f) || busy {
            return;
        }
        let width = 320.0;
        let to = pos2(r.rect.right() - width - 28.0, r.rect.bottom() + 6.0);
        let ctx = ui.ctx().clone();
        let (_, out) = popover(&ctx, Slot::unique(("plan-ask", f as u8)), to, width, |ui| self.ask(ui, s, &job));
        let on_button = ctx.input(|i| i.pointer.interact_pos().is_some_and(|q| r.rect.contains(q)));
        if (out && !on_button) || ctx.input(|i| i.key_pressed(Key::Escape)) {
            self.open = None;
        }
    }

    fn progress(&mut self, ui: &mut Ui) {
        let Some(w) = &self.work else { return };
        let stop = Button::new(tr("Cancel")).tip(tr("Stop. Nothing changes."), "").show(ui).clicked();
        let status = if w.status.is_empty() { tr("Starting") } else { tr(w.status) };
        let t = match w.since.elapsed().as_secs() {
            0 => status.to_owned(),
            n @ 1..60 => trf("{}, {} s", &[&status, &n]),
            n => trf("{}, {} min {} s", &[&status, &(n / 60), &(n % 60)]),
        };
        let g = sa_kit::line(ui, &t, sa_kit::font(sa_kit::Face::Regular, 13.0), pal(ui).ai, 240.0);
        let (rect, r) = ui.allocate_exact_size(g.size(), egui::Sense::hover());
        ui.painter().galley(rect.min, g, pal(ui).ai);
        r.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Label, true, &t));
        if stop {
            self.work = None;
        }
    }

    /// What will be read, and the button that sends it. In a popover, or in a panel (Character Voice).
    pub(crate) fn ask(&mut self, ui: &mut Ui, s: &mut Session, job: &Job) {
        let p = pal(ui);
        let f = job.feature();
        ui.spacing_mut().item_spacing.y = 6.0;
        if self.work.as_ref().is_some_and(|w| w.job.feature() == f) {
            ui.with_layout(egui::Layout::top_down(egui::Align::Min), |ui| self.progress(ui));
            return;
        }
        let mut job = job.clone();
        let mut trouble = self.trouble.take_if(|t| t.job.feature() == f);
        if let Some(t) = &mut trouble {
            let keep = self.show_trouble(ui, t);
            if keep {
                self.trouble = trouble;
            }
            ui.add_space(6.0);
            sa_kit::hairline(ui);
            ui.add_space(4.0);
        }
        let go = match f {
            Feature::IdeaToCards => {
                let slot = Slot::unique(IDEA);
                Field::new(&mut self.idea).id(slot).rows(4).hint(tr("What is the story about?")).show(ui);
                // a new box is first drawn only to find its size, and takes no keyboard then
                if self.fresh && !ui.is_sizing_pass() {
                    parts::put_cursor(ui.ctx(), slot, &self.idea);
                    self.fresh = false;
                }
                ui.horizontal(|ui| {
                    note(ui, tr("Length"));
                    let hint = tr("15 minutes, 90 pages… (optional)");
                    Field::new(&mut self.length).name(tr("Length")).hint(hint).show(ui);
                });
                job = Job::Cards { idea: self.idea.clone(), length: self.length.clone() };
                tr("Make cards")
            }
            Feature::Breakdown => {
                paragraph(ui, tr("Finds what the shoot needs. You confirm each one."), 13.0, p.ink);
                tr("Find items")
            }
            Feature::ShotList => {
                paragraph(ui, tr("Plans shots for this scene. You check them before they are kept."), 13.0, p.ink);
                tr("Suggest shots")
            }
            _ => tr("Rewrite this line"),
        };
        let look = match &job {
            // nothing typed yet, but what will be read is known
            Job::Cards { idea, .. } if idea.trim().is_empty() => Some((tr("only what you type here").to_owned(), 0)),
            _ => self.look(s, &job),
        };
        let can = !matches!(&job, Job::Cards { idea, .. } if idea.trim().is_empty());
        let Some((reads, tokens)) = look else {
            let why = match f {
                Feature::Breakdown => tr("This scene has no Action to read."),
                Feature::Voice => tr("Fill in something about this character or tick a few lines first."),
                _ => tr("There is nothing to read yet."),
            };
            paragraph(ui, why, 12.0, p.ink2);
            return;
        };
        paragraph(ui, &trf("Will read: {}.", &[&reads]), 12.0, p.ink2);
        let big = tokens > ASK_ABOVE;
        if big {
            let n = tokens.div_ceil(1000);
            let t = trf("This is a lot of text: about {},000 tokens. It can use up much of your plan's limit.", &[&n]);
            paragraph(ui, &t, 12.0, p.ink);
        }
        ui.add_space(4.0);
        let busy = self.work.is_some();
        ui.horizontal(|ui| {
            let go = if big { tr("Send anyway") } else { go };
            let tip = trf("Goes to {}", &[&self.brain.name()]);
            // in the panel the keyboard is often in a field about something else
            let keys = if f == Feature::Voice { "" } else { "⌘⏎" };
            let r = Button::new(go).kind(Kind::Ai).enabled(can && !busy).tip(&tip, keys).show(ui);
            let key = !keys.is_empty() && ui.input(|i| i.modifiers.command && i.key_pressed(Key::Enter));
            if r.clicked() || (key && can && !busy) {
                let ctx = ui.ctx().clone();
                self.send(s, &ctx, job);
            }
        });
        if let Some((_, t)) = self.said.as_ref().filter(|x| x.0 == f) {
            paragraph(ui, t, 12.0, p.ink2);
        }
    }

    /// The same words as in the Assistant. False: it is dealt with.
    fn show_trouble(&mut self, ui: &mut Ui, t: &mut Trouble) -> bool {
        let p = pal(ui);
        let (title, body) = match &t.problem {
            Problem::Offline => (tr("No internet").to_owned(), tr("You can still write.").to_owned()),
            Problem::NotInstalled(b) => (
                trf("{} is not on this Mac", &[&b.name()]),
                trf(
                    "ScriptAI uses your own {} plan through its program, {}. Install it, sign in, then try again.",
                    &[&b.name(), &program(*b).0],
                ),
            ),
            Problem::SignedOut(b) if t.signing_in => {
                (trf("Signing in to {}", &[&b.name()]), tr("Finish in your browser, then try again.").to_owned())
            }
            Problem::SignedOut(b) => {
                (trf("Not signed in to {}", &[&b.name()]), tr("Signing in opens your browser.").to_owned())
            }
            Problem::Quota { brain, opens } => (
                trf("{}'s limit is used up", &[&brain.name()]),
                match opens {
                    Some(at) => trf("Opens again: {}. Suggestions you have stay.", &[at]),
                    None => tr("It opens again later. Suggestions you have stay.").to_owned(),
                },
            ),
            Problem::TimedOut => (tr("It took too long").to_owned(), tr("Stopped after 10 minutes.").to_owned()),
            Problem::BadAnswer => {
                (tr("The answer could not be used").to_owned(), tr("Nothing was changed.").to_owned())
            }
            Problem::Other(why) => (tr("It did not work").to_owned(), why.clone()),
            Problem::Cancelled => (tr("Cancelled").to_owned(), String::new()),
        };
        let c = if t.signing_in { p.ink } else { p.problem };
        let g =
            parts::wrapped(ui, &title, sa_kit::font(sa_kit::Face::Semibold, 13.0), c, ui.available_width(), 3, 18.0);
        let (rect, r) = ui.allocate_exact_size(vec2(ui.available_width(), g.size().y), egui::Sense::hover());
        ui.painter().galley(rect.min, g, c);
        r.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Label, true, &title));
        if !body.is_empty() {
            paragraph(ui, &body, 13.0, p.ink);
        }
        let mut keep = true;
        match &t.problem {
            Problem::SignedOut(b) if !t.signing_in => {
                let b = *b;
                if button(ui, tr("Sign in")) {
                    match self.runner.sign_in(b) {
                        Ok(()) => t.signing_in = true,
                        Err(_) => t.problem = Problem::NotInstalled(b),
                    }
                }
            }
            Problem::NotInstalled(b) => {
                ui.horizontal(|ui| {
                    if button(ui, tr("Open download page")) {
                        ui.ctx().open_url(egui::OpenUrl::new_tab(program(*b).1));
                    }
                    keep = !self.switch(ui, *b);
                });
            }
            Problem::Quota { brain, .. } => keep = !self.switch(ui, *brain),
            _ => {}
        }
        keep
    }

    /// The other brain, when it is on this Mac.
    fn switch(&mut self, ui: &mut Ui, from: Brain) -> bool {
        let to = from.other();
        let hit = self.runner.installed(to) && button(ui, &trf("Switch to {}", &[&to.name()]));
        if hit {
            self.brain = to;
        }
        hit
    }
}

/// Where a program comes from.
fn program(b: Brain) -> (&'static str, &'static str) {
    match b {
        Brain::Claude => ("Claude Code", "https://claude.com/claude-code"),
        Brain::ChatGpt => ("Codex CLI", "https://developers.openai.com/codex/cli"),
    }
}

/// Who says a Dialogue paragraph.
pub fn speaker(s: &Session, para: usize) -> Option<String> {
    let speech = s.paras()[..=para].iter().rev().take_while(|p| p.element.is_speech());
    let cue = speech.into_iter().find(|p| p.element == Element::Character)?;
    Some(sa_model::caps(sa_element::cue_name(&cue.text)).into_owned())
}
