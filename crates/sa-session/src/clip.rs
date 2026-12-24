//! Copy, cut and paste.

use crate::{Did, Session};
use sa_model::{Element, Para, Paragraph, Pos};
use std::sync::Arc;

/// Copied paragraphs, and the plain text other programs get.
#[derive(Clone, Debug, PartialEq)]
pub struct Clip {
    pub paras: Vec<Paragraph>,
    pub plain: String,
}

impl Session {
    /// The selected text for the Mac's clipboard. The Elements are remembered here for a paste back into a script.
    pub fn copy(&self) -> Option<String> {
        if self.selection.is_empty() {
            return None;
        }
        let (a, b) = (self.selection.start(), self.selection.end());
        let mut paras = Vec::new();
        for i in a.para..=b.para {
            let mut p = (*self.paras()[i]).clone();
            if i == b.para {
                let n = p.text.len();
                p.replace(b.at..n, "");
            }
            if i == a.para {
                p.replace(0..a.at, "");
            }
            paras.push(p);
        }
        let plain = paras.iter().map(|p| p.shown().into_owned()).collect::<Vec<_>>().join("\n");
        *self.clip.borrow_mut() = Some(Clip { paras, plain: plain.clone() });
        Some(plain)
    }

    pub fn cut(&mut self) -> Option<String> {
        let t = self.copy()?;
        self.delete_selection("Cut");
        Some(t)
    }

    /// Text from the clipboard. What was copied from a script keeps its Elements, notes and styles; several lines of
    /// plain text get guessed Elements; one line goes in at the cursor.
    pub fn paste(&mut self, text: &str) -> Did {
        let text = text.replace("\r\n", "\n").replace('\r', "\n");
        let ours = self.clip.borrow().clone().filter(|c| c.plain == text);
        let mut paras: Vec<Paragraph> = match ours {
            Some(c) => c.paras,
            None if !text.trim_end_matches('\n').contains('\n') => {
                return self.insert_text(text.trim_end_matches('\n'));
            }
            None => {
                let import = sa_text::import_text(&text, sa_text::SourceKind::Pasted);
                let parts = import.lines.into_iter().flat_map(|g| g.parts);
                parts.map(|(e, t)| Paragraph::new(sa_model::Id::NONE, e, t)).collect()
            }
        };
        if paras.is_empty() || self.read_only {
            return Did::Nothing;
        }
        if paras.len() == 1 && paras[0].styles.is_empty() && paras[0].marks.is_empty() {
            return self.insert_text(&paras[0].text.clone());
        }
        if !self.selection.is_empty() {
            self.delete_selection("Paste");
        }
        for p in &mut paras {
            p.id = self.new_id();
            for m in &mut p.marks {
                m.id = self.project.new_id();
            }
        }
        let at = self.cursor();
        let here = self.para().clone();
        let empty = crate::edit::blank(&here);
        let mut new: Vec<Para> = Vec::with_capacity(paras.len() + 2);
        if !empty && at.at > 0 {
            let mut head = (*here).clone();
            let n = head.text.len();
            head.replace(at.at..n, "");
            new.push(Arc::new(head));
        }
        new.extend(paras.into_iter().map(Arc::new));
        let end = new.last().map_or(0, |p| p.text.len());
        let after = Pos::new(at.para + new.len() - 1, end);
        if !empty && at.at < here.text.len() {
            let mut tail = (*here).clone();
            tail.replace(0..at.at, "");
            if at.at > 0 {
                tail.id = self.new_id();
                tail.scene = None;
            }
            new.push(Arc::new(tail));
        }
        self.put("Paste", at.para, 1, new, after, false);
        Did::Edited
    }

    /// The Elements the Element Menu offers at the cursor: all eight, the likely next one first.
    pub fn menu_elements(&self) -> Vec<Element> {
        Element::PICK.to_vec()
    }
}
