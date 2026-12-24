//! What the writer does around the page, and what becomes of the script.

mod common;
#[path = "common/rig.rs"]
mod rig;

use common::{long, read_only, window};
use egui::{Key, Modifiers, vec2};
use rig::{CMD, PLAIN, Rig};
use sa_session::Session;
use sa_ui_main::{Event, View};

fn last_lamp(view: View) -> Rig {
    Rig::new(window(Session::sample(), view))
}

#[test]
fn a_scene_dragged_in_the_map_moves_and_esc_cancels() {
    let mut r = last_lamp(View::Script);
    let before = r.headings();
    let (from, to) = (r.at("3 INT."), r.at("1 INT.") - vec2(0.0, 18.0));
    r.hold(from, to);
    r.key(Key::Escape, PLAIN);
    r.let_go(to);
    assert_eq!(r.headings(), before);
    assert!(r.events().is_empty());
    r.hold(from, to);
    assert_eq!(r.headings(), before, "not before letting go");
    r.let_go(to);
    assert_eq!(r.headings(), [2, 0, 1].map(|i: usize| before[i].clone()));
    assert_eq!(r.events(), [Event::Reveal]);
    r.w.s.undo();
    assert_eq!(r.headings(), before, "one step for Undo");
}

#[test]
fn a_summary_is_kept_at_a_pause_and_tab_goes_to_the_next() {
    let mut r = last_lamp(View::Scenes);
    let said = |r: &Rig, i: usize| r.s().scene_rows()[i].summary.clone();
    let (two, three) = (said(&r, 1), said(&r, 2));
    r.click("Summary of scene 2");
    r.text(" Fog’s é😀.");
    r.wait(2.0);
    assert_eq!(said(&r, 1), format!("{two} Fog’s é😀."), "still writing");
    r.key(Key::Tab, PLAIN);
    r.text(" Day.");
    r.key(Key::Enter, PLAIN);
    assert_eq!(said(&r, 2), format!("{three} Day."));
}

#[test]
fn a_deleted_scene_comes_back() {
    let mut r = last_lamp(View::Scenes);
    let before = r.headings();
    r.key(Key::Backspace, CMD);
    assert_eq!(r.headings(), before[1..]);
    assert!(r.has("Scene 1 deleted. ⌘Z brings it back."));
    r.key(Key::Z, CMD);
    assert_eq!(r.headings(), before);
}

#[test]
fn find_keeps_the_keyboard_until_esc() {
    let mut r = last_lamp(View::Script);
    r.w.s.place_cursor(sa_model::Pos::default(), false);
    r.w.find.start(&r.w.s, false);
    r.rest();
    r.text("lamp");
    r.rest();
    let first = r.s().selection();
    assert!(r.has("1 of "));
    r.key(Key::Enter, PLAIN);
    assert!(r.has("2 of ") && r.s().selection() != first);
    r.key(Key::Enter, Modifiers::SHIFT);
    assert_eq!(r.s().selection(), first);
    assert!(r.events().is_empty(), "or the page would take the keyboard");
    r.key(Key::Escape, PLAIN);
    assert_eq!(r.events(), [Event::Reveal]);
    assert!(!r.w.find.open);
}

#[test]
fn a_note_keeps_what_was_typed_and_an_empty_one_leaves_nothing() {
    let mut r = last_lamp(View::Script);
    let now = |r: &Rig| (r.s().notes().len(), r.s().can_undo().map(str::to_owned));
    let before = now(&r);
    let id = r.w.s.add_note("", Default::default());
    r.w.map.open_note(id);
    r.rest();
    r.key(Key::Escape, PLAIN);
    assert_eq!(now(&r), before);
    assert_eq!(r.events(), [Event::Reveal]);
    let id = r.s().notes()[0].id;
    r.w.map.open_note(id);
    r.rest();
    r.text(" Ask Zul.");
    r.key(Key::Escape, PLAIN);
    assert!(r.s().notes()[0].note.text.contains("Ask Zul."));
}

#[test]
fn a_script_that_can_only_be_read_is_not_changed() {
    let mut r = Rig::new(window(read_only(Session::sample(), "Later.scriptai"), View::Scenes));
    let before = r.s().revision();
    r.click("Summary of scene 2");
    r.text("No.");
    r.key(Key::Backspace, CMD);
    r.key(Key::ArrowDown, Modifiers::ALT);
    r.click("New scene");
    r.w.c.view = View::Script;
    r.rest();
    let (from, to) = (r.at("3 INT."), r.at("1 INT.") - vec2(0.0, 18.0));
    r.hold(from, to);
    r.let_go(to);
    r.click("Done");
    assert_eq!(r.s().revision(), before);
}

#[test]
fn every_control_has_a_name() {
    for view in [View::Script, View::Scenes] {
        let mut r = last_lamp(view);
        r.w.find.start(&r.w.s, true);
        r.rest();
        let bad: Vec<_> = r.named.iter().filter(|n| n.click && n.name.is_empty()).collect();
        assert!(bad.is_empty(), "{view:?}: {bad:?}");
    }
}

#[test]
fn only_what_can_be_seen_is_drawn() {
    for view in [View::Script, View::Scenes] {
        let [a, b] = [60, 180].map(|n| Rig::new(window(long(n), view)).shapes);
        assert!(b < a + a / 4, "{view:?}: {a} shapes for 60 scenes, {b} for 180");
    }
}
