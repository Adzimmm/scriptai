//! Script Info, Export, Import and Settings.

mod export;
#[cfg(all(test, unix))]
mod hand;
mod import;
mod info;
mod settings;
#[cfg(all(test, unix))]
mod tests;

pub use export::ExportSheet;
pub use import::ImportReview;
pub use info::ScriptInfo;
pub use settings::SettingsSheet;

use sa_session::SendTo;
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

pub enum Outcome {
    Cancel,
    /// Checked by the writer: becomes a new script.
    Open(Import),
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
    /// Panels of glass over a light of the writer's colour.
    pub glass: bool,
    pub ambience: [u8; 3],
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
            glass: false,
            ambience: crate::settings::LIGHTS[0].1,
            chatgpt: false,
            writer: String::new(),
            letter: false,
            zoom: 1.0,
            map: true,
            assistant: true,
        }
    }
}

/// A label in a column `width` wide with its control beside it.
fn labelled<R>(ui: &mut egui::Ui, label: &str, width: f32, add: impl FnOnce(&mut egui::Ui) -> R) -> R {
    let p = sa_kit::pal(ui);
    ui.horizontal(|ui| {
        ui.set_min_height(sa_kit::CONTROL);
        ui.spacing_mut().item_spacing.x = 0.0;
        let g = sa_kit::line(ui, label, sa_kit::font(sa_kit::Face::Regular, 13.0), p.ink2, width - 8.0);
        let (r, _) = ui.allocate_exact_size(egui::vec2(width, g.size().y), egui::Sense::hover());
        ui.painter().galley(r.min, g, p.ink2);
        ui.spacing_mut().item_spacing.x = 8.0;
        add(ui)
    })
    .inner
}

/// The part of a sheet inside `rect`, top down.
fn part<R>(ui: &mut egui::Ui, rect: egui::Rect, add: impl FnOnce(&mut egui::Ui) -> R) -> R {
    let l = egui::Layout::top_down(egui::Align::Min);
    ui.scope_builder(egui::UiBuilder::new().max_rect(rect).layout(l), add).inner
}

/// A name inside a sentence.
fn short(t: &str) -> String {
    if t.chars().count() <= 24 {
        t.to_owned()
    } else {
        t.chars().take(22).collect::<String>().trim_end().to_owned() + "…"
    }
}
