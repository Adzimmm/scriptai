use std::ops::Range;

/// The three parts of "INT. RUMAH API - MALAM", as byte ranges of the text. A missing part is empty.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Heading {
    /// "INT.", "EXT.", "INT./EXT."…
    pub kind: Range<usize>,
    pub place: Range<usize>,
    pub time: Range<usize>,
}

/// STUB: splits on the first space after INT./EXT. and on the last " - ".
pub fn heading(text: &str) -> Heading {
    let end = text.trim_end().len();
    let low = text.to_lowercase();
    let kind =
        ["int./ext.", "ext./int.", "int.", "ext.", "i/e."].iter().find(|k| low.starts_with(**k)).map_or(0, |k| k.len());
    let from = kind + text[kind..].len() - text[kind..].trim_start().len();
    let (place, time) = match text[from.min(end)..end].rfind(" - ") {
        Some(i) => (from..from + i, from + i + 3..end),
        None => (from.min(end)..end, end..end),
    };
    Heading { kind: 0..kind, place, time }
}

/// Tab inside a Scene Heading with the cursor at `at`: the new text and cursor that start the next part (adding " - "
/// before the time), or None after the last part (the caller then starts a new Action). STUB.
pub fn next_part(text: &str, at: usize) -> Option<(String, usize)> {
    let h = heading(text);
    if at <= h.kind.end && h.kind.end > 0 {
        let t = format!("{} {}", &text[h.kind.clone()], &text[h.place.clone()]);
        let c = h.kind.end + 1;
        return Some((t.clone(), c.min(t.len())));
    }
    if h.time.is_empty() && !h.place.is_empty() {
        let t = format!("{} - ", text.trim_end());
        let n = t.len();
        return Some((t, n));
    }
    None
}

/// The name in a Character line without "(O.S.)", "(V.O.)", "(CONT'D)": "PAK MAN (O.S.)" gives "PAK MAN".
pub fn cue_name(text: &str) -> &str {
    text.split('(').next().unwrap_or("").trim().trim_end_matches('^').trim_end()
}
