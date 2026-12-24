//! Opening, saving, versions, the journal. Saving runs on its own thread; [`Session::tick`] picks up the result.

use crate::Session;
use chrono::{Datelike, Local, TimeZone};
use sa_file::{Bundle, FileError, Home, Journal, Opened, Stamp, Version};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::mpsc::{Receiver, TryRecvError};
use std::time::{Duration, Instant};

const AUTOSAVE: Duration = Duration::from_secs(60);
const AUTO_VERSIONS: usize = 50;

/// What the status bar says about the file.
#[derive(Clone, Debug, PartialEq)]
pub enum SaveState {
    /// No file yet: the work is in the journal only.
    NoName,
    Unsaved,
    Saving,
    /// When, seconds since 1970, UTC.
    Saved(i64),
    Failed(String),
    /// Another program changed the file: ask before saving over it.
    ChangedOutside,
    ReadOnly,
}

type Job = Receiver<Result<Stamp, String>>;

#[derive(Default)]
pub(crate) struct Saving {
    job: Option<(Job, u64)>,
    last: Option<i64>,
    error: Option<String>,
    outside: bool,
    changed_at: Option<Instant>,
    seen_revision: u64,
}

impl Session {
    /// A session for an opened file (`path` None: recovered without a name, or a copy).
    pub fn from_file(o: Opened, path: Option<PathBuf>) -> Session {
        let mut s = Session::new(o.bundle.project);
        s.versions = o.bundle.versions;
        s.media = o.bundle.media;
        s.suggestions = serde_json::from_value(o.bundle.suggestions).unwrap_or_default();
        s.next_suggestion = s.suggestions.iter().map(|x| x.id.max(x.job)).max().unwrap_or(0) + 1;
        s.read_only = o.read_only;
        s.stamp = o.stamp;
        if path.is_none() || s.stamp.is_none() {
            s.saved_revision = 0; // never saved as it is now
        }
        s.save.last = s.stamp.as_ref().map(|t| (t.modified / 1_000_000_000) as i64);
        s.path = path;
        s
    }

    /// Start keeping the journal. Call once, after opening or creating.
    pub fn start_journal(&mut self, home: &Home) -> Result<(), FileError> {
        self.journal = Some(Journal::start(home, &self.project, self.path.as_deref())?);
        Ok(())
    }

    fn bundle(&self) -> Bundle {
        Bundle {
            project: self.project.clone(),
            versions: self.versions.clone(),
            suggestions: serde_json::to_value(&self.suggestions).unwrap_or_default(),
            media: self.media.clone(),
        }
    }

    pub fn is_dirty(&self) -> bool {
        self.revision != self.saved_revision || self.extras_changed
    }

    pub fn save_state(&self) -> SaveState {
        if self.read_only {
            return SaveState::ReadOnly;
        }
        if self.path.is_none() {
            return SaveState::NoName;
        }
        if self.save.outside {
            return SaveState::ChangedOutside;
        }
        if self.save.job.is_some() {
            return SaveState::Saving;
        }
        if let Some(e) = &self.save.error {
            return SaveState::Failed(e.clone());
        }
        match self.save.last {
            Some(t) if !self.is_dirty() => SaveState::Saved(t),
            _ => SaveState::Unsaved,
        }
    }

    /// The last time the file was written, even when there are newer changes.
    pub fn saved_at(&self) -> Option<i64> {
        self.save.last
    }

    /// ⌘S. False when there is no file yet (ask for a name, then [`Session::save_as`]) or it may not be written.
    pub fn save(&mut self) -> bool {
        let Some(path) = self.path.clone() else { return false };
        if self.read_only || self.save.job.is_some() {
            return !self.read_only;
        }
        if self.stamp.as_ref().is_some_and(|s| sa_file::changed_outside(&path, s)) {
            self.save.outside = true;
            return false;
        }
        self.write(path);
        true
    }

    /// Save to a new file, or over a file another program changed (the writer said so).
    pub fn save_as(&mut self, path: PathBuf) {
        self.read_only = false;
        self.save.outside = false;
        self.path = Some(path.clone());
        self.write(path);
    }

    fn write(&mut self, path: PathBuf) {
        let bundle = self.bundle();
        let (tx, rx) = std::sync::mpsc::channel();
        self.save.error = None;
        self.save.job = Some((rx, self.revision));
        self.extras_changed = false;
        let home = Home::locate();
        std::thread::spawn(move || {
            let _ = sa_file::back_up(&home, &path, &bundle.project.uid);
            let _ = tx.send(sa_file::save(&path, &bundle).map_err(|e| e.to_string()));
        });
    }

    /// Wait for a save that is running (quitting, exporting).
    pub fn finish_saving(&mut self) -> Result<(), String> {
        if let Some((rx, rev)) = self.save.job.take() {
            let r = rx.recv().unwrap_or_else(|_| Err("Saving stopped.".into()));
            self.saved(r, rev);
        }
        self.save.error.clone().map_or(Ok(()), Err)
    }

    fn saved(&mut self, r: Result<Stamp, String>, rev: u64) {
        match r {
            Ok(stamp) => {
                self.save.last = Some((stamp.modified / 1_000_000_000) as i64);
                self.stamp = Some(stamp);
                self.saved_revision = rev;
                self.save.outside = false;
                if rev == self.revision
                    && let Some(j) = &mut self.journal
                {
                    j.saved(&self.project, self.path.as_deref());
                }
            }
            Err(e) => {
                self.save.error = Some(e);
                self.extras_changed = true;
            }
        }
    }

    /// Call every frame, and at least once a second while there are unsaved changes: autosave after 60 seconds.
    pub fn tick(&mut self) {
        let mut done = None;
        if let Some((rx, rev)) = &self.save.job {
            match rx.try_recv() {
                Ok(r) => done = Some((r, *rev)),
                Err(TryRecvError::Disconnected) => done = Some((Err("Saving stopped.".into()), *rev)),
                Err(TryRecvError::Empty) => {}
            }
        }
        if let Some((r, rev)) = done {
            self.save.job = None;
            self.saved(r, rev);
        }
        if !self.is_dirty() {
            self.save.changed_at = None;
        } else if self.save.changed_at.is_none() || self.save.seen_revision == 0 {
            self.save.changed_at = Some(Instant::now());
            self.save.seen_revision = self.revision;
        }
        let due = self.save.changed_at.is_some_and(|t| t.elapsed() >= AUTOSAVE);
        if due && self.path.is_some() && !self.save.outside {
            self.save.changed_at = Some(Instant::now());
            self.save();
        }
    }

    /// Closing on purpose: the journal is not needed any more.
    pub fn close(mut self) {
        let _ = self.finish_saving();
        if let Some(j) = self.journal.take() {
            j.close();
        }
    }

    // ---- versions ------------------------------------------------------------------------------------------------

    /// Oldest first.
    pub fn versions(&self) -> &[Arc<Version>] {
        &self.versions
    }

    /// Keep the script as it is now. `auto` for the app's own ("Before accepting AI text").
    pub fn keep_version(&mut self, name: &str, auto: bool) {
        let same = |v: &Version| v.project.paras == self.project.paras && v.project.side == self.project.side;
        if auto && self.versions.last().is_some_and(|v| same(v)) {
            return;
        }
        let v = Version {
            id: self.versions.iter().map(|v| v.id).max().unwrap_or(0) + 1,
            name: name.to_owned(),
            auto,
            time: chrono::Utc::now().timestamp(),
            pages: self.layout().pages.len() as u32,
            project: Arc::new(self.project.clone()),
        };
        self.versions.push(Arc::new(v));
        while self.versions.iter().filter(|v| v.auto).count() > AUTO_VERSIONS {
            if let Some(i) = self.versions.iter().position(|v| v.auto) {
                self.versions.remove(i);
            }
        }
        self.extras_changed = true;
    }

    /// Go back to a version. The script as it is now is kept first, and one Undo brings it back.
    pub fn restore_version(&mut self, id: u64) -> bool {
        let Some(v) = self.versions.iter().find(|v| v.id == id).cloned() else { return false };
        self.keep_version("Before restoring a version", true);
        let old = self.project.paras.clone();
        let changes = vec![
            sa_model::Change::Paras(sa_model::Splice { at: 0, removed: old, inserted: v.project.paras.clone() }),
            sa_model::Change::Side { before: self.project.side.clone(), after: v.project.side.clone() },
        ];
        self.commit("Restore version", changes, Default::default(), false);
        true
    }

    /// A version as a script of its own (new uid, no file).
    pub fn version_copy(&self, id: u64) -> Option<sa_model::Project> {
        let v = self.versions.iter().find(|v| v.id == id)?;
        let mut p = (*v.project).clone();
        p.uid = new_uid();
        Some(p)
    }

    // ---- pictures ------------------------------------------------------------------------------------------------

    pub fn picture(&self, name: &str) -> Option<&Arc<Vec<u8>>> {
        self.media.iter().find(|(n, _)| n == name).map(|(_, b)| b)
    }

    /// Keep a picture in the script's file. Returns the name to refer to it by.
    pub fn add_picture(&mut self, file_name: &str, bytes: Vec<u8>) -> String {
        let (stem, ext) = file_name.rsplit_once('.').unwrap_or((file_name, "png"));
        let mut name = format!("{stem}.{ext}");
        let mut n = 2;
        while self.media.iter().any(|(m, _)| *m == name) {
            name = format!("{stem} {n}.{ext}");
            n += 1;
        }
        self.media.push((name.clone(), Arc::new(bytes)));
        self.extras_changed = true;
        name
    }
}

/// A random name for a new project.
pub(crate) fn new_uid() -> String {
    use std::hash::{BuildHasher, Hasher};
    let part = || std::collections::hash_map::RandomState::new().build_hasher().finish();
    format!("{:016x}{:016x}", part(), part())
}

/// A time for a list: ("Today", "22:40"), ("Yesterday", "20:14"), ("12 Dec", "09:10"), ("3 Mar 2025", "11:02").
/// "Today" and "Yesterday" are for `tr()`.
pub fn when(time: i64) -> (String, String) {
    let Some(t) = Local.timestamp_opt(time, 0).single() else { return (String::new(), String::new()) };
    let days = (Local::now().date_naive() - t.date_naive()).num_days();
    let day = match days {
        0 => "Today".to_owned(),
        1 => "Yesterday".to_owned(),
        _ if t.year() == Local::now().year() => t.format("%-d %b").to_string(),
        _ => t.format("%-d %b %Y").to_string(),
    };
    (day, t.format("%H:%M").to_string())
}

/// Used by the app when the writer opens a file.
impl Session {
    pub fn open(path: &Path) -> Result<Session, FileError> {
        let o = sa_file::load(path)?;
        // a repaired file opens as a copy with no name: the damaged original is not touched
        let keep = o.repaired.is_empty();
        Ok(Session::from_file(o, keep.then(|| path.to_owned())))
    }
}
