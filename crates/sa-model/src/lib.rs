//! The script's data. This crate knows nothing about screens, files or the AI.
//!
//! The rules every other crate relies on:
//! * A script is a list of typed paragraphs (`Vec<Arc<Paragraph>>`), nothing else. Scenes and pages are worked out.
//! * Everything that belongs to a place in the text (a scene's summary, notes, breakdown tags, dialogue versions,
//!   unknown FDX data) sits **inside** its paragraph, so moving, copying and undoing the paragraph carries it along.
//! * Offsets into a paragraph are **byte offsets** on a character boundary.
//! * Text is stored as typed. Capitals are for showing only: use [`Paragraph::shown`], which never changes a byte
//!   offset.
//! * The only way to change a script is a [`Transaction`]: paragraph splices, plus a swap of the [`Side`] data. Undo,
//!   the journal and the page engine all work from it.

mod caps;
mod change;
mod para;
mod scenes;
mod side;

pub use caps::{caps, eq_ignore_case, join_accents, words};
pub use change::{Change, Pos, Selection, Splice, Transaction};
pub use para::{
    Dual, Element, Foreign, Mark, MarkKind, Note, PaperColor, Paragraph, SceneInfo, Style, StyleSpan, Versions,
};
pub use scenes::{Scene, scene_at, scenes};
pub use side::{
    Act, BreakdownItem, Card, CharacterProfile, Paper, Settings, Shot, Side, TagCategory, Template, TitlePage,
};

use serde::{Deserialize, Serialize};
use std::sync::Arc;

/// Never reused inside one project, and never changes once given.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(transparent)]
pub struct Id(pub u64);

impl Id {
    pub const NONE: Id = Id(0);
    pub fn is_none(self) -> bool {
        self.0 == 0
    }
}

impl std::fmt::Display for Id {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}", self.0)
    }
}

pub type Para = Arc<Paragraph>;

/// One `.scriptai` file's content (without old versions and waiting suggestions, which sa-file keeps beside it).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Project {
    /// Random, made once: tells recovery files and Finder copies apart.
    pub uid: String,
    pub paras: Vec<Para>,
    pub side: Arc<Side>,
    /// The next free [`Id`]. Take one with [`Project::new_id`].
    pub next_id: u64,
}

impl Project {
    /// An empty script: one empty Action paragraph (there is always at least one paragraph).
    pub fn blank(uid: impl Into<String>) -> Self {
        let mut p = Project { uid: uid.into(), paras: Vec::new(), side: Arc::default(), next_id: 1 };
        let id = p.new_id();
        p.paras.push(Arc::new(Paragraph::new(id, Element::Action, "")));
        p
    }

    pub fn new_id(&mut self) -> Id {
        let id = Id(self.next_id.max(1));
        self.next_id = id.0 + 1;
        id
    }

    /// Build a paragraph with a fresh id.
    pub fn para(&mut self, element: Element, text: impl Into<String>) -> Para {
        let id = self.new_id();
        Arc::new(Paragraph::new(id, element, text))
    }

    pub fn index_of(&self, id: Id) -> Option<usize> {
        self.paras.iter().position(|p| p.id == id)
    }

    pub fn find(&self, id: Id) -> Option<&Para> {
        self.paras.iter().find(|p| p.id == id)
    }

    pub fn apply(&mut self, t: &Transaction) {
        for c in &t.changes {
            c.apply(self);
        }
        for p in t.changes.iter().flat_map(Change::inserted) {
            self.next_id = self.next_id.max(p.max_id() + 1);
        }
    }

    pub fn title(&self) -> &str {
        let t = self.side.title_page.title.trim();
        if t.is_empty() { "Untitled" } else { t }
    }

    /// Words in the script text itself (no title page, no notes).
    pub fn word_count(&self) -> usize {
        self.paras.iter().map(|p| words(&p.text)).sum()
    }
}
