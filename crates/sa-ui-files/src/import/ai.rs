//! Clean Up Text: only the unsure lines go to the AI, in pieces, and nothing is used before the writer accepts it.

use super::words::{Change, Cleaned};
use super::{ImportReview, Row};
use egui::{Align, Context, Layout, Role, Sense, Ui, WidgetInfo, vec2};
use sa_ai::{Brain, Event, NewPara, Problem, Reply, Request, Runner, Running};
use sa_kit::{Button, Face, Icon, Kind, font, line, pal, tr, trf};
use sa_model::Element;
use std::collections::VecDeque;
use std::sync::mpsc::TryRecvError;

/// Lines in one request. Finished pieces stay when the rest is cancelled or fails.
const PIECE: usize = 60;
/// The names on the left, and a row of Word check.
const LABEL: f32 = 120.0;
const WORD: f32 = 22.0;
/// Lost and added words shown at once. Half a row says that there are more.
const WORDS: f32 = 3.5;

#[derive(Default)]
pub struct Cleaner {
    /// The brain to use, looked up once. Some(None): none on this Mac.
    brain: Option<Option<Brain>>,
    running: Option<(Running, Vec<usize>)>,
    waiting: VecDeque<Vec<usize>>,
    /// Lines answered, and asked for, in this round.
    done: usize,
    all: usize,
    status: &'static str,
    problem: Option<Problem>,
    /// Lines the AI gave nothing usable for.
    skipped: usize,
    /// Lost and added words of the lines waiting, for this version of the lines.
    words: Option<(u64, Vec<(usize, Change)>, usize)>,
}

impl Cleaner {
    fn busy(&self) -> bool {
        self.running.is_some()
    }
}

fn text(r: &Row) -> String {
    r.guess.parts.iter().map(|x| x.1.as_str()).collect::<Vec<_>>().join(" ")
}

impl ImportReview {
    pub(super) fn clean_button(&mut self, ui: &mut Ui, runner: &Runner, brain: Brain) {
        let found = *self
            .cleaner
            .brain
            .get_or_insert_with(|| [brain, brain.other()].into_iter().find(|b| runner.installed(*b)));
        let Some(brain) = found else { return };
        let left = self.rows.iter().filter(|r| !r.guess.sure && r.ai.is_none()).count();
        if left == 0 || self.cleaner.busy() {
            return;
        }
        let tip = if left == 1 {
            trf("Sends the unsure line to {}, nothing else", &[&brain.name()])
        } else {
            trf("Sends the {} unsure lines to {}, nothing else", &[&left, &brain.name()])
        };
        if Button::new(tr("Clean Up Text")).icon(Icon::CleanUp).tip(&tip, "").show(ui).clicked() {
            self.clean_up(runner, ui.ctx());
        }
    }

    fn clean_up(&mut self, runner: &Runner, ctx: &Context) {
        let lines: Vec<usize> =
            (0..self.rows.len()).filter(|i| !self.rows[*i].guess.sure && self.rows[*i].ai.is_none()).collect();
        let c = &mut self.cleaner;
        c.waiting = lines.chunks(PIECE).map(<[usize]>::to_vec).collect();
        (c.done, c.all, c.skipped, c.problem) = (0, lines.len(), 0, None);
        self.send(runner, ctx);
    }

    fn send(&mut self, runner: &Runner, ctx: &Context) {
        let (Some(Some(brain)), Some(piece)) = (self.cleaner.brain, self.cleaner.waiting.pop_front()) else { return };
        let lines: Vec<String> = piece.iter().map(|i| text(&self.rows[*i])).collect();
        let wake = ctx.clone();
        let run = runner.ask(brain, Request::clean_up(&lines), move || wake.request_repaint());
        self.cleaner.status = "";
        self.cleaner.running = Some((run, piece));
    }

    pub(super) fn take_answers(&mut self, runner: &Runner, ctx: &Context) {
        while let Some((run, _)) = &self.cleaner.running {
            let end = match run.events.try_recv() {
                Ok(Event::Status(s)) => {
                    self.cleaner.status = s;
                    continue;
                }
                Err(TryRecvError::Empty) => return,
                Ok(Event::Done(Reply::Lines(l))) => Ok(l),
                Ok(Event::Failed(p)) => Err(p),
                Ok(Event::Done(_)) | Err(TryRecvError::Disconnected) => Err(Problem::BadAnswer),
            };
            let Some((_, piece)) = self.cleaner.running.take() else { return };
            match end {
                Ok(lines) => {
                    self.cleaned(&piece, &lines);
                    self.send(runner, ctx);
                }
                // one odd answer costs only its own lines
                Err(Problem::BadAnswer) if !self.cleaner.waiting.is_empty() => {
                    self.cleaned(&piece, &[]);
                    self.send(runner, ctx);
                }
                Err(p) => {
                    self.cleaner.waiting.clear();
                    self.cleaner.problem = (p != Problem::Cancelled).then_some(p);
                }
            }
        }
    }

    fn cleaned(&mut self, piece: &[usize], lines: &[(String, Vec<NewPara>)]) {
        self.cleaner.done += piece.len();
        let mut some = 0;
        for (key, paras) in lines {
            let at =
                key.strip_prefix('p').and_then(|n| n.parse::<usize>().ok()).and_then(|n| piece.get(n.wrapping_sub(1)));
            let Some(row) = at.and_then(|i| self.rows.get_mut(*i)) else { continue };
            let new: Vec<_> =
                paras.iter().filter_map(|p| Some((Element::from_name(&p.element)?, p.text.clone()))).collect();
            // the writer may have decided while the AI was reading
            if !row.guess.sure && !new.is_empty() {
                row.ai = Some(Cleaned::new(row.guess.parts.clone(), new));
                some += 1;
            }
        }
        self.cleaner.skipped += piece.len().saturating_sub(some);
        self.version += 1;
    }

    pub(super) fn suggestions(&mut self) -> usize {
        if self.cleaner.words.as_ref().is_none_or(|w| w.0 != self.version) {
            let mut words = Vec::new();
            let mut n = 0;
            for (i, r) in self.rows.iter().enumerate() {
                if let Some(c) = &r.ai {
                    n += 1;
                    words.extend(c.changes().into_iter().map(|c| (i, c)));
                }
            }
            self.cleaner.words = Some((self.version, words, n));
        }
        self.cleaner.words.as_ref().map_or(0, |w| w.2)
    }

    pub(super) fn ai_height(&mut self) -> f32 {
        let some = self.suggestions() > 0;
        let c = &self.cleaner;
        let words = c.words.as_ref().map_or(0, |w| w.1.len());
        match (some, c.busy() || c.problem.is_some() || c.skipped > 0) {
            (true, _) => 52.0 + WORD * (words as f32).clamp(1.0, WORDS),
            (false, true) => 46.0,
            _ => 0.0,
        }
    }

    pub(super) fn ai(&mut self, ui: &mut Ui, runner: &Runner) {
        let n = self.suggestions();
        let p = pal(ui);
        ui.spacing_mut().item_spacing.y = 6.0;
        ui.allocate_ui_with_layout(vec2(ui.available_width(), 26.0), Layout::right_to_left(Align::Center), |ui| {
            if self.cleaner.busy() {
                if sa_kit::button(ui, tr("Stop")) {
                    // what is finished stays
                    self.cleaner.waiting.clear();
                    self.cleaner.running = None;
                }
            } else if let Some(problem) = self.cleaner.problem.clone() {
                if sa_kit::quiet(ui, tr("Close")) {
                    self.cleaner.problem = None;
                }
                if let Problem::SignedOut(b) = problem {
                    if sa_kit::button(ui, tr("Sign in…")) && runner.sign_in(b).is_ok() {
                        self.cleaner.problem = None;
                    }
                } else if !matches!(problem, Problem::NotInstalled(_)) && sa_kit::button(ui, tr("Try again")) {
                    self.clean_up(runner, ui.ctx());
                }
            } else if n == 0 && sa_kit::quiet(ui, tr("Close")) {
                self.cleaner.skipped = 0;
            }
            if n > 0 && !self.cleaner.busy() {
                let t = if n == 1 { tr("Accept 1 line").to_owned() } else { trf("Accept {} lines", &[&n]) };
                if Button::new(&t).kind(Kind::Ai).show(ui).clicked() {
                    self.answer_ai(None, true);
                    self.cleaner.skipped = 0;
                    self.go(false);
                }
                if sa_kit::button(ui, tr("Reject")) {
                    self.answer_ai(None, false);
                    self.cleaner.skipped = 0;
                }
            }
            ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                let c = &self.cleaner;
                if let Some(problem) = &c.problem {
                    sa_kit::icon(ui, Icon::Warning, 13.0, p.problem);
                    sa_kit::text(ui, &plain(problem));
                } else if c.busy() {
                    let brain = c.brain.flatten().unwrap_or_default().name();
                    let doing = if c.status.is_empty() { trf("Sending to {}", &[&brain]) } else { tr(c.status).into() };
                    name(ui, tr("Clean Up Text"));
                    sa_kit::note(ui, &format!("{doing}, {}", trf("{} of {} lines done", &[&c.done, &c.all])));
                } else {
                    name(ui, tr("Clean Up Text"));
                    let t = match (n, c.skipped) {
                        (0, _) => tr("The AI could not decide these lines either. They are left for you.").to_owned(),
                        (_, 0) => tr("The original is used until you accept.").to_owned(),
                        (_, 1) => tr("The original is used until you accept. 1 line is left for you.").to_owned(),
                        (_, k) => trf("The original is used until you accept. {} lines are left for you.", &[&k]),
                    };
                    sa_kit::note(ui, &t);
                }
            });
        });
        if n > 0 {
            self.word_check(ui);
        }
    }

    fn word_check(&mut self, ui: &mut Ui) {
        let Some((_, words, _)) = &self.cleaner.words else { return };
        let p = pal(ui);
        let mut back = None;
        let mut look = None;
        ui.horizontal_top(|ui| {
            ui.allocate_ui(vec2(LABEL - 8.0, ui.available_height()), |ui| {
                ui.spacing_mut().item_spacing.y = 0.0;
                cell(ui, tr("Word check"), LABEL - 8.0, Face::Regular, p.ink);
                if words.len() as f32 > WORDS {
                    let lost = words.iter().filter(|w| !w.1.added).count();
                    let t = trf("{} lost, {} added", &[&lost, &(words.len() - lost)]);
                    cell(ui, &t, LABEL - 8.0, Face::Regular, p.ink2);
                }
            });
            if words.is_empty() {
                cell(ui, tr("Every word is there, none added."), 320.0, Face::Regular, p.ink2);
                return;
            }
            let list = egui::ScrollArea::vertical().id_salt("words").auto_shrink(false);
            ui.vertical(|ui| {
                ui.spacing_mut().item_spacing.y = 0.0;
                list.max_height(ui.available_height()).show_rows(ui, WORD, words.len(), |ui, seen| {
                    for (i, c) in &words[seen] {
                        ui.horizontal(|ui| {
                            let kind = if c.added { tr("Added") } else { tr("Lost") };
                            let color = if c.added { p.ai } else { p.problem };
                            cell(ui, kind, 48.0, Face::Regular, color);
                            cell(ui, &c.word, 150.0, Face::Script, p.ink);
                            let place = trf("line {}", &[&(i + 1)]);
                            if cell(ui, &place, 64.0, Face::Regular, p.ink2).clicked() {
                                look = Some(*i);
                            }
                            let word = crate::short(&c.word);
                            let t = if c.added {
                                trf("Leave out “{}”", &[&word])
                            } else {
                                trf("Keep “{}”", &[&word])
                            };
                            if sa_kit::link(ui, &t).clicked() {
                                back = Some((*i, c.clone()));
                            }
                        });
                    }
                });
            });
        });
        if let Some(i) = look {
            self.choose(i);
        }
        if let Some((i, c)) = back {
            self.change(i, |r| {
                if let Some(x) = &mut r.ai {
                    x.undo(&c);
                }
            });
        }
    }
}

/// The name of a block, in the left column.
fn name(ui: &mut Ui, t: &str) {
    let w = sa_kit::strong(ui, t).rect.width();
    ui.add_space((LABEL - w - ui.spacing().item_spacing.x).max(0.0));
}

fn cell(ui: &mut Ui, t: &str, w: f32, face: Face, c: egui::Color32) -> egui::Response {
    let g = line(ui, t, font(face, 12.0), c, w - 6.0);
    let (r, resp) = ui.allocate_exact_size(vec2(w, WORD), Sense::click());
    // Courier sits a little higher in its line
    let down = if face == Face::Script { 1.0 } else { 0.0 };
    ui.painter().galley(egui::pos2(r.left(), r.center().y - g.size().y / 2.0 + down), g, c);
    resp.widget_info(|| WidgetInfo::labeled(Role::Label, true, t));
    resp
}

fn plain(p: &Problem) -> String {
    match p {
        Problem::Offline => tr("No internet. The lines are as they were.").into(),
        Problem::NotInstalled(b) => trf("The {} program is not on this Mac.", &[&b.name()]),
        Problem::SignedOut(b) => trf("{} is signed out.", &[&b.name()]),
        Problem::Quota { brain, opens: Some(t) } => {
            trf("Your {} plan has reached its limit. It opens again at {}.", &[&brain.name(), t])
        }
        Problem::Quota { brain, opens: None } => trf("Your {} plan has reached its limit.", &[&brain.name()]),
        Problem::TimedOut => tr("The AI took too long.").into(),
        Problem::Cancelled => tr("Stopped.").into(),
        Problem::BadAnswer => tr("The AI’s answer could not be used. The lines are as they were.").into(),
        Problem::Other(t) => t.clone(),
    }
}
