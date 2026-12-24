//! Pictures of Script Info, Export, Import and Settings: `cargo run -p sa-ui-files --example shots [part of a name]`.
use egui::{Key, Modifiers, Ui, pos2};
use sa_ai::{Brain, Runner};
use sa_kit::shot::{Do, Shot};
use sa_model::Element::*;
use sa_model::{Pos, Template};
use sa_session::Session;
use sa_text::{SourceKind, import_text};
use sa_ui_files::*;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};

const BIG: (f32, f32) = (1280.0, 800.0);
/// The smallest window there is.
const LEAST: (f32, f32) = (760.0, 480.0);
const LONG: &str = "The very long and winding story of the lighthouse keeper who would not leave";

struct Out {
    only: String,
    dir: PathBuf,
}

impl Out {
    fn shot(&self, name: &str, dark: bool, size: (f32, f32), steps: Vec<Do>, draw: impl FnMut(&mut Ui)) {
        if !name.contains(&self.only) {
            return;
        }
        let mut s = Shot::new(size.0, size.1).dark(dark);
        for x in steps {
            s = s.then(x);
        }
        s.run(format!("target/shots/sa-ui-files/{name}.png"), draw);
    }
}

fn desk(ui: &Ui) {
    ui.painter().rect_filled(ui.max_rect(), 0.0, sa_kit::pal(ui).desk);
}

fn click(x: f32, y: f32) -> Do {
    Do::Click(pos2(x, y))
}

fn with_versions(n: usize) -> Session {
    let mut s = Session::sample();
    for i in 0..n {
        let auto = i % 3 != 1;
        let name = match i {
            1 => "Draft 1",
            4 => LONG,
            _ if auto => ["Before accepting AI text", "Before reordering scenes"][i % 2],
            _ => "Draft 2 done",
        };
        s.edit_side("x", |side| side.acts.push(Default::default()));
        s.keep_version(name, auto);
    }
    s
}

fn troubled() -> Session {
    let mut s = Session::sample();
    s.edit_side("x", |side| {
        side.cards.resize_with(5, Default::default);
        side.characters.resize_with(3, Default::default);
    });
    s.place_cursor(Pos::new(0, 0), false);
    let mut p = s.project().clone();
    for i in 0..9 {
        let a = [
            p.para(SceneHeading, format!("rumah api {i}, the long way round the back of the lamp room")),
            p.para(Action, ""),
            p.para(Character, "ZUL"),
            p.para(Action, "He waves 你好."),
            p.para(Character, "AINNA"),
            p.para(Dialogue, "Ya."),
        ];
        p.paras.extend(a);
    }
    Session::from_project(p)
}

fn brain(dir: &Path, script: &str) -> Runner {
    std::fs::create_dir_all(dir).unwrap();
    let new = dir.join("new");
    std::fs::write(&new, format!("#!/bin/sh\ncat > /dev/null\n{script}\n")).unwrap();
    std::fs::set_permissions(&new, std::fs::Permissions::from_mode(0o755)).unwrap();
    let to = dir.join("brain");
    std::fs::rename(new, &to).unwrap();
    let mut r = Runner::new(dir.join("work"));
    (r.claude, r.codex) = (Some(to.clone()), Some(to));
    r
}

const OLD: &str = "THE LAST LAMP\nwritten by\nSofia\n\x0cINT. LIGHTHOUSE - NIGHT\n\nrain hammers the windows pak man pours oil into an old lantern\n\nAINA\nPak Man, is the big lamp dead?\n\nPAK MAN (without turning)\nNot yet. She's just tired.\n\nAINA puts down the toolbox. She looks up at the iron stairs spiraling to the top, where nothing has moved for three nights and nobody has said why.\n\nThe phone rings. ZUL\n\nKak, the boat is at six. Don't be late.\n\njetty dawn\n\nZUL\n(holding out the envelope)\nFrom the office.\n\nCUT TO:\n";

fn old(marks: bool) -> sa_text::Import {
    let mut i = import_text(OLD, SourceKind::Pdf);
    i.name = "old-lamp-script.pdf".into();
    i.pages = 9;
    if marks {
        for g in &mut i.lines {
            if g.raw.text.starts_with("rain") || g.raw.text.starts_with("jetty") || g.raw.text.starts_with("Kak") {
                g.sure = false;
            }
            if let Some(at) = g.raw.text.find(". ZUL") {
                g.sure = false;
                g.parts = vec![(Action, g.raw.text.clone())];
                g.split = Some((at + 2, Character));
            }
        }
    }
    i
}

fn long_import() -> sa_text::Import {
    let mut i = old(true);
    let lines = i.lines.clone();
    while i.lines.len() < 3000 {
        i.lines.extend(lines.iter().cloned());
    }
    i.name = format!("{LONG} (final final 2).pdf");
    i.pages = 118;
    i
}

fn main() {
    let dir = std::env::temp_dir().join(format!("sa-ui-files-{}", std::process::id()));
    let o = Out { only: std::env::args().nth(1).unwrap_or_default(), dir };
    for dark in [false, true] {
        let l = if dark { "dark" } else { "light" };
        let n = |s: &str| format!("{s}-{l}");
        info(&o, dark, &n);
        export(&o, dark, &n);
        import(&o, dark, &n);
        settings(&o, dark, &n);
    }
    let _ = std::fs::remove_dir_all(&o.dir);
}

fn info(o: &Out, dark: bool, n: &dyn Fn(&str) -> String) {
    let run = |name: &str, size, mut s: Session, steps, f: fn(&mut ScriptInfo)| {
        let mut i = ScriptInfo::default();
        i.open = true;
        f(&mut i);
        o.shot(&n(name), dark, size, steps, |ui| {
            desk(ui);
            i.show(ui.ctx(), &mut s);
        });
    };
    run("info", BIG, with_versions(5), vec![], |_| {});
    run("info-none", BIG, Session::from_template(Template::Film), vec![], |_| {});
    run("info-many", BIG, with_versions(70), vec![Do::Move(pos2(900.0, 340.0)), Do::Wait], |_| {});
    run("info-name", BIG, with_versions(2), vec![Do::Text("Draft 2 done"), Do::Wait], ScriptInfo::name_version);
    let mut s = Session::from_template(Template::Episode);
    s.edit_side("x", |side| {
        side.title_page.title = LONG.into();
        side.title_page.writer = "Sofia".into();
        side.title_page.episode = "Episode 4: The Letter".into();
        side.settings.private = true;
        side.settings.paper = sa_model::Paper::Letter;
        side.settings.time_limit = Some(1530);
    });
    run("info-episode", BIG, s, vec![], |_| {});
    run("info-least", LEAST, with_versions(5), vec![], |_| {});
}

fn export(o: &Out, dark: bool, n: &dyn Fn(&str) -> String) {
    let run = |name: &str, size, mut s: Session, there: bool, steps| {
        let mut e = ExportSheet::default();
        e.open = true;
        let mut first = true;
        let to = o.dir.join("Exports");
        o.shot(&n(name), dark, size, steps, |ui| {
            desk(ui);
            e.show(ui.ctx(), &mut s);
            if std::mem::take(&mut first) {
                std::fs::create_dir_all(&to).unwrap();
                std::fs::write(to.join("The Last Lamp.pdf"), "x").unwrap();
                if there {
                    e.set_folder(to.clone());
                }
            }
        });
    };
    // left edge of the sheet 240, top 110
    let fdx = || click(280.0, 235.0);
    run("export-pdf", BIG, Session::sample(), false, vec![]);
    run("export-fdx-warnings", BIG, troubled(), false, vec![fdx(), Do::Wait]);
    run("export-pdf-warnings", BIG, troubled(), false, vec![Do::Scroll(pos2(700.0, 500.0), -400.0), Do::Wait]);
    run("export-left-out", BIG, troubled(), false, vec![fdx(), Do::Scroll(pos2(700.0, 500.0), -900.0), Do::Wait]);
    run("export-scenes", BIG, troubled(), false, vec![fdx(), click(728.0, 223.0), Do::Wait]);
    run("export-exists", BIG, Session::sample(), true, vec![click(960.0, 660.0), Do::Wait]);
    run("export-send", BIG, Session::sample(), false, vec![Do::Move(pos2(300.0, 516.0)), Do::Wait, Do::Wait, Do::Wait]);
    run("export-least", LEAST, troubled(), false, vec![]);
}

fn import(o: &Out, dark: bool, n: &dyn Fn(&str) -> String) {
    let none = Runner { claude: Some("/none".into()), codex: Some("/none".into()), ..Runner::new(o.dir.join("w")) };
    let run = |name: &str, size, i: sa_text::Import, runner: &Runner, steps| {
        let mut r = ImportReview::new(i);
        let mut slow = 0.0f32;
        o.shot(&n(name), dark, size, steps, |ui| {
            let t = std::time::Instant::now();
            r.show(ui, runner, Brain::Claude, true);
            slow = slow.max(t.elapsed().as_secs_f32());
            // the fake brain needs a moment of real time
            std::thread::sleep(std::time::Duration::from_millis(if name.contains("ai") { 25 } else { 0 }));
        });
        if name.contains(&o.only) {
            eprintln!("{name}: slowest frame {:.1} ms", slow * 1000.0);
        }
    };
    let said = r#"{"type":"result","subtype":"success","is_error":false,"result":"","structured_output":{"lines":[{"key":"p1","paras":[{"element":"Action","text":"Rain hammers the windows. Pak Man pours oil into an lantern."}]},{"key":"p4","paras":[{"element":"Scene Heading","text":"EXT. JETTY - DAWN"}]}]}}"#;
    let good = brain(&o.dir.join("good"), &format!("cat <<'END'\n{said}\nEND"));
    let clean = || click(1010.0, 26.0);
    run("import", BIG, old(true), &none, vec![Do::Key(Key::ArrowDown, Modifiers::NONE)]);
    run("import-ai", BIG, old(true), &good, vec![clean(), Do::Wait, Do::Wait]);
    run("import-small", (900.0, 640.0), old(true), &none, vec![]);
    run("import-ai-least", LEAST, old(true), &good, vec![click(490.0, 26.0), Do::Wait, Do::Wait]);
    run("import-long", BIG, long_import(), &none, vec![Do::Key(Key::ArrowUp, Modifiers::NONE), Do::Wait]);
    let empty = import_text("", SourceKind::Pasted);
    run("import-empty", BIG, empty, &none, vec![]);
}

fn settings(o: &Out, dark: bool, n: &dyn Fn(&str) -> String) {
    let runner = brain(&o.dir.join("half"), "exit 1");
    let runner = Runner { codex: Some("/none".into()), ..runner };
    let mut s = SettingsSheet::default();
    s.open = true;
    let mut p = Prefs { writer: "Sofia".into(), glass: true, ..Default::default() };
    sa_kit::set_glass(Some(p.ambience));
    o.shot(&n("settings"), dark, BIG, vec![], |ui| {
        desk(ui);
        s.show(ui.ctx(), &mut p, &runner);
        std::thread::sleep(std::time::Duration::from_millis(60));
    });
    sa_kit::set_glass(None);
}
