//! Around the page: toolbar, Script Map, Scene List, find, notes, status bar.

use egui::Ui;
use sa_session::Session;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum View {
    #[default]
    Script,
    Scenes,
    Board,
    Breakdown,
    Characters,
}

/// What is open. The app keeps it between runs.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Chrome {
    pub view: View,
    pub map: bool,
    pub assistant: bool,
}

pub enum Event {
    /// The cursor was moved: show the Script view and scroll to it.
    Reveal,
    ScriptInfo,
    Export,
    Find,
    Save,
    /// Another program changed the file: the writer chose to save over it.
    SaveOver,
    SaveAs,
}

/// 52 points high, drawn under the Mac's own window buttons: keep the first 84 points free (`buttons`: false in
/// full screen). Empty parts drag the window.
pub fn toolbar(_ui: &mut Ui, _s: &mut Session, _c: &mut Chrome, _buttons: bool) -> Vec<Event> {
    Vec::new()
}

#[derive(Default)]
pub struct ScriptMap {}

impl ScriptMap {
    /// The left panel, about 220 points wide.
    pub fn show(&mut self, _ui: &mut Ui, _s: &mut Session) -> Vec<Event> {
        Vec::new()
    }
    /// Show this note for editing.
    pub fn open_note(&mut self, _id: sa_model::Id) {}
}

/// 28 points high. `completion`: what Return would accept now.
pub fn status_bar(_ui: &mut Ui, _s: &mut Session, _completion: Option<&str>) -> Vec<Event> {
    Vec::new()
}

#[derive(Default)]
pub struct FindBar {
    pub open: bool,
}

impl FindBar {
    /// Opens (or takes the keyboard again), with Replace when asked. Starts with the selected words.
    pub fn start(&mut self, _s: &Session, _replace: bool) {
        self.open = true;
    }
    /// A strip above the page.
    pub fn show(&mut self, _ui: &mut Ui, _s: &mut Session) -> Vec<Event> {
        Vec::new()
    }
    /// ⌘G and ⇧⌘G.
    pub fn next(&mut self, _s: &mut Session, _back: bool) -> bool {
        false
    }
}

/// The Scenes view: List, Cards or Both.
#[derive(Default)]
pub struct Scenes {}

impl Scenes {
    pub fn show(&mut self, _ui: &mut Ui, _s: &mut Session) -> Vec<Event> {
        Vec::new()
    }
}
