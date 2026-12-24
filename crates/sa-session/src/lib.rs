//! The Control center: the only part of the app that changes a script.
//!
//! Screens read from a [`Session`] and call its methods; nothing else holds script text. Every change is one
//! [`Transaction`]: it goes on the Undo list, into the journal, and to the page engine.
//!
//! The AI is not here on purpose. It can only leave [`Suggestion`]s; [`Session::accept`] is called by the writer's
//! click or ⌘Return and nothing else.

mod agent;
mod assist;
mod clip;
mod edit;
mod export;
mod files;
mod find;
mod moves;
mod notes;
mod sample;
mod scenes;
mod set;
mod suggest;
mod tags;
mod templates;
#[cfg(test)]
mod tests;

pub use agent::{Agent, agent_tools};
pub use assist::{Asked, Built, ReadList, build_request, take_reply};
pub use clip::Clip;
pub use edit::{Did, Unit};
pub use export::{ExportJob, Format, NotCarried, SendTo, file_name};
pub use files::{SaveState, when};
pub use find::{Find, Found};
pub use moves::Step;
pub use notes::NoteAt;
pub use scenes::SceneRow;
pub use set::{open_template, set as template_set};
pub use suggest::{Op, Standing, Suggestion};

use sa_element::{CastMember, Memory};
use sa_file::{Journal, Stamp, Version};
use sa_model::{Change, Element, Id, Para, Pos, Project, Scene, Selection, Side, Splice, Transaction, scene_at};
use sa_page::{Engine, Layout};
use std::cell::{OnceCell, RefCell};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, Instant};

/// Undo keeps this many steps.
const UNDO_STEPS: usize = 500;
/// Typing without a pause this long is one Undo step.
const TYPING_PAUSE: Duration = Duration::from_millis(1500);

/// Worked out from the script when first asked after a change.
#[derive(Default)]
struct Derived {
    scenes: OnceCell<Vec<Scene>>,
    cast: OnceCell<Vec<CastMember>>,
    seconds: OnceCell<Vec<f32>>,
    memory: OnceCell<Memory>,
    words: OnceCell<usize>,
}

/// The last Undo step is typing that may still grow.
struct Typing {
    para: Id,
    at: usize,
    last: Instant,
}

pub struct Session {
    project: Project,
    selection: Selection,
    engine: Engine,
    undo: Vec<Transaction>,
    redo: Vec<Transaction>,
    typing: Option<Typing>,
    derived: Derived,
    /// Goes up with every change of the script.
    revision: u64,
    /// The column Up and Down aim for.
    goal: Option<u16>,
    suggestions: Vec<Suggestion>,
    next_suggestion: u64,
    // the file
    path: Option<PathBuf>,
    stamp: Option<Stamp>,
    versions: Vec<Arc<Version>>,
    media: Vec<(String, Arc<Vec<u8>>)>,
    read_only: bool,
    saved_revision: u64,
    /// Suggestions, versions or pictures changed since the last save.
    extras_changed: bool,
    save: files::Saving,
    journal: Option<Journal>,
    /// What was copied here last, with its Elements.
    clip: RefCell<Option<Clip>>,
}

impl Session {
    pub fn new(project: Project) -> Self {
        let engine = Engine::new(&project.paras);
        Session {
            engine,
            project,
            selection: Selection::default(),
            undo: Vec::new(),
            redo: Vec::new(),
            typing: None,
            derived: Derived::default(),
            revision: 1,
            goal: None,
            suggestions: Vec::new(),
            next_suggestion: 1,
            path: None,
            stamp: None,
            versions: Vec::new(),
            media: Vec::new(),
            read_only: false,
            saved_revision: 1,
            extras_changed: false,
            save: files::Saving::default(),
            journal: None,
            clip: RefCell::new(None),
        }
    }

    // ---- reading -------------------------------------------------------------------------------------------------

    pub fn project(&self) -> &Project {
        &self.project
    }
    pub fn paras(&self) -> &[Para] {
        &self.project.paras
    }
    pub fn side(&self) -> &Side {
        &self.project.side
    }
    pub fn title(&self) -> &str {
        self.project.title()
    }
    pub fn layout(&self) -> &Layout {
        self.engine.layout()
    }
    pub fn revision(&self) -> u64 {
        self.revision
    }
    pub fn selection(&self) -> Selection {
        self.selection
    }
    pub fn cursor(&self) -> Pos {
        self.selection.head
    }
    pub fn para(&self) -> &Para {
        &self.project.paras[self.selection.head.para]
    }
    /// The Element at the cursor.
    pub fn element(&self) -> Element {
        self.para().element
    }
    pub fn index_of(&self, id: Id) -> Option<usize> {
        self.project.index_of(id)
    }
    pub fn is_private(&self) -> bool {
        self.side().settings.private
    }
    pub fn is_read_only(&self) -> bool {
        self.read_only
    }

    pub fn scenes(&self) -> &[Scene] {
        self.derived.scenes.get_or_init(|| sa_model::scenes(self.paras()))
    }
    /// Index of the scene that holds the cursor.
    pub fn scene_here(&self) -> Option<usize> {
        scene_at(self.scenes(), self.cursor().para)
    }
    pub fn cast(&self) -> &[CastMember] {
        self.derived.cast.get_or_init(|| sa_element::cast(self.paras()))
    }
    /// Time Estimate of each scene, in seconds.
    pub fn scene_seconds(&self) -> &[f32] {
        self.derived
            .seconds
            .get_or_init(|| self.scenes().iter().map(|s| sa_element::seconds(&self.paras()[s.paras.clone()])).collect())
    }
    /// Time Estimate of the whole script, in seconds.
    pub fn total_seconds(&self) -> f32 {
        let first = self.scenes().first().map_or(self.paras().len(), |s| s.paras.start);
        sa_element::seconds(&self.paras()[..first]) + self.scene_seconds().iter().sum::<f32>()
    }
    pub fn memory(&self) -> &Memory {
        self.derived.memory.get_or_init(|| Memory::read(self.paras()))
    }
    pub fn word_count(&self) -> usize {
        *self.derived.words.get_or_init(|| self.project.word_count())
    }
    /// The Autocomplete list for the cursor.
    pub fn completions(&self) -> Vec<sa_element::Completion> {
        if !self.selection.is_empty() {
            return Vec::new();
        }
        sa_element::complete(self.memory(), self.paras(), self.cursor())
    }

    // ---- changing ------------------------------------------------------------------------------------------------

    /// The one door for changes. `join` lets typing grow the last Undo step.
    fn commit(&mut self, label: &str, changes: Vec<Change>, after: Selection, join: bool) {
        if changes.is_empty() {
            self.select(after);
            return;
        }
        let t = Transaction { label: label.to_owned(), changes, before: self.selection, after };
        self.run(&t);
        if let Some(j) = &mut self.journal {
            j.record(&t);
        }
        self.redo.clear();
        let grown = join && self.undo.last_mut().is_some_and(|last| grow(last, &t));
        if !grown {
            self.undo.push(t);
            if self.undo.len() > UNDO_STEPS {
                self.undo.remove(0);
            }
        }
        if !join {
            self.typing = None;
        }
    }

    fn run(&mut self, t: &Transaction) {
        for c in &t.changes {
            c.apply(&mut self.project);
            if let Change::Paras(s) = c {
                self.engine.splice(&self.project.paras, s.at, s.removed.len(), s.inserted.len());
            }
        }
        let top = t.changes.iter().filter_map(|c| match c {
            Change::Paras(s) => s.inserted.iter().map(|p| p.max_id()).max(),
            Change::Side { .. } => None,
        });
        self.project.next_id = top.max().unwrap_or(0).saturating_add(1).max(self.project.next_id);
        self.revision += 1;
        self.derived = Derived::default();
        self.selection = self.clamp(t.after);
        self.goal = None;
    }

    fn clamp(&self, s: Selection) -> Selection {
        let fix = |p: Pos| {
            let para = p.para.min(self.project.paras.len() - 1);
            let text = &self.project.paras[para].text;
            let mut at = p.at.min(text.len());
            while !text.is_char_boundary(at) {
                at -= 1;
            }
            Pos { para, at }
        };
        Selection { anchor: fix(s.anchor), head: fix(s.head) }
    }

    /// The name of the step Undo would take back.
    pub fn can_undo(&self) -> Option<&str> {
        self.undo.last().map(|t| t.label.as_str())
    }
    pub fn can_redo(&self) -> Option<&str> {
        self.redo.last().map(|t| t.label.as_str())
    }

    pub fn undo(&mut self) -> bool {
        let Some(t) = self.undo.pop() else { return false };
        self.back(&t.inverse());
        self.redo.push(t);
        true
    }

    pub fn redo(&mut self) -> bool {
        let Some(t) = self.redo.pop() else { return false };
        self.back(&t);
        self.undo.push(t);
        true
    }

    fn back(&mut self, t: &Transaction) {
        self.run(t);
        if let Some(j) = &mut self.journal {
            j.record(t);
        }
        self.typing = None;
    }

    /// Change the title page, settings, cards, characters… as one Undo step.
    pub fn edit_side(&mut self, label: &str, f: impl FnOnce(&mut Side)) {
        if !self.editable() {
            return;
        }
        let before = self.project.side.clone();
        let mut after = (*before).clone();
        f(&mut after);
        if after != *before {
            let c = Change::Side { before, after: Arc::new(after) };
            self.commit(label, vec![c], self.selection, false);
        }
    }

    /// A fresh id for something in the side data.
    pub fn new_id(&mut self) -> Id {
        self.project.new_id()
    }

    /// Replace one paragraph with a changed copy, as one Undo step.
    fn change_para(&mut self, label: &str, i: usize, f: impl FnOnce(&mut sa_model::Paragraph)) {
        let old = self.project.paras[i].clone();
        let mut new = (*old).clone();
        f(&mut new);
        if new != *old {
            let s = Splice { at: i, removed: vec![old], inserted: vec![Arc::new(new)] };
            self.commit(label, vec![Change::Paras(s)], self.selection, false);
        }
    }

    pub fn path(&self) -> Option<&Path> {
        self.path.as_deref()
    }
}

/// Join a small typing step onto the last one: both replace the same single paragraph.
fn grow(last: &mut Transaction, t: &Transaction) -> bool {
    let ([Change::Paras(a)], [Change::Paras(b)]) = (&mut last.changes[..], &t.changes[..]) else { return false };
    if last.label != t.label || a.at != b.at || a.inserted.len() != 1 || b.removed.len() != 1 || b.inserted.len() != 1 {
        return false;
    }
    if a.inserted[0].id != b.removed[0].id {
        return false;
    }
    a.inserted.clone_from(&b.inserted);
    last.after = t.after;
    true
}
