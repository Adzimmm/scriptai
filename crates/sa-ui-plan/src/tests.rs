//! The screens worked by the names that VoiceOver reads out, and what the AI's answers may change.

use crate::ai::{Ai, Job};
use crate::fake::{Fake, fails, fake, says};
use crate::{Board, Breakdown, Characters, Event};
use egui::accesskit::Action;
use egui::{Context, Key, Modifiers, PointerButton, Pos2, RawInput, Rect, pos2, vec2};
use sa_ai::Brain;
use sa_model::{Card, CharacterProfile, Id, Pos, TagCategory};
use sa_session::Session;
use std::time::Instant;

const TAGS: &str = r#""tags":[{"key":"p2","words":"old lantern","category":"Props"},{"key":"p3","words":"Toolbox","category":"Props"},{"key":"p3","words":"no such words","category":"Set"}]"#;
const CARDS: &str = r#""cards":[{"title":"The logbook","text":"Empty pages."},{"title":"Ships","text":"Out there."}]"#;
const SHOTS: &str = r#""shots":[{"size":"Wide","angle":"Low","movement":"Static","content":"Rain.","items":""},{"size":"Insert","angle":"High","movement":"Static","content":"Oil.","items":"lantern"}]"#;
const VOICE: &str = r#""rewrites":[{"key":"p5","options":["Is she dead?"],"reason":"Shorter."}]"#;

struct Hand {
    s: Session,
    ai: Ai,
    board: Board,
    breakdown: Breakdown,
    characters: Characters,
    /// 0 Board, 1 Breakdown, 2 Characters.
    screen: u8,
    told: Vec<Event>,
    seen: Vec<(String, Rect, bool)>,
    ctx: Context,
    time: f64,
    _brain: Fake,
}

impl Hand {
    fn new(screen: u8, s: Session, answer: &str) -> Hand {
        let brain = fake(&says(answer));
        let ctx = Context::default();
        sa_kit::setup(&ctx, false);
        ctx.enable_accesskit();
        let ai = Ai::new(brain.runner.clone(), Brain::Claude);
        let (board, breakdown, characters) = Default::default();
        let (told, seen) = Default::default();
        let mut h = Hand { s, ai, board, breakdown, characters, screen, told, seen, ctx, time: 0.0, _brain: brain };
        h.rest();
        h
    }

    fn frame(&mut self, events: Vec<egui::Event>) {
        self.time += 1.0 / 60.0;
        let screen_rect = Some(Rect::from_min_size(Pos2::ZERO, vec2(1280.0, 748.0)));
        let input = RawInput { screen_rect, time: Some(self.time), events, ..Default::default() };
        let ctx = self.ctx.clone();
        let mut out = ctx.run_ui(input, |ui| {
            self.ai.tick(&mut self.s, ui.ctx());
            let (s, ai) = (&mut self.s, &mut self.ai);
            self.told.extend(match self.screen {
                0 => self.board.show(ui, s, ai),
                1 => self.breakdown.show(ui, s, ai),
                _ => self.characters.show(ui, s, ai),
            });
        });
        out.textures_delta.clear();
        let nodes = out.platform_output.accesskit_update.expect("names").nodes;
        let one = |n: &egui::accesskit::Node| {
            let (b, name) = (n.bounds()?, n.label().or(n.value()).unwrap_or_default().to_owned());
            let r = Rect::from_min_max(pos2(b.x0 as f32, b.y0 as f32), pos2(b.x1 as f32, b.y1 as f32));
            Some((name, r, n.supports_action(Action::Click) && !n.is_disabled()))
        };
        self.seen = nodes.iter().filter_map(|(_, n)| one(n)).collect();
    }

    fn rest(&mut self) {
        (0..6).for_each(|_| self.frame(Vec::new()));
    }

    fn at(&self, name: &str) -> Pos2 {
        let all = || self.seen.iter().map(|x| &x.0).collect::<Vec<_>>();
        let exact = self.seen.iter().find(|x| x.0 == name);
        let hit = exact.or_else(|| self.seen.iter().find(|x| x.0.starts_with(name)));
        let hit = hit.unwrap_or_else(|| panic!("no {name}: {:?}", all()));
        hit.1.center()
    }
    fn has(&self, name: &str) -> bool {
        self.seen.iter().any(|x| x.0.starts_with(name))
    }

    fn button(&mut self, pos: Pos2, pressed: bool) {
        let (button, modifiers) = (PointerButton::Primary, Modifiers::NONE);
        self.frame(vec![egui::Event::PointerMoved(pos)]);
        self.frame(vec![egui::Event::PointerButton { pos, button, pressed, modifiers }]);
    }
    fn click(&mut self, pos: Pos2) {
        self.button(pos, true);
        self.button(pos, false);
    }
    fn press(&mut self, name: &str) {
        self.click(self.at(name));
        self.rest();
    }
    fn drag(&mut self, from: Pos2, to: Pos2) {
        self.button(from, true);
        (1..=5).for_each(|i| self.frame(vec![egui::Event::PointerMoved(from + (to - from) * (i as f32 / 5.0))]));
        self.button(to, false);
        self.rest();
    }
    fn text(&mut self, t: &str) {
        self.frame(vec![egui::Event::Text(t.into())]);
        self.rest();
    }
    fn key(&mut self, key: Key) {
        let modifiers = Modifiers::NONE;
        for pressed in [true, false] {
            self.frame(vec![egui::Event::Key { key, physical_key: None, pressed, repeat: false, modifiers }]);
        }
        self.rest();
    }
}

/// The answer to one job.
fn asked(answer: &str, s: &mut Session, job: &Job) -> (Fake, Ai) {
    run(&says(answer), s, job)
}

fn run(script: &str, s: &mut Session, job: &Job) -> (Fake, Ai) {
    let f = fake(script);
    let mut ai = Ai::new(f.runner.clone(), Brain::Claude);
    let ctx = Context::default();
    assert!(ai.send(s, &ctx, job.clone()));
    let t = Instant::now();
    while ai.is_working() {
        assert!(t.elapsed().as_secs() < 20, "no answer");
        ai.tick(s, &ctx);
        std::thread::sleep(std::time::Duration::from_millis(3));
    }
    (f, ai)
}

fn given(f: &Fake) -> String {
    std::fs::read_to_string(f.dir.join("in1")).unwrap_or_default()
}

fn with_card() -> Session {
    let mut s = Session::sample();
    let c = Card { id: Id(900), title: "The key".into(), text: "Under a stone.".into(), ..Card::default() };
    s.edit_side("x", |x| x.cards.push(c));
    s
}

#[test]
fn waiting_tags_follow_their_words_and_are_confirmed_in_one_step() {
    let mut s = Session::sample();
    let scene = s.scenes()[0].id;
    let before = s.revision();
    let (f, mut ai) = asked(TAGS, &mut s, &Job::Tags(scene));
    // the heading and Action only
    assert!(given(&f).contains("old lantern") && !given(&f).contains("She's just tired"));
    assert_eq!((s.revision(), ai.tags.len()), (before, 2));
    s.place_cursor(Pos::new(1, 0), false);
    s.insert_text("Hujan é 🌧. ");
    let paras = s.scenes()[0].paras.clone();
    let found = ai.tags_in(&s, &paras);
    assert_eq!(&s.paras()[1].text[found[0].2.clone()], "old lantern");
    assert!(s.tags(paras.clone()).is_empty());
    let ids: Vec<u64> = ai.tags.iter().map(|t| t.id).collect();
    assert_eq!(ai.confirm_tags(&mut s, &ids), 2);
    assert_eq!((s.tags(paras.clone()).len(), ai.tags.len()), (2, 0));
    s.undo();
    assert!(s.tags(paras).is_empty() && s.side().items.is_empty());
}

#[test]
fn cards_and_shots_wait_until_they_are_kept() {
    let mut s = Session::sample();
    let before = s.revision();
    let idea = Job::Cards { idea: "A lamp".into(), length: "15 minutes".into() };
    let (f, mut ai) = asked(CARDS, &mut s, &idea);
    assert!(given(&f).contains("15 minutes") && !given(&f).contains("PAK MAN"));
    assert_eq!((s.revision(), ai.cards.len()), (before, 2));
    ai.cards[1].keep = true;
    Board::default().keep(&mut s, &mut ai);
    assert_eq!((s.side().cards.len(), s.side().cards[0].title.as_str(), ai.cards.len()), (1, "Ships", 1));
    s.undo();
    assert!(s.side().cards.is_empty());

    let scene = s.scenes()[0].id;
    let (_f, mut ai) = asked(SHOTS, &mut s, &Job::Shots(scene));
    assert!(s.side().shots.is_empty() && ai.shots.len() == 2);
    let ids: Vec<u64> = ai.shots.iter().map(|x| x.id).collect();
    assert_eq!(ai.keep_shots(&mut s, &ids), 2);
    assert!(s.side().shots.iter().all(|x| x.from_ai && x.scene == scene && !x.id.is_none()));
    s.undo();
    assert!(s.side().shots.is_empty());
}

#[test]
fn a_voice_waits_on_the_page() {
    let mut s = Session::sample();
    let line = s.paras()[4].clone();
    s.edit_side("x", |x| {
        x.characters.push(CharacterProfile { name: "AINA".into(), dialect: "Utara".into(), ..Default::default() });
    });
    let (f, _ai) = asked(VOICE, &mut s, &Job::Voice(line.id));
    assert!(given(&f).contains("Utara") && !given(&f).contains("Rain hammers"));
    assert_eq!((s.suggestions().len(), &s.paras()[4].text), (1, &line.text));
}

#[test]
fn nothing_is_asked_for_a_private_script_or_without_a_program() {
    let f = fake(&says(TAGS));
    let mut s = Session::sample();
    let scene = s.scenes()[0].id;
    let mut none = f.runner.clone();
    none.claude = Some("/nowhere/claude".into());
    assert!(!Ai::new(none, Brain::Claude).offers(&s));
    let mut ai = Ai::new(f.runner.clone(), Brain::Claude);
    assert!(ai.offers(&s));
    s.edit_side("x", |x| x.settings.private = true);
    assert!(!ai.offers(&s) && !ai.send(&mut s, &Context::default(), Job::Tags(scene)));
    assert!(!f.dir.join("runs").exists());
}

#[test]
fn a_problem_changes_nothing() {
    let mut s = Session::sample();
    let (before, scene) = (s.revision(), s.scenes()[0].id);
    let (_f, ai) = run(&fails("Unable to connect to API (ConnectionRefused)"), &mut s, &Job::Shots(scene));
    assert_eq!((s.revision(), ai.shots.len()), (before, 0));
    assert!(ai.has_trouble());
}

#[test]
fn a_card_by_hand() {
    let mut h = Hand::new(0, Session::sample(), CARDS);
    let place = pos2(500.0, 250.0);
    // left empty, it is not kept
    h.click(place);
    h.click(place);
    h.rest();
    h.key(Key::Escape);
    assert!(h.s.side().cards.is_empty());
    h.time += 1.0;
    h.click(place);
    h.click(place);
    h.rest();
    h.text("The key");
    h.key(Key::Enter);
    h.text("Under a stone é.");
    h.key(Key::Escape);
    let c = h.s.side().cards[0].clone();
    assert_eq!((c.title.as_str(), c.text.as_str()), ("The key", "Under a stone é."));
    h.s.undo();
    assert!(h.s.side().cards.is_empty());
}

#[test]
fn moving_a_card_is_one_step() {
    let mut h = Hand::new(0, with_card(), CARDS);
    let from = h.at("The key");
    h.drag(from, from + vec2(120.0, 40.0));
    let c = h.s.side().cards[0].clone();
    assert!((c.x - 120.0).abs() <= 1.0 && (c.y - 40.0).abs() <= 1.0, "{c:?}");
    h.s.undo();
    assert_eq!((h.s.side().cards[0].x, h.s.side().cards.len()), (0.0, 1));
    // to the script: the summary of a new scene
    let scenes = h.s.scenes().len();
    h.rest();
    h.press("The key");
    h.press("Send to script");
    h.press("A new scene at the end");
    assert_eq!(h.s.scenes().len(), scenes + 1);
    let head = &h.s.paras()[h.s.scenes()[scenes].paras.start];
    assert_eq!(head.scene.as_ref().unwrap().summary, "Under a stone.");
    h.press("Undo");
    assert_eq!((h.s.scenes().len(), h.s.side().cards[0].scene), (scenes, None));
}

#[test]
fn dragging_a_scene_and_the_end_of_an_act() {
    let mut h = Hand::new(0, Session::sample(), CARDS);
    let first = h.s.scenes()[0].id;
    let (a, b) = (h.at("Scene 1, "), h.at("Scene 3, "));
    h.drag(a, b + vec2(100.0, 0.0));
    assert_eq!(h.s.scenes()[2].id, first);
    h.press("Undo");
    assert_eq!(h.s.scenes()[0].id, first);
    h.press("Plan three Acts");
    let long = h.s.side().acts[0].pages;
    let end = h.at("Target length of Act 1");
    h.drag(end, end + vec2(150.0, 0.0));
    assert!(h.s.side().acts[0].pages > long);
    h.s.undo();
    assert_eq!(h.s.side().acts[0].pages, long);
}

#[test]
fn tagging_with_a_number() {
    let mut h = Hand::new(1, Session::sample(), TAGS);
    let before: Vec<String> = h.s.paras().iter().map(|p| p.text.clone()).collect();
    // the second line of the first paragraph begins with it
    h.click(pos2(290.0, 134.0));
    h.rest();
    h.text("1");
    let x = h.s.side().items[0].clone();
    assert_eq!((h.s.tags(0..3).len(), x.name.as_str(), x.category), (1, "lantern", TagCategory::Props));
    // several words with the mouse, the category from the list
    h.drag(pos2(270.0, 114.0), pos2(360.0, 114.0));
    h.press("Sound");
    assert_eq!(h.s.side().items[1].name, "Rain hammers");
    assert!(h.s.paras().iter().map(|p| &p.text).eq(&before));
    h.s.undo();
    h.rest();
    h.press("lantern");
    // its details are open: one step for what is typed
    h.press("Quantity");
    h.text("two");
    h.press("Status");
    assert_eq!(h.s.side().items[0].quantity, "two");
    h.press("Remove tag");
    assert!(h.s.tags(0..3).is_empty() && h.s.side().items.len() == 1);
    h.press("Next scene");
    assert_eq!(h.s.scene_here(), Some(1));
}

#[test]
fn a_shot_by_hand() {
    let mut h = Hand::new(1, Session::sample(), SHOTS);
    h.press("Shot");
    let scene = h.s.scenes()[0].id;
    assert_eq!(h.s.side().shots.len(), 1);
    h.text("Wide");
    // Return in the last row makes the next shot
    h.key(Key::Enter);
    let shots = &h.s.side().shots;
    assert_eq!((shots.len(), shots[0].size.as_str(), shots[1].scene), (2, "Wide", scene));
    assert!(h.has("Shot 1B") && h.has("Size, 1B"));
}

#[test]
fn a_profile_by_hand() {
    let mut h = Hand::new(2, Session::sample(), VOICE);
    h.press("Age");
    h.text("28");
    h.press("Role");
    let c = h.s.side().characters[0].clone();
    assert_eq!((c.name.as_str(), c.age.as_str()), ("AINA", "28"));
    h.press("Rename");
    (0..4).for_each(|_| h.key(Key::Backspace));
    h.text("Alia");
    h.key(Key::Enter);
    assert!(h.s.cast().iter().any(|c| c.name == "ALIA") && !h.s.cast().iter().any(|c| c.name == "AINA"));
    assert_eq!(h.s.side().characters[0].name.to_uppercase(), "ALIA");
    h.s.undo();
    assert!(h.s.cast().iter().any(|c| c.name == "AINA"));
}

#[test]
fn an_empty_script_says_what_will_be_here() {
    let words = ["Double-click to write a card", "No scenes yet", "No characters yet"];
    for (i, w) in words.into_iter().enumerate() {
        let p = sa_model::Project::blank("empty");
        assert!(Hand::new(i as u8, Session::new(p), CARDS).has(w), "{w}");
    }
}

#[test]
fn large_pictures_are_made_smaller() {
    let png = |w, h| {
        let mut out = std::io::Cursor::new(Vec::new());
        image::RgbImage::new(w, h).write_to(&mut out, image::ImageFormat::Png).unwrap();
        out.into_inner()
    };
    let mut s = Session::sample();
    let mut b = Board::default();
    b.add_picture(&mut s, "big.png", png(3000, 1500)).unwrap();
    let name = s.side().cards[0].picture.clone().unwrap();
    let kept = image::load_from_memory(s.picture(&name).unwrap()).unwrap();
    assert_eq!((kept.width(), kept.height()), (1600, 800));
    assert!(b.add_picture(&mut s, "x.png", b"not a picture".to_vec()).is_err());
    assert_eq!(s.side().cards.len(), 1);
}
