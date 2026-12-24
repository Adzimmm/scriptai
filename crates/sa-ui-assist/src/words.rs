//! What is read and what it works on, in words.

use sa_ai::{Brain, Feature};
use sa_kit::{tr, trf};
use sa_model::{Element, Id, scene_at};
use sa_session::{Built, ReadList, Session};

pub fn feature(f: Feature) -> &'static str {
    match f {
        Feature::Continue => tr("Continue"),
        Feature::Rewrite => tr("Rewrite"),
        Feature::CleanUp => tr("Clean Up Text"),
        _ => tr("Ask the Script"),
    }
}

/// The number `build_request` gives the text before the first Scene Heading.
pub const OPENING: &str = "0";

/// "a", "a and b", "a, b and c".
fn list(v: &[String]) -> String {
    match v {
        [] => String::new(),
        [one] => one.clone(),
        [first @ .., last] => trf("{} and {}", &[&first.join(", "), last]),
    }
}

/// "Scene 1", "Scenes 1, 4 and 7", "Scenes 2–9".
pub fn scenes(numbers: &[String]) -> String {
    let mut parts: Vec<String> = Vec::new();
    let mut i = 0;
    while i < numbers.len() {
        let n = |k: usize| numbers.get(k).and_then(|x| x.parse::<u32>().ok());
        let mut j = i;
        while n(j).is_some() && n(j + 1) == n(j).map(|x| x + 1) {
            j += 1;
        }
        if j >= i + 2 {
            parts.push(format!("{}–{}", numbers[i], numbers[j]));
            i = j + 1;
        } else {
            parts.push(numbers[i].clone());
            i += 1;
        }
    }
    match numbers {
        [one] => trf("Scene {}", &[one]),
        _ => trf("Scenes {}", &[&list(&parts)]),
    }
}

/// Exactly what a [`ReadList`] holds. `allowed`: the scenes the writer allowed on the way. `talk`: the earlier questions
/// and answers go too.
pub fn reads(r: &ReadList, allowed: &[String], talk: bool, pages: usize) -> String {
    if r.all {
        let t = match pages {
            1 => tr("the full script, 1 page").into(),
            _ => trf("the full script, {} pages", &[&pages]),
        };
        return if talk { trf("{}, and this conversation", &[&t]) } else { t };
    }
    let own: Vec<String> = r.scenes.iter().filter(|n| *n != OPENING && !allowed.contains(n)).cloned().collect();
    let mut parts = Vec::new();
    if r.scenes.first().is_some_and(|n| n == OPENING) {
        let alone = r.scenes.len() == 1 && !r.summaries;
        parts.push(if alone { tr("the text so far") } else { tr("the text before the first scene") }.to_owned());
    }
    if !own.is_empty() {
        parts.push(scenes(&own));
    }
    parts.extend(r.scenes.iter().filter(|n| allowed.contains(n)).map(|n| trf("Scene {} (allowed)", &[n])));
    parts.extend(r.characters.iter().map(|c| trf("the profile of {}", &[c])));
    if r.summaries {
        let all = parts.is_empty();
        parts.push(if all { tr("summaries of all scenes") } else { tr("summaries of other scenes") }.to_owned());
    }
    if talk {
        parts.push(tr("this conversation").to_owned());
    }
    list(&parts)
}

/// What has left, and what the writer refused.
pub fn sent(reads: &str, refused: &[String]) -> String {
    let mut t = trf("Sent: {}.", &[&reads]);
    if !refused.is_empty() {
        t.push(' ');
        t.push_str(&trf("Not sent: {}.", &[&scenes(refused)]));
    }
    t
}

/// "Scene 2", or nothing before the first scene.
fn scene_of(s: &Session, para: usize) -> Option<String> {
    scene_at(s.scenes(), para).map(|i| trf("Scene {}", &[&s.scenes()[i].number]))
}

/// Who says this paragraph.
pub fn speaker(s: &Session, para: usize) -> Option<String> {
    if !matches!(s.paras()[para].element, Element::Dialogue | Element::Parenthetical) {
        return None;
    }
    let mut back = s.paras()[..para].iter().rev().take_while(|p| p.element.is_speech());
    let cue = back.find(|p| p.element == Element::Character)?.shown();
    Some(sa_element::cue_name(&cue).to_owned()).filter(|n| !n.is_empty())
}

/// "AINA's Dialogue, Scene 1".
pub fn one(s: &Session, para: usize) -> String {
    let mut name = s.paras()[para].element.name().to_owned();
    if let Some(who) = speaker(s, para) {
        name = trf("{}'s {}", &[&who, &name]);
    }
    match scene_of(s, para) {
        Some(x) => format!("{name}, {x}"),
        None => name,
    }
}

/// What a request works on.
pub fn what(s: &Session, b: &Built) -> String {
    let ids: Vec<Id> = b.request.targets.iter().filter_map(|k| b.keys.get(k)).map(|k| k.0).collect();
    let first = ids.first().and_then(|id| s.index_of(*id));
    match (b.request.feature, first) {
        (_, None) => String::new(),
        (Feature::Continue, Some(i)) if s.paras()[i].is_blank() => match scene_of(s, i) {
            Some(x) => trf("From the empty line, {}", &[&x]),
            None => tr("From the empty line").into(),
        },
        (Feature::Continue, Some(i)) => trf("After {}", &[&one(s, i)]),
        (_, Some(i)) if ids.len() == 1 => one(s, i),
        (_, Some(i)) => {
            let n = trf("{} paragraphs", &[&ids.len()]);
            let last = ids.last().and_then(|id| s.index_of(*id)).unwrap_or(i);
            match (scene_of(s, i), scene_of(s, last)) {
                (Some(a), Some(b)) if a == b => format!("{n}, {a}"),
                (Some(a), Some(b)) => trf("{}, {} to {}", &[&n, &a, &b]),
                _ => n,
            }
        }
    }
}

/// 52,300.
pub fn thousands(n: usize) -> String {
    let d = n.to_string();
    let mut out = String::new();
    for (i, c) in d.chars().enumerate() {
        if i > 0 && (d.len() - i).is_multiple_of(3) {
            out.push(',');
        }
        out.push(c);
    }
    out
}

/// About how much it is, to the nearest thousand.
pub fn tokens(n: usize) -> String {
    thousands(n.div_ceil(1000) * 1000)
}

pub fn elapsed(seconds: u64) -> String {
    match seconds {
        0 => String::new(),
        1..60 => trf("{} s", &[&seconds]),
        _ => trf("{} min {} s", &[&(seconds / 60), &(seconds % 60)]),
    }
}

/// Where the program comes from.
pub fn install(b: Brain) -> (&'static str, &'static str) {
    match b {
        Brain::Claude => ("Claude Code", "https://claude.com/claude-code"),
        Brain::ChatGpt => ("Codex CLI", "https://learn.chatgpt.com/docs/codex/cli"),
    }
}
