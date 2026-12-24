//! Around the page: toolbar, Script Map, Scene List, find, notes, status bar.

mod drag;
mod find;
mod map;
mod note;
mod parts;
mod scenes;
mod status;
mod toolbar;

pub use find::FindBar;
pub use map::ScriptMap;
pub use scenes::Scenes;
pub use status::{status_bar, status_bar_in};
pub use toolbar::toolbar;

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
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Chrome {
    pub view: View,
    pub map: bool,
    pub assistant: bool,
    /// Board, Breakdown and Characters are offered too.
    pub plan: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Event {
    /// The cursor was moved: show the Script view, scroll to it and give the page the keyboard.
    Reveal,
    ScriptInfo,
    Export,
    Find,
    Save,
    /// Another program changed the file: the writer chose to save over it.
    SaveOver,
    SaveAs,
}
