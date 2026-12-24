//! For tests: works the drawn panel by the names that VoiceOver reads out.

use crate::{Assistant, Event};
use egui::accesskit::{Action, Role, Toggled};
use egui::{Context, Key, Modifiers, OutputCommand, PointerButton, RawInput, Rect, pos2, vec2};
use sa_session::Session;
use std::time::{Duration, Instant};

pub struct Hand {
    pub a: Assistant,
    pub s: Session,
    /// What the panel told the app, and what it copied.
    pub events: Vec<Event>,
    pub copied: String,
    pub seen: Vec<Seen>,
    pub size: egui::Vec2,
    ctx: Context,
    time: f64,
}

#[derive(Clone, Debug)]
pub struct Seen {
    pub name: String,
    pub role: Role,
    pub rect: Rect,
    /// It can be clicked.
    pub on: bool,
    pub chosen: bool,
}

impl Hand {
    pub fn new(a: Assistant, s: Session) -> Self {
        let ctx = Context::default();
        sa_kit::setup(&ctx, false);
        ctx.enable_accesskit();
        let (size, time) = (vec2(270.0, 748.0), 0.0);
        let mut h = Hand { a, s, events: Vec::new(), copied: String::new(), seen: Vec::new(), size, ctx, time };
        h.rest();
        h
    }

    pub fn frame(&mut self, events: Vec<egui::Event>) {
        self.time += 1.0 / 60.0;
        let screen_rect = Some(Rect::from_min_size(pos2(0.0, 0.0), self.size));
        let input = RawInput { screen_rect, time: Some(self.time), events, ..Default::default() };
        let (a, s, told) = (&mut self.a, &mut self.s, &mut self.events);
        let mut out = self.ctx.clone().run_ui(input, |ui| told.extend(a.show(ui, s)));
        // nothing is drawn
        out.textures_delta.clear();
        for c in &out.platform_output.commands {
            if let OutputCommand::CopyText(t) = c {
                self.copied.clone_from(t);
            }
        }
        let all = out.platform_output.accesskit_update.expect("names").nodes;
        // the scroll bars are egui's own
        let seen = all.iter().filter(|(_, n)| n.role() != Role::ScrollBar).filter_map(|(_, n)| {
            let (b, name) = (n.bounds()?, n.label().or(n.value()).unwrap_or_default());
            Some(Seen {
                name: name.to_owned(),
                role: n.role(),
                rect: Rect::from_min_max(pos2(b.x0 as f32, b.y0 as f32), pos2(b.x1 as f32, b.y1 as f32)),
                on: n.supports_action(Action::Click) && !n.is_disabled(),
                chosen: n.toggled() == Some(Toggled::True),
            })
        });
        self.seen = seen.collect();
    }

    /// Until everything stands still.
    pub fn rest(&mut self) {
        for _ in 0..20 {
            self.frame(Vec::new());
        }
    }

    /// Until the AI has answered, asked or failed.
    pub fn settle(&mut self) {
        let t = Instant::now();
        while self.a.is_working() {
            assert!(t.elapsed().as_secs() < 20, "no answer");
            self.frame(Vec::new());
            std::thread::sleep(Duration::from_millis(3));
        }
        self.rest();
    }

    /// The first with exactly this name, or else the first that starts with it.
    pub fn find(&self, name: &str) -> Option<&Seen> {
        let exact = self.seen.iter().find(|x| x.name == name);
        exact.or_else(|| self.seen.iter().find(|x| x.name.starts_with(name)))
    }
    pub fn has(&self, name: &str) -> bool {
        self.find(name).is_some()
    }
    pub fn can(&self, name: &str) -> bool {
        self.seen.iter().any(|x| x.on && x.name.starts_with(name))
    }

    pub fn press(&mut self, name: &str) {
        self.click(name, PointerButton::Primary);
    }
    pub fn click(&mut self, name: &str, button: PointerButton) {
        let names = || self.seen.iter().map(|x| x.name.as_str()).collect::<Vec<_>>();
        let x = self.find(name).unwrap_or_else(|| panic!("no {name:?} in {:#?}", names()));
        assert!(x.on, "{name:?} is off");
        let pos = x.rect.center();
        assert!(Rect::from_min_size(pos2(0.0, 0.0), self.size).contains(pos), "{name:?} is out of view: {pos:?}");
        self.frame(vec![egui::Event::PointerMoved(pos)]);
        for pressed in [true, false] {
            self.frame(vec![egui::Event::PointerButton { pos, button, pressed, modifiers: Modifiers::NONE }]);
        }
        self.rest();
    }

    pub fn point_at(&mut self, name: &str) {
        let pos = self.find(name).expect(name).rect.left_center() + vec2(20.0, 0.0);
        self.frame(vec![egui::Event::PointerMoved(pos)]);
        self.rest();
    }

    pub fn key(&mut self, key: Key, modifiers: Modifiers) {
        for pressed in [true, false] {
            let k = egui::Event::Key { key, physical_key: None, pressed, repeat: false, modifiers };
            self.frame(vec![egui::Event::ModifiersChanged(modifiers), k]);
        }
        self.frame(vec![egui::Event::ModifiersChanged(Modifiers::NONE)]);
        self.rest();
    }

    /// Typed into whatever has the keyboard.
    pub fn text(&mut self, t: &str) {
        self.frame(vec![egui::Event::Text(t.into())]);
        self.rest();
    }

    /// Every control has a name, nothing sticks out at the sides, and the message box is whole.
    pub fn check(&self, state: &str) {
        let (w, h) = (self.size.x, self.size.y);
        let state = format!("{state}, {w} x {h}");
        for x in self.seen.iter().filter(|x| !matches!(x.role, Role::Window | Role::GenericContainer)) {
            assert!(!x.on || !x.name.trim().is_empty(), "{state}: no name at {:?}", x.rect);
            assert!(x.rect.left() >= 0.0 && x.rect.right() <= w, "{state}: {:?} at {:?}", x.name, x.rect);
        }
        // from top to bottom, whatever is there; what is scrolled away still tells its place
        let order = [
            "Assistant",
            "Next suggestion",
            "Reject",
            "Will read:",
            "Message to the Assistant",
            "Read all",
            "Send",
            "Cancel",
        ];
        let all: Vec<&Seen> = order.iter().filter_map(|n| self.seen.iter().find(|x| x.name.starts_with(n))).collect();
        assert!(all.iter().any(|x| x.name.starts_with("Message")), "{state}: no message box");
        for (i, a) in all.iter().enumerate() {
            assert!(a.rect.bottom() <= h && a.rect.top() > 0.0, "{state}: {:?} at {:?}", a.name, a.rect);
            for b in &all[i + 1..] {
                assert!(!a.rect.shrink(1.0).intersects(b.rect), "{state}: {:?} on {:?}", a.name, b.name);
            }
        }
    }
}
