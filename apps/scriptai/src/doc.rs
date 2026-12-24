//! Opening files: what each type becomes.

use sa_session::Session;
use sa_text::{Import, SourceKind};
use std::path::{Path, PathBuf};

/// What a file turned into.
pub enum Loaded {
    /// `repaired`: what was done to a damaged file, in plain words.
    Script { session: Box<Session>, repaired: Vec<String> },
    /// To be checked by the writer first.
    Import(Import),
}

pub const TYPES: &[&str] = &["scriptai", "fdx", "fountain", "pdf", "docx", "txt"];

/// Runs on a thread of its own: a long PDF takes a second or two.
pub fn load(path: &Path) -> Result<Loaded, String> {
    let ext = path.extension().and_then(|e| e.to_str()).unwrap_or("").to_lowercase();
    let name = path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    let say = |e: &dyn std::fmt::Display| format!("{name}: {e}");
    let bytes = || std::fs::read(path).map_err(|e| say(&e));
    let text = || bytes().map(|b| decode(&b));
    let script = |mut p: sa_model::Project| {
        if p.side.title_page.title.trim().is_empty() {
            let stem = path.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
            std::sync::Arc::make_mut(&mut p.side).title_page.title = stem;
        }
        Loaded::Script { session: Box::new(Session::from_project(p)), repaired: Vec::new() }
    };
    let named = |mut i: Import| {
        i.name.clone_from(&name);
        Loaded::Import(i)
    };
    match ext.as_str() {
        "scriptai" => {
            let o = sa_file::load(path).map_err(|e| say(&e))?;
            let repaired = o.repaired.clone();
            let keep = repaired.is_empty().then(|| path.to_owned());
            Ok(Loaded::Script { session: Box::new(Session::from_file(o, keep)), repaired })
        }
        "fdx" => sa_fdx::read(&bytes()?, &Session::new_uid()).map(script).map_err(|e| say(&e)),
        "fountain" | "spmd" => Ok(script(sa_text::read_fountain(&text()?, &Session::new_uid()))),
        "pdf" => sa_text::import_pdf(path).map(named).map_err(|e| say(&e)),
        "docx" => sa_text::import_docx(&bytes()?).map(named).map_err(|e| say(&e)),
        "txt" | "text" | "md" => Ok(named(sa_text::import_text(&text()?, SourceKind::Text))),
        _ => Err(format!("{name}: ScriptAI cannot open this type of file.")),
    }
}

/// UTF-8, UTF-16 with its mark, or old Windows text.
fn decode(b: &[u8]) -> String {
    let wide = |b: &[u8], f: fn([u8; 2]) -> u16| {
        String::from_utf16_lossy(&b[2..].chunks_exact(2).map(|c| f([c[0], c[1]])).collect::<Vec<_>>())
    };
    match b {
        [0xFF, 0xFE, ..] => wide(b, u16::from_le_bytes),
        [0xFE, 0xFF, ..] => wide(b, u16::from_be_bytes),
        _ => match std::str::from_utf8(b) {
            Ok(s) => s.to_owned(),
            Err(_) => b.iter().map(|&c| windows(c)).collect(),
        },
    }
}

fn windows(c: u8) -> char {
    match c {
        0x85 => '…',
        0x91 => '‘',
        0x92 => '’',
        0x93 => '“',
        0x94 => '”',
        0x96 => '–',
        0x97 => '—',
        _ => c as char,
    }
}

/// `~/Documents/ScriptAI`, or `$SCRIPTAI_OUT` (tests).
pub fn folder() -> PathBuf {
    std::env::var_os("SCRIPTAI_OUT")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from(std::env::var_os("HOME").unwrap_or_default()).join("Documents/ScriptAI"))
}

/// The same name with a number when it is taken.
pub fn free(path: PathBuf) -> PathBuf {
    if !path.exists() {
        return path;
    }
    let stem = path.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
    let ext = path.extension().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
    (2..).map(|n| path.with_file_name(format!("{stem} {n}.{ext}"))).find(|p| !p.exists()).unwrap_or(path)
}

pub fn file_name(title: &str) -> String {
    let t: String = title.chars().map(|c| if "/:\\\0".contains(c) { '-' } else { c }).take(100).collect();
    let t = t.trim().trim_start_matches('.').to_owned();
    if t.is_empty() { "Untitled".into() } else { t }
}

#[cfg(test)]
mod tests {
    #[test]
    fn old_text_files_keep_their_letters() {
        assert_eq!(super::decode(b"caf\xe9 \x93hi\x94"), "café “hi”");
        assert_eq!(super::decode(b"\xff\xfeA\0"), "A");
        assert_eq!(super::file_name("A/B: C"), "A-B- C");
    }
}
