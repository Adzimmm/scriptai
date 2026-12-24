//! The record of every change since the last save.
//!
//! One line each: a checksum, a space, JSON. The first line is the whole project, the others are transactions. A
//! thread writes them; it keeps its own copy of the project so that after any write error it can start the file over.

use crate::util::{self, Temp};
use crate::{FileError, Home, recovery};
use sa_model::{Change, Project, Transaction};
use serde::{Deserialize, Serialize};
use std::borrow::Cow;
use std::fs::{self, File, OpenOptions};
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender, channel};
use std::sync::{Arc, Mutex};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

pub(crate) const EXTENSION: &str = "journal";
/// How long changes are gathered before they are written and synced.
const BATCH: Duration = Duration::from_millis(800);
const RETRY: Duration = Duration::from_secs(2);
/// A journal this long is started over from the current project.
const COMPACT: u64 = 16 << 20;

#[derive(Serialize, Deserialize)]
pub(crate) struct Header<'a> {
    pub v: u32,
    pub uid: Cow<'a, str>,
    pub pid: u32,
    pub path: Option<Cow<'a, Path>>,
    pub title: Cow<'a, str>,
    /// Milliseconds since 1970, UTC.
    pub time: i64,
    pub project: Cow<'a, Project>,
}

#[derive(Serialize, Deserialize)]
pub(crate) struct Entry<'a> {
    pub time: i64,
    pub t: Cow<'a, Transaction>,
}

fn push_line(out: &mut Vec<u8>, value: &impl Serialize) {
    let json = serde_json::to_vec(value).unwrap_or_default();
    out.extend_from_slice(util::short(&json, 8).as_bytes());
    out.push(b' ');
    out.extend(json);
    out.push(b'\n');
}

/// The JSON of a line, when its checksum is right.
pub(crate) fn read_line(line: &[u8]) -> Option<&[u8]> {
    let (sum, rest) = line.split_at_checked(8)?;
    let json = rest.strip_prefix(b" ")?;
    (util::short(json, 8).as_bytes() == sum).then_some(json)
}

/// Apply only what fits: a splice past the end would panic.
pub(crate) fn apply_checked(p: &mut Project, t: &Transaction) -> bool {
    let mut next = p.clone();
    for c in &t.changes {
        if let Change::Paras(s) = c {
            let fits = s.at.checked_add(s.removed.len()).is_some_and(|end| end <= next.paras.len());
            if !fits || !next.paras[s.at..].iter().zip(&s.removed).all(|(a, b)| a.id == b.id) {
                return false;
            }
        }
        c.apply(&mut next);
    }
    let inserted = t.changes.iter().filter_map(|c| match c {
        Change::Paras(s) => Some(&s.inserted),
        Change::Side { .. } => None,
    });
    for para in inserted.flatten() {
        next.next_id = next.next_id.max(para.max_id().saturating_add(1));
    }
    *p = next;
    true
}

enum Msg {
    Record(Box<Transaction>, i64),
    Saved(Box<Project>, Option<PathBuf>),
    Flush(Sender<()>),
    Close,
    Stop,
}

/// Open journals, so that a save can put them on disk first.
static OPEN: Mutex<Vec<(u64, String, Sender<Msg>)>> = Mutex::new(Vec::new());

pub(crate) fn flush_for(uid: &str) {
    let waiting: Vec<_> = OPEN
        .lock()
        .unwrap_or_else(|p| p.into_inner())
        .iter()
        .filter(|(_, u, _)| u == uid)
        .filter_map(|(_, _, tx)| {
            let (ack, done) = channel();
            tx.send(Msg::Flush(ack)).ok().map(|()| done)
        })
        .collect();
    for done in waiting {
        let _ = done.recv_timeout(Duration::from_secs(2));
    }
}

/// The record of every change since the last save: one file per open script in `recovery/`.
#[derive(Debug)]
pub struct Journal {
    tx: Sender<Msg>,
    thread: Option<JoinHandle<()>>,
    file: PathBuf,
    serial: u64,
    error: Arc<Mutex<Option<String>>>,
}

struct Writer {
    at: PathBuf,
    /// Locked for as long as we live: that is how others know this journal is in use.
    file: Option<File>,
    len: u64,
    project: Project,
    path: Option<PathBuf>,
    pending: Vec<u8>,
    stale: bool,
    error: Arc<Mutex<Option<String>>>,
}

impl Writer {
    /// Start the file over: the new one is complete and locked before it takes the old one's name.
    fn rewrite(&mut self) -> io::Result<()> {
        if let Some(dir) = self.at.parent() {
            fs::create_dir_all(dir)?;
        }
        let mut data = Vec::new();
        push_line(
            &mut data,
            &Header {
                v: 1,
                uid: Cow::Borrowed(&self.project.uid),
                pid: std::process::id(),
                path: self.path.as_deref().map(Cow::Borrowed),
                title: Cow::Borrowed(self.project.side.title_page.title.trim()),
                time: util::now_ms(),
                project: Cow::Borrowed(&self.project),
            },
        );
        let mut temp = Temp(util::temp_beside(&self.at), false);
        // Windows locks only a file that may also be read
        let mut f = OpenOptions::new().read(true).append(true).create_new(true).open(&temp.0)?;
        // a disk without locks still keeps the journal
        let _ = f.try_lock();
        f.write_all(&data)?;
        f.sync_all()?;
        fs::rename(&temp.0, &self.at)?;
        temp.1 = true;
        util::sync_dir(&self.at);
        self.len = data.len() as u64;
        self.file = Some(f);
        Ok(())
    }

    fn append(&mut self) -> io::Result<()> {
        let f = self.file.as_mut().ok_or(io::ErrorKind::NotFound)?;
        f.write_all(&self.pending)?;
        f.sync_all()?;
        self.len += self.pending.len() as u64;
        Ok(())
    }

    fn write(&mut self) {
        if self.pending.is_empty() && !self.stale {
            return;
        }
        // someone may have removed the folder: writing to the old handle would save nothing
        let start_over = self.stale || self.len > COMPACT || !self.at.exists();
        let result = if start_over { self.rewrite() } else { self.append() };
        // after an error the file may end in half a line, so only a whole new file will do
        self.stale = result.is_err();
        self.pending.clear();
        *self.error.lock().unwrap_or_else(|p| p.into_inner()) = result.err().map(|e| util::file_error(e).to_string());
    }

    fn run(mut self, rx: Receiver<Msg>) {
        let mut due: Option<Instant> = None;
        loop {
            let wait = match due {
                Some(t) => t.saturating_duration_since(Instant::now()),
                None if self.stale => RETRY,
                None => Duration::from_secs(3600),
            };
            match rx.recv_timeout(wait) {
                Ok(Msg::Record(t, time)) => {
                    apply_checked(&mut self.project, &t);
                    push_line(&mut self.pending, &Entry { time, t: Cow::Borrowed(&*t) });
                    let t = *due.get_or_insert_with(|| Instant::now() + BATCH);
                    if Instant::now() < t {
                        continue;
                    }
                }
                Ok(Msg::Saved(project, path)) => {
                    self.project = *project;
                    self.path = path;
                    self.stale = true;
                }
                Ok(Msg::Flush(ack)) => {
                    self.write();
                    due = None;
                    let _ = ack.send(());
                    continue;
                }
                Ok(Msg::Close) => {
                    self.file = None;
                    let _ = fs::remove_file(&self.at);
                    util::sync_dir(&self.at);
                    return;
                }
                Ok(Msg::Stop) | Err(RecvTimeoutError::Disconnected) => {
                    self.write();
                    return;
                }
                Err(RecvTimeoutError::Timeout) => {}
            }
            self.write();
            due = None;
        }
    }
}

impl Journal {
    /// Begin: writes the whole project once as the starting point. When it cannot be written the journal is still
    /// returned: it keeps trying, and [`Journal::error`] says why.
    pub fn start(home: &Home, project: &Project, path: Option<&Path>) -> Result<Journal, FileError> {
        static SERIAL: AtomicU64 = AtomicU64::new(1);
        let serial = SERIAL.fetch_add(1, Ordering::Relaxed);
        let name = format!("{}-{}", util::safe_name(&project.uid), std::process::id());
        let mut at = home.recovery().join(format!("{name}.{EXTENSION}"));
        // never over another journal: a second copy of the same script, or a crashed run with our process number
        let mut n = 2;
        while at.exists() {
            at = home.recovery().join(format!("{name}-{n}.{EXTENSION}"));
            n += 1;
        }
        let error = Arc::new(Mutex::new(None));
        let mut writer = Writer {
            at: at.clone(),
            file: None,
            len: 0,
            project: project.clone(),
            path: path.map(Path::to_owned),
            pending: Vec::new(),
            stale: true,
            error: error.clone(),
        };
        writer.write();
        if !writer.stale {
            recovery::drop_superseded(home, project, &at);
        }
        let (tx, rx) = channel();
        let thread = std::thread::Builder::new().name("journal".into()).spawn(move || writer.run(rx))?;
        OPEN.lock().unwrap_or_else(|p| p.into_inner()).push((serial, project.uid.clone(), tx.clone()));
        Ok(Journal { tx, thread: Some(thread), file: at, serial, error })
    }

    /// Remember a change. Cheap: the writing happens on another thread, on disk within 2 seconds.
    pub fn record(&mut self, t: &Transaction) {
        let _ = self.tx.send(Msg::Record(Box::new(t.clone()), util::now_ms()));
    }

    /// The real file now holds everything: start over from this project (and its path, after Save As).
    pub fn saved(&mut self, project: &Project, path: Option<&Path>) {
        let _ = self.tx.send(Msg::Saved(Box::new(project.clone()), path.map(Path::to_owned)));
    }

    /// Wait until everything recorded is on disk.
    pub fn flush(&mut self) {
        let (ack, done) = channel();
        if self.tx.send(Msg::Flush(ack)).is_ok() {
            let _ = done.recv_timeout(Duration::from_secs(10));
        }
    }

    /// A clean close: nothing to recover, the file is removed.
    pub fn close(mut self) {
        self.end(Msg::Close);
    }

    /// Why the journal is not being written, if it is not. The app can go on; it should tell the writer.
    pub fn error(&self) -> Option<String> {
        self.error.lock().unwrap_or_else(|p| p.into_inner()).clone()
    }

    /// The journal's own file.
    pub fn file(&self) -> &Path {
        &self.file
    }

    fn end(&mut self, last: Msg) {
        OPEN.lock().unwrap_or_else(|p| p.into_inner()).retain(|o| o.0 != self.serial);
        if let Some(t) = self.thread.take() {
            let _ = self.tx.send(last);
            let _ = t.join();
        }
    }
}

impl Drop for Journal {
    /// Dropped without `close`: keep the file, with everything in it.
    fn drop(&mut self) {
        self.end(Msg::Stop);
    }
}
