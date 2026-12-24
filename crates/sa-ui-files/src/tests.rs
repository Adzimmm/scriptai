//! The screens as the writer uses them: every step is a press or a key.

use crate::hand::{CMD, Hand};
use crate::*;
use egui::{Key, Modifiers, Ui};
use sa_ai::{Brain, Runner};
use sa_model::{Element, Pos};
use sa_session::Session;
use sa_text::{SourceKind, import_text};
use std::os::unix::fs::PermissionsExt;

const BIG: (f32, f32) = (1280.0, 800.0);
/// The smallest window there is.
const LEAST: (f32, f32) = (760.0, 480.0);

fn info(size: (f32, f32), s: Session) -> Hand<(ScriptInfo, Session, Vec<Event>)> {
    let mut i = ScriptInfo::default();
    i.open = true;
    Hand::new(size, (i, s, Vec::new()), |ui, (i, s, out)| out.extend(i.show(ui.ctx(), s)))
}

fn export(size: (f32, f32), s: Session) -> Hand<(ExportSheet, Session, Vec<Event>)> {
    let mut e = ExportSheet::default();
    e.open = true;
    Hand::new(size, (e, s, Vec::new()), |ui, (e, s, out)| out.extend(e.show(ui.ctx(), s)))
}

type Review = (ImportReview, Runner, Option<Outcome>);

fn import(size: (f32, f32), text: &str, runner: Runner) -> Hand<Review> {
    let mut i = import_text(text, SourceKind::Text);
    // the lines in small letters are the unsure ones
    i.lines.iter_mut().for_each(|g| g.sure = !g.raw.text.starts_with(char::is_lowercase));
    let draw = |ui: &mut Ui, (r, runner, out): &mut Review| {
        if let Some(o) = r.show(ui, runner, Brain::Claude, true) {
            *out = Some(o);
        }
    };
    Hand::new(size, (ImportReview::new(i), runner, None), draw)
}

/// Never the writer's own programs.
fn nobody() -> Runner {
    let mut r = Runner::new(std::env::temp_dir());
    (r.claude, r.codex) = (Some("/nowhere/claude".into()), Some("/nowhere/codex".into()));
    r
}

/// A shell script in place of `claude`, in a folder of its own.
fn fake(name: &str, script: &str) -> (Runner, PathBuf) {
    let dir = std::env::temp_dir().join(format!("sa-ui-files-{}-{name}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    // written under another name first: a file still open for writing cannot be run
    std::fs::write(dir.join("new"), format!("#!/bin/sh\ncat > /dev/null\n{script}\n")).unwrap();
    std::fs::set_permissions(dir.join("new"), std::fs::Permissions::from_mode(0o755)).unwrap();
    std::fs::rename(dir.join("new"), dir.join("brain")).unwrap();
    (Runner { claude: Some(dir.join("brain")), ..nobody() }, dir)
}

#[test]
fn every_control_has_a_name_and_is_in_the_window() {
    let mut troubled = Session::sample().project().clone();
    let more = [troubled.para(Element::Character, "ZUL"), troubled.para(Element::Action, "x".repeat(400))];
    troubled.paras.extend(more);
    for size in [BIG, (900.0, 640.0), LEAST] {
        let mut s = Session::sample();
        s.keep_version(&"Draft ".repeat(40), false);
        let mut h = info(size, s);
        h.check("Script Info");
        h.point_at("Draft");
        h.check("a version pointed at");
        let mut h = export(size, Session::from_project(troubled.clone()));
        for f in ["PDF", "FDX", "Fountain", "Text", "Word", "Excel"] {
            h.press(f);
            h.check(f);
        }
        let mut h = import(size, "INT. LIGHTHOUSE - NIGHT\n\nrain on glass\n\nZUL\nYa.\n", nobody());
        h.check("Import");
        h.key(Key::Num3, Modifiers::NONE);
        h.check("Import, nothing unsure");
        import(size, "", nobody()).check("Import, no text");
        let mut sheet = SettingsSheet::default();
        sheet.open = true;
        let on = (sheet, Prefs::default(), nobody());
        Hand::new(size, on, |ui, (s, p, r)| s.show(ui.ctx(), p, r)).check("Settings");
    }
}

#[test]
fn a_field_is_kept_when_the_cursor_leaves_it() {
    let mut h = info(BIG, Session::sample());
    let title = |h: &Hand<(ScriptInfo, Session, Vec<Event>)>| h.on.1.title().to_owned();
    h.press("Title");
    h.key(Key::A, CMD);
    h.text("Lampu");
    h.text(" é 😀");
    // no Undo step for each letter
    assert_eq!((title(&h).as_str(), h.on.1.can_undo()), ("The Last Lamp", None));
    h.key(Key::Tab, Modifiers::NONE);
    assert_eq!((title(&h).as_str(), h.on.1.can_undo()), ("Lampu é 😀", Some("Change title")));
    // Tab went on to the writer, and Done keeps what is typed there
    h.key(Key::A, CMD);
    h.text("Aina");
    h.press("Done");
    let writer = |h: &Hand<(ScriptInfo, Session, Vec<Event>)>| h.on.1.side().title_page.writer.clone();
    assert_eq!((h.on.0.open, writer(&h).as_str()), (false, "Aina"));
    h.on.1.undo();
    assert_eq!((title(&h).as_str(), writer(&h).as_str()), ("Lampu é 😀", "Sofia"));
    h.on.1.undo();
    assert_eq!(title(&h), "The Last Lamp");
}

#[test]
fn a_version_is_saved_and_gone_back_to() {
    let mut h = info(BIG, Session::sample());
    h.on.0.name_version();
    h.rest();
    h.text("Draft 2 done");
    h.key(Key::Enter, Modifiers::NONE);
    let last = h.on.1.versions().last().unwrap();
    assert_eq!((last.name.as_str(), last.auto), ("Draft 2 done", false));
    h.on.1.edit_side("Change title", |side| side.title_page.title = "Another".into());
    h.point_at("Draft 2 done");
    h.press("Restore");
    assert_eq!(h.on.1.title(), "The Last Lamp");
    assert!(h.has("This is “Draft 2 done” again."));
    h.point_at("Draft 2 done");
    h.press("Open a copy");
    assert!(matches!(h.on.2[..], [Event::OpenCopy(_)]));
}

#[test]
fn show_goes_to_the_place_and_closes() {
    let mut p = Session::sample().project().clone();
    let more = [p.para(Element::Character, "ZUL"), p.para(Element::Action, "He waves 灯.")];
    p.paras.extend(more);
    let last = p.paras.len() - 1;
    let mut h = export(BIG, Session::from_project(p));
    h.press_beside("Character with no Dialogue", "Show");
    assert_eq!((h.on.0.open, h.on.1.cursor().para), (false, last - 1));
    h.on.0.open = true;
    h.rest();
    // the letter as the PDF shows it
    h.press_beside("Letters the PDF cannot draw He waves □.", "Show");
    assert_eq!((h.on.0.open, h.on.1.cursor()), (false, Pos::new(last, 0)));
    assert!(matches!(h.on.2[..], [Event::Reveal, Event::Reveal]));
    // the other files can hold any letter
    h.on.0.open = true;
    h.rest();
    h.press("FDX");
    assert!(h.has("Character with no Dialogue") && !h.has("Letters the PDF"));
}

#[test]
fn clean_up_text_from_the_button_to_the_new_script() {
    let said = r#"{"type":"result","subtype":"success","is_error":false,"result":"","structured_output":{"lines":[{"key":"p1","paras":[{"element":"Action","text":"Rain hammers the windows. Pak Man pours oil into an lantern."}]},{"key":"p2","paras":[{"element":"Scene Heading","text":"EXT. JETTY - DAWN"}]}]}}"#;
    let (runner, dir) = fake("clean", &format!("cat <<'END'\n{said}\nEND"));
    let text =
        "INT. LIGHTHOUSE - NIGHT\n\nrain hammers the windows pak man pours oil into an old lantern\n\njetty dawn\n";
    let mut h = import(BIG, text, runner);
    h.press("Clean Up Text");
    let start = std::time::Instant::now();
    while !h.has("Accept 2 lines") {
        assert!(start.elapsed().as_secs() < 20, "no answer");
        std::thread::sleep(std::time::Duration::from_millis(3));
        h.frame(Vec::new());
    }
    h.press("Keep “old”");
    h.press("Accept 2 lines");
    h.press("Open as a new script");
    let Some(Outcome::Open(i)) = &h.on.2 else { panic!("not opened") };
    let lines: Vec<_> = i.lines.iter().map(|g| (g.parts[0].0, g.parts[0].1.as_str(), g.sure)).collect();
    let want = [
        (Element::SceneHeading, "INT. LIGHTHOUSE - NIGHT", true),
        (Element::Action, "Rain hammers the windows. Pak Man pours oil into an old lantern.", true),
        (Element::SceneHeading, "EXT. JETTY - DAWN", true),
    ];
    assert_eq!(lines, want);
    let _ = std::fs::remove_dir_all(dir);
}
