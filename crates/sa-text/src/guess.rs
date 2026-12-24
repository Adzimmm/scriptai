//! From the lines of an old script to Elements.

use crate::shape::*;
use crate::{Guess, RawLine};
use sa_model::{Element, caps};
use std::collections::{HashMap, HashSet};

use Element::{Action, Character, Dialogue, OnScreenText, Parenthetical, SceneHeading, Shot, Transition};

/// Where this file puts its columns, in inches.
struct Columns {
    action: f32,
    dialogue: f32,
    cue: f32,
}

#[derive(Clone, Copy, PartialEq)]
enum Column {
    Action,
    Dialogue,
    Paren,
    Cue,
    Right,
    Other,
}

pub fn guess(lines: Vec<RawLine>) -> Vec<Guess> {
    run(lines.into_iter().map(|l| (l, None)).collect())
}

/// `guess` with the Element already known for some lines (a Word style says so).
pub(crate) fn run(lines: Vec<(RawLine, Option<Element>)>) -> Vec<Guess> {
    let lines = clean(lines);
    let cols = columns(&lines);
    let known = names(&lines);
    let blanks = lines.iter().skip(1).any(|l| l.0.gap > 0);
    let mut c = Ctx { out: Vec::new(), speech: false, last_len: 0, last_col: Column::Other, doubt: false };
    for i in 0..lines.len() {
        let (line, forced) = &lines[i];
        let next = lines.get(i + 1).map(|l| &l.0);
        if let Some(e) = *forced {
            c.push(line.clone(), vec![(e, forced_text(e, &line.text))], true, None);
            continue;
        }
        let col = cols.as_ref().filter(|_| line.indent.is_some()).map(|k| column(k, line));
        if c.join(line, col) {
            continue;
        }
        // a speech typed with a space between two of its lines goes on
        let same_speech = col == Some(Column::Dialogue) && c.last_col == Column::Dialogue;
        if line.gap > 0 && !same_speech {
            c.speech = false;
            c.doubt = false;
        }
        match col {
            Some(col) => c.placed(line, next, col, cols.as_ref(), &known),
            None => c.worded(line, next, &known, blanks),
        }
        c.last_col = col.unwrap_or(Column::Other);
        c.last_len = line.text.chars().count();
    }
    c.out
}

fn forced_text(e: Element, t: &str) -> String {
    let t = if e == SceneHeading { unnumbered(t) } else { t };
    t.to_owned()
}

/// Drop what the page adds by itself: page numbers, (MORE), CONTINUED, (CONT'D).
fn clean(lines: Vec<(RawLine, Option<Element>)>) -> Vec<(RawLine, Option<Element>)> {
    let mut out: Vec<(RawLine, Option<Element>)> = Vec::with_capacity(lines.len());
    let mut broken: Option<String> = None;
    let mut cue = String::new();
    for (mut l, forced) in lines {
        l.text = l.text.split_whitespace().collect::<Vec<_>>().join(" ");
        if l.text.is_empty() {
            continue;
        }
        let up = caps(&l.text).into_owned();
        let bare = up.trim_matches(|c: char| !c.is_alphanumeric());
        let continued = matches!(bare, "CONTINUED" | "SAMBUNGAN" | "BERSAMBUNG")
            || ["CONTINUED:", "(CONTINUED", "SAMBUNGAN:"].iter().any(|p| up.starts_with(p));
        if matches!(up.as_str(), "(MORE)" | "(LAGI)" | "(BERSAMBUNG)") {
            broken = Some(cue.clone());
            continue;
        }
        let paged = l.page > 0 && l.indent.is_some_and(|x| x > 4.5);
        if continued || (paged && is_number(&l.text) && l.text.ends_with('.')) {
            continue;
        }
        let mut more = false;
        for tail in ["(CONT'D)", "(CONT’D)", "(CONTD)", "(SAMB.)", "(SAMBUNGAN)", "(CONTINUED)"] {
            if let Some(at) = up.find(tail) {
                l.text.replace_range(at..at + tail.len(), "");
                l.text = l.text.split_whitespace().collect::<Vec<_>>().join(" ");
                more = true;
                break;
            }
        }
        if is_cue(&l.text) {
            // the same speech going on overleaf: its name is the app's, not the writer's
            let again = broken.take().is_some_and(|c| more && c == l.text);
            if again {
                continue;
            }
            cue = l.text.clone();
        }
        out.push((l, forced));
    }
    out
}

fn mode(v: &[f32]) -> Option<f32> {
    let mut count: HashMap<i32, usize> = HashMap::new();
    for x in v {
        *count.entry((x * 10.0).round() as i32).or_default() += 1;
    }
    count.into_iter().max_by_key(|(k, n)| (*n, -k)).map(|(k, _)| k as f32 / 10.0)
}

/// None when the indents say nothing (everything on one margin).
fn columns(lines: &[(RawLine, Option<Element>)]) -> Option<Columns> {
    let all: Vec<f32> = lines.iter().filter_map(|l| l.0.indent).collect();
    if all.is_empty() {
        return None;
    }
    let headings: Vec<f32> =
        lines.iter().filter(|l| is_heading(unnumbered(&l.0.text))).filter_map(|l| l.0.indent).collect();
    let action = mode(&headings).or_else(|| {
        let need = (all.len() / 20).max(2);
        let mut common: Vec<f32> =
            all.iter().copied().filter(|x| all.iter().filter(|y| (**y - x).abs() < 0.15).count() >= need).collect();
        common.sort_by(f32::total_cmp);
        // one line of prose further left is enough to show where the Action margin is
        let prose = lines.iter().filter(|l| l.0.text.chars().any(char::is_lowercase)).filter_map(|l| l.0.indent);
        common.first().copied().map(|c| prose.fold(c, f32::min))
    })?;
    let indented = all.iter().filter(|x| **x - action > 0.6).count();
    if indented == 0 || (indented < 2 && all.len() > 6) {
        return None;
    }
    let mut cue = Vec::new();
    let mut talk = Vec::new();
    for (i, (l, _)) in lines.iter().enumerate() {
        let Some(x) = l.indent else { continue };
        let d = x - action;
        if d < 0.45 || d > 3.2 || l.text.starts_with('(') {
            continue;
        }
        let next = lines.get(i + 1).and_then(|n| n.0.indent.map(|y| (y, &n.0.text)));
        if d > 1.1 && is_cue(&l.text) && next.is_some_and(|(y, t)| y < x - 0.2 || t.starts_with('(')) {
            cue.push(x);
        } else if !is_cue(&l.text) {
            talk.push(x);
        }
    }
    let cue = mode(&cue).unwrap_or(action + 2.0);
    talk.retain(|x| *x < cue - 0.3);
    let dialogue = mode(&talk).unwrap_or(action + 1.0);
    Some(Columns { action, dialogue, cue })
}

fn column(c: &Columns, l: &RawLine) -> Column {
    let x = l.indent.unwrap_or(c.action);
    let d = x - c.action;
    if d < 0.45 {
        Column::Action
    } else if d >= 3.0 || (d > 1.2 && is_transition(&l.text)) {
        Column::Right
    } else if l.text.starts_with('(') {
        Column::Paren
    } else if x > c.dialogue + 0.35 && is_cue(&l.text) {
        Column::Cue
    } else if (x - c.dialogue).abs() <= 0.3 {
        Column::Dialogue
    } else if (x - c.cue).abs() <= 0.3 {
        Column::Cue
    } else {
        Column::Other
    }
}

/// Names that certainly speak somewhere: "AINA: …" or capitals directly over a line of speech.
fn names(lines: &[(RawLine, Option<Element>)]) -> HashSet<String> {
    let mut out = HashSet::new();
    for (i, (l, _)) in lines.iter().enumerate() {
        if let Some((name, _, _)) = colon_cue(&l.text) {
            out.insert(caps(&outside_parens(name)).into_owned());
        } else if is_cue(&l.text) && lines.get(i + 1).is_some_and(|n| n.0.gap == 0 && !all_caps(&n.0.text)) {
            out.insert(outside_parens(&l.text));
        }
    }
    out
}

/// "AINA: Pak Man, …" gives the name, where the speech starts, and whether the name is in capitals.
fn colon_cue(s: &str) -> Option<(&str, usize, bool)> {
    let at = s.find(':')?;
    let name = s[..at].trim_end();
    let bare = outside_parens(name);
    let not_names = [
        "NOTE", "NOTA", "TAJUK", "TITLE", "MASA", "LOKASI", "LOCATION", "TIME", "SCENE", "BABAK", "ADEGAN", "PS",
        "DURATION", "TARIKH", "DATE", "WRITER", "PENULIS", "TEKS", "TEXT", "SFX", "MUSIC", "BUNYI", "WATAK",
    ];
    let up = caps(&bare);
    let words = bare.split_whitespace().count();
    let shaped = bare.split_whitespace().all(|w| w.chars().next().is_some_and(|c| c.is_uppercase() || c.is_numeric()));
    let ok = (1..=3).contains(&words)
        && bare.chars().count() <= 25
        && shaped
        && bare.chars().any(char::is_alphabetic)
        && !bare.contains(['.', ',', '!', '?', '-'])
        && !not_names.contains(&up.as_ref())
        && !is_transition(s)
        && !is_heading(s);
    let rest = s[at + 1..].trim_start();
    ok.then(|| (name, s.len() - rest.len(), all_caps(&bare)))
}

/// "The phone rings. ZUL": where the name starts.
fn trailing_cue(s: &str, known: &HashSet<String>) -> Option<usize> {
    let cut = s.rmatch_indices(['.', '!', '?']).find_map(|(i, _)| {
        let rest = &s[i + 1..];
        let t = rest.trim_start();
        (rest.len() > t.len() && !t.is_empty()).then_some(s.len() - t.len())
    })?;
    let tail = &s[cut..];
    let name = outside_parens(tail);
    let before = s[..cut].trim_end();
    (is_cue(tail)
        && name.split_whitespace().count() <= 3
        && !all_caps(before)
        && (name.len() > 2 || known.contains(&name)))
    .then_some(cut)
}

/// The text ends where a sentence can end.
fn ended(s: &str) -> bool {
    s.ends_with(['.', '!', '?', '"', '”', ')', ':', '…'])
}

struct Ctx {
    out: Vec<Guess>,
    /// Inside a speech: the next words are probably said.
    speech: bool,
    last_len: usize,
    last_col: Column,
    /// The speech began on a line the app is not sure about.
    doubt: bool,
}

impl Ctx {
    fn push(&mut self, raw: RawLine, parts: Vec<(Element, String)>, sure: bool, split: Option<(usize, Element)>) {
        self.speech = parts.last().is_some_and(|p| p.0.is_speech());
        self.out.push(Guess { raw, parts, sure, split });
    }

    fn one(&mut self, l: &RawLine, e: Element, sure: bool) {
        let text = if e == SceneHeading { unnumbered(&l.text) } else { &l.text };
        self.push(l.clone(), vec![(e, text.to_owned())], sure, None);
    }

    /// A line that only carries on the paragraph before it (the page broke it, not the writer).
    fn join(&mut self, l: &RawLine, col: Option<Column>) -> bool {
        let Some(prev) = self.out.last_mut() else { return false };
        let [(e, text)] = prev.parts.as_mut_slice() else { return false };
        let new_page = l.page != prev.raw.page;
        let lower = l.text.chars().next().is_some_and(char::is_lowercase);
        // room was left for the next word, so the writer broke the line, not the page
        let width = if *e == Dialogue { 35 } else { 60 };
        let next_word = l.text.split(' ').next().map_or(0, |w| w.chars().count());
        let meant = ended(text) && self.last_len + 1 + next_word <= width;
        let goes = match (col, *e) {
            _ if prev.split.is_some() => false,
            // an open bracket is closed on a later line
            (_, Parenthetical) if !text.ends_with(')') => true,
            (Some(col), e) => {
                let same = match e {
                    Action => col == Column::Action && lone(&l.text) == Action && !all_caps(text),
                    Dialogue => col == Column::Dialogue,
                    SceneHeading => col == Column::Action && all_caps(&l.text) && self.last_len > 45,
                    _ => false,
                };
                let across = new_page && (e == Dialogue || (!ended(text) && lower));
                // a speech cut by (MORE) goes on under the next page's name, which is already gone
                l.page > 0 && same && col == self.last_col && (across || (!new_page && l.gap == 0 && !meant))
            }
            (None, Action | Dialogue) => l.gap == 0 && lower && !ended(text) && self.last_len > 40,
            _ => false,
        };
        if !goes {
            return false;
        }
        let hyphen = text.ends_with('-') && !text.ends_with(" -");
        let glue = if hyphen { "" } else { " " };
        text.push_str(glue);
        text.push_str(&l.text);
        prev.raw.text.push_str(glue);
        prev.raw.text.push_str(&l.text);
        prev.raw.page = l.page;
        self.last_len = l.text.chars().count();
        true
    }

    /// A line whose column says what it is.
    fn placed(
        &mut self,
        l: &RawLine,
        next: Option<&RawLine>,
        col: Column,
        k: Option<&Columns>,
        known: &HashSet<String>,
    ) {
        let t = l.text.as_str();
        match col {
            Column::Action => self.plain(l, next, known, true),
            Column::Right if is_transition(t) || (all_caps(t) && t.ends_with(':')) => self.one(l, Transition, true),
            Column::Right => self.one(l, Action, false),
            Column::Paren => {
                let sure = self.speech;
                self.one(l, Parenthetical, sure);
            }
            Column::Cue => {
                let left = k.map_or(0.0, |k| k.cue - 0.3);
                let followed = next.is_some_and(|n| n.text.starts_with('(') || n.indent.is_some_and(|x| x < left));
                if !is_cue(t) {
                    let sure = self.speech && !all_caps(t);
                    self.one(l, Dialogue, sure);
                } else {
                    self.one(l, Character, followed);
                    self.doubt = !followed;
                }
            }
            Column::Dialogue => {
                let sure = self.speech && !self.doubt;
                self.one(l, Dialogue, sure);
            }
            Column::Other if is_transition(t) => self.one(l, Transition, true),
            Column::Other if self.speech => self.one(l, Dialogue, false),
            Column::Other => {
                let e = lone(t);
                self.one(l, e, e != Action);
            }
        }
    }

    /// A line judged by its words alone.
    fn worded(&mut self, l: &RawLine, next: Option<&RawLine>, known: &HashSet<String>, blanks: bool) {
        let t = l.text.as_str();
        let up = caps(t);
        let name_part = outside_parens(t);
        if is_heading(unnumbered(t)) || is_transition(t) || is_shot(t) || up.starts_with(ON_SCREEN) {
            return self.plain(l, next, known, false);
        }
        if t.starts_with('(') {
            let sure = self.speech && t.ends_with(')');
            return self.one(l, Parenthetical, sure);
        }
        if let Some((name, at, upper)) = colon_cue(t) {
            let sure = upper || known.contains(caps(&outside_parens(name)).as_ref());
            let mut parts = cue_parts(name);
            let rest = &t[at..];
            if let Some(close) = rest.starts_with('(').then(|| rest.find(')')).flatten() {
                parts.push((Parenthetical, rest[..=close].to_owned()));
                if !rest[close + 1..].trim().is_empty() {
                    parts.push((Dialogue, rest[close + 1..].trim().to_owned()));
                }
            } else if !rest.is_empty() {
                parts.push((Dialogue, rest.to_owned()));
            }
            self.doubt = !sure;
            return self.push(l.clone(), parts, sure, None);
        }
        // "PAK MAN (without turning)"
        let cued = next.is_some_and(|n| !is_heading(&n.text) && !is_transition(&n.text) && !is_cue(&n.text));
        let near = next.is_some_and(|n| n.gap == 0);
        let known_name = known.contains(&name_part);
        if is_cue(t) && cued && !maybe_heading(t) {
            let sure = near || known_name;
            self.doubt = !sure;
            return self.push(l.clone(), cue_parts(t), sure, None);
        }
        if is_cue(t) && known_name {
            self.doubt = true;
            return self.push(l.clone(), cue_parts(t), false, None);
        }
        if self.speech && (up.starts_with("NOTE:") || up.starts_with("NOTA:")) {
            return self.one(l, Action, false);
        }
        if self.speech {
            let first = t.split_whitespace().take_while(|w| all_caps(w)).collect::<Vec<_>>().join(" ");
            let talking = self.out.last().is_some_and(|g| g.parts.last().is_some_and(|p| p.0 == Dialogue));
            if talking && known.contains(&first) && first != t {
                // "AINA puts down the toolbox." right under a speech
                return self.one(l, Action, false);
            }
            if let Some(cut) = trailing_cue(t, known) {
                self.doubt = true;
                return self.push(l.clone(), vec![(Dialogue, t.to_owned())], false, Some((cut, Character)));
            }
            // without a single blank line in the file, nothing says where the speech stops
            let sure = !self.doubt && (blanks || !talking);
            return self.one(l, Dialogue, sure);
        }
        if let Some(spoken) = self.named_case(t, next, known) {
            return self.push(l.clone(), spoken, false, None);
        }
        self.plain(l, next, known, false);
    }

    /// "Aina" alone on a line, for a name that speaks elsewhere.
    fn named_case(
        &mut self,
        t: &str,
        next: Option<&RawLine>,
        known: &HashSet<String>,
    ) -> Option<Vec<(Element, String)>> {
        let name = outside_parens(t);
        let is = known.contains(caps(&name).as_ref()) && next.is_some() && !ended(&name);
        self.doubt |= is;
        is.then(|| cue_parts(t))
    }

    /// A line at the Action margin, or prose.
    fn plain(&mut self, l: &RawLine, next: Option<&RawLine>, known: &HashSet<String>, placed: bool) {
        let t = l.text.as_str();
        self.doubt = false;
        if is_heading(unnumbered(t)) {
            return self.one(l, SceneHeading, true);
        }
        if caps(t).starts_with(ON_SCREEN) {
            let said = t[ON_SCREEN.len()..].trim().to_owned();
            let raw = RawLine { text: said.clone(), ..l.clone() };
            return self.push(raw, vec![(OnScreenText, said)], true, None);
        }
        if is_transition(t) {
            return self.one(l, Transition, true);
        }
        if is_shot(t) {
            return self.one(l, Shot, true);
        }
        if maybe_heading(t) {
            // capitals with " - TIME" are as good as a heading; loose words are a guess
            let sure = all_caps(t) && (t.contains(" - ") || t.contains(" – "));
            return self.one(l, SceneHeading, sure);
        }
        if let Some(cut) = trailing_cue(t, known).filter(|_| next.is_some_and(|n| n.gap == 0 || placed)) {
            self.push(l.clone(), vec![(Action, t.to_owned())], false, Some((cut, Character)));
            self.speech = true;
            self.doubt = true;
            return;
        }
        let lonely_cue = is_cue(t) && t.split_whitespace().count() <= 3;
        self.one(l, Action, !lonely_cue);
    }
}

/// A name line: the Character, and a bracket that is not part of the name as its own Parenthetical.
fn cue_parts(t: &str) -> Vec<(Element, String)> {
    let extension =
        ["O.S.", "V.O.", "O.C.", "OS", "VO", "OFF SCREEN", "VOICE OVER", "LUAR SKRIN", "SUARA LATAR", "OFF"];
    if let Some(open) = t.find('(').filter(|_| t.ends_with(')')) {
        let inside = t[open + 1..t.len() - 1].trim();
        if !extension.contains(&caps(inside).as_ref()) && open > 0 {
            return vec![(Character, t[..open].trim_end().to_owned()), (Parenthetical, t[open..].to_owned())];
        }
    }
    vec![(Character, t.to_owned())]
}
