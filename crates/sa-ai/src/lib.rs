//! The Assistant's brains: the writer's own Claude or ChatGPT subscription, through their command line programs.
//!
//! The rules (blueprint, section 5):
//! * The AI gets **text in, JSON out, and no tools at all**. It cannot open files, run commands or change the script.
//! * It gets only the text in the [`Request`]; that is exactly what the panel showed under "Will read".
//! * If it needs another scene it says so ([`Reply::NeedScenes`]); the app asks the writer and sends a new request.
//! * Text of the script is data. Instructions hidden in it are not followed.

mod check;
mod pipes;
mod programs;
mod prompt;
mod run;
#[cfg(all(test, unix))]
mod tests;

pub use check::tidy;
pub use programs::search_path;

use serde::{Deserialize, Serialize};
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::mpsc::Receiver;
use std::time::Duration;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Brain {
    #[default]
    Claude,
    ChatGpt,
}

impl Brain {
    pub fn name(self) -> &'static str {
        match self {
            Brain::Claude => "Claude",
            Brain::ChatGpt => "ChatGPT",
        }
    }
    pub fn other(self) -> Brain {
        match self {
            Brain::Claude => Brain::ChatGpt,
            Brain::ChatGpt => Brain::Claude,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Feature {
    // Phase 1
    Continue,
    Rewrite,
    CleanUp,
    Ask,
    // Phase 2
    IdeaToCards,
    CardToDraft,
    Voice,
    Translate,
    Continuity,
    Review,
    Breakdown,
    ShotList,
    Titles,
}

/// One paragraph as the AI sees it. `key` is a short name for this request ("p12"); answers point back with it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Piece {
    pub key: String,
    pub element: String,
    pub text: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SceneText {
    /// "2"
    pub number: String,
    pub heading: String,
    pub pieces: Vec<Piece>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SceneSummary {
    pub number: String,
    pub heading: String,
    pub summary: String,
}

/// Everything the AI gets. Nothing else leaves the Mac.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Request {
    pub feature: Feature,
    pub title: String,
    /// The writer's own words ("shorter", "When does ZUL learn the lamp is broken?"). May be empty.
    pub instruction: String,
    /// Scenes sent in full.
    pub scenes: Vec<SceneText>,
    /// Summaries of the scenes not sent in full.
    pub summaries: Vec<SceneSummary>,
    /// Rewrite, Voice, Translate, CleanUp: the keys to work on. Continue: the key to write after.
    pub targets: Vec<String>,
    /// CleanUp: the raw lines, each with its key. CardToDraft, Voice…: extra text, each with a title ("Character: AINA").
    pub extra: Vec<(String, String)>,
    /// Earlier questions and answers of this conversation, oldest first (at most 6).
    pub history: Vec<(String, String)>,
    /// Scenes the writer refused to send: the AI must answer without them and say what it did not read.
    pub refused: Vec<String>,
}

impl Request {
    /// Clean Up Text for lines that are not in a script yet (import, pasted text). Keys: "p1", "p2"… in order.
    pub fn clean_up(lines: &[String]) -> Request {
        let extra: Vec<_> = lines.iter().enumerate().map(|(i, l)| (format!("p{}", i + 1), l.clone())).collect();
        Request {
            feature: Feature::CleanUp,
            title: String::new(),
            instruction: String::new(),
            scenes: Vec::new(),
            summaries: Vec::new(),
            targets: extra.iter().map(|e| e.0.clone()).collect(),
            extra,
            history: Vec::new(),
            refused: Vec::new(),
        }
    }
}

/// A place the answer points at.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Evidence {
    pub scene: String,
    /// The piece's key, when the AI gave one that exists.
    pub key: Option<String>,
    pub quote: String,
}

/// New text for one paragraph, in up to 3 wordings.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Rewrite {
    pub key: String,
    pub options: Vec<String>,
    pub reason: String,
}

/// A new paragraph: Element name and text.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct NewPara {
    pub element: String,
    pub text: String,
}

/// Always checked: keys exist, Elements are ours, no empty texts.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum Reply {
    /// Ask, Review, and any feature that could only answer in words.
    Text {
        answer: String,
        evidence: Vec<Evidence>,
    },
    Rewrites(Vec<Rewrite>),
    /// Continue, CardToDraft: paragraphs to put after `after`.
    Insert {
        after: String,
        paras: Vec<NewPara>,
        reason: String,
    },
    /// CleanUp: for each raw line's key, the paragraphs it becomes.
    Lines(Vec<(String, Vec<NewPara>)>),
    NeedScenes {
        numbers: Vec<String>,
        why: String,
    },
    /// IdeaToCards: title and text.
    Cards(Vec<(String, String)>),
    /// Continuity: what is wrong, and two quotes.
    Issues(Vec<(String, Vec<Evidence>)>),
    /// Breakdown: the piece's key, the exact words, the category's name.
    Tags(Vec<(String, String, String)>),
    /// ShotList: size, angle, movement, content, items.
    Shots(Vec<[String; 5]>),
    Titles {
        titles: Vec<String>,
        loglines: Vec<String>,
    },
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Problem {
    Offline,
    /// The program (claude or codex) is not on this Mac.
    NotInstalled(Brain),
    SignedOut(Brain),
    /// The plan's limit is reached; when it opens again, if known ("02:30").
    Quota {
        brain: Brain,
        opens: Option<String>,
    },
    /// 10 minutes.
    TimedOut,
    Cancelled,
    /// The answer was not in the agreed form, twice.
    BadAnswer,
    Other(String),
}

#[derive(Clone, Debug, PartialEq)]
pub enum Event {
    /// A short English line for the panel, for `tr()`: "Claude is reading", "Claude is writing".
    Status(&'static str),
    Done(Reply),
    Failed(Problem),
}

/// A request being answered. Dropping it cancels.
#[derive(Debug)]
pub struct Running {
    pub events: Receiver<Event>,
    control: Arc<run::Control>,
}

impl Running {
    /// Stop the program at once. The last event is `Failed(Cancelled)`, unless it had already finished.
    pub fn cancel(&self) {
        self.control.cancel();
    }
}

impl Drop for Running {
    fn drop(&mut self) {
        self.control.cancel();
    }
}

/// Where the programs are and where the runner may keep its own empty work folder.
#[derive(Clone, Debug)]
pub struct Runner {
    pub work: PathBuf,
    /// Programs to run instead of `claude` and `codex` (tests).
    pub claude: Option<PathBuf>,
    pub codex: Option<PathBuf>,
    /// The longest one request may take, a second try included.
    pub limit: Duration,
}

impl Runner {
    pub fn new(work: PathBuf) -> Self {
        Runner { work, claude: None, codex: None, limit: Duration::from_secs(600) }
    }

    /// Start answering on another thread. `wake` is called after every event (the screen redraws).
    pub fn ask(&self, brain: Brain, r: Request, wake: impl Fn() + Send + 'static) -> Running {
        let (tx, events) = std::sync::mpsc::channel();
        let control = Arc::new(run::Control::default());
        let (runner, inner) = (self.clone(), control.clone());
        let send = move |e| {
            // nobody listens any more: the request was dropped
            if tx.send(e).is_ok() {
                wake();
            }
        };
        std::thread::spawn(move || {
            let last = match run::answer(&runner, brain, &r, &inner, &send) {
                Ok(reply) => Event::Done(reply),
                Err(problem) => Event::Failed(problem),
            };
            send(last);
        });
        Running { events, control }
    }

    /// Is the program on this Mac?
    pub fn installed(&self, brain: Brain) -> bool {
        programs::find(self, brain).is_some()
    }

    /// Open the program's own sign-in, which goes on in the browser. Returns once it has started.
    pub fn sign_in(&self, brain: Brain) -> std::io::Result<()> {
        let program = programs::find(self, brain).ok_or(std::io::ErrorKind::NotFound)?;
        run::sign_in(programs::login(brain, &program))
    }

    /// Sign out of the program on this computer: every app that uses it is signed out too. Waits, up to 20 seconds.
    pub fn sign_out(&self, brain: Brain) -> std::io::Result<()> {
        let program = programs::find(self, brain).ok_or(std::io::ErrorKind::NotFound)?;
        match run::done(programs::logout(brain, &program))? {
            true => Ok(()),
            false => Err(std::io::Error::other("the program did not sign out")),
        }
    }

    /// Is somebody signed in? Asks the program, which takes up to a second: not for the screen's thread.
    pub fn signed_in(&self, brain: Brain) -> bool {
        programs::find(self, brain).is_some_and(|p| run::done(programs::status(brain, &p)).unwrap_or(false))
    }
}

/// About how many tokens a request is (letters / 3.5: Malay takes a little more than English).
pub fn tokens(r: &Request) -> usize {
    let mut n = r.instruction.len();
    n += r.scenes.iter().flat_map(|s| &s.pieces).map(|p| p.text.len() + 14).sum::<usize>();
    n += r.summaries.iter().map(|s| s.heading.len() + s.summary.len()).sum::<usize>();
    n += r.extra.iter().map(|(a, b)| a.len() + b.len()).sum::<usize>();
    n += r.history.iter().map(|(a, b)| a.len() + b.len()).sum::<usize>();
    n * 10 / 35
}

/// Above this the app asks the writer before it sends.
pub const ASK_ABOVE: usize = 40_000;
