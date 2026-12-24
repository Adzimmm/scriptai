use crate::format::{self, Manifest};
use crate::util::{self, Temp, file_error};
use crate::{Bundle, FORMAT, FileError, Stamp, Version, extras, journal};
use serde_json::Value;
use std::collections::HashMap;
use std::fs::{self, File, OpenOptions};
use std::io::{self, Cursor, Read, Write};
use std::path::Path;
use std::sync::{Arc, LazyLock, Mutex, Weak};
use std::time::{Duration, UNIX_EPOCH};
use zip::write::SimpleFileOptions;
use zip::{CompressionMethod, ZipArchive, ZipWriter};

/// Where a save has got to; tests stop it at each of these.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum Step {
    Create,
    Write,
    Sync,
    Check,
    Rename,
    SyncFolder,
}

/// Write a temporary file beside it, sync, read it back, check the hash, then rename over the old one.
pub fn save(path: &Path, b: &Bundle) -> Result<Stamp, FileError> {
    // the journal must never be behind the file, or recovery would offer older text than the file has
    journal::flush_for(&b.project.uid);
    save_with(path, b, &mut |_| Ok(()))
}

pub(crate) fn save_with(
    path: &Path,
    b: &Bundle,
    step: &mut dyn FnMut(Step) -> io::Result<()>,
) -> Result<Stamp, FileError> {
    let data = build(b).map_err(file_error)?;
    write_file(path, &data, step).map_err(file_error)
}

fn write_file(path: &Path, data: &[u8], step: &mut dyn FnMut(Step) -> io::Result<()>) -> io::Result<Stamp> {
    // renaming over a link would replace the link, not the file it points to
    let target = fs::canonicalize(path).unwrap_or_else(|_| path.to_owned());
    let old = fs::metadata(&target).ok();
    util::sweep(&target);
    let mut temp = Temp(util::temp_beside(&target), false);
    step(Step::Create)?;
    let mut f = OpenOptions::new().write(true).create_new(true).open(&temp.0)?;
    step(Step::Write)?;
    f.write_all(data)?;
    if let Some(m) = old {
        f.set_permissions(m.permissions())?;
    }
    step(Step::Sync)?;
    f.sync_all()?;
    let meta = f.metadata()?;
    drop(f);
    step(Step::Check)?;
    let hash = util::hex(data);
    let mut back = Vec::with_capacity(data.len());
    File::open(&temp.0)?.read_to_end(&mut back)?;
    if util::hex(&back) != hash {
        return Err(io::Error::other("The saved file did not read back correctly."));
    }
    step(Step::Rename)?;
    fs::rename(&temp.0, &target)?;
    temp.1 = true;
    let _ = step(Step::SyncFolder);
    util::sync_dir(&target);
    Ok(Stamp { len: meta.len(), modified: nanos(&meta), hash })
}

pub(crate) fn nanos(m: &fs::Metadata) -> i128 {
    match m.modified().unwrap_or(UNIX_EPOCH).duration_since(UNIX_EPOCH) {
        Ok(d) => d.as_nanos() as i128,
        Err(e) => -(e.duration().max(Duration::ZERO).as_nanos() as i128),
    }
}

/// True when the file on disk is not the one we know (another program saved it, or it is gone).
pub fn changed_outside(path: &Path, known: &Stamp) -> bool {
    let Ok(m) = fs::metadata(path) else { return true };
    if m.len() != known.len {
        return true;
    }
    if nanos(&m) == known.modified {
        return false;
    }
    // only touched (a sync service, a copy back) is not a change
    fs::read(path).map_or(true, |d| util::hex(&d) != known.hash)
}

fn stored() -> SimpleFileOptions {
    SimpleFileOptions::default().compression_method(CompressionMethod::Stored)
}

/// The bytes of a whole `.scriptai`.
fn build(b: &Bundle) -> io::Result<Vec<u8>> {
    let p = &b.project;
    let extra = extras::of(&p.uid);
    let mut manifest = Manifest {
        app: format::APP.into(),
        app_version: env!("CARGO_PKG_VERSION").into(),
        format: format!("{}.{}", FORMAT.0, extra.as_ref().map_or(FORMAT.1, |e| e.minor.max(FORMAT.1))),
        uid: p.uid.clone(),
        next_id: p.next_id,
        rest: extra.as_ref().map(|e| e.manifest.clone()).unwrap_or_default(),
        ..Default::default()
    };

    // the text is stored uncompressed so that a damaged byte costs one line, not all that follow
    let mut script = Vec::new();
    for para in &p.paras {
        let start = script.len();
        match extra.as_ref().map(|e| (e.paras.get(&para.id.0), e.elements.get(&para.id.0))) {
            Some((keys, element)) if keys.is_some() || element.is_some() => {
                let mut v = serde_json::to_value(para)?;
                if let Some(k) = keys {
                    extras::put_back(&mut v, k);
                }
                if let Some(el) = element
                    && para.element == sa_model::Element::General
                {
                    v["el"] = Value::String(el.clone());
                }
                serde_json::to_writer(&mut script, &v)?;
            }
            _ => serde_json::to_writer(&mut script, para)?,
        }
        manifest.paragraphs.push((para.id.0, util::short(&script[start..], format::LINE_HASH)));
        script.push(b'\n');
    }
    let mut side = serde_json::to_value(&*p.side)?;
    if let Some(k) = extra.as_ref().and_then(|e| e.side.as_ref()) {
        extras::put_back(&mut side, k);
    }
    let mut plain: Vec<(String, Vec<u8>)> = vec![
        (format::SCRIPT.into(), script),
        (format::SIDE.into(), serde_json::to_vec(&side)?),
        (format::SUGGESTIONS.into(), serde_json::to_vec(&b.suggestions)?),
    ];

    let mut versions = Vec::with_capacity(b.versions.len());
    for v in &b.versions {
        let mut name = format!("{}{}.json", format::VERSIONS, v.id);
        let mut n = 2;
        while manifest.entries.contains_key(&name) {
            name = format!("{}{}-{n}.json", format::VERSIONS, v.id);
            n += 1;
        }
        let (mini, hash) = packed(&p.uid, v)?;
        manifest.entries.insert(name.clone(), hash);
        manifest.versions.push(name.clone());
        versions.push((name, mini));
    }
    for (i, (name, bytes)) in b.media.iter().enumerate() {
        let mut entry = format!("{}{name}", format::MEDIA);
        if entry.len() > 1000 || manifest.media.iter().any(|(e, _)| *e == entry) {
            entry = format!("{}{i}", format::MEDIA);
        }
        manifest.media.push((entry.clone(), name.clone()));
        manifest.entries.insert(entry, util::hex(bytes));
    }
    for (name, data) in &plain {
        manifest.entries.insert(name.clone(), util::hex(data));
    }
    if let Some(e) = &extra {
        for (name, data) in &e.entries {
            if !manifest.entries.contains_key(name) {
                manifest.entries.insert(name.clone(), util::hex(data));
                plain.push((name.clone(), data.clone()));
            }
        }
    }

    // order matters: a file cut short keeps the script and the newest versions
    let mut z = ZipWriter::new(Cursor::new(Vec::new()));
    z.start_file(format::MANIFEST, stored())?;
    z.write_all(&serde_json::to_vec(&manifest)?)?;
    for (name, data) in &plain {
        z.start_file(name.as_str(), stored())?;
        z.write_all(data)?;
    }
    for (name, mini) in versions.iter().rev() {
        let mut a = ZipArchive::new(Cursor::new(mini.as_slice()))?;
        z.raw_copy_file_rename(a.by_index_raw(0)?, name)?;
    }
    for ((entry, _), (_, bytes)) in manifest.media.iter().zip(&b.media) {
        // pictures are compressed already
        z.start_file(entry.as_str(), stored())?;
        z.write_all(bytes)?;
    }
    Ok(z.finish()?.into_inner())
}

// ---- versions already packed -----------------------------------------------------------------------------------

struct Packed {
    version: Weak<Version>,
    /// A ZIP with the one entry, so the compressed bytes can be copied as they are.
    mini: Arc<Vec<u8>>,
    hash: String,
}

static PACKED: LazyLock<Mutex<HashMap<(String, u64), Packed>>> = LazyLock::new(Default::default);

fn packed(uid: &str, v: &Arc<Version>) -> io::Result<(Arc<Vec<u8>>, String)> {
    let key = (uid.to_owned(), v.id);
    if let Some(c) = PACKED.lock().unwrap_or_else(|p| p.into_inner()).get(&key)
        && std::ptr::eq(c.version.as_ptr(), Arc::as_ptr(v))
    {
        return Ok((c.mini.clone(), c.hash.clone()));
    }
    let json = serde_json::to_vec(&**v)?;
    let mut z = ZipWriter::new(Cursor::new(Vec::new()));
    z.start_file("v", SimpleFileOptions::default().compression_method(CompressionMethod::Deflated))?;
    z.write_all(&json)?;
    let mini = Arc::new(z.finish()?.into_inner());
    let hash = util::hex(&json);
    keep_packed(uid, v, mini.clone(), hash.clone());
    Ok((mini, hash))
}

/// Also used by `load`, so the first save after opening is cheap and keeps each version byte for byte.
pub(crate) fn keep_packed(uid: &str, v: &Arc<Version>, mini: Arc<Vec<u8>>, hash: String) {
    let mut all = PACKED.lock().unwrap_or_else(|p| p.into_inner());
    all.retain(|_, c| c.version.strong_count() > 0);
    // the Weak keeps the address from being reused, so the pointer says it is the same version
    all.insert((uid.to_owned(), v.id), Packed { version: Arc::downgrade(v), mini, hash });
}
