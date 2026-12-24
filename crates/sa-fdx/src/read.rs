//! Reading. Whatever is not modelled is kept: on the paragraph (`Foreign`) or in `side.fdx`, which is a small FDX
//! document of its own with `<Content/>` standing where the script was. Attributes starting "sa-" are ours and are
//! taken off again on the way out.

use crate::FdxError;
use crate::shared::*;
use crate::xml::{self, Node};
use sa_model::{Dual, Element, Foreign, Id, Mark, MarkKind, Note, Paper, Paragraph, Project, SceneInfo, Side};
use std::sync::Arc;

const MAX_BYTES: usize = 32 << 20;

pub fn decode(bytes: &[u8]) -> Result<String, FdxError> {
    if bytes.len() > MAX_BYTES {
        return Err(FdxError::NotFdx);
    }
    let utf16 = |rest: &[u8], big: bool| {
        if !rest.len().is_multiple_of(2) {
            return Err(FdxError::NotFdx);
        }
        let units =
            rest.as_chunks::<2>().0.iter().map(|&c| if big { u16::from_be_bytes(c) } else { u16::from_le_bytes(c) });
        char::decode_utf16(units).collect::<Result<String, _>>().map_err(|_| FdxError::NotFdx)
    };
    match bytes {
        [0xFF, 0xFE, rest @ ..] => utf16(rest, false),
        [0xFE, 0xFF, rest @ ..] => utf16(rest, true),
        [b'<', 0, ..] => utf16(bytes, false),
        [0, b'<', ..] => utf16(bytes, true),
        _ => {
            let bytes = bytes.strip_prefix(&[0xEF, 0xBB, 0xBF]).unwrap_or(bytes);
            match std::str::from_utf8(bytes) {
                Ok(s) => Ok(s.to_string()),
                Err(e) => {
                    let good = String::from_utf8_lossy(&bytes[..e.valid_up_to()]);
                    if good.contains("<FinalDraft") {
                        Err(FdxError::BadXml(xml::line_of(&good, good.len())))
                    } else {
                        Err(FdxError::NotFdx)
                    }
                }
            }
        }
    }
}

/// A paragraph on its way in, with where its text lies in the file's own count of characters.
struct Item {
    para: Paragraph,
    start: usize,
    chars: usize,
}

struct Reading<'a> {
    src: &'a str,
    next: u64,
    items: Vec<Item>,
    /// The whole text as the file counts it: one character between paragraphs (a guess, see `range_note`).
    whole: String,
    whole_chars: usize,
}

impl Reading<'_> {
    fn id(&mut self) -> Id {
        self.next += 1;
        Id(self.next - 1)
    }

    fn paragraph(&mut self, n: &Node, numbers: &mut Numbers) {
        let src = self.src;
        let kind = n.attr("Type").unwrap_or("");
        let mut element = TYPES.iter().find(|t| t.0 == kind).map_or(Element::General, |t| t.1);
        let runs = || n.kids.iter().filter(|k| k.name == "Text");
        let raw: String = runs().map(|r| run(r).text).collect();
        if element == Element::Action && raw.starts_with(ON_SCREEN) {
            element = Element::OnScreenText;
        }
        let (text, styles) = assemble(runs(), element).unwrap_or_default();
        let mut p = Paragraph::new(self.id(), element, text);
        p.styles = styles;

        let mut f = Foreign::default();
        if element == Element::General && kind != "General" {
            f.kind = Some(kind.to_string());
        }
        let mut info = SceneInfo::default();
        for (k, v) in &n.attrs {
            if k == "Type" {
                continue;
            }
            if k == "Number" && element == Element::SceneHeading && !v.trim().is_empty() {
                info.number = numbers.take(v);
            } else {
                f.attrs.push((k.clone(), v.clone()));
            }
        }
        if element == Element::SceneHeading
            && let Some(sp) = n.child("SceneProperties")
        {
            (info.label, info.color, info.summary) = scene_props(sp);
        }
        if info != SceneInfo::default() {
            p.scene = Some(Box::new(info));
        }

        // Keep the children as they are unless the paragraph can be rebuilt from the model alone.
        let plain = plain_runs(element, &p.text, &p.styles);
        let rebuildable = n.kids.len() == plain.len()
            && n.kids.iter().zip(&plain).all(|(k, (style, s))| {
                let styled = match k.attrs.as_slice() {
                    [] => style.is_empty(),
                    [(a, v)] => a == "Style" && v == style && !v.is_empty(),
                    _ => false,
                };
                k.name == "Text" && k.kids.is_empty() && &k.text == s && styled
            });
        if !rebuildable {
            for k in &n.kids {
                if k.name == "ScriptNote" {
                    let id = self.id();
                    let note = Note { text: note_text(k), color: paper(k.attr("Color")), ..Note::default() };
                    p.marks.push(Mark { id, start: 0, end: 0, kind: MarkKind::Note(note) });
                    let id = id.to_string();
                    let attrs = xml::pairs(&k.attrs).chain([("sa-mark", id.as_str())]);
                    f.children.push(xml::element("ScriptNote", attrs, k.inner(src)));
                } else {
                    f.children.push(k.raw(src).to_string());
                }
            }
        }
        if f != Foreign::default() {
            f.text = p.text.clone();
            p.foreign = Some(Box::new(f));
        }

        if !self.items.is_empty() {
            self.whole.push('\n');
            self.whole_chars += 1;
        }
        let chars = raw.chars().count();
        self.items.push(Item { para: p, start: self.whole_chars, chars });
        self.whole.push_str(&raw);
        self.whole_chars += chars;
    }

    fn content(&mut self, content: &Node, numbers: &mut Numbers) -> Vec<String> {
        let src = self.src;
        let mut waiting: Vec<String> = Vec::new();
        for n in &content.kids {
            if n.name != "Paragraph" {
                waiting.push(n.raw(src).to_string());
                continue;
            }
            let first = self.items.len();
            match n.child("DualDialogue").filter(|d| d.child("Paragraph").is_some()) {
                Some(dual) => {
                    let mut speaker = 0;
                    for inner in dual.kids.iter().filter(|k| k.name == "Paragraph") {
                        self.paragraph(inner, numbers);
                        let p = &mut self.items.last_mut().expect("just pushed").para;
                        if p.element == Element::Character {
                            p.dual = Some(if speaker == 0 { Dual::Left } else { Dual::Right });
                            speaker += 1;
                        }
                    }
                    // The General paragraph around them, with the speeches taken out.
                    let mut wrap = String::new();
                    for k in &n.kids {
                        if std::ptr::eq(k, dual) {
                            let rest: String =
                                k.kids.iter().filter(|c| c.name != "Paragraph").map(|c| c.raw(src)).collect();
                            wrap.push_str(&xml::element("DualDialogue", xml::pairs(&k.attrs), &rest));
                        } else {
                            wrap.push_str(k.raw(src));
                        }
                    }
                    let wrap = xml::element("Paragraph", xml::pairs(&n.attrs), &wrap);
                    add_child(&mut self.items[first].para, xml::element("sa-wrap", [], &wrap));
                }
                None => self.paragraph(n, numbers),
            }
            for raw in waiting.drain(..) {
                add_child(&mut self.items[first].para, xml::element("sa-before", [], &raw));
            }
        }
        if let Some(last) = self.items.last_mut() {
            for raw in waiting.drain(..) {
                add_child(&mut last.para, xml::element("sa-after", [], &raw));
            }
        }
        waiting
    }

    /// A note from the top-level `ScriptNotes`. GUESS (only Beat's importer shows this form): `Range="a,b"` counts
    /// characters from the start of the first paragraph, with one character for each paragraph break.
    fn range_note(&mut self, n: &Node) -> Option<(Id, usize)> {
        let (a, b) = n.attr("Range")?.split_once(',')?;
        let (a, b): (usize, usize) = (a.trim().parse().ok()?, b.trim().parse().ok()?);
        if a > b || b > self.whole_chars {
            return None;
        }
        let i = self.items.partition_point(|it| it.start <= a).checked_sub(1)?;
        let id = self.id();
        let it = &mut self.items[i];
        let prefix = it.chars.saturating_sub(it.para.text.chars().count());
        let byte = |at: usize| {
            let c = at.saturating_sub(it.start).saturating_sub(prefix);
            it.para.text.char_indices().nth(c).map_or(it.para.text.len(), |x| x.0)
        };
        let (start, end) = (byte(a), byte(b));
        let over = b.saturating_sub(it.start + it.chars);
        let note = Note { text: note_text(n), color: paper(n.attr("Color")), ..Note::default() };
        it.para.marks.push(Mark { id, start, end, kind: MarkKind::Note(note) });
        Some((id, over))
    }

    /// A kept top-level element, with a fingerprint added to everything inside that points into the text.
    fn stamp(&self, n: &Node, hashes: &[u64]) -> String {
        let mut inner = String::new();
        let mut at = n.inner.start;
        for k in &n.kids {
            inner.push_str(&self.src[at..k.span.start]);
            inner.push_str(&self.stamp(k, hashes));
            at = k.span.end;
        }
        let changed = inner != self.src[n.inner.start..at];
        inner.push_str(&self.src[at..n.inner.end]);
        match range_end(n) {
            Some(end) => {
                let h = prefix_of(hashes, end);
                xml::element(&n.name, xml::pairs(&n.attrs).chain([("sa-prefix", h.as_str())]), &inner)
            }
            None if changed => xml::element(&n.name, xml::pairs(&n.attrs), &inner),
            None => n.raw(self.src).to_string(),
        }
    }
}

fn add_child(p: &mut Paragraph, raw: String) {
    let text = p.text.clone();
    let f = p.foreign.get_or_insert_with(|| Box::new(Foreign { text, ..Foreign::default() }));
    f.children.push(raw);
}

/// Numbers that are the ones counting would give stay counted, so new scenes still number themselves. Anything else
/// ("12A", a gap) is fixed. In a file where only some headings are numbered, every number given is fixed.
struct Numbers {
    all: bool,
    count: u32,
}

impl Numbers {
    fn take(&mut self, v: &str) -> Option<String> {
        let plain = v.parse::<u32>().ok().filter(|n| n.to_string() == v);
        if self.all && plain.is_some() && plain == self.count.checked_add(1) {
            self.count += 1;
            return None;
        }
        if let Some(n) = plain {
            self.count = n;
        }
        Some(v.to_string())
    }
}

fn headings<'a>(n: &'a Node, out: &mut Vec<&'a Node>) {
    for k in &n.kids {
        if k.name == "Paragraph" && k.attr("Type") == Some("Scene Heading") {
            out.push(k);
        }
        if matches!(k.name.as_str(), "Paragraph" | "DualDialogue") {
            headings(k, out);
        }
    }
}

pub fn read(bytes: &[u8], uid: &str) -> Result<Project, FdxError> {
    let src = decode(bytes)?;
    let src = src.as_str();
    let root = xml::parse(src, Some("FinalDraft"))?;

    let mut side = Side::default();
    let mut heads = Vec::new();
    if let Some(c) = root.child("Content") {
        headings(c, &mut heads);
    }
    let numbered = !heads.is_empty() && heads.iter().all(|h| h.attr("Number").is_some_and(|v| !v.trim().is_empty()));
    side.settings.scene_numbers = numbered;
    let mut numbers = Numbers { all: numbered, count: 0 };

    let mut r = Reading { src, next: 1, items: Vec::new(), whole: String::new(), whole_chars: 0 };
    let content_at = root.kids.iter().position(|k| k.name == "Content");
    let loose = match content_at {
        Some(i) => r.content(&root.kids[i], &mut numbers),
        None => Vec::new(),
    };

    let hashes = prefix_hashes(&r.whole);
    let mut kept = String::new();
    for (i, k) in root.kids.iter().enumerate() {
        let xml = if Some(i) == content_at {
            xml::element("Content", xml::pairs(&k.attrs), &loose.concat())
        } else if k.name == "ScriptNotes" {
            let mut inner = String::new();
            for n in &k.kids {
                let found = if n.name == "ScriptNote" { r.range_note(n) } else { None };
                match found {
                    Some((id, over)) => {
                        let (id, over) = (id.to_string(), over.to_string());
                        let attrs = xml::pairs(&n.attrs).chain([("sa-mark", id.as_str()), ("sa-over", &over)]);
                        inner.push_str(&xml::element("ScriptNote", attrs, n.inner(src)));
                    }
                    None => inner.push_str(&r.stamp(n, &hashes)),
                }
                inner.push('\n');
            }
            xml::element("ScriptNotes", xml::pairs(&k.attrs), &inner)
        } else if k.name == "TitlePage" {
            side.title_page = title_page(&title_lines(k));
            k.raw(src).to_string()
        } else {
            if k.name == "PageLayout" || k.name == "PageSize" {
                let size = if k.name == "PageSize" { Some(k) } else { k.child("PageSize") };
                let height = size.and_then(|s| s.attr("Height")).and_then(|h| h.parse::<f32>().ok());
                if height.is_some_and(|h| (h - 11.0).abs() < 0.2) {
                    side.settings.paper = Paper::Letter;
                }
            }
            r.stamp(k, &hashes)
        };
        kept.push_str(&xml);
        kept.push('\n');
    }
    side.fdx = Some(xml::element("FinalDraft", xml::pairs(&root.attrs), &format!("\n{kept}")));

    let mut project = Project { uid: uid.to_string(), paras: Vec::new(), side: Arc::default(), next_id: r.next };
    project.paras = r.items.into_iter().map(|i| Arc::new(i.para)).collect();
    if project.paras.is_empty() {
        let p = project.para(Element::Action, "");
        project.paras.push(p);
    }
    project.side = Arc::new(side);
    Ok(project)
}
