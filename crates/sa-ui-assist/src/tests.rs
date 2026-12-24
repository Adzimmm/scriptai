use crate::fake::{Fake, fails, fake, needs, says};
use crate::hand::Hand;
use crate::send::State;
use crate::{Answer, Assistant, Event, talk, waiting::Item, waiting::Waiting, words};
use egui::{Context, Key, Modifiers, PointerButton};
use sa_ai::{Brain, Feature, Problem};
use sa_model::{Element, Pos, Project, Selection};
use sa_session::{Op, ReadList, Session};
use std::time::{Duration, Instant};

const ANSWER: &str = r#""answer":"In Scene 1.","evidence":[{"scene":"1","key":"","quote":"She's just tired."}]"#;
const REWRITE: &str = r#""rewrites":[{"key":"p1","options":["x"],"reason":""},{"key":"p9","options":["AINA drops the toolbox.","Down goes the toolbox."],"reason":"Shorter."}]"#;

fn assistant(f: &Fake) -> Assistant {
    Assistant::new(f.runner.clone(), Brain::Claude)
}

fn ask(a: &mut Assistant, s: &mut Session, f: Option<Feature>, message: &str) {
    a.tick(s, &Context::default());
    (a.feature, a.message) = (f, message.into());
    a.send(s, &Context::default(), false);
}

/// Until it has an answer, a question or a problem.
fn settle(a: &mut Assistant, s: &mut Session) {
    let t = Instant::now();
    while a.is_working() {
        assert!(t.elapsed().as_secs() < 20, "no answer");
        a.tick(s, &Context::default());
        std::thread::sleep(Duration::from_millis(3));
    }
}

fn given(f: &Fake, n: usize) -> String {
    std::fs::read_to_string(f.dir.join(format!("in{n}"))).unwrap_or_default()
}

fn suggest(s: &mut Session, para: usize, text: &str) -> u64 {
    let p = s.paras()[para].clone();
    let op = Op::Rewrite {
        para: p.id,
        seen: p.fingerprint(),
        seen_text: p.text.clone(),
        options: vec![text.into()],
        chosen: 0,
        element: None,
    };
    let job = s.new_job();
    s.suggest(job, Feature::Rewrite, Brain::Claude, op, String::new())
}

#[test]
fn a_question_and_its_evidence() {
    let f = fake(&says(ANSWER));
    let (mut a, mut s) = (assistant(&f), Session::sample());
    ask(&mut a, &mut s, None, "  Is the lamp dead? ");
    assert!(a.is_working() && a.message.is_empty());
    settle(&mut a, &mut s);
    let t = &a.turns[0];
    assert_eq!(
        (t.message.as_str(), t.sent.as_str()),
        ("Is the lamp dead?", "Sent: Scene 1 and summaries of other scenes.")
    );
    let Answer::Words { places, .. } = &t.answer else { panic!("words") };
    let i = s.index_of(places[0].para.unwrap()).unwrap();
    let sel = talk::quoted(&s, i, "SHE’S just tired.");
    assert_eq!(&s.paras()[i].text[sel.start().at..sel.end().at], "She's just tired.");
    // the next question takes this one along, a Rewrite does not
    ask(&mut a, &mut s, None, "Sure?");
    settle(&mut a, &mut s);
    assert!(given(&f, 2).contains("Is the lamp dead?"));
    assert_eq!(a.turns[1].sent, "Sent: Scene 1, summaries of other scenes and this conversation.");
    ask(&mut a, &mut s, Some(Feature::Rewrite), "");
    settle(&mut a, &mut s);
    assert!(!given(&f, 3).contains("Is the lamp dead?"));
}

#[test]
fn a_rewrite_only_waits_on_the_page() {
    let f = fake(&says(REWRITE));
    let (mut a, mut s) = (assistant(&f), Session::sample());
    let before = (s.revision(), s.paras().to_vec());
    ask(&mut a, &mut s, Some(Feature::Rewrite), "");
    settle(&mut a, &mut s);
    assert_eq!(a.turns[0].what, "Action, Scene 1");
    assert!(matches!(a.turns[0].answer, Answer::Left { count: 1, .. }));
    assert_eq!(s.suggestions().len(), 1);
    assert_eq!((s.revision(), s.paras().to_vec()), before);
    // a stray Return must not run it again
    assert_eq!(a.feature, None);
    a.send(&mut s, &Context::default(), false);
    assert!(!a.is_working());
}

#[test]
fn another_scene_goes_only_when_allowed() {
    let script = format!("if [ $n = 1 ]; then\n{}else\n{}fi", needs("2", "ZUL speaks there."), says(ANSWER));
    for allow in [true, false] {
        let f = fake(&script);
        let (mut a, mut s) = (assistant(&f), Session::sample());
        ask(&mut a, &mut s, None, "When?");
        settle(&mut a, &mut s);
        assert!(matches!(&a.state, State::Asks(q) if q.scenes[0].0 == "2" && q.big.is_none()));
        assert!(given(&f, 1).contains("clipboard") && !given(&f, 1).contains("gull"));
        // the writer went on in Scene 3 meanwhile: that is not what was asked about
        s.place_cursor(Pos::new(55, 3), false);
        let here = s.selection();
        a.answer_ask(allow, &mut s, &Context::default());
        assert_eq!(s.selection(), here);
        settle(&mut a, &mut s);
        let second = given(&f, 2);
        assert_eq!(second.contains("gull"), allow);
        assert!(second.contains("clipboard") && !second.contains("Fuse is fine"));
        let want = match allow {
            true => "Sent: Scene 1, Scene 2 (allowed) and summaries of other scenes.",
            false => "Sent: Scene 1 and summaries of other scenes. Not sent: Scene 2.",
        };
        assert_eq!(a.turns[0].sent, want);
    }
}

#[test]
fn it_may_ask_three_times() {
    // asks for scenes 2, 3, 4… for ever
    let ask_more = needs("$((n+1))", "").replace("<<'END'", "<<END");
    let f = fake(&format!("if [ $n -lt 5 ]; then\n{ask_more}else\n{}fi", says(ANSWER)));
    let mut p = Project::blank("many");
    p.paras.clear();
    for i in 1..=9 {
        for (e, t) in [(Element::SceneHeading, "INT. ROOM - DAY".into()), (Element::Action, format!("Line {i}."))] {
            let x = p.para(e, t);
            p.paras.push(x);
        }
    }
    let (mut a, mut s) = (assistant(&f), Session::new(p));
    ask(&mut a, &mut s, None, "When?");
    for _ in 0..3 {
        settle(&mut a, &mut s);
        assert!(matches!(a.state, State::Asks(_)));
        a.answer_ask(true, &mut s, &Context::default());
    }
    settle(&mut a, &mut s);
    // the fourth time nobody is asked and nothing more is sent
    assert!(!matches!(a.state, State::Asks(_)));
    let last = given(&f, 5);
    let scenes = last.split("\"summaries\"").next().unwrap();
    assert!(scenes.contains("Line 4.") && !scenes.contains("Line 5."));
}

#[test]
fn private_sends_nothing() {
    let f = fake(&says(ANSWER));
    let (mut a, mut s) = (assistant(&f), Session::sample());
    s.edit_side("Private", |x| x.settings.private = true);
    ask(&mut a, &mut s, None, "When?");
    assert!(!a.is_working() && !f.dir.join("runs").exists());
    // made Private while the AI waits for a yes
    let f = fake(&needs("2", ""));
    let (mut a, mut s) = (assistant(&f), Session::sample());
    ask(&mut a, &mut s, None, "When?");
    settle(&mut a, &mut s);
    s.edit_side("Private", |x| x.settings.private = true);
    a.answer_ask(true, &mut s, &Context::default());
    assert!(!a.is_working() && given(&f, 2).is_empty());
    assert_eq!(a.message, "When?");
    // the last door, with a request that was built before
    let f = fake(&says(ANSWER));
    let (mut a, mut s) = (assistant(&f), Session::sample());
    ask(&mut a, &mut s, None, "When?");
    let State::Working(w) = std::mem::take(&mut a.state) else { panic!("it works") };
    let w = *w;
    s.edit_side("Private", |x| x.settings.private = true);
    a.start(w.sent, w.built, &s, &Context::default());
    assert!(!a.is_working() && a.message == "When?");
}

#[test]
fn a_closed_script_takes_its_question_along() {
    let f = fake(&format!("sleep 5\n{}", says(ANSWER)));
    let (mut a, mut s) = (assistant(&f), Session::sample());
    ask(&mut a, &mut s, None, "When?");
    let mut other = Session::new(Project::blank("other"));
    a.tick(&mut other, &Context::default());
    assert!(!a.is_working() && a.turns.is_empty() && a.message.is_empty());
}

#[test]
fn the_message_comes_back() {
    let f = fake(&fails("Not logged in · Please run /login"));
    let (mut a, mut s) = (assistant(&f), Session::sample());
    a.read_all = true;
    ask(&mut a, &mut s, Some(Feature::Rewrite), "shorter, é ’ 🎬");
    // typed while it worked
    a.message = "and then?".into();
    settle(&mut a, &mut s);
    assert!(matches!(a.trouble.as_ref().unwrap().problem, Problem::SignedOut(Brain::Claude)));
    assert_eq!(a.message, "shorter, é ’ 🎬\nand then?");
    assert!(a.read_all && a.feature == Some(Feature::Rewrite));
    // Cancel gives it back too, and leaves no problem
    let f = fake("sleep 5");
    let mut a = assistant(&f);
    ask(&mut a, &mut s, None, "When?");
    a.stop();
    assert!(!a.is_working() && a.trouble.is_none() && a.message == "When?");
}

fn long() -> Session {
    let mut p = Project::blank("long");
    p.paras.clear();
    for i in 0..400 {
        let x = p.para(Element::SceneHeading, format!("INT. ROOM {i} - DAY"));
        p.paras.push(x);
        for _ in 0..3 {
            let x = p.para(Element::Action, "Rain hammers the windows and the lamp stays dark. ".repeat(4));
            p.paras.push(x);
        }
    }
    Session::new(p)
}

#[test]
fn a_lot_of_text_is_asked_about_first() {
    let f = fake(&says(ANSWER));
    let (mut a, mut s) = (assistant(&f), long());
    a.read_all = true;
    ask(&mut a, &mut s, None, "When?");
    assert!(matches!(&a.state, State::Big(b) if b.tokens > sa_ai::ASK_ABOVE));
    assert!(a.message == "When?" && !f.dir.join("runs").exists());
    // the count was for this question only
    a.message.push('!');
    a.check_big(&s);
    assert!(matches!(a.state, State::Idle));
    a.send(&mut s, &Context::default(), true);
    settle(&mut a, &mut s);
    assert!(given(&f, 1).contains("ROOM 399") && !a.read_all);
}

#[test]
fn a_lot_of_text_by_hand() {
    let f = fake(&says(ANSWER));
    let mut h = Hand::new(assistant(&f), long());
    h.size = egui::vec2(250.0, 400.0);
    h.a.focus();
    h.rest();
    h.text("When?");
    h.press("Read all, ");
    assert!(h.has("Will read: the full script, "));
    h.press("Send");
    assert!(h.has("This is a lot of text: about ") && !h.has("Read all"));
    h.check("a lot of text");
    // Return is not a yes
    h.key(Key::Enter, Modifiers::NONE);
    assert!(!h.a.is_working());
    h.press("Not now");
    assert!(h.a.message == "When?" && h.a.read_all && !f.dir.join("runs").exists());
    h.press("Send");
    h.press("Send anyway");
    h.settle();
    assert!(given(&f, 1).contains("ROOM 399") && h.has("Sent: the full script, "));
}

#[test]
fn the_waiting_list_agrees_with_the_session() {
    let mut s = Session::sample();
    let ids = [suggest(&mut s, 10, "a"), suggest(&mut s, 4, "b"), suggest(&mut s, 7, "c")];
    let mut w = Waiting::default();
    w.update(&s);
    assert_eq!(w.on_page.iter().map(|x| x.para).collect::<Vec<_>>(), [4, 7, 10]);
    assert_eq!((w.step(8, true), w.step(8, false)), (Some(10), Some(7)));
    assert_eq!((w.step(10, true), w.step(4, false)), (Some(4), Some(10)));
    s.place_cursor(Pos::new(7, 0), false);
    s.insert_text("X");
    s.select(Selection { anchor: Pos::new(3, 0), head: Pos::new(5, 0) });
    s.delete_selection("Delete");
    w.update(&s);
    let all: Vec<&Item> = w.on_page.iter().chain(&w.missing).collect();
    assert_eq!(all.len(), 3);
    for x in all {
        assert_eq!(x.standing, s.standing(s.suggestion(x.ids[0]).unwrap()));
        assert_eq!(x.para, s.index_of(s.suggestion(x.ids[0]).unwrap().target()).unwrap_or(0));
    }
    assert_eq!((w.ready().count(), w.outdated().count(), w.missing.len()), (1, 1, 1));
    s.reject(ids[0]);
    w.update(&s);
    assert_eq!(w.ready().count(), 0);
}

#[test]
fn reading_in_words() {
    let r = |scenes: &[&str], summaries, all| ReadList {
        scenes: scenes.iter().map(|x| x.to_string()).collect(),
        summaries,
        all,
        ..Default::default()
    };
    let say = |r: &ReadList, allowed: &[&str]| {
        words::reads(r, &allowed.iter().map(|x| x.to_string()).collect::<Vec<_>>(), false, 14)
    };
    assert_eq!(say(&r(&["1"], true, false), &[]), "Scene 1 and summaries of other scenes");
    assert_eq!(say(&r(&["2", "3"], true, false), &["3"]), "Scene 2, Scene 3 (allowed) and summaries of other scenes");
    assert_eq!(say(&r(&["1", "2", "3", "4", "7A", "9"], false, false), &[]), "Scenes 1–4, 7A and 9");
    assert_eq!(say(&r(&["0"], false, false), &[]), "the text so far");
    assert_eq!(say(&r(&["0"], true, false), &[]), "the text before the first scene and summaries of other scenes");
    assert_eq!(say(&r(&["1", "2"], false, true), &[]), "the full script, 14 pages");
    let mut c = r(&["1"], false, false);
    c.characters = vec!["AINA".into()];
    assert_eq!(say(&c, &[]), "Scene 1 and the profile of AINA");
    assert_eq!((words::tokens(52_301), words::elapsed(65)), ("53,000".into(), "1 min 5 s".into()));
}

fn drawn(f: &Fake) -> Hand {
    Hand::new(assistant(f), Session::sample())
}

#[test]
fn return_sends_and_shift_return_makes_a_line() {
    let f = fake("sleep 20");
    let mut h = drawn(&f);
    h.a.focus();
    h.rest();
    assert!(!h.can("Send"));
    h.text("a");
    assert!(h.can("Send"));
    h.key(Key::Enter, Modifiers::SHIFT);
    h.text("b");
    assert_eq!((h.a.message.as_str(), h.a.is_working()), ("a\nb", false));
    h.key(Key::Enter, Modifiers::NONE);
    assert!(h.a.is_working() && h.a.message.is_empty());
    // the next message can be typed at once
    h.text("and");
    assert_eq!(h.a.message, "and");
    h.key(Key::Enter, Modifiers::NONE);
    assert_eq!(h.a.message, "and");
    h.key(Key::Escape, Modifiers::NONE);
    assert!(!h.a.is_working());
    assert_eq!(h.a.message, "a\nb\nand");
}

#[test]
fn esc_elsewhere_is_not_ours() {
    let f = fake("sleep 20");
    let mut h = drawn(&f);
    ask(&mut h.a, &mut h.s, None, "When?");
    h.rest();
    h.key(Key::Escape, Modifiers::NONE);
    assert!(h.a.is_working());
    // one that closes a menu does nothing else
    suggest(&mut h.s, 8, "Two.");
    h.s.place_cursor(Pos::new(8, 0), false);
    h.s.insert_text("X");
    h.a.focus();
    h.rest();
    h.click("Action, Scene 1.", PointerButton::Secondary);
    // the row has a small button with the same name
    let menu = |h: &Hand| h.seen.iter().any(|x| x.name == "Ask again" && x.rect.width() > 100.0);
    assert!(menu(&h));
    // the keyboard goes into the menu, which lies over this panel
    h.key(Key::Tab, Modifiers::NONE);
    h.key(Key::Escape, Modifiers::NONE);
    assert!(h.a.is_working() && !menu(&h));
    h.a.focus();
    h.rest();
    h.key(Key::Escape, Modifiers::NONE);
    assert!(!h.a.is_working());
}

#[test]
fn accept_all_leaves_the_changed_ones() {
    let f = fake("exit 1");
    let mut h = drawn(&f);
    suggest(&mut h.s, 4, "One.");
    let old = suggest(&mut h.s, 8, "Two.");
    suggest(&mut h.s, 10, "Three.");
    h.s.place_cursor(Pos::new(8, 0), false);
    h.s.insert_text("X");
    h.rest();
    assert!(h.has("2 suggestions waiting") && h.has("Action, Scene 1. Changed after the AI read it"));
    h.press("Accept all");
    assert_eq!(h.s.suggestions().len(), 3, "it asks first");
    h.press("Cancel");
    assert_eq!(h.s.suggestions().len(), 3);
    h.press("Accept all");
    let id = [4, 8, 10].map(|i| h.s.paras()[i].id);
    h.press("Accept the other 2");
    assert!(matches!(h.events[..], [Event::Reveal]));
    assert_eq!(h.s.suggestions().iter().map(|x| x.id).collect::<Vec<_>>(), [old]);
    let text = |i: usize| h.s.project().find(id[i]).unwrap().text.clone();
    assert_eq!((text(0), text(2)), ("One.".into(), "Three.".into()));
    assert!(text(1).starts_with("XAINA"));
    // one Undo takes both back
    h.s.undo();
    assert_eq!(h.s.project().find(id[0]).unwrap().text, "Pak Man, is the big lamp dead?");
}

#[test]
fn going_through_them_and_rejecting_them() {
    let f = fake("exit 1");
    let mut h = drawn(&f);
    for i in [4, 10, 33] {
        suggest(&mut h.s, i, "x");
    }
    h.rest();
    let before = h.s.paras().to_vec();
    for want in [10, 33, 4] {
        h.press("Next suggestion");
        assert_eq!(h.s.cursor().para, want);
    }
    h.press("Previous suggestion");
    assert_eq!((h.s.cursor().para, h.events.len()), (33, 4));
    h.press("Reject all");
    assert!(h.s.suggestions().is_empty() && h.s.paras() == before && !h.has("Next suggestion"));
}

/// Clean Up Text cuts this line in two: a new wording and an insertion on one paragraph.
#[test]
fn the_halves_of_a_line_stay_together() {
    let lines = r#""lines":[{"key":"p1","paras":[{"element":"Character","text":"AINA"},{"element":"Dialogue","text":"Is it dead?"}]}]"#;
    let f = fake(&says(lines));
    for accept in [true, false] {
        let mut p = Project::blank("raw");
        p.paras = ["AINA: Is it dead?", "Rain."].map(|t| p.para(Element::Action, t)).into();
        let mut h = Hand::new(assistant(&f), Session::new(p));
        ask(&mut h.a, &mut h.s, Some(Feature::CleanUp), "");
        h.settle();
        assert_eq!(h.s.suggestions().len(), 2);
        assert!(h.has("1 suggestion waiting") && h.has("1 suggestion is on the page."));
        h.press(if accept { "Accept" } else { "Reject" });
        let text: Vec<&str> = h.s.paras().iter().map(|p| p.text.as_str()).collect();
        match accept {
            true => assert_eq!(text, ["AINA", "Is it dead?", "Rain."]),
            false => assert_eq!(text, ["AINA: Is it dead?", "Rain."]),
        }
        assert!(h.s.suggestions().is_empty() && h.has("It left 1 suggestion."));
    }
}

#[test]
fn left_over_ones_are_copied_and_removed() {
    let f = fake("exit 1");
    let mut h = drawn(&f);
    suggest(&mut h.s, 8, "Down goes the toolbox.");
    suggest(&mut h.s, 10, "Tomorrow.");
    h.s.select(Selection { anchor: Pos::new(7, 3), head: Pos::new(9, 0) });
    h.s.delete_selection("Delete");
    h.rest();
    let row = "Down goes the toolbox. Its paragraph was deleted";
    h.point_at(row);
    h.press("Copy");
    assert_eq!(h.copied, "Down goes the toolbox.");
    h.point_at(row);
    h.press("Remove");
    assert!(!h.has(row) && h.has("1 suggestion waiting"));
}

#[test]
fn ask_again_fills_the_box_and_sends_nothing() {
    let f = fake(&says(REWRITE));
    let mut h = drawn(&f);
    ask(&mut h.a, &mut h.s, Some(Feature::Rewrite), "shorter");
    h.settle();
    h.s.insert_text("Now ");
    h.s.place_cursor(Pos::new(0, 0), false);
    h.rest();
    h.point_at("Action, Scene 1. Changed");
    h.press("Ask again");
    assert_eq!((h.a.message.as_str(), h.a.feature, h.s.cursor().para), ("shorter", Some(Feature::Rewrite), 8));
    assert!(matches!(h.events[..], [Event::Reveal]) && !h.a.is_working() && given(&f, 2).is_empty());
}

#[test]
fn allow_and_no() {
    let script = format!("if [ $n = 1 ]; then\n{}else\n{}fi", needs("2", "ZUL speaks there."), says(ANSWER));
    for (button, sent) in [("Allow", true), ("No", false)] {
        let f = fake(&script);
        let mut h = drawn(&f);
        ask(&mut h.a, &mut h.s, None, "When?");
        h.settle();
        assert!(h.has("Claude asks to read Scene 2.") && h.has("ZUL speaks there."));
        assert!(!h.can("Send") && given(&f, 2).is_empty(), "nothing goes before the writer answers");
        h.press(button);
        h.settle();
        assert_eq!(given(&f, 2).contains("gull"), sent);
        assert!(h.has(if sent { "Sent: Scene 1, Scene 2 (allowed)" } else { "Sent: Scene 1 and summaries" }));
    }
}

#[test]
fn evidence_leads_to_the_line() {
    let quote = r#""answer":"In Scene 1.","evidence":[{"scene":"1","key":"","quote":"She’s just tired."}]"#;
    let f = fake(&says(quote));
    let mut h = drawn(&f);
    ask(&mut h.a, &mut h.s, None, "When?");
    h.settle();
    let row = "Scene 1, page 1. PAK MAN: “She’s just tired.”";
    h.press(row);
    let sel = h.s.selection();
    assert_eq!(&h.s.paras()[7].text[sel.start().at..sel.end().at], "She's just tired.");
    assert!(sel.start().para == 7 && matches!(h.events[..], [Event::Reveal]));
    h.press("Copy");
    assert_eq!(h.copied, "In Scene 1.\nScene 1, page 1. PAK MAN: “She’s just tired.”");
    let marks = h.s.paras()[7].marks.len();
    h.press("Make a Note");
    assert_eq!(h.s.paras()[7].marks.len(), marks + 1);
    assert!(h.has("Note added") && !h.can("Note added"));
    // undone: it can be made again
    h.s.undo();
    h.rest();
    assert!(h.can("Make a Note"));
    // the line is gone
    h.s.select(Selection { anchor: Pos::new(6, 0), head: Pos::new(8, 0) });
    h.s.delete_selection("Delete");
    h.rest();
    assert!(h.has("Scene 1, no longer there") && !h.can("Scene 1, no longer there"));
}

/// What stands only in a scene's summary is not a line of the script.
#[test]
fn a_quote_from_a_summary_says_so() {
    let f =
        fake(&says(r#""answer":"In Scene 3.","evidence":[{"scene":"3","key":"","quote":"finds out why it died"}]"#));
    let mut h = drawn(&f);
    ask(&mut h.a, &mut h.s, None, "When?");
    h.settle();
    h.press("Scene 3, summary. “finds out why it died”");
    assert_eq!((h.s.cursor().para, h.s.selection().is_empty()), (h.s.scenes()[2].paras.start, true));
}

/// A Scene Heading right above this paragraph.
fn new_scene(s: &mut Session, above: usize) {
    s.place_cursor(Pos::new(above - 1, s.paras()[above - 1].text.len()), false);
    s.enter();
    s.set_element(Element::SceneHeading);
    s.insert_text("int. boat - night");
}

/// The writer goes on writing while the question waits.
#[test]
fn the_script_changes_while_it_asks() {
    let f = fake(&format!("if [ $n = 1 ]; then\n{}else\n{}fi", needs("3", ""), says(ANSWER)));
    let mut h = drawn(&f);
    ask(&mut h.a, &mut h.s, None, "When?");
    h.settle();
    assert!(h.has("Claude asks to read Scene 3."));
    // a new scene above it: the same scene is meant, under its new number
    let jetty = h.s.scenes()[1].paras.start;
    new_scene(&mut h.s, jetty);
    h.rest();
    assert_eq!(h.s.scenes().len(), 4);
    assert!(h.has("Claude asks to read Scene 4.") && !h.has("Claude asks to read Scene 3."));
    h.press("Allow");
    h.settle();
    assert!(given(&f, 2).contains("Fuse is fine") && !given(&f, 2).contains("gull"));
    assert!(h.has("Sent: Scene 1, Scene 4 (allowed)"));
}

/// The line that was asked about now stands in a scene that was not on the list.
#[test]
fn a_new_scene_is_not_sent_behind_the_writers_back() {
    let f = fake(&needs("3", ""));
    let mut h = drawn(&f);
    ask(&mut h.a, &mut h.s, None, "When?");
    h.settle();
    // cut Scene 1 in two above the cursor's line
    let i = h.s.cursor().para;
    new_scene(&mut h.s, i);
    h.rest();
    assert_eq!(h.s.scenes().len(), 4);
    h.press("No");
    h.settle();
    assert!(given(&f, 2).is_empty() && h.a.message == "When?");
    assert!(h.has("It did not work") && h.has("The text it was working on has changed."));
}

#[test]
fn problems_and_what_to_do() {
    let f = fake(&format!(
        "if [ $n = 1 ]; then\n{}\nfi\n{}",
        fails("You've hit your weekly limit · resets Dec 26, 2:30am"),
        says(ANSWER)
    ));
    let mut h = drawn(&f);
    ask(&mut h.a, &mut h.s, None, "When?");
    h.settle();
    assert!(h.has("Claude's limit is used up") && h.has("Opens again: 26 Dec 02:30."));
    h.press("Switch to ChatGPT");
    assert!(h.a.brain == Brain::ChatGpt && !h.a.is_working() && given(&f, 2).is_empty());
    assert!(h.has("ChatGPT is not on this Mac") && h.a.message == "When?");
    // back by hand, and once more
    h.press("ChatGPT");
    h.press("Claude");
    assert!(h.a.brain == Brain::Claude && h.a.trouble.is_none() && !h.a.is_working());
    h.press("Send");
    h.settle();
    assert!(h.has("In Scene 1.") && h.a.message.is_empty());

    let f = fake(&format!(
        "if [ $n = 1 ]; then\n{}\nfi\n{}",
        fails("Unable to connect to API (ConnectionRefused)"),
        says(ANSWER)
    ));
    let mut h = drawn(&f);
    ask(&mut h.a, &mut h.s, None, "When?");
    h.settle();
    assert!(h.has("No internet") && h.a.message == "When?");
    h.press("Try again");
    h.settle();
    assert!(h.has("In Scene 1.") && h.a.trouble.is_none());

    let f = fake(&format!("if [ $n = 1 ]; then\n{}\nfi\n{}", fails("Not logged in · Please run /login"), says(ANSWER)));
    let mut h = drawn(&f);
    ask(&mut h.a, &mut h.s, None, "When?");
    h.settle();
    assert!(h.has("Not signed in to Claude"));
    h.press("Sign in");
    assert!(h.has("Signing in to Claude") && !h.has("Sign in ") && h.a.message == "When?");
    h.press("Try again");
    h.settle();
    assert!(h.has("In Scene 1.") && h.a.trouble.is_none());
}

#[test]
fn private_is_one_text_and_a_link() {
    let f = fake(&says(ANSWER));
    let mut h = drawn(&f);
    h.a.message = "When?".into();
    h.s.edit_side("Private", |x| x.settings.private = true);
    h.rest();
    assert_eq!(h.seen.iter().filter(|x| x.on).count(), 1);
    h.a.focus();
    h.key(Key::Enter, Modifiers::NONE);
    h.press("Change in Script Info…");
    assert!(matches!(h.events[..], [Event::OpenPrivate]) && !f.dir.join("runs").exists());
}

#[test]
fn features_are_chosen_by_hand() {
    let f = fake(&says(REWRITE));
    let mut h = drawn(&f);
    // Rewrite says what it needs, and cannot be sent without it
    h.s.place_cursor(Pos::new(3, 0), false);
    h.press("Rewrite");
    assert!(h.has("Rewrite. Select Dialogue or Action first") && !h.can("Send"));
    h.s.place_cursor(Pos::new(8, 0), false);
    h.rest();
    assert!(h.find("Rewrite. Action, Scene 1").unwrap().chosen && h.can("Send"));
    // the cursor is in the box
    h.text("shorter");
    h.press("Send");
    h.settle();
    assert_eq!((h.s.suggestions().len(), h.a.feature), (1, None));
    // Clean Up Text reads the chosen lines and nothing else
    h.press("Ask the Script");
    h.press("Clean Up Text");
    assert!(h.has("Will read: 29 paragraphs, Scene 1") && !h.has("Read all"));
    h.s.select(Selection { anchor: Pos::new(1, 0), head: Pos::new(2, 9) });
    h.rest();
    assert!(h.has("Will read: 2 paragraphs, Scene 1"));
    h.press("Clean Up Text");
    h.press("Continue");
    assert!(h.has("After Action, Scene 1") && h.can("Read all, 3 pages"));
}

/// In every state and at every width: names, and nothing outside the panel.
#[test]
fn everything_has_a_name_and_a_place() {
    let much = ANSWER.replace("In Scene 1.", &"They want the same thing and cannot say it. ".repeat(80));
    let states = [
        ("answer", says(ANSWER)),
        ("long", says(&much)),
        ("asks", needs("3", "The summary does not say whether ZUL comes back.")),
        ("working", "sleep 5".into()),
        ("offline", fails("Unable to connect to API (ConnectionRefused)")),
        ("quota", fails("You've hit your weekly limit · resets Dec 26, 2:30am")),
        ("signed out", fails("Not logged in · Please run /login")),
    ];
    for (name, script) in states {
        let f = fake(&script);
        // the app's window is never lower than 480 points
        for (w, tall) in [(250.0, 748.0), (270.0, 748.0), (420.0, 748.0), (270.0, 400.0), (250.0, 400.0)] {
            let mut h = drawn(&f);
            h.size = egui::vec2(w, tall);
            for i in [4, 8, 10, 13, 24, 25] {
                suggest(&mut h.s, i, "x");
            }
            h.s.select(Selection { anchor: Pos::new(23, 0), head: Pos::new(26, 0) });
            h.s.delete_selection("Delete");
            h.s.place_cursor(Pos::new(13, 0), false);
            h.s.insert_text("X");
            h.s.place_cursor(Pos::new(8, 0), false);
            h.s.insert_text("X");
            h.a.message = "Keep the rain, the lantern and the oil on the floor. ".repeat(3);
            h.rest();
            h.check("empty");
            assert!(h.has("2 suggestions waiting") && h.has("Action, Scene 1. Changed after"));
            ask(&mut h.a, &mut h.s, None, "When does ZUL learn that the lamp is broken?");
            h.frame(Vec::new());
            if name != "working" {
                h.settle();
            }
            h.rest();
            h.check(name);
        }
    }
}
