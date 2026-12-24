use crate::{Para, Project, Side};
use serde::{Deserialize, Serialize};
use std::sync::Arc;

/// A place in the script: the paragraph's index and a byte offset in its text.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub struct Pos {
    pub para: usize,
    pub at: usize,
}

impl Pos {
    pub fn new(para: usize, at: usize) -> Self {
        Pos { para, at }
    }
}

/// `head` is where the cursor is, `anchor` where the selection began.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct Selection {
    pub anchor: Pos,
    pub head: Pos,
}

impl Selection {
    pub fn at(p: Pos) -> Self {
        Selection { anchor: p, head: p }
    }
    pub fn is_empty(&self) -> bool {
        self.anchor == self.head
    }
    pub fn start(&self) -> Pos {
        self.anchor.min(self.head)
    }
    pub fn end(&self) -> Pos {
        self.anchor.max(self.head)
    }
}

/// Take `removed` out at `at` and put `inserted` there.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Splice {
    pub at: usize,
    pub removed: Vec<Para>,
    pub inserted: Vec<Para>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum Change {
    Paras(Splice),
    Side { before: Arc<Side>, after: Arc<Side> },
}

impl Change {
    pub fn apply(&self, p: &mut Project) {
        match self {
            Change::Paras(s) => {
                let end = s.at + s.removed.len();
                debug_assert!(end <= p.paras.len(), "splice past the end");
                p.paras.splice(s.at..end, s.inserted.iter().cloned());
            }
            Change::Side { after, .. } => p.side = after.clone(),
        }
    }

    pub fn inverse(&self) -> Change {
        match self {
            Change::Paras(s) => {
                Change::Paras(Splice { at: s.at, removed: s.inserted.clone(), inserted: s.removed.clone() })
            }
            Change::Side { before, after } => Change::Side { before: after.clone(), after: before.clone() },
        }
    }

    pub(crate) fn inserted(&self) -> &[Para] {
        match self {
            Change::Paras(s) => &s.inserted,
            Change::Side { .. } => &[],
        }
    }
}

/// One step of Undo. The changes are applied in order.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Transaction {
    /// What Undo calls it ("Typing", "Accept suggestion").
    pub label: String,
    pub changes: Vec<Change>,
    pub before: Selection,
    pub after: Selection,
}

impl Transaction {
    pub fn inverse(&self) -> Transaction {
        Transaction {
            label: self.label.clone(),
            changes: self.changes.iter().rev().map(Change::inverse).collect(),
            before: self.after,
            after: self.before,
        }
    }
}
