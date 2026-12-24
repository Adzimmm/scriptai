//! One note, opened for writing beside the Script Map.

use crate::parts::{popover, swatches, time_to_keep};
use egui::{Align, Id, Key, Layout, Pos2, Ui};
use sa_kit::{Button, Field, Icon, check, note, tr, trf};
use sa_model::Id as ScriptId;
use sa_session::{NoteAt, Session};

pub struct NoteEdit {
    pub id: ScriptId,
    /// Beside its row, when that was drawn.
    pub at: Option<Pos2>,
    text: String,
    /// What the script had when `text` was last the same.
    base: String,
    typed: f64,
    started: bool,
}

pub enum Done {
    Closed,
    /// Esc: the page gets the keyboard back.
    Left,
    Deleted,
}

/// "Scene 1, page 1".
pub fn place(n: &NoteAt) -> String {
    match &n.scene {
        Some(s) => trf("Scene {}, page {}", &[s, &n.page]),
        None => trf("Page {}", &[&n.page]),
    }
}

impl NoteEdit {
    pub fn new(id: ScriptId) -> Self {
        NoteEdit { id, at: None, text: String::new(), base: String::new(), typed: 0.0, started: false }
    }

    pub fn commit(&mut self, s: &mut Session) {
        if self.text != self.base && !s.is_read_only() {
            s.edit_note(self.id, |n| n.text.clone_from(&self.text));
            self.base.clone_from(&self.text);
        }
    }

    /// A note nobody wrote anything in is not kept.
    pub fn close(&mut self, s: &mut Session) {
        self.commit(s);
        if self.text.trim().is_empty() && self.started && !s.is_read_only() {
            // just added, by mistake: nothing is left of it, not even an Undo step
            let newest = self.id.0 + 1 == s.project().next_id;
            if newest && s.can_undo() == Some("Add note") {
                s.undo();
            } else {
                s.delete_note(self.id);
            }
        }
    }

    pub fn show(&mut self, ui: &Ui, s: &mut Session, n: &NoteAt, to: Pos2) -> Option<Done> {
        let first = !self.started;
        self.started = true;
        // Undo, or a change from elsewhere
        if first || n.note.text != self.base {
            self.text.clone_from(&n.note.text);
            self.base.clone_from(&n.note.text);
        }
        let ctx = ui.ctx().clone();
        let id = Id::unique("sa-note");
        let field = id.with("text");
        let free = !s.is_read_only();
        let now = ctx.input(|i| i.time);
        let mut done = None;
        let (_, outside) = popover(&ctx, id, to, 248.0, |ui| {
            ui.spacing_mut().item_spacing.y = 8.0;
            note(ui, &place(n));
            let hint = tr("Write a note");
            let f = Field::new(&mut self.text).id(field).hint(hint).name(tr("Note")).rows(4).bare();
            if ui.add_enabled_ui(free, |ui| f.show(ui)).inner.changed() {
                self.typed = now;
            }
            sa_kit::hairline(ui);
            if let Some(c) = swatches(ui, n.note.color, free) {
                self.commit(s);
                s.edit_note(self.id, |n| n.color = c);
            }
            ui.horizontal(|ui| {
                let mut tick = n.note.done;
                if ui.add_enabled_ui(free, |ui| check(ui, &mut tick, tr("Done"))).inner {
                    self.commit(s);
                    s.edit_note(self.id, |n| n.done = tick);
                }
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    let b = Button::icon_only(Icon::Trash, tr("Delete note")).enabled(free);
                    if b.show(ui).clicked() {
                        s.delete_note(self.id);
                        done = Some(Done::Deleted);
                    }
                });
            });
        });
        if first {
            ctx.memory_mut(|m| m.request_focus(field));
        }
        if done.is_none() && ctx.input(|i| i.key_pressed(Key::Escape)) {
            self.close(s);
            return Some(Done::Left);
        }
        if done.is_none() && outside {
            self.close(s);
            return Some(Done::Closed);
        }
        if self.text != self.base && time_to_keep(&ctx, self.typed) {
            self.commit(s);
        }
        done
    }
}
