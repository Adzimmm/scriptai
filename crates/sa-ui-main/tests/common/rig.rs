//! The window played like a writer would: keys and mouse in, then a look at the session. No picture is drawn, and
//! controls are found by the name VoiceOver reads.
#![allow(dead_code)]

use crate::common::Window;
use egui::accesskit::{Action, Role, Toggled};
use egui::{Context, Event as Input, Key, Modifiers, PointerButton, Pos2, RawInput, Rect, Vec2, ViewportCommand};
use egui::{ViewportId, pos2, vec2};
use sa_session::Session;
use sa_ui_main::Event;
use std::time::Duration;

pub const PLAIN: Modifiers = Modifiers::NONE;
pub const CMD: Modifiers = Modifiers { mac_cmd: true, command: true, alt: false, ctrl: false, shift: false };

/// A control as VoiceOver sees it.
#[derive(Clone, Debug)]
pub struct Named {
    pub name: String,
    pub role: Role,
    pub rect: Rect,
    pub on: bool,
    pub enabled: bool,
    /// It can be clicked.
    pub click: bool,
}

pub struct Rig {
    pub ctx: Context,
    pub w: Window,
    pub size: Vec2,
    time: f64,
    pub named: Vec<Named>,
    /// The name of what has the keyboard.
    pub focus: Option<String>,
    /// What the window was asked to do.
    pub sent: Vec<ViewportCommand>,
    pub shapes: usize,
    /// How long egui may sleep after the last frame.
    pub sleep: Duration,
}

impl Rig {
    pub fn new(w: Window) -> Rig {
        Rig::sized(w, 1280.0, 800.0)
    }
    pub fn sized(w: Window, x: f32, y: f32) -> Rig {
        let ctx = Context::default();
        sa_kit::setup(&ctx, false);
        ctx.enable_accesskit();
        let mut r = Rig {
            ctx,
            w,
            size: vec2(x, y),
            time: 0.0,
            named: Vec::new(),
            focus: None,
            sent: Vec::new(),
            shapes: 0,
            sleep: Duration::ZERO,
        };
        r.rest();
        r
    }

    pub fn frame(&mut self, mut events: Vec<Input>) {
        self.time += 1.0 / 60.0;
        let held = events.iter().find_map(|e| match e {
            Input::Key { modifiers, .. } | Input::PointerButton { modifiers, .. } => Some(*modifiers),
            _ => None,
        });
        events.insert(0, Input::ModifiersChanged(held.unwrap_or_default()));
        let raw = RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, self.size)),
            time: Some(self.time),
            events,
            ..Default::default()
        };
        let w = &mut self.w;
        let mut out = self.ctx.run_ui(raw, |ui| w.draw(ui));
        out.textures_delta.clear();
        self.shapes = out.shapes.len();
        let view = &out.viewport_output[&ViewportId::ROOT];
        self.sleep = view.repaint_delay;
        self.sent.extend(view.commands.iter().cloned());
        let tree = out.platform_output.accesskit_update.expect("a tree for VoiceOver");
        let name = |n: &egui::accesskit::Node| n.label().or(n.value()).unwrap_or_default().to_owned();
        self.focus = tree.nodes.iter().find(|n| n.0 == tree.focus).map(|n| name(&n.1));
        self.named = tree
            .nodes
            .iter()
            .filter_map(|(_, n)| {
                let b = n.bounds()?;
                Some(Named {
                    name: name(n),
                    role: n.role(),
                    rect: Rect::from_min_max(pos2(b.x0 as f32, b.y0 as f32), pos2(b.x1 as f32, b.y1 as f32)),
                    on: n.toggled() == Some(Toggled::True) || n.is_selected() == Some(true),
                    enabled: !n.is_disabled(),
                    click: n.supports_action(Action::Click),
                })
            })
            .collect();
    }
    /// Until nothing moves.
    pub fn rest(&mut self) {
        for _ in 0..4 {
            self.frame(vec![]);
        }
        self.wait(0.6);
    }
    /// The writer looks out of the window for a while.
    pub fn wait(&mut self, seconds: f64) {
        self.time += seconds;
        self.frame(vec![]);
        self.frame(vec![]);
    }

    pub fn key(&mut self, key: Key, modifiers: Modifiers) {
        let e = |pressed| Input::Key { key, physical_key: None, pressed, repeat: false, modifiers };
        self.frame(vec![e(true)]);
        self.frame(vec![e(false)]);
        self.frame(vec![]);
    }
    pub fn text(&mut self, t: &str) {
        for c in t.chars() {
            self.frame(vec![Input::Text(c.to_string())]);
        }
    }

    pub fn button(&mut self, pos: Pos2, button: PointerButton, pressed: bool) {
        self.frame(vec![Input::PointerMoved(pos), Input::PointerButton { pos, button, pressed, modifiers: PLAIN }]);
    }
    pub fn point(&mut self, at: Pos2) {
        self.frame(vec![Input::PointerMoved(at)]);
        self.frame(vec![]);
    }
    fn press(&mut self, at: Pos2, button: PointerButton, times: usize) {
        // long enough after the last one that it is not taken for a double click
        self.wait(0.5);
        self.point(at);
        for _ in 0..times {
            self.button(at, button, true);
            self.button(at, button, false);
        }
        self.frame(vec![]);
        self.frame(vec![]);
    }
    pub fn click_at(&mut self, at: Pos2) {
        self.press(at, PointerButton::Primary, 1);
    }
    pub fn double_click_at(&mut self, at: Pos2) {
        self.press(at, PointerButton::Primary, 2);
    }
    /// Press and move, without letting go.
    pub fn hold(&mut self, from: Pos2, to: Pos2) {
        self.point(from);
        self.button(from, PointerButton::Primary, true);
        for i in 1..=6 {
            self.frame(vec![Input::PointerMoved(from + (to - from) * (i as f32 / 6.0))]);
        }
        self.frame(vec![]);
    }
    pub fn let_go(&mut self, at: Pos2) {
        self.button(at, PointerButton::Primary, false);
        self.frame(vec![]);
        self.frame(vec![]);
    }
    pub fn scroll(&mut self, at: Pos2, y: f32) {
        self.point(at);
        self.frame(vec![Input::MouseWheel {
            unit: egui::MouseWheelUnit::Point,
            delta: vec2(0.0, y),
            phase: egui::TouchPhase::Move,
            source: egui::MouseWheelSource::Unknown,
            modifiers: PLAIN,
        }]);
        self.rest();
    }

    /// Everything whose name begins like this.
    pub fn all(&self, name: &str) -> Vec<Named> {
        self.named.iter().filter(|n| n.name.starts_with(name)).cloned().collect()
    }
    pub fn has(&self, name: &str) -> bool {
        !self.all(name).is_empty()
    }
    /// The control with this name, or else the first whose name begins like it.
    #[track_caller]
    pub fn get(&self, name: &str) -> Named {
        let exact = self.named.iter().find(|n| n.name == name).cloned();
        exact.or_else(|| self.all(name).first().cloned()).unwrap_or_else(|| {
            let names: Vec<_> = self.named.iter().map(|n| n.name.as_str()).filter(|n| !n.is_empty()).collect();
            panic!("no {name:?} in {names:?}")
        })
    }
    #[track_caller]
    pub fn at(&self, name: &str) -> Pos2 {
        self.get(name).rect.center()
    }
    #[track_caller]
    pub fn click(&mut self, name: &str) {
        let at = self.at(name);
        self.click_at(at);
    }
    #[track_caller]
    pub fn double_click(&mut self, name: &str) {
        let at = self.at(name);
        self.double_click_at(at);
    }
    #[track_caller]
    pub fn right_click(&mut self, name: &str) {
        let at = self.at(name);
        self.press(at, PointerButton::Secondary, 1);
        self.frame(vec![]);
    }

    pub fn s(&self) -> &Session {
        &self.w.s
    }
    /// What was asked of the app since the last look.
    pub fn events(&mut self) -> Vec<Event> {
        std::mem::take(&mut self.w.events)
    }
    /// The headings in order.
    pub fn headings(&self) -> Vec<String> {
        let s = &self.w.s;
        s.scenes().iter().map(|x| s.paras()[x.paras.start].text.clone()).collect()
    }
}
