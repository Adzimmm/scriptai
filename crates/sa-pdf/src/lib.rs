//! The script as a PDF: the same [`sa_page::Layout`] the screen shows, in Courier Prime.

use sa_model::Project;
use sa_page::Layout;
use std::ops::Range;

#[derive(Debug, thiserror::Error)]
pub enum PdfError {
    #[error("The PDF could not be made: {0}")]
    Font(String),
}

#[derive(Clone, Debug)]
pub struct PdfOptions {
    pub title_page: bool,
    pub scene_numbers: bool,
    /// Pages to include (indexes into the layout). None = all.
    pub pages: Option<Range<usize>>,
    /// A name printed large and light across every page.
    pub watermark: Option<String>,
}

impl Default for PdfOptions {
    fn default() -> Self {
        PdfOptions { title_page: true, scene_numbers: true, pages: None, watermark: None }
    }
}

/// The paper size comes from the project's settings. Page numbers sit top right ("2."), none on the first page.
pub fn write(p: &Project, layout: &Layout, o: &PdfOptions) -> Result<Vec<u8>, PdfError> {
    let _ = (p, layout, o);
    Err(PdfError::Font("not built yet".into()))
}
