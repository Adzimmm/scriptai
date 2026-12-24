//! Word files: the paragraphs of the body with their indent and style name.

use crate::shape::all_caps;
use crate::{Import, RawLine, SourceKind, TextError, guess, import};
use quick_xml::events::{BytesStart, Event};
use sa_model::Element;
use std::collections::HashMap;
use std::io::{Cursor, Read};

/// Largest file and largest XML part read: far more than any script, small enough to stop a zip bomb.
const MAX_FILE: usize = 50 << 20;
const MAX_PART: u64 = 30 << 20;

#[derive(Default, Clone)]
struct Style {
    name: String,
    based: String,
    left: Option<i32>,
    centre: Option<bool>,
}

fn part(zip: &mut zip::ZipArchive<Cursor<&[u8]>>, name: &str) -> Result<String, TextError> {
    let f = zip.by_name(name).map_err(|_| TextError::Unreadable)?;
    let mut out = String::new();
    f.take(MAX_PART + 1).read_to_string(&mut out).map_err(|_| TextError::Unreadable)?;
    if out.len() as u64 > MAX_PART {
        return Err(TextError::Unreadable);
    }
    Ok(out)
}

fn attr(e: &BytesStart, name: &str) -> Option<String> {
    e.attributes().flatten().find(|a| a.key.local_name().as_ref() == name).map(|a| {
        let raw = a.value.into_owned();
        quick_xml::escape::unescape(&raw).map(|c| c.into_owned()).unwrap_or(raw)
    })
}

fn twips(e: &BytesStart, names: &[&str]) -> Option<i32> {
    names.iter().find_map(|n| attr(e, n)).and_then(|v| v.parse().ok())
}

fn styles(xml: &str) -> HashMap<String, Style> {
    let mut out = HashMap::new();
    let mut r = quick_xml::Reader::from_str(xml);
    let mut now: Option<(String, Style)> = None;
    loop {
        match r.read_event() {
            Ok(Event::Start(e) | Event::Empty(e)) => match (e.local_name().as_ref(), &mut now) {
                ("style", _) => now = Some((attr(&e, "styleId").unwrap_or_default(), Style::default())),
                ("name", Some(s)) => s.1.name = attr(&e, "val").unwrap_or_default(),
                ("basedOn", Some(s)) => s.1.based = attr(&e, "val").unwrap_or_default(),
                ("ind", Some(s)) => s.1.left = twips(&e, &["left", "start"]),
                ("jc", Some(s)) => s.1.centre = Some(attr(&e, "val").as_deref() == Some("center")),
                _ => {}
            },
            Ok(Event::End(e)) if e.local_name().as_ref() == "style" => out.extend(now.take()),
            Ok(Event::Eof) | Err(_) => return out,
            _ => {}
        }
    }
}

/// The Element a style's name asks for.
fn element(name: &str) -> Option<Element> {
    let key: String = name.chars().filter(char::is_ascii_alphabetic).collect::<String>().to_ascii_lowercase();
    Some(match key.as_str() {
        "sceneheading" | "scene" | "slugline" | "sceneheader" => Element::SceneHeading,
        "action" | "scenedescription" => Element::Action,
        "character" | "charactername" | "charactercue" => Element::Character,
        "parenthetical" | "parentheticals" => Element::Parenthetical,
        "dialogue" | "dialog" => Element::Dialogue,
        "transition" => Element::Transition,
        "shot" => Element::Shot,
        "onscreentext" => Element::OnScreenText,
        _ => return None,
    })
}

#[derive(Default)]
struct Para {
    text: String,
    style: String,
    left: Option<i32>,
    first: i32,
    centre: Option<bool>,
}

pub fn import_docx(bytes: &[u8]) -> Result<Import, TextError> {
    if bytes.len() > MAX_FILE {
        return Err(TextError::Unreadable);
    }
    let mut zip = zip::ZipArchive::new(Cursor::new(bytes)).map_err(|_| TextError::Unreadable)?;
    let body = part(&mut zip, "word/document.xml")?;
    let styles = part(&mut zip, "word/styles.xml").map(|s| styles(&s)).unwrap_or_default();

    let mut paras: Vec<Para> = Vec::new();
    let mut p: Option<Para> = None;
    let mut margin = 1440;
    let (mut in_text, mut in_props, mut skip) = (false, false, 0u32);
    let mut r = quick_xml::Reader::from_str(&body);
    loop {
        let ev = r.read_event().map_err(|_| TextError::Unreadable)?;
        match &ev {
            Event::Start(e) | Event::Empty(e) => {
                let open = matches!(ev, Event::Start(_));
                match (e.local_name().as_ref(), &mut p) {
                    // the same text box again, for old programs
                    ("Fallback", _) if open => skip += 1,
                    ("p", _) if skip == 0 => {
                        paras.extend(p.take());
                        p = Some(Para::default());
                        if !open {
                            paras.extend(p.take());
                        }
                    }
                    ("pPr", _) if open => in_props = true,
                    ("pStyle", Some(p)) if in_props => p.style = attr(e, "val").unwrap_or_default(),
                    ("jc", Some(p)) if in_props => p.centre = Some(attr(e, "val").as_deref() == Some("center")),
                    ("ind", Some(p)) if in_props => {
                        p.left = twips(e, &["left", "start"]);
                        p.first = twips(e, &["firstLine"]).unwrap_or(0) - twips(e, &["hanging"]).unwrap_or(0);
                    }
                    ("pgMar", _) => margin = twips(e, &["left", "start"]).unwrap_or(margin),
                    ("t", _) if open => in_text = true,
                    ("tab", Some(p)) if !in_props && skip == 0 => p.text.push('\t'),
                    ("br" | "cr", Some(p)) if skip == 0 => p.text.push('\n'),
                    ("noBreakHyphen", Some(p)) if skip == 0 => p.text.push('-'),
                    _ => {}
                }
            }
            Event::End(e) => match e.local_name().as_ref() {
                "Fallback" => skip = skip.saturating_sub(1),
                "p" if skip == 0 => paras.extend(p.take()),
                "pPr" => in_props = false,
                "t" => in_text = false,
                _ => {}
            },
            Event::Text(t) if in_text && skip == 0 => {
                if let Some(p) = &mut p {
                    p.text.push_str(t);
                }
            }
            Event::GeneralRef(g) if in_text && skip == 0 => {
                let name: &str = g;
                if let Some(p) = &mut p {
                    match g.resolve_char_ref().ok().flatten() {
                        Some(c) => p.text.push(c),
                        None => p.text.push_str(quick_xml::escape::resolve_predefined_entity(name).unwrap_or("")),
                    }
                }
            }
            Event::Eof => break,
            _ => {}
        }
        if paras.len() > 100_000 {
            return Err(TextError::Unreadable);
        }
    }

    let mut lines: Vec<(RawLine, Option<Element>)> = Vec::new();
    let mut gap = 0u16;
    for p in paras {
        let (mut left, mut centre, mut forced) = (p.left, p.centre, None);
        let mut id = p.style.as_str();
        // a style takes what it does not say from the one it is based on
        for _ in 0..8 {
            let s = styles.get(id);
            forced = forced.or_else(|| element(s.map_or(id, |s| &s.name)));
            let Some(s) = s else { break };
            left = left.or(s.left);
            centre = centre.or(s.centre);
            id = &s.based;
        }
        if p.text.trim().is_empty() {
            gap = gap.saturating_add(1);
            continue;
        }
        // a line break in the middle of a sentence is only wrapping
        let mut pieces: Vec<String> = Vec::new();
        for piece in p.text.split('\n') {
            let lower = piece.trim_start().starts_with(char::is_lowercase);
            match pieces.last_mut() {
                Some(last)
                    if lower && !last.trim_end().ends_with(['.', '!', '?', ':', ')', '…']) && !all_caps(last) =>
                {
                    last.truncate(last.trim_end().len());
                    last.push(' ');
                    last.push_str(piece.trim_start());
                }
                _ => pieces.push(piece.to_owned()),
            }
        }
        for piece in &pieces {
            let text = piece.trim();
            if text.is_empty() {
                continue;
            }
            let white = piece.chars().take_while(|c| c.is_whitespace());
            let typed: f32 = white.map(|c| if c == '\t' { 0.5 } else { 0.1 }).sum();
            let mut indent = (margin + left.unwrap_or(0) + p.first) as f32 / 1440.0 + typed;
            if centre == Some(true) {
                indent = margin as f32 / 1440.0 + (6.0 - text.chars().count() as f32 * 0.1).max(0.0) / 2.0;
            }
            let raw = RawLine {
                text: sa_model::join_accents(text).into_owned(),
                indent: Some(indent),
                gap: std::mem::take(&mut gap),
                page: 0,
            };
            lines.push((raw, forced));
        }
    }
    let mut title_page = Default::default();
    if lines.iter().all(|l| l.1.is_none()) {
        // Word keeps no pages: a title page is what stands before the first heading
        let first = lines.iter().position(|l| crate::shape::is_heading(&l.0.text)).unwrap_or(0);
        let mut raw: Vec<RawLine> = lines.iter().map(|l| l.0.clone()).collect();
        raw.iter_mut().enumerate().for_each(|(i, l)| l.page = if i < first { 1 } else { 2 });
        let before = raw.len();
        title_page = import::take_title(&mut raw, false);
        lines.drain(..before - raw.len());
    }
    let lines = guess::run(lines);
    Ok(Import { name: String::new(), kind: SourceKind::Word, pages: 0, title_page, lines })
}
