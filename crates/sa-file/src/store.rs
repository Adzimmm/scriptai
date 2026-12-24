//! Backups and the Recent files list.

use crate::util::{self, Temp, file_error};
use crate::{FileError, Home};
use chrono::{Local, NaiveDateTime};
use serde::{Deserialize, Serialize};
use std::collections::HashSet;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

const STAMP: &str = "%Y-%m-%d %H.%M.%S";
const KEEP_LAST: usize = 20;
const KEEP_DAYS: i64 = 30;
const KEEP_BYTES: u64 = 500_000_000;
const RECENTS: usize = 20;

/// A name in `dir` that is not taken: "<date time>.<ext>", then "<date time> 2.<ext>".
fn free_name(dir: &Path, time: NaiveDateTime, ext: &str) -> PathBuf {
    let stamp = time.format(STAMP);
    let mut to = dir.join(format!("{stamp}.{ext}"));
    let mut n = 2;
    while to.exists() {
        to = dir.join(format!("{stamp} {n}.{ext}"));
        n += 1;
    }
    to
}

/// Copy the file as it is on disk to Backups before it is replaced: the last 20 and one a day for 30 days for each
/// project, 500 MB in all.
pub fn back_up(home: &Home, path: &Path, uid: &str) -> Result<(), FileError> {
    if !path.exists() {
        return Ok(());
    }
    let dir = home.backups().join(util::safe_name(uid));
    fs::create_dir_all(&dir).map_err(file_error)?;
    let now = Local::now().naive_local();
    let to = free_name(&dir, now, crate::EXTENSION);
    let mut temp = Temp(util::temp_beside(&to), false);
    // clones on APFS
    fs::copy(path, &temp.0).map_err(file_error)?;
    fs::rename(&temp.0, &to).map_err(file_error)?;
    temp.1 = true;
    prune(home, &dir, &to, now, KEEP_BYTES);
    Ok(())
}

pub(crate) fn keep_journal(home: &Home, journal: &Path, uid: &str) -> Result<(), FileError> {
    let dir = home.backups().join(util::safe_name(uid));
    fs::create_dir_all(&dir).map_err(file_error)?;
    let to = free_name(&dir, Local::now().naive_local(), crate::journal::EXTENSION);
    if fs::rename(journal, &to).is_err() {
        fs::copy(journal, &to).map_err(file_error)?;
        fs::remove_file(journal).map_err(file_error)?;
    }
    Ok(())
}

/// The time in a backup's name. The file's own date is no use: a clone keeps the original's.
fn time_of(path: &Path) -> Option<NaiveDateTime> {
    let name = path.file_stem()?.to_str()?;
    NaiveDateTime::parse_from_str(name.get(..19)?, STAMP).ok()
}

/// Our backups in one folder, newest first. Other files are never touched.
fn listed(dir: &Path) -> Vec<(NaiveDateTime, u64, PathBuf)> {
    let Ok(read) = fs::read_dir(dir) else { return Vec::new() };
    let mut out: Vec<_> =
        read.flatten().filter_map(|e| Some((time_of(&e.path())?, e.metadata().ok()?.len(), e.path()))).collect();
    // " 10" must sort after " 9"
    out.sort_by(|a, b| (b.0, b.2.as_os_str().len(), &b.2).cmp(&(a.0, a.2.as_os_str().len(), &a.2)));
    out
}

pub(crate) fn prune(home: &Home, project: &Path, newest: &Path, now: NaiveDateTime, cap: u64) {
    let mut days = HashSet::new();
    let copies = listed(project).into_iter().filter(|b| b.2.extension().is_some_and(|x| x == crate::EXTENSION));
    for (i, (time, _, path)) in copies.enumerate() {
        // the newest of each day, going back
        let daily = (now.date() - time.date()).num_days() < KEEP_DAYS && days.insert(time.date());
        if i >= KEEP_LAST && !daily && path != newest {
            let _ = fs::remove_file(path);
        }
    }
    let Ok(folders) = fs::read_dir(home.backups()) else { return };
    let mut all: Vec<_> = folders.flatten().flat_map(|d| listed(&d.path())).collect();
    all.sort_by_key(|b| b.0);
    let mut total: u64 = all.iter().map(|b| b.1).sum();
    for (_, len, path) in all {
        if total <= cap {
            break;
        }
        if path != newest && fs::remove_file(path).is_ok() {
            total -= len;
        }
    }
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

static RECENT: Mutex<()> = Mutex::new(());

fn stored(file: &Path) -> Vec<Recent> {
    let Ok(data) = fs::read(file) else { return Vec::new() };
    let mut list: Vec<Recent> = serde_json::from_slice(&data).unwrap_or_default();
    list.sort_by_key(|r| std::cmp::Reverse(r.time));
    list
}

fn gone(path: &Path) -> bool {
    matches!(fs::metadata(path), Err(e) if e.kind() == io::ErrorKind::NotFound)
}

/// Newest first, at most 20, without files that are gone.
pub fn recents(home: &Home) -> Vec<Recent> {
    stored(&home.0.join("recent.json")).into_iter().filter(|r| !gone(&r.path)).take(RECENTS).collect()
}

pub fn add_recent(home: &Home, r: Recent) {
    let _one = RECENT.lock().unwrap_or_else(|p| p.into_inner());
    let file = home.0.join("recent.json");
    let mut list = stored(&file);
    list.retain(|x| x.path != r.path);
    list.insert(0, r);
    list.sort_by_key(|r| std::cmp::Reverse(r.time));
    // files on a drive that is unplugged stay listed for when it is back, but never push out ones that are here
    let mut here = 0;
    let mut away = 0;
    list.retain(|r| {
        let n = if gone(&r.path) { &mut away } else { &mut here };
        *n += 1;
        *n <= RECENTS
    });
    if fs::create_dir_all(&home.0).is_ok() {
        // the list is only a convenience: a full disk must not stop the writer
        let _ = serde_json::to_vec(&list).map(|d| util::atomic_write(&file, &d));
    }
}
