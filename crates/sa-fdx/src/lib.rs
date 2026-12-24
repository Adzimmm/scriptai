//! `.fdx`, the Final Draft file: read and written so that nothing the app does not know is lost.

mod read;
mod shared;
mod template;
#[cfg(test)]
mod tests;
mod write;
mod xml;

use sa_model::{Element, Id, MarkKind, Project};

#[derive(Debug, thiserror::Error)]
pub enum FdxError {
    #[error("The file is not a Final Draft script.")]
    NotFdx,
    #[error("The XML is broken near line {0}.")]
    BadXml(usize),
}

/// Read a file's bytes. Unknown Elements become General with their own name kept; unknown attributes and children
/// stay on the paragraph (`Foreign`), unknown top-level XML in `side.fdx`.
pub fn read(bytes: &[u8], uid: &str) -> Result<Project, FdxError> {
    read::read(bytes, uid)
}

pub use template::has_title_page;

/// Read a template (`.fdxt`) as a new script: its beats become Acts and Idea Cards, and the names on its title page,
/// which only show where to write, are left out.
pub fn read_template(bytes: &[u8], uid: &str) -> Result<Project, FdxError> {
    template::read(bytes, uid)
}

#[derive(Clone, Debug)]
pub struct FdxOptions {
    pub title_page: bool,
    pub notes: bool,
    pub scene_colors: bool,
    /// Only these scenes (Scene Heading ids). None = everything.
    pub only: Option<Vec<Id>>,
}

impl Default for FdxOptions {
    fn default() -> Self {
        FdxOptions { title_page: true, notes: true, scene_colors: true, only: None }
    }
}

/// One row of "Not carried over to .fdx": what, and how much of it. English, for `tr()`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LeftOut {
    pub what: &'static str,
    pub detail: String,
}

pub fn write(p: &Project, o: &FdxOptions) -> String {
    write::write(p, o).xml
}

/// What an FDX file cannot hold of this script. On-Screen Text goes out as Action starting "ON-SCREEN TEXT:".
pub fn left_out(p: &Project, o: &FdxOptions) -> Vec<LeftOut> {
    let count = |n: usize, one: &str| format!("{n} {one}{}", if n == 1 { "" } else { "s" });
    let mut rows = Vec::new();
    let mut row = |what, detail: String| rows.push(LeftOut { what, detail });
    let list = write::chosen(p, o);
    let side = &p.side;

    let board: Vec<String> = [(side.cards.len(), "card"), (side.acts.len(), "act")]
        .iter()
        .filter(|x| x.0 > 0)
        .map(|x| count(x.0, x.1))
        .collect();
    if !board.is_empty() {
        row("Idea Cards and Storyline", board.join(", "));
    }
    let versions = list.iter().filter_map(|x| x.0.versions.as_ref()).map(|v| v.options.len());
    let versions: usize = versions.filter(|n| *n > 1).sum();
    if versions > 0 {
        row("Dialogue Versions", format!("{}, only the active one goes", count(versions, "option")));
    }
    if !side.characters.is_empty() {
        row("Character Book", count(side.characters.len(), "profile"));
    }
    let tags = list.iter().flat_map(|x| &x.0.marks).filter(|m| matches!(m.kind, MarkKind::Tag { .. })).count();
    let breakdown: Vec<String> = [(side.items.len(), "item"), (tags, "tag"), (side.shots.len(), "shot")]
        .iter()
        .filter(|x| x.0 > 0)
        .map(|x| count(x.0, x.1))
        .collect();
    if !breakdown.is_empty() {
        row("Breakdown and Shot List", breakdown.join(", "));
    }
    let screen = list.iter().filter(|x| x.0.element == Element::OnScreenText).count();
    if screen > 0 {
        let become_ = if screen == 1 { "becomes" } else { "become" };
        row("On-Screen Text", format!("{}, {become_} Action starting with ON-SCREEN TEXT:", count(screen, "line")));
    }
    let lost = write::write(p, o).lost;
    if lost > 0 {
        row("Unknown FDX data", format!("{}, the text there has changed", count(lost, "place")));
    }
    rows
}
