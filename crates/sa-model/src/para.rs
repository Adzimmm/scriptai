use crate::{Id, caps};
use serde::{Deserialize, Serialize};
use std::borrow::Cow;
use std::ops::Range;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
pub enum Element {
    SceneHeading,
    Action,
    Character,
    Parenthetical,
    Dialogue,
    Transition,
    Shot,
    /// Writing that appears over the video.
    OnScreenText,
    /// Imported text of a type the app does not know. Never offered in a menu.
    General,
}

impl Element {
    /// The eight the writer can pick, in ⌘1 to ⌘8 order.
    pub const PICK: [Element; 8] = [
        Element::SceneHeading,
        Element::Action,
        Element::Character,
        Element::Parenthetical,
        Element::Dialogue,
        Element::Transition,
        Element::Shot,
        Element::OnScreenText,
    ];

    /// The name on screen. These terms stay English in the Malay interface too.
    pub fn name(self) -> &'static str {
        match self {
            Element::SceneHeading => "Scene Heading",
            Element::Action => "Action",
            Element::Character => "Character",
            Element::Parenthetical => "Parenthetical",
            Element::Dialogue => "Dialogue",
            Element::Transition => "Transition",
            Element::Shot => "Shot",
            Element::OnScreenText => "On-Screen Text",
            Element::General => "General",
        }
    }

    /// 1 to 8, the ⌘ shortcut and the number key in the import screen.
    pub fn number(self) -> Option<u8> {
        Element::PICK.iter().position(|e| *e == self).map(|i| i as u8 + 1)
    }

    pub fn from_number(n: u8) -> Option<Element> {
        Element::PICK.get((n as usize).checked_sub(1)?).copied()
    }

    pub fn from_name(s: &str) -> Option<Element> {
        let s = s.trim();
        Element::PICK.into_iter().chain([Element::General]).find(|e| crate::eq_ignore_case(e.name(), s))
    }

    /// Shown (and exported) in capitals whatever was typed.
    pub fn is_caps(self) -> bool {
        matches!(self, Element::SceneHeading | Element::Character | Element::Transition | Element::Shot)
    }

    /// Character, Parenthetical and Dialogue: the lines of one speech.
    pub fn is_speech(self) -> bool {
        matches!(self, Element::Character | Element::Parenthetical | Element::Dialogue)
    }
}

/// Bold, italic, underline, strikeout: any mix.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(transparent)]
pub struct Style(pub u8);

impl Style {
    pub const NONE: Style = Style(0);
    pub const BOLD: Style = Style(1);
    pub const ITALIC: Style = Style(2);
    pub const UNDERLINE: Style = Style(4);
    pub const STRIKE: Style = Style(8);
    pub fn has(self, s: Style) -> bool {
        self.0 & s.0 == s.0
    }
    pub fn with(self, s: Style) -> Style {
        Style(self.0 | s.0)
    }
    pub fn without(self, s: Style) -> Style {
        Style(self.0 & !s.0)
    }
}

/// Kept sorted, never overlapping, never empty, never `Style::NONE`; neighbours with the same style are joined.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct StyleSpan {
    pub start: usize,
    pub end: usize,
    pub style: Style,
}

/// The paper colours a production uses for revised pages. The app uses them wherever the writer picks a colour.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum PaperColor {
    #[default]
    White,
    Blue,
    Pink,
    Yellow,
    Green,
    Goldenrod,
    Buff,
    Salmon,
    Cherry,
}

impl PaperColor {
    pub const ALL: [PaperColor; 9] = [
        PaperColor::White,
        PaperColor::Blue,
        PaperColor::Pink,
        PaperColor::Yellow,
        PaperColor::Green,
        PaperColor::Goldenrod,
        PaperColor::Buff,
        PaperColor::Salmon,
        PaperColor::Cherry,
    ];
    pub fn name(self) -> &'static str {
        match self {
            PaperColor::White => "White",
            PaperColor::Blue => "Blue",
            PaperColor::Pink => "Pink",
            PaperColor::Yellow => "Yellow",
            PaperColor::Green => "Green",
            PaperColor::Goldenrod => "Goldenrod",
            PaperColor::Buff => "Buff",
            PaperColor::Salmon => "Salmon",
            PaperColor::Cherry => "Cherry",
        }
    }
}

/// What the writer keeps about a scene. It sits on the Scene Heading paragraph, whose id is the scene's id. If that
/// paragraph becomes another Element the data stays, unseen, and is back when it is a Scene Heading again.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct SceneInfo {
    /// Typed by the writer. The AI gets it as "summaries of other scenes".
    pub summary: String,
    pub color: PaperColor,
    /// The card's label, the writer's own words ("Fix dialogue").
    pub label: String,
    /// A fixed number such as "12A" (from an FDX file, or locked). None = counted.
    pub number: Option<String>,
    pub omitted: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Note {
    pub text: String,
    pub color: PaperColor,
    pub done: bool,
    /// Seconds since 1970, UTC.
    pub created: i64,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum MarkKind {
    Note(Note),
    /// A breakdown tag. `item` is a [`crate::BreakdownItem`]; `sure` is false while it is only an AI suggestion.
    Tag {
        item: Id,
        sure: bool,
    },
}

/// Something pinned to a piece of the paragraph's text. `start == end` is allowed for a note on a place.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Mark {
    pub id: Id,
    pub start: usize,
    pub end: usize,
    pub kind: MarkKind,
}

/// Two characters speaking at once: set on both Character paragraphs.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Dual {
    Left,
    Right,
}

/// Several wordings of one Dialogue. `options[active]` is always equal to the paragraph's text.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Versions {
    pub options: Vec<String>,
    pub active: usize,
}

/// What an FDX file said about this paragraph that the app does not use, kept to be written back.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Foreign {
    /// The file's own type name when it is not one of ours.
    pub kind: Option<String>,
    pub attrs: Vec<(String, String)>,
    /// Raw XML of unknown children, in order.
    pub children: Vec<String>,
    /// The text when it was imported. Data that points into the text is written back only if it is still the same.
    pub text: String,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Paragraph {
    pub id: Id,
    #[serde(rename = "el")]
    pub element: Element,
    pub text: String,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub styles: Vec<StyleSpan>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub marks: Vec<Mark>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub scene: Option<Box<SceneInfo>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub dual: Option<Dual>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub versions: Option<Box<Versions>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub foreign: Option<Box<Foreign>>,
}

impl Paragraph {
    pub fn new(id: Id, element: Element, text: impl Into<String>) -> Self {
        Paragraph {
            id,
            element,
            text: text.into(),
            styles: Vec::new(),
            marks: Vec::new(),
            scene: None,
            dual: None,
            versions: None,
            foreign: None,
        }
    }

    /// The text as it looks on the page: capitals where the Element asks for them. Same byte offsets as `text`.
    pub fn shown(&self) -> Cow<'_, str> {
        if self.element.is_caps() { caps(&self.text) } else { Cow::Borrowed(&self.text) }
    }

    pub fn is_blank(&self) -> bool {
        self.text.trim().is_empty()
    }

    /// The largest id used in here, its own or a mark's.
    pub fn max_id(&self) -> u64 {
        self.marks.iter().map(|m| m.id.0).fold(self.id.0, u64::max)
    }

    /// Replace a piece of the text. Styles, notes and tags move with it: typed text takes the style of the character
    /// before it, a mark whose whole text is gone goes too (a note stays as a note on the place).
    pub fn replace(&mut self, range: Range<usize>, with: &str) {
        let (a, b) = (range.start.min(self.text.len()), range.end.min(self.text.len()));
        let grow = with.len();
        // the style of the character before the place (at the start: of the one after it)
        let typed = if a > 0 { self.style_at(a - 1) } else { self.style_at(b) };
        self.text.replace_range(a..b, with);
        let shift = |p: usize| if p >= b { p - (b - a) + grow } else { p };
        let mut out: Vec<StyleSpan> = Vec::with_capacity(self.styles.len() + 2);
        for s in &self.styles {
            if s.start < a {
                out.push(StyleSpan { start: s.start, end: s.end.min(a), style: s.style });
            }
            if s.end > b {
                out.push(StyleSpan { start: shift(s.start.max(b)), end: shift(s.end), style: s.style });
            }
        }
        if grow > 0 && typed != Style::NONE {
            out.push(StyleSpan { start: a, end: a + grow, style: typed });
        }
        self.styles = tidy(out);
        self.marks.retain_mut(|m| {
            let had = m.end > m.start;
            let start = if m.start <= a {
                m.start
            } else if m.start >= b {
                shift(m.start)
            } else {
                a + grow
            };
            let end = if m.end < a || (m.end == a && had) {
                m.end
            } else if m.end >= b {
                shift(m.end)
            } else {
                a
            };
            (m.start, m.end) = (start, end.max(start));
            m.end > m.start || !had || matches!(m.kind, MarkKind::Note(_))
        });
    }

    /// The style of the character that starts at (or holds) this byte.
    pub fn style_at(&self, byte: usize) -> Style {
        self.styles.iter().find(|s| s.start <= byte && byte < s.end).map_or(Style::NONE, |s| s.style)
    }

    /// Add or remove a style over a piece of the text.
    pub fn set_style(&mut self, range: Range<usize>, style: Style, on: bool) {
        let (a, b) = (range.start, range.end.min(self.text.len()));
        if a >= b {
            return;
        }
        let mut cuts: Vec<usize> = vec![a, b];
        for s in &self.styles {
            cuts.extend([s.start, s.end]);
        }
        cuts.sort_unstable();
        cuts.dedup();
        let out = cuts
            .windows(2)
            .map(|w| {
                let old = self.style_at(w[0]);
                let inside = w[0] >= a && w[1] <= b;
                let new = if !inside {
                    old
                } else if on {
                    old.with(style)
                } else {
                    old.without(style)
                };
                StyleSpan { start: w[0], end: w[1], style: new }
            })
            .collect();
        self.styles = tidy(out);
    }

    /// True when every character of the piece has the style.
    pub fn has_style(&self, range: Range<usize>, style: Style) -> bool {
        range.start < range.end
            && self.text[range.clone()].char_indices().all(|(i, _)| self.style_at(range.start + i).has(style))
    }

    /// Cut in two at a byte. `self` keeps the id, the scene data and the marks before the cut; the returned one gets
    /// `id` and the rest.
    pub fn split_off(&mut self, at: usize, id: Id, element: Element) -> Paragraph {
        let mut tail = Paragraph::new(id, element, &self.text[at..]);
        tail.styles = self
            .styles
            .iter()
            .filter(|s| s.end > at)
            .map(|s| StyleSpan { start: s.start.max(at) - at, end: s.end - at, style: s.style })
            .collect();
        let mut keep = Vec::new();
        for mut m in std::mem::take(&mut self.marks) {
            if m.start >= at && m.end > at {
                (m.start, m.end) = (m.start - at, m.end - at);
                tail.marks.push(m);
            } else {
                m.end = m.end.min(at);
                keep.push(m);
            }
        }
        self.marks = keep;
        self.styles = tidy(self.styles.iter().map(|s| StyleSpan { end: s.end.min(at), ..*s }).collect());
        self.text.truncate(at);
        self.versions = None;
        tail
    }

    /// Put another paragraph's text, styles and marks after this one's.
    pub fn append(&mut self, tail: &Paragraph) {
        let at = self.text.len();
        self.text.push_str(&tail.text);
        self.styles.extend(tail.styles.iter().map(|s| StyleSpan { start: s.start + at, end: s.end + at, ..*s }));
        self.styles = tidy(std::mem::take(&mut self.styles));
        self.marks.extend(tail.marks.iter().cloned().map(|mut m| {
            (m.start, m.end) = (m.start + at, m.end + at);
            m
        }));
        self.versions = None;
    }

    pub fn notes(&self) -> impl Iterator<Item = (&Mark, &Note)> {
        self.marks.iter().filter_map(|m| match &m.kind {
            MarkKind::Note(n) => Some((m, n)),
            MarkKind::Tag { .. } => None,
        })
    }

    /// A fingerprint of the Element and the text, to see whether a paragraph changed after the AI read it (FNV-1a).
    pub fn fingerprint(&self) -> u64 {
        let mut h: u64 = 0xcbf2_9ce4_8422_2325;
        for b in [self.element as u8].into_iter().chain(self.text.bytes()) {
            h = (h ^ u64::from(b)).wrapping_mul(0x0100_0000_01b3);
        }
        h
    }
}

fn tidy(mut v: Vec<StyleSpan>) -> Vec<StyleSpan> {
    v.retain(|s| s.start < s.end && s.style != Style::NONE);
    v.sort_by_key(|s| s.start);
    let mut out: Vec<StyleSpan> = Vec::with_capacity(v.len());
    for s in v {
        match out.last_mut() {
            Some(l) if l.end == s.start && l.style == s.style => l.end = s.end,
            _ => out.push(s),
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn note(id: u64, start: usize, end: usize) -> Mark {
        Mark { id: Id(id), start, end, kind: MarkKind::Note(Note::default()) }
    }

    #[test]
    fn typing_carries_style_and_moves_marks() {
        let mut p = Paragraph::new(Id(1), Element::Action, "Hujan lebat malam ini");
        p.set_style(6..11, Style::BOLD, true);
        p.marks.push(note(2, 12, 17));
        p.replace(11..11, "nya");
        assert_eq!(p.text, "Hujan lebatnya malam ini");
        assert_eq!(p.styles, vec![StyleSpan { start: 6, end: 14, style: Style::BOLD }]);
        assert_eq!((p.marks[0].start, p.marks[0].end), (15, 20));
        p.replace(0..6, "");
        assert_eq!(p.styles, vec![StyleSpan { start: 0, end: 8, style: Style::BOLD }]);
        assert_eq!((p.marks[0].start, p.marks[0].end), (9, 14));
        p.replace(8..14, "");
        assert_eq!((p.marks[0].start, p.marks[0].end), (8, 8), "a note stays on the place");
    }

    #[test]
    fn style_toggles() {
        let mut p = Paragraph::new(Id(1), Element::Action, "abcdef");
        p.set_style(1..5, Style::BOLD, true);
        p.set_style(2..3, Style::ITALIC, true);
        assert!(p.has_style(1..5, Style::BOLD));
        assert!(!p.has_style(0..5, Style::BOLD));
        assert_eq!(p.styles.len(), 3);
        p.set_style(0..6, Style::BOLD, false);
        assert_eq!(p.styles, vec![StyleSpan { start: 2, end: 3, style: Style::ITALIC }]);
    }

    #[test]
    fn split_and_append_are_opposites() {
        let mut p = Paragraph::new(Id(1), Element::Dialogue, "Lampu tu tak pernah padam.");
        p.set_style(6..12, Style::UNDERLINE, true);
        p.marks.push(note(3, 13, 19));
        let old = p.clone();
        let tail = p.split_off(9, Id(9), Element::Dialogue);
        assert_eq!((p.text.as_str(), tail.text.as_str()), ("Lampu tu ", "tak pernah padam."));
        assert_eq!((tail.marks[0].start, tail.marks[0].end), (4, 10));
        p.append(&tail);
        assert_eq!(p, old);
    }
}
