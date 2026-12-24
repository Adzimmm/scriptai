//! The super over the first screen when the app opens. A click or a key ends it.

use egui::{Align2, Id, Order, Sense, Ui, pos2, vec2};
use sa_kit::{Area, Face, font, line, pal, script};

const WORDS: &str = "Welcome to ScriptAI";
/// Seconds: the words come, stay, and all of it goes.
const IN: f32 = 0.5;
const STAY: f32 = 1.6;
const OUT: f32 = 0.5;

pub struct Welcome {
    at: f32,
}

impl Default for Welcome {
    fn default() -> Self {
        Welcome { at: 0.0 }
    }
}

impl Welcome {
    /// `seconds` into it, for pictures.
    pub fn at(seconds: f32) -> Self {
        Welcome { at: seconds }
    }

    pub fn over(&self) -> bool {
        self.at >= IN + STAY + OUT
    }

    /// Nothing more to show, such as when a script opens at once.
    pub fn end(&mut self) {
        self.at = IN + STAY + OUT;
    }

    pub fn show(&mut self, ui: &Ui) {
        if self.over() {
            return;
        }
        let ctx = ui.ctx().clone();
        let all = ctx.content_rect();
        let ease = |t: f32| 1.0 - (1.0 - t.clamp(0.0, 1.0)).powi(3);
        let come = ease(self.at / IN);
        let cover = 1.0 - ((self.at - IN - STAY) / OUT).clamp(0.0, 1.0);
        let area = egui::Area::new(Id::unique("welcome")).order(Order::Foreground).fixed_pos(all.min).fade_in(false);
        area.show(&ctx, |ui| {
            let (rect, r) = ui.allocate_exact_size(all.size(), Sense::click());
            r.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Label, true, WORDS));
            ui.set_opacity(cover);
            sa_kit::area(ui, rect, Area::Desk);
            ui.set_opacity(cover * come);
            let p = pal(ui);
            let size = (rect.width() / 20.0).clamp(34.0, 60.0);
            let words = line(ui, WORDS, font(Face::Semibold, size), p.ink, rect.width() - 48.0);
            let c = rect.center() + vec2(0.0, (1.0 - come) * 10.0);
            let top = c.y - words.size().y / 2.0;
            // the way a script writes it
            ui.painter().text(pos2(c.x, top - 10.0), Align2::CENTER_BOTTOM, "SUPER:", script(15.0), p.ink2);
            ui.painter().galley(pos2(c.x - words.size().x / 2.0, top), words, p.ink);
        });
        let (dt, skip) = ctx.input(|i| {
            let key =
                i.events.iter().any(|e| matches!(e, egui::Event::Key { pressed: true, .. } | egui::Event::Paste(_)));
            (i.stable_dt, key || i.pointer.any_pressed())
        });
        // a slow first frame must not swallow it
        self.at += dt.min(0.05);
        if skip {
            self.at = self.at.max(IN + STAY);
        }
        ctx.request_repaint();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn frame(ctx: &egui::Context, w: &mut Welcome, events: Vec<egui::Event>) {
        let screen_rect = Some(egui::Rect::from_min_size(egui::Pos2::ZERO, vec2(900.0, 640.0)));
        let raw = egui::RawInput { screen_rect, events, ..Default::default() };
        ctx.run_ui(raw, |ui| w.show(ui)).textures_delta.clear();
    }

    #[test]
    fn it_ends_by_itself_and_sooner_with_a_key() {
        let ctx = egui::Context::default();
        sa_kit::setup(&ctx, false);
        let count = |key: bool| {
            let mut w = Welcome::default();
            let mut n = 0;
            while !w.over() {
                let modifiers = egui::Modifiers::NONE;
                let k = egui::Event::Key {
                    key: egui::Key::Space,
                    physical_key: None,
                    pressed: true,
                    repeat: false,
                    modifiers,
                };
                frame(&ctx, &mut w, if key && n == 3 { vec![k] } else { vec![] });
                n += 1;
                assert!(n < 1000);
            }
            n
        };
        assert!(count(true) < count(false));
    }
}
