//! Plain text into an [`Import`], and the title page at the front of any file.

use crate::shape::*;
use crate::{Import, RawLine, SourceKind, guess};
use sa_model::{TitlePage, caps};

/// Pasted or typed text without positions (WhatsApp, Notes, .txt). Text laid out with spaces keeps its columns.
pub fn import_text(text: &str, kind: SourceKind) -> Import {
    let text = sa_model::join_accents(text.trim_start_matches('\u{feff}'));
    let pages: Vec<&str> = text.split('\x0c').collect();
    let spaced = text.lines().filter(|l| !l.trim().is_empty() && lead(l) >= 8).count();
    let total = text.lines().filter(|l| !l.trim().is_empty()).count();
    let columns = spaced >= 2 && spaced * 10 >= total;
    let mut raw = Vec::new();
    for (n, page) in pages.iter().enumerate() {
        let mut gap = 0;
        for line in page.lines() {
            let t = unchat(line.trim());
            if t.is_empty() {
                gap += 1;
                continue;
            }
            raw.push(RawLine {
                text: t.to_owned(),
                indent: columns.then(|| 1.5 + lead(line) as f32 / 10.0),
                gap: std::mem::take(&mut gap),
                page: if columns || pages.len() > 1 { n as u32 + 1 } else { 0 },
            });
        }
    }
    let title_page = take_title(&mut raw, pages.len() > 1);
    Import { name: String::new(), kind, pages: 0, title_page, lines: guess(raw) }
}

/// Columns of white in front; a tab goes to the next fifth column.
fn lead(line: &str) -> usize {
    line.chars().take_while(|c| c.is_whitespace()).fold(0, |n, c| if c == '\t' { n / 5 * 5 + 5 } else { n + 1 })
}

/// Without what a chat app adds: "[24/12/26, 10:00] Name: " in front, "*bold*" around a whole line.
fn unchat(mut t: &str) -> &str {
    if let Some(rest) = t.strip_prefix('[')
        && let Some((stamp, after)) = rest.split_once(']')
        && stamp.contains([':', '/'])
        && stamp.chars().filter(char::is_ascii_digit).count() >= 3
    {
        t = after.split_once(": ").map_or(after, |x| x.1).trim();
    }
    for mark in ['*', '_'] {
        if t.len() > 2
            && let Some(inner) = t.strip_prefix(mark).and_then(|x| x.strip_suffix(mark))
            && !inner.contains(mark)
        {
            t = inner.trim();
        }
    }
    t
}

fn dated(s: &str) -> bool {
    let months = [
        "january",
        "february",
        "march",
        "april",
        "may",
        "june",
        "july",
        "august",
        "september",
        "october",
        "november",
        "december",
        "januari",
        "februari",
        "mac",
        "mei",
        "jun",
        "julai",
        "ogos",
        "oktober",
        "disember",
    ];
    let low = s.to_lowercase();
    let digits = s.chars().filter(char::is_ascii_digit).count();
    let month = low.split(|c: char| !c.is_alphabetic()).any(|w| months.contains(&w));
    digits >= 4 && (month || s.matches(['/', '.', '-']).count() >= 2) && s.len() <= 30
}

/// Take a title page off the front of page 1. `broken` = the file itself ends a page after it.
pub(crate) fn take_title(lines: &mut Vec<RawLine>, broken: bool) -> TitlePage {
    let mut t = TitlePage::default();
    let n = lines.iter().take_while(|l| l.page == 1).count();
    if n == 0 || n > 20 || (n == lines.len() && !broken) {
        return t;
    }
    let first = &lines[..n];
    let by = |s: &str| {
        let low = s.to_lowercase();
        ["written by", "by", "oleh", "ditulis oleh", "skrip oleh", "lakon layar oleh", "screenplay by"]
            .contains(&low.trim_end_matches(':').trim())
    };
    let script = |s: &str| is_heading(unnumbered(s)) || is_transition(s) || s.starts_with('(');
    let base = lines[n..].iter().filter_map(|l| l.indent).fold(f32::MAX, f32::min);
    let centred = first.iter().all(|l| l.indent.is_some_and(|x| x - base.min(1.5) > 0.6));
    // a speech is a name over words at another column; a title page has no such thing
    if first.iter().any(|l| script(&l.text)) || !(first.iter().any(|l| by(&l.text)) || (centred && n <= 10)) {
        return t;
    }
    let mut writer_next = false;
    for l in first {
        let s = l.text.trim();
        let low = s.to_lowercase();
        if by(s) {
            writer_next = true;
        } else if writer_next {
            t.writer = s.to_owned();
            writer_next = false;
        } else if t.title.is_empty() {
            t.title = s.to_owned();
        } else if low.starts_with("episode ") || low.starts_with("episod ") {
            let rest = s.split_once(' ').map_or("", |x| x.1);
            t.episode = if rest.chars().all(|c| c.is_ascii_digit()) { rest.to_owned() } else { s.to_owned() };
        } else if low.contains("draft") || low.contains("draf") {
            t.draft = s.to_owned();
        } else if dated(s) {
            t.date = s.to_owned();
        } else if t.writer.is_empty() && !low.contains('@') && !s.chars().any(|c| c.is_ascii_digit()) && !all_caps(s) {
            t.writer = s.to_owned();
        } else if !caps(s).starts_with("TITLE") {
            if !t.phone.is_empty() {
                t.phone.push_str(", ");
            }
            t.phone.push_str(s);
        }
    }
    lines.drain(..n);
    t
}
