//! Fountain (fountain.io, syntax 1.1), read and written.

use crate::shape::*;
use crate::txt::chosen;
use sa_model::{
    Dual, Element, Id, Mark, MarkKind, Note, Paragraph, Project, SceneInfo, Style, TitlePage, caps, scenes,
};
use std::sync::Arc;

/// Stands in for a "[[note]]" while the lines are read.
const PIN: char = '\u{e000}';

const KEYS: [&str; 13] = [
    "title",
    "credit",
    "author",
    "authors",
    "source",
    "draft date",
    "contact",
    "draft",
    "episode",
    "date",
    "notes",
    "copyright",
    "revision",
];

fn key_of(line: &str) -> Option<(String, &str)> {
    if line.starts_with(char::is_whitespace) {
        return None;
    }
    let (k, v) = line.split_once(':')?;
    let k = k.trim().to_lowercase();
    (!k.is_empty() && k.split(' ').count() <= 3 && k.chars().all(|c| c.is_alphabetic() || c == ' '))
        .then(|| (k, v.trim()))
}

fn title_page<'a>(lines: &'a [&'a str], t: &mut TitlePage) -> usize {
    if !lines.first().and_then(|l| key_of(l)).is_some_and(|k| KEYS.contains(&k.0.as_str())) {
        return 0;
    }
    let mut i = 0;
    while i < lines.len() && !lines[i].trim().is_empty() {
        let Some((key, value)) = key_of(lines[i]) else { break };
        i += 1;
        let mut values: Vec<&str> = (!value.is_empty()).then_some(value).into_iter().collect();
        while i < lines.len() && !lines[i].trim().is_empty() && lines[i].starts_with([' ', '\t']) {
            values.push(lines[i].trim());
            i += 1;
        }
        let join = |sep| emphasis(&values.join(sep)).0;
        match key.as_str() {
            "title" => t.title = join(" "),
            "author" | "authors" => t.writer = join(", "),
            "draft date" | "date" => t.date = join(" "),
            "draft" => t.draft = join(" "),
            "contact" => t.phone = join(", "),
            "episode" => t.episode = join(" "),
            _ => {}
        }
    }
    i
}

fn drop_boneyard(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut rest = s;
    while let Some(a) = rest.find("/*") {
        let escaped = rest[..a].ends_with('\\');
        match rest[a + 2..].find("*/").filter(|_| !escaped) {
            Some(b) => {
                out.push_str(&rest[..a]);
                rest = &rest[a + 2 + b + 2..];
            }
            None => {
                out.push_str(&rest[..a + 2]);
                rest = &rest[a + 2..];
            }
        }
    }
    out.push_str(rest);
    out
}

fn pull_notes(s: &str) -> (String, Vec<String>) {
    let mut out = String::with_capacity(s.len());
    let mut notes = Vec::new();
    let mut rest = s;
    while let Some(a) = rest.find("[[") {
        let Some(b) = rest[a + 2..].find("]]").filter(|_| !rest[..a].ends_with('\\')) else {
            out.push_str(&rest[..a + 2]);
            rest = &rest[a + 2..];
            continue;
        };
        out.push_str(&rest[..a]);
        out.push(PIN);
        notes.push(rest[a + 2..a + 2 + b].trim().to_owned());
        rest = &rest[a + 2 + b + 2..];
    }
    out.push_str(rest);
    (out, notes)
}

/// Markers off, escapes undone: the plain text and the style of each piece.
fn emphasis(s: &str) -> (String, Vec<(usize, usize, Style)>) {
    let mut text = String::with_capacity(s.len());
    let mut spans = Vec::new();
    for (n, line) in s.split('\n').enumerate() {
        if n > 0 {
            text.push('\n');
        }
        let c: Vec<char> = line.chars().collect();
        // (position in the plain text, marker length, marker) of openers still waiting
        let mut open: Vec<(usize, usize, char)> = Vec::new();
        let mut i = 0;
        while i < c.len() {
            if c[i] == '\\' && c.get(i + 1).is_some_and(|x| x.is_ascii_punctuation()) {
                text.push(c[i + 1]);
                i += 2;
                continue;
            }
            if c[i] != '*' && c[i] != '_' {
                text.push(c[i]);
                i += 1;
                continue;
            }
            let m = c[i];
            let mut run = 1;
            while m == '*' && c.get(i + run) == Some(&'*') {
                run += 1;
            }
            let can_close = i > 0 && !c[i - 1].is_whitespace();
            let can_open = c.get(i + run).is_some_and(|x| !x.is_whitespace());
            let mut left = run;
            while can_close && left > 0 {
                let Some(at) = open.iter().rposition(|o| o.2 == m && o.1 <= left) else { break };
                let (start, len, _) = open[at];
                // openers inside it that never closed stay as typed
                put_back(&mut text, &mut spans, open.split_off(at + 1));
                open.pop();
                let start = start.min(text.len());
                let style = match (m, len) {
                    ('_', _) => Style::UNDERLINE,
                    (_, 1) => Style::ITALIC,
                    _ => Style::BOLD,
                };
                spans.push((start, text.len(), style));
                left -= len;
            }
            if can_open && left > 0 && left <= 3 {
                if left >= 2 {
                    open.push((text.len(), 2, m));
                    left -= 2;
                }
                if left == 1 {
                    open.push((text.len(), 1, m));
                    left = 0;
                }
            }
            text.extend(std::iter::repeat_n(m, left));
            i += run;
        }
        put_back(&mut text, &mut spans, open);
    }
    (text, spans)
}

/// Openers without a closer are ordinary characters.
fn put_back(text: &mut String, spans: &mut [(usize, usize, Style)], open: Vec<(usize, usize, char)>) {
    for &(at, len, m) in open.iter().rev() {
        let at = at.min(text.len());
        for _ in 0..len {
            text.insert(at, m);
        }
        for s in spans.iter_mut() {
            if s.0 >= at {
                s.0 += len;
            }
            if s.1 > at {
                s.1 += len;
            }
        }
    }
}

struct Reader {
    p: Project,
    notes: std::vec::IntoIter<String>,
    /// Notes met before there is a paragraph to hold them.
    waiting: Vec<String>,
    summary: Vec<String>,
}

impl Reader {
    fn note(&mut self, at: usize, text: String) -> Mark {
        let id = self.p.new_id();
        Mark { id, start: at, end: at, kind: MarkKind::Note(Note { text, ..Default::default() }) }
    }

    /// Add a paragraph from source text that still has its markers.
    fn add(&mut self, element: Element, source: &str) -> usize {
        let (mut text, mut spans) = emphasis(source);
        let mut pins = Vec::new();
        while let Some(at) = text.find(PIN) {
            let n = PIN.len_utf8();
            text.replace_range(at..at + n, "");
            for s in &mut spans {
                for x in [&mut s.0, &mut s.1] {
                    if *x > at {
                        *x = x.saturating_sub(n).max(at);
                    }
                }
            }
            pins.push(at);
        }
        let len = text.trim_end().len();
        text.truncate(len);
        let mut para = Paragraph::new(self.p.new_id(), element, text);
        for (a, b, style) in spans {
            para.set_style(a.min(len)..b.min(len), style, true);
        }
        for text in std::mem::take(&mut self.waiting) {
            let m = self.note(0, text);
            para.marks.push(m);
        }
        for at in pins {
            let text = self.notes.next().unwrap_or_default();
            let m = self.note(at.min(len), text);
            para.marks.push(m);
        }
        self.p.paras.push(Arc::new(para));
        self.p.paras.len() - 1
    }

    /// Notes on a line of their own.
    fn loose(&mut self, n: usize) {
        for _ in 0..n {
            let text = self.notes.next().unwrap_or_default();
            match self.p.paras.last().map(|p| p.text.len()) {
                Some(end) => {
                    let m = self.note(end, text);
                    if let Some(last) = self.p.paras.last_mut() {
                        Arc::make_mut(last).marks.push(m);
                    }
                }
                None => self.waiting.push(text),
            }
        }
    }

    fn heading(&mut self, source: &str) {
        let (mut text, mut number) = (source.trim(), None);
        if let Some(body) = text.strip_suffix('#')
            && let Some((head, n)) = body.rsplit_once('#')
            && !n.is_empty()
            && n.chars().all(|c| c.is_alphanumeric() || "-.()".contains(c))
        {
            (text, number) = (head.trim_end(), Some(n.to_owned()));
        }
        let i = self.add(Element::SceneHeading, text);
        if number.is_some() || !self.summary.is_empty() {
            let summary = std::mem::take(&mut self.summary).join("\n");
            let scene = SceneInfo { number, summary, ..Default::default() };
            Arc::make_mut(&mut self.p.paras[i]).scene = Some(Box::new(scene));
        }
    }

    fn synopsis(&mut self, text: &str) {
        let (text, _) = emphasis(&text.replace(PIN, ""));
        match self.p.paras.iter_mut().rev().find(|p| p.element == Element::SceneHeading) {
            Some(h) => {
                let s = &mut Arc::make_mut(h).scene.get_or_insert_default().summary;
                if !s.is_empty() {
                    s.push('\n');
                }
                s.push_str(&text);
            }
            None => self.summary.push(text),
        }
    }
}

pub fn read_fountain(text: &str, uid: &str) -> Project {
    let text = text.trim_start_matches('\u{feff}').replace("\r\n", "\n").replace('\r', "\n").replace(PIN, "");
    let text = drop_boneyard(&text);
    let (text, notes) = pull_notes(&text);
    let lines: Vec<&str> = text.split('\n').collect();
    let mut p = Project::blank(uid);
    p.paras.clear();
    let mut title = TitlePage::default();
    let start = title_page(&lines, &mut title);
    let mut r = Reader { p, notes: notes.into_iter(), waiting: Vec::new(), summary: Vec::new() };

    let bare = |l: &str| l.replace(PIN, "").trim().to_owned();
    let empty = |i: usize| lines.get(i).is_none_or(|l| l.trim().is_empty());
    let mut blank = true;
    let mut i = start;
    while i < lines.len() {
        let line = lines[i];
        let t = line.trim();
        let m = bare(line);
        let after_blank = blank;
        blank = false;
        i += 1;
        if m.is_empty() {
            r.loose(t.matches(PIN).count());
            blank = after_blank || t.is_empty();
            continue;
        }
        let up = caps(&m).into_owned();
        if m.starts_with("===") || m.starts_with('#') {
            blank = true;
        } else if let Some(s) = t.strip_prefix('=') {
            r.synopsis(s.trim());
            blank = true;
        } else if let Some(s) = t.strip_prefix('.').filter(|s| !s.starts_with('.')) {
            r.heading(s);
        } else if m.starts_with('>') && m.ends_with('<') {
            let inner = t.trim_start_matches('>').trim_end_matches('<').trim();
            r.add(Element::Action, inner);
        } else if let Some(s) = t.strip_prefix('>') {
            r.add(Element::Transition, s.trim());
        } else if let Some(s) = t.strip_prefix('~') {
            r.add(Element::Action, s);
        } else if !m.starts_with('!') && after_blank && is_heading(&m) {
            r.heading(t);
        } else if !m.starts_with('!') && after_blank && empty(i) && is_transition(&m) {
            r.add(Element::Transition, t);
        } else if !m.starts_with('!') && after_blank && empty(i) && is_shot(&m) {
            r.add(Element::Shot, t);
        } else if m.starts_with('@') || (after_blank && !m.starts_with('!') && !empty(i) && cue_line(&m)) {
            let cue = t.strip_prefix('@').unwrap_or(t).trim_end();
            let (cue, dual) = match cue.strip_suffix('^') {
                Some(c) => (c.trim_end(), true),
                None => (cue, false),
            };
            let at = r.add(Element::Character, cue);
            if dual {
                set_dual(&mut r.p.paras, at);
            }
            i = speech(&mut r, &lines, i);
        } else if up.starts_with(&format!("!{ON_SCREEN}")) || up.starts_with(ON_SCREEN) {
            let from = t.find(':').map_or(0, |c| c + 1);
            r.add(Element::OnScreenText, t[from..].trim_start());
        } else {
            let forced = line.trim_start().strip_prefix('!');
            let mut block = vec![forced.unwrap_or(line).replace('\t', "    ")];
            while i < lines.len() {
                let next = lines[i];
                let n = bare(next);
                // two spaces alone keep an empty line inside the paragraph
                if next != "  " && (next.trim().is_empty() || n.starts_with(['=', '#', '!'])) {
                    break;
                }
                block.push(if next == "  " { String::new() } else { next.replace('\t', "    ") });
                i += 1;
            }
            r.add(Element::Action, &block.join("\n"));
        }
    }
    let rest: Vec<String> = r.notes.by_ref().collect();
    r.waiting.extend(rest);
    let mut p = r.p;
    if p.paras.is_empty() {
        p = Project::blank(uid);
    }
    p.side = Arc::new(sa_model::Side { title_page: title, ..Default::default() });
    for text in r.waiting {
        let id = p.new_id();
        let kind = MarkKind::Note(Note { text, ..Default::default() });
        Arc::make_mut(&mut p.paras[0]).marks.push(Mark { id, start: 0, end: 0, kind });
    }
    p
}

/// A name in capitals; what is in brackets may be in small letters.
fn cue_line(s: &str) -> bool {
    all_caps(&outside_parens(s.trim_end_matches('^'))) && !s.ends_with("TO:")
}

fn set_dual(paras: &mut [sa_model::Para], right: usize) {
    if let Some(left) = paras[..right].iter().rposition(|p| p.element == Element::Character) {
        Arc::make_mut(&mut paras[left]).dual = Some(Dual::Left);
        Arc::make_mut(&mut paras[right]).dual = Some(Dual::Right);
    }
}

fn speech(r: &mut Reader, lines: &[&str], mut i: usize) -> usize {
    let mut said: Vec<String> = Vec::new();
    let flush = |r: &mut Reader, said: &mut Vec<String>| {
        if !said.is_empty() {
            r.add(Element::Dialogue, &said.join("\n"));
            said.clear();
        }
    };
    while i < lines.len() {
        let line = lines[i];
        let t = line.trim();
        if t.is_empty() {
            if line.len() < 2 {
                break;
            }
            said.push(String::new());
        } else if is_paren(&t.replace(PIN, "")) {
            flush(r, &mut said);
            r.add(Element::Parenthetical, t);
        } else {
            said.push(t.to_owned());
        }
        i += 1;
    }
    flush(r, &mut said);
    i
}

// ---- writing ----

fn marker(s: Style) -> [(bool, &'static str); 3] {
    [(s.has(Style::UNDERLINE), "_"), (s.has(Style::BOLD), "**"), (s.has(Style::ITALIC), "*")]
}

/// The paragraph's text (same byte offsets as `shown`) with its styles, notes and escapes.
fn marked(p: &Paragraph, shown: &str) -> String {
    let mut out = String::with_capacity(shown.len());
    let mut open: Vec<&'static str> = Vec::new();
    let mut notes: Vec<(usize, &str)> = p.notes().map(|(m, n)| (m.end.min(shown.len()), n.text.as_str())).collect();
    notes.sort_by_key(|n| n.0);
    let mut notes = notes.into_iter().peekable();
    // white space keeps the style off: a marker next to a space is not read
    let style_at = |i: usize, c: char| {
        if c != '\n' && !c.is_whitespace() {
            return p.style_at(i);
        }
        if c == '\n' {
            return Style::NONE;
        }
        let before = shown[..i].trim_end_matches([' ', '\t']);
        let after = shown[i..].trim_start_matches([' ', '\t']);
        if before.is_empty() || before.ends_with('\n') || after.is_empty() || after.starts_with('\n') {
            return Style::NONE;
        }
        let a = p.style_at(before.len() - before.chars().next_back().map_or(0, char::len_utf8));
        let b = p.style_at(shown.len() - after.len());
        Style(a.0 & b.0)
    };
    let mut prev = ' ';
    for (i, c) in shown.char_indices().chain([(shown.len(), '\0')]) {
        let want = if i < shown.len() { style_at(i, c) } else { Style::NONE };
        let target: Vec<&str> = marker(want).iter().filter(|m| m.0).map(|m| m.1).collect();
        let same = open.iter().zip(&target).take_while(|(a, b)| a == b).count();
        while open.len() > same {
            out.push_str(open.pop().unwrap_or_default());
        }
        while let Some((_, text)) = notes.next_if(|n| n.0 <= i) {
            out.push_str("[[");
            out.push_str(&text.replace("]]", "] ]"));
            out.push_str("]]");
        }
        for m in &target[same..] {
            out.push_str(m);
            open.push(m);
        }
        if i == shown.len() {
            break;
        }
        let next = shown[i + c.len_utf8()..].chars().next().unwrap_or(' ');
        let trap = (c == '/' && next == '*') || (c == '[' && (next == '[' || prev == '['));
        if matches!(c, '*' | '_') || trap || (c == '\\' && next.is_ascii_punctuation()) {
            out.push('\\');
        }
        out.push(c);
        prev = c;
    }
    out
}

/// Would a reader take this Action for something else?
fn misread(text: &str) -> bool {
    let first = text.split('\n').next().unwrap_or("").trim();
    let single = !text.contains('\n');
    first.starts_with(['.', '@', '!', '>', '~', '#', '='])
        || is_heading(first)
        || (single && (is_transition(first) || is_shot(first)))
        || (!single && cue_line(first))
        || caps(first).starts_with(ON_SCREEN)
}

/// Empty lines inside a paragraph are two spaces; later lines must not look like something new.
fn hold(body: &str) -> String {
    let lines = body.split('\n').enumerate().map(|(n, l)| {
        if l.trim().is_empty() {
            "  ".to_owned()
        } else if n > 0 && l.starts_with(['=', '#', '!']) {
            format!("\\{l}")
        } else {
            l.to_owned()
        }
    });
    lines.collect::<Vec<_>>().join("\n")
}

/// Fountain, forcing an Element (".", "@", "!", ">") only where a reader would guess wrong.
pub fn write_fountain(p: &Project, only: Option<&[Id]>) -> String {
    use Element::*;
    let mut out = String::new();
    let t = &p.side.title_page;
    let credit = if t.writer.trim().is_empty() { "" } else { "written by" };
    let keys = [
        ("Title", t.title.as_str()),
        ("Credit", credit),
        ("Author", &t.writer),
        ("Episode", &t.episode),
        ("Draft", &t.draft),
        ("Draft date", &t.date),
        ("Contact", &t.phone),
    ];
    for (k, v) in keys {
        if !v.trim().is_empty() {
            let v = v.trim().replace('*', "\\*").replace('_', "\\_").replace('\n', "\n    ");
            out.push_str(&format!("{k}: {v}\n"));
        }
    }
    let titled = !out.is_empty();
    let summaries: std::collections::HashSet<Id> = scenes(&p.paras).iter().map(|s| s.id).collect();
    let mut before: Option<Element> = None;
    for (para, _) in p.paras.iter().zip(chosen(p, only)).filter(|(_, keep)| *keep) {
        let e = para.element;
        if para.is_blank() && para.marks.is_empty() {
            continue;
        }
        let in_speech = matches!(e, Parenthetical | Dialogue) && before.is_some_and(Element::is_speech);
        if !in_speech && (before.is_some() || titled) {
            out.push('\n');
        }
        before = Some(e);
        let shown = match e {
            Shot => para.shown().into_owned(),
            _ => para.text.clone(),
        };
        let body = marked(para, &shown);
        let line = match e {
            SceneHeading => {
                let dot = if is_heading(&shown) { "" } else { "." };
                let number = para.scene.as_ref().and_then(|s| s.number.as_deref()).filter(|n| !n.trim().is_empty());
                let number = number.map(|n| format!(" #{}#", n.trim())).unwrap_or_default();
                format!("{dot}{}{number}", body.replace('\n', " "))
            }
            Character => {
                let at = if cue_line(&shown) && !is_heading(&shown) { "" } else { "@" };
                let dual = if para.dual == Some(Dual::Right) { " ^" } else { "" };
                format!("{at}{}{dual}", body.replace('\n', " "))
            }
            Parenthetical if is_paren(&shown) => body.replace('\n', " "),
            Parenthetical => format!("({})", body.replace('\n', " ")),
            Dialogue => {
                let lines = body.split('\n').map(|l| match l {
                    "" => "  ".to_owned(),
                    l if is_paren(l) => format!("\\{l}"),
                    l => l.to_owned(),
                });
                lines.collect::<Vec<_>>().join("\n")
            }
            Transition => {
                let body = body.replace('\n', " ");
                if is_transition(&shown) && shown.ends_with("TO:") { body } else { format!("> {body}") }
            }
            Shot if is_shot(&shown) => body,
            OnScreenText => format!("!{ON_SCREEN} {}", hold(&body)),
            Action | Shot | General => {
                let looks_keyed = before == Some(e) && out.trim().is_empty() && key_of(&shown).is_some();
                let force = misread(&shown) || looks_keyed;
                format!("{}{}", if force { "!" } else { "" }, hold(&body))
            }
        };
        out.push_str(&line);
        out.push('\n');
        if e == SceneHeading
            && summaries.contains(&para.id)
            && let Some(s) = para.scene.as_ref().map(|s| s.summary.trim()).filter(|s| !s.is_empty())
        {
            out.push('\n');
            for l in s.lines() {
                out.push_str(&format!("= {}\n", l.replace('*', "\\*").replace('_', "\\_")));
            }
        }
    }
    out
}
