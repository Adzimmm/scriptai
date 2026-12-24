//! The app's own settings.

use crate::{Look, Prefs, labelled};
use egui::{Align, Context, Frame, Layout, vec2};
use sa_ai::{Brain, Runner};
use sa_kit::{Field, tr, trf};
use std::sync::mpsc::{Receiver, channel};
use std::time::{Duration, Instant};

const LABEL: f32 = 128.0;

/// The colours offered for the light behind the glass.
pub const LIGHTS: [(&str, [u8; 3]); 7] = [
    ("Ocean", [0x2F, 0x86, 0xE8]),
    ("Aurora", [0x1F, 0xB9, 0x8E]),
    ("Sunset", [0xF2, 0x7A, 0x3D]),
    ("Rose", [0xEA, 0x5A, 0x8C]),
    ("Violet", [0x8B, 0x62, 0xEC]),
    ("Gold", [0xDB, 0xA6, 0x2B]),
    ("Graphite", [0x80, 0x86, 0x90]),
];

fn lights(ui: &mut egui::Ui, now: &mut [u8; 3]) {
    let p = sa_kit::pal(ui);
    for (name, c) in LIGHTS {
        let name = tr(name);
        let (rect, r) = ui.allocate_exact_size(vec2(20.0, 20.0), egui::Sense::click());
        r.widget_info(|| egui::WidgetInfo::selected(egui::Role::RadioButton, true, *now == c, name));
        let [red, green, blue] = c;
        ui.painter().circle_filled(rect.center(), 8.0, egui::Color32::from_rgb(red, green, blue));
        if *now == c || r.hovered() || r.has_focus() {
            let line = egui::Stroke::new(1.5, if *now == c { p.ink } else { p.ink3 });
            ui.painter().circle_stroke(rect.center(), 10.0, line);
        }
        if sa_kit::tip(r, name, "").clicked() {
            *now = c;
        }
    }
    // any other colour
    let r = ui.color_edit_button_srgb(now);
    sa_kit::tip(r, tr("Your own colour"), "");
}

#[derive(Default)]
pub struct SettingsSheet {
    pub open: bool,
    /// Which programs are on this Mac: looked up once each time the sheet opens.
    found: Option<[bool; 2]>,
    accounts: [Account; 2],
}

/// Whether somebody is logged in to a program. The program is asked on another thread: it takes up to a second.
#[derive(Default)]
struct Account {
    state: State,
    answer: Option<Receiver<bool>>,
    ask_again: Option<Instant>,
    /// Log out was pressed once: the writer is asked if that is really wanted.
    sure: bool,
    failed: bool,
}

#[derive(Clone, Copy, Default, PartialEq)]
enum State {
    #[default]
    Unknown,
    In,
    Out,
    LoggingIn,
    LoggingOut,
}

impl Account {
    fn ask(&mut self, ctx: &Context, runner: &Runner, brain: Brain, log_out: bool) {
        let (tx, rx) = channel();
        let (runner, ctx) = (runner.clone(), ctx.clone());
        std::thread::spawn(move || {
            if log_out {
                let _ = runner.sign_out(brain);
            }
            let _ = tx.send(runner.signed_in(brain));
            ctx.request_repaint();
        });
        self.answer = Some(rx);
    }

    fn tick(&mut self, ctx: &Context, runner: &Runner, brain: Brain) {
        if self.state == State::Unknown && self.answer.is_none() {
            self.ask(ctx, runner, brain, false);
        }
        if let Some(yes) = self.answer.as_ref().and_then(|a| a.try_recv().ok()) {
            self.answer = None;
            self.failed = self.state == State::LoggingOut && yes;
            match (self.state, yes) {
                // the browser is still open: look again
                (State::LoggingIn, false) => self.ask_again = Some(Instant::now() + Duration::from_secs(2)),
                (_, yes) => self.state = if yes { State::In } else { State::Out },
            }
        }
        if let Some(t) = self.ask_again {
            if Instant::now() >= t {
                self.ask_again = None;
                self.ask(ctx, runner, brain, false);
            } else {
                ctx.request_repaint_after(Duration::from_millis(500));
            }
        }
    }
}

impl SettingsSheet {
    pub fn show(&mut self, ctx: &Context, p: &mut Prefs, runner: &Runner) {
        if !self.open {
            (self.found, self.accounts) = (None, Default::default());
            return;
        }
        let found = *self.found.get_or_insert_with(|| [Brain::Claude, Brain::ChatGpt].map(|b| runner.installed(b)));
        let mut open = true;
        let mut done = false;
        sa_kit::sheet(ctx, "settings", vec2(500.0, 424.0), &mut open, |ui| {
            Frame::new().inner_margin(24.0).show(ui, |ui| {
                ui.spacing_mut().item_spacing.y = 10.0;
                sa_kit::title(ui, tr("Settings"));
                ui.add_space(4.0);
                labelled(ui, tr("Language"), LABEL, |ui| {
                    sa_kit::segmented(ui, &mut p.malay, &[(true, "BM"), (false, "English")])
                });
                labelled(ui, tr("Look"), LABEL, |ui| {
                    let all =
                        [(Look::Mac, tr("Same as the Mac")), (Look::Light, tr("Light")), (Look::Dark, tr("Dark"))];
                    sa_kit::segmented(ui, &mut p.look, &all)
                });
                labelled(ui, tr("Liquid Glass"), LABEL, |ui| {
                    ui.spacing_mut().item_spacing.x = 9.0;
                    sa_kit::switch(ui, &mut p.glass, tr("Liquid Glass"));
                    if p.glass {
                        ui.add_space(6.0);
                        lights(ui, &mut p.ambience);
                    }
                });
                sa_kit::hairline(ui);
                labelled(ui, tr("Your name"), LABEL, |ui| {
                    Field::new(&mut p.writer).name(tr("Your name")).hint(tr("For new title pages")).show(ui)
                });
                labelled(ui, tr("New scripts on"), LABEL, |ui| {
                    sa_kit::segmented(ui, &mut p.letter, &[(false, "A4"), (true, "US Letter")])
                });
                sa_kit::hairline(ui);
                labelled(ui, tr("AI"), LABEL, |ui| {
                    ui.vertical(|ui| {
                        ui.spacing_mut().item_spacing.y = 4.0;
                        for (brain, here) in [Brain::Claude, Brain::ChatGpt].into_iter().zip(found) {
                            self.brain(ui, p, runner, brain, here);
                        }
                    });
                });
                ui.with_layout(Layout::bottom_up(Align::Max), |ui| {
                    done = sa_kit::primary(ui, tr("Done"));
                });
            });
        });
        self.open = open && !done;
    }

    fn brain(&mut self, ui: &mut egui::Ui, p: &mut Prefs, runner: &Runner, brain: Brain, here: bool) {
        let ctx = ui.ctx().clone();
        let a = &mut self.accounts[brain as usize];
        if here {
            a.tick(&ctx, runner, brain);
        }
        let detail = match a.state {
            _ if !here => tr("Not on this Mac. Install it first.").to_owned(),
            _ if a.sure => tr("Logs out your other apps too").to_owned(),
            _ if a.failed => tr("That did not work. Try again.").to_owned(),
            State::Unknown => tr("Checking…").to_owned(),
            State::In => tr("Logged in").to_owned(),
            State::Out => tr("Logged out").to_owned(),
            State::LoggingIn => tr("Log in goes on in your browser.").to_owned(),
            State::LoggingOut => tr("Logging out…").to_owned(),
        };
        ui.horizontal_top(|ui| {
            ui.spacing_mut().item_spacing.x = 0.0;
            let end = if here { 116.0 } else { 0.0 };
            let w = ui.available_width() - end;
            ui.allocate_ui(vec2(w, 40.0), |ui| {
                ui.set_width(w);
                if sa_kit::radio(ui, p.chatgpt == (brain == Brain::ChatGpt), brain.name(), &detail) {
                    p.chatgpt = brain == Brain::ChatGpt;
                }
            });
            if !here {
                return;
            }
            // on the line of the name
            ui.allocate_ui_with_layout(vec2(end, 24.0), Layout::right_to_left(Align::Center), |ui| {
                ui.spacing_mut().item_spacing.x = 12.0;
                let name = brain.name();
                match a.state {
                    State::In if a.sure => {
                        if sa_kit::link(ui, tr("Log out")).clicked() {
                            (a.sure, a.state) = (false, State::LoggingOut);
                            a.ask(&ctx, runner, brain, true);
                        }
                        a.sure &= !sa_kit::link(ui, tr("Cancel")).clicked();
                    }
                    State::In => {
                        let tip = trf("Log out of {} on this Mac", &[&name]);
                        a.sure = sa_kit::tip(sa_kit::link(ui, tr("Log out…")), &tip, "").clicked();
                    }
                    State::Out | State::LoggingIn => {
                        let tip = trf("Opens {}’s own log in page", &[&name]);
                        if sa_kit::tip(sa_kit::link(ui, tr("Log in…")), &tip, "").clicked() {
                            a.failed = runner.sign_in(brain).is_err();
                            if !a.failed {
                                (a.state, a.ask_again) =
                                    (State::LoggingIn, Some(Instant::now() + Duration::from_secs(2)));
                            }
                        }
                    }
                    State::Unknown | State::LoggingOut => {}
                }
            });
        });
    }
}
