//! For tests: works a drawn screen by the names that VoiceOver reads out.

use egui::accesskit::{Action, Role};
use egui::{Context, Event, Key, Modifiers, PointerButton, RawInput, Rect, Ui, Vec2, pos2, vec2};

pub struct Hand<T> {
    /// The screen and what it works on.
    pub on: T,
    draw: fn(&mut Ui, &mut T),
    size: Vec2,
    ctx: Context,
    time: f64,
    seen: Vec<Seen>,
}

#[derive(Clone, Debug)]
struct Seen {
    name: String,
    role: Role,
    rect: Rect,
    works: bool,
}

pub const CMD: Modifiers = Modifiers { mac_cmd: true, ..Modifiers::COMMAND };

impl<T> Hand<T> {
    pub fn new((w, h): (f32, f32), on: T, draw: fn(&mut Ui, &mut T)) -> Self {
        let ctx = Context::default();
        sa_kit::setup(&ctx, false);
        ctx.enable_accesskit();
        let mut h = Hand { on, draw, size: vec2(w, h), ctx, time: 0.0, seen: Vec::new() };
        h.rest();
        h
    }

    pub fn frame(&mut self, events: Vec<Event>) {
        self.time += 1.0 / 60.0;
        let screen_rect = Some(Rect::from_min_size(egui::Pos2::ZERO, self.size));
        let input = RawInput { screen_rect, time: Some(self.time), events, ..Default::default() };
        let (draw, on) = (self.draw, &mut self.on);
        let mut out = self.ctx.clone().run_ui(input, |ui| draw(ui, on));
        // nothing is drawn
        out.textures_delta.clear();
        let nodes = out.platform_output.accesskit_update.expect("names").nodes;
        // the scroll bars are egui's own
        let seen = nodes.iter().filter(|(_, n)| n.role() != Role::ScrollBar).filter_map(|(_, n)| {
            let b = n.bounds()?;
            Some(Seen {
                name: n.label().or(n.value()).unwrap_or_default().to_owned(),
                role: n.role(),
                rect: Rect::from_min_max(pos2(b.x0 as f32, b.y0 as f32), pos2(b.x1 as f32, b.y1 as f32)),
                works: !n.is_disabled() && (n.role() == Role::TextInput || n.supports_action(Action::Click)),
            })
        });
        self.seen = seen.collect();
    }

    /// Until everything stands still.
    pub fn rest(&mut self) {
        for _ in 0..4 {
            self.frame(Vec::new());
        }
    }

    pub fn has(&self, name: &str) -> bool {
        self.seen.iter().any(|x| x.name.starts_with(name))
    }

    pub fn press(&mut self, name: &str) {
        self.press_on(name, None);
    }
    /// The control with this name on the line that starts with `line`.
    pub fn press_beside(&mut self, line: &str, name: &str) {
        let at = self.seen.iter().find(|x| x.name.starts_with(line)).unwrap_or_else(|| self.lost(line));
        self.press_on(name, Some(at.rect.center().y));
    }
    fn press_on(&mut self, name: &str, y: Option<f32>) {
        let on_line = |x: &&Seen| y.is_none_or(|y| x.rect.y_range().contains(y));
        let mut all = self.seen.iter().filter(|x| x.works && x.name == name);
        let pos = all.find(on_line).unwrap_or_else(|| self.lost(name)).rect.center();
        assert!(Rect::from_min_size(egui::Pos2::ZERO, self.size).contains(pos), "{name:?} is out of view: {pos:?}");
        self.frame(vec![Event::PointerMoved(pos)]);
        for pressed in [true, false] {
            let button = PointerButton::Primary;
            self.frame(vec![Event::PointerButton { pos, button, pressed, modifiers: Modifiers::NONE }]);
        }
        self.rest();
    }
    fn lost(&self, name: &str) -> ! {
        let names: Vec<_> = self.seen.iter().map(|x| (&x.name, x.works)).collect();
        panic!("no {name:?} in {names:#?}")
    }

    pub fn point_at(&mut self, line: &str) {
        let at = self.seen.iter().find(|x| x.name.starts_with(line)).unwrap_or_else(|| self.lost(line));
        self.frame(vec![Event::PointerMoved(at.rect.center())]);
        self.rest();
    }

    pub fn key(&mut self, key: Key, modifiers: Modifiers) {
        for pressed in [true, false] {
            let k = Event::Key { key, physical_key: None, pressed, repeat: false, modifiers };
            self.frame(vec![Event::ModifiersChanged(modifiers), k]);
        }
        self.frame(vec![Event::ModifiersChanged(Modifiers::NONE)]);
        self.rest();
    }

    /// Typed into whatever has the keyboard.
    pub fn text(&mut self, t: &str) {
        self.frame(vec![Event::Text(t.into())]);
        self.rest();
    }

    /// Every control has a name, and nothing sticks out at the sides.
    pub fn check(&self, state: &str) {
        for x in self.seen.iter().filter(|x| x.role != Role::Window && x.role != Role::GenericContainer) {
            assert!(!x.works || !x.name.trim().is_empty(), "{state}: no name: {x:?}");
            let inside = x.rect.left() >= -0.5 && x.rect.right() <= self.size.x + 0.5;
            assert!(inside, "{state}: outside {:?}: {x:?}", self.size);
        }
    }
}
