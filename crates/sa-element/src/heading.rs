use std::ops::Range;

/// The three parts of "INT. RUMAH API - MALAM", as byte ranges of the text. A missing part is empty.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Heading {
    /// "INT.", "EXT.", "INT./EXT."…
    pub kind: Range<usize>,
    pub place: Range<usize>,
    pub time: Range<usize>,
}

/// Longest first, so "INT./EXT." is not read as "INT.".
const KINDS: [&str; 19] = [
    "int. / ext.",
    "ext. / int.",
    "int / ext",
    "int./ext.",
    "ext./int.",
    "int./ext",
    "ext./int",
    "int/ext.",
    "ext/int.",
    "int/ext",
    "ext/int",
    "i/e.",
    "e/i.",
    "int.",
    "ext.",
    "i/e",
    "e/i",
    "int",
    "ext",
];

pub(crate) const ENGLISH_TIMES: [&str; 11] = [
    "DAY",
    "NIGHT",
    "DAWN",
    "DUSK",
    "MORNING",
    "AFTERNOON",
    "EVENING",
    "LATER",
    "CONTINUOUS",
    "MOMENTS LATER",
    "SAME TIME",
];

pub(crate) const MALAY_TIMES: [&str; 10] =
    ["SIANG", "MALAM", "PAGI", "PETANG", "SUBUH", "SENJA", "TENGAH HARI", "TENGAH MALAM", "SAMBUNGAN", "KEMUDIAN"];

/// One of these makes the last part of a heading a time…
#[rustfmt::skip]
const TIME_WORDS: &[&str] = &[
    "day", "night", "dawn", "dusk", "morning", "afternoon", "evening", "later", "continuous", "same", "noon",
    "midday", "midnight", "sunrise", "sunset", "tonight", "am", "pm", "siang", "malam", "pagi", "petang", "subuh",
    "senja", "hari", "sambungan", "kemudian", "selepas", "sebelum", "keesokan", "esoknya", "sama", "dinihari",
    "zohor", "asar", "maghrib", "isyak",
];

/// …as long as every other word is one of these, so "PASAR MALAM" stays a place.
#[rustfmt::skip]
const TIME_FILLERS: &[&str] = &[
    "the", "a", "that", "this", "next", "few", "early", "late", "mid", "time", "moment", "moments", "second",
    "seconds", "minute", "minutes", "hour", "hours", "days", "week", "weeks", "month", "months", "year", "years",
    "itu", "ini", "yang", "waktu", "masa", "awal", "lewat", "tengah", "berikutnya", "beberapa", "saat", "minit",
    "jam", "minggu", "bulan", "tahun", "pukul",
];

fn looks_like_time(part: &str) -> bool {
    let part = part.split('(').next().unwrap_or("");
    let mut strong = false;
    for w in part.split(|c: char| c.is_whitespace() || c == '/' || c == ',') {
        let w = w.trim_matches(|c: char| !c.is_alphanumeric());
        if w.is_empty() {
            continue;
        }
        let digits = w.bytes().take_while(u8::is_ascii_digit).count();
        // "1985" is a time, "3" and "10.30" only next to one, "10PM" is one
        let rest = w[digits..].trim_start_matches([':', '.']).trim_start_matches(|c: char| c.is_ascii_digit());
        if TIME_WORDS.iter().any(|t| w.eq_ignore_ascii_case(t))
            || (digits == 4 && w.len() == 4)
            || (digits > 0 && (rest.eq_ignore_ascii_case("am") || rest.eq_ignore_ascii_case("pm")))
        {
            strong = true;
        } else if !(digits > 0 && rest.is_empty()) && !TIME_FILLERS.iter().any(|t| w.eq_ignore_ascii_case(t)) {
            return false;
        }
    }
    strong
}

/// The bytes of the INT./EXT. part at `from`, if there is one.
fn kind_at(text: &str, from: usize) -> Option<Range<usize>> {
    let rest = &text.as_bytes()[from..];
    KINDS.iter().find_map(|k| {
        let n = k.len();
        if !rest.get(..n)?.eq_ignore_ascii_case(k.as_bytes()) {
            return None;
        }
        // without the last dot it has to be a word of its own: not "Internal", not "exterior"
        let whole = k.ends_with('.') || text[from + n..].chars().next().is_none_or(char::is_whitespace);
        whole.then_some(from..from + n)
    })
}

/// Past a scene number: "12A ", "12. ".
fn after_number(text: &str, from: usize) -> usize {
    let rest = &text[from..];
    let Some(space) = rest.find(char::is_whitespace) else { return from };
    let word = rest[..space].trim_end_matches(['.', ')']);
    let numbered =
        word.len() <= 6 && word.bytes().any(|b| b.is_ascii_digit()) && word.bytes().all(|b| b.is_ascii_alphanumeric());
    if numbered { text.len() - rest[space..].trim_start().len() } else { from }
}

/// The last dash that separates parts in `text[from..]`: where it starts and where what follows it starts.
pub(crate) fn last_dash(text: &str, from: usize) -> Option<(usize, usize)> {
    let dash = |c: char| matches!(c, '-' | '–' | '—');
    let mut found = None;
    let mut spaced = true;
    let mut chars = text[from..].char_indices().peekable();
    while let Some((i, c)) = chars.next() {
        if spaced && dash(c) {
            let mut end = i + c.len_utf8();
            while let Some(&(j, d)) = chars.peek().filter(|(_, d)| dash(*d)) {
                end = j + d.len_utf8();
                chars.next();
            }
            let tail = &text[from + end..];
            if tail.is_empty() || tail.starts_with(char::is_whitespace) {
                found = Some((from + i, text.len() - tail.trim_start().len()));
            }
        }
        spaced = c.is_whitespace();
    }
    found
}

/// Splits a Scene Heading as people type it. The last part after a dash is the time only when it reads like one.
pub fn heading(text: &str) -> Heading {
    let text = text.trim_end();
    let end = text.len();
    let start = end - text.trim_start().len();
    let numbered = after_number(text, start);
    let kind = kind_at(text, numbered).or_else(|| kind_at(text, start)).unwrap_or(0..0);
    let body = if kind.is_empty() { start } else { end - text[kind.end..].trim_start().len() };
    let (mut to, mut time) = (end, end..end);
    if let Some((dash, after)) = last_dash(text, body)
        && (after == end || looks_like_time(&text[after..]))
    {
        to = body + text[body..dash].trim_end().len();
        time = after..end;
    }
    Heading { kind, place: body..to, time }
}

/// The time part is being typed ("HOUSE - MAL"), though it is not a time yet.
fn half_time(word: &str) -> bool {
    let w = sa_model::caps(word);
    ENGLISH_TIMES.iter().chain(&MALAY_TIMES).any(|t| t.starts_with(w.as_ref()))
}

/// Tab inside a Scene Heading with the cursor at `at`: the new text and cursor that start the next part (adding " - "
/// before the time), or None after the last part (the caller then starts a new Action).
pub fn next_part(text: &str, at: usize) -> Option<(String, usize)> {
    let h = heading(text);
    if !h.kind.is_empty() && at <= h.kind.end {
        let mut t = text.to_owned();
        if !t[h.kind.end..].starts_with(char::is_whitespace) {
            t.insert(h.kind.end, ' ');
        }
        let c = t.len() - t[h.kind.end..].trim_start().len();
        return Some((t, c));
    }
    if h.place.is_empty() && h.time.is_empty() {
        return None;
    }
    // a time, or a dash waiting for one, is kept
    let trimmed = text.trim_end();
    let time = match last_dash(trimmed, h.place.start) {
        Some((_, after)) if after == trimmed.len() || !h.time.is_empty() || half_time(&trimmed[after..]) => Some(after),
        _ => None,
    };
    let Some(after) = time else {
        let t = format!("{trimmed} - ");
        let n = t.len();
        return Some((t, n));
    };
    if after < trimmed.len() {
        return (at < after).then(|| (text.to_owned(), after));
    }
    // nothing after the dash yet
    if at >= trimmed.len() {
        return None;
    }
    let t = format!("{trimmed} ");
    let n = t.len();
    Some((t, n))
}

/// The name in a Character line without "(O.S.)", "(V.O.)", "(CONT'D)": "PAK MAN (O.S.)" gives "PAK MAN".
pub fn cue_name(text: &str) -> &str {
    text.split('(').next().unwrap_or("").trim().trim_end_matches('^').trim_end()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parts(t: &str) -> (&str, &str, &str) {
        let h = heading(t);
        (&t[h.kind], &t[h.place], &t[h.time])
    }

    fn tab(t: &str, at: usize) -> Option<(String, usize)> {
        next_part(t, at)
    }

    #[test]
    fn every_way_of_writing_int_and_ext() {
        for k in ["INT.", "EXT.", "INT/EXT", "INT./EXT.", "I/E.", "E/I.", "EXT./INT.", "int", "ext", "Int."] {
            let t = format!("{k} RUMAH API - MALAM");
            assert_eq!(parts(&t), (k, "RUMAH API", "MALAM"), "{t}");
        }
        assert_eq!(parts("int rumah api - malam"), ("int", "rumah api", "malam"));
        assert_eq!(parts("12A INT. LAMP ROOM - DAY"), ("INT.", "LAMP ROOM", "DAY"));
        assert_eq!(parts("7. ext jetty – dawn"), ("ext", "jetty", "dawn"));
        assert_eq!(parts("INT.DAPUR - PAGI"), ("INT.", "DAPUR", "PAGI"));
        assert_eq!(parts("Internal memo"), ("", "Internal memo", ""));
        assert_eq!(parts("exterior"), ("", "exterior", ""));
    }

    #[test]
    fn the_last_part_is_the_time_only_when_it_reads_like_one() {
        for time in [
            "DAY",
            "NIGHT",
            "DAWN",
            "DUSK",
            "MORNING",
            "AFTERNOON",
            "EVENING",
            "LATER",
            "CONTINUOUS",
            "MOMENTS LATER",
            "SAME TIME",
            "SIANG",
            "MALAM",
            "PAGI",
            "PETANG",
            "SUBUH",
            "SENJA",
            "TENGAH HARI",
            "TENGAH MALAM",
            "SAMBUNGAN",
            "KEMUDIAN",
            "LATER THAT NIGHT",
            "3 PAGI",
            "10.30PM",
            "1985",
            "MALAM (FLASHBACK)",
        ] {
            assert_eq!(parts(&format!("INT. BILIK - {time}")).2, time);
        }
        assert_eq!(parts("INT. RUMAH PAK MAN - DAPUR - MALAM"), ("INT.", "RUMAH PAK MAN - DAPUR", "MALAM"));
        assert_eq!(parts("INT. LIGHTHOUSE - KITCHEN"), ("INT.", "LIGHTHOUSE - KITCHEN", ""));
        assert_eq!(parts("INT. KEDAI - PASAR MALAM"), ("INT.", "KEDAI - PASAR MALAM", ""));
        assert_eq!(parts("INT. ROOM - 12"), ("INT.", "ROOM - 12", ""));
        assert_eq!(parts("INT. HOUSE - "), ("INT.", "HOUSE", ""));
        assert_eq!(parts("INT. - NIGHT"), ("INT.", "", "NIGHT"));
        assert_eq!(parts("EXT. KAMPUNG BARU-BARU - PAGI").1, "KAMPUNG BARU-BARU");
        assert_eq!(parts(""), ("", "", ""));
        assert_eq!(parts("INT. CAFÉ 😀 - MALAM"), ("INT.", "CAFÉ 😀", "MALAM"));
    }

    #[test]
    fn tab_walks_the_parts() {
        assert_eq!(tab("INT.", 4), Some(("INT. ".into(), 5)));
        assert_eq!(tab("INT. ", 4), Some(("INT. ".into(), 5)));
        assert_eq!(tab("INT. JETTY - DAWN", 2), Some(("INT. JETTY - DAWN".into(), 5)));
        assert_eq!(tab("INT. LIGHTHOUSE", 15), Some(("INT. LIGHTHOUSE - ".into(), 18)));
        assert_eq!(tab("INT. LIGHTHOUSE ", 16), Some(("INT. LIGHTHOUSE - ".into(), 18)));
        assert_eq!(tab("INT. LIGHTHOUSE - KITCHEN", 25), Some(("INT. LIGHTHOUSE - KITCHEN - ".into(), 28)));
        assert_eq!(tab("INT. JETTY - DAWN", 8), Some(("INT. JETTY - DAWN".into(), 13)));
        assert_eq!(tab("INT. JETTY -", 8), Some(("INT. JETTY - ".into(), 13)));
        assert_eq!(tab("INT. JETTY - DAWN", 13), None);
        assert_eq!(tab("INT. JETTY - DAWN", 17), None);
        assert_eq!(tab("INT. JETTY - ", 13), None);
        assert_eq!(tab("INT. JETTY - MAL", 16), None);
        assert_eq!(tab("INT. ", 5), None);
        assert_eq!(tab("RUMAH", 5), Some(("RUMAH - ".into(), 8)));
    }

    #[test]
    fn cue_names_lose_their_extensions() {
        assert_eq!(cue_name("PAK MAN (O.S.)"), "PAK MAN");
        assert_eq!(cue_name("  AINA (CONT'D) ^"), "AINA");
        assert_eq!(cue_name("ZUL ^"), "ZUL");
        assert_eq!(cue_name("(V.O.)"), "");
    }
}
