//! The page the writer types on.
//!
//! Each frame: keys change the [`Session`], the geometry is worked out from its layout, the view follows the cursor,
//! and only the pages in view are drawn. No script text is kept here except laid out lines, checked against their
//! paragraph.

mod geo;
mod keys;
mod mouse;
mod page;
mod popup;
mod suggest;
#[cfg(test)]
mod tests;
mod text;
mod view;

use egui::Ui;
use sa_model::Element;
use sa_session::Session;

pub use page::paper_color;
pub use view::State;

pub enum Event {
    /// Chosen from the right-click menu.
    Ask(sa_ai::Feature),
    /// Show and edit this note (a click on its mark).
    OpenNote(sa_model::Id),
}

/// What the keyboard can do on the page, for a menu bar. See [`Canvas::command`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Command {
    Undo,
    Redo,
    Cut,
    Copy,
    /// Asks the window for the clipboard; the text arrives as an egui Paste event.
    Paste,
    SelectAll,
    Bold,
    Italic,
    Underline,
    Strike,
    Element(Element),
    ElementMenu,
    /// An empty note at the selection, then [`Event::OpenNote`].
    AddNote,
    /// The suggestion at the cursor or the nearest above it. One that is not in view is shown first, not accepted.
    Accept,
    Reject,
    NextSuggestion,
    PreviousSuggestion,
}

pub struct Canvas {
    /// 1.0 = the page at its real size on a 72 dpi scale times 1.25.
    pub zoom: f32,
    /// Dim everything but the paragraph being written, and keep the cursor's line in the middle.
    pub focus_mode: bool,
    /// What the page remembers between frames. Public only so that `Canvas { zoom, ..Default::default() }` works.
    #[doc(hidden)]
    pub state: Box<State>,
}

impl Default for Canvas {
    fn default() -> Self {
        Canvas { zoom: 1.0, focus_mode: false, state: Box::default() }
    }
}

impl Canvas {
    /// Fills the space it is given: desk, pages, cursor, popups.
    pub fn show(&mut self, ui: &mut Ui, s: &mut Session) -> Vec<Event> {
        self.state.show(ui, s, &mut self.zoom, self.focus_mode)
    }
    /// Next frame: scroll to the cursor and take the keyboard.
    pub fn reveal(&mut self) {
        self.state.reveal();
    }
    /// What Return would accept from the open Autocomplete list, for the status bar.
    pub fn completion(&self) -> Option<&str> {
        self.state.completion()
    }
    /// Open the Element Menu at the cursor.
    pub fn open_element_menu(&mut self) {
        self.state.want_menu = true;
        self.state.reveal();
    }
    /// Do what a key on the page does. Events come out of the next [`Canvas::show`].
    pub fn command(&mut self, c: Command, s: &mut Session, ctx: &egui::Context) {
        self.state.command(c, s, ctx);
        ctx.request_repaint();
    }
    /// Put the cursor at the next (or previous) suggestion and show it. False when there is none on the page.
    pub fn next_suggestion(&mut self, s: &mut Session, forward: bool) -> bool {
        self.state.go_to_suggestion(s, forward)
    }
    /// The suggestion ⌘Return and ⌘⌫ act on.
    pub fn active_suggestion(&self, s: &Session) -> Option<u64> {
        suggest::at_cursor(s)
    }
}
