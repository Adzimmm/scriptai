//! English and Malay. The English text is the key, so screens stay readable: `tr("Open file…")`.

use std::collections::HashMap;
use std::sync::OnceLock;
use std::sync::atomic::{AtomicBool, Ordering};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Language {
    #[default]
    English,
    Malay,
}

static MALAY: AtomicBool = AtomicBool::new(false);

pub fn set_language(l: Language) {
    MALAY.store(l == Language::Malay, Ordering::Relaxed);
}

pub fn language() -> Language {
    if MALAY.load(Ordering::Relaxed) { Language::Malay } else { Language::English }
}

/// `English<TAB>Malay`, one a line. A missing line shows the English.
const TABLE: &str = include_str!("bm.tsv");

fn table() -> &'static HashMap<&'static str, &'static str> {
    static T: OnceLock<HashMap<&'static str, &'static str>> = OnceLock::new();
    T.get_or_init(|| TABLE.lines().filter_map(|l| l.split_once('\t')).filter(|(_, m)| !m.is_empty()).collect())
}

pub fn tr(english: &'static str) -> &'static str {
    if language() == Language::English { english } else { table().get(english).copied().unwrap_or(english) }
}

/// `tr` with values: `trf("{} of {}", &[&1, &3])`. Fills each `{}` in turn.
pub fn trf(english: &'static str, values: &[&dyn std::fmt::Display]) -> String {
    let mut out = String::new();
    let mut parts = tr(english).split("{}");
    out.push_str(parts.next().unwrap_or(""));
    for (i, p) in parts.enumerate() {
        if let Some(v) = values.get(i) {
            out.push_str(&v.to_string());
        }
        out.push_str(p);
    }
    out
}
