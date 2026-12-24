//! Reading a `.scriptai`, and saving what can be saved from a damaged one.

use crate::format::{self, Manifest};
use crate::util;
use crate::{Bundle, FORMAT, FileError, Opened, Stamp, Version, extras, save};
use sa_model::{Element, Id, Para, Paragraph, Project, Side};
use serde_json::Value;
use std::collections::{HashMap, HashSet};
use std::io::{Cursor, Read};
use std::path::Path;
use std::sync::Arc;
use zip::{ZipArchive, ZipWriter};

/// Limits, so that a small hostile file cannot take all the memory.
const FILE_CAP: u64 = 1 << 30;
const TEXT_CAP: usize = 64 << 20;
const MEDIA_CAP: usize = 256 << 20;
const ENTRY_COUNT: usize = 20_000;

#[derive(Default)]
struct Entry {
    data: Vec<u8>,
    /// Read to the end with the ZIP's own checksum right.
    complete: bool,
}

#[derive(Default)]
struct Entries {
    map: HashMap<String, Entry>,
    order: Vec<String>,
    /// Bytes we may still unpack.
    budget: usize,
    /// The ZIP's table of contents could not be used.
    broken: bool,
}

impl Entries {
    fn add(&mut self, name: String, reader: &mut dyn Read) {
        if self.map.get(&name).is_some_and(|e| e.complete) {
            return;
        }
        let cap = if name.starts_with(format::MEDIA) { MEDIA_CAP } else { TEXT_CAP }.min(self.budget);
        let mut data = Vec::new();
        let mut chunk = vec![0; 64 << 10];
        let complete = loop {
            match reader.read(&mut chunk) {
                Ok(0) => break true,
                Ok(n) if data.len() + n > cap => break false,
                Ok(n) => data.extend_from_slice(&chunk[..n]),
                // what came before the error is kept
                Err(_) => break false,
            }
        };
        self.budget = self.budget.saturating_sub(data.len());
        match self.map.get_mut(&name) {
            Some(old) => {
                if complete || data.len() > old.data.len() {
                    *old = Entry { data, complete };
                }
            }
            None => {
                self.order.push(name.clone());
                self.map.insert(name, Entry { data, complete });
            }
        }
    }
}

fn read_entries(bytes: &[u8]) -> Entries {
    let mut e = Entries { budget: (bytes.len().saturating_mul(20)).clamp(256 << 20, 1 << 30), ..Default::default() };
    let mut listed = false;
    if let Ok(mut a) = ZipArchive::new(Cursor::new(bytes))
        && a.len() <= ENTRY_COUNT
    {
        listed = true;
        for i in 0..a.len() {
            match a.by_index(i) {
                Ok(mut f) => {
                    let name = f.name().map(|n| n.into_owned()).unwrap_or_default();
                    e.add(name, &mut f);
                }
                Err(_) => listed = false,
            }
        }
    }
    e.broken = !listed;
    // the header in front of an entry may give more of it than the list did
    if !listed || e.map.values().any(|x| !x.complete) {
        scan(bytes, &mut e);
    }
    e
}

/// Look for the header in front of each entry, without the table of contents.
fn scan(bytes: &[u8], e: &mut Entries) {
    let starts = bytes.windows(4).enumerate().filter(|(_, w)| *w == b"PK\x03\x04").map(|(i, _)| i);
    for at in starts.take(ENTRY_COUNT) {
        let mut rest = &bytes[at..];
        if let Ok(Some(mut f)) = zip::read::read_zipfile_from_stream(&mut rest) {
            let name = f.name().map(|n| n.into_owned()).unwrap_or_default();
            e.add(name, &mut f);
        }
    }
}

pub fn load(path: &Path) -> Result<Opened, FileError> {
    let meta = std::fs::metadata(path).map_err(util::file_error)?;
    if !meta.is_file() {
        return Err(FileError::NotOurs);
    }
    if meta.len() > FILE_CAP {
        return Err(FileError::Damaged);
    }
    let mut bytes = Vec::new();
    std::fs::File::open(path)?.take(FILE_CAP).read_to_end(&mut bytes)?;
    let stamp = Stamp { len: bytes.len() as u64, modified: save::nanos(&meta), hash: util::hex(&bytes) };
    // the ZIP reader is not ours: a panic in it must not take the app and other open scripts down
    let mut opened = std::panic::catch_unwind(|| open(&bytes)).unwrap_or(Err(FileError::Damaged))?;
    opened.stamp = Some(stamp);
    Ok(opened)
}

/// The number after `"id":` in a line too damaged to read.
fn id_in(line: &[u8]) -> Option<u64> {
    let at = line.windows(5).position(|w| w == b"\"id\":")? + 5;
    let digits: String = line[at..].iter().take_while(|b| b.is_ascii_digit()).map(|&b| b as char).collect();
    digits.parse().ok()
}

fn plural(n: usize, one: &str, many: &str) -> String {
    format!("{n} {}", if n == 1 { one } else { many })
}

struct Script {
    paras: Vec<Para>,
    /// Lines as read, for the fields a newer version added.
    lines: Vec<Vec<u8>>,
    elements: HashMap<u64, String>,
}

fn read_script(
    entry: Option<&Entry>,
    intact: bool,
    list: &[(u64, String)],
    old: &HashMap<u64, Para>,
    newest: &[Para],
    newer: bool,
    notes: &mut Vec<String>,
) -> Script {
    let mut out = Script { paras: Vec::new(), lines: Vec::new(), elements: HashMap::new() };
    let data = entry.map_or(&[][..], |e| &e.data);
    // None = a line that cannot be read
    let lines: Vec<(&[u8], Option<Para>)> = data
        .split(|&b| b == b'\n')
        .filter(|l| !l.is_empty())
        .map(|l| {
            let p = format::parse_para(l, newer).map(|(p, element)| {
                if let Some(el) = element {
                    out.elements.insert(p.id.0, el);
                }
                Arc::new(p)
            });
            (l, p)
        })
        .collect();
    if newer {
        out.lines = lines.iter().map(|(l, _)| l.to_vec()).collect();
    }
    if intact && lines.iter().all(|(_, p)| p.is_some()) {
        out.paras = lines.into_iter().filter_map(|(_, p)| p).collect();
        return out;
    }

    let (mut from_version, mut unsure, mut lost) = (0, 0, 0);
    if !list.is_empty() {
        let mut by_hash = HashMap::new();
        let mut by_id = HashMap::new();
        for (l, p) in &lines {
            if let Some(p) = p {
                by_hash.insert(util::short(l, format::LINE_HASH), p.clone());
                by_id.insert(p.id.0, p.clone());
            }
        }
        for (id, hash) in list {
            if let Some(p) = by_hash.get(hash) {
                out.paras.push(p.clone());
            } else if let Some(p) = old.get(id) {
                out.paras.push(p.clone());
                from_version += 1;
            } else if let Some(p) = by_id.get(id) {
                out.paras.push(p.clone());
                unsure += 1;
            } else {
                lost += 1;
            }
        }
    } else {
        let present: HashSet<u64> = lines
            .iter()
            .filter_map(|(l, p)| p.as_ref().map(|p| p.id.0).or_else(|| id_in(l).filter(|i| old.contains_key(i))))
            .collect();
        let at: HashMap<u64, usize> = newest.iter().enumerate().map(|(i, p)| (p.id.0, i)).collect();
        // the version's paragraphs between the last good one and the next
        let fill = |paras: &mut Vec<Para>, next: Option<u64>| {
            let from = match paras.last() {
                Some(p) => at.get(&p.id.0).map(|i| i + 1),
                None => Some(0),
            };
            let Some(from) = from else { return 0 };
            let to = match next {
                Some(id) => at.get(&id).copied(),
                None => Some(newest.len()),
            };
            let Some(to) = to.filter(|to| *to >= from) else { return 0 };
            let before = paras.len();
            paras.extend(newest[from..to].iter().filter(|p| !present.contains(&p.id.0)).cloned());
            paras.len() - before
        };
        let mut gap = false;
        for (l, p) in &lines {
            match p {
                Some(p) => {
                    if std::mem::take(&mut gap) {
                        from_version += fill(&mut out.paras, Some(p.id.0));
                    }
                    out.paras.push(p.clone());
                }
                None => match id_in(l).and_then(|i| old.get(&i)) {
                    Some(p) => {
                        out.paras.push(p.clone());
                        from_version += 1;
                    }
                    None => {
                        lost += 1;
                        gap = true;
                    }
                },
            }
        }
        if gap || entry.is_none_or(|e| !e.complete) {
            from_version += fill(&mut out.paras, None);
        }
        if !intact {
            notes.push("Some text may be wrong. Please read it through.".into());
        }
    }
    if from_version > 0 {
        notes.push(format!(
            "{} taken from an older version.",
            plural(from_version, "damaged paragraph was", "damaged paragraphs were")
        ));
    }
    if unsure > 0 {
        notes.push(format!("{} be wrong.", plural(unsure, "paragraph may", "paragraphs may")));
    }
    if lost > 0 {
        notes.push(format!("{} could not be recovered.", plural(lost, "line", "lines")));
    }
    out
}

fn open(bytes: &[u8]) -> Result<Opened, FileError> {
    let entries = read_entries(bytes);
    let manifest_entry = entries.map.get(format::MANIFEST);
    let manifest: Option<Manifest> = manifest_entry.and_then(|e| serde_json::from_slice(&e.data).ok());
    let ours = manifest.as_ref().is_some_and(|m| m.app == format::APP) || entries.map.contains_key(format::SCRIPT);
    if !ours {
        let cut_inside =
            entries.broken && bytes.starts_with(b"PK\x03\x04") && bytes.get(30..43) == Some(b"manifest.json");
        return Err(if cut_inside { FileError::Damaged } else { FileError::NotOurs });
    }
    // only a manifest that passed the ZIP checksum may overrule what else is in the file
    let trusted = manifest.is_some() && manifest_entry.is_some_and(|e| e.complete);
    let manifest = manifest.unwrap_or_default();
    let version = format::parse_format(&manifest.format).unwrap_or(FORMAT);
    let newer = version > FORMAT;
    let intact = |name: &str| {
        entries.map.get(name).is_some_and(|e| match manifest.entries.get(name) {
            Some(h) if trusted => *h == util::hex(&e.data),
            _ => e.complete,
        })
    };
    let mut notes = Vec::new();
    if entries.broken || !trusted {
        notes.push("The file's list of contents was damaged. Its parts were read one by one.".to_owned());
    }

    // versions, oldest first
    let mut names: Vec<&str> = manifest.versions.iter().map(String::as_str).filter(|_| trusted).collect();
    let listed: HashSet<&str> = names.iter().copied().collect();
    let unlisted: Vec<&str> = entries
        .order
        .iter()
        .map(String::as_str)
        .filter(|n| n.starts_with(format::VERSIONS) && !listed.contains(n))
        .collect();
    names.extend(&unlisted);
    let mut versions: Vec<(&str, Version)> = Vec::new();
    let mut bad_versions = 0;
    for name in names {
        match entries.map.get(name).and_then(|e| format::parse_version(&e.data, newer)) {
            Some(mut v) => {
                format::sanitize(&mut Arc::make_mut(&mut v.project).paras);
                versions.push((name, v));
            }
            None => bad_versions += 1,
        }
    }
    if !trusted {
        versions.sort_by_key(|(_, v)| (v.time, v.id));
    }
    if bad_versions > 0 {
        notes.push(format!("{} could not be read.", plural(bad_versions, "old version", "old versions")));
    }
    let mut old: HashMap<u64, Para> = HashMap::new();
    for (_, v) in &versions {
        old.extend(v.project.paras.iter().map(|p| (p.id.0, p.clone())));
    }
    let newest = versions.last().map(|(_, v)| v.project.clone());

    let script_entry = entries.map.get(format::SCRIPT);
    let mut script = read_script(
        script_entry,
        intact(format::SCRIPT),
        if trusted { &manifest.paragraphs } else { &[] },
        &old,
        newest.as_ref().map_or(&[][..], |p| &p.paras),
        newer,
        &mut notes,
    );
    if script.paras.is_empty() {
        match &newest {
            Some(p) if !p.paras.is_empty() => {
                script.paras = p.paras.clone();
                notes.push("The script was taken from the newest version.".into());
            }
            _ if script_entry.is_some_and(|e| e.complete && e.data.is_empty()) => {}
            _ => return Err(FileError::Damaged),
        }
    }
    if script.paras.is_empty() {
        script.paras.push(Arc::new(Paragraph::new(Id(manifest.next_id.max(1)), Element::Action, "")));
    }
    format::sanitize(&mut script.paras);

    let side_data = entries.map.get(format::SIDE).map(|e| &e.data);
    let side: Side = match side_data.and_then(|d| serde_json::from_slice(d).ok()) {
        Some(s) => {
            if !intact(format::SIDE) {
                notes.push("The title page and notes about the script may be wrong.".into());
            }
            s
        }
        None => match &newest {
            Some(p) => {
                notes.push("The title page and settings were taken from an older version.".into());
                (*p.side).clone()
            }
            None => {
                notes.push("The title page and settings could not be read.".into());
                Side::default()
            }
        },
    };

    let suggestions = match entries.map.get(format::SUGGESTIONS).map(|e| serde_json::from_slice(&e.data)) {
        Some(Ok(v)) => v,
        _ => {
            notes.push("The waiting suggestions could not be read.".into());
            Value::Null
        }
    };

    let mut media = Vec::new();
    let mut bad_media = 0;
    let media_list: Vec<(&str, &str)> = if trusted {
        manifest.media.iter().map(|(e, n)| (e.as_str(), n.as_str())).collect()
    } else {
        entries.order.iter().filter_map(|e| Some((e.as_str(), e.strip_prefix(format::MEDIA)?))).collect()
    };
    for (entry, name) in media_list {
        match entries.map.get(entry) {
            Some(e) if e.complete || intact(entry) => media.push((name.to_owned(), Arc::new(e.data.clone()))),
            _ => bad_media += 1,
        }
    }
    if bad_media > 0 {
        notes.push(format!("{} could not be read.", plural(bad_media, "picture", "pictures")));
    }

    let uid = [Some(&manifest.uid), newest.as_ref().map(|p| &p.uid)]
        .into_iter()
        .flatten()
        .find(|u| !u.is_empty())
        .cloned()
        .unwrap_or_else(|| util::short(bytes, 32));
    let claimed = versions.iter().map(|(_, v)| v.project.next_id).fold(manifest.next_id, u64::max);
    let next_id = format::next_id(&script.paras, claimed);

    remember_extras(&uid, version, &manifest, &entries, &script, &side);

    let mut known: HashMap<_, _> = script.paras.iter().map(|p| (p.id, p.clone())).collect();
    let versions = versions
        .into_iter()
        .map(|(name, mut v)| {
            format::share(&mut v, &mut known);
            let v = Arc::new(v);
            if intact(name)
                && let Some(mini) = mini_of(bytes, name)
                && let Some(e) = entries.map.get(name)
            {
                save::keep_packed(&uid, &v, Arc::new(mini), util::hex(&e.data));
            }
            v
        })
        .collect();

    let project = Project { uid, paras: script.paras, side: Arc::new(side), next_id };
    let read_only = version.0 > FORMAT.0;
    Ok(Opened { bundle: Bundle { project, versions, suggestions, media }, stamp: None, read_only, repaired: notes })
}

/// One entry, still compressed, as a ZIP of its own.
fn mini_of(bytes: &[u8], name: &str) -> Option<Vec<u8>> {
    let mut a = ZipArchive::new(Cursor::new(bytes)).ok()?;
    let index = a.index_for_name(name)?;
    let mut z = ZipWriter::new(Cursor::new(Vec::new()));
    z.raw_copy_file_rename(a.by_index_raw(index).ok()?, "v").ok()?;
    Some(z.finish().ok()?.into_inner())
}

fn remember_extras(
    uid: &str,
    version: (u32, u32),
    manifest: &Manifest,
    entries: &Entries,
    script: &Script,
    side: &Side,
) {
    if version <= FORMAT {
        extras::remember(uid, None);
        return;
    }
    let mut paras = HashMap::new();
    for line in &script.lines {
        if let Ok(theirs) = serde_json::from_slice::<Value>(line)
            && let Some((p, _)) = format::parse_para(line, true)
            && let Ok(ours) = serde_json::to_value(&p)
            && let Some(lost) = extras::lost(&theirs, &ours)
        {
            paras.insert(p.id.0, lost);
        }
    }
    let side = entries
        .map
        .get(format::SIDE)
        .and_then(|e| serde_json::from_slice::<Value>(&e.data).ok())
        .and_then(|theirs| extras::lost(&theirs, &serde_json::to_value(side).ok()?));
    let known = |n: &str| {
        [format::MANIFEST, format::SCRIPT, format::SIDE, format::SUGGESTIONS].contains(&n)
            || n.starts_with(format::VERSIONS)
            || n.starts_with(format::MEDIA)
    };
    let other = entries.map.iter().filter(|(n, e)| !known(n) && e.complete);
    extras::remember(
        uid,
        Some(extras::Extras {
            minor: if version.0 == FORMAT.0 { version.1 } else { 0 },
            manifest: manifest.rest.clone(),
            side,
            paras,
            elements: script.elements.clone(),
            entries: other.map(|(n, e)| (n.clone(), e.data.clone())).collect(),
        }),
    );
}
