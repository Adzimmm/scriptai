//! What is inside the ZIP, and reading paragraphs that may come from a newer or a damaged file.

use crate::Version;
use sa_model::{Element, Id, Para, Paragraph, Project, Side};
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};
use std::collections::{BTreeMap, HashMap, HashSet};
use std::sync::Arc;

pub const APP: &str = "ScriptAI";
pub const MANIFEST: &str = "manifest.json";
pub const SCRIPT: &str = "script.jsonl";
pub const SIDE: &str = "side.json";
pub const SUGGESTIONS: &str = "suggestions.json";
pub const VERSIONS: &str = "versions/";
pub const MEDIA: &str = "media/";
/// Length of the per-paragraph fingerprint in the manifest.
pub const LINE_HASH: usize = 16;
/// Ids above this are from damage: the next free id must never overflow.
const MAX_ID: u64 = 1 << 53;

#[derive(Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Manifest {
    pub app: String,
    pub app_version: String,
    /// "major.minor"
    pub format: String,
    pub uid: String,
    pub next_id: u64,
    /// SHA-256 of every other entry.
    pub entries: BTreeMap<String, String>,
    /// Id and fingerprint of every script line, in order: says which lines are damaged or missing.
    pub paragraphs: Vec<(u64, String)>,
    /// Entry names, oldest version first.
    pub versions: Vec<String>,
    /// Entry name and picture name.
    pub media: Vec<(String, String)>,
    #[serde(flatten)]
    pub rest: Map<String, Value>,
}

pub fn parse_format(s: &str) -> Option<(u32, u32)> {
    let (a, b) = s.split_once('.')?;
    Some((a.parse().ok()?, b.parse().ok()?))
}

/// A line of the script. `newer` allows for things a later version may have added.
pub fn parse_para(v: &[u8], newer: bool) -> Option<(Paragraph, Option<String>)> {
    if let Ok(p) = serde_json::from_slice::<Paragraph>(v) {
        return Some((p, None));
    }
    if !newer {
        return None;
    }
    let mut v: Value = serde_json::from_slice(v).ok()?;
    let o = v.as_object_mut()?;
    let mut unknown = None;
    if let Some(el) = o.get("el")
        && serde_json::from_value::<Element>(el.clone()).is_err()
    {
        unknown = el.as_str().map(str::to_owned);
        o.insert("el".into(), "General".into());
    }
    // drop whatever still cannot be read; the words matter most
    for key in ["", "marks", "scene", "dual", "versions", "foreign", "styles"] {
        v.as_object_mut()?.remove(key);
        if let Ok(p) = serde_json::from_value::<Paragraph>(v.clone()) {
            return Some((p, unknown));
        }
    }
    None
}

pub fn parse_version(data: &[u8], newer: bool) -> Option<Version> {
    if let Ok(v) = serde_json::from_slice::<Version>(data) {
        return Some(v);
    }
    if !newer {
        return None;
    }
    let v: Value = serde_json::from_slice(data).ok()?;
    let project = v.get("project")?;
    let paras = project.get("paras")?.as_array()?;
    Some(Version {
        id: v.get("id")?.as_u64()?,
        name: v.get("name").and_then(Value::as_str).unwrap_or_default().to_owned(),
        auto: v.get("auto").and_then(Value::as_bool).unwrap_or_default(),
        time: v.get("time").and_then(Value::as_i64).unwrap_or_default(),
        pages: v.get("pages").and_then(Value::as_u64).unwrap_or_default() as u32,
        project: Arc::new(Project {
            uid: project.get("uid").and_then(Value::as_str).unwrap_or_default().to_owned(),
            paras: paras
                .iter()
                .filter_map(|p| parse_para(&serde_json::to_vec(p).ok()?, true))
                .map(|(p, _)| Arc::new(p))
                .collect(),
            side: Arc::new(
                project.get("side").and_then(|s| serde_json::from_value::<Side>(s.clone()).ok()).unwrap_or_default(),
            ),
            next_id: project.get("next_id").and_then(Value::as_u64).unwrap_or(1),
        }),
    })
}

fn sound(p: &Paragraph) -> bool {
    let ok = |a: usize, b: usize| a <= b && p.text.is_char_boundary(a) && p.text.is_char_boundary(b);
    let mut end = 0;
    p.id.0 > 0
        && p.id.0 < MAX_ID
        && p.styles.iter().all(|s| {
            let good = s.start >= end && s.start < s.end && ok(s.start, s.end);
            end = s.end;
            good
        })
        && p.marks.iter().all(|m| m.id.0 < MAX_ID && ok(m.start, m.end))
        && p.versions.as_ref().is_none_or(|v| v.active < v.options.len())
}

/// Other parts of the app trust offsets and ids; a file must not be able to make them panic.
pub fn sanitize(paras: &mut [Para]) {
    let mut seen = HashSet::new();
    let mut next = paras.iter().map(|p| p.id.0).filter(|i| *i < MAX_ID).max().unwrap_or(0) + 1;
    for para in paras {
        let fresh = !seen.insert(para.id);
        if !fresh && sound(para) {
            continue;
        }
        let p = Arc::make_mut(para);
        if fresh || p.id.0 == 0 || p.id.0 >= MAX_ID {
            p.id = Id(next);
            next += 1;
            seen.insert(p.id);
        }
        let len = p.text.len();
        let floor = |t: &str, mut i: usize| {
            i = i.min(len);
            while !t.is_char_boundary(i) {
                i -= 1;
            }
            i
        };
        let mut end = 0;
        p.styles.sort_by_key(|s| s.start);
        p.styles.retain_mut(|s| {
            s.start = floor(&p.text, s.start).max(end);
            s.end = floor(&p.text, s.end).max(s.start);
            end = s.end;
            s.start < s.end
        });
        p.marks.retain(|m| m.id.0 < MAX_ID);
        for m in &mut p.marks {
            m.start = floor(&p.text, m.start);
            m.end = floor(&p.text, m.end).max(m.start);
        }
        if p.versions.as_ref().is_some_and(|v| v.active >= v.options.len()) {
            p.versions = None;
        }
    }
}

pub fn next_id(paras: &[Para], claimed: u64) -> u64 {
    paras.iter().map(|p| p.max_id().saturating_add(1)).fold(claimed.min(MAX_ID), u64::max).clamp(1, MAX_ID)
}

/// Versions mostly repeat the script: share the paragraphs to save memory.
pub fn share(v: &mut Version, known: &mut HashMap<Id, Para>) {
    let p = Arc::make_mut(&mut v.project);
    for para in &mut p.paras {
        match known.get(&para.id) {
            Some(k) if k == para => *para = k.clone(),
            _ => {
                known.insert(para.id, para.clone());
            }
        }
    }
}
