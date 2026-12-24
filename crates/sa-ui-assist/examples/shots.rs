//! The panel in every state: `cargo run -p sa-ui-assist --example shots`.

#[path = "../src/fake.rs"]
mod fake;

use egui::{Frame, Key, Modifiers, Vec2, pos2, vec2};
use fake::{Fake, fails, fake, needs, says};
use sa_ai::{Brain, Feature};
use sa_kit::pal;
use sa_kit::shot::{Do, Shot};
use sa_model::{Element, Pos, Project, Selection};
use sa_session::{Op, Session};
use sa_ui_assist::Assistant;
use std::time::{Duration, Instant};

const ZUL: &str = r#""answer":"ZUL learns it in Scene 2. AINA admits it on the jetty. Scene 3 does not mention him.","evidence":[{"scene":"2","key":"","quote":"That lamp has been dark for three nights."},{"scene":"2","key":"","quote":"Kak, why didn't you say so last night?"}]"#;
const REWRITE: &str =
    r#""rewrites":[{"key":"p9","options":["AINA drops the toolbox.","Down goes the toolbox."],"reason":"Shorter."}]"#;

struct Scene {
    name: &'static str,
    session: Session,
    brain: Fake,
    steps: Vec<Do>,
    /// Let the answer come before the next frame.
    wait: bool,
    size: Vec2,
    choose: Option<Feature>,
}

fn scene(name: &'static str, brain: &str, steps: Vec<Do>) -> Scene {
    let session = Session::sample();
    Scene { name, session, brain: fake(brain), steps, wait: true, size: vec2(270.0, 748.0), choose: None }
}

impl Scene {
    fn run(mut self) {
        if let Some(only) = std::env::args().nth(1)
            && !self.name.contains(&only)
        {
            return;
        }
        for dark in [false, true] {
            let _ = std::fs::remove_file(self.brain.dir.join("runs"));
            let mut a = Assistant::new(self.brain.runner.clone(), Brain::Claude);
            match self.choose {
                Some(f) => a.choose(f),
                None => a.focus(),
            }
            let shot = std::mem::take(&mut self.steps);
            self.steps = shot.iter().map(again).collect();
            // the harness leaves 8 points on every side
            let shot = shot.into_iter().fold(Shot::new(self.size.x + 16.0, self.size.y + 16.0).dark(dark), Shot::then);
            let to = format!("target/shots/sa-ui-assist/{}-{}.png", self.name, if dark { "dark" } else { "light" });
            let (s, wait) = (&mut self.session, self.wait);
            let mut nap = !wait;
            shot.run(to, |ui| {
                let t = Instant::now();
                while wait && a.is_working() && t.elapsed().as_secs() < 15 {
                    a.tick(s, ui.ctx());
                    std::thread::sleep(Duration::from_millis(5));
                }
                if a.is_working() && std::mem::take(&mut nap) {
                    std::thread::sleep(Duration::from_millis(2100));
                }
                ui.spacing_mut().item_spacing = vec2(8.0, 6.0);
                Frame::new().fill(pal(ui).panel).show(ui, |ui| a.show(ui, s));
            });
        }
    }
}

fn again(d: &Do) -> Do {
    match d {
        Do::Text(t) => Do::Text(t),
        Do::Key(k, m) => Do::Key(*k, *m),
        Do::Click(p) => Do::Click(*p),
        Do::Move(p) => Do::Move(*p),
        Do::Scroll(p, y) => Do::Scroll(*p, *y),
        _ => Do::Wait,
    }
}

fn enter() -> Do {
    Do::Key(Key::Enter, Modifiers::NONE)
}

fn suggest(s: &mut Session, para: usize, text: &str) {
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
    s.suggest(job, Feature::Rewrite, Brain::Claude, op, String::new());
}

/// Four that wait: one outdated and one whose line is gone.
fn waiting(s: &mut Session) {
    for (i, t) in [
        (4, "Is she dead?"),
        (7, "Not yet."),
        (10, "They come tomorrow."),
        (13, "Every year they say it."),
        (25, "Go home, girl. It is late and the stairs are wet."),
    ] {
        suggest(s, i, t);
    }
    s.place_cursor(Pos::new(13, 0), false);
    s.insert_text("Well. ");
    s.select(Selection { anchor: Pos::new(24, 0), head: Pos::new(26, 0) });
    s.delete_selection("Delete");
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

fn main() {
    let question = "When does ZUL learn the lamp is broken?";
    scene("empty", "exit 1", vec![]).run();
    scene("hover", "exit 1", vec![Do::Move(pos2(100.0, 150.0))]).run();
    let mut x = scene("chosen", "exit 1", vec![]);
    x.choose = Some(Feature::Rewrite);
    x.run();
    let mut x = scene("needs-text", "exit 1", vec![]);
    x.session.place_cursor(Pos::new(3, 0), false);
    x.choose = Some(Feature::Rewrite);
    x.run();
    let line = Do::Key(Key::Enter, Modifiers::SHIFT);
    let typed = vec![
        Do::Text("Make it more tense. PAK MAN must not say that he is afraid, only show it."),
        line,
        Do::Text("Keep the rain, the lantern and the oil on the floor. Shorten AINA's lines, but keep the toolbox."),
    ];
    scene("typed", "exit 1", typed).run();
    let mut x = scene("menu", "exit 1", vec![Do::Click(pos2(233.0, 29.0))]);
    x.choose = None;
    x.run();
    let mut x =
        scene("over", "exit 1", vec![Do::Text(question), Do::Click(pos2(32.0, 735.0)), Do::Click(pos2(240.0, 735.0))]);
    x.session = long();
    x.run();
    let mut x = scene("working", "sleep 30", vec![Do::Text(question), enter()]);
    x.wait = false;
    x.run();
    let why = "The summary does not say whether ZUL comes back.";
    scene("asks", &needs("3", why), vec![Do::Text(question), enter()]).run();
    let mut x = scene("answer", &says(ZUL), vec![Do::Text(question), enter()]);
    x.session.place_cursor(Pos::new(35, 0), false);
    x.run();
    let mut x = scene("rewritten", &says(REWRITE), vec![Do::Text("shorter"), enter()]);
    x.choose = Some(Feature::Rewrite);
    x.run();
    let mut x = scene("suggestions", "exit 1", vec![Do::Move(pos2(100.0, 138.0))]);
    waiting(&mut x.session);
    x.run();
    let mut x = scene("accept-all", "exit 1", vec![Do::Click(pos2(60.0, 91.0))]);
    waiting(&mut x.session);
    x.run();
    scene("offline", &fails("Unable to connect to API (ConnectionRefused)"), vec![Do::Text(question), enter()]).run();
    scene("quota", &fails("You've hit your weekly limit · resets Dec 26, 2:30am"), vec![Do::Text(question), enter()])
        .run();
    scene("signed-out", &fails("Not logged in · Please run /login"), vec![Do::Text(question), enter()]).run();
    let mut x = scene("not-installed", "exit 1", vec![Do::Text(question), enter()]);
    x.brain.runner.claude = Some("/nowhere/claude".into());
    x.run();
    let mut x = scene("private", "exit 1", vec![]);
    x.session.edit_side("Private", |x| x.settings.private = true);
    x.run();
    let much = "AINA and PAK MAN want the same thing and cannot say it to each other. ".repeat(40);
    let much = says(&ZUL.replace("Scene 3 does not mention him.", &much));
    let mut x = scene("long-answer", &much, vec![Do::Text(question), enter()]);
    x.session.place_cursor(Pos::new(35, 0), false);
    x.run();
    let mut x =
        scene("second-question", &says(ZUL), vec![Do::Text(question), enter(), Do::Text("Who else knows?"), enter()]);
    x.session.place_cursor(Pos::new(35, 0), false);
    x.run();
    let mut x = scene("blank-script", "exit 1", vec![]);
    x.session = Session::new(Project::blank("blank"));
    x.run();
    for (name, size) in
        [("low-window", vec2(270.0, 420.0)), ("narrow", vec2(250.0, 748.0)), ("wide", vec2(420.0, 748.0))]
    {
        let mut x = scene(name, &says(ZUL), vec![Do::Text(question), enter()]);
        waiting(&mut x.session);
        x.session.place_cursor(Pos::new(35, 0), false);
        x.size = size;
        x.run();
    }
    let mut x = scene("narrow-not-installed", "exit 1", vec![Do::Text(question), enter()]);
    x.brain.runner.claude = Some("/nowhere/claude".into());
    x.size.x = 250.0;
    x.run();
}
