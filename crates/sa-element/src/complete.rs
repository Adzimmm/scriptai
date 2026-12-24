use crate::heading::{ENGLISH_TIMES, MALAY_TIMES, last_dash};
use crate::{cue_name, heading};
use sa_model::{Element, Para, Pos, caps, eq_ignore_case};
use std::collections::HashMap;
use std::ops::Range;

/// Names, places and times already in the script, the most used first.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Memory {
    pub names: Vec<String>,
    pub places: Vec<String>,
    pub times: Vec<String>,
}

/// Counts in order of first appearance, so ties keep script order.
#[derive(Default)]
struct Tally {
    seen: HashMap<String, usize>,
    list: Vec<(String, u32)>,
}

impl Tally {
    fn add(&mut self, s: &str) {
        if s.is_empty() {
            return;
        }
        let s = caps(s);
        match self.seen.get(s.as_ref()) {
            Some(&i) => self.list[i].1 += 1,
            None => {
                self.seen.insert(s.clone().into_owned(), self.list.len());
                self.list.push((s.into_owned(), 1));
            }
        }
    }

    fn most_used(mut self) -> Vec<String> {
        self.list.sort_by_key(|e| std::cmp::Reverse(e.1));
        self.list.into_iter().map(|e| e.0).collect()
    }
}

impl Memory {
    pub fn read(paras: &[Para]) -> Memory {
        let (mut names, mut places, mut times) = (Tally::default(), Tally::default(), Tally::default());
        for p in paras {
            match p.element {
                Element::Character => names.add(cue_name(&p.text)),
                Element::SceneHeading => {
                    let h = heading(&p.text);
                    let place = &p.text[h.place];
                    if !eq_ignore_case(place, "omitted") {
                        places.add(place);
                    }
                    times.add(&p.text[h.time]);
                }
                _ => {}
            }
        }
        let mut times = times.most_used();
        let malay = times.iter().any(|t| t.split_whitespace().any(|w| MALAY_TIMES.contains(&w)));
        let (first, then): (&[&str], &[&str]) =
            if malay { (&MALAY_TIMES, &ENGLISH_TIMES) } else { (&ENGLISH_TIMES, &MALAY_TIMES) };
        for t in first.iter().chain(then) {
            if !times.iter().any(|have| have == t) {
                times.push((*t).to_owned());
            }
        }
        Memory { names: names.most_used(), places: places.most_used(), times }
    }
}

/// One line of the Autocomplete list.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Completion {
    /// What to put in place of `range` (bytes of the paragraph's text).
    pub text: String,
    pub range: Range<usize>,
    /// A few grey words on the right: "off screen", "voice over", "used before". English, for `tr()`.
    pub detail: &'static str,
}

const MOST: usize = 6;
const KINDS: [&str; 3] = ["INT. ", "EXT. ", "INT./EXT. "];
const TRANSITIONS: [&str; 7] =
    ["CUT TO:", "FADE OUT.", "FADE IN:", "DISSOLVE TO:", "SMASH CUT TO:", "MATCH CUT TO:", "FADE TO BLACK."];

/// The list for the cursor, best first, at most 6; empty when there is nothing useful. Appears after one letter.
/// Also empty once a whole known name, place or time is typed, so Return does not swap it for a longer one.
pub fn complete(m: &Memory, paras: &[Para], pos: Pos) -> Vec<Completion> {
    let Some(p) = paras.get(pos.para) else { return Vec::new() };
    if p.text.get(..pos.at).is_none() {
        return Vec::new();
    }
    match p.element {
        Element::Character => character(m, paras, pos),
        Element::SceneHeading => scene_heading(m, paras, pos),
        Element::Transition => transition(&p.text, pos.at),
        _ => Vec::new(),
    }
}

fn line(text: impl Into<String>, range: Range<usize>, detail: &'static str) -> Completion {
    Completion { text: text.into(), range, detail }
}

/// `typed` must already be in capitals.
fn starting<'a>(list: &'a [String], typed: &'a str) -> impl Iterator<Item = &'a String> {
    list.iter().filter(move |s| s.starts_with(typed) && s.as_str() != typed)
}

fn character(m: &Memory, paras: &[Para], pos: Pos) -> Vec<Completion> {
    let text = &paras[pos.para].text;
    let at = pos.at;
    if !text[at..].trim().is_empty() {
        return Vec::new();
    }
    let typed = &text[..at];
    if let Some(open) = typed.find('(') {
        if cue_name(typed).is_empty() {
            return Vec::new();
        }
        let part = caps(&typed[open..]);
        return [("(O.S.)", "off screen"), ("(V.O.)", "voice over"), ("(CONT'D)", "continued")]
            .into_iter()
            .filter(|(x, _)| x.starts_with(part.as_ref()) && *x != part.as_ref())
            .map(|(x, d)| line(x, open..at, d))
            .collect();
    }
    let lead = typed.len() - typed.trim_start().len();
    let q = caps(&typed[lead..]);
    if q.is_empty() {
        return Vec::new();
    }
    let used_elsewhere = paras.iter().enumerate().any(|(i, p)| {
        i != pos.para && p.element == Element::Character && eq_ignore_case(cue_name(&p.text), q.trim_end())
    });
    if used_elsewhere {
        return Vec::new();
    }
    let mut names: Vec<&String> = starting(&m.names, &q).collect();
    if names.is_empty() {
        return Vec::new();
    }
    // who has spoken in this scene, the latest first
    let mut here: Vec<&str> = Vec::new();
    for p in paras[..pos.para].iter().rev() {
        match p.element {
            Element::SceneHeading => break,
            Element::Character => {
                let n = cue_name(&p.text);
                if !here.iter().any(|h| eq_ignore_case(h, n)) {
                    here.push(n);
                }
            }
            _ => {}
        }
    }
    // in a back and forth the one who spoke before the last is the likely next
    let answering = pos.para > 0 && paras[pos.para - 1].element.is_speech();
    let back = here.get(1).filter(|_| answering).copied();
    names.sort_by_cached_key(|n| {
        if back.is_some_and(|b| eq_ignore_case(b, n)) {
            0
        } else if here.iter().any(|h| eq_ignore_case(h, n)) {
            1
        } else {
            2
        }
    });
    let best = names[0].clone();
    let mut out: Vec<Completion> = names.into_iter().take(MOST - 2).map(|n| line(n.clone(), lead..at, "")).collect();
    out.push(line(format!("{best} (O.S.)"), lead..at, "off screen"));
    out.push(line(format!("{best} (V.O.)"), lead..at, "voice over"));
    out
}

fn scene_heading(m: &Memory, paras: &[Para], pos: Pos) -> Vec<Completion> {
    let text = &paras[pos.para].text;
    let at = pos.at;
    let typed = &text[..at];
    let after = text[at..].trim_start();
    let h = heading(text);
    let lead = typed.len() - typed.trim_start().len();
    if h.kind.is_empty() || at <= h.kind.end {
        let q = caps(&typed[lead..]);
        if q.is_empty() || !after.is_empty() {
            return Vec::new();
        }
        if KINDS.iter().any(|k| k.trim_end() == q.as_ref()) {
            return Vec::new();
        }
        let kinds: Vec<Completion> =
            KINDS.iter().filter(|k| k.starts_with(q.as_ref()) && **k != q).map(|k| line(*k, lead..at, "")).collect();
        if !kinds.is_empty() || !h.kind.is_empty() {
            return kinds;
        }
    }
    let from = if h.kind.is_empty() {
        lead
    } else {
        let gap = &typed[h.kind.end..];
        let from = at - gap.trim_start().len();
        // "INT." alone: the place has not been started
        if from == at && gap.is_empty() {
            return Vec::new();
        }
        from
    };
    let q = caps(&text[from..at]);
    let dash = last_dash(typed, from);
    let time = dash.map(|(_, start)| (start, caps(&text[start..at])));

    let taken = |part: &str| {
        !part.is_empty()
            && paras.iter().enumerate().any(|(i, p)| {
                i != pos.para && p.element == Element::SceneHeading && {
                    let o = heading(&p.text);
                    eq_ignore_case(&p.text[o.place], part) || eq_ignore_case(&p.text[o.time], part)
                }
            })
    };
    if taken(q.trim_end()) {
        return Vec::new();
    }

    // the cursor has to be at the end of the part, not inside a word
    let at_end = after.is_empty() || after.starts_with(['-', '–', '—']);
    let places = if at_end { starting(&m.places, &q).collect::<Vec<_>>() } else { Vec::new() };
    let mut out = Vec::new();
    if let Some((start, part)) = time.filter(|_| after.is_empty()) {
        let part = part.as_ref();
        if ENGLISH_TIMES.contains(&part) || MALAY_TIMES.contains(&part) || taken(part) {
            return Vec::new();
        }
        let space = if typed[..start].ends_with(char::is_whitespace) { "" } else { " " };
        // keep room for the deeper places, "RUMAH PAK MAN - DAPUR"
        let room = MOST - places.len().min(2);
        out.extend(starting(&m.times, part).take(room).map(|t| line(format!("{space}{t}"), start..at, "")));
    }
    let room = MOST - out.len();
    out.extend(places.into_iter().take(room).map(|p| line(p.clone(), from..at, "used before")));
    out
}

fn transition(text: &str, at: usize) -> Vec<Completion> {
    if !text[at..].trim().is_empty() {
        return Vec::new();
    }
    let typed = &text[..at];
    let lead = typed.len() - typed.trim_start().len();
    let q = caps(&typed[lead..]);
    if q.is_empty() || TRANSITIONS.contains(&q.as_ref()) {
        return Vec::new();
    }
    TRANSITIONS.iter().filter(|t| t.starts_with(q.as_ref())).take(MOST).map(|t| line(*t, lead..at, "")).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tests::script;
    use Element::*;

    /// The list with the cursor at the end of the last line.
    fn list(lines: &[(Element, &str)]) -> Vec<Completion> {
        let s = script(lines);
        let at = s.last().map_or(0, |p| p.text.len());
        complete(&Memory::read(&s), &s, Pos::new(s.len().saturating_sub(1), at))
    }

    fn texts(lines: &[(Element, &str)]) -> Vec<String> {
        list(lines).into_iter().map(|c| c.text).collect()
    }

    fn with(before: &[(Element, &'static str)], e: Element, t: &'static str) -> Vec<(Element, &'static str)> {
        [before, &[(e, t)]].concat()
    }

    const LAMP: &[(Element, &str)] = &[
        (SceneHeading, "INT. LIGHTHOUSE - NIGHT"),
        (Character, "PAK MAN"),
        (Dialogue, "Not yet."),
        (Character, "PAK MAN"),
        (Dialogue, "Hm."),
        (Character, "PUTERI"),
        (Dialogue, "Hai."),
        (SceneHeading, "EXT. JETTY - DAWN"),
        (Character, "PENJAGA"),
        (Dialogue, "Kak."),
        (Character, "AINA"),
        (Dialogue, "Ya."),
    ];

    #[test]
    fn memory_is_in_capitals_most_used_first() {
        let m = Memory::read(&script(LAMP));
        assert_eq!(m.names, ["PAK MAN", "PUTERI", "PENJAGA", "AINA"]);
        assert_eq!(m.places, ["LIGHTHOUSE", "JETTY"]);
        assert_eq!(m.times[..4], ["NIGHT", "DAWN", "DAY", "DUSK"]);
        assert!(m.times.contains(&"SUBUH".to_owned()));
        let malay = Memory::read(&script(&[(SceneHeading, "int dapur - malam")]));
        assert_eq!(malay.times[..3], ["MALAM", "SIANG", "PAGI"]);
        assert_eq!(malay.places, ["DAPUR"]);
        assert_eq!(Memory::read(&[]).names, [""; 0]);
    }

    #[test]
    fn names_of_this_scene_first_and_the_one_being_answered_first_of_all() {
        // right after AINA: PENJAGA spoke before her, so comes first, ahead of the more used names
        let got = list(&with(LAMP, Character, "p"));
        let names: Vec<_> = got.iter().map(|c| c.text.as_str()).collect();
        assert_eq!(names, ["PENJAGA", "PAK MAN", "PUTERI", "PENJAGA (O.S.)", "PENJAGA (V.O.)"]);
        assert_eq!((got[0].range.clone(), got[3].detail, got[4].detail), (0..1, "off screen", "voice over"));
    }

    #[test]
    fn a_name_already_whole_gets_no_list() {
        assert_eq!(texts(&with(LAMP, Character, "aina")), [""; 0]);
        assert_eq!(texts(&with(LAMP, Character, "")), [""; 0]);
        assert_eq!(texts(&with(LAMP, Character, "X")), [""; 0]);
        assert_eq!(texts(&with(LAMP, Character, "PAK "))[0], "PAK MAN");
    }

    #[test]
    fn extensions_after_the_bracket() {
        assert_eq!(texts(&[(Character, "AINA (")]), ["(O.S.)", "(V.O.)", "(CONT'D)"]);
        let v = list(&[(Character, "AINA (v")]);
        assert_eq!((v[0].text.as_str(), v[0].range.clone()), ("(V.O.)", 5..7));
        assert_eq!(texts(&[(Character, "AINA (V.O.)")]), [""; 0]);
    }

    #[test]
    fn heading_start() {
        assert_eq!(texts(&[(SceneHeading, "i")]), ["INT. ", "INT./EXT. "]);
        assert_eq!(texts(&[(SceneHeading, "e")]), ["EXT. "]);
        assert_eq!(texts(&[(SceneHeading, "int")]), ["INT. ", "INT./EXT. "]);
        for typed in ["INT.", "int. ", "EXT.", ""] {
            assert_eq!(texts(&[(SceneHeading, typed)]), [""; 0], "{typed}");
        }
    }

    #[test]
    fn places_replace_only_the_place() {
        let got = list(&with(LAMP, SceneHeading, "INT. l"));
        assert_eq!((got[0].text.as_str(), got[0].range.clone(), got[0].detail), ("LIGHTHOUSE", 5..6, "used before"));
        assert_eq!(texts(&with(LAMP, SceneHeading, "INT. ")), ["LIGHTHOUSE", "JETTY"]);
        assert_eq!(texts(&with(LAMP, SceneHeading, "INT. JETTY")), [""; 0]);
        // cursor at the end of the place, the time stays
        let s = script(&with(LAMP, SceneHeading, "INT. LI - NIGHT"));
        let got = complete(&Memory::read(&s), &s, Pos::new(s.len() - 1, 7));
        assert_eq!((got[0].text.as_str(), got[0].range.clone()), ("LIGHTHOUSE", 5..7));
    }

    #[test]
    fn times_after_the_dash() {
        let got = list(&with(LAMP, SceneHeading, "INT. LAMP ROOM - d"));
        let names: Vec<_> = got.iter().map(|c| c.text.as_str()).collect();
        assert_eq!(names, ["DAWN", "DAY", "DUSK"]);
        assert_eq!(got[0].range, 17..18);
        assert_eq!(texts(&with(LAMP, SceneHeading, "INT. LAMP ROOM - ")).len(), 6);
        assert_eq!(texts(&with(LAMP, SceneHeading, "INT. LAMP ROOM -"))[0], " NIGHT");
        assert_eq!(texts(&with(LAMP, SceneHeading, "INT. LAMP ROOM - day")), [""; 0]);
        assert_eq!(texts(&[(SceneHeading, "int dapur - malam"), (SceneHeading, "int bilik - p")]), ["PAGI", "PETANG"]);
    }

    #[test]
    fn deeper_places_are_offered_after_the_dash() {
        let before = [(SceneHeading, "INT. RUMAH PAK MAN - DAPUR - MALAM")];
        let got = list(&with(&before, SceneHeading, "INT. RUMAH PAK MAN - D"));
        let place = got.iter().find(|c| c.detail == "used before").unwrap();
        assert_eq!((place.text.as_str(), place.range.clone()), ("RUMAH PAK MAN - DAPUR", 5..22));
    }

    #[test]
    fn transitions_and_other_elements() {
        assert_eq!(texts(&[(Transition, "f")]), ["FADE OUT.", "FADE IN:", "FADE TO BLACK."]);
        assert_eq!(texts(&[(Transition, "s")]), ["SMASH CUT TO:"]);
        assert_eq!(texts(&[(Transition, "CUT TO:")]), [""; 0]);
        assert_eq!(texts(&[(Action, "AI")]), [""; 0]);
    }

    #[test]
    fn odd_cursors_do_not_break() {
        for t in ["é’😀", "INT. é - ’", "- - -", "12A", "INT./EXT.é", "(", "a -- b"] {
            for e in [Character, SceneHeading, Transition] {
                let s = script(&[(e, t)]);
                for at in 0..=t.len() + 1 {
                    complete(&Memory::read(&s), &s, Pos::new(0, at));
                    crate::next_part(t, at.min(t.len()));
                }
            }
        }
        assert!(complete(&Memory::default(), &[], Pos::new(0, 0)).is_empty());
    }

    #[test]
    fn fast_on_a_long_script() {
        let mut lines = Vec::new();
        for i in 0..150 {
            lines.push((SceneHeading, format!("INT. BILIK {i} - MALAM")));
            lines.push((Action, "Hujan lebat di luar. ".repeat(5)));
            for j in 0..8 {
                lines.push((Character, format!("WATAK {}", (i + j) % 40)));
                lines.push((Dialogue, "Lampu tu tak pernah padam.".into()));
            }
        }
        lines.push((Character, "W".into()));
        let refs: Vec<_> = lines.iter().map(|(e, t)| (*e, t.as_str())).collect();
        let s = script(&refs);
        let best = |f: &dyn Fn()| {
            (0..5)
                .map(|_| {
                    let t = std::time::Instant::now();
                    f();
                    t.elapsed()
                })
                .min()
                .unwrap()
        };
        let m = Memory::read(&s);
        let read = best(&|| drop(std::hint::black_box(Memory::read(&s))));
        let list = best(&|| drop(std::hint::black_box(complete(&m, &s, Pos::new(s.len() - 1, 1)))));
        assert!(read.as_micros() < 5000, "read {read:?}");
        assert!(list.as_micros() < 1000, "complete {list:?}");
    }
}
