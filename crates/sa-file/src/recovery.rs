//! Finding and rebuilding work that was never saved.

use crate::journal::{self, Entry, Header};
use crate::{Bundle, FileError, Home, Opened, load, store, util};
use sa_model::{Para, Project};
use std::collections::HashMap;
use std::fs::{self, File};
use std::io::Read;
use std::path::{Path, PathBuf};

const CAP: u64 = 512 << 20;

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

struct Replayed {
    project: Project,
    path: Option<PathBuf>,
    title: String,
    last_ms: i64,
    /// Lines after a broken one were left out (not counting a torn last line, which is normal after a crash).
    cut: bool,
}

/// The journal's bytes, unless a running ScriptAI holds it. The lock goes away with the process however it ends, so
/// a reused process number cannot fool this.
fn read_free(journal: &Path) -> Result<(File, Vec<u8>), FileError> {
    let mut f = File::open(journal)?;
    if matches!(f.try_lock(), Err(fs::TryLockError::WouldBlock)) {
        return Err(std::io::Error::other("This script is open in ScriptAI.").into());
    }
    // the writer may have put a new file under this name while we were getting the lock
    if same_file::Handle::from_file(f.try_clone()?)? != same_file::Handle::from_path(journal)? {
        return Err(std::io::Error::other("This script is open in ScriptAI.").into());
    }
    let mut data = Vec::new();
    (&mut f).take(CAP).read_to_end(&mut data)?;
    Ok((f, data))
}

fn replay(data: &[u8]) -> Option<Replayed> {
    let mut lines = data.split(|&b| b == b'\n').filter(|l| !l.is_empty());
    let header: Header = serde_json::from_slice(journal::read_line(lines.next()?)?).ok()?;
    let mut r = Replayed {
        project: header.project.into_owned(),
        path: header.path.map(|p| p.into_owned()),
        title: header.title.into_owned(),
        last_ms: header.time,
        cut: false,
    };
    while let Some(line) = lines.next() {
        let entry = journal::read_line(line).and_then(|j| serde_json::from_slice::<Entry>(j).ok());
        match entry {
            Some(e) if journal::apply_checked(&mut r.project, &e.t) => r.last_ms = e.time,
            _ => {
                r.cut = lines.next().is_some();
                break;
            }
        }
    }
    if r.title.is_empty() {
        r.title = r.project.side.title_page.title.trim().to_owned();
    }
    Some(r)
}

/// Paragraphs added, changed, removed or moved.
fn differing(new: &[Para], old: &[Para]) -> usize {
    let mut left: HashMap<_, _> = old.iter().map(|p| (p.id, p)).collect();
    let changed = new.iter().filter(|p| left.remove(&p.id) != Some(*p)).count();
    match changed + left.len() {
        0 => new.iter().zip(old).filter(|(a, b)| a.id != b.id).count(),
        n => n,
    }
}

/// How much the journal has that its file does not, or None when there is nothing to recover.
fn newer(r: &Replayed) -> Option<usize> {
    let p = &r.project;
    match r.path.as_ref().and_then(|path| load(path).ok()) {
        Some(file) => {
            let f = &file.bundle.project;
            let n = differing(&p.paras, &f.paras);
            (n > 0 || p.side != f.side).then_some(n)
        }
        None => {
            // an untouched new script is not worth asking about
            let blank = r.path.is_none() && p.paras.iter().all(|x| x.is_blank()) && p.side.title_page.is_empty();
            (!blank).then_some(p.paras.len())
        }
    }
}

fn journals(home: &Home) -> Vec<PathBuf> {
    let Ok(dir) = fs::read_dir(home.recovery()) else { return Vec::new() };
    dir.flatten().map(|e| e.path()).filter(|p| p.extension().is_some_and(|x| x == journal::EXTENSION)).collect()
}

/// Journals left by a crash (not those of a ScriptAI that is still running), newest first.
pub fn find_unsaved(home: &Home) -> Vec<Unsaved> {
    let mut out = Vec::new();
    for journal in journals(home) {
        let Ok((lock, data)) = read_free(&journal) else { continue };
        // one that cannot be read at all is left where it is, for a person to look at
        let Some(r) = replay(&data) else { continue };
        match newer(&r) {
            Some(paragraphs) => out.push(Unsaved {
                journal,
                title: r.title,
                path: r.path,
                last: r.last_ms.div_euclid(1000),
                paragraphs,
            }),
            // a broken line may hide newer work, so only a clean journal is thrown away
            None if !r.cut => {
                let _ = fs::remove_file(&journal);
            }
            None => {}
        }
        drop(lock);
    }
    out.sort_by_key(|u| std::cmp::Reverse(u.last));
    out
}

/// Old journals of this script that hold nothing the new one does not.
pub(crate) fn drop_superseded(home: &Home, project: &Project, keep: &Path) {
    let prefix = format!("{}-", util::safe_name(&project.uid));
    for journal in journals(home) {
        let same = journal.file_name().is_some_and(|n| n.to_string_lossy().starts_with(&prefix));
        if same
            && journal != keep
            && let Ok((_lock, data)) = read_free(&journal)
            && let Some(r) = replay(&data)
            && !r.cut
            && r.project.paras == project.paras
            && r.project.side == project.side
        {
            let _ = fs::remove_file(&journal);
        }
    }
}

/// Rebuild the script from its journal, with the old versions of its file when there is one.
pub fn recover(u: &Unsaved) -> Result<Opened, FileError> {
    let (_lock, data) = read_free(&u.journal)?;
    let r = replay(&data).ok_or(FileError::Damaged)?;
    let mut repaired = Vec::new();
    if r.cut {
        repaired.push("The record of changes was damaged. The changes after the damage were left out.".to_owned());
    }
    let mut bundle = Bundle::new(r.project);
    let mut read_only = false;
    if let Some(path) = &r.path {
        match load(path) {
            Ok(file) => {
                bundle.versions = file.bundle.versions;
                bundle.suggestions = file.bundle.suggestions;
                bundle.media = file.bundle.media;
                read_only = file.read_only;
                repaired.extend(file.repaired);
                // somebody went on working in the file after the crash: this older work must not go over it
                if file.stamp.is_some_and(|t| t.modified / 1_000_000 > i128::from(r.last_ms) + 2000) {
                    repaired
                        .push("The file was saved again after this work, so this opens as a script of its own.".into());
                }
            }
            Err(_) => {
                repaired.push("The file could not be read, so old versions and pictures are not included.".to_owned())
            }
        }
    }
    // no stamp: what we rebuilt is not what is on disk, so it counts as not saved
    Ok(Opened { bundle, stamp: None, read_only, repaired })
}

/// The writer pressed Ignore: the journal moves to Backups, it is not deleted.
pub fn ignore(home: &Home, u: &Unsaved) -> Result<(), FileError> {
    let (_lock, data) = read_free(&u.journal)?;
    let uid = replay(&data).map(|r| r.project.uid).unwrap_or_default();
    store::keep_journal(home, &u.journal, &uid)
}
