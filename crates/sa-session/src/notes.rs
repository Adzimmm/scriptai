//! Notes pinned to the text.

use crate::Session;
use sa_model::{Id, Mark, MarkKind, Note, PaperColor};

/// A note and where it is.
#[derive(Clone, Debug, PartialEq)]
pub struct NoteAt {
    pub id: Id,
    pub para: Id,
    pub start: usize,
    pub end: usize,
    pub note: Note,
    /// "Scene 1", or empty before the first scene.
    pub scene: Option<String>,
    /// Page label.
    pub page: String,
}

impl Session {
    /// Every note in script order.
    pub fn notes(&self) -> Vec<NoteAt> {
        let mut out = Vec::new();
        for (i, p) in self.paras().iter().enumerate() {
            for (m, n) in p.notes() {
                out.push(NoteAt {
                    id: m.id,
                    para: p.id,
                    start: m.start,
                    end: m.end,
                    note: n.clone(),
                    scene: sa_model::scene_at(self.scenes(), i).map(|s| self.scenes()[s].number.clone()),
                    page: self.layout().pages[self.layout().page_of(i)].label.clone(),
                });
            }
        }
        out
    }

    /// Pin a note to the selection (its part in the first paragraph), or to the word at the cursor.
    pub fn add_note(&mut self, text: &str, color: PaperColor) -> Id {
        let (a, b) = (self.selection.start(), self.selection.end());
        let len = self.paras()[a.para].text.len();
        let (start, end) = if a == b { (0, len) } else { (a.at, if a.para == b.para { b.at } else { len }) };
        self.add_note_at(self.paras()[a.para].id, start, end, text, color)
    }

    pub fn add_note_at(&mut self, para: Id, start: usize, end: usize, text: &str, color: PaperColor) -> Id {
        let id = self.new_id();
        let Some(i) = self.index_of(para) else { return id };
        let note = Note { text: text.to_owned(), color, done: false, created: chrono::Utc::now().timestamp() };
        self.change_para("Add note", i, |p| {
            p.marks.push(Mark { id, start, end: end.min(p.text.len()), kind: MarkKind::Note(note) });
        });
        id
    }

    pub fn edit_note(&mut self, id: Id, f: impl FnOnce(&mut Note)) {
        if !self.editable() {
            return;
        }
        let Some(i) = self.paras().iter().position(|p| p.marks.iter().any(|m| m.id == id)) else { return };
        self.change_para("Edit note", i, |p| {
            if let Some(Mark { kind: MarkKind::Note(n), .. }) = p.marks.iter_mut().find(|m| m.id == id) {
                f(n);
            }
        });
    }

    pub fn delete_note(&mut self, id: Id) {
        if !self.editable() {
            return;
        }
        let Some(i) = self.paras().iter().position(|p| p.marks.iter().any(|m| m.id == id)) else { return };
        self.change_para("Delete note", i, |p| p.marks.retain(|m| m.id != id));
    }
}
