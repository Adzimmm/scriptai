use crate::{Did, Find, Op, Session, Standing, Step, Unit};
use sa_ai::{Brain, Feature};
use sa_model::{Element, Pos, Selection, Style, Template};

fn kinds(s: &Session) -> Vec<(Element, &str)> {
    s.paras().iter().map(|p| (p.element, p.text.as_str())).collect()
}

/// The blueprint's own walk through one scene, typed key by key.
#[test]
fn writes_a_scene_with_return_and_tab() {
    use Element::*;
    let mut s = Session::from_template(Template::Blank);
    s.insert_text("int. ");
    assert_eq!(s.element(), SceneHeading, "int. makes a Scene Heading");
    s.insert_text("lighthouse - night");
    assert_eq!(s.enter(), Did::Edited);
    s.insert_text("AINA climbs the iron stairs.");
    s.enter();
    s.tab();
    assert_eq!(s.element(), Character);
    s.insert_text("aina");
    s.enter();
    assert_eq!(s.element(), Dialogue);
    s.insert_text("That lamp has never gone out.");
    s.tab();
    assert_eq!((s.element(), s.para().text.as_str(), s.cursor().at), (Parenthetical, "()", 1));
    s.insert_text("whispering");
    s.enter();
    assert_eq!(s.element(), Dialogue);
    assert_eq!(s.enter(), Did::OpenElementMenu, "Return on an empty line");
    s.insert_text("Not once.");
    s.enter();
    assert_eq!(
        kinds(&s),
        vec![
            (SceneHeading, "int. lighthouse - night"),
            (Action, "AINA climbs the iron stairs."),
            (Character, "aina"),
            (Dialogue, "That lamp has never gone out."),
            (Parenthetical, "(whispering)"),
            (Dialogue, "Not once."),
            (Action, ""),
        ]
    );
    assert_eq!(s.paras()[0].shown(), "INT. LIGHTHOUSE - NIGHT");
    // back to nothing, and forward again
    let end = kinds(&s).len();
    while s.undo() {}
    assert_eq!(kinds(&s), vec![(Action, "")]);
    while s.redo() {}
    assert_eq!(kinds(&s).len(), end);
}

#[test]
fn undo_takes_back_only_the_change_of_type() {
    let mut s = Session::from_template(Template::Blank);
    for c in "ext. ".chars() {
        s.insert_text(&c.to_string());
    }
    assert_eq!(s.element(), Element::SceneHeading);
    s.undo();
    assert_eq!((s.element(), s.para().text.as_str()), (Element::Action, "ext. "));
    s.insert_text("x");
    assert_eq!(s.element(), Element::Action, "the writer took it back");
}

#[test]
fn typing_is_one_undo_step() {
    let mut s = Session::from_template(Template::Blank);
    for c in "Hujan lebat.".chars() {
        s.insert_text(&c.to_string());
    }
    assert_eq!(s.para().text, "Hujan lebat.");
    s.undo();
    assert_eq!(s.para().text, "");
    s.redo();
    assert_eq!(s.para().text, "Hujan lebat.");
}

fn sample() -> Session {
    let mut s = Session::from_template(Template::Blank);
    let mut p = s.project().clone();
    use Element::*;
    p.paras = [
        (SceneHeading, "INT. LIGHTHOUSE - NIGHT"),
        (Action, "Rain hammers the windows."),
        (Character, "PAK MAN"),
        (Dialogue, "Not yet. She's just tired."),
        (SceneHeading, "EXT. JETTY - DAWN"),
        (Action, "ZUL arrives by boat."),
        (SceneHeading, "INT. LAMP ROOM - DAY"),
        (Character, "AINA"),
        (Dialogue, "Hold this, Pak Man."),
    ]
    .into_iter()
    .map(|(e, t)| p.para(e, t))
    .collect();
    s = Session::new(p);
    s
}

#[test]
fn backspace_joins_and_removes_lines() {
    let mut s = sample();
    s.select(Selection::at(Pos::new(3, 0)));
    s.backspace(Unit::Letter);
    assert_eq!(s.para().text, "PAK MANNot yet. She's just tired.");
    s.undo();
    s.select(Selection::at(Pos::new(3, 7)));
    s.backspace(Unit::Word);
    assert_eq!(s.para().text, "Not . She's just tired.");
    s.undo();
    s.select(Selection { anchor: Pos::new(1, 5), head: Pos::new(5, 3) });
    s.delete_selection("Delete");
    assert_eq!(s.para().text, "Rain  arrives by boat.");
    assert_eq!(s.paras().len(), 5);
    s.undo();
    assert_eq!(s.paras().len(), 9);
}

#[test]
fn scenes_move_whole_and_come_back() {
    let mut s = sample();
    let old = kinds(&s).into_iter().map(|(e, t)| (e, t.to_owned())).collect::<Vec<_>>();
    s.move_scene(2, 1);
    let heads: Vec<_> = s.scene_rows().into_iter().map(|r| (r.number, r.heading)).collect();
    assert_eq!(heads[1], ("2".into(), "INT. LAMP ROOM - DAY".into()));
    assert_eq!(heads[2], ("3".into(), "EXT. JETTY - DAWN".into()));
    assert_eq!(s.versions().last().unwrap().name, "Before reordering scenes");
    s.undo();
    assert_eq!(kinds(&s).into_iter().map(|(e, t)| (e, t.to_owned())).collect::<Vec<_>>(), old);
    s.move_scene(0, 3);
    assert_eq!(s.scene_rows()[2].heading, "INT. LIGHTHOUSE - NIGHT");
}

#[test]
fn copy_and_paste_keep_elements() {
    let mut s = sample();
    s.select(Selection { anchor: Pos::new(2, 0), head: Pos::new(3, 26) });
    let t = s.copy().unwrap();
    assert_eq!(t, "PAK MAN\nNot yet. She's just tired.");
    s.step(Step::DocEnd, false);
    s.enter();
    s.paste(&t);
    let n = s.paras().len();
    assert_eq!(s.paras()[n - 2].element, Element::Character);
    assert_eq!(s.paras()[n - 1].element, Element::Dialogue);
    let mut ids: Vec<_> = s.paras().iter().map(|p| p.id).collect();
    ids.sort();
    ids.dedup();
    assert_eq!(ids.len(), n, "pasted paragraphs get their own ids");
}

#[test]
fn renaming_reaches_dialogue_too() {
    let mut s = sample();
    assert_eq!(s.rename_character("PAK MAN", "PAK DIN"), 2);
    assert_eq!(s.paras()[2].text, "PAK DIN");
    assert_eq!(s.paras()[8].text, "Hold this, PAK DIN.");
    s.undo();
    let f = Find { text: "pak man".into(), ..Default::default() };
    assert_eq!(s.find(&f).len(), 2);
    assert_eq!(s.find_next(&f, false), Some((0, 2)));
    assert_eq!(s.find_next(&f, false), Some((1, 2)));
    assert_eq!(s.find_next(&f, false), Some((0, 2)), "goes round");
}

#[test]
fn styles_toggle() {
    let mut s = sample();
    s.select(Selection { anchor: Pos::new(1, 0), head: Pos::new(1, 4) });
    s.toggle_style(Style::BOLD);
    assert!(s.style_is_on(Style::BOLD));
    s.toggle_style(Style::BOLD);
    assert!(!s.style_is_on(Style::BOLD));
}

#[test]
fn suggestions_change_nothing_until_accepted() {
    let mut s = sample();
    let (id, seen) = (s.paras()[3].id, s.paras()[3].fingerprint());
    let before = s.project().clone();
    let op = Op::Rewrite {
        para: id,
        seen,
        seen_text: s.paras()[3].text.clone(),
        options: vec!["Not yet.".into(), "She sleeps.".into()],
        chosen: 0,
        element: None,
    };
    let job = s.new_job();
    let n = s.suggest(job, Feature::Rewrite, Brain::Claude, op.clone(), "shorter".into());
    assert_eq!(s.project(), &before);
    assert_eq!(s.standing(s.suggestion(n).unwrap()), Standing::Waiting);
    s.choose_option(n, 1);
    assert!(s.accept(n));
    assert_eq!(s.paras()[3].text, "She sleeps.");
    assert!(s.suggestions().is_empty());
    assert_eq!(s.versions().len(), 1);
    s.undo();
    assert_eq!(s.project().paras, before.paras);
    // the writer changes the line after the AI read it
    let n = s.suggest(job, Feature::Rewrite, Brain::Claude, op, String::new());
    s.select(Selection::at(Pos::new(3, 0)));
    s.insert_text("X");
    assert_eq!(s.standing(s.suggestion(n).unwrap()), Standing::Outdated);
    assert!(!s.accept(n));
    assert_eq!(s.paras()[3].text, "XNot yet. She's just tired.");
}

#[test]
fn arrows_cross_paragraphs_and_keep_the_column() {
    let mut s = sample();
    s.select(Selection::at(Pos::new(1, 20)));
    s.step(Step::Down, false);
    assert_eq!(s.cursor(), Pos::new(2, 0));
    s.step(Step::Down, false);
    assert_eq!(s.cursor(), Pos::new(3, 10), "column 20 of the page");
    s.step(Step::Up, false);
    s.step(Step::Up, false);
    assert_eq!(s.cursor(), Pos::new(1, 20));
    s.step(Step::WordRight, true);
    assert!(!s.selection().is_empty());
    s.step(Step::DocStart, false);
    s.step(Step::Left, false);
    assert_eq!(s.cursor(), Pos::new(0, 0));
}
