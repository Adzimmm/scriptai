//! The Assistant panel. It sends only what "Will read" lists, and can only leave suggestions.

use egui::Ui;
use sa_ai::{Brain, Feature, Runner};
use sa_session::Session;

pub enum Event {
    /// The cursor was moved (evidence, a suggestion): show the Script view and scroll to it.
    Reveal,
    OpenPrivate,
}

pub struct Assistant {
    pub brain: Brain,
    _runner: Runner,
}

impl Assistant {
    pub fn new(runner: Runner, brain: Brain) -> Self {
        Assistant { brain, _runner: runner }
    }
    /// The right panel, about 270 points wide.
    pub fn show(&mut self, _ui: &mut Ui, _s: &mut Session) -> Vec<Event> {
        Vec::new()
    }
    /// Collect finished work even while the panel is closed. Call every frame.
    pub fn tick(&mut self, _s: &mut Session, _ctx: &egui::Context) {}
    /// From the page's menu or the menu bar: choose this feature and put the cursor in the message box.
    pub fn choose(&mut self, _f: Feature) {}
    /// ⌘K.
    pub fn focus(&mut self) {}
    pub fn is_working(&self) -> bool {
        false
    }
}
