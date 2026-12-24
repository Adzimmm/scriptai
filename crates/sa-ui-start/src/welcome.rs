//! The super over the first screen when the app opens. It stands large in the middle, then moves up to its place over the
//! templates and stays there. A click or a key sends it on its way.

use egui::emath::TSTransform;
use egui::{Align2, Id, Order, Pos2, Sense, Shape, Ui, pos2, vec2};
use sa_kit::{Area, Face, font, line, pal, script};

const WORDS: &str = "Welcome to ScriptAI";
/// Its letters at rest.
const SIZE: f32 = 26.0;
/// Seconds: the words come, stay, and go to their place while the screen behind them appears.
const IN: f32 = 0.5;
const STAY: f32 = 1.1;
const MOVE: f32 = 0.9;

/// The words in their place.
pub(crate) fn words(ui: &Ui, middle: Pos2) {
    let p = pal(ui);
    let g = line(ui, WORDS, font(Face::Semibold, SIZE), p.ink, f32::INFINITY);
    ui.painter().galley(middle - g.size() / 2.0, g, p.ink);
}

#[derive(Default)]
pub struct Welcome {
    at: f32,
}

impl Welcome {
    /// `seconds` into it, for pictures.
    pub fn at(seconds: f32) -> Self {
        Welcome { at: seconds }
    }

    pub fn over(&self) -> bool {
        self.at >= IN + STAY + MOVE
    }

    /// Nothing more to show, such as when a script opens at once.
    pub fn end(&mut self) {
        self.at = IN + STAY + MOVE;
    }

    /// `rest`: the middle of its place on the first screen. None in a low window: it fades where it is.
    pub fn show(&mut self, ui: &Ui, rest: Option<Pos2>) {
        if self.over() {
            return;
        }
        let ctx = ui.ctx().clone();
        let all = ctx.content_rect();
        let come = 1.0 - (1.0 - (self.at / IN).clamp(0.0, 1.0)).powi(3);
        let t = ((self.at - IN - STAY) / MOVE).clamp(0.0, 1.0);
        // slow, fast, slow
        let go = if t < 0.5 { 4.0 * t.powi(3) } else { 1.0 - (2.0 - 2.0 * t).powi(3) / 2.0 };
        let area = egui::Area::new(Id::unique("welcome")).order(Order::Foreground).fixed_pos(all.min).fade_in(false);
        area.show(&ctx, |ui| {
            let (rect, r) = ui.allocate_exact_size(all.size(), Sense::click());
            r.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Label, true, WORDS));
            ui.set_opacity(1.0 - go);
            sa_kit::area(ui, rect, Area::Desk);
            let p = pal(ui);
            let large = (rect.width() / 20.0).clamp(34.0, 60.0);
            let g = line(ui, WORDS, font(Face::Semibold, large), p.ink, rect.width() - 48.0);
            let middle = rect.center() + vec2(0.0, (1.0 - come) * 10.0);
            // the way a script writes it
            let over = pos2(middle.x, middle.y - g.size().y / 2.0 - 10.0);
            ui.set_opacity(come * (1.0 - t * 3.0).max(0.0));
            ui.painter().text(over, Align2::CENTER_BOTTOM, "SUPER:", script(15.0), p.ink2);
            ui.set_opacity(if rest.is_some() { come } else { come * (1.0 - go) });
            let to = rest.unwrap_or(middle);
            let scale = if rest.is_some() { 1.0 + (SIZE / large - 1.0) * go } else { 1.0 };
            let now = middle + (to - middle) * go;
            let mut s = Shape::galley(pos2(-g.size().x / 2.0, -g.size().y / 2.0), g, p.ink);
            s.transform(TSTransform::new(now.to_vec2(), scale));
            ui.painter().add(s);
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
        ctx.run_ui(raw, |ui| w.show(ui, Some(pos2(450.0, 80.0)))).textures_delta.clear();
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
