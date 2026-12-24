//! Checks an answer strictly before anyone sees it. What is wrong with it is said in words the AI gets back.

use crate::{Evidence, Feature, NewPara, Piece, Reply, Request, Rewrite, prompt};
use sa_model::{Element, TagCategory, eq_ignore_case};
use serde_json::Value;

/// One paragraph's text as it may go on a page: one line, no control characters, no spaces around it.
pub fn tidy(text: &str) -> String {
    text.split(|c: char| c.is_whitespace() || c.is_control()).filter(|w| !w.is_empty()).collect::<Vec<_>>().join(" ")
}

/// `last`: there is no other try, so make the best of it where that is honest.
pub fn reply(r: &Request, v: &Value, last: bool) -> Result<Reply, String> {
    if prompt::can_need(r.feature) {
        let asked: Vec<String> = items(v, "need_scenes").filter_map(Value::as_str).map(number).collect();
        let mut numbers: Vec<String> = Vec::new();
        for n in &asked {
            let known = r.summaries.iter().any(|s| s.number == *n);
            if known && !r.refused.contains(n) && !numbers.contains(n) {
                numbers.push(n.clone());
            }
        }
        if !numbers.is_empty() {
            return Ok(Reply::NeedScenes { numbers, why: text(v, "need_why") });
        }
        if !asked.is_empty() && !last {
            return Err("it asked only for scenes that were refused, already sent or do not exist; do the task with \
                        the text you have"
                .into());
        }
    }
    match r.feature {
        Feature::Continue | Feature::CardToDraft => {
            let paras = one_scene(paras(v), if r.feature == Feature::Continue { 32 } else { usize::MAX });
            if paras.is_empty() {
                return Err("\"paras\" held no usable paragraph".into());
            }
            let after = r.targets.first().cloned().unwrap_or_default();
            Ok(Reply::Insert { after, paras, reason: text(v, "reason") })
        }
        Feature::Rewrite | Feature::Voice | Feature::Translate => rewrites(r, v),
        Feature::CleanUp => lines(r, v),
        Feature::Ask => ask(r, v, last),
        Feature::Review => review(r, v),
        Feature::IdeaToCards => {
            let cards = items(v, "cards").map(|c| (text(c, "title"), text(c, "text")));
            some(cards.filter(|c| !c.0.is_empty()).take(12).collect(), "cards").map(Reply::Cards)
        }
        Feature::Continuity => {
            let given = items(v, "issues").count();
            let issues: Vec<_> = items(v, "issues")
                .filter_map(|i| Some((text(i, "what"), vec![place(r, &i["first"])?, place(r, &i["second"])?])))
                .filter(|(what, e)| !what.is_empty() && e[0] != e[1])
                .collect();
            if issues.is_empty() && given > 0 && !last {
                return Err("the quotes do not occur in the text; copy them letter by letter".into());
            }
            Ok(Reply::Issues(issues))
        }
        Feature::Breakdown => {
            let given = items(v, "tags").count();
            let tags: Vec<_> = items(v, "tags").filter_map(|t| tag(r, t)).collect();
            if tags.is_empty() && given > 0 && !last {
                return Err("\"words\" must be copied letter by letter from the paragraph with that key".into());
            }
            Ok(Reply::Tags(tags))
        }
        Feature::ShotList => {
            let shots = items(v, "shots")
                .map(|s| ["size", "angle", "movement", "content", "items"].map(|k| text(s, k)))
                .filter(|s| !s[3].is_empty());
            some(shots.collect(), "shots").map(Reply::Shots)
        }
        Feature::Titles => {
            let texts = |k, n| -> Vec<String> {
                let all = items(v, k).filter_map(Value::as_str).map(tidy);
                all.filter(|t| !t.is_empty()).take(n).collect()
            };
            let titles = some(texts("titles", 5), "titles")?;
            Ok(Reply::Titles { titles, loglines: some(texts("loglines", 3), "loglines")? })
        }
    }
}

fn items<'a>(v: &'a Value, key: &str) -> impl Iterator<Item = &'a Value> + use<'a> {
    v[key].as_array().into_iter().flatten()
}

fn text(v: &Value, key: &str) -> String {
    tidy(v[key].as_str().unwrap_or(""))
}

fn some<T>(v: Vec<T>, name: &str) -> Result<Vec<T>, String> {
    if v.is_empty() { Err(format!("\"{name}\" held nothing usable")) } else { Ok(v) }
}

/// "Scene 3" and " 3 " are 3.
fn number(s: &str) -> String {
    let s = s.trim();
    let cut = s.get(..5).filter(|p| p.eq_ignore_ascii_case("scene")).map_or(s, |_| &s[5..]);
    cut.trim_matches([' ', '#', '.', ':']).to_owned()
}

fn pieces(r: &Request) -> impl Iterator<Item = (&str, &Piece)> {
    r.scenes.iter().flat_map(|s| s.pieces.iter().map(|p| (s.number.as_str(), p)))
}

/// The key of an answer, if it is one the AI was asked to work on.
fn target(r: &Request, v: &Value) -> Option<String> {
    let k = v["key"].as_str()?.trim();
    r.targets.iter().find(|t| *t == k).cloned()
}

fn brackets(t: String) -> String {
    match (t.starts_with('('), t.ends_with(')')) {
        (true, true) => t,
        (true, false) => t + ")",
        (false, true) => format!("({t}"),
        (false, false) => format!("({t})"),
    }
}

/// Only the eight Elements, and no empty text.
fn paras(v: &Value) -> Vec<NewPara> {
    let one = |p: &Value| {
        let e = Element::from_name(p["element"].as_str()?).filter(|e| *e != Element::General)?;
        let t = text(p, "text");
        if !t.chars().any(char::is_alphanumeric) {
            return None;
        }
        let text = if e == Element::Parenthetical { brackets(t) } else { t };
        Some(NewPara { element: e.name().into(), text })
    };
    items(v, "paras").filter_map(one).collect()
}

/// Never more than one scene, nor more than about `room` lines on paper, nor a name with nothing said after it.
fn one_scene(mut p: Vec<NewPara>, room: usize) -> Vec<NewPara> {
    let is = |p: &NewPara, e: Element| p.element == e.name();
    let mut used = 0;
    let mut keep = 0;
    for (i, x) in p.iter().enumerate() {
        let speech = Element::from_name(&x.element).is_some_and(Element::is_speech);
        let wide = if speech { 35 } else { 60 };
        let blank = usize::from(!speech || is(x, Element::Character));
        used += x.text.chars().count().div_ceil(wide) + blank;
        if (i > 0 && is(x, Element::SceneHeading)) || (i > 0 && used > room) {
            break;
        }
        keep = i + 1;
    }
    p.truncate(keep);
    while p.last().is_some_and(|x| is(x, Element::Character) || is(x, Element::Parenthetical)) {
        p.pop();
    }
    p
}

fn rewrites(r: &Request, v: &Value) -> Result<Reply, String> {
    let mut out: Vec<Rewrite> = Vec::new();
    for x in items(v, "rewrites") {
        let Some(key) = target(r, x).filter(|k| out.iter().all(|o| o.key != *k)) else { continue };
        let bracketed = pieces(r).any(|(_, p)| p.key == key && p.element == Element::Parenthetical.name());
        let mut options: Vec<String> = Vec::new();
        for o in items(x, "options").filter_map(Value::as_str).map(tidy) {
            let o = if bracketed && !o.is_empty() { brackets(o) } else { o };
            // the same words with other commas are not another option
            if !words(&o).is_empty() && options.iter().all(|p| words(p) != words(&o)) && options.len() < 3 {
                options.push(o);
            }
        }
        if !options.is_empty() {
            out.push(Rewrite { key, options, reason: text(x, "reason") });
        }
    }
    some(out, "rewrites").map(Reply::Rewrites)
}

fn words(s: &str) -> Vec<String> {
    let letters = |w: &str| w.chars().filter(|c| c.is_alphanumeric()).flat_map(char::to_lowercase).collect::<String>();
    s.split(|c: char| c.is_whitespace() || "-–—/".contains(c)).map(letters).filter(|w| !w.is_empty()).collect()
}

fn lines(r: &Request, v: &Value) -> Result<Reply, String> {
    let raw = |k: &str| {
        let line = r.extra.iter().find(|e| e.0 == k).map(|e| e.1.as_str());
        line.or_else(|| pieces(r).find(|p| p.1.key == k).map(|p| p.1.text.as_str()))
    };
    let mut out: Vec<(String, Vec<NewPara>)> = Vec::new();
    let mut changed = false;
    for x in items(v, "lines") {
        let Some(key) = target(r, x).filter(|k| out.iter().all(|o| o.0 != *k)) else { continue };
        let Some(raw) = raw(&key) else { continue };
        let paras = paras(x);
        let new: Vec<String> = paras.iter().flat_map(|p| words(&p.text)).collect();
        if paras.is_empty() || !keeps(&words(raw), &new) {
            changed = true;
            continue;
        }
        out.push((key, paras));
    }
    if out.is_empty() && changed {
        return Err("it changed the words; keep every word and correct only capitals, punctuation and Elements".into());
    }
    some(out, "lines").map(Reply::Lines)
}

/// Cleaning up may add INT. or EXT. and, now and then, lose a stray word (the app shows which). More is rewriting.
fn keeps(old: &[String], new: &[String]) -> bool {
    let mut left = new.to_vec();
    let mut lost = 0;
    for w in old {
        match left.iter().position(|x| x == w) {
            Some(i) => {
                left.remove(i);
            }
            None => lost += 1,
        }
    }
    let added = left.iter().filter(|w| !matches!(w.as_str(), "int" | "ext")).count();
    lost.max(added) <= old.len().div_ceil(10)
}

/// Capitals, curly quotes and spaces do not matter in a quote; letters, digits and marks do.
fn plain(s: &str) -> String {
    let c = |c: char| match c {
        '’' | '‘' => '\'',
        '“' | '”' => '"',
        '–' | '—' => '-',
        _ => c,
    };
    tidy(&s.replace('…', "...")).chars().map(c).flat_map(char::to_lowercase).collect()
}

/// The quote without quotation marks, if it really is in the text that was sent, and where.
fn place(r: &Request, v: &Value) -> Option<Evidence> {
    let quote = text(v, "quote").trim_matches(['"', '“', '”']).trim().to_owned();
    let find = plain(&quote);
    if find.chars().filter(|c| c.is_alphanumeric()).count() < 2 {
        return None;
    }
    let (scene, key) = (number(v["scene"].as_str().unwrap_or("")), v["key"].as_str().unwrap_or("").trim());
    let hits: Vec<_> = pieces(r).filter(|(_, p)| plain(&p.text).contains(&find)).collect();
    let best = hits.iter().find(|h| h.1.key == key).or_else(|| hits.iter().find(|h| h.0 == scene)).or(hits.first());
    if let Some((n, p)) = best {
        return Some(Evidence { scene: n.to_string(), key: Some(p.key.clone()), quote });
    }
    let summed: Vec<_> =
        r.summaries.iter().filter(|s| [&s.summary, &s.heading].iter().any(|t| plain(t).contains(&find))).collect();
    let s = summed.iter().find(|s| s.number == scene).or(summed.first())?;
    Some(Evidence { scene: s.number.clone(), key: None, quote })
}

const NOT_FOUND: &str = "Not found in the script";

/// An answer about the script must point at a place in it, or say it is not there.
fn ask(r: &Request, v: &Value, last: bool) -> Result<Reply, String> {
    let answer = text(v, "answer");
    if answer.is_empty() {
        return Err("\"answer\" was empty".into());
    }
    let given = items(v, "evidence").count();
    let mut evidence: Vec<Evidence> = Vec::new();
    for e in items(v, "evidence").filter_map(|e| place(r, e)) {
        if !evidence.contains(&e) {
            evidence.push(e);
        }
    }
    let missing = answer.get(..NOT_FOUND.len()).is_some_and(|a| eq_ignore_case(a, NOT_FOUND));
    if !evidence.is_empty() || missing {
        return Ok(Reply::Text { answer, evidence });
    }
    if given > 0 && !last {
        return Err("no quote in \"evidence\" occurs in the text; copy quotes letter by letter".into());
    }
    let unread = match r.refused.len() {
        0 => String::new(),
        _ => format!(" Not read: Scene {}.", r.refused.join(", ")),
    };
    Ok(Reply::Text { answer: format!("{NOT_FOUND}.{unread}"), evidence })
}

fn review(r: &Request, v: &Value) -> Result<Reply, String> {
    let known = |n: &String| r.scenes.iter().any(|s| s.number == *n) || r.summaries.iter().any(|s| s.number == *n);
    let (mut answer, mut evidence) = (String::new(), Vec::new());
    for (kind, title, most) in
        [("Strength", "Strengths", 8), ("Weakness", "Weaknesses", 8), ("Suggestion", "Suggestions", 5)]
    {
        let mut n = 0;
        for p in items(v, "points").filter(|p| p["kind"] == kind) {
            let (what, scene) = (text(p, "text"), number(p["scene"].as_str().unwrap_or("")));
            if what.is_empty() || !known(&scene) || n == most {
                continue;
            }
            if n == 0 {
                answer += &format!("{}{title}\n", if answer.is_empty() { "" } else { "\n" });
            }
            n += 1;
            answer += &format!("{n}. {what} (Scene {scene})\n");
            evidence.extend(place(r, p).filter(|e| !evidence.contains(e)));
        }
    }
    if answer.is_empty() {
        return Err("no point named a scene that exists".into());
    }
    Ok(Reply::Text { answer: answer.trim_end().into(), evidence })
}

/// The words as they stand in the paragraph.
fn tag(r: &Request, v: &Value) -> Option<(String, String, String)> {
    let key = target(r, v)?;
    let category = TagCategory::ALL.into_iter().find(|c| eq_ignore_case(c.name(), v["category"].as_str().unwrap_or("")))?;
    let whole = &pieces(r).find(|p| p.1.key == key)?.1.text;
    let find = v["words"].as_str()?.trim();
    let n = find.chars().count();
    let starts = whole.char_indices().map(|c| c.0);
    let found = starts.filter(|_| n > 0).find_map(|i| {
        let end = whole[i..].char_indices().nth(n).map_or(whole.len(), |c| i + c.0);
        Some(&whole[i..end]).filter(|w| eq_ignore_case(w, find))
    })?;
    Some((key, found.to_owned(), category.name().into()))
}
