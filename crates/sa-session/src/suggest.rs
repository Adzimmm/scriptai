//! AI suggestions on the page. The AI can only leave them here; Accept and Reject are the writer's.

use crate::Session;
use sa_ai::{Brain, Feature};
use sa_model::{Change, Element, Id, Paragraph, Pos, Selection, Splice};
use serde::{Deserialize, Serialize};
use std::sync::Arc;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum Op {
    /// New wording for one paragraph.
    Rewrite {
        para: Id,
        /// The paragraph's fingerprint and text when the AI read it.
        seen: u64,
        seen_text: String,
        /// Up to 3 wordings.
        options: Vec<String>,
        chosen: usize,
        /// Another Element (Clean Up Text), or None to keep it.
        element: Option<Element>,
    },
    /// New paragraphs after one.
    Insert { after: Id, seen: u64, paras: Vec<(Element, String)> },
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Suggestion {
    pub id: u64,
    /// Suggestions of one answer share a job.
    pub job: u64,
    pub feature: Feature,
    pub brain: Brain,
    pub op: Op,
    pub reason: String,
}

impl Suggestion {
    /// The paragraph it belongs to.
    pub fn target(&self) -> Id {
        match &self.op {
            Op::Rewrite { para, .. } => *para,
            Op::Insert { after, .. } => *after,
        }
    }
}

/// Worked out live: is the text still what the AI read?
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Standing {
    /// The text is unchanged: it can be accepted.
    Waiting,
    /// The writer changed that paragraph afterwards: Compare, Ask again or Reject.
    Outdated,
    /// The paragraph was deleted: only the text can be copied.
    Missing,
}

impl Session {
    pub fn suggestions(&self) -> &[Suggestion] {
        &self.suggestions
    }

    pub fn suggestion(&self, id: u64) -> Option<&Suggestion> {
        self.suggestions.iter().find(|s| s.id == id)
    }

    pub fn standing(&self, s: &Suggestion) -> Standing {
        let Some(p) = self.project().find(s.target()) else { return Standing::Missing };
        let seen = match s.op {
            Op::Rewrite { seen, .. } | Op::Insert { seen, .. } => seen,
        };
        if p.fingerprint() == seen { Standing::Waiting } else { Standing::Outdated }
    }

    /// A number for one answer's suggestions.
    pub fn new_job(&mut self) -> u64 {
        self.next_suggestion += 1;
        self.next_suggestion
    }

    /// Leave a suggestion. It changes nothing in the script. A waiting one for the same paragraph is replaced.
    pub fn suggest(&mut self, job: u64, feature: Feature, brain: Brain, op: Op, reason: String) -> u64 {
        self.next_suggestion += 1;
        let s = Suggestion { id: self.next_suggestion, job, feature, brain, op, reason };
        self.suggestions.retain(|o| {
            o.job == job || o.target() != s.target() || std::mem::discriminant(&o.op) != std::mem::discriminant(&s.op)
        });
        let id = s.id;
        self.suggestions.push(s);
        self.extras_changed = true;
        id
    }

    /// Show another wording.
    pub fn choose_option(&mut self, id: u64, n: usize) {
        if let Some(Suggestion { op: Op::Rewrite { options, chosen, .. }, .. }) =
            self.suggestions.iter_mut().find(|s| s.id == id)
            && n < options.len()
        {
            *chosen = n;
            self.extras_changed = true;
        }
    }

    pub fn reject(&mut self, id: u64) {
        self.suggestions.retain(|s| s.id != id);
        self.extras_changed = true;
    }

    /// The writer pressed Accept: an automatic version is kept, then the text goes in as one Undo step. False when it
    /// is not [`Standing::Waiting`] (nothing happens).
    pub fn accept(&mut self, id: u64) -> bool {
        self.accept_all(&[id]) == 1
    }

    /// Accept several as one Undo step; the outdated and missing ones stay as they are. Returns how many went in.
    pub fn accept_all(&mut self, ids: &[u64]) -> usize {
        let mut ready: Vec<Suggestion> = self
            .suggestions
            .iter()
            .filter(|s| ids.contains(&s.id) && self.standing(s) == Standing::Waiting)
            .cloned()
            .collect();
        if ready.is_empty() || self.read_only {
            return 0;
        }
        self.keep_version("Before accepting AI text", true);
        // from the bottom up, so that indexes above stay true
        ready.sort_by_key(|s| std::cmp::Reverse(self.index_of(s.target())));
        let (mut changes, mut after) = (Vec::new(), self.cursor());
        for s in &ready {
            let Some(i) = self.index_of(s.target()) else { continue };
            let old = self.paras()[i].clone();
            match &s.op {
                Op::Rewrite { options, chosen, element, .. } => {
                    let mut p = (*old).clone();
                    let n = p.text.len();
                    p.replace(0..n, &options[*chosen]);
                    p.element = element.unwrap_or(p.element);
                    p.versions = None;
                    after = Pos::new(i, p.text.len());
                    changes.push(Change::Paras(Splice { at: i, removed: vec![old], inserted: vec![Arc::new(p)] }));
                }
                Op::Insert { paras, .. } => {
                    let new: Vec<_> = paras
                        .iter()
                        .map(|(e, t)| Arc::new(Paragraph::new(self.project.new_id(), *e, t.clone())))
                        .collect();
                    after = Pos::new(i + new.len(), new.last().map_or(0, |p| p.text.len()));
                    // an empty line at the cursor is used up
                    let empty = crate::edit::blank(&old);
                    if empty {
                        after.para -= 1;
                    }
                    let (at, removed) = if empty { (i, vec![old]) } else { (i + 1, Vec::new()) };
                    changes.push(Change::Paras(Splice { at, removed, inserted: new }));
                }
            }
        }
        let n = changes.len();
        self.commit("Accept suggestion", changes, Selection::at(after), false);
        self.suggestions.retain(|s| !ready.iter().any(|r| r.id == s.id));
        self.extras_changed = true;
        n
    }
}
