//! Script Info, Export, Import and Settings.

use egui::{Context, Ui};
use sa_ai::{Brain, Runner};
use sa_session::{SendTo, Session};
use sa_text::Import;
use serde::{Deserialize, Serialize};
use std::path::PathBuf;

pub enum Event {
    /// The cursor was moved ("Show" in Format Check): close the sheet and scroll to it.
    Reveal,
    /// Open this old version as a script of its own.
    OpenCopy(u64),
    /// The folder dialog for the export; answer with [`ExportSheet::set_folder`].
    PickFolder,
    /// The file is written: show it in Finder.
    Written(PathBuf),
    /// The file is written: open the other app.
    SendTo(SendTo, PathBuf),
}

#[derive(Default)]
pub struct ScriptInfo {
    pub open: bool,
}

impl ScriptInfo {
    pub fn show(&mut self, _ctx: &Context, _s: &mut Session) -> Vec<Event> {
        Vec::new()
    }
    /// ⇧⌘S: open with the cursor in the version's name.
    pub fn name_version(&mut self) {
        self.open = true;
    }
}

#[derive(Default)]
pub struct ExportSheet {
    pub open: bool,
}

impl ExportSheet {
    pub fn show(&mut self, _ctx: &Context, _s: &mut Session) -> Vec<Event> {
        Vec::new()
    }
    pub fn set_folder(&mut self, _dir: PathBuf) {}
}

pub enum Outcome {
    Cancel,
    /// Checked by the writer: becomes a new script.
    Open(Import),
}

/// The import screen; fills the window.
pub struct ImportReview {}

impl ImportReview {
    pub fn new(_i: Import) -> Self {
        ImportReview {}
    }
    pub fn show(&mut self, _ui: &mut Ui, _runner: &Runner, _brain: Brain, _buttons: bool) -> Option<Outcome> {
        None
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Look {
    #[default]
    Mac,
    Light,
    Dark,
}

/// What the app remembers between runs.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Prefs {
    pub malay: bool,
    pub look: Look,
    pub chatgpt: bool,
    /// The writer's name for new title pages.
    pub writer: String,
    pub letter: bool,
    pub zoom: f32,
    pub map: bool,
    pub assistant: bool,
}

impl Default for Prefs {
    fn default() -> Self {
        Prefs {
            malay: false,
            look: Look::Mac,
            chatgpt: false,
            writer: String::new(),
            letter: false,
            zoom: 1.0,
            map: true,
            assistant: true,
        }
    }
}

#[derive(Default)]
pub struct SettingsSheet {
    pub open: bool,
}

impl SettingsSheet {
    pub fn show(&mut self, _ctx: &Context, _p: &mut Prefs, _runner: &Runner) {}
}
