//! Runs a program: text in on stdin, lines out, with a time limit and a way to stop it at once.
//!
//! One thread per request and no others. The program's ends are sockets, not pipes, because a socket can be read with
//! a time limit: nothing can hold the thread, not even a stray process that keeps the other end open.

use crate::programs::{self, Lines, Seen};
use crate::{Brain, Event, Problem, Reply, Request, Runner, check, prompt};
use std::io::{ErrorKind, Read, Write};
use std::os::fd::OwnedFd;
use std::os::unix::net::UnixStream;
use std::os::unix::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::{Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};

/// How long a program that has given its answer may take to close.
const GOODBYE: Duration = Duration::from_secs(2);
const LONGEST: usize = 16 << 20;

/// Shared by the request's thread and the screen.
#[derive(Debug, Default)]
pub struct Control {
    cancelled: AtomicBool,
    /// The process group that is running. Set and cleared under the lock, so that no other process is ever hit.
    group: Mutex<Option<i32>>,
}

impl Control {
    pub fn cancel(&self) {
        self.cancelled.store(true, Ordering::SeqCst);
        if let Some(g) = *self.lock() {
            kill_group(g);
        }
    }
    fn is_cancelled(&self) -> bool {
        self.cancelled.load(Ordering::SeqCst)
    }
    fn lock(&self) -> MutexGuard<'_, Option<i32>> {
        self.group.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

fn kill_group(group: i32) {
    unsafe extern "C" {
        fn killpg(group: i32, signal: i32) -> i32;
    }
    const SIGKILL: i32 = 9;
    // SAFETY: a plain macOS call with two numbers; std has no way to stop a whole process group.
    unsafe { killpg(group, SIGKILL) };
}

/// A private folder for one request, gone when the request is. It never holds script text.
struct Folder(PathBuf);

impl Folder {
    fn new(work: &Path) -> std::io::Result<Folder> {
        use std::os::unix::fs::DirBuilderExt;
        static NEXT: AtomicU32 = AtomicU32::new(0);
        std::fs::create_dir_all(work)?;
        // what a crash left behind
        for e in std::fs::read_dir(work)?.flatten() {
            let old =
                e.metadata().and_then(|m| m.modified()).is_ok_and(|t| t.elapsed().is_ok_and(|d| d.as_secs() > 86_400));
            if old && e.file_name().to_string_lossy().starts_with("ask-") {
                let _ = std::fs::remove_dir_all(e.path());
            }
        }
        let p = work.join(format!("ask-{}-{}", std::process::id(), NEXT.fetch_add(1, Ordering::Relaxed)));
        let _ = std::fs::remove_dir_all(&p);
        std::fs::DirBuilder::new().recursive(true).mode(0o700).create(p.join("empty"))?;
        Ok(Folder(p.canonicalize()?))
    }
}

impl Drop for Folder {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

pub fn answer(
    runner: &Runner,
    brain: Brain,
    r: &Request,
    control: &Control,
    send: &impl Fn(Event),
) -> Result<Reply, Problem> {
    let deadline = Instant::now() + runner.limit;
    let program = programs::find(runner, brain).ok_or(Problem::NotInstalled(brain))?;
    let folder = Folder::new(&runner.work).map_err(|_| no_folder())?;
    let empty = folder.0.join("empty");
    let (system, schema) = (prompt::system(r.feature), prompt::schema(r));
    let command = || -> Result<Command, Problem> {
        Ok(match brain {
            Brain::Claude => programs::claude(&program, &empty, &system, &schema),
            Brain::ChatGpt => {
                let models = models(&program, &empty, control, deadline)?;
                let models = programs::without_tools(&models, &system).ok_or_else(|| {
                    Problem::Other("ScriptAI could not switch off ChatGPT's tools, so nothing was sent.".into())
                })?;
                let (m, s) = (folder.0.join("models.json"), folder.0.join("schema.json"));
                std::fs::write(&m, models)
                    .and_then(|()| std::fs::write(&s, schema.to_string()))
                    .map_err(|_| no_folder())?;
                programs::codex(&program, &empty, &m, &s)
            }
        })
    };
    let (reading, writing) = match brain {
        Brain::Claude => ("Claude is reading", "Claude is writing"),
        Brain::ChatGpt => ("ChatGPT is reading", "ChatGPT is writing"),
    };
    let body = prompt::body(r);
    let mut wrong = String::new();
    for last in [false, true] {
        let input = match last {
            false => body.clone(),
            true => format!("{body}\n\nYour last answer could not be used: {wrong}. Answer again, in the agreed form."),
        };
        send(Event::Status(reading));
        let mut told = false;
        let writes = || {
            if !std::mem::replace(&mut told, true) {
                send(Event::Status(writing));
            }
        };
        match one(brain, command()?, &input, control, deadline, writes)? {
            Ok(v) => match check::reply(r, &v, last) {
                Ok(reply) => return Ok(reply),
                Err(why) => wrong = why,
            },
            Err(why) => wrong = why.into(),
        }
        log::info!("{} gave an answer that could not be used: {wrong}", brain.name());
    }
    Err(Problem::BadAnswer)
}

fn no_folder() -> Problem {
    Problem::Other("ScriptAI could not make its work folder.".into())
}

/// The model list of this codex, as it prints it.
fn models(program: &Path, folder: &Path, control: &Control, deadline: Instant) -> Result<String, Problem> {
    let mut c = programs::codex_models(program);
    c.current_dir(folder);
    let mut out = String::new();
    let until = deadline.min(Instant::now() + Duration::from_secs(20));
    let end = talk(c, "", control, until, |line| {
        out.push_str(line);
        out.push('\n');
        Next::Go
    });
    match end {
        Err(Problem::TimedOut) if Instant::now() < deadline => Ok(String::new()),
        Err(p) => Err(p),
        Ok(_) => Ok(out),
    }
}

/// One run: the JSON it answered, or what was wrong with the answer.
fn one(
    brain: Brain,
    command: Command,
    input: &str,
    control: &Control,
    deadline: Instant,
    mut writes: impl FnMut(),
) -> Result<Result<serde_json::Value, &'static str>, Problem> {
    let mut lines = Lines::new(brain);
    let mut end = None;
    let said = talk(command, input, control, deadline, |line| match lines.read(line) {
        Seen::Nothing => Next::Go,
        Seen::Writing => {
            writes();
            Next::Fine
        }
        Seen::Stuck(p, d) => Next::Wait(p, d),
        Seen::Tool(name) => {
            log::warn!("{} was stopped: it had the tool {name}", brain.name());
            Next::Stop(Problem::Other(format!("{} tried to use a tool, so it was stopped.", brain.name())))
        }
        Seen::Answer(v) => {
            end = Some(Ok(Ok(v)));
            Next::Finished
        }
        Seen::Bad(why) => {
            end = Some(Ok(Err(why)));
            Next::Finished
        }
        Seen::Failed(p) => {
            end = Some(Err(p));
            Next::Finished
        }
    })?;
    end.unwrap_or_else(|| Err(lines.problem(&said)))
}

/// What to do after a line.
enum Next {
    Go,
    /// Things move again.
    Fine,
    /// Fail with this if nothing better comes in time.
    Wait(Problem, Duration),
    /// Kill it now.
    Stop(Problem),
    /// The answer is there: let it close.
    Finished,
}

/// The program's process, stopped and waited for however the request ends.
struct Process<'a> {
    child: Child,
    control: &'a Control,
}

impl Process<'_> {
    fn has_ended(&mut self) -> bool {
        let mut group = self.control.lock();
        if group.is_some() && !matches!(self.child.try_wait(), Ok(None)) {
            // anything it started and left behind
            if let Some(g) = group.take() {
                kill_group(g);
            }
        }
        group.is_none()
    }
}

impl Drop for Process<'_> {
    fn drop(&mut self) {
        let mut group = self.control.lock();
        if let Some(g) = group.take() {
            kill_group(g);
            let _ = self.child.wait();
        }
    }
}

/// Runs a command to its end and returns the last of what it printed on stderr.
fn talk(
    mut c: Command,
    input: &str,
    control: &Control,
    deadline: Instant,
    mut line: impl FnMut(&str) -> Next,
) -> Result<String, Problem> {
    let broken = |_| Problem::Other("ScriptAI could not start the program.".into());
    let (mut to, stdin) = UnixStream::pair().map_err(broken)?;
    let (mut from, stdout) = UnixStream::pair().map_err(broken)?;
    let (mut errors, stderr) = UnixStream::pair().map_err(broken)?;
    let tick = Some(Duration::from_millis(20));
    from.set_read_timeout(tick).and_then(|()| to.set_nonblocking(true)).map_err(broken)?;
    errors.set_nonblocking(true).map_err(broken)?;
    let end = |s: UnixStream| Stdio::from(OwnedFd::from(s));
    c.stdin(end(stdin)).stdout(end(stdout)).stderr(end(stderr)).process_group(0);
    let mut process = {
        let mut group = control.lock();
        if control.is_cancelled() {
            return Err(Problem::Cancelled);
        }
        let child = c.spawn().map_err(broken)?;
        *group = Some(child.id() as i32);
        Process { child, control }
    };
    // our copies of the program's ends must close, or the end of its output is never seen
    drop(c);

    let mut left = input.as_bytes();
    let mut to = Some(&mut to);
    let (mut held, mut said) = (Vec::new(), Vec::new());
    let mut buf = vec![0u8; 64 << 10];
    let mut stuck: Option<(Problem, Instant)> = None;
    let mut finished = false;
    while !finished {
        let now = Instant::now();
        if control.is_cancelled() {
            return Err(Problem::Cancelled);
        }
        if now > deadline {
            return Err(Problem::TimedOut);
        }
        if stuck.as_ref().is_some_and(|(_, t)| now > *t) {
            return Err(stuck.map_or(Problem::Offline, |s| s.0));
        }
        if let Some(s) = &mut to {
            match s.write(left) {
                Ok(n) => left = &left[n..],
                Err(e) if matches!(e.kind(), ErrorKind::WouldBlock | ErrorKind::Interrupted) => {}
                Err(_) => left = &[],
            }
            if left.is_empty() {
                let _ = s.shutdown(std::net::Shutdown::Write);
                to = None;
            }
        }
        drain(&mut errors, &mut said);
        // asked before reading: what it printed last is then still to be read
        let ended = process.has_ended();
        let closed = match from.read(&mut buf) {
            Ok(0) => true,
            Ok(n) => {
                held.extend_from_slice(&buf[..n]);
                false
            }
            Err(e) if e.kind() == ErrorKind::Interrupted => continue,
            Err(e) if matches!(e.kind(), ErrorKind::WouldBlock | ErrorKind::TimedOut) => ended,
            Err(_) => true,
        };
        if closed && !held.is_empty() {
            held.push(b'\n');
        }
        let whole = held.iter().rposition(|b| *b == b'\n').map_or(0, |i| i + 1);
        for l in held[..whole].split(|b| *b == b'\n').filter(|l| !l.is_empty()) {
            match line(&String::from_utf8_lossy(l)) {
                Next::Go => {}
                Next::Fine => stuck = None,
                Next::Wait(p, d) => {
                    // the clock runs from the first sign of trouble
                    let same = stuck.as_ref().filter(|s| s.0 == p).map(|s| s.1);
                    stuck = Some((p, same.unwrap_or(now + d)));
                }
                Next::Stop(p) => return Err(p),
                Next::Finished => {
                    finished = true;
                    break;
                }
            }
        }
        held.drain(..whole);
        if held.len() > LONGEST {
            return Err(Problem::Other("The answer was too long.".into()));
        }
        finished |= closed;
    }
    // let it close by itself (it may be saving its login); after that it is killed
    let until = Instant::now() + GOODBYE;
    while !process.has_ended() && !control.is_cancelled() && Instant::now() < until {
        std::thread::sleep(Duration::from_millis(10));
    }
    drain(&mut errors, &mut said);
    if control.is_cancelled() {
        return Err(Problem::Cancelled);
    }
    Ok(String::from_utf8_lossy(&said).into_owned())
}

/// Keeps the last 8 KB.
fn drain(from: &mut UnixStream, said: &mut Vec<u8>) {
    let mut buf = [0u8; 4096];
    while let Ok(n) = from.read(&mut buf)
        && n > 0
    {
        said.extend_from_slice(&buf[..n]);
        let extra = said.len().saturating_sub(8 << 10);
        said.drain(..extra);
    }
}

/// The login page opens in the browser; the program waits for it, at most ten minutes.
pub fn sign_in(mut c: Command) -> std::io::Result<()> {
    let mut child = c.stdin(Stdio::piped()).stdout(Stdio::null()).stderr(Stdio::null()).process_group(0).spawn()?;
    std::thread::spawn(move || {
        let until = Instant::now() + Duration::from_secs(600);
        while matches!(child.try_wait(), Ok(None)) {
            if Instant::now() > until {
                kill_group(child.id() as i32);
                let _ = child.wait();
                return;
            }
            std::thread::sleep(Duration::from_millis(500));
        }
    });
    Ok(())
}
