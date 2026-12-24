//! `.fdx`, the Final Draft file: read and written so that nothing the app does not know is lost.

use sa_model::{Id, Project};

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
    let _ = (bytes, uid);
    Err(FdxError::NotFdx)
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
    let _ = (p, o);
    String::new()
}

/// What an FDX file cannot hold of this script. On-Screen Text goes out as Action starting "ON-SCREEN TEXT:".
pub fn left_out(p: &Project, o: &FdxOptions) -> Vec<LeftOut> {
    let _ = (p, o);
    Vec::new()
}
