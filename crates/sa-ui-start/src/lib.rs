//! The first screen: recover, start new, import, open.

use egui::Ui;
use sa_file::{Recent, Unsaved};
use sa_model::Template;
use std::path::PathBuf;

pub enum Event {
    New(Template),
    /// The Open dialog; also what "Choose file…" does (the app sorts out import or open by the file's type).
    Choose,
    Open(PathBuf),
    /// Text the writer pasted, to become a new script.
    PasteText(String),
    Recover(usize),
    Ignore(usize),
    /// The BM / English switch.
    Language(sa_kit::Language),
    ShowFolder,
}

#[derive(Default)]
pub struct Start {}

impl Start {
    /// `problem`: why the last file could not be opened, in plain words.
    pub fn show(
        &mut self,
        _ui: &mut Ui,
        _unsaved: &[Unsaved],
        _recent: &[Recent],
        _problem: Option<&str>,
    ) -> Vec<Event> {
        Vec::new()
    }
}
