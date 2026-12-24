//! What the Agent may do to the open script: read it and change it, a few plain tools. Each change is one Undo step, and
//! a version is kept before the first. Words the Agent has not read, or that the writer changed since, are never
//! written over.

use crate::Session;
use sa_model::{Change, Element, Id, PaperColor, Paragraph, Pos, Selection, Splice};
use serde_json::{Value, json};
use std::collections::HashMap;
use std::sync::Arc;
use std::time::{Duration, Instant};

/// The most of a script given at once.
const AT_ONCE: usize = 300;
/// After this long without a change, a new version is kept first.
const PAUSE: Duration = Duration::from_secs(300);

/// What the Agent has seen of one open script.
#[derive(Default)]
pub struct Agent {
    /// It has asked which script is open. Ids of another script mean nothing here.
    met: bool,
    seen: HashMap<Id, u64>,
    changed: Option<Instant>,
}

/// The tools, as MCP describes them.
pub fn agent_tools() -> Value {
    let id = |what: &str| json!({"type": "integer", "description": what});
    let text = |what: &str| json!({"type": "string", "description": what});
    let names: Vec<_> = Element::PICK.iter().map(|e| e.name()).collect();
    let paras = json!({"type": "array", "items": {"type": "object", "required": ["element", "text"],
        "properties": {"element": {"type": "string", "enum": names}, "text": {"type": "string"}}}});
    let tool = |name: &str, what: &str, props: Value, need: &[&str]| {
        json!({"name": name, "description": what,
            "inputSchema": {"type": "object", "properties": props, "required": need}})
    };
    json!([
        tool(
            "get_script",
            "The open script: title, length, and every scene with its number, first paragraph's id, page, \
            seconds, summary and characters; the paragraph with the writer's cursor, and what they selected. Start here.",
            json!({}),
            &[]
        ),
        tool(
            "read_script",
            "The script's paragraphs in order, each with its id, element and text. At most 300 at once; \
            `next` is the id to go on from.",
            json!({"from": id("Start at this paragraph; leave out for the top")}),
            &[]
        ),
        tool(
            "replace_paragraphs",
            "Put new paragraphs in place of those from `first` to `last`, both included (the same \
            id twice for one). An empty list deletes them. Read them first.",
            json!({"first": id("Paragraph id"), "last": id("Paragraph id"), "paragraphs": paras.clone()}),
            &["first", "last", "paragraphs"]
        ),
        tool(
            "insert_paragraphs",
            "Put new paragraphs after one.",
            json!({"after": id("Paragraph id; 0 for the top of the script; leave out for the end"), "paragraphs": paras}),
            &["paragraphs"]
        ),
        tool(
            "rename_character",
            "Change a character's name everywhere.",
            json!({"old": text("The name now"), "new": text("The new name")}),
            &["old", "new"]
        ),
        tool(
            "add_note",
            "Pin a note to a paragraph, for the writer to read. It is not part of the script.",
            json!({"paragraph": id("Paragraph id"), "text": text("The note")}),
            &["paragraph", "text"]
        ),
        tool(
            "read_attachment",
            "The text of a file the writer attached, when it is a script or a document (PDF with text, \
            Word, Final Draft, Fountain, plain text).",
            json!({"name": text("The attached file's name")}),
            &["name"]
        ),
        tool("set_title", "Change the script's title.", json!({"title": text("The title")}), &["title"]),
    ])
}

impl Agent {
    /// The Agent knows something of this script.
    pub fn has_read(&self) -> bool {
        self.met
    }

    /// Run one tool. The error is for the Agent to read.
    pub fn call(&mut self, s: &mut Session, tool: &str, a: &Value) -> Result<Value, String> {
        if s.is_private() {
            return Err(
                "The writer marked this script private: AI may not read or change it. They can change that in \
                        Script Info."
                    .into(),
            );
        }
        if tool == "get_script" {
            self.met = true;
        } else if !self.met {
            return Err(
                "The writer has opened another script since. Call get_script to see which, and check that the \
                        request is still about it."
                    .into(),
            );
        }
        let changes = !matches!(tool, "get_script" | "read_script");
        if changes && s.is_read_only() {
            return Err("This script is open for reading only.".into());
        }
        match tool {
            "get_script" => Ok(overview(s)),
            "read_script" => self.read(s, a),
            "replace_paragraphs" => {
                let (i, j) = (place(s, a, "first")?, place(s, a, "last")?);
                if j < i {
                    return Err("`last` comes before `first`.".into());
                }
                if let Some(p) = s.paras()[i..=j].iter().find(|p| self.seen.get(&p.id) != Some(&p.fingerprint())) {
                    return Err(format!(
                        "Paragraph {} was changed by the writer or not read yet. Read it again.",
                        p.id.0
                    ));
                }
                self.put(s, i, j + 1 - i, &wanted(a)?)
            }
            "insert_paragraphs" => {
                let new = wanted(a)?;
                if new.is_empty() {
                    return Err("`paragraphs` is empty.".into());
                }
                let at = match a.get("after").and_then(Value::as_u64) {
                    None => s.paras().len(),
                    Some(0) => 0,
                    Some(_) => place(s, a, "after")? + 1,
                };
                // a new script is one empty line: use it up
                let blank = s.paras().len() == 1 && s.paras()[0].text.trim().is_empty();
                if blank { self.put(s, 0, 1, &new) } else { self.put(s, at, 0, &new) }
            }
            "rename_character" => {
                let (old, new) = (word(a, "old")?, word(a, "new")?);
                self.keep(s);
                let before: HashMap<Id, u64> = s.paras().iter().map(|p| (p.id, p.fingerprint())).collect();
                let n = s.rename_character(&old, &new);
                // what it had read is still known to it, with the new name
                for p in s.paras() {
                    if self.seen.get(&p.id).is_some_and(|f| before.get(&p.id) == Some(f)) {
                        self.seen.insert(p.id, p.fingerprint());
                    }
                }
                if n == 0 { Err(format!("No character is called {old}.")) } else { Ok(json!({"changed": n})) }
            }
            "add_note" => {
                let (i, text) = (place(s, a, "paragraph")?, word(a, "text")?);
                let (id, len) = (s.paras()[i].id, s.paras()[i].text.len());
                s.add_note_at(id, 0, len, &text, PaperColor::Blue);
                Ok(json!({"added": true}))
            }
            "set_title" => {
                let title = word(a, "title")?;
                s.edit_side("Name the script", |x| x.title_page.title = title);
                Ok(json!({"title": s.title()}))
            }
            _ => Err(format!("There is no tool called {tool}.")),
        }
    }

    fn read(&mut self, s: &Session, a: &Value) -> Result<Value, String> {
        let from = if a.get("from").is_some_and(|v| !v.is_null()) { place(s, a, "from")? } else { 0 };
        let all = &s.paras()[from..];
        let some = &all[..all.len().min(AT_ONCE)];
        self.seen.extend(some.iter().map(|p| (p.id, p.fingerprint())));
        let list: Vec<_> =
            some.iter().map(|p| json!({"id": p.id.0, "element": p.element.name(), "text": p.text})).collect();
        Ok(json!({"paragraphs": list, "next": all.get(AT_ONCE).map(|p| p.id.0)}))
    }

    /// A version before a run of changes.
    fn keep(&mut self, s: &mut Session) {
        if self.changed.is_none_or(|t| t.elapsed() > PAUSE) {
            s.keep_version("Before accepting AI text", true);
        }
        self.changed = Some(Instant::now());
    }

    fn put(&mut self, s: &mut Session, at: usize, out: usize, new: &[(Element, String)]) -> Result<Value, String> {
        self.keep(s);
        let removed = s.paras()[at..at + out].to_vec();
        // a paragraph that stays the same kind keeps its id, and with it its notes and scene details
        let same = out == new.len();
        let mut stays = true;
        let mut inserted = Vec::new();
        for (k, (e, t)) in new.iter().enumerate() {
            let old = removed.get(k).filter(|o| o.element == *e || same);
            stays &= old.is_some();
            inserted.push(Arc::new(match old.filter(|_| stays) {
                Some(o) if o.text == *t && o.element == *e => (**o).clone(),
                Some(o) => {
                    let mut p = (**o).clone();
                    p.replace(0..o.text.len(), t);
                    p.element = *e;
                    p.versions = None;
                    p
                }
                None => Paragraph::new(s.new_id(), *e, t.clone()),
            }));
        }
        if inserted.is_empty() && out == s.paras().len() {
            inserted.push(Arc::new(Paragraph::new(s.new_id(), Element::Action, "")));
        }
        let ids: Vec<_> = inserted.iter().map(|p| p.id.0).collect();
        self.seen.extend(inserted.iter().map(|p| (p.id, p.fingerprint())));
        // the writer's cursor stays where it is in the text
        let n = inserted.len();
        let stay = |c: Pos| match c.para {
            p if p < at => c,
            p if p >= at + out => Pos::new(p + n - out, c.at),
            p => Pos::new(p.min((at + n).saturating_sub(1)), c.at),
        };
        let now = s.selection();
        let after = Selection { anchor: stay(now.anchor), head: stay(now.head) };
        s.commit("Agent", vec![Change::Paras(Splice { at, removed, inserted })], after, false);
        Ok(json!({"ids": ids}))
    }
}

fn overview(s: &Session) -> Value {
    let rows = s.scene_rows();
    let scenes: Vec<_> = rows
        .iter()
        .map(|r| {
            json!({"number": r.number, "id": r.id.0, "heading": r.heading, "page": r.page,
                "seconds": r.seconds.round(), "summary": r.summary, "characters": r.names})
        })
        .collect();
    let (a, b) = (s.selection().start().para, s.selection().end().para);
    let selected = (!s.selection().is_empty()).then(|| json!({"first": s.paras()[a].id.0, "last": s.paras()[b].id.0}));
    json!({"title": s.title(), "pages": s.layout().pages.len(), "seconds": s.total_seconds().round(),
        "paragraphs": s.paras().len(), "cursor": s.para().id.0, "selected": selected, "scenes": scenes})
}

fn place(s: &Session, a: &Value, key: &str) -> Result<usize, String> {
    let id = a.get(key).and_then(Value::as_u64).ok_or(format!("`{key}` must be a paragraph's id."))?;
    s.index_of(Id(id)).ok_or(format!("There is no paragraph {id} now. Read the script again."))
}

fn word(a: &Value, key: &str) -> Result<String, String> {
    let t = clean(a.get(key).and_then(Value::as_str).unwrap_or_default());
    if t.is_empty() { Err(format!("`{key}` is empty.")) } else { Ok(t) }
}

/// One paragraph is one line.
fn clean(t: &str) -> String {
    let t: String = t.chars().map(|c| if c.is_whitespace() { ' ' } else { c }).filter(|c| !c.is_control()).collect();
    sa_model::join_accents(t.trim()).to_string()
}

fn wanted(a: &Value) -> Result<Vec<(Element, String)>, String> {
    let list = a.get("paragraphs").and_then(Value::as_array).ok_or("`paragraphs` must be a list.")?;
    let mut out = Vec::new();
    for p in list {
        let name = p["element"].as_str().unwrap_or_default();
        let e = Element::from_name(name).filter(|e| *e != Element::General);
        let e = e.ok_or(format!("“{name}” is not an element."))?;
        // lines in one text are paragraphs of their own
        out.extend(p["text"].as_str().unwrap_or_default().lines().map(clean).filter(|t| !t.is_empty()).map(|t| (e, t)));
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn texts(s: &Session) -> Vec<String> {
        s.paras().iter().map(|p| p.text.clone()).collect()
    }

    #[test]
    fn it_reads_changes_and_undoes() {
        let (mut s, mut g) = (Session::sample(), Agent::default());
        g.call(&mut s, "get_script", &json!({})).unwrap();
        let before = texts(&s);
        let cursor = s.para().id;
        let r = g.call(&mut s, "read_script", &json!({})).unwrap();
        assert_eq!(r["paragraphs"].as_array().unwrap().len(), before.len());
        let id = r["paragraphs"][1]["id"].as_u64().unwrap();
        let new = json!([{"element": "Action", "text": "Hujan."}, {"element": "Character", "text": "Aina"}, {"element": "Dialogue", "text": "Ya.\nBaik."}]);
        g.call(&mut s, "replace_paragraphs", &json!({"first": id, "last": id, "paragraphs": new})).unwrap();
        assert_eq!(texts(&s)[1..5], ["Hujan.", "Aina", "Ya.", "Baik."]);
        assert_eq!(s.para().id, cursor);
        assert!(s.undo());
        assert_eq!(texts(&s), before);
        assert!(g.call(&mut s, "insert_paragraphs", &json!({"paragraphs": []})).is_err());
        g.call(
            &mut s,
            "insert_paragraphs",
            &json!({"after": 0, "paragraphs": [{"element": "Transition", "text": "FADE IN:"}]}),
        )
        .unwrap();
        assert_eq!((texts(&s)[0].as_str(), s.para().id), ("FADE IN:", cursor));
    }

    #[test]
    fn the_writers_newer_words_are_safe() {
        let (mut s, mut g) = (Session::sample(), Agent::default());
        g.call(&mut s, "get_script", &json!({})).unwrap();
        let (i, id) = (s.cursor().para, s.para().id.0);
        let change = json!({"first": id, "last": id, "paragraphs": []});
        assert!(g.call(&mut s, "replace_paragraphs", &change).is_err(), "not read");
        g.call(&mut s, "read_script", &json!({})).unwrap();
        s.insert_text("x");
        assert!(g.call(&mut s, "replace_paragraphs", &change).is_err(), "changed");
        g.call(&mut s, "read_script", &json!({"from": id})).unwrap();
        g.call(&mut s, "replace_paragraphs", &change).unwrap();
        assert!(s.paras().get(i).is_none_or(|p| p.id.0 != id));
    }

    #[test]
    fn a_whole_script_can_go_and_a_private_one_is_closed() {
        let (mut s, mut g) = (Session::sample(), Agent::default());
        g.call(&mut s, "get_script", &json!({})).unwrap();
        g.call(&mut s, "read_script", &json!({})).unwrap();
        let (a, b) = (s.paras()[0].id.0, s.paras().last().unwrap().id.0);
        g.call(&mut s, "replace_paragraphs", &json!({"first": a, "last": b, "paragraphs": []})).unwrap();
        assert_eq!(texts(&s), [""]);
        g.call(&mut s, "insert_paragraphs", &json!({"paragraphs": [{"element": "Action", "text": "Mula."}]})).unwrap();
        assert_eq!(texts(&s), ["Mula."]);
        s.edit_side("x", |x| x.settings.private = true);
        assert!(g.call(&mut s, "get_script", &json!({})).is_err());
    }

    #[test]
    fn another_script_is_not_changed_by_mistake() {
        let (mut s, mut g) = (Session::sample(), Agent::default());
        let add = json!({"paragraphs": [{"element": "Action", "text": "Mula."}]});
        assert!(g.call(&mut s, "insert_paragraphs", &add).is_err());
        g.call(&mut s, "get_script", &json!({})).unwrap();
        assert!(g.call(&mut s, "insert_paragraphs", &add).is_ok());
    }
}
