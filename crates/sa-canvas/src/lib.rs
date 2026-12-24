//! The page the writer types on.

use egui::Ui;
use sa_session::Session;

pub enum Event {
    /// Chosen from the right-click menu.
    Ask(sa_ai::Feature),
    /// Show and edit this note (a click on its mark).
    OpenNote(sa_model::Id),
}

pub struct Canvas {
    /// 1.0 = the page at its real size on a 72 dpi scale times 1.25.
    pub zoom: f32,
    /// Dim everything but the paragraph being written, and keep the cursor's line in the middle.
    pub focus_mode: bool,
}

impl Default for Canvas {
    fn default() -> Self {
        Canvas { zoom: 1.0, focus_mode: false }
    }
}

impl Canvas {
    /// Fills the space it is given: desk, pages, cursor, popups.
    pub fn show(&mut self, _ui: &mut Ui, _s: &mut Session) -> Vec<Event> {
        Vec::new()
    }
    /// Next frame: scroll to the cursor and take the keyboard.
    pub fn reveal(&mut self) {}
    /// What Return would accept from the open Autocomplete list, for the status bar.
    pub fn completion(&self) -> Option<&str> {
        None
    }
    /// Open the Element Menu at the cursor.
    pub fn open_element_menu(&mut self) {}
}
