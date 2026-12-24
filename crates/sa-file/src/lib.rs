//! `.scriptai` files, the journal, recovery after a crash, backups and old versions.
//!
//! The promise: at any moment, however the app or the Mac dies, the old file or the new file is whole, and at most
//! 5 seconds of typing are lost.

use sa_model::Project;
use serde::{Deserialize, Serialize};
use std::path::PathBuf;
use std::sync::Arc;

mod extras;
mod format;
mod journal;
mod load;
mod recovery;
mod save;
mod store;
mod templates;
#[cfg(test)]
mod tests;
mod util;

pub use journal::Journal;
pub use load::load;
pub use recovery::{Unsaved, find_unsaved, ignore, recover};
pub use save::{changed_outside, save};
pub use store::{Recent, add_recent, back_up, recents};
pub use templates::{Own, SET as TEMPLATE_SET, add_templates, remove_template, templates};

/// `major.minor` of the file format. A larger major is opened read only.
pub const FORMAT: (u32, u32) = (1, 0);
pub const EXTENSION: &str = "scriptai";

#[derive(Debug, thiserror::Error)]
pub enum FileError {
    #[error("{0}")]
    Io(#[from] std::io::Error),
    #[error("The disk is full.")]
    DiskFull,
    #[error("This is not a ScriptAI file.")]
    NotOurs,
    #[error("The file is too damaged to open.")]
    Damaged,
}

/// An old version of the script, kept inside the file.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Version {
    pub id: u64,
    /// The writer's name for it, or why the app made it ("Before accepting AI text").
    pub name: String,
    /// Made by the app. The last 50 are kept; the writer's own are never removed.
    pub auto: bool,
    /// Seconds since 1970, UTC.
    pub time: i64,
    pub pages: u32,
    pub project: Arc<Project>,
}

/// Everything in one `.scriptai` file.
#[derive(Clone, Debug, PartialEq)]
pub struct Bundle {
    pub project: Project,
    /// Oldest first.
    pub versions: Vec<Arc<Version>>,
    /// Waiting AI suggestions, as sa-session wrote them (opaque here).
    pub suggestions: serde_json::Value,
    /// Pictures on the Idea Board: file name and bytes.
    pub media: Vec<(String, Arc<Vec<u8>>)>,
}

impl Bundle {
    pub fn new(project: Project) -> Self {
        Bundle { project, versions: Vec::new(), suggestions: serde_json::Value::Null, media: Vec::new() }
    }
}

/// What the file looked like when we last read or wrote it, to notice another program changing it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Stamp {
    pub len: u64,
    /// Nanoseconds since 1970.
    pub modified: i128,
    /// SHA-256 of the whole file, hex.
    pub hash: String,
}

#[derive(Clone, Debug)]
pub struct Opened {
    pub bundle: Bundle,
    pub stamp: Option<Stamp>,
    /// Made by a newer ScriptAI: may be read, not saved over.
    pub read_only: bool,
    /// Parts that were damaged and what was done, in plain English. Not empty = open it as "<name> (recovered)".
    pub repaired: Vec<String>,
}

/// Where the app keeps its own files: `~/Library/Application Support/ScriptAI`, `%APPDATA%\ScriptAI`, or `$SCRIPTAI_HOME` (tests, trials).
#[derive(Clone, Debug)]
pub struct Home(pub PathBuf);

/// Where the writer's files go unless they pick another place: `Documents/ScriptAI`, or `$SCRIPTAI_OUT`.
pub fn documents() -> PathBuf {
    std::env::var_os("SCRIPTAI_OUT")
        .map(PathBuf::from)
        .unwrap_or_else(|| dirs::document_dir().or_else(dirs::home_dir).unwrap_or_default().join("ScriptAI"))
}

impl Home {
    pub fn locate() -> Home {
        Home(
            std::env::var_os("SCRIPTAI_HOME")
                .map(PathBuf::from)
                .unwrap_or_else(|| dirs::data_dir().unwrap_or_default().join("ScriptAI")),
        )
    }
    pub fn recovery(&self) -> PathBuf {
        self.0.join("recovery")
    }
    pub fn backups(&self) -> PathBuf {
        self.0.join("Backups")
    }
    /// The writer's own templates.
    pub fn templates(&self) -> PathBuf {
        self.0.join("Templates")
    }
}
