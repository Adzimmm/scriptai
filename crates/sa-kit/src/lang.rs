//! English and Malay. The English text is the key, so screens stay readable: `tr("Open file…")`.

use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Mutex, OnceLock, PoisonError};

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
    let t = if language() == Language::English { english } else { table().get(english).copied().unwrap_or(english) };
    if cfg!(target_os = "macos") { t } else { for_a_pc(t) }
}

/// The texts are written for the Mac. The few that name it are kept here in Windows' words.
fn for_a_pc(t: &'static str) -> &'static str {
    if !t.contains("Mac") && !t.contains("Finder") {
        return t;
    }
    static DONE: Mutex<Option<HashMap<&'static str, &'static str>>> = Mutex::new(None);
    let mut done = DONE.lock().unwrap_or_else(PoisonError::into_inner);
    done.get_or_insert_default().entry(t).or_insert_with(|| {
        let t = t.replace("this Mac", "this PC").replace("Mac ini", "PC ini").replace("the Mac", "Windows");
        t.replace("seperti Mac", "seperti Windows").replace("Finder", "File Explorer").leak()
    })
}

/// "⇧⌘N" as Windows writes it: "Ctrl+Shift+N". Also inside a sentence.
pub fn keys_text(t: &str) -> std::borrow::Cow<'_, str> {
    if cfg!(target_os = "macos") || !t.contains(['⌘', '⌥', '⇧', '⌃', '⏎', '⌫']) {
        t.into()
    } else {
        pc_keys(t).into()
    }
}

fn pc_keys(t: &str) -> String {
    let mut out = String::new();
    let (mut ctrl, mut alt, mut shift) = (false, false, false);
    for c in t.chars() {
        match c {
            '⌘' | '⌃' => ctrl = true,
            '⌥' => alt = true,
            '⇧' => shift = true,
            c => {
                for (on, name) in [(&mut ctrl, "Ctrl+"), (&mut alt, "Alt+"), (&mut shift, "Shift+")] {
                    if std::mem::take(on) {
                        out.push_str(name);
                    }
                }
                match c {
                    '⏎' => out.push_str("Enter"),
                    '⌫' => out.push_str("Backspace"),
                    c => out.push(c),
                }
            }
        }
    }
    out
}

#[cfg(test)]
mod pc {
    #[test]
    fn keys_in_windows_words() {
        for (mac, pc) in [("⇧⌘N", "Ctrl+Shift+N"), ("  ⌘⏎", "  Ctrl+Enter"), ("⌥↑", "Alt+↑"), ("⌘⌫", "Ctrl+Backspace")]
        {
            assert_eq!(super::pc_keys(mac), pc);
        }
        assert_eq!(super::pc_keys("list, and ⌘Z brings it back."), "list, and Ctrl+Z brings it back.");
        assert_eq!(super::for_a_pc("Same as the Mac"), "Same as Windows");
        assert_eq!(super::for_a_pc("Tiada dalam Mac ini. Pasang dahulu."), "Tiada dalam PC ini. Pasang dahulu.");
    }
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
