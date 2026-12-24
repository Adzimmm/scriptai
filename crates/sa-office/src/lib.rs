//! Lists for other apps: `.xlsx` for GridAI and `.docx` for WordAI (Phase 2).

use sa_model::Project;
use sa_page::Layout;

#[derive(Debug, thiserror::Error)]
pub enum OfficeError {
    #[error("The file could not be made: {0}")]
    Zip(#[from] zip::result::ZipError),
    #[error("{0}")]
    Io(#[from] std::io::Error),
}

/// Sheets: Breakdown, Shot List, Scenes, Characters, Locations.
pub fn xlsx(p: &Project, layout: &Layout) -> Result<Vec<u8>, OfficeError> {
    let _ = (p, layout);
    Ok(Vec::new())
}

/// The script with its Elements as Word styles.
pub fn docx(p: &Project) -> Result<Vec<u8>, OfficeError> {
    let _ = p;
    Ok(Vec::new())
}
