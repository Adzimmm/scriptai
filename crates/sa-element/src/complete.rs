use sa_model::{Para, Pos};
use std::ops::Range;

/// Names, places and times already in the script, the most used first.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Memory {
    pub names: Vec<String>,
    pub places: Vec<String>,
    pub times: Vec<String>,
}

impl Memory {
    /// STUB.
    pub fn read(paras: &[Para]) -> Memory {
        let mut m = Memory::default();
        for p in paras.iter().filter(|p| p.element == sa_model::Element::Character) {
            let n = sa_model::caps(crate::cue_name(&p.text)).into_owned();
            if !n.is_empty() && !m.names.contains(&n) {
                m.names.push(n);
            }
        }
        m
    }
}

/// One line of the Autocomplete list.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Completion {
    /// What to put in place of `range` (bytes of the paragraph's text).
    pub text: String,
    pub range: Range<usize>,
    /// A few grey words on the right: "off screen", "voice over", "last here in scene 2". English, for `tr()`.
    pub detail: &'static str,
}

/// The list for the cursor, best first, at most 6; empty when there is nothing useful. Appears after one letter.
/// STUB: character names only.
pub fn complete(m: &Memory, paras: &[Para], pos: Pos) -> Vec<Completion> {
    let Some(p) = paras.get(pos.para) else { return Vec::new() };
    if p.element != sa_model::Element::Character || pos.at != p.text.len() || p.is_blank() {
        return Vec::new();
    }
    let typed = sa_model::caps(&p.text);
    m.names
        .iter()
        .filter(|n| n.starts_with(typed.as_ref()) && n.as_str() != typed.as_ref())
        .flat_map(|n| [(n.clone(), ""), (format!("{n} (O.S.)"), "off screen"), (format!("{n} (V.O.)"), "voice over")])
        .take(6)
        .map(|(text, detail)| Completion { text, range: 0..p.text.len(), detail })
        .collect()
}
