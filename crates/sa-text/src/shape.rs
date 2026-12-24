//! What a line of a script looks like, from its words alone. Malay and English.

use sa_model::{Element, caps};

const TIMES: [&str; 24] = [
    "DAY",
    "NIGHT",
    "DAWN",
    "DUSK",
    "MORNING",
    "AFTERNOON",
    "EVENING",
    "NOON",
    "MIDNIGHT",
    "SUNSET",
    "SUNRISE",
    "LATER",
    "CONTINUOUS",
    "PAGI",
    "PETANG",
    "MALAM",
    "SIANG",
    "SUBUH",
    "SENJA",
    "MAGHRIB",
    "HARI",
    "TENGAHARI",
    "ZOHOR",
    "ASAR",
];

pub const ON_SCREEN: &str = "ON-SCREEN TEXT:";

/// Letters, and none of them small.
pub fn all_caps(s: &str) -> bool {
    s.chars().any(char::is_alphabetic) && !s.chars().any(char::is_lowercase)
}

/// The text without its "(…)" pieces.
pub fn outside_parens(s: &str) -> String {
    let mut depth = 0;
    let keep = |c: &char| match c {
        '(' => {
            depth += 1;
            false
        }
        ')' if depth > 0 => {
            depth -= 1;
            false
        }
        _ => depth == 0,
    };
    s.chars().filter(keep).collect::<String>().trim().to_owned()
}

fn ends_with_time(s: &str) -> bool {
    let last = s.trim_end_matches(['.', ')']).rsplit(|c: char| !c.is_alphabetic()).next().unwrap_or("");
    TIMES.contains(&caps(last).as_ref())
}

/// "INT. …", "EXT …", "DALAM. …", "BABAK 3".
pub fn is_heading(s: &str) -> bool {
    let up = caps(s.trim());
    let dotted = [
        "INT./EXT",
        "EXT./INT",
        "INT/EXT",
        "EXT/INT",
        "I/E",
        "INT",
        "EXT",
        "EST",
        "DALAM/LUAR",
        "LUAR/DALAM",
        "DALAM",
        "LUAR",
    ];
    for p in dotted {
        let Some(rest) = up.strip_prefix(p) else { continue };
        let malay = p.contains("DALAM") || p.contains("LUAR");
        let shaped = all_caps(s) || ends_with_time(s);
        if let Some(r) = rest.strip_prefix('.') {
            return !r.starts_with('.') && (!malay || shaped);
        }
        if rest.starts_with(' ') && !malay && p != "EST" {
            return shaped;
        }
    }
    for p in ["BABAK ", "ADEGAN ", "SCENE "] {
        if let Some(rest) = up.strip_prefix(p) {
            let n = rest.chars().take_while(char::is_ascii_digit).count();
            let after = rest[n..].trim_start();
            return n > 0 && (all_caps(s) || after.is_empty() || after.starts_with(['-', ':', '.', '–', '—']));
        }
    }
    false
}

/// A heading typed loosely, without INT. or EXT.: "jetty dawn", "RUMAH API - MALAM".
pub fn maybe_heading(s: &str) -> bool {
    let n = s.split_whitespace().filter(|w| w.chars().any(char::is_alphanumeric)).count();
    (2..=8).contains(&n) && s.len() <= 60 && ends_with_time(s) && !s.ends_with(['.', '!', '?', ',', ':', ')'])
}

pub fn is_transition(s: &str) -> bool {
    let t = s.trim();
    let starts = [
        "FADE IN",
        "FADE OUT",
        "FADE TO",
        "CUT TO",
        "SMASH CUT",
        "MATCH CUT",
        "DISSOLVE",
        "POTONG KE",
        "PUDAR",
        "BLACKOUT",
        "BERALIH KE",
    ];
    t.chars().count() <= 32 && all_caps(t) && (t.ends_with("TO:") || starts.iter().any(|p| t.starts_with(p)))
}

pub fn is_shot(s: &str) -> bool {
    let t = s.trim();
    let starts = [
        "CLOSE ON",
        "CLOSE UP",
        "CLOSE-UP",
        "CLOSEUP",
        "ANGLE ON",
        "WIDE SHOT",
        "WIDE ON",
        "INSERT",
        "POV",
        "P.O.V",
        "ECU ",
        "AERIAL",
        "TRACKING SHOT",
        "SHOT:",
        "SHOT ",
        "RAPAT PADA",
        "SUDUT ",
    ];
    t.chars().count() <= 60 && all_caps(t) && starts.iter().any(|p| t.starts_with(p))
}

/// Could be the name over a speech: a short line of capitals, extensions in brackets allowed.
pub fn is_cue(s: &str) -> bool {
    let name = outside_parens(s);
    let name = name.trim_end_matches('^').trim_end();
    all_caps(name)
        && name.chars().count() <= 38
        && name.split_whitespace().count() <= 5
        && !name.ends_with(['.', '!', '?', ':', ',', ';', '-', '…'])
        && !name.contains(['.', '!', '?'].map(|c| format!("{c} ")).join("").as_str())
        && !is_heading(s)
        && !is_transition(s)
        && !is_shot(s)
}

pub fn is_paren(s: &str) -> bool {
    s.starts_with('(') && s.ends_with(')')
}

/// The number in front of a heading: "12A  INT. RUMAH - DAY" gives "12A".
pub fn scene_number(s: &str) -> Option<&str> {
    let (first, rest) = s.trim().split_once(char::is_whitespace)?;
    (is_number(first) && is_heading(strip_number_end(rest.trim(), first.trim_end_matches('.'))))
        .then_some(first.trim_end_matches('.'))
}

/// "12", "12A", "3."
pub fn is_number(s: &str) -> bool {
    let s = s.strip_suffix('.').unwrap_or(s);
    let digits = s.chars().take_while(char::is_ascii_digit).count();
    (1..=4).contains(&digits) && s.len() - digits <= 1 && s[digits..].chars().all(|c| c.is_ascii_uppercase())
}

fn strip_number_end<'a>(s: &'a str, n: &str) -> &'a str {
    match s.strip_suffix(n) {
        Some(r) if r.ends_with(char::is_whitespace) => r.trim_end(),
        _ => s,
    }
}

/// A heading line without the scene numbers printed in the margins.
pub fn unnumbered(s: &str) -> &str {
    match scene_number(s) {
        Some(n) => {
            let rest = s.trim().split_once(char::is_whitespace).map_or("", |x| x.1).trim();
            strip_number_end(rest, n)
        }
        None => s,
    }
}

/// The Element a capitals line has when nothing around it says otherwise.
pub fn lone(s: &str) -> Element {
    if is_heading(s) {
        Element::SceneHeading
    } else if is_transition(s) {
        Element::Transition
    } else if is_shot(s) {
        Element::Shot
    } else {
        Element::Action
    }
}
