//! Writing. The kept XML goes back in its old order; what the writer changed is built from the model. Which form of
//! ScriptNote Final Draft itself prefers is not known: a note keeps the form it came in, and a new one is written
//! inside its paragraph when it sits on the paragraph's start, else as a `Range` note.

use crate::FdxOptions;
use crate::shared::*;
use crate::xml::{self, Node};
use sa_model::{Dual, Element, Id, Mark, Note, Paper, PaperColor, Paragraph, Project, SceneInfo, TitlePage, scenes};
use std::collections::{HashMap, HashSet};

pub struct Output {
    pub xml: String,
    /// Places where data from the original file could not go back.
    pub lost: usize,
}

/// The paragraphs an export holds, each with its scene number.
pub fn chosen<'a>(p: &'a Project, o: &FdxOptions) -> Vec<(&'a Paragraph, Option<String>)> {
    let all = scenes(&p.paras);
    let mut out = Vec::with_capacity(p.paras.len());
    let first = all.first().map_or(p.paras.len(), |s| s.paras.start);
    if o.only.is_none() {
        out.extend(p.paras[..first].iter().map(|x| (&**x, None)));
    }
    let only: Option<HashSet<Id>> = o.only.as_ref().map(|v| v.iter().copied().collect());
    for s in all {
        if only.as_ref().is_some_and(|v| !v.contains(&s.id)) {
            continue;
        }
        for (i, x) in p.paras[s.paras.clone()].iter().enumerate() {
            out.push((&**x, (i == 0).then(|| s.number.clone())));
        }
    }
    out
}

/// A range note that has to go in the top-level `ScriptNotes`.
struct Placed {
    mark: Id,
    start: usize,
    end: usize,
    /// The paragraph's own end, for notes that ran on into the next one.
    para_end: usize,
    note: Note,
}

struct Writing<'a> {
    o: &'a FdxOptions,
    numbers_on: bool,
    started: bool,
    whole: String,
    whole_chars: usize,
    /// Note marks not yet written inside a paragraph, by mark id.
    ranged: Vec<Placed>,
    /// Marks that have a kept `ScriptNote` in the top-level list.
    top: HashSet<Id>,
    lost: usize,
}

/// A kept child, parsed again.
fn parsed(raw: &str) -> Option<Node> {
    xml::parse(raw, None).ok()
}

fn mark_of(n: &Node) -> Option<Id> {
    n.attr("sa-mark").and_then(|v| v.parse().ok()).map(Id)
}

fn without_ours(attrs: &[(String, String)]) -> impl Iterator<Item = (&str, &str)> {
    xml::pairs(attrs).filter(|a| !a.0.starts_with("sa-"))
}

/// A kept `ScriptNote` brought up to date with the writer's note.
fn note_xml(src: &str, n: &Node, note: &Note, color: bool, range: Option<&str>) -> String {
    let mut attrs: Vec<(String, String)> = without_ours(&n.attrs).map(|a| (a.0.to_string(), a.1.to_string())).collect();
    if color && paper(n.attr("Color")) != note.color {
        set(&mut attrs, "Color", Some(hex(note.color)));
    }
    if let Some(r) = range {
        set(&mut attrs, "Range", Some(r.to_string()));
    }
    let inner = if note_text(n) == note.text { n.inner(src).to_string() } else { lines_xml(&note.text) };
    xml::element("ScriptNote", xml::pairs(&attrs), &inner)
}

fn set(attrs: &mut Vec<(String, String)>, name: &str, value: Option<String>) {
    match value {
        None => attrs.retain(|a| a.0 != name),
        Some(v) => match attrs.iter_mut().find(|a| a.0 == name) {
            Some(a) => a.1 = v,
            None => attrs.push((name.to_string(), v)),
        },
    }
}

fn new_note(note: &Note, range: Option<&str>) -> String {
    let color = hex(note.color);
    let mut attrs = vec![("Color", color.as_str())];
    if let Some(r) = range {
        attrs.push(("Range", r));
    }
    xml::element("ScriptNote", attrs, &lines_xml(&note.text))
}

impl Writing<'_> {
    fn scene_xml(&self, info: Option<&SceneInfo>, kept: Option<(&str, &Node)>) -> Option<String> {
        let none = SceneInfo::default();
        let info = info.unwrap_or(&none);
        let Some((src, n)) = kept else {
            let color = (self.o.scene_colors && info.color != PaperColor::White).then(|| hex(info.color));
            let mut attrs: Vec<(&str, &str)> = Vec::new();
            if let Some(c) = &color {
                attrs.push(("Color", c));
            }
            if !info.label.is_empty() {
                attrs.push(("Title", &info.label));
            }
            let inner = if info.summary.is_empty() {
                String::new()
            } else {
                xml::element("Summary", [], &lines_xml(&info.summary))
            };
            return (!attrs.is_empty() || !inner.is_empty()).then(|| xml::element("SceneProperties", attrs, &inner));
        };
        let (label, color, summary) = scene_props(n);
        let mut attrs = n.attrs.clone();
        if !self.o.scene_colors {
            set(&mut attrs, "Color", None);
        } else if color != info.color {
            set(&mut attrs, "Color", Some(hex(info.color)));
        }
        if label != info.label {
            set(&mut attrs, "Title", (!info.label.is_empty()).then(|| info.label.clone()));
        }
        let mut inner = n.inner(src).to_string();
        if summary != info.summary {
            set(&mut attrs, "Summary", None);
            inner =
                n.kids.iter().filter(|k| k.name != "Summary" && k.name != "Paragraph").map(|k| k.raw(src)).collect();
            if !info.summary.is_empty() {
                inner.push_str(&xml::element("Summary", [], &lines_xml(&info.summary)));
            }
        }
        Some(xml::element("SceneProperties", xml::pairs(&attrs), &inner))
    }

    fn paragraph(&mut self, p: &Paragraph, number: Option<&str>, out: &mut String) {
        let f = p.foreign.as_deref();
        let kept: Vec<(&str, Node)> = f
            .map(|f| f.children.iter().filter_map(|c| parsed(c).map(|n| (c.as_str(), n))).collect())
            .unwrap_or_default();
        let inside = |name: &'static str| kept.iter().filter(move |k| k.1.name == name);
        for (src, n) in inside("sa-before") {
            out.push_str("    ");
            out.push_str(n.inner(src));
            out.push('\n');
        }

        let mut kind = TYPES.iter().find(|t| t.1 == p.element).map_or("Action", |t| t.0);
        if p.element == Element::General
            && let Some(k) = f.and_then(|f| f.kind.as_deref())
        {
            kind = k;
        }
        let mut attrs: Vec<(&str, &str)> = Vec::new();
        if !kind.is_empty() {
            attrs.push(("Type", kind));
        }
        let fixed = p.scene.as_ref().and_then(|s| s.number.as_deref()).filter(|s| !s.trim().is_empty());
        if let Some(n) = number.filter(|_| self.numbers_on || fixed.is_some()) {
            attrs.push(("Number", n));
        }
        for a in f.map(|f| f.attrs.as_slice()).unwrap_or_default() {
            if !attrs.iter().any(|b| b.0 == a.0) {
                attrs.push((&a.0, &a.1));
            }
        }
        out.push_str("    ");
        xml::open_tag("Paragraph", attrs, out);
        out.push('>');

        // The file's own runs are used only while they still say exactly this.
        let runs = || inside("Text");
        let has_runs = runs().next().is_some();
        let same =
            has_runs && assemble(runs().map(|k| &k.1), p.element).is_some_and(|(t, s)| t == p.text && s == p.styles);
        if has_runs && !same && runs().any(|k| !k.1.kids.is_empty() || k.1.attrs.iter().any(|a| a.0 != "Style")) {
            self.lost += 1;
        }
        let mut said = String::new();
        let mut text_xml = String::new();
        if same {
            for (src, n) in runs() {
                said.push_str(&run(n).text);
                text_xml.push_str(src);
            }
        } else {
            for (style, s) in plain_runs(p.element, &p.text, &p.styles) {
                said.push_str(&s.replace(['\r', '\n', '\u{2028}'], " "));
                run_xml(&style, &s, &mut text_xml);
            }
        }

        // Every paragraph after the first counts one break, empty ones too.
        if std::mem::replace(&mut self.started, true) {
            self.whole.push('\n');
            self.whole_chars += 1;
        }
        let start = self.whole_chars;
        let said_chars = said.chars().count();
        self.whole.push_str(&said);
        self.whole_chars += said_chars;

        // Notes: kept inline ones are updated where they stand, the rest are new or belong to the top-level list.
        let mut notes: HashMap<Id, (&Mark, &Note)> =
            if self.o.notes { p.notes().map(|(m, n)| (m.id, (m, n))).collect() } else { HashMap::new() };
        let mut inline: HashMap<Id, String> = HashMap::new();
        for (src, n) in inside("ScriptNote") {
            if let Some(id) = mark_of(n)
                && let Some((_, note)) = notes.remove(&id)
            {
                inline.insert(id, note_xml(src, n, note, true, None));
            }
        }
        let prefix = said_chars.saturating_sub(p.text.chars().count());
        let chars_to = |b: usize| p.text.get(..b).unwrap_or(&p.text).chars().count();
        let mut fresh = String::new();
        for (m, note) in p.notes().filter(|(m, _)| notes.contains_key(&m.id)) {
            if m.start == 0 && m.end == 0 && !self.top.contains(&m.id) {
                fresh.push_str(&new_note(note, None));
            } else {
                // A note from the very start of the text also covers an On-Screen Text prefix.
                let at = |b: usize| start + if b == 0 { 0 } else { prefix + chars_to(b) };
                self.ranged.push(Placed {
                    mark: m.id,
                    start: at(m.start),
                    end: at(m.end),
                    para_end: start + said_chars,
                    note: note.clone(),
                });
            }
        }

        let has_props = inside("SceneProperties").next().is_some();
        let heading = p.element == Element::SceneHeading;
        if heading
            && !has_props
            && let Some(s) = self.scene_xml(p.scene.as_deref(), None)
        {
            out.push_str(&s);
        }
        out.push_str(&fresh);
        let mut wrote_text = false;
        for (src, n) in &kept {
            match n.name.as_str() {
                "Text" => {
                    if !wrote_text {
                        out.push_str(&text_xml);
                        wrote_text = true;
                    }
                }
                "ScriptNote" => {
                    if let Some(x) = mark_of(n).and_then(|id| inline.remove(&id)) {
                        out.push_str(&x);
                    }
                }
                "SceneProperties" if heading => {
                    if let Some(x) = self.scene_xml(p.scene.as_deref(), Some((src, n))) {
                        out.push_str(&x);
                    }
                }
                "sa-wrap" | "sa-before" | "sa-after" => {}
                _ => out.push_str(src),
            }
        }
        if !wrote_text {
            out.push_str(&text_xml);
        }
        out.push_str("</Paragraph>\n");
        for (src, n) in inside("sa-after") {
            out.push_str("    ");
            out.push_str(n.inner(src));
            out.push('\n');
        }
    }

    fn content(&mut self, list: &[(&Paragraph, Option<String>)]) -> String {
        let speech = |mut i: usize| {
            i += 1;
            while list.get(i).is_some_and(|x| x.0.element.is_speech() && x.0.element != Element::Character) {
                i += 1;
            }
            i
        };
        let speaker = |i: usize, side: Dual| {
            list.get(i).is_some_and(|x| x.0.element == Element::Character && x.0.dual == Some(side))
        };
        let mut out = String::new();
        let mut i = 0;
        while i < list.len() {
            let wrap = list[i].0.foreign.as_ref().and_then(|f| {
                f.children.iter().filter_map(|c| parsed(c).map(|n| (c, n))).find(|k| k.1.name == "sa-wrap")
            });
            if speaker(i, Dual::Left) {
                let mut end = speech(i);
                let paired = speaker(end, Dual::Right);
                if paired {
                    end = speech(end);
                }
                if paired || wrap.is_some() {
                    self.dual(&list[i..end], wrap.as_ref().map(|(s, n)| (s.as_str(), n)), &mut out);
                    i = end;
                    continue;
                }
            }
            self.paragraph(list[i].0, list[i].1.as_deref(), &mut out);
            i += 1;
        }
        out
    }

    fn dual(&mut self, list: &[(&Paragraph, Option<String>)], wrap: Option<(&str, &Node)>, out: &mut String) {
        let mut speeches = String::new();
        for (p, number) in list {
            self.paragraph(p, number.as_deref(), &mut speeches);
        }
        // Unknown XML that stood before the pair stays outside it.
        for c in list[0].0.foreign.iter().flat_map(|f| &f.children) {
            if let Some(n) = parsed(c).filter(|n| n.name == "sa-before") {
                let line = format!("    {}\n", n.inner(c));
                if let Some(rest) = speeches.strip_prefix(&line) {
                    out.push_str(&line);
                    speeches = rest.to_string();
                }
            }
        }
        let speeches = format!("\n{speeches}    ");
        match wrap.and_then(|(src, n)| n.child("Paragraph").map(|p| (src, p))) {
            Some((src, para)) => {
                let mut inner = String::new();
                for k in &para.kids {
                    if k.name == "DualDialogue" {
                        let all = format!("{}{speeches}", k.inner(src));
                        inner.push_str(&xml::element("DualDialogue", xml::pairs(&k.attrs), &all));
                    } else {
                        inner.push_str(k.raw(src));
                    }
                }
                out.push_str("    ");
                out.push_str(&xml::element("Paragraph", xml::pairs(&para.attrs), &inner));
                out.push('\n');
            }
            None => {
                let dual = xml::element("DualDialogue", [], &speeches);
                out.push_str("    ");
                out.push_str(&xml::element("Paragraph", [("Type", "General")], &dual));
                out.push('\n');
            }
        }
    }

    /// A kept top-level element without the pointers whose text has changed.
    fn checked(&mut self, src: &str, n: &Node, hashes: &[u64]) -> Option<String> {
        if let Some(h) = n.attr("sa-prefix")
            && prefix_of(hashes, range_end(n).unwrap_or(usize::MAX)) != h
        {
            self.lost += 1;
            return None;
        }
        let mut inner = String::new();
        let mut at = n.inner.start;
        for k in &n.kids {
            inner.push_str(&src[at..k.span.start]);
            if let Some(x) = self.checked(src, k, hashes) {
                inner.push_str(&x);
            }
            at = k.span.end;
        }
        inner.push_str(&src[at..n.inner.end]);
        if inner == n.inner(src) && n.attr("sa-prefix").is_none() {
            return Some(n.raw(src).to_string());
        }
        Some(xml::element(&n.name, without_ours(&n.attrs), &inner))
    }

    /// The top-level note list: the kept one brought up to date, then the new ones.
    fn script_notes(&mut self, kept: Option<(&str, &Node)>, hashes: &[u64]) -> Option<String> {
        if !self.o.notes {
            return None;
        }
        let mut placed: Vec<Placed> = std::mem::take(&mut self.ranged);
        let mut inner = String::new();
        if let Some((src, list)) = kept {
            for n in &list.kids {
                let xml = match mark_of(n) {
                    Some(id) => placed.iter().position(|x| x.mark == id).map(|i| {
                        let x = placed.remove(i);
                        let over: usize = n.attr("sa-over").and_then(|v| v.parse().ok()).unwrap_or(0);
                        let end = if over > 0 && x.end == x.para_end { x.end + over } else { x.end };
                        note_xml(src, n, &x.note, true, Some(&format!("{},{end}", x.start)))
                    }),
                    None => self.checked(src, n, hashes),
                };
                if let Some(xml) = xml {
                    inner.push_str("    ");
                    inner.push_str(&xml);
                    inner.push('\n');
                }
            }
        }
        for x in placed {
            inner.push_str("    ");
            inner.push_str(&new_note(&x.note, Some(&format!("{},{}", x.start, x.end))));
            inner.push('\n');
        }
        if inner.is_empty() {
            return kept.map(|(_, n)| xml::element("ScriptNotes", xml::pairs(&n.attrs), ""));
        }
        let attrs = kept.map(|(_, n)| n.attrs.as_slice()).unwrap_or_default();
        Some(xml::element("ScriptNotes", xml::pairs(attrs), &format!("\n{inner}  ")))
    }

    fn title_page(&mut self, form: &TitlePage, kept: Option<(&str, &Node)>) -> Option<String> {
        if !self.o.title_page {
            return None;
        }
        let mut rest = String::new();
        if let Some((src, n)) = kept {
            let lines = title_lines(n);
            if title_page(&lines) == *form {
                return Some(n.raw(src).to_string());
            }
            // The form changed: the page is laid out again, and extra lines of the old one cannot stay.
            let old = title_page(&lines);
            let fields = [&old.title, &old.writer, &old.draft, &old.date, &old.phone, &old.episode];
            if lines.iter().any(|l| {
                !fields.iter().any(|f| !f.is_empty() && l.ends_with(f.as_str()))
                    && !l.to_lowercase().ends_with("by")
                    && !l.to_lowercase().ends_with("oleh")
            }) {
                self.lost += 1;
            }
            rest = n.kids.iter().filter(|k| k.name != "Content").map(|k| k.raw(src)).collect();
        } else if form.is_empty() {
            return None;
        }
        let mut content = String::new();
        let mut line = |align: &str, s: &str| {
            let mut t = String::new();
            run_xml("", s, &mut t);
            content.push_str(&xml::element("Paragraph", [("Alignment", align)], &t));
        };
        for _ in 0..12 {
            line("Center", "");
        }
        line("Center", &form.title);
        if !form.episode.is_empty() {
            line("Center", &form.episode);
        }
        if !form.writer.is_empty() {
            line("Center", "");
            line("Center", "Written by");
            line("Center", &form.writer);
        }
        line("Left", "");
        for s in [&form.draft, &form.date, &form.phone] {
            if !s.is_empty() {
                line("Left", s);
            }
        }
        let content = xml::element("Content", [], &content);
        Some(xml::element("TitlePage", [], &format!("{content}{rest}")))
    }
}

/// Courier on US Letter or A4, with the usual margins in inches.
fn defaults(paper: Paper) -> String {
    let (width, height) = match paper {
        Paper::A4 => ("8.27", "11.69"),
        Paper::Letter => ("8.50", "11.00"),
    };
    let right: f32 = width.parse::<f32>().unwrap_or(8.5) - 1.0;
    let mut out = String::new();
    // Type, left, right, space before, alignment, capitals, what Return starts.
    for (kind, left, end, space, align, style, next) in [
        ("General", 1.5, right, 0, "Left", "", "General"),
        ("Scene Heading", 1.5, right, 24, "Left", "AllCaps", "Action"),
        ("Action", 1.5, right, 12, "Left", "", "Action"),
        ("Character", 3.5, right - 0.25, 12, "Left", "AllCaps", "Dialogue"),
        ("Parenthetical", 3.0, 5.5, 0, "Left", "", "Dialogue"),
        ("Dialogue", 2.5, 6.0, 0, "Left", "", "Action"),
        ("Transition", 5.5, right - 0.4, 12, "Right", "AllCaps", "Scene Heading"),
        ("Shot", 1.5, right, 24, "Left", "AllCaps", "Action"),
    ] {
        out.push_str(&format!(
            "  <ElementSettings Type=\"{kind}\">\n    <FontSpec AdornmentStyle=\"0\" Background=\"#FFFFFFFFFFFF\" \
             Color=\"#000000000000\" Font=\"Courier Final Draft\" RevisionID=\"0\" Size=\"12\" Style=\"{style}\"/>\n    \
             <ParagraphSpec Alignment=\"{align}\" FirstIndent=\"0.00\" Leading=\"Regular\" LeftIndent=\"{left:.2}\" \
             RightIndent=\"{end:.2}\" SpaceBefore=\"{space}\" Spacing=\"1\" StartsNewPage=\"No\"/>\n    \
             <Behavior PaginateAs=\"{kind}\" ReturnKey=\"{next}\"/>\n  </ElementSettings>\n"
        ));
    }
    out.push_str(&format!(
        "  <PageLayout BackgroundColor=\"#FFFFFFFFFFFF\" BottomMargin=\"72\" BreakDialogueAndActionAtSentences=\"Yes\" \
         DocumentLeading=\"Normal\" FooterMargin=\"36\" HeaderMargin=\"36\" TopMargin=\"72\">\n    \
         <PageSize Height=\"{height}\" Width=\"{width}\"/>\n  </PageLayout>\n"
    ));
    out
}

pub fn write(p: &Project, o: &FdxOptions) -> Output {
    let kept = p.side.fdx.as_deref().and_then(|src| parsed(src).map(|n| (src, n)));
    let kept = kept.as_ref().map(|(s, n)| (*s, n));
    let child = |name: &str| kept.and_then(|(src, n)| n.child(name).map(|c| (src, c)));
    let notes_list = child("ScriptNotes");
    let top = notes_list.map(|(_, n)| n.kids.iter().filter_map(mark_of).collect()).unwrap_or_default();
    let mut w = Writing {
        o,
        numbers_on: p.side.settings.scene_numbers,
        started: false,
        whole: String::new(),
        whole_chars: 0,
        ranged: Vec::new(),
        top,
        lost: 0,
    };
    let body = w.content(&chosen(p, o));
    let hashes = prefix_hashes(&w.whole);
    let content = |attrs: &[(String, String)], loose: &str| {
        let inner = format!("\n{body}{loose}  ");
        xml::element("Content", xml::pairs(attrs), &inner)
    };
    let title = w.title_page(&p.side.title_page, child("TitlePage"));
    let notes = w.script_notes(notes_list, &hashes);

    let mut out = String::from("<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"no\" ?>\n");
    let mut push = |x: &str| {
        out.push_str("  ");
        out.push_str(x);
        out.push('\n');
    };
    let mut top_xml: Vec<String> = Vec::new();
    match kept {
        Some((src, root)) => {
            if root.child("Content").is_none() {
                top_xml.push(content(&[], ""));
            }
            for k in &root.kids {
                match k.name.as_str() {
                    "Content" => {
                        top_xml.push(content(&k.attrs, k.inner(src)));
                        if child("TitlePage").is_none() {
                            top_xml.extend(title.clone());
                        }
                        if notes_list.is_none() {
                            top_xml.extend(notes.clone());
                        }
                    }
                    "TitlePage" => top_xml.extend(title.clone()),
                    "ScriptNotes" => top_xml.extend(notes.clone()),
                    _ => top_xml.extend(w.checked(src, k, &hashes)),
                }
            }
            for x in &top_xml {
                push(x);
            }
        }
        None => {
            push(&content(&[], ""));
            title.iter().chain(&notes).for_each(|x| push(x));
            out.push_str(&defaults(p.side.settings.paper));
        }
    }
    let attrs: Vec<(&str, &str)> = match kept {
        Some((_, root)) => xml::pairs(&root.attrs).collect(),
        None => vec![("DocumentType", "Script"), ("Template", "No"), ("Version", "5")],
    };
    let mut head = String::new();
    xml::open_tag("FinalDraft", attrs, &mut head);
    head.push_str(">\n");
    let at = out.find('\n').map_or(0, |i| i + 1);
    out.insert_str(at, &head);
    out.push_str("</FinalDraft>\n");
    Output { xml: out, lost: w.lost }
}
