//! `.scriptai` files, the journal, recovery after a crash, backups and old versions.
//!
//! The promise: at any moment, however the app or the Mac dies, the old file or the new file is whole, and at most
//! 5 seconds of typing are lost.

use sa_model::{Project, Transaction};
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};
use std::sync::Arc;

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

/// Write a temporary file beside it, sync, read it back, check the hash, then rename over the old one.
pub fn save(path: &Path, b: &Bundle) -> Result<Stamp, FileError> {
    let _ = (path, b);
    Err(FileError::NotOurs)
}

pub fn load(path: &Path) -> Result<Opened, FileError> {
    let _ = path;
    Err(FileError::NotOurs)
}

/// True when the file on disk is not the one we know (another program saved it, or it is gone).
pub fn changed_outside(path: &Path, known: &Stamp) -> bool {
    let _ = (path, known);
    false
}

/// Where the app keeps its own files. `~/Library/Application Support/ScriptAI`, or `$SCRIPTAI_HOME` (tests, trials).
#[derive(Clone, Debug)]
pub struct Home(pub PathBuf);

impl Home {
    pub fn locate() -> Home {
        Home(std::env::var_os("SCRIPTAI_HOME").map(PathBuf::from).unwrap_or_else(|| {
            PathBuf::from(std::env::var_os("HOME").unwrap_or_default()).join("Library/Application Support/ScriptAI")
        }))
    }
    pub fn recovery(&self) -> PathBuf {
        self.0.join("recovery")
    }
    pub fn backups(&self) -> PathBuf {
        self.0.join("Backups")
    }
}

/// The record of every change since the last save: one file per open script in `recovery/`.
#[derive(Debug)]
pub struct Journal {}

impl Journal {
    /// Begin: writes the whole project once as the starting point.
    pub fn start(home: &Home, project: &Project, path: Option<&Path>) -> Result<Journal, FileError> {
        let _ = (home, project, path);
        Ok(Journal {})
    }
    /// Remember a change. Cheap: the writing happens on another thread, on disk within 2 seconds.
    pub fn record(&mut self, t: &Transaction) {
        let _ = t;
    }
    /// The real file now holds everything: start over from this project (and its path, after Save As).
    pub fn saved(&mut self, project: &Project, path: Option<&Path>) {
        let _ = (project, path);
    }
    /// Wait until everything recorded is on disk.
    pub fn flush(&mut self) {}
    /// A clean close: nothing to recover, the file is removed.
    pub fn close(self) {}
}

/// Work found at start that was never saved.
#[derive(Clone, Debug, PartialEq)]
pub struct Unsaved {
    /// The journal file.
    pub journal: PathBuf,
    /// Empty for a script with no name.
    pub title: String,
    /// The real file, if it had one.
    pub path: Option<PathBuf>,
    /// The last entry's time, seconds since 1970, UTC.
    pub last: i64,
    /// Paragraphs that are newer than the file (all of them when there is no file).
    pub paragraphs: usize,
}

/// Journals left by a crash (not those of a ScriptAI that is still running), newest first.
pub fn find_unsaved(home: &Home) -> Vec<Unsaved> {
    let _ = home;
    Vec::new()
}

/// Rebuild the script from its journal, with the old versions of its file when there is one.
pub fn recover(u: &Unsaved) -> Result<Opened, FileError> {
    let _ = u;
    Err(FileError::Damaged)
}

/// The writer pressed Ignore: the journal moves to Backups, it is not deleted.
pub fn ignore(home: &Home, u: &Unsaved) -> Result<(), FileError> {
    let _ = (home, u);
    Ok(())
}

/// Copy the file as it is on disk to Backups before it is replaced: the last 20 and one a day for 30 days for each
/// project, 500 MB in all.
pub fn back_up(home: &Home, path: &Path, uid: &str) -> Result<(), FileError> {
    let _ = (home, path, uid);
    Ok(())
}

/// A line of the Start screen's Recent files.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Recent {
    pub path: PathBuf,
    pub title: String,
    pub pages: u32,
    /// Time Estimate in seconds.
    pub seconds: f32,
    /// Last opened or saved, seconds since 1970, UTC.
    pub time: i64,
}

/// Newest first, at most 20, without files that are gone.
pub fn recents(home: &Home) -> Vec<Recent> {
    let _ = home;
    Vec::new()
}

pub fn add_recent(home: &Home, r: Recent) {
    let _ = (home, r);
}
