//! Export and Send to.

use crate::Session;
use sa_model::Id;
use std::ops::Range;
use std::path::{Path, PathBuf};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum Format {
    #[default]
    Pdf,
    Fdx,
    Fountain,
    Txt,
    /// Breakdown, shot list and reports for GridAI.
    Xlsx,
    Docx,
}

impl Format {
    pub fn extension(self) -> &'static str {
        match self {
            Format::Pdf => "pdf",
            Format::Fdx => "fdx",
            Format::Fountain => "fountain",
            Format::Txt => "txt",
            Format::Xlsx => "xlsx",
            Format::Docx => "docx",
        }
    }
}

/// The other apps, and the file each one takes.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum SendTo {
    PremiereAi,
    GridAi,
    WordAi,
    AudioAi,
}

impl SendTo {
    pub const ALL: [SendTo; 4] = [SendTo::PremiereAi, SendTo::GridAi, SendTo::WordAi, SendTo::AudioAi];
    pub fn name(self) -> &'static str {
        match self {
            SendTo::PremiereAi => "PremiereAI",
            SendTo::GridAi => "GridAI",
            SendTo::WordAi => "WordAI",
            SendTo::AudioAi => "AudioAI",
        }
    }
    pub fn format(self) -> Format {
        match self {
            SendTo::PremiereAi | SendTo::AudioAi => Format::Txt,
            SendTo::GridAi => Format::Xlsx,
            SendTo::WordAi => Format::Docx,
        }
    }
}

/// What the Export dialog asks for.
#[derive(Clone, Debug, PartialEq)]
pub struct ExportJob {
    pub format: Format,
    pub title_page: bool,
    pub scene_numbers: bool,
    pub notes: bool,
    pub scene_colors: bool,
    /// Only these scenes. None = all.
    pub scenes: Option<Vec<Id>>,
    /// PDF only: page indexes. None = all.
    pub pages: Option<Range<usize>>,
    /// PDF only.
    pub watermark: Option<String>,
}

impl ExportJob {
    pub fn new(format: Format) -> Self {
        ExportJob {
            format,
            title_page: true,
            scene_numbers: true,
            notes: true,
            scene_colors: true,
            scenes: None,
            pages: None,
            watermark: None,
        }
    }
}

/// One row of "Not carried over".
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NotCarried {
    /// English, for `tr()`.
    pub what: &'static str,
    pub detail: String,
}

impl Session {
    /// `~/Documents/ScriptAI/<Title>/<Title>.<ext>`: where a finished file goes unless the writer picks another place.
    pub fn export_path(&self, f: Format) -> PathBuf {
        let name = file_name(self.title());
        sa_file::documents().join(&name).join(format!("{name}.{}", f.extension()))
    }

    /// Make the file's bytes.
    pub fn export_bytes(&self, job: &ExportJob) -> Result<Vec<u8>, String> {
        let only = job.scenes.as_deref();
        match job.format {
            Format::Pdf => {
                let o = sa_pdf::PdfOptions {
                    title_page: job.title_page,
                    scene_numbers: job.scene_numbers,
                    pages: job.pages.clone(),
                    watermark: job.watermark.clone(),
                };
                sa_pdf::write(self.project(), self.layout(), &o).map_err(|e| e.to_string())
            }
            Format::Fdx => {
                let o = sa_fdx::FdxOptions {
                    title_page: job.title_page,
                    notes: job.notes,
                    scene_colors: job.scene_colors,
                    only: job.scenes.clone(),
                };
                Ok(sa_fdx::write(self.project(), &o).into_bytes())
            }
            Format::Fountain => Ok(sa_text::write_fountain(self.project(), only).into_bytes()),
            Format::Txt => Ok(sa_text::write_txt(self.project(), only).into_bytes()),
            Format::Xlsx => sa_office::xlsx(self.project(), self.layout()).map_err(|e| e.to_string()),
            Format::Docx => sa_office::docx(self.project()).map_err(|e| e.to_string()),
        }
    }

    /// Write the file (folders are made). Never replaces a file unless `replace`: then Err("exists").
    pub fn export(&self, job: &ExportJob, to: &Path, replace: bool) -> Result<(), String> {
        if to.exists() && !replace {
            return Err("exists".into());
        }
        let bytes = self.export_bytes(job)?;
        if let Some(dir) = to.parent() {
            std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
        }
        let tmp = to.with_extension(format!("{}.part", job.format.extension()));
        std::fs::write(&tmp, bytes).and_then(|()| std::fs::rename(&tmp, to)).map_err(|e| e.to_string())
    }

    /// What the chosen format cannot hold of this script.
    pub fn not_carried(&self, job: &ExportJob) -> Vec<NotCarried> {
        match job.format {
            Format::Fdx => {
                let o = sa_fdx::FdxOptions {
                    title_page: job.title_page,
                    notes: job.notes,
                    scene_colors: job.scene_colors,
                    only: job.scenes.clone(),
                };
                let rows = sa_fdx::left_out(self.project(), &o).into_iter();
                rows.map(|l| NotCarried { what: l.what, detail: l.detail }).collect()
            }
            _ => Vec::new(),
        }
    }
}

/// A title as a file name.
pub fn file_name(title: &str) -> String {
    clean_name(title, cfg!(windows))
}

/// Windows refuses more letters than the Mac, a dot or space at the end, and the names of its old devices.
fn clean_name(title: &str, windows: bool) -> String {
    let bad = |c: char| matches!(c, '/' | ':' | '\\') || c.is_control() || (windows && "<>\"|?*".contains(c));
    let t: String = title.chars().map(|c| if bad(c) { '-' } else { c }).take(100).collect();
    let mut t = t.trim().trim_start_matches('.').trim().to_owned();
    if windows {
        t.truncate(t.trim_end_matches(['.', ' ']).len());
        let first = t.split('.').next().unwrap_or_default().trim_end().to_uppercase();
        let port =
            |p| first.strip_prefix(p).is_some_and(|n: &str| n.len() == 1 && n.chars().all(|c| c.is_ascii_digit()));
        if matches!(first.as_str(), "CON" | "PRN" | "AUX" | "NUL") || port("COM") || port("LPT") {
            t.insert(0, '_');
        }
    }
    if t.is_empty() { "Untitled".into() } else { t }
}

#[test]
fn a_title_becomes_a_name_the_system_takes() {
    assert_eq!(clean_name("Siapa Dia?", false), "Siapa Dia?");
    assert_eq!(clean_name("A/B: C\n", false), "A-B- C-");
    assert_eq!(clean_name("Siapa \"Dia\"?", true), "Siapa -Dia--");
    assert_eq!(clean_name("Tamat... ", true), "Tamat");
    assert_eq!(clean_name("con", true), "_con");
    assert_eq!(clean_name("Com1.x", true), "_Com1.x");
    assert_eq!(clean_name("Comel", true), "Comel");
    assert_eq!(clean_name("...", true), "Untitled");
}
