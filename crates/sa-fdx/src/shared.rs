//! What reading and writing must agree on: how runs become text, and how the other parts of a file become data.

use crate::xml::{self, Node};
use sa_model::{Element, PaperColor, Style, StyleSpan, TitlePage, caps};

pub const ON_SCREEN: &str = "ON-SCREEN TEXT:";

pub const TYPES: [(&str, Element); 8] = [
    ("Scene Heading", Element::SceneHeading),
    ("Action", Element::Action),
    ("Character", Element::Character),
    ("Parenthetical", Element::Parenthetical),
    ("Dialogue", Element::Dialogue),
    ("Transition", Element::Transition),
    ("Shot", Element::Shot),
    ("General", Element::General),
];

const STYLES: [(&str, Style); 4] =
    [("Bold", Style::BOLD), ("Italic", Style::ITALIC), ("Underline", Style::UNDERLINE), ("Strikeout", Style::STRIKE)];

/// One `<Text>`: its style and what it says.
pub struct Run {
    pub style: Style,
    pub all_caps: bool,
    pub text: String,
}

pub fn run(n: &Node) -> Run {
    let mut r = Run { style: Style::NONE, all_caps: false, text: n.text.replace(['\r', '\n', '\u{2028}'], " ") };
    for word in n.attr("Style").unwrap_or("").split('+') {
        match word.trim() {
            "AllCaps" => r.all_caps = true,
            "Strikethrough" => r.style = r.style.with(Style::STRIKE),
            w => {
                if let Some(s) = STYLES.iter().find(|s| s.0 == w) {
                    r.style = r.style.with(s.1);
                }
            }
        }
    }
    r
}

/// Runs to a paragraph's text and styles. None when an On-Screen Text has lost its prefix.
pub fn assemble<'a>(runs: impl Iterator<Item = &'a Node>, element: Element) -> Option<(String, Vec<StyleSpan>)> {
    let mut text = String::new();
    let mut styles: Vec<StyleSpan> = Vec::new();
    for r in runs.map(run) {
        let start = text.len();
        if r.all_caps && !element.is_caps() {
            text.push_str(&caps(&r.text));
        } else {
            text.push_str(&r.text);
        }
        let end = text.len();
        if r.style != Style::NONE && end > start {
            match styles.last_mut() {
                Some(l) if l.end == start && l.style == r.style => l.end = end,
                _ => styles.push(StyleSpan { start, end, style: r.style }),
            }
        }
    }
    if element == Element::OnScreenText {
        let rest = text.strip_prefix(ON_SCREEN)?.trim_start_matches(' ');
        let cut = text.len() - rest.len();
        text.drain(..cut);
        styles.retain_mut(|s| {
            s.start = s.start.saturating_sub(cut);
            s.end = s.end.saturating_sub(cut);
            s.end > s.start
        });
    }
    Some((text, styles))
}

/// The runs a paragraph needs when the file's own cannot be used: (Style attribute, text).
pub fn plain_runs(element: Element, text: &str, styles: &[StyleSpan]) -> Vec<(String, String)> {
    let prefix = if element == Element::OnScreenText { format!("{ON_SCREEN} ") } else { String::new() };
    let mut out: Vec<(String, String)> = Vec::new();
    let mut push = |style: Style, s: &str| {
        let words: Vec<&str> = STYLES.iter().filter(|w| style.has(w.1)).map(|w| w.0).collect();
        let words = words.join("+");
        match out.last_mut() {
            Some(l) if l.0 == words => l.1.push_str(s),
            _ if !s.is_empty() => out.push((words, s.to_string())),
            _ => {}
        }
    };
    push(Style::NONE, &prefix);
    let mut at = 0;
    for s in styles {
        let (a, b) = (s.start.min(text.len()), s.end.min(text.len()));
        if a < at || !text.is_char_boundary(a) || !text.is_char_boundary(b) || b < a {
            continue;
        }
        push(Style::NONE, &text[at..a]);
        push(s.style, &text[a..b]);
        at = b;
    }
    push(Style::NONE, &text[at..]);
    if out.is_empty() {
        out.push(Default::default());
    }
    out
}

pub fn run_xml(style: &str, text: &str, out: &mut String) {
    let attrs = (!style.is_empty()).then_some(("Style", style));
    xml::open_tag("Text", attrs, out);
    out.push('>');
    xml::escape_text(text, out);
    out.push_str("</Text>");
}

/// The words of the paragraphs inside a note or a summary, one line each.
pub fn lines(n: &Node) -> Vec<String> {
    n.kids
        .iter()
        .filter(|k| k.name == "Paragraph")
        .map(|p| p.kids.iter().filter(|k| k.name == "Text").map(|t| t.text.as_str()).collect())
        .collect()
}

pub fn note_text(n: &Node) -> String {
    let l = lines(n);
    if l.is_empty() { n.text.trim().to_string() } else { l.join("\n") }
}

pub fn lines_xml(s: &str) -> String {
    let mut out = String::new();
    for line in s.split('\n') {
        out.push_str("<Paragraph>");
        run_xml("", line, &mut out);
        out.push_str("</Paragraph>");
    }
    out
}

const PAPERS: [(PaperColor, [u8; 3]); 9] = [
    (PaperColor::White, [0xFF, 0xFF, 0xFF]),
    (PaperColor::Blue, [0xAD, 0xD0, 0xF0]),
    (PaperColor::Pink, [0xF6, 0xC1, 0xD3]),
    (PaperColor::Yellow, [0xFA, 0xF0, 0x8C]),
    (PaperColor::Green, [0xB9, 0xE2, 0xB1]),
    (PaperColor::Goldenrod, [0xE6, 0xB8, 0x3C]),
    (PaperColor::Buff, [0xEB, 0xD9, 0xAE]),
    (PaperColor::Salmon, [0xF8, 0xA5, 0x8C]),
    (PaperColor::Cherry, [0xD6, 0x3C, 0x5E]),
];

/// "#RRRRGGGGBBBB" to the nearest paper. Black is Final Draft's "no colour".
pub fn paper(hex: Option<&str>) -> PaperColor {
    let Some(h) = hex.and_then(|h| h.strip_prefix('#')).filter(|h| h.is_ascii()) else {
        return PaperColor::White;
    };
    let width = h.len() / 3;
    if !matches!(width, 2 | 4) || h.len() != width * 3 {
        return PaperColor::White;
    }
    let mut rgb = [0u8; 3];
    for (i, v) in rgb.iter_mut().enumerate() {
        let Ok(x) = u8::from_str_radix(&h[i * width..i * width + 2], 16) else {
            return PaperColor::White;
        };
        *v = x;
    }
    if rgb == [0, 0, 0] {
        return PaperColor::White;
    }
    let far = |c: &[u8; 3]| (0..3).map(|i| (i32::from(c[i]) - i32::from(rgb[i])).pow(2)).sum::<i32>();
    PAPERS.iter().min_by_key(|p| far(&p.1)).map_or(PaperColor::White, |p| p.0)
}

pub fn hex(c: PaperColor) -> String {
    let rgb = PAPERS.iter().find(|p| p.0 == c).map_or([0xFF; 3], |p| p.1);
    format!("#{0:02X}{0:02X}{1:02X}{1:02X}{2:02X}{2:02X}", rgb[0], rgb[1], rgb[2])
}

/// Title, colour and summary of a `<SceneProperties>`.
pub fn scene_props(n: &Node) -> (String, PaperColor, String) {
    let summary = match n.child("Summary") {
        Some(s) => note_text(s),
        None if n.child("Paragraph").is_some() => note_text(n),
        None => n.attr("Summary").unwrap_or("").to_string(),
    };
    (n.attr("Title").unwrap_or("").to_string(), paper(n.attr("Color")), summary)
}

/// Every line of a title page, blank ones left out.
pub fn title_lines(n: &Node) -> Vec<String> {
    let Some(content) = n.child("Content") else { return Vec::new() };
    let mut out = Vec::new();
    for p in content.kids.iter().filter(|k| k.name == "Paragraph") {
        let line: String = p.kids.iter().filter(|k| k.name == "Text").map(|t| t.text.as_str()).collect();
        out.extend(line.split(['\n', '\r']).map(str::trim).filter(|l| !l.is_empty()).map(String::from));
    }
    out
}

const BY: [&str; 8] =
    ["written by", "screenplay by", "teleplay by", "ditulis oleh", "skrip oleh", "lakon layar oleh", "by", "oleh"];

/// A title page has no named fields, so these are guesses from the order and the usual words.
pub fn title_page(lines: &[String]) -> TitlePage {
    let mut t = TitlePage::default();
    let mut writer_next = false;
    for line in lines {
        let low = line.to_lowercase();
        let by = BY.iter().find(|w| low.strip_prefix(*w).is_some_and(|r| r.is_empty() || r.starts_with([' ', ':'])));
        if writer_next {
            t.writer = line.clone();
            writer_next = false;
        } else if let Some(word) = by.filter(|_| t.writer.is_empty()) {
            // The keywords are ASCII, so their length is the same in the line as typed.
            let rest = line.get(word.len()..).unwrap_or("").trim_start_matches([' ', ':']).trim();
            writer_next = rest.is_empty();
            t.writer = rest.to_string();
        } else if t.draft.is_empty() && low.split(|c: char| !c.is_alphabetic()).any(|w| w == "draft" || w == "draf") {
            t.draft = line.clone();
        } else if t.date.is_empty() && is_date(&low) {
            t.date = line.clone();
        } else if t.phone.is_empty() && is_phone(&low) {
            t.phone = line.clone();
        } else if t.episode.is_empty() && (low.starts_with("episode") || low.starts_with("episod ")) {
            t.episode = line.clone();
        } else if t.title.is_empty() {
            t.title = line.clone();
        }
    }
    t
}

fn is_date(low: &str) -> bool {
    const MONTHS: [&str; 20] = [
        "jan", "feb", "mar", "mac", "apr", "may", "mei", "jun", "jul", "aug", "ogo", "sep", "oct", "okt", "nov", "dec",
        "dis", "january", "februari", "disember",
    ];
    let digits: Vec<&str> = low.split(|c: char| !c.is_ascii_digit()).filter(|s| !s.is_empty()).collect();
    let year = digits.iter().any(|d| d.len() == 4 && (d.starts_with("19") || d.starts_with("20")));
    let month = low.split(|c: char| !c.is_alphabetic()).any(|w| {
        MONTHS.contains(&w)
            || ["march", "april", "june", "july", "august", "september", "october", "november", "december", "julai"]
                .contains(&w)
    });
    let numeric = digits.len() == 3 && low.chars().all(|c| c.is_ascii_digit() || "/-. ".contains(c));
    (year && month) || numeric
}

fn is_phone(low: &str) -> bool {
    let rest = ["tel", "phone", "telefon", "hp"].iter().find_map(|w| low.strip_prefix(w)).unwrap_or(low);
    rest.chars().filter(char::is_ascii_digit).count() >= 7
        && rest.chars().all(|c| c.is_ascii_digit() || "+-() .:".contains(c))
}

/// A running fingerprint of the whole text: `[n]` covers the first n characters (FNV-1a).
pub fn prefix_hashes(text: &str) -> Vec<u64> {
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    let mut out = vec![h];
    for c in text.chars() {
        for b in (c as u32).to_le_bytes() {
            h = (h ^ u64::from(b)).wrapping_mul(0x0100_0000_01b3);
        }
        out.push(h);
    }
    out
}

/// Where a pointer into the whole text ends, if the element is one.
pub fn range_end(n: &Node) -> Option<usize> {
    let v = match n.attr("Range") {
        Some(r) => r.rsplit(',').next(),
        None if n.name == "Range" => n.attr("End"),
        None => return None,
    };
    Some(v.and_then(|v| v.trim().parse().ok()).unwrap_or(usize::MAX))
}

pub fn prefix_of(hashes: &[u64], end: usize) -> String {
    format!("{:016x}", hashes[end.min(hashes.len() - 1)])
}
