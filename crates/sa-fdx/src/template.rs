//! Templates. Final Draft keeps a story structure in two places: beats on its board, and the same words as outline
//! paragraphs between the scenes. Here the beats become Acts and Idea Cards, and the script itself starts clean.

use crate::shared::paper;
use crate::xml::{self, Node};
use crate::{FdxError, read as reading};
use sa_model::{Act, Card, Element, Project, TitlePage};
use std::collections::HashMap;
use std::sync::Arc;

/// A card on the Idea Board, with the space around it.
const STEP: (f32, f32) = (220.0 + 16.0, 132.0 + 16.0);

struct Beat {
    level: String,
    from: f32,
    pages: f32,
    title: String,
    text: String,
    card: Card,
}

fn words(n: &Node) -> String {
    let t: String = n.kids.iter().filter(|k| k.name == "Text").map(|k| k.text.as_str()).collect();
    t.trim().into()
}

/// Without the differences that spaces make.
fn bare(s: &str) -> String {
    s.split_whitespace().collect::<Vec<_>>().join(" ")
}

fn is_outline(kind: &str) -> bool {
    kind == "Summary" || kind.starts_with("Outline ")
}

pub fn read(bytes: &[u8], uid: &str) -> Result<Project, FdxError> {
    let mut p = reading::read(bytes, uid)?;
    let src = reading::decode(bytes)?;
    let root = xml::parse(&src, Some("FinalDraft"))?;
    let beats = beats(&root);
    let mut side = (*p.side).clone();
    side.title_page = TitlePage::default();
    if let Some(x) = &mut side.fdx {
        let end = x.find('>').unwrap_or(0);
        let head = x[..end].replace("Template=\"Yes\"", "Template=\"No\"");
        x.replace_range(..end, &head);
    }

    if !beats.is_empty() {
        let all: String = beats.iter().map(|b| format!("{} {} ", bare(&b.title), bare(&b.text))).collect();
        let outline = |x: &sa_model::Paragraph| {
            x.foreign.as_ref().and_then(|f| f.kind.as_deref()).is_some_and(is_outline) && !x.text.trim().is_empty()
        };
        let texts: Vec<String> = p.paras.iter().filter(|x| outline(x)).map(|x| x.text.clone()).collect();
        let rest: Vec<String> = texts.iter().filter(|t| !all.contains(&bare(t))).cloned().collect();
        // a series bible has beats too, but its text is not theirs: that one stays on the page
        let same = rest.len() * 2 <= texts.len();
        if same {
            p.paras.retain(|x| !x.foreign.as_ref().and_then(|f| f.kind.as_deref()).is_some_and(is_outline));
        }
        if p.paras.is_empty() {
            let first = p.para(Element::SceneHeading, "");
            p.paras.push(first);
        }
        for b in beats {
            let id = p.new_id();
            if b.level == "Outline 1" && b.pages > 0.0 {
                side.acts.push(Act { id, name: b.title, text: b.text, pages: b.pages });
            } else {
                side.cards.push(Card { id, title: b.title, text: b.text, ..b.card });
            }
        }
        if same && !rest.is_empty() {
            let id = p.new_id();
            let y = side.cards.iter().map(|c| c.y + STEP.1).fold(20.0, f32::max);
            side.cards.push(Card {
                id,
                title: "Notes".into(),
                text: rest.join("\n\n"),
                x: 20.0,
                y,
                ..Default::default()
            });
        }
        spread(&mut side.cards);
    }
    p.side = Arc::new(side);
    Ok(p)
}

/// Final Draft says "No Title Page should be included…" on the title page of those that want none.
pub fn has_title_page(bytes: &[u8]) -> bool {
    fn text(n: &Node, out: &mut String) {
        out.push_str(&n.text);
        n.kids.iter().for_each(|k| text(k, out));
    }
    let Ok(src) = reading::decode(bytes) else { return false };
    let Ok(root) = xml::parse(&src, Some("FinalDraft")) else { return false };
    let mut t = String::new();
    root.child("TitlePage").iter().for_each(|n| text(n, &mut t));
    let t = t.trim();
    !t.is_empty() && !t.starts_with("No Title Page")
}

fn beats(root: &Node) -> Vec<Beat> {
    let number = |n: &Node, k: &str| n.attr(k).and_then(|v| v.parse::<f32>().ok()).filter(|v| v.is_finite());
    let mut places = HashMap::new();
    for b in root.child("DisplayBoards").iter().flat_map(|d| &d.kids).filter(|b| b.attr("Type") == Some("Beat")) {
        for i in &b.kids {
            if let (Some(id), Some(x), Some(y)) = (i.attr("Id"), number(i, "Left"), number(i, "Top")) {
                places.insert(id.to_owned(), (x.clamp(0.0, 20_000.0), y.clamp(0.0, 20_000.0)));
            }
        }
    }
    let mut out: Vec<Beat> = Vec::new();
    for n in root.child("ListItems").iter().flat_map(|l| &l.kids).filter(|n| n.attr("Type") == Some("Beat")) {
        let text: Vec<String> = n
            .child("Content")
            .map(|c| c.kids.iter().filter(|k| k.name == "Paragraph").map(words).collect())
            .unwrap_or_default();
        let title = n.attr("Title").unwrap_or("").trim().to_owned();
        let text = text.join("\n").trim().to_owned();
        if title.is_empty() && text.is_empty() {
            continue;
        }
        let part = n.child("SubordinateTo");
        let (x, y) = n.attr("Id").and_then(|id| places.get(id)).copied().unwrap_or((20.0, 20.0));
        out.push(Beat {
            level: part.and_then(|s| s.attr("Level")).unwrap_or("").into(),
            from: part.and_then(|s| number(s, "Number")).unwrap_or(0.0),
            pages: part.and_then(|s| number(s, "Length")).unwrap_or(0.0).clamp(0.0, 1000.0),
            title,
            text,
            card: Card { color: paper(n.attr("Color")), x, y, ..Default::default() },
        });
    }
    out.sort_by(|a, b| a.from.total_cmp(&b.from));
    out
}

/// Final Draft's cards have many sizes, ours have one: move down what would lie on another.
fn spread(cards: &mut [Card]) {
    cards.sort_by(|a, b| a.y.total_cmp(&b.y).then(a.x.total_cmp(&b.x)));
    for i in 1..cards.len() {
        let (done, rest) = cards.split_at_mut(i);
        let c = &mut rest[0];
        while let Some(o) = done.iter().find(|o| (o.x - c.x).abs() < STEP.0 && (o.y - c.y).abs() < STEP.1) {
            c.y = o.y + STEP.1;
        }
    }
}
