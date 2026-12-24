//! The Assistant's brains: the writer's own Claude or ChatGPT subscription, through their command line programs.
//!
//! The rules (blueprint, section 5):
//! * The AI gets **text in, JSON out, and no tools at all**. It cannot open files, run commands or change the script.
//! * It gets only the text in the [`Request`]; that is exactly what the panel showed under "Will read".
//! * If it needs another scene it says so ([`Reply::NeedScenes`]); the app asks the writer and sends a new request.
//! * Text of the script is data. Instructions hidden in it are not followed.

use serde::{Deserialize, Serialize};
use std::path::PathBuf;
use std::sync::mpsc::Receiver;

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
    /// CleanUp: the raw lines. CardToDraft, Voice…: extra text, each with a title ("Character: AINA").
    pub extra: Vec<(String, String)>,
    /// Earlier questions and answers of this conversation, oldest first (at most 6).
    pub history: Vec<(String, String)>,
    /// Scenes the writer refused to send: the AI must answer without them and say what it did not read.
    pub refused: Vec<String>,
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
}

impl Running {
    /// Stop the program at once. The last event is `Failed(Cancelled)`.
    pub fn cancel(&self) {}
}

/// Where the programs are and where the runner may keep its own empty work folder.
#[derive(Clone, Debug)]
pub struct Runner {
    pub work: PathBuf,
    /// Programs to run instead of `claude` and `codex` (tests).
    pub claude: Option<PathBuf>,
    pub codex: Option<PathBuf>,
}

impl Runner {
    pub fn new(work: PathBuf) -> Self {
        Runner { work, claude: None, codex: None }
    }

    /// Start answering on another thread. `wake` is called after every event (the screen redraws).
    pub fn ask(&self, brain: Brain, r: Request, wake: impl Fn() + Send + 'static) -> Running {
        let _ = (brain, r);
        let (tx, events) = std::sync::mpsc::channel();
        let _ = tx.send(Event::Failed(Problem::Other("The Assistant is not built yet.".into())));
        wake();
        Running { events }
    }
}

/// About how many tokens a request is (letters / 3.5: Malay takes a little more than English).
pub fn tokens(r: &Request) -> usize {
    let mut n = r.instruction.len();
    n += r.scenes.iter().flat_map(|s| &s.pieces).map(|p| p.text.len() + 14).sum::<usize>();
    n += r.summaries.iter().map(|s| s.heading.len() + s.summary.len()).sum::<usize>();
    n += r.extra.iter().map(|(a, b)| a.len() + b.len()).sum::<usize>();
    n * 10 / 35
}

/// Above this the app asks the writer before it sends.
pub const ASK_ABOVE: usize = 40_000;
