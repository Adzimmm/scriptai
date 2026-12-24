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

use sa_model::{Element, Project, TitlePage};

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
        }
        if p.paras.is_empty() {
            return Project::blank(uid);
        }
        p.side = std::sync::Arc::new(sa_model::Side { title_page: self.title_page, ..Default::default() });
        p
    }
}
