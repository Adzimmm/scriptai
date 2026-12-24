//! Scripts from and to plain text: Fountain, TXT, and importing PDF and Word files by guessing each line's Element.

mod docx;
mod fountain;
mod guess;
mod import;
#[cfg(target_os = "macos")]
mod pdf;
mod shape;
mod txt;

pub use docx::import_docx;
pub use fountain::{read_fountain, write_fountain};
pub use guess::guess;
pub use import::import_text;
#[cfg(target_os = "macos")]
pub use pdf::import_pdf;
pub use txt::write_txt;

use sa_model::{Element, Mark, MarkKind, Note, PaperColor, Project, TitlePage};

#[cfg(not(target_os = "macos"))]
pub fn import_pdf(_path: &std::path::Path) -> Result<Import, TextError> {
    Err(TextError::Unreadable)
}

#[derive(Debug, thiserror::Error)]
pub enum TextError {
    #[error("{0}")]
    Io(#[from] std::io::Error),
    #[error("This PDF is a picture of paper. There is no text in it.")]
    Scanned,
    #[error("The file cannot be opened.")]
    Unreadable,
    #[error("The PDF is locked with a password.")]
    Locked,
}

/// One line (or paragraph) of an old script before its Element is known.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct RawLine {
    pub text: String,
    /// Left edge in inches from the page's left edge, when the file has positions (PDF, Word).
    pub indent: Option<f32>,
    /// Empty lines before it.
    pub gap: u16,
    /// Counted from 1; 0 when the file has no pages.
    pub page: u32,
}

/// What the app thinks of one line.
#[derive(Clone, Debug, PartialEq)]
pub struct Guess {
    pub raw: RawLine,
    /// Usually one part. "PAK MAN (without turning)" gives Character and Parenthetical.
    pub parts: Vec<(Element, String)>,
    /// False = marked red, the writer (or the AI) decides.
    pub sure: bool,
    /// For an unsure line: where it might be cut in two (a byte offset in `raw.text`) and the second part's Element.
    pub split: Option<(usize, Element)>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SourceKind {
    Pdf,
    Word,
    Text,
    Pasted,
}

/// An old script being checked in the import screen.
#[derive(Clone, Debug, PartialEq)]
pub struct Import {
    /// File name, or empty for pasted text.
    pub name: String,
    pub kind: SourceKind,
    pub pages: u32,
    pub title_page: TitlePage,
    pub lines: Vec<Guess>,
}

impl Import {
    pub fn into_project(self, uid: &str) -> Project {
        let mut p = Project::blank(uid);
        p.paras.clear();
        for g in &self.lines {
            let mut number = shape::scene_number(&g.raw.text).map(str::to_owned);
            for (e, t) in &g.parts {
                let mut para = p.para(*e, t.clone());
                if *e == Element::SceneHeading
                    && let Some(n) = number.take()
                {
                    std::sync::Arc::make_mut(&mut para).scene =
                        Some(Box::new(sa_model::SceneInfo { number: Some(n), ..Default::default() }));
                }
                p.paras.push(para);
            }
            // a line nobody decided on keeps a Note, so it can be found later
            if !g.sure
                && let Some(i) = p.paras.len().checked_sub(1)
                && !g.parts.is_empty()
                && !p.paras[i].text.is_empty()
            {
                let id = p.new_id();
                let para = std::sync::Arc::make_mut(&mut p.paras[i]);
                let note = Note {
                    text: "Import: check this line".into(),
                    color: PaperColor::Pink,
                    done: false,
                    created: std::time::SystemTime::now()
                        .duration_since(std::time::UNIX_EPOCH)
                        .map_or(0, |d| d.as_secs() as i64),
                };
                para.marks.push(Mark { id, start: 0, end: para.text.len(), kind: MarkKind::Note(note) });
            }
        }
        if p.paras.is_empty() {
            return Project::blank(uid);
        }
        p.side = std::sync::Arc::new(sa_model::Side { title_page: self.title_page, ..Default::default() });
        p
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn unsure_lines_carry_a_note() {
        let mut i = import_text("INT. ROOM - DAY\n\nHe waits.", SourceKind::Text);
        i.lines[1].sure = false;
        let p = i.into_project("x");
        assert_eq!(p.paras[1].marks.len(), 1);
        assert_eq!(p.paras[1].marks[0].end, "He waits.".len());
        assert!(p.paras[0].marks.is_empty());
    }
}
