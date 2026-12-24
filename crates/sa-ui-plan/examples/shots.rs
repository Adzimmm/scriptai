//! The three planning screens in every state: `cargo run -p sa-ui-plan --example shots [part of a name]`.

#[path = "../src/fake.rs"]
mod fake;

use egui::{Frame, Key, Modifiers, Pos2, Vec2, pos2, vec2};
use fake::{Fake, fails, fake, says};
use sa_ai::Brain;
use sa_kit::shot::{Do, Shot};
use sa_model::{Act, Card, CharacterProfile, Element, Id, PaperColor, Project, Shot as Take, TagCategory};
use sa_session::Session;
use sa_ui_plan::{Ai, Board, Breakdown, Characters};
use std::time::{Duration, Instant};

#[derive(Clone, Copy, PartialEq)]
enum View {
    Board,
    Breakdown,
    Characters,
}
use View::{Board as B, Breakdown as D, Characters as C};

const CARDS: &str = r#""cards":[{"title":"The logbook","text":"PAK MAN writes in it every night. The last three pages are empty."},{"title":"Ships out there","text":"The lamp is dead, but ships still depend on it."},{"title":"A borrowed torch","text":"AINA climbs with a torch between her teeth. It dies halfway up."}]"#;
const TAGS: &str = r#""tags":[{"key":"p2","words":"old lantern","category":"Props"},{"key":"p2","words":"windows","category":"Sound"},{"key":"p3","words":"soaking wet","category":"Costume"}]"#;
const SHOTS: &str = r#""shots":[{"size":"Wide","angle":"Low","movement":"Static","content":"The lighthouse against the storm, no light in its lamp room.","items":""},{"size":"Insert","angle":"Overhead","movement":"Static","content":"Oil spreads on the floor.","items":"Old lantern"}]"#;

struct Scene {
    name: &'static str,
    view: View,
    session: Session,
    brain: Fake,
    steps: Vec<Do>,
    size: Vec2,
    wait: bool,
}

fn scene(name: &'static str, view: View, brain: &str, steps: Vec<Do>) -> Scene {
    Scene { name, view, session: full(), brain: fake(brain), steps, size: vec2(1280.0, 748.0), wait: true }
}

impl Scene {
    fn with(mut self, s: Session) -> Self {
        self.session = s;
        self
    }

    fn run(self) {
        if let Some(only) = std::env::args().nth(1)
            && !self.name.contains(&only)
        {
            return;
        }
        let start = self.session.project().clone();
        for dark in [false, true] {
            let _ = std::fs::remove_file(self.brain.dir.join("runs"));
            let mut s = Session::new(start.clone());
            if let Some(n) = start.side.cards.iter().filter_map(|c| c.picture.as_ref()).next() {
                s.add_picture(n, picture(1200, 800));
            }
            let mut a = Ai::new(self.brain.runner.clone(), Brain::Claude);
            let (mut b, mut d, mut c) = (Board::default(), Breakdown::default(), Characters::default());
            // the harness leaves 8 points on every side
            let shot = Shot::new(self.size.x + 16.0, self.size.y + 16.0).dark(dark);
            let shot = self.steps.iter().map(again).fold(shot, Shot::then);
            let to = format!("target/shots/sa-ui-plan/{}-{}.png", self.name, if dark { "dark" } else { "light" });
            let (view, wait) = (self.view, self.wait);
            shot.run(to, |ui| {
                // a quarter of a second passes between two frames here
                ui.ctx().options_mut(|o| o.input_options.max_double_click_delay = 0.6);
                a.tick(&mut s, ui.ctx());
                let t = Instant::now();
                while wait && a.is_working() && t.elapsed().as_secs() < 15 {
                    a.tick(&mut s, ui.ctx());
                    std::thread::sleep(Duration::from_millis(5));
                }
                ui.spacing_mut().item_spacing = vec2(8.0, 6.0);
                Frame::new().show(ui, |ui| match view {
                    B => b.show(ui, &mut s, &mut a),
                    D => d.show(ui, &mut s, &mut a),
                    C => c.show(ui, &mut s, &mut a),
                });
            });
        }
    }
}

fn again(d: &Do) -> Do {
    match d {
        Do::Text(t) => Do::Text(t),
        Do::Key(k, m) => Do::Key(*k, *m),
        Do::Click(p) => Do::Click(*p),
        Do::DoubleClick(p) => Do::DoubleClick(*p),
        Do::Move(p) => Do::Move(*p),
        Do::Drag(a, b) => Do::Drag(*a, *b),
        Do::Hold(a, b) => Do::Hold(*a, *b),
        Do::Scroll(p, y) => Do::Scroll(*p, *y),
        Do::Wait => Do::Wait,
    }
}

fn send() -> Do {
    Do::Key(Key::Enter, Modifiers::COMMAND)
}

fn click(x: f32, y: f32) -> Do {
    Do::Click(pos2(x, y))
}

/// A made-up reference picture: a lamp over a dark sea.
fn picture(w: u32, h: u32) -> Vec<u8> {
    let img = image::RgbImage::from_fn(w, h, |x, y| {
        let (u, v) = (x as f32 / w as f32 - 0.62, y as f32 / h as f32 - 0.4);
        let glow = (-(u * u + v * v) * 14.0).exp();
        let sea = if v > 0.22 { 0.55 + 0.1 * ((y as f32 * 0.35).sin() * (x as f32 * 0.02).cos()) } else { 1.0 };
        let c = |base: f32, lit: f32| ((base * (1.2 - v) + lit * glow) * sea).clamp(0.0, 255.0) as u8;
        image::Rgb([c(38.0, 215.0), c(52.0, 160.0), c(72.0, 80.0)])
    });
    let mut out = std::io::Cursor::new(Vec::new());
    img.write_to(&mut out, image::ImageFormat::Png).expect("a picture");
    out.into_inner()
}

fn words(s: &Session, para: usize, w: &str, c: TagCategory) -> (Id, std::ops::Range<usize>, TagCategory) {
    let p = &s.paras()[para];
    let at = p.text.find(w).expect(w);
    (p.id, at..at + w.len(), c)
}

/// The sample with everything the planning screens know.
fn full() -> Session {
    let mut s = Session::sample();
    let ids: Vec<Id> = s.scenes().iter().map(|x| x.id).collect();
    let tags = [
        words(&s, 1, "lantern", TagCategory::Props),
        words(&s, 1, "Rain", TagCategory::Sfx),
        words(&s, 2, "Toolbox", TagCategory::Props),
        words(&s, 8, "iron stairs", TagCategory::Set),
    ];
    s.add_tags(&tags);
    s.add_picture("jetty-night.png", picture(1200, 800));
    let samples: Vec<Id> = [4, 10].map(|i| s.paras()[i].id).into();
    let mut n = 9000;
    let mut id = || {
        n += 1;
        Id(n)
    };
    s.edit_side("sample", |x| {
        let mut card = |title: &str, text: &str, color, at: (f32, f32), scene| {
            let c = Card { id: id(), title: title.into(), text: text.into(), color, ..Card::default() };
            x.cards.push(Card { x: at.0, y: at.1, scene, ..c });
        };
        card(
            "The tired lamp",
            "PAK MAN talks about the lamp as if it were a person.",
            PaperColor::White,
            (0.0, 0.0),
            None,
        );
        card(
            "Why won't he move away?",
            "His wife is buried behind the lighthouse.",
            PaperColor::Yellow,
            (14.0, 176.0),
            None,
        );
        card("Light from two sides", "", PaperColor::White, (262.0, 18.0), None);
        card(
            "ZUL brings a letter",
            "The office decided before AINA even arrived.",
            PaperColor::Blue,
            (536.0, 6.0),
            Some(ids[1]),
        );
        card(
            "Ending",
            "AINA goes up alone. The lamp lights. We never learn who turned it on.",
            PaperColor::White,
            (520.0, 190.0),
            None,
        );
        x.cards[2].picture = Some("jetty-night.png".into());
        let mut act = |name: &str, text: &str, pages| {
            x.acts.push(Act { id: id(), name: name.into(), text: text.into(), pages });
        };
        act("Act 1", "Lamp dead, the night before the inspection", 1.0);
        act("Act 2", "The truth on the jetty", 0.75);
        act("Act 3", "Who lit the lamp", 1.0);
        for (size, angle, movement, content, items, from_ai) in [
            (
                "Wide",
                "Eye level",
                "Static",
                "PAK MAN pours oil while rain runs down the glass behind him.",
                "Lantern",
                false,
            ),
            ("Medium", "Eye level", "Pan", "AINA comes in and puts the toolbox down.", "Toolbox", true),
            (
                "Close-up",
                "Low",
                "Static",
                "The lantern does not light. PAK MAN does not look at her.",
                "Lantern",
                false,
            ),
        ] {
            let scene = ids[0];
            let t = |t: &str| t.to_owned();
            let (size, angle, movement) = (t(size), t(angle), t(movement));
            let (content, items) = (t(content), t(items));
            x.shots.push(Take { id: id(), scene, size, angle, movement, content, items, from_ai });
        }
        x.characters.push(CharacterProfile {
            id: id(),
            name: "AINA".into(),
            age: "28".into(),
            role: "Marine engineer, sent to close the lighthouse".into(),
            wants: "To finish the job before the last boat, and to be forgiven".into(),
            fears: "That she is the one who has to switch it off".into(),
            relations: "PAK MAN taught her as a child. ZUL is her younger cousin.".into(),
            sound: vec!["Short sentences".into(), "answers with a question".into()],
            calls: "PAK MAN “Pak Man”, ZUL “dik”".into(),
            avoid: vec!["Sorry".into()],
            samples,
            ..CharacterProfile::default()
        });
        for i in &mut x.items {
            if i.name == "lantern" {
                (i.quantity, i.status) = ("2, one spare".into(), "Borrow".into());
                i.notes = "Must pour real oil. Ask the museum first.".into();
            }
        }
    });
    s
}

fn empty() -> Session {
    Session::new(Project::blank("empty"))
}

/// A long script with long names, 80 cards and a tag in every scene.
fn long() -> Session {
    let mut p = Project::blank("long");
    p.paras.clear();
    for i in 0..60 {
        let head = format!("INT./EXT. THE KEEPER'S OLD STONE COTTAGE BEHIND THE LIGHTHOUSE, ROOM {i} - BEFORE DAWN");
        let who = ["AINA", "PAK MAN", "ZUL", "CAPTAIN ABDUL RAHMAN BIN ISMAIL"][i % 4];
        for (e, t) in [
            (Element::SceneHeading, head.as_str()),
            (Element::Action, "Rain hammers the windows and the old lantern stays dark. "),
            (Element::Character, who),
            (Element::Dialogue, "They come tomorrow, every year they say they come tomorrow, and nobody ever does."),
            (Element::Character, "AINA"),
            (Element::Dialogue, "Is she dead?"),
        ] {
            let x = p.para(e, t.repeat(if e == Element::Action { 1 + i % 5 } else { 1 }));
            p.paras.push(x);
        }
    }
    let mut s = Session::new(p);
    let paras: Vec<usize> = s.scenes().iter().map(|x| x.paras.start + 1).collect();
    let tags: Vec<_> = paras.iter().map(|i| words(&s, *i, "old lantern", TagCategory::Props)).collect();
    s.add_tags(&tags);
    let first = s.scenes()[0].id;
    s.edit_side("many", |x| {
        for i in 0..80u64 {
            let (a, b) = ((i % 10) as f32, (i / 10) as f32);
            x.cards.push(Card {
                id: Id(20_000 + i),
                title: if i == 0 {
                    "A very long title that goes on and on until it needs a third line, and then more".into()
                } else {
                    format!("Idea {}", i + 1)
                },
                text: "The lamp is dead, but the ships still depend on it. ".repeat(1 + (i % 3) as usize),
                color: if i % 7 == 3 {
                    PaperColor::Pink
                } else if i % 5 == 2 {
                    PaperColor::Yellow
                } else {
                    PaperColor::White
                },
                x: a * 246.0,
                y: b * 196.0 + (i * 7 % 30) as f32,
                ..Card::default()
            });
        }
        for i in 0..30u64 {
            x.shots.push(Take {
                id: Id(30_000 + i),
                scene: first,
                size: "Medium close-up".into(),
                angle: "Over the shoulder".into(),
                movement: "Tracking".into(),
                content: "She crosses the whole room without a word. ".repeat(1 + (i % 4) as usize),
                items: "Old lantern, toolbox, rope".into(),
                from_ai: i % 2 == 0,
            });
        }
    });
    s
}

fn main() {
    // the app's own set of templates on the Idea Board
    for (name, n, malay) in [("set-film", 0, false), ("set-telemovie", 3, true)] {
        let t = &sa_session::template_set(malay)[n];
        let s = Session::from_file_template(&t.path, malay, "Writer", false).expect("one of the set");
        scene(name, B, "", vec![]).with(s).run();
    }
    let hold = |a: Pos2, b: Pos2| Do::Hold(a, b);
    let idea = || {
        vec![click(995.0, 34.0), Do::Text("A lamp that lights by itself, and the woman sent to switch it off"), send()]
    };
    scene("board", B, "exit 1", vec![]).run();
    scene("board-chosen", B, "exit 1", vec![click(900.0, 190.0)]).run();
    scene("board-edit", B, "exit 1", vec![Do::DoubleClick(pos2(1100.0, 380.0)), Do::Text("The key under the stone")])
        .run();
    scene("board-drag", B, "exit 1", vec![hold(pos2(900.0, 380.0), pos2(1130.0, 260.0))]).run();
    scene("board-lane-drag", B, "exit 1", vec![hold(pos2(200.0, 716.0), pos2(1000.0, 716.0))]).run();
    scene("board-idea", B, "exit 1", vec![click(995.0, 34.0)]).run();
    scene("board-waiting", B, &says(CARDS), idea()).run();
    scene("board-offline", B, &fails("Unable to connect to API (ConnectionRefused)"), idea()).run();
    scene("board-empty", B, "exit 1", vec![]).with(empty()).run();
    scene("board-many", B, "exit 1", vec![]).with(long()).run();

    scene("breakdown", D, "exit 1", vec![]).run();
    scene("breakdown-empty", D, "exit 1", vec![]).with(empty()).run();
    scene("breakdown-long", D, "exit 1", vec![]).with(long()).run();
    scene("breakdown-tags", D, &says(TAGS), vec![click(1062.0, 34.0), send()]).run();
    scene("breakdown-shots", D, &says(SHOTS), vec![click(1128.0, 486.0), send()]).run();

    scene("characters", C, "exit 1", vec![]).run();
    scene("characters-empty", C, "exit 1", vec![]).with(empty()).run();
    scene("characters-long", C, "exit 1", vec![]).with(long()).run();
}
