//! Between the script and the AI: builds the [`sa_ai::Request`] ("Will read") and turns the answer into suggestions.

use crate::{Op, Session};
use sa_ai::{Brain, Feature, NewPara, Piece, Reply, Request, SceneSummary, SceneText, tidy};
use sa_model::{CharacterProfile, Element, Id, Para, eq_ignore_case, scene_at};
use std::collections::HashMap;
use std::ops::Range;

#[cfg(test)]
#[path = "assist_tests.rs"]
mod tests;

/// What the panel shows under "Will read", before anything is sent.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ReadList {
    /// Numbers of the scenes sent in full. "0" is the text before the first Scene Heading.
    pub scenes: Vec<String>,
    /// Summaries of the other scenes go too.
    pub summaries: bool,
    /// The whole script ("Read all").
    pub all: bool,
    /// Characters whose Character Book profile goes too (Phase 2 features).
    pub characters: Vec<String>,
    pub tokens: usize,
}

/// What the writer asked for.
#[derive(Clone, Debug, PartialEq)]
pub struct Asked {
    pub feature: Feature,
    pub instruction: String,
    /// The Read all button.
    pub read_all: bool,
    /// Scenes the writer allowed after the AI asked for them.
    pub allowed: Vec<Id>,
    /// Scenes the writer refused.
    pub refused: Vec<Id>,
    pub history: Vec<(String, String)>,
}

/// A request ready to send, and what its keys stand for.
#[derive(Clone, Debug)]
pub struct Built {
    pub request: Request,
    pub reads: ReadList,
    /// The piece keys ("p12") and each paragraph's id and fingerprint when it was read.
    pub keys: HashMap<String, (Id, u64)>,
}

/// The summary of a scene the writer did not summarise is its first Action line, up to this many letters.
const FIRST_LINE: usize = 200;

/// None when there is nothing to work on (Rewrite without a selection) or the script is Private.
///
/// Only what [`ReadList`] names is in the request: never notes, the title page, labels or other wordings.
pub fn build_request(s: &Session, a: &Asked) -> Option<Built> {
    if s.is_private() {
        return None;
    }
    let only_idea = a.feature == Feature::IdeaToCards;
    let cleaning = a.feature == Feature::CleanUp;
    let blocks = blocks(s);
    let picked = picked(s);
    let targets = targets(s, a.feature, &picked, &blocks)?;

    // which scenes go in full
    let whole_script = matches!(a.feature, Feature::Titles | Feature::Review);
    let full: Vec<bool> = blocks
        .iter()
        .map(|b| {
            let holds = |i: &usize| b.paras.contains(i);
            if only_idea {
                false
            } else if cleaning || targets.iter().any(holds) {
                targets.iter().any(holds)
            } else if b.id.is_some_and(|id| a.refused.contains(&id)) {
                false
            } else {
                a.read_all
                    || b.id.is_some_and(|id| a.allowed.contains(&id))
                    || (!whole_script && picked.clone().any(|i| b.paras.contains(&i)))
            }
        })
        .collect();

    let mut keys = HashMap::new();
    let mut names = HashMap::new();
    let mut scenes = Vec::new();
    let mut summaries = Vec::new();
    for (b, full) in blocks.iter().zip(&full) {
        if !full {
            if b.id.is_some() && !only_idea && !cleaning {
                summaries.push(summary(s, b));
            }
            continue;
        }
        let mut pieces = Vec::new();
        for i in b.paras.clone() {
            let p = &s.paras()[i];
            let target = targets.contains(&i);
            if (cleaning && !target) || (p.is_blank() && !target) {
                continue;
            }
            let key = format!("p{}", keys.len() + 1);
            pieces.push(Piece { key: key.clone(), element: p.element.name().into(), text: p.shown().into_owned() });
            keys.insert(key.clone(), (p.id, p.fingerprint()));
            names.insert(i, key);
        }
        if !pieces.is_empty() {
            scenes.push(SceneText { number: b.number.clone(), heading: heading(s, b), pieces });
        }
    }

    let instruction = a.instruction.trim().to_owned();
    let nothing = match a.feature {
        Feature::IdeaToCards => instruction.is_empty(),
        Feature::Ask => instruction.is_empty() || (scenes.is_empty() && summaries.is_empty()),
        Feature::Continue | Feature::CardToDraft => false,
        _ => scenes.is_empty() && summaries.is_empty(),
    };
    if nothing {
        return None;
    }
    let profiles = profiles(s, a.feature, &instruction, &targets, &scenes);
    let number = |id: &Id| blocks.iter().find(|b| b.id == Some(*id)).map(|b| b.number.clone());
    let sent = |n: &String| scenes.iter().any(|s| s.number == *n);
    let from = a.history.len().saturating_sub(6);
    let request = Request {
        feature: a.feature,
        // it stands on the title page, which never leaves
        title: String::new(),
        instruction,
        targets: targets.iter().filter_map(|i| names.get(i).cloned()).collect(),
        extra: profiles.iter().map(|c| (format!("Character: {}", c.name.trim()), profile(s, c))).collect(),
        history: a.history[from..].to_vec(),
        refused: a.refused.iter().filter_map(number).filter(|n| !sent(n)).collect(),
        scenes,
        summaries,
    };
    let reads = ReadList {
        scenes: request.scenes.iter().map(|s| s.number.clone()).collect(),
        summaries: !request.summaries.is_empty(),
        all: a.read_all && !request.scenes.is_empty() && request.summaries.is_empty() && !cleaning,
        characters: profiles.iter().map(|c| c.name.trim().to_owned()).collect(),
        tokens: sa_ai::tokens(&request),
    };
    Some(Built { request, reads, keys })
}

/// A scene, or the text before the first one.
struct Block {
    id: Option<Id>,
    number: String,
    paras: Range<usize>,
}

fn blocks(s: &Session) -> Vec<Block> {
    let first = s.scenes().first().map_or(s.paras().len(), |x| x.paras.start);
    let opening = (first > 0).then(|| Block { id: None, number: "0".into(), paras: 0..first });
    let scenes = s.scenes().iter().map(|x| Block { id: Some(x.id), number: x.number.clone(), paras: x.paras.clone() });
    opening.into_iter().chain(scenes).collect()
}

fn heading(s: &Session, b: &Block) -> String {
    match b.id {
        Some(_) => tidy(&s.paras()[b.paras.start].shown()),
        None => "Before the first scene".into(),
    }
}

/// The writer's own summary; the first Action line when there is none.
fn summary(s: &Session, b: &Block) -> SceneSummary {
    let paras = &s.paras()[b.paras.clone()];
    let own = paras[0].scene.as_ref().map(|i| tidy(&i.summary)).filter(|t| !t.is_empty());
    let summary = own.unwrap_or_else(|| {
        let first = paras.iter().find(|p| p.element == Element::Action && !p.is_blank());
        let t = first.map(|p| tidy(&p.text)).unwrap_or_default();
        match t.char_indices().nth(FIRST_LINE) {
            Some((cut, _)) => format!("{}…", t[..cut].rsplit_once(' ').map_or(&t[..cut], |x| x.0)),
            None => t,
        }
    });
    SceneSummary { number: b.number.clone(), heading: heading(s, b), summary }
}

/// The paragraphs the selection touches, or the one with the cursor. A paragraph of which only the very start or the
/// very end is touched is not meant.
fn picked(s: &Session) -> Range<usize> {
    let sel = s.selection();
    let (a, b) = (sel.start(), sel.end());
    if a.para == b.para {
        return a.para..a.para + 1;
    }
    let from = a.para + usize::from(a.at > 0 && a.at >= s.paras()[a.para].text.len());
    let to = if b.at == 0 { b.para } else { b.para + 1 };
    if from < to { from..to } else { a.para..a.para + 1 }
}

/// The paragraphs to work on. None: this feature needs some and there are none.
fn targets(s: &Session, f: Feature, picked: &Range<usize>, blocks: &[Block]) -> Option<Vec<usize>> {
    let of = |r: Range<usize>, want: &[Element]| -> Vec<usize> {
        r.filter(|i| {
            let p = &s.paras()[*i];
            !p.is_blank() && (want.is_empty() || want.contains(&p.element))
        })
        .collect()
    };
    let here = || {
        let b = blocks.iter().find(|b| b.paras.contains(&s.cursor().para));
        b.map_or(0..0, |b| b.paras.clone())
    };
    let some = |v: Vec<usize>| (!v.is_empty()).then_some(v);
    match f {
        Feature::Rewrite => some(of(picked.clone(), &[Element::Dialogue, Element::Action, Element::Parenthetical])),
        Feature::Voice => some(of(picked.clone(), &[Element::Dialogue])),
        Feature::Translate => {
            let words = [Element::Dialogue, Element::Action, Element::Parenthetical, Element::OnScreenText];
            some(of(if s.selection().is_empty() { here() } else { picked.clone() }, &words))
        }
        Feature::CleanUp => some(of(if s.selection().is_empty() { here() } else { picked.clone() }, &[])),
        Feature::Breakdown => some(of(here(), &[Element::Action])),
        Feature::Continue | Feature::CardToDraft => Some(vec![s.cursor().para]),
        Feature::ShotList => scene_at(s.scenes(), s.cursor().para).map(|_| Vec::new()),
        Feature::Ask | Feature::IdeaToCards | Feature::Continuity | Feature::Review | Feature::Titles => {
            Some(Vec::new())
        }
    }
}

/// Who is speaking at a paragraph.
fn speaker(paras: &[Para], i: usize) -> Option<&str> {
    let back = paras[..=i].iter().rev().take_while(|p| p.element.is_speech());
    back.into_iter().find(|p| p.element == Element::Character).map(|p| sa_element::cue_name(&p.text))
}

/// The Character Book entries a feature needs: the character asked for, or those who speak in the scenes sent.
fn profiles<'a>(
    s: &'a Session,
    f: Feature,
    instruction: &str,
    targets: &[usize],
    scenes: &[SceneText],
) -> Vec<&'a CharacterProfile> {
    let book = s.side().characters.iter().filter(|c| !c.name.trim().is_empty());
    match f {
        Feature::Voice => {
            let asked = format!(" {} ", spaced(instruction));
            let named: Vec<_> =
                book.clone().filter(|c| asked.contains(&format!(" {} ", spaced(&c.name)))).take(1).collect();
            if !named.is_empty() {
                return named;
            }
            let who = targets.first().and_then(|i| speaker(s.paras(), *i));
            book.filter(|c| who.is_some_and(|w| eq_ignore_case(w.trim(), c.name.trim()))).take(1).collect()
        }
        Feature::Translate => {
            let cues: Vec<&str> = scenes
                .iter()
                .flat_map(|x| &x.pieces)
                .filter(|p| p.element == Element::Character.name())
                .map(|p| sa_element::cue_name(&p.text).trim())
                .collect();
            book.filter(|c| cues.iter().any(|n| eq_ignore_case(n, c.name.trim()))).collect()
        }
        Feature::CardToDraft => book.collect(),
        _ => Vec::new(),
    }
}

/// Lower case words with single spaces, to find a name in a sentence.
fn spaced(t: &str) -> String {
    let t: String = t.to_lowercase().chars().map(|c| if c.is_alphanumeric() { c } else { ' ' }).collect();
    tidy(&t)
}

fn profile(s: &Session, c: &CharacterProfile) -> String {
    let (sound, avoid) = (c.sound.join(", "), c.avoid.join(", "));
    let fields = [
        ("Age", &c.age),
        ("Role", &c.role),
        ("Wants", &c.wants),
        ("Fears", &c.fears),
        ("Relations", &c.relations),
        ("Sounds", &sound),
        ("Dialect", &c.dialect),
        ("Calls others", &c.calls),
        ("Never says", &avoid),
    ];
    let mut lines: Vec<String> =
        fields.iter().filter(|f| !f.1.trim().is_empty()).map(|(k, v)| format!("{k}: {}", tidy(v))).collect();
    let samples = c.samples.iter().take(15).filter_map(|id| s.project().find(*id));
    lines.extend(samples.filter(|p| !p.is_blank()).map(|p| format!("Says: {}", tidy(&p.text))));
    lines.join("\n")
}

/// Turn an answer into suggestions; returns how many. Only paragraphs the AI was asked to work on can be touched, and
/// nothing changes in the script. Answers that are not suggestions (words, cards, tags, shots…) leave none: the
/// screens show them.
///
/// A line that Clean Up Text cuts in two leaves two suggestions on one paragraph (its new wording, and what comes
/// after it). They share the job and belong together: accept them with one [`Session::accept_all`].
pub fn take_reply(s: &mut Session, b: &Built, brain: Brain, r: &Reply) -> usize {
    let feature = b.request.feature;
    let ops = match r {
        Reply::Rewrites(list) => list
            .iter()
            .filter_map(|w| {
                let seen = Seen::find(b, &w.key)?;
                let mut options: Vec<String> = Vec::new();
                for o in w.options.iter().map(|o| tidy(o)) {
                    if !o.is_empty() && o != seen.text.trim() && !options.contains(&o) && options.len() < 3 {
                        options.push(o);
                    }
                }
                (!options.is_empty()).then(|| (seen.rewrite(options, None), tidy(&w.reason)))
            })
            .collect(),
        Reply::Insert { after, paras, reason } => {
            let paras = checked(paras);
            match Seen::find(b, after) {
                Some(seen) if !paras.is_empty() => vec![(seen.insert(paras), tidy(reason))],
                _ => Vec::new(),
            }
        }
        Reply::Lines(lines) => {
            let mut ops = Vec::new();
            for (key, paras) in lines {
                let (Some(seen), mut paras) = (Seen::find(b, key), checked(paras)) else { continue };
                if paras.is_empty() {
                    continue;
                }
                let rest = paras.split_off(1);
                let (element, text) = paras.remove(0);
                if text != seen.text || element.name() != seen.element || !rest.is_empty() {
                    ops.push((seen.rewrite(vec![text], Some(element)), String::new()));
                }
                if !rest.is_empty() {
                    ops.push((seen.insert(rest), String::new()));
                }
            }
            ops
        }
        _ => Vec::new(),
    };
    if ops.is_empty() {
        return 0;
    }
    let job = s.new_job();
    let n = ops.len();
    for (op, reason) in ops {
        s.suggest(job, feature, brain, op, reason);
    }
    n
}

/// Checked again here, whatever sa-ai let through: this is the last door before the page.
fn checked(paras: &[NewPara]) -> Vec<(Element, String)> {
    let one = |p: &NewPara| {
        let e = Element::from_name(&p.element).filter(|e| *e != Element::General)?;
        Some((e, tidy(&p.text))).filter(|x| !x.1.is_empty())
    };
    paras.iter().filter_map(one).collect()
}

/// A paragraph the AI was asked to work on, as it was when it was read.
struct Seen<'a> {
    id: Id,
    print: u64,
    element: &'a str,
    text: &'a str,
}

impl<'a> Seen<'a> {
    fn find(b: &'a Built, key: &str) -> Option<Seen<'a>> {
        if !b.request.targets.iter().any(|t| t == key) {
            return None;
        }
        let (id, print) = *b.keys.get(key)?;
        let p = b.request.scenes.iter().flat_map(|s| &s.pieces).find(|p| p.key == key)?;
        Some(Seen { id, print, element: &p.element, text: &p.text })
    }

    fn rewrite(&self, options: Vec<String>, element: Option<Element>) -> Op {
        let element = element.filter(|e| e.name() != self.element);
        Op::Rewrite { para: self.id, seen: self.print, seen_text: self.text.into(), options, chosen: 0, element }
    }

    fn insert(&self, paras: Vec<(Element, String)>) -> Op {
        Op::Insert { after: self.id, seen: self.print, paras }
    }
}
