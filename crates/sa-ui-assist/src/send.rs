//! One question from Send to its answer. Everything that leaves the Mac goes through [`Assistant::start`].

use crate::{Answer, Assistant, Place, Trouble, Turn, words};
use sa_ai::{ASK_ABOVE, Brain, Event, Feature, Problem, Reply, Running};
use sa_kit::tr;
use sa_model::{Id, Pos, Selection};
use sa_session::{Asked, Built, Session, build_request, take_reply};
use std::collections::HashSet;
use std::sync::mpsc::TryRecvError;
use std::time::Instant;

/// The AI may ask for more scenes this many times.
const ROUNDS: u8 = 3;
/// Earlier questions that go with the next one.
const HISTORY: usize = 6;

#[derive(Default)]
pub enum State {
    #[default]
    Idle,
    /// A lot of text: the writer must say yes first. The message is still in the box.
    Big(Big),
    Working(Box<Work>),
    /// The AI wants to read another scene.
    Asks(Box<Asks>),
}

pub struct Big {
    pub tokens: usize,
    /// What it was counted for; anything else needs a new count.
    of: (PreviewKey, String),
}

pub struct Work {
    pub sent: Sent,
    pub built: Built,
    running: Running,
    pub since: Instant,
    pub status: &'static str,
}

pub struct Asks {
    pub sent: Sent,
    pub built: Built,
    pub scenes: Vec<(String, Id)>,
    pub why: String,
    /// Tokens, when the next request is over the limit.
    pub big: Option<usize>,
}

/// The question as the writer sent it.
#[derive(Clone)]
pub struct Sent {
    pub brain: Brain,
    pub feature: Feature,
    pub message: String,
    pub what: String,
    read_all: bool,
    history: Vec<(String, String)>,
    /// The selection then, by paragraph: the writer may go on writing while the AI works.
    at: [(Id, usize); 2],
    allowed: Vec<Id>,
    refused: Vec<Id>,
    /// The scenes' numbers when the last request was built: what the numbers in its answer mean.
    numbers: Vec<(String, Id)>,
    /// The scenes that went in full with the last request.
    read: HashSet<Id>,
    rounds: u8,
    /// The writer has seen how much text it is, and said yes.
    big_ok: bool,
}

/// What Send would send, worked out once for a place in the script.
pub struct Preview {
    key: PreviewKey,
    /// What "Will read" says, or None when there is nothing to work on.
    pub reads: Option<String>,
    pub what: String,
    /// Not a word of the script goes: then it needs a message.
    empty: bool,
}

type PreviewKey = (u64, Selection, Feature, bool, usize);

impl Sent {
    fn asked(&self) -> Asked {
        Asked {
            feature: self.feature,
            instruction: self.message.clone(),
            read_all: self.read_all,
            allowed: self.allowed.clone(),
            refused: self.refused.clone(),
            history: self.history.clone(),
        }
    }

    /// Built for the place where the question was asked, wherever the cursor is now.
    fn build(&mut self, s: &mut Session) -> Option<Built> {
        let now = s.selection();
        let [anchor, head] = self.at.map(|(id, at)| s.index_of(id).map(|i| Pos::new(i, at)));
        let then = Selection { anchor: anchor?, head: head? };
        if then != now {
            s.select(then);
        }
        let built = build_request(s, &self.asked());
        if then != now {
            s.select(now);
        }
        self.numbers = s.scenes().iter().map(|x| (x.number.clone(), x.id)).collect();
        built
    }

    fn numbers_of(&self, ids: &[Id]) -> Vec<String> {
        self.numbers.iter().filter(|n| ids.contains(&n.1)).map(|n| n.0.clone()).collect()
    }

    /// "Sent: Scene 2, Scene 3 (allowed) and summaries of other scenes."
    pub fn line(&self, b: &Built, s: &Session) -> String {
        let r = reads(b, &self.what, &self.numbers_of(&self.allowed), !self.history.is_empty(), s);
        words::sent(&r, &self.numbers_of(&self.refused))
    }
}

fn reads(b: &Built, what: &str, allowed: &[String], talk: bool, s: &Session) -> String {
    match b.request.feature {
        // it gets the chosen lines and nothing else of their scene
        Feature::CleanUp => what.to_owned(),
        _ if empty(b) => tr("only your message").to_owned(),
        _ => words::reads(&b.reads, allowed, talk, s.layout().pages.len()),
    }
}

fn empty(b: &Built) -> bool {
    let mut all = b.request.scenes.iter().flat_map(|x| &x.pieces);
    !b.reads.summaries && all.all(|p| p.text.trim().is_empty())
}

fn tokens(b: &Built) -> usize {
    b.reads.tokens.max(sa_ai::tokens(&b.request))
}

/// The scenes whose text a request holds, taken from the text itself. [`Id::NONE`]: what stands before the first one.
fn scenes_in(s: &Session, b: &Built) -> HashSet<Id> {
    let read: HashSet<Id> = b.keys.values().map(|k| k.0).collect();
    let holds = |r: std::ops::Range<usize>| s.paras()[r].iter().any(|p| read.contains(&p.id));
    let first = s.scenes().first().map_or(s.paras().len(), |x| x.paras.start);
    let mut out: HashSet<Id> = s.scenes().iter().filter(|x| holds(x.paras.clone())).map(|x| x.id).collect();
    if holds(0..first) {
        out.insert(Id::NONE);
    }
    out
}

impl Assistant {
    pub(crate) fn busy(&self) -> bool {
        matches!(self.state, State::Working(_) | State::Asks(_))
    }

    pub(crate) fn feature(&self) -> Feature {
        self.feature.unwrap_or(Feature::Ask)
    }

    /// Questions and answers in words, oldest first. They go only with a question.
    fn history(&self) -> Vec<(String, String)> {
        if self.feature() != Feature::Ask {
            return Vec::new();
        }
        let said = self.turns.iter().filter_map(|t| match &t.answer {
            Answer::Words { text, .. } if t.feature == Feature::Ask => Some((t.message.clone(), text.clone())),
            _ => None,
        });
        let all: Vec<_> = said.collect();
        all[all.len().saturating_sub(HISTORY)..].to_vec()
    }

    fn sends_history(&self) -> bool {
        self.feature() == Feature::Ask
            && self.turns.iter().any(|t| t.feature == Feature::Ask && matches!(t.answer, Answer::Words { .. }))
    }

    fn key(&self, s: &Session) -> PreviewKey {
        (s.revision(), s.selection(), self.feature(), self.read_all, self.turns.len())
    }

    /// What "Will read" says now.
    pub(crate) fn preview(&mut self, s: &Session) -> &Preview {
        let key = self.key(s);
        if self.preview.as_ref().is_some_and(|p| p.key != key) {
            self.preview = None;
        }
        let asked = Asked {
            feature: self.feature(),
            // a question is only built when there is one; which one does not change the list
            instruction: "?".into(),
            read_all: self.read_all,
            allowed: Vec::new(),
            refused: Vec::new(),
            history: Vec::new(),
        };
        let talk = self.sends_history();
        self.preview.get_or_insert_with(|| {
            let built = build_request(s, &asked);
            let what = built.as_ref().map_or(String::new(), |b| words::what(s, b));
            let empty = built.as_ref().is_some_and(empty);
            Preview { key, reads: built.map(|b| reads(&b, &what, &[], talk, s)), what, empty }
        })
    }

    pub(crate) fn can_send(&mut self, s: &Session) -> bool {
        if self.busy() || s.is_private() {
            return false;
        }
        let words = !self.message.trim().is_empty();
        let optional = self.feature() != Feature::Ask;
        let p = self.preview(s);
        p.reads.is_some() && (words || (optional && !p.empty))
    }

    /// The Send button, Return and Try again. `big_ok`: the writer has seen how much text it is.
    pub(crate) fn send(&mut self, s: &mut Session, ctx: &egui::Context, big_ok: bool) {
        if !self.can_send(s) {
            return;
        }
        let at = |p: Pos| (s.paras()[p.para].id, p.at);
        let mut sent = Sent {
            brain: self.brain,
            feature: self.feature(),
            message: self.message.trim().to_owned(),
            what: self.preview(s).what.clone(),
            read_all: self.read_all,
            history: self.history(),
            at: [at(s.selection().anchor), at(s.selection().head)],
            allowed: Vec::new(),
            refused: Vec::new(),
            numbers: Vec::new(),
            read: HashSet::new(),
            rounds: 0,
            big_ok,
        };
        let Some(built) = sent.build(s) else { return };
        let tokens = tokens(&built);
        if tokens > ASK_ABOVE && !big_ok {
            self.state = State::Big(Big { tokens, of: (self.key(s), self.message.clone()) });
            return;
        }
        self.message.clear();
        // Read all is for one question only, and Continue must not run again on a stray Return
        (self.feature, self.read_all) = (None, false);
        self.start(sent, built, s, ctx);
    }

    /// The only place where text leaves.
    pub(crate) fn start(&mut self, mut sent: Sent, built: Built, s: &Session, ctx: &egui::Context) {
        if s.is_private() {
            self.give_back(sent, None);
            return;
        }
        self.trouble = None;
        sent.read = scenes_in(s, &built);
        let ctx = ctx.clone();
        let running = self.runner.ask(sent.brain, built.request.clone(), move || ctx.request_repaint());
        self.view.to_end = true;
        self.state = State::Working(Box::new(Work { sent, built, running, since: Instant::now(), status: "" }));
    }

    /// The count is out of date once the message, the script or the cursor changed.
    pub(crate) fn check_big(&mut self, s: &Session) {
        if let State::Big(b) = &self.state
            && (b.of.0 != self.key(s) || b.of.1 != self.message)
        {
            self.state = State::Idle;
        }
    }

    /// Stop, and give the message back.
    pub(crate) fn stop(&mut self) {
        match std::mem::take(&mut self.state) {
            State::Working(w) => self.give_back(w.sent, None),
            State::Asks(a) => self.give_back(a.sent, None),
            State::Big(_) | State::Idle => {}
        }
    }

    /// Nothing the writer typed is lost, also not what was typed meanwhile.
    fn give_back(&mut self, sent: Sent, problem: Option<Problem>) {
        self.state = State::Idle;
        if self.message.trim().is_empty() {
            self.message = sent.message;
        } else if !sent.message.is_empty() {
            self.message = format!("{}\n{}", sent.message, self.message);
        }
        (self.feature, self.read_all) = (Some(sent.feature).filter(|f| *f != Feature::Ask), sent.read_all);
        self.trouble = problem.map(|problem| Trouble { problem, signing_in: false });
        self.view.caret_to_end = true;
        self.view.to_end = true;
    }

    pub(crate) fn collect(&mut self, s: &mut Session, ctx: &egui::Context) {
        while let State::Working(w) = &mut self.state {
            let end = match w.running.events.try_recv() {
                Ok(Event::Status(t)) => {
                    w.status = t;
                    continue;
                }
                Err(TryRecvError::Empty) => return,
                Ok(Event::Done(r)) => Ok(r),
                Ok(Event::Failed(p)) => Err(p),
                Err(TryRecvError::Disconnected) => Err(Problem::BadAnswer),
            };
            let State::Working(w) = std::mem::take(&mut self.state) else { return };
            let Work { sent, built, .. } = *w;
            match end {
                Err(Problem::Cancelled) => self.give_back(sent, None),
                Err(p) => self.give_back(sent, Some(p)),
                Ok(Reply::NeedScenes { numbers, why }) => self.asked_for(sent, built, &numbers, why, s, ctx),
                Ok(r) => self.answered(sent, built, r, s),
            }
        }
    }

    fn asked_for(
        &mut self,
        mut sent: Sent,
        built: Built,
        numbers: &[String],
        why: String,
        s: &mut Session,
        ctx: &egui::Context,
    ) {
        let decided = |id: &Id| sent.allowed.contains(id) || sent.refused.contains(id);
        let scenes: Vec<_> =
            sent.numbers.iter().filter(|n| numbers.contains(&n.0) && !decided(&n.1)).cloned().collect();
        sent.rounds += 1;
        if scenes.is_empty() || sent.rounds > ROUNDS + 1 {
            self.give_back(sent, Some(Problem::BadAnswer));
        } else if sent.rounds > ROUNDS {
            // enough: answer with what was allowed so far
            let rest = sent.numbers.iter().map(|n| n.1).filter(|id| !sent.allowed.contains(id)).collect();
            sent.refused = rest;
            self.go_on(sent, &built, s, ctx);
        } else {
            self.view.to_end = true;
            let mut asks = Asks { sent, built, scenes, why, big: None };
            asks.big = Some(asks.next_tokens(s)).filter(|n| *n > ASK_ABOVE);
            self.state = State::Asks(Box::new(asks));
        }
    }

    /// Allow and No.
    pub(crate) fn answer_ask(&mut self, allow: bool, s: &mut Session, ctx: &egui::Context) {
        let State::Asks(mut a) = std::mem::take(&mut self.state) else { return };
        let ids: Vec<Id> = a.scenes.iter().map(|x| x.1).collect();
        if !allow {
            a.sent.refused.extend(ids);
            self.go_on(a.sent, &a.built, s, ctx);
            return;
        }
        // the script may have grown since the question was shown
        let tokens = a.next_tokens(s);
        if tokens > ASK_ABOVE && a.big.is_none() && !a.sent.big_ok {
            a.big = Some(tokens);
            self.state = State::Asks(a);
            return;
        }
        a.sent.allowed.extend(ids);
        a.sent.big_ok |= a.big.is_some();
        self.go_on(a.sent, &a.built, s, ctx);
    }

    /// Ask again with a scene more, or without it. Never with a scene the writer has not seen on the list, whatever
    /// happened to the script meanwhile.
    fn go_on(&mut self, mut sent: Sent, before: &Built, s: &mut Session, ctx: &egui::Context) {
        let built = sent.build(s).filter(|b| {
            let known = |id: &Id| sent.read.contains(id) || sent.allowed.contains(id);
            let scenes = before.reads.all || (!b.reads.all && scenes_in(s, b).iter().all(known));
            scenes && (before.reads.summaries || before.reads.all || !b.reads.summaries)
        });
        match built {
            Some(b) => self.start(sent, b, s, ctx),
            None => {
                let why = tr("The text it was working on has changed. Send it again.");
                self.give_back(sent, Some(Problem::Other(why.into())));
            }
        }
    }

    fn answered(&mut self, sent: Sent, built: Built, r: Reply, s: &mut Session) {
        let answer = match r {
            Reply::Text { answer, evidence } => {
                let places = evidence.into_iter().map(|e| {
                    let key = e.key.and_then(|k| built.keys.get(&k)).map(|k| k.0);
                    let scene = || sent.numbers.iter().find(|n| n.0 == e.scene).map(|n| n.1);
                    Place { para: key.or_else(scene), summary: key.is_none(), scene: e.scene.clone(), quote: e.quote }
                });
                Answer::Words { text: answer, places: places.collect(), found: (0, Vec::new()) }
            }
            r => match take_reply(s, &built, sent.brain, &r) {
                0 => Answer::Nothing,
                _ => {
                    let job = s.suggestions().last().map_or(0, |x| x.job);
                    let of: HashSet<Id> = s.suggestions().iter().filter(|x| x.job == job).map(|x| x.target()).collect();
                    Answer::Left { count: of.len(), job }
                }
            },
        };
        // the beginning of the answer, not its end
        (self.view.to_answer, self.view.to_end) = (true, false);
        self.view.signed_out[sent.brain as usize] = false;
        self.turns.push(Turn {
            sent: sent.line(&built, s),
            brain: sent.brain,
            feature: sent.feature,
            message: sent.message,
            what: sent.what,
            answer,
            sent_open: false,
            note: None,
            size: egui::Vec2::ZERO,
        });
    }

    /// The instruction a suggestion came from, if it was asked here.
    pub(crate) fn instruction_of(&self, job: u64) -> Option<&str> {
        let turn = self.turns.iter().find(|t| matches!(t.answer, Answer::Left { job: j, .. } if j == job));
        turn.map(|t| t.message.as_str())
    }
}

impl Asks {
    /// The numbers these scenes have now: the writer may have added one above them.
    pub fn numbers(&self, s: &Session) -> Vec<String> {
        let mine = s.scenes().iter().filter(|x| self.scenes.iter().any(|a| a.1 == x.id));
        let mut now: Vec<String> = mine.map(|x| x.number.clone()).collect();
        if now.is_empty() {
            now = self.scenes.iter().map(|x| x.0.clone()).collect();
        }
        now.dedup();
        now
    }

    /// How much Allow would send.
    fn next_tokens(&self, s: &mut Session) -> usize {
        let mut sent = self.sent.clone();
        sent.allowed.extend(self.scenes.iter().map(|x| x.1));
        sent.build(s).map_or(0, |b| tokens(&b))
    }
}
