//! Pictures of the Start screen: `cargo run -p sa-ui-start --example shots [part of a name]`.
use egui::pos2;
use sa_file::{Recent, Unsaved};
use sa_kit::shot::{Do, Shot};
use sa_ui_start::{Start, Welcome};

fn now() -> i64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_secs() as i64
}

fn recents() -> Vec<Recent> {
    let r = |path: &str, title: &str, pages, seconds, ago: i64| Recent {
        path: format!("/Users/a/{path}").into(),
        title: title.into(),
        pages,
        seconds,
        time: now() - ago,
    };
    let day = 86400;
    vec![
        r("Documents/ScriptAI/The Last Lamp/The Last Lamp.scriptai", "The Last Lamp", 14, 805.0, 60),
        r("Documents/ScriptAI/Canned coffee ad.scriptai", "Canned coffee ad", 1, 28.0, day),
        r("Documents/ScriptAI/Next Door Ep 04.scriptai", "Next Door Ep 04", 31, 1800.0, 5 * day),
        r(
            "Documents/Work for clients 2026/x.scriptai",
            "The very long and winding story of the lighthouse keeper who would not leave",
            122,
            7300.0,
            6 * day,
        ),
        r("Downloads/The Last Lamp draft 1.fdx", "", 0, 0.0, 12 * day),
        r("Desktop/b.scriptai", "Boat at six", 3, 170.0, 400 * day),
        r("Desktop/c.scriptai", "Zul", 2, 100.0, 401 * day),
    ]
}

fn unsaved(n: usize) -> Vec<Unsaved> {
    let u = |title: &str, path: Option<&str>, paragraphs| Unsaved {
        journal: "/j".into(),
        title: title.into(),
        path: path.map(Into::into),
        last: now() - 240,
        paragraphs,
    };
    let mut v = vec![
        u("The Last Lamp", Some("/a"), 3),
        u("", None, 18),
        u("The very long and winding story of the lighthouse keeper who would not leave", Some("/b"), 1),
        u("Zul", None, 1),
    ];
    v.truncate(n);
    v
}

struct Case {
    name: &'static str,
    size: (f32, f32),
    dark: bool,
    unsaved: usize,
    recent: usize,
    problem: Option<&'static str>,
    file: Option<&'static str>,
    steps: Vec<Do>,
}

fn main() {
    let only = std::env::args().nth(1).unwrap_or_default();
    let big = (1280.0, 800.0);
    let small = (900.0, 640.0);
    let case = |name, size, dark, unsaved, recent| Case {
        name,
        size,
        dark,
        unsaved,
        recent,
        problem: None,
        file: None,
        steps: Vec::new(),
    };
    let long = "“old-lamp-script.pdf” could not be opened. This PDF is a picture of paper. There is no text in it, so \
                there is nothing to turn into a script. Scan it with an app that reads the letters and try again.";
    let cases = vec![
        case("start-light", big, false, 0, 7),
        case("start-dark", big, true, 0, 7),
        case("small-light", small, false, 0, 7),
        case("small-dark", small, true, 1, 7),
        case("first-light", big, false, 0, 0),
        case("first-dark", big, true, 0, 0),
        case("first-small", small, false, 0, 0),
        case("recover-light", big, false, 2, 7),
        case("recover-one", big, false, 1, 7),
        case("recover-many-small", small, false, 4, 7),
        case("recover-dark", big, true, 2, 7),
        Case { problem: Some(long), ..case("problem", big, false, 0, 7) },
        Case { problem: Some(long), ..case("problem-small-dark", small, true, 2, 2) },
        Case { file: Some("/a/old-lamp-script.pdf"), ..case("drop", big, false, 0, 7) },
        Case { file: Some("/a/film.mp4"), ..case("drop-wrong", big, true, 0, 7) },
        Case { steps: vec![Do::Move(pos2(250.0, 250.0)), Do::Wait], ..case("hover-film", big, false, 0, 7) },
        Case { steps: vec![Do::Move(pos2(300.0, 535.0)), Do::Wait], ..case("hover-row", big, false, 0, 7) },
        Case { steps: vec![Do::Text("p")], ..case("paste", big, false, 0, 7) },
        Case { steps: vec![Do::Text("p")], ..case("paste-dark", big, true, 0, 7) },
        case("wide", (1800.0, 1100.0), false, 0, 7),
        // the smallest window
        case("least", (760.0, 480.0), false, 0, 7),
        case("least-recover-dark", (760.0, 480.0), true, 2, 7),
        case("least-first", (760.0, 480.0), false, 0, 0),
    ];
    for (name, dark, at) in [
        ("welcome-light", false, 1.0),
        ("welcome-dark", true, 1.0),
        ("welcome-going", true, 2.1),
        ("welcome-rest", true, 9.0),
    ] {
        if name.contains(&only) {
            sa_kit::set_glass(Some([0x2F, 0x86, 0xE8]));
            let recent = recents();
            Shot::new(big.0, big.1).dark(dark).run(format!("target/shots/sa-ui-start/{name}.png"), |ui| {
                let mut w = Welcome::at(at);
                let mut start = Start::default();
                start.arrived = w.over();
                start.show(ui, &[], &recent, None);
                w.show(ui, start.rest);
            });
            sa_kit::set_glass(None);
        }
    }
    for (name, dark, n, at) in [
        ("own-light", false, 20, Do::Wait),
        ("own-dark", true, 20, Do::Move(pos2(600.0, 300.0))),
        ("own-scrolled", false, 20, Do::Scroll(pos2(600.0, 300.0), -560.0)),
        ("own-first", false, 20, Do::Wait),
        ("own-least", false, 20, Do::Wait),
    ] {
        if name.contains(&only) {
            let t = |i: usize| sa_file::Own {
                group: ["Script", "TV", "Structure"][i / 7].into(),
                name: ["Stage play", "Radio play with music", "Three acts", "Five acts", "Comic", "Sitcom", "Podcast"]
                    [i % 7]
                    .into(),
                path: format!("/{i}").into(),
            };
            let mut start = Start::with((0..n).map(t).collect());
            start.arrived = true;
            for (i, t) in start.templates.iter().enumerate().filter(|x| x.0 != 6) {
                let say = |e, t: &str| (e, t.to_string());
                use sa_model::Element as E;
                let peek = match i % 4 {
                    0 => sa_ui_start::Peek {
                        lines: vec![
                            say(E::SceneHeading, "int. lighthouse - night"),
                            say(
                                E::Action,
                                "Rain hammers the windows. PAK MAN pours oil into an old lantern. His hands shake.",
                            ),
                            say(E::Character, "Aina"),
                            say(E::Dialogue, "Pak Man, is the big lamp dead? They are sending people in the morning."),
                            say(E::Action, &"She looks up at the iron stairs. ".repeat(20)),
                        ],
                        ..Default::default()
                    },
                    1 => Default::default(),
                    2 => sa_ui_start::Peek {
                        acts: [
                            ("Beginning", 29.0),
                            ("The middle, where all goes wrong", 60.0),
                            ("Turn", 1.0),
                            ("End", 30.0),
                        ]
                        .map(|a| (a.0.into(), a.1))
                        .into(),
                        ..Default::default()
                    },
                    _ => sa_ui_start::Peek {
                        cards: [
                            "1. You",
                            "2. Need",
                            "3. Go",
                            "4. Search",
                            "5. Find",
                            "6. Take the thing",
                            "7. Return",
                            "8. Change",
                        ]
                        .map(Into::into)
                        .into(),
                        ..Default::default()
                    },
                };
                start.peeks.insert(t.path.clone(), sa_ui_start::Peek { titled: i % 7 != 0, ..peek });
            }
            if dark {
                start.say("20 templates added.".into());
            }
            let recent = if name == "own-first" { vec![] } else { recents() };
            let size = if name == "own-least" { (760.0, 480.0) } else { big };
            sa_kit::set_glass((name == "own-first").then_some([0x2F, 0x86, 0xE8]));
            Shot::new(size.0, size.1).dark(dark).then(at).then(Do::Wait).run(
                format!("target/shots/sa-ui-start/{name}.png"),
                |ui| {
                    start.show(ui, &[], &recent, None);
                },
            );
        }
    }
    // the app's own set, as it is
    for (name, malay, dark, down) in
        [("set", false, false, 0.0), ("set-bm", true, true, -300.0), ("set-end", false, false, -2000.0)]
    {
        if name.contains(&only) {
            let mut start = Start::with(sa_session::template_set(malay));
            start.arrived = true;
            for t in &start.templates {
                let (p, _) = sa_session::open_template(&t.path, malay).expect("one of the set");
                let peek = sa_ui_start::Peek {
                    titled: false,
                    lines: p.paras.iter().map(|x| (x.element, x.text.clone())).collect(),
                    acts: p.side.acts.iter().map(|a| (a.name.clone(), a.pages)).collect(),
                    cards: vec![],
                };
                start.peeks.insert(t.path.clone(), peek);
            }
            sa_kit::set_language(if malay { sa_kit::Language::Malay } else { sa_kit::Language::English });
            sa_kit::set_glass(Some([0x2F, 0x86, 0xE8]));
            Shot::new(big.0, big.1).dark(dark).then(Do::Scroll(pos2(600.0, 300.0), down)).then(Do::Wait).run(
                format!("target/shots/sa-ui-start/{name}.png"),
                |ui| {
                    start.show(ui, &[], &[], None);
                },
            );
            sa_kit::set_glass(None);
            sa_kit::set_language(sa_kit::Language::English);
        }
    }
    for c in cases.into_iter().filter(|c| c.name.contains(&only)) {
        let mut start = Start::default();
        let recent: Vec<_> = recents().into_iter().take(c.recent).collect();
        let lost = unsaved(c.unsaved);
        let mut shot = Shot::new(c.size.0, c.size.1).dark(c.dark);
        for s in c.steps {
            shot = shot.then(s);
        }
        shot.run(format!("target/shots/sa-ui-start/{}.png", c.name), |ui| {
            if let Some(f) = c.file {
                ui.input_mut(|i| {
                    i.raw.hovered_files = vec![egui::HoveredFile { path: Some(f.into()), ..Default::default() }]
                });
            }
            // a "p" stands for ⌘V: the clipboard belongs to the writer
            ui.input_mut(|i| {
                for e in &mut i.events {
                    if matches!(e, egui::Event::Text(t) if t == "p") {
                        *e = egui::Event::Paste(
                            "int lighthouse night\nrain hammers the windows\n\nAina\nPak Man, is the big lamp dead?"
                                .into(),
                        );
                    }
                }
            });
            start.show(ui, &lost, &recent, c.problem);
        });
    }
}
