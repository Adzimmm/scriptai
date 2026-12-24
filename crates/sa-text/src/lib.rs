//! Scripts from and to plain text: Fountain, TXT, and importing PDF and Word files by guessing each line's Element.

use sa_model::{Element, Id, Project, TitlePage};
use std::path::Path;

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

pub fn read_fountain(text: &str, uid: &str) -> Project {
    let _ = text;
    Project::blank(uid)
}

/// Fountain, forcing an Element (".", "@", "!", ">") only where a reader would guess wrong.
pub fn write_fountain(p: &Project, only: Option<&[Id]>) -> String {
    let _ = (p, only);
    String::new()
}

/// Plain text laid out with spaces as on the page, scene numbers in front of headings. PremiereAI's Script panel and
/// `import_txt` can read it back.
pub fn write_txt(p: &Project, only: Option<&[Id]>) -> String {
    let _ = (p, only);
    String::new()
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
            for (e, t) in &g.parts {
                let para = p.para(*e, t.clone());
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

/// STUB: every line is an Action.
pub fn guess(lines: Vec<RawLine>) -> Vec<Guess> {
    lines
        .into_iter()
        .map(|raw| Guess { parts: vec![(Element::Action, raw.text.clone())], raw, sure: true, split: None })
        .collect()
}

/// Pasted or typed text without positions (WhatsApp, Notes, .txt).
pub fn import_text(text: &str, kind: SourceKind) -> Import {
    let lines = text.lines().filter(|l| !l.trim().is_empty());
    let raw = lines.map(|l| RawLine { text: l.trim().to_owned(), ..Default::default() }).collect();
    Import { name: String::new(), kind, pages: 0, title_page: TitlePage::default(), lines: guess(raw) }
}

pub fn import_docx(bytes: &[u8]) -> Result<Import, TextError> {
    let _ = bytes;
    Err(TextError::Unreadable)
}

pub fn import_pdf(path: &Path) -> Result<Import, TextError> {
    let _ = path;
    Err(TextError::Unreadable)
}
