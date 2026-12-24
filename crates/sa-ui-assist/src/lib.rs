//! The Assistant panel. It sends only what "Will read" lists, and can only leave suggestions.

// their pretend AI is a shell script
#[cfg(all(test, unix))]
mod fake;
#[cfg(all(test, unix))]
mod hand;
mod list;
mod send;
mod talk;
#[cfg(all(test, unix))]
mod tests;
mod view;
mod waiting;
mod words;

use egui::Ui;
use sa_ai::{Brain, Feature, Problem, Runner};
use sa_model::Id;
use sa_session::Session;
use send::State;
use waiting::Waiting;

pub enum Event {
    /// The cursor was moved (evidence, a suggestion): show the Script view and scroll to it.
    Reveal,
    OpenPrivate,
}

pub struct Assistant {
    pub brain: Brain,
    runner: Runner,
    /// The project all of the below belongs to: nothing of one script may go out with another.
    uid: String,
    message: String,
    /// None is Ask the Script, not chosen by hand.
    feature: Option<Feature>,
    read_all: bool,
    state: State,
    trouble: Option<Trouble>,
    turns: Vec<Turn>,
    preview: Option<send::Preview>,
    waiting: Waiting,
    view: view::Look,
}

struct Trouble {
    problem: Problem,
    /// The sign-in page was opened.
    signing_in: bool,
}

/// One finished question.
struct Turn {
    brain: Brain,
    feature: Feature,
    message: String,
    /// What it worked on: "AINA's Dialogue, Scene 1".
    what: String,
    answer: Answer,
    /// What was sent, in words.
    sent: String,
    sent_open: bool,
    /// The note made from it: its paragraph and its own id.
    note: Option<(Id, Id)>,
    /// As it was drawn last.
    size: egui::Vec2,
}

enum Answer {
    Words {
        text: String,
        places: Vec<Place>,
        /// Where the places are now, for this revision.
        found: (u64, Vec<Found>),
    },
    /// Suggestions for this many paragraphs.
    Left {
        count: usize,
        job: u64,
    },
    Nothing,
}

/// Evidence, tied to the paragraph and not to a number that can change.
struct Place {
    para: Option<Id>,
    /// The number the AI gave, for when the paragraph is gone.
    scene: String,
    /// The words are from the scene's summary, not from the page.
    summary: bool,
    quote: String,
}

/// A place as it is now.
struct Found {
    /// "Scene 2, page 7"
    label: String,
    /// `AINA: “That lamp has been dark for three nights.”`
    quote: String,
    /// None when the paragraph is gone.
    index: Option<usize>,
}

impl Assistant {
    pub fn new(runner: Runner, brain: Brain) -> Self {
        Assistant {
            brain,
            runner,
            uid: String::new(),
            message: String::new(),
            feature: None,
            read_all: false,
            state: State::Idle,
            trouble: None,
            turns: Vec::new(),
            preview: None,
            waiting: Waiting::default(),
            view: view::Look::default(),
        }
    }

    /// The right panel, about 270 points wide.
    pub fn show(&mut self, ui: &mut Ui, s: &mut Session) -> Vec<Event> {
        self.tick(s, ui.ctx());
        let mut out = Vec::new();
        self.draw(ui, s, &mut out);
        out
    }

    /// Collect finished work even while the panel is closed. Call every frame.
    pub fn tick(&mut self, s: &mut Session, ctx: &egui::Context) {
        if self.uid != s.project().uid {
            // choose() and focus() may come before the first frame
            if !self.uid.is_empty() {
                self.forget();
            }
            self.uid.clone_from(&s.project().uid);
        }
        if s.is_private() {
            self.stop();
        }
        self.collect(s, ctx);
    }

    /// From the page's menu or the menu bar: choose this feature and put the cursor in the message box.
    pub fn choose(&mut self, f: Feature) {
        let ready = matches!(f, Feature::Continue | Feature::Rewrite | Feature::CleanUp | Feature::Ask);
        self.feature = Some(f).filter(|_| ready);
        self.focus();
    }

    /// ⌘K.
    pub fn focus(&mut self) {
        self.view.want_focus = true;
    }

    pub fn is_working(&self) -> bool {
        matches!(self.state, State::Working(_))
    }

    /// Another script is open: a request that still runs is cancelled and nothing of the old talk is kept.
    fn forget(&mut self) {
        self.state = State::Idle;
        self.turns.clear();
        self.message.clear();
        (self.feature, self.read_all) = (None, false);
        (self.trouble, self.preview) = (None, None);
        self.waiting = Waiting::default();
    }
}
