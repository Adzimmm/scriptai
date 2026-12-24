//! A small tree over the source string, so that anything we do not understand can be copied out byte for byte.

use crate::FdxError;
use quick_xml::events::{BytesStart, Event};
use quick_xml::{Reader, XmlVersion};
use std::fmt::Write as _;
use std::ops::Range;

/// Real scripts nest five or six deep and have tens of thousands of elements.
const MAX_DEPTH: usize = 64;
const MAX_NODES: usize = 1_000_000;
const MAX_ATTRS: usize = 256;

#[derive(Debug, Default)]
pub struct Node {
    pub name: String,
    pub attrs: Vec<(String, String)>,
    pub kids: Vec<Node>,
    /// The character data directly inside, entities resolved.
    pub text: String,
    pub span: Range<usize>,
    pub inner: Range<usize>,
}

impl Node {
    pub fn attr(&self, name: &str) -> Option<&str> {
        self.attrs.iter().find(|a| a.0 == name).map(|a| a.1.as_str())
    }
    pub fn child(&self, name: &str) -> Option<&Node> {
        self.kids.iter().find(|k| k.name == name)
    }
    pub fn raw<'a>(&self, src: &'a str) -> &'a str {
        &src[self.span.clone()]
    }
    pub fn inner<'a>(&self, src: &'a str) -> &'a str {
        &src[self.inner.clone()]
    }
}

/// XML 1.0 cannot hold these at all.
pub fn legal(c: char) -> bool {
    matches!(c, '\t' | '\n' | '\r' | ' '..='\u{FFFD}' | '\u{10000}'..)
}

pub fn line_of(src: &str, at: usize) -> usize {
    src.as_bytes()[..at.min(src.len())].iter().filter(|b| **b == b'\n').count() + 1
}

/// Parse one document. A file whose first element is not `root` is not ours; anything broken after it is bad XML.
pub fn parse(src: &str, root: Option<&str>) -> Result<Node, FdxError> {
    let mut reader = Reader::from_str(src);
    let mut stack: Vec<Node> = Vec::new();
    let mut done: Option<Node> = None;
    let mut nodes = 0usize;
    let mut seen_root = false;
    if let Some((at, _)) = src.char_indices().find(|(_, c)| !legal(*c)) {
        return Err(match root {
            Some(r) if !src[..at].contains(r) => FdxError::NotFdx,
            _ => FdxError::BadXml(line_of(src, at)),
        });
    }
    loop {
        let before = reader.buffer_position() as usize;
        let bad = |seen: bool, at: usize| if seen { FdxError::BadXml(line_of(src, at)) } else { FdxError::NotFdx };
        let event = match reader.read_event() {
            Ok(e) => e,
            Err(_) => return Err(bad(seen_root || root.is_none(), reader.error_position() as usize)),
        };
        let after = reader.buffer_position() as usize;
        let known = seen_root || root.is_none();
        let fail = || bad(known, before);
        match event {
            Event::Start(ref s) | Event::Empty(ref s) => {
                let node = open(s, before..after).ok_or_else(fail)?;
                nodes += 1;
                if stack.is_empty() {
                    if root.is_some_and(|r| r != node.name) {
                        return Err(FdxError::NotFdx);
                    }
                    if done.is_some() {
                        return Err(fail());
                    }
                    seen_root = true;
                }
                if stack.len() >= MAX_DEPTH || nodes > MAX_NODES {
                    return Err(fail());
                }
                if matches!(event, Event::Start(_)) {
                    stack.push(node);
                } else {
                    close(node, &mut stack, &mut done);
                }
            }
            Event::End(_) => {
                let mut node = stack.pop().ok_or_else(fail)?;
                node.inner.end = before;
                node.span.end = after;
                close(node, &mut stack, &mut done);
            }
            Event::Text(t) => {
                let t = t.xml_content(XmlVersion::Implicit1_0);
                match stack.last_mut() {
                    Some(n) => n.text.push_str(&t),
                    None if t.trim().is_empty() => {}
                    None => return Err(fail()),
                }
            }
            Event::CData(t) => {
                let t = t.xml_content(XmlVersion::Implicit1_0);
                stack.last_mut().ok_or_else(fail)?.text.push_str(&t);
            }
            Event::GeneralRef(r) => {
                // Only the five built-in entities and character numbers: a file cannot define its own.
                let c = if r.starts_with('#') {
                    r.resolve_char_ref().ok().flatten()
                } else {
                    match &*r.into_inner() {
                        "amp" => Some('&'),
                        "lt" => Some('<'),
                        "gt" => Some('>'),
                        "quot" => Some('"'),
                        "apos" => Some('\''),
                        _ => None,
                    }
                };
                let c = c.filter(|c| legal(*c)).ok_or_else(fail)?;
                stack.last_mut().ok_or_else(fail)?.text.push(c);
            }
            Event::Eof => break,
            _ => {}
        }
    }
    match done {
        Some(d) if stack.is_empty() => Ok(d),
        _ if seen_root || root.is_none() => Err(FdxError::BadXml(line_of(src, src.len()))),
        _ => Err(FdxError::NotFdx),
    }
}

fn open(s: &BytesStart, span: Range<usize>) -> Option<Node> {
    let mut attrs = Vec::new();
    for a in s.attributes() {
        let a = a.ok()?;
        if attrs.len() >= MAX_ATTRS || a.value.contains('<') {
            return None;
        }
        let v = a.normalized_value(XmlVersion::Implicit1_0).ok()?;
        if !v.chars().all(legal) {
            return None;
        }
        attrs.push((a.key.into_inner().to_string(), v.into_owned()));
    }
    let name = s.name().into_inner().to_string();
    if name.is_empty() {
        return None;
    }
    let inner = span.end..span.end;
    Some(Node { name, attrs, span, inner, ..Node::default() })
}

fn close(node: Node, stack: &mut [Node], done: &mut Option<Node>) {
    match stack.last_mut() {
        Some(parent) => parent.kids.push(node),
        None => *done = Some(node),
    }
}

pub fn escape_text(s: &str, out: &mut String) {
    for c in s.chars().filter(|c| legal(*c)) {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '\r' => out.push_str("&#13;"),
            c => out.push(c),
        }
    }
}

/// `<name a="…"` without the closing bracket.
pub fn open_tag<'a>(name: &str, attrs: impl IntoIterator<Item = (&'a str, &'a str)>, out: &mut String) {
    let _ = write!(out, "<{name}");
    for (k, v) in attrs {
        let _ = write!(out, " {k}=\"");
        for c in v.chars().filter(|c| legal(*c)) {
            match c {
                '&' => out.push_str("&amp;"),
                '<' => out.push_str("&lt;"),
                '>' => out.push_str("&gt;"),
                '"' => out.push_str("&quot;"),
                '\n' | '\r' | '\t' => {
                    let _ = write!(out, "&#{};", c as u32);
                }
                c => out.push(c),
            }
        }
        out.push('"');
    }
}

/// An element with its attributes and the given XML inside.
pub fn element<'a>(name: &str, attrs: impl IntoIterator<Item = (&'a str, &'a str)>, inner: &str) -> String {
    let mut out = String::new();
    open_tag(name, attrs, &mut out);
    if inner.is_empty() {
        out.push_str("/>");
    } else {
        out.push('>');
        out.push_str(inner);
        let _ = write!(out, "</{name}>");
    }
    out
}

pub fn pairs(attrs: &[(String, String)]) -> impl Iterator<Item = (&str, &str)> {
    attrs.iter().map(|a| (a.0.as_str(), a.1.as_str()))
}
