use crate::FileError;
use sha2::{Digest, Sha256};
use std::fs::{self, File, OpenOptions};
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

pub fn hex(data: &[u8]) -> String {
    Sha256::digest(data).iter().map(|b| format!("{b:02x}")).collect()
}

/// A short fingerprint for one line.
pub fn short(data: &[u8], len: usize) -> String {
    let mut h = hex(data);
    h.truncate(len);
    h
}

pub fn now_ms() -> i64 {
    chrono::Utc::now().timestamp_millis()
}

pub fn file_error(e: io::Error) -> FileError {
    // 28 = ENOSPC, 69 = EDQUOT: std does not map both to StorageFull everywhere
    if e.kind() == io::ErrorKind::StorageFull || matches!(e.raw_os_error(), Some(28 | 69)) {
        FileError::DiskFull
    } else {
        FileError::Io(e)
    }
}

/// A uid as part of a file name: a damaged or hostile one must not leave the folder.
pub fn safe_name(uid: &str) -> String {
    let s: String = uid.chars().filter(|c| c.is_ascii_alphanumeric() || *c == '_').take(64).collect();
    if s.is_empty() { "script".into() } else { s }
}

/// A new name beside `path`, hidden, for writing before the rename.
pub fn temp_beside(path: &Path) -> PathBuf {
    static N: AtomicU64 = AtomicU64::new(0);
    let name = path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    // a file name may be 255 bytes at most
    let mut cut = name.len().min(180);
    while !name.is_char_boundary(cut) {
        cut -= 1;
    }
    let n = N.fetch_add(1, Ordering::Relaxed);
    path.with_file_name(format!(".{}.{}-{n}.tmp", &name[..cut], std::process::id()))
}

/// Temporary files of `path` left by a run that died while saving, once they are old.
pub fn sweep(path: &Path) {
    let Some(name) = path.file_name().map(|n| n.to_string_lossy().into_owned()) else { return };
    let Some(dir) = path.parent() else { return };
    let prefix = format!(".{name}.");
    let old = |m: fs::Metadata| m.modified().ok().and_then(|t| t.elapsed().ok()).is_some_and(|a| a.as_secs() > 86_400);
    for e in fs::read_dir(dir).into_iter().flatten().flatten() {
        let n = e.file_name().to_string_lossy().into_owned();
        let ours = n
            .strip_prefix(&prefix)
            .and_then(|r| r.strip_suffix(".tmp"))
            .is_some_and(|r| !r.is_empty() && r.bytes().all(|b| b.is_ascii_digit() || b == b'-'));
        if ours && e.metadata().is_ok_and(old) {
            let _ = fs::remove_file(e.path());
        }
    }
}

/// Removes the temporary file unless the rename happened.
pub struct Temp(pub PathBuf, pub bool);

impl Drop for Temp {
    fn drop(&mut self) {
        if !self.1 {
            let _ = fs::remove_file(&self.0);
        }
    }
}

/// Make a rename last through a power cut. Failure is ignored: the new file is already in place.
pub fn sync_dir(path: &Path) {
    let dir = path.parent().filter(|p| !p.as_os_str().is_empty()).unwrap_or(Path::new("."));
    if let Ok(d) = File::open(dir) {
        let _ = d.sync_all();
    }
}

pub fn atomic_write(path: &Path, data: &[u8]) -> io::Result<()> {
    let mut temp = Temp(temp_beside(path), false);
    let mut f = OpenOptions::new().write(true).create_new(true).open(&temp.0)?;
    f.write_all(data)?;
    f.sync_all()?;
    fs::rename(&temp.0, path)?;
    temp.1 = true;
    sync_dir(path);
    Ok(())
}
