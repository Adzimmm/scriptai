//! The app's own settings.

use crate::{Look, Prefs, labelled};
use egui::{Align, Context, Frame, Layout, vec2};
use sa_ai::{Brain, Runner};
use sa_kit::{Field, tr, trf};

const LABEL: f32 = 128.0;

#[derive(Default)]
pub struct SettingsSheet {
    pub open: bool,
    /// Which programs are on this Mac: looked up once each time the sheet opens.
    found: Option<[bool; 2]>,
    /// What came of pressing Sign in.
    said: Option<(Brain, bool)>,
}

impl SettingsSheet {
    pub fn show(&mut self, ctx: &Context, p: &mut Prefs, runner: &Runner) {
        if !self.open {
            (self.found, self.said) = (None, None);
            return;
        }
        let found = *self.found.get_or_insert_with(|| [Brain::Claude, Brain::ChatGpt].map(|b| runner.installed(b)));
        let mut open = true;
        let mut done = false;
        sa_kit::sheet(ctx, "settings", vec2(480.0, 384.0), &mut open, |ui| {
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
        let said = self.said.filter(|s| s.0 == brain).map(|s| s.1);
        let detail = match (here, said) {
            (false, _) => tr("Not on this Mac. Install it first.").to_owned(),
            (true, Some(true)) => tr("Sign in goes on in your browser.").to_owned(),
            (true, Some(false)) => tr("Sign in did not start. Try again.").to_owned(),
            (true, None) => trf("Installed. Uses your {} plan.", &[&brain.name()]),
        };
        ui.horizontal_top(|ui| {
            ui.spacing_mut().item_spacing.x = 0.0;
            let end = if here { 72.0 } else { 0.0 };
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
                let tip = trf("Opens {}’s own sign-in page", &[&brain.name()]);
                if sa_kit::tip(sa_kit::link(ui, tr("Sign in…")), &tip, "").clicked() {
                    self.said = Some((brain, runner.sign_in(brain).is_ok()));
                }
            });
        });
    }
}
