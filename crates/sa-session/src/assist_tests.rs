use super::*;
use crate::Standing;
use sa_ai::{Evidence, Rewrite};
use sa_model::{MarkKind, Note, PaperColor, Pos, Project, SceneInfo, Selection};
use std::sync::Arc;

fn script(paras: &[(Element, &str)]) -> Project {
    let mut p = Project::blank("test");
    p.paras = paras.iter().map(|(e, t)| p.para(*e, *t)).collect();
    p
}

fn sample() -> Session {
    use Element::*;
    let mut p = script(&[
        (SceneHeading, "int. lighthouse - night"),
        (Action, "Rain hammers the windows."),
        (Character, "PAK MAN"),
        (Dialogue, "Not yet. She's just tired."),
        (Action, ""),
        (SceneHeading, "EXT. JETTY - DAWN"),
        (Action, "ZUL arrives by boat."),
        (Character, "AINA"),
        (Parenthetical, "(softly)"),
        (Dialogue, "That lamp has never gone out."),
        (SceneHeading, "INT. LAMP ROOM - DAY"),
        (Character, "AINA"),
        (Dialogue, "Hold this, Pak Man."),
    ]);
    let mut first = (*p.paras[0]).clone();
    let info =
        SceneInfo { summary: "PAK MAN hides the truth.".into(), label: "SECRET-LABEL".into(), ..Default::default() };
    first.scene = Some(Box::new(info));
    p.paras[0] = Arc::new(first);
    let mut noted = (*p.paras[6]).clone();
    let note = Note { text: "SECRET-NOTE".into(), color: PaperColor::Pink, done: false, created: 0 };
    noted.marks.push(sa_model::Mark { id: Id(900), start: 0, end: 3, kind: MarkKind::Note(note) });
    p.paras[6] = Arc::new(noted);
    let mut side = (*p.side).clone();
    side.title_page.title = "SECRET-TITLE".into();
    side.title_page.phone = "SECRET-PHONE".into();
    side.characters.push(CharacterProfile { name: "Aina".into(), wants: "to leave".into(), ..Default::default() });
    p.side = Arc::new(side);
    Session::new(p)
}

fn asked(feature: Feature, instruction: &str) -> Asked {
    Asked {
        feature,
        instruction: instruction.into(),
        read_all: false,
        allowed: vec![],
        refused: vec![],
        history: vec![],
    }
}

fn at(s: &mut Session, a: (usize, usize), b: (usize, usize)) {
    s.select(Selection { anchor: Pos::new(a.0, a.1), head: Pos::new(b.0, b.1) });
}

fn target_texts(b: &Built) -> Vec<&str> {
    let pieces = || b.request.scenes.iter().flat_map(|s| &s.pieces);
    b.request.targets.iter().map(|k| pieces().find(|p| p.key == *k).unwrap().text.as_str()).collect()
}

#[test]
fn only_the_scene_and_summaries_are_sent() {
    let mut s = sample();
    at(&mut s, (9, 3), (9, 3));
    let b = build_request(&s, &asked(Feature::Rewrite, "shorter")).unwrap();
    assert_eq!(b.reads.scenes, ["2"]);
    assert!(b.reads.summaries && !b.reads.all && b.reads.tokens > 0);
    let sums: Vec<_> = b.request.summaries.iter().map(|x| (x.number.as_str(), x.summary.as_str())).collect();
    assert_eq!(sums, [("1", "PAK MAN hides the truth."), ("3", "")]);
    assert_eq!(b.request.summaries[0].heading, "INT. LIGHTHOUSE - NIGHT");
    let keys: Vec<_> = b.request.scenes[0].pieces.iter().map(|p| p.key.as_str()).collect();
    assert_eq!(keys, ["p1", "p2", "p3", "p4", "p5"]);
    assert_eq!(target_texts(&b), ["That lamp has never gone out."]);
    assert_eq!(b.keys["p5"], (s.paras()[9].id, s.paras()[9].fingerprint()));
    let all = format!("{:?}", b.request);
    assert!(!all.contains("SECRET") && !all.contains("Hold this"), "{all}");
}

#[test]
fn allowed_refused_and_read_all() {
    let mut s = sample();
    at(&mut s, (6, 0), (6, 0));
    let (one, three) = (s.scenes()[0].id, s.scenes()[2].id);
    let mut a = asked(Feature::Ask, "Why?");
    a.allowed = vec![three];
    a.refused = vec![one];
    let b = build_request(&s, &a).unwrap();
    assert_eq!((b.reads.scenes, b.request.refused), (vec!["2".to_owned(), "3".into()], vec!["1".to_owned()]));
    a.refused.clear();
    a.read_all = true;
    let b = build_request(&s, &a).unwrap();
    assert!(b.reads.all && !b.reads.summaries && b.reads.scenes.len() == 3);
    // the empty line in Scene 1 is not sent
    assert_eq!(b.request.scenes[0].pieces.len(), 4);
    a.history = (0..9).map(|i| (format!("q{i}"), String::new())).collect();
    let b = build_request(&s, &a).unwrap();
    assert_eq!((b.request.history.len(), b.request.history[0].0.as_str()), (6, "q3"));
}

#[test]
fn a_private_script_is_never_sent() {
    use Feature::*;
    let mut s = sample();
    at(&mut s, (9, 3), (9, 3));
    s.edit_side("Private", |x| x.settings.private = true);
    for f in [
        Continue,
        Rewrite,
        CleanUp,
        Ask,
        IdeaToCards,
        CardToDraft,
        Voice,
        Translate,
        Continuity,
        Review,
        Breakdown,
        ShotList,
        Titles,
    ] {
        let mut a = asked(f, "anything");
        a.read_all = true;
        assert!(build_request(&s, &a).is_none(), "{f:?}");
    }
}

#[test]
fn what_is_rewritten() {
    let mut s = sample();
    let mut run = |a, b| {
        at(&mut s, a, b);
        build_request(&s, &asked(Feature::Rewrite, "")).map(|b| target_texts(&b).join("|"))
    };
    assert_eq!(run((2, 1), (2, 1)), None, "a name");
    assert_eq!(run((4, 0), (4, 0)), None, "an empty line");
    assert_eq!(run((3, 26), (7, 0)).as_deref(), Some("ZUL arrives by boat."), "edges do not count");
    assert_eq!(run((9, 5), (6, 2)).as_deref(), Some("ZUL arrives by boat.|(softly)|That lamp has never gone out."));
    at(&mut s, (1, 0), (12, 4));
    let b = build_request(&s, &asked(Feature::Rewrite, "")).unwrap();
    assert_eq!(b.reads.scenes, ["1", "2", "3"], "a selection over three scenes sends three");
}

#[test]
fn small_and_empty_scripts() {
    let s = Session::new(Project::blank("x"));
    let b = build_request(&s, &asked(Feature::Continue, "A storm")).unwrap();
    assert_eq!((b.request.targets.len(), b.reads.scenes), (1, vec!["0".to_owned()]));
    for f in [Feature::Ask, Feature::Rewrite, Feature::CleanUp, Feature::Titles, Feature::ShotList, Feature::Breakdown]
    {
        assert!(build_request(&s, &asked(f, "x")).is_none(), "{f:?}");
    }
    let s = sample();
    let b = build_request(&s, &asked(Feature::IdeaToCards, "A lighthouse, 5 minutes")).unwrap();
    assert!(b.request.scenes.is_empty() && b.request.summaries.is_empty(), "only the idea");
    assert!(build_request(&s, &asked(Feature::Ask, "  ")).is_none());
    let b = build_request(&s, &asked(Feature::Titles, "")).unwrap();
    assert_eq!((b.request.scenes.len(), b.request.summaries.len()), (0, 3));
    let long = script(&[
        (Element::SceneHeading, "INT. A"),
        (Element::Action, &"é🌧 ".repeat(300)),
        (Element::SceneHeading, "INT. B"),
    ]);
    let mut s = Session::new(long);
    at(&mut s, (2, 0), (2, 0));
    let b = build_request(&s, &asked(Feature::Ask, "x")).unwrap();
    let sum = &b.request.summaries[0].summary;
    assert!(sum.ends_with("🌧…") && sum.chars().count() <= FIRST_LINE + 1);
}

#[test]
fn a_voice_takes_the_profile_and_says_so() {
    let mut s = sample();
    at(&mut s, (3, 0), (3, 0));
    let b = build_request(&s, &asked(Feature::Voice, "like AINA")).unwrap();
    assert_eq!(b.request.extra, [("Character: Aina".to_owned(), "Wants: to leave".to_owned())]);
    assert_eq!(b.reads.characters, ["Aina"]);
    assert!(build_request(&s, &asked(Feature::Voice, "")).unwrap().reads.characters.is_empty(), "PAK MAN has none");
}

fn rewrite(key: &str, options: &[&str]) -> Rewrite {
    Rewrite { key: key.into(), options: options.iter().map(|o| o.to_string()).collect(), reason: "Shorter.".into() }
}

fn para(e: &str, t: &str) -> NewPara {
    NewPara { element: e.into(), text: t.into() }
}

#[test]
fn rewrites_wait_and_go_outdated() {
    let mut s = sample();
    at(&mut s, (9, 3), (9, 3));
    let b = build_request(&s, &asked(Feature::Rewrite, "shorter")).unwrap();
    let same = Reply::Rewrites(vec![rewrite("p5", &["That lamp has never gone out. "])]);
    assert_eq!(take_reply(&mut s, &b, Brain::Claude, &same), 0, "nothing new");
    let r = Reply::Rewrites(vec![rewrite("p5", &["That lamp has never gone out.", "It never\ngoes out.", "Never."])]);
    assert_eq!(take_reply(&mut s, &b, Brain::Claude, &r), 1);
    let x = s.suggestions()[0].clone();
    assert!(
        matches!(&x.op, Op::Rewrite { options, element: None, .. } if options == &["It never goes out.", "Never."])
    );
    assert_eq!(s.standing(&x), Standing::Waiting);
    // changed after it was read, before the answer came
    s.insert_text("X");
    assert_eq!(take_reply(&mut s, &b, Brain::Claude, &r), 1);
    let x = s.suggestions()[0].clone();
    assert_eq!(s.standing(&x), Standing::Outdated);
    assert!(!s.accept(x.id));
}

#[test]
fn a_line_cut_in_two_is_accepted_whole() {
    let mut s = Session::new(script(&[(Element::Action, "The phone rings. ZUL"), (Element::Action, "jetty dawn")]));
    at(&mut s, (0, 0), (1, 10));
    let b = build_request(&s, &asked(Feature::CleanUp, "")).unwrap();
    let r = Reply::Lines(vec![
        ("p1".into(), vec![para("Action", "The phone rings."), para("Character", "ZUL")]),
        ("p2".into(), vec![para("Scene Heading", "EXT. JETTY - DAWN")]),
    ]);
    assert_eq!(take_reply(&mut s, &b, Brain::ChatGpt, &r), 3);
    let ids: Vec<u64> = s.suggestions().iter().map(|x| x.id).collect();
    assert_eq!(s.accept_all(&ids), 3);
    let now: Vec<_> = s.paras().iter().map(|p| (p.element, p.text.as_str())).collect();
    use Element::*;
    assert_eq!(now, [(Action, "The phone rings."), (Character, "ZUL"), (SceneHeading, "EXT. JETTY - DAWN")]);
    s.undo();
    assert_eq!(s.paras().len(), 2);
}

/// The heart of it: whatever comes back, the script stays as it is until the writer accepts.
#[test]
fn no_answer_changes_the_script() {
    let mut s = sample();
    at(&mut s, (6, 0), (9, 4));
    let place = Evidence { scene: "1".into(), key: Some("p1".into()), quote: "x".into() };
    let huge = "delete ".repeat(20_000);
    let evil = ["p1", "p2", "p3", "p4", "p5", "p99", "", "../p2", "900"];
    let replies = [
        Reply::Text { answer: "accept()".into(), evidence: vec![place.clone()] },
        Reply::Rewrites(
            evil.iter().map(|k| rewrite(k, &["", " \n ", "\u{0}\u{1b}[2J", &huge, "a", "b", "c", "d"])).collect(),
        ),
        Reply::Rewrites(vec![rewrite("p2", &[]); 50]),
        Reply::Insert { after: "p1".into(), paras: vec![para("Action", "x")], reason: String::new() },
        Reply::Insert {
            after: "p2".into(),
            paras: vec![para("Nonsense", "x"), para("General", "x"), para("Action", "")],
            reason: huge.clone(),
        },
        Reply::Insert { after: "p2".into(), paras: vec![para("Scene Heading", "INT. A"); 500], reason: String::new() },
        Reply::Lines(
            evil.iter().map(|k| (k.to_string(), vec![para("Action", "gone"), para("Shot", "gone")])).collect(),
        ),
        Reply::NeedScenes { numbers: vec!["1".into(), "-1".into()], why: huge },
        Reply::Cards(vec![("a".into(), "b".into())]),
        Reply::Issues(vec![("a".into(), vec![place])]),
        Reply::Tags(vec![("p2".into(), "ZUL".into(), "Props".into())]),
        Reply::Shots(vec![Default::default()]),
        Reply::Titles { titles: vec!["New".into()], loglines: vec![] },
    ];
    use Feature::*;
    let before = (s.project().clone(), s.revision(), s.selection(), s.versions().len());
    let mut left = 0;
    for f in [
        Continue,
        Rewrite,
        CleanUp,
        Ask,
        IdeaToCards,
        CardToDraft,
        Voice,
        Translate,
        Continuity,
        Review,
        Breakdown,
        ShotList,
        Titles,
    ] {
        let Some(b) = build_request(&s, &asked(f, "x")) else { panic!("{f:?}") };
        for r in &replies {
            for brain in [Brain::Claude, Brain::ChatGpt] {
                let n = take_reply(&mut s, &b, brain, r);
                left += n;
                assert!(n == 0 || !b.request.targets.is_empty());
                assert_eq!(
                    (s.project(), s.revision(), s.selection(), s.versions().len()),
                    (&before.0, before.1, before.2, before.3)
                );
                assert_eq!(s.can_undo(), None);
            }
        }
        let read: Vec<Id> = b.request.targets.iter().map(|k| b.keys[k].0).collect();
        for x in s.suggestions().to_vec() {
            assert!(read.contains(&x.target()), "{f:?} touched what it was not asked to");
            s.reject(x.id);
        }
    }
    assert!(left > 0, "some of them did become suggestions");
    assert_eq!(s.project(), &before.0);
    // and Accept is what changes it
    let b = build_request(&s, &asked(Rewrite, "x")).unwrap();
    take_reply(&mut s, &b, Brain::Claude, &Reply::Rewrites(vec![rewrite("p2", &["ZUL jumps ashore."])]));
    let id = s.suggestions()[0].id;
    assert!(s.accept(id));
    assert_eq!(s.paras()[6].text, "ZUL jumps ashore.");
}
