//! The writer's own templates: Final Draft's `.fdxt` files in ScriptAI's folder, one folder for each group.

use crate::util::file_error;
use crate::{FileError, Home};
use std::fs;
use std::io::Read;
use std::path::{Path, PathBuf};

/// One template of the writer's own.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Own {
    /// "Structure"; empty when it came by itself.
    pub group: String,
    pub name: String,
    pub path: PathBuf,
}

/// What the path of a template of the app's own set begins with: they are in no folder, and no file has this path.
pub const SET: &str = "scriptai:";

impl Own {
    /// One of the app's own set, not a file of the writer's.
    pub fn in_set(&self) -> bool {
        self.path.to_str().is_some_and(|p| p.starts_with(SET))
    }
}

const MOST: usize = 500;
const MAX_BYTES: u64 = 16 << 20;
/// These come first, in this order; the other groups follow by name.
const FIRST: [&str; 3] = ["script", "tv", "structure"];

fn is_template(p: &Path) -> bool {
    let hidden = p.file_name().is_none_or(|n| n.to_string_lossy().starts_with('.'));
    !hidden && p.extension().is_some_and(|e| e.eq_ignore_ascii_case("fdxt") || e.eq_ignore_ascii_case("fdx"))
}

fn text(s: Option<&std::ffi::OsStr>) -> String {
    s.map(|s| s.to_string_lossy().into_owned()).unwrap_or_default()
}

/// A name from outside as a name on the disk: never a way out of the folder, and one that Windows takes too.
fn plain(name: &str) -> String {
    let s: String = name.chars().filter(|c| !c.is_control() && !"<>:\"/\\|?*".contains(*c)).take(80).collect();
    let s = s.trim_matches(['.', ' ']);
    if s.is_empty() { "Template".into() } else { s.into() }
}

/// Every template there is, in the order they are shown.
pub fn templates(home: &Home) -> Vec<Own> {
    let mut all = Vec::new();
    let mut look = |dir: &Path, group: &str| {
        let mut folders = Vec::new();
        for path in fs::read_dir(dir).into_iter().flatten().flatten().map(|e| e.path()) {
            if path.is_dir() {
                folders.push(path);
            } else if is_template(&path) {
                all.push(Own { group: group.into(), name: text(path.file_stem()), path });
            }
        }
        folders
    };
    for f in look(&home.templates(), "") {
        look(&f, &text(f.file_name()));
    }
    all.sort_by_cached_key(|t| {
        let g = t.group.to_lowercase();
        (FIRST.iter().position(|f| *f == g).unwrap_or(FIRST.len()), g, t.name.to_lowercase())
    });
    all
}

/// Copy one template, or all in a zip, into ScriptAI's folder; one with the same name is replaced. `good` says
/// whether the bytes can be read. How many there were.
pub fn add_templates(home: &Home, from: &Path, good: impl Fn(&[u8]) -> bool) -> Result<usize, FileError> {
    let mut found: Vec<(String, String, Vec<u8>)> = Vec::new();
    let mut take = |path: &Path, group: String, from: &mut dyn Read| -> Result<(), FileError> {
        let mut bytes = Vec::new();
        from.take(MAX_BYTES + 1).read_to_end(&mut bytes).map_err(file_error)?;
        if bytes.len() as u64 <= MAX_BYTES && good(&bytes) {
            found.push((group, text(path.file_stem()), bytes));
        }
        Ok(())
    };
    let file = fs::File::open(from).map_err(file_error)?;
    if from.extension().is_some_and(|e| e.eq_ignore_ascii_case("zip")) {
        let mut z = zip::ZipArchive::new(file).map_err(|_| FileError::Damaged)?;
        for i in 0..z.len().min(MOST) {
            let Ok(mut f) = z.by_index(i) else { continue };
            let Ok(path) = f.name().map(|n| PathBuf::from(n.replace('\\', "/"))) else { continue };
            let mac = path.components().any(|c| c.as_os_str() == "__MACOSX");
            if !f.is_file() || mac || !is_template(&path) {
                continue;
            }
            // the folder it is in, but not the one that holds everything
            let up = path.parent().filter(|d| d.components().count() > 1);
            let group = text(up.and_then(Path::file_name));
            take(&path, group, &mut f)?;
        }
    } else {
        let mut file = file;
        take(from, String::new(), &mut file)?;
    }
    for (group, name, bytes) in &found {
        let mut dir = home.templates();
        if !group.trim().is_empty() {
            dir.push(plain(group));
        }
        fs::create_dir_all(&dir).map_err(file_error)?;
        let to = dir.join(format!("{}.fdxt", plain(name)));
        let part = dir.join(format!(".{}.part", plain(name)));
        fs::write(&part, bytes).and_then(|()| fs::rename(&part, &to)).map_err(file_error)?;
    }
    Ok(found.len())
}

/// Take one out of the list. Only a file in ScriptAI's own folder of templates.
pub fn remove_template(home: &Home, path: &Path) -> Result<(), FileError> {
    if !templates(home).iter().any(|t| t.path == path) {
        return Ok(());
    }
    fs::remove_file(path).map_err(file_error)?;
    if let Some(dir) = path.parent().filter(|d| *d != home.templates()) {
        // only when nothing is left in it
        let _ = fs::remove_dir(dir);
    }
    Ok(())
}
