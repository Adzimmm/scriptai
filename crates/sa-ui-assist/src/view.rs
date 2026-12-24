//! How the panel is drawn. From top to bottom: the brain, the suggestions that wait, the talk, the message box.

use crate::send::State;
use crate::{Assistant, Event, Trouble, words};
use egui::text::{CCursor, CCursorRange, LayoutJob, TextFormat};
use egui::{
    Align, Color32, CornerRadius, Id, Key, Layout, Modifiers, Popup, Rect, Response, Role, ScrollArea, Sense, Stroke,
    StrokeKind, Ui, UiBuilder, WidgetInfo, pos2, vec2,
};
use sa_ai::{Brain, Feature, Problem};
use sa_kit::*;
use sa_model::Pos;
use sa_session::Session;
use std::io::ErrorKind;

/// Between the panel's edge and its words.
pub(crate) const PAD: f32 = 16.0;
/// A quiet button's words stand this far inside it.
pub(crate) const INSET: f32 = 11.0;
/// The message box grows between these.
const ROWS: (usize, usize) = (2, 6);

/// What the drawing itself remembers.
#[derive(Default)]
pub struct Look {
    pub want_focus: bool,
    pub caret_to_end: bool,
    /// Scroll to the end of the talk, or to the question that was just answered.
    pub to_end: bool,
    pub to_answer: bool,
    pub signed_out: [bool; 2],
    /// Accept all was pressed while some are outdated.
    pub sure: bool,
    /// The left-over suggestion whose buttons have the keyboard.
    pub row: Option<u64>,
    /// In the last frame the keyboard was in this panel, and a menu was open. egui takes the focus away and closes the
    /// menu on Esc before anyone can ask.
    had_keyboard: bool,
    had_menu: bool,
    /// The height of the message box and all that goes with it.
    pub composer: f32,
    installed: Option<[bool; 2]>,
}

/// What was clicked. Done after drawing.
pub(crate) enum Act {
    Send,
    SendBig,
    NotNow,
    Stop,
    Answer(bool),
    SignIn(Brain),
    Switch,
    Clear,
}

pub(crate) fn box_id() -> Id {
    Id::unique("assistant-message")
}

impl Assistant {
    pub(crate) fn draw(&mut self, ui: &mut Ui, s: &mut Session, out: &mut Vec<Event>) {
        let whole = ui.available_rect_before_wrap();
        ui.allocate_rect(whole, Sense::hover());
        let column = whole.shrink2(vec2(PAD, 8.0));
        let mut child = ui.new_child(UiBuilder::new().max_rect(column).layout(Layout::top_down(Align::Min)));
        let ui = &mut child;
        ui.set_clip_rect(whole.intersect(ui.clip_rect()));
        if s.is_private() {
            (self.view.want_focus, self.view.had_keyboard) = (false, false);
            private(ui, out);
            return;
        }
        self.check_big(s);
        self.waiting.update(s);
        let mut act = None;
        self.header(ui, &mut act);
        self.suggestions(ui, s, out);

        // in a low window the talk gives way, never the message box
        let top = ui.cursor().top();
        let split = (column.bottom() - self.view.composer).max(top);
        // the scroll bar floats in the margin, not over the words
        let middle = Rect::from_min_max(pos2(column.left(), top), pos2(whole.right(), split));
        ui.scope_builder(UiBuilder::new().max_rect(middle), |ui| self.talk(ui, column.width(), s, out, &mut act));
        let low = Rect::from_min_max(pos2(column.left(), split), column.max);
        let used = ui.scope_builder(UiBuilder::new().max_rect(low), |ui| {
            self.composer(ui, s, &mut act);
            ui.min_rect().height()
        });
        if (used.inner - self.view.composer).abs() > 0.5 {
            self.view.composer = used.inner;
            ui.ctx().request_discard("the message box changed its height");
            ui.ctx().request_repaint();
        }

        self.keyboard(ui, whole, &mut act);
        if let Some(a) = act {
            self.act(a, s, ui.ctx());
        }
    }

    /// Esc, only when the keyboard is in this panel. One that closes a menu does nothing else.
    fn keyboard(&mut self, ui: &Ui, whole: Rect, act: &mut Option<Act>) {
        let ctx = ui.ctx();
        let menu = std::mem::replace(&mut self.view.had_menu, Popup::is_any_open(ctx));
        let runs = !matches!(self.state, State::Idle);
        if runs && self.view.had_keyboard && !menu && ctx.input_mut(|i| i.consume_key(Modifiers::NONE, Key::Escape)) {
            *act = Some(if matches!(self.state, State::Big(_)) { Act::NotNow } else { Act::Stop });
        }
        let focused = ctx.memory(|m| m.focused());
        let inside = focused.and_then(|id| ctx.read_response(id)).is_some_and(|r| whole.contains(r.rect.center()));
        self.view.had_keyboard = inside || focused == Some(box_id());
    }

    fn act(&mut self, a: Act, s: &mut Session, ctx: &egui::Context) {
        // a click takes the keyboard out of the box; back there, Esc works and the next words can be typed
        self.view.want_focus |= !matches!(a, Act::SignIn(_) | Act::Clear);
        match a {
            Act::Send => self.send(s, ctx, false),
            Act::SendBig => self.send(s, ctx, true),
            Act::NotNow => self.state = State::Idle,
            Act::Stop => self.stop(),
            Act::Answer(yes) => self.answer_ask(yes, s, ctx),
            // the other company gets nothing before the writer presses Send
            Act::Switch => self.use_brain(self.brain.other()),
            Act::Clear => {
                self.turns.clear();
                self.trouble = None;
            }
            Act::SignIn(b) => {
                let started = self.runner.sign_in(b);
                self.view.signed_out[b as usize] = started.is_err();
                let problem = match started {
                    Ok(()) => Problem::SignedOut(b),
                    Err(e) if e.kind() == ErrorKind::NotFound => Problem::NotInstalled(b),
                    Err(_) => Problem::Other(tr("ScriptAI could not open the sign-in page.").into()),
                };
                self.trouble = Some(Trouble { signing_in: matches!(problem, Problem::SignedOut(_)), problem });
            }
        }
        ctx.request_repaint();
    }

    fn use_brain(&mut self, b: Brain) {
        self.brain = b;
        let here = self.runner.installed(b);
        self.trouble = (!here).then_some(Trouble { problem: Problem::NotInstalled(b), signing_in: false });
    }

    // ---- the brain -------------------------------------------------------------------------------------------------

    fn header(&mut self, ui: &mut Ui, act: &mut Option<Act>) {
        if let Some(Trouble { problem: Problem::SignedOut(b), signing_in: false }) = self.trouble {
            self.view.signed_out[b as usize] = true;
        }
        reaching(ui, 0.0, INSET, |ui| {
            strong(ui, tr("Assistant"));
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                let r = Button::new(self.brain.name())
                    .kind(Kind::Quiet)
                    .menu()
                    .enabled(!self.busy())
                    .tip(tr("Who answers"), "")
                    .show(ui);
                if r.clicked() || self.view.installed.is_none() {
                    self.view.installed = Some([Brain::Claude, Brain::ChatGpt].map(|b| self.runner.installed(b)));
                }
                menu(&r, 220.0, |ui| {
                    for b in [Brain::Claude, Brain::ChatGpt] {
                        let here = self.view.installed.is_some_and(|i| i[b as usize]);
                        let sign_in = here && self.view.signed_out[b as usize];
                        let state = match (here, sign_in) {
                            (false, _) => tr("not installed"),
                            (_, true) => tr("Sign in"),
                            _ => "",
                        };
                        if menu_item(ui, b.name(), state, Some(self.brain == b), true) {
                            self.use_brain(b);
                            if sign_in {
                                *act = Some(Act::SignIn(b));
                            }
                        }
                    }
                    menu_line(ui);
                    if menu_item(ui, tr("Clear conversation"), "", Some(false), !self.turns.is_empty()) {
                        *act = Some(Act::Clear);
                    }
                });
            });
        });
    }

    // ---- the message box -------------------------------------------------------------------------------------------

    /// What the chosen feature works on, or what it needs.
    pub(crate) fn target(&mut self, s: &Session) -> String {
        let f = self.feature();
        let p = self.preview(s);
        match (p.reads.is_some(), f) {
            (true, _) => p.what.clone(),
            (false, Feature::Rewrite) => tr("Select Dialogue or Action first").into(),
            (false, Feature::CleanUp) => tr("Select some text first").into(),
            (false, _) => tr("Nothing written yet").into(),
        }
    }

    fn composer(&mut self, ui: &mut Ui, s: &Session, act: &mut Option<Act>) {
        let p = pal(ui);
        ui.spacing_mut().item_spacing.y = 6.0;
        edge_to_edge(ui);
        ui.add_space(2.0);
        let (busy, big) = (self.busy(), matches!(self.state, State::Big(_)));
        if !busy {
            if !self.turns.is_empty() || self.trouble.is_some() {
                self.picker(ui, s);
            }
            // while the features are listed, the chosen one says itself what it needs
            let listed = self.turns.is_empty() && self.trouble.is_none();
            match &self.preview(s).reads {
                Some(t) => two(ui, tr("Will read:"), t),
                None if listed => two(ui, tr("Will read:"), tr("nothing yet")),
                None => {
                    let t = self.target(s);
                    paragraph(ui, &t, 12.0, p.ink2);
                }
            }
        }
        self.message_box(ui, act);
        if let State::Big(b) = &self.state {
            let t = trf(
                "This is a lot of text: about {} tokens. It can use up much of your plan's limit.",
                &[&words::tokens(b.tokens)],
            );
            paragraph(ui, &t, 12.0, p.ink);
        }
        ui.horizontal(|ui| {
            ui.set_height(CONTROL);
            // Clean Up Text gets the chosen lines and nothing else
            if !busy && !big && self.feature() != Feature::CleanUp {
                let label = match s.layout().pages.len() {
                    1 => tr("Read all, 1 page").to_owned(),
                    n => trf("Read all, {} pages", &[&n]),
                };
                check(ui, &mut self.read_all, &label);
            }
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if busy {
                    if Button::new(tr("Cancel")).tip(tr("Stop and keep your message"), "Esc").show(ui).clicked() {
                        *act = Some(Act::Stop);
                    }
                } else if big {
                    if Button::new(tr("Send anyway")).kind(Kind::Ai).show(ui).clicked() {
                        *act = Some(Act::SendBig);
                    }
                    if Button::new(tr("Not now")).tip(tr("Nothing is sent"), "Esc").show(ui).clicked() {
                        *act = Some(Act::NotNow);
                    }
                } else {
                    let can = self.can_send(s);
                    let b = Button::new(tr("Send")).kind(Kind::Ai).enabled(can).tip(tr("Send"), "⏎");
                    if b.show(ui).clicked() {
                        *act = Some(Act::Send);
                    }
                }
            });
        });
    }

    /// The feature, once the list of them has made way for the talk.
    fn picker(&mut self, ui: &mut Ui, s: &Session) {
        reaching(ui, INSET, 0.0, |ui| {
            let r = Button::new(words::feature(self.feature())).kind(Kind::Quiet).menu().show(ui);
            menu(&r, 180.0, |ui| {
                for f in [Feature::Continue, Feature::Rewrite, Feature::CleanUp, Feature::Ask] {
                    if menu_item(ui, words::feature(f), "", Some(self.feature() == f), true) {
                        self.choose(f);
                    }
                }
            });
            if self.feature() != Feature::Ask && self.preview(s).reads.is_some() {
                let t = self.target(s);
                note(ui, &t);
            }
        });
    }

    fn message_box(&mut self, ui: &mut Ui, act: &mut Option<Act>) {
        let p = pal(ui);
        let id = box_id();
        let ctx = ui.ctx().clone();
        // Return sends; the field itself only sees ⇧Return
        let mut send = false;
        if ctx.memory(|m| m.has_focus(id)) {
            ctx.input_mut(|i| {
                i.events.retain(|e| {
                    let hit = matches!(e, egui::Event::Key { key: Key::Enter, pressed: true, modifiers, .. }
                        if !modifiers.shift && !modifiers.alt && !modifiers.command && !modifiers.ctrl);
                    send |= hit;
                    !hit
                });
            });
        }
        if send && matches!(self.state, State::Idle) {
            *act = Some(Act::Send);
        }
        let hint = match (&self.state, self.feature()) {
            (State::Asks(_), _) => tr("Answer above, or cancel"),
            (State::Working(_), _) => tr("Your next message…"),
            (_, Feature::Continue) => tr("What should happen next? (optional)"),
            (_, Feature::Rewrite) => tr("Shorter, more tense… (optional)"),
            (_, Feature::CleanUp) => tr("Anything to look out for? (optional)"),
            _ => tr("Ask about the script…"),
        };
        let width = ui.available_width();
        let (row, text) = {
            // laid out as the field will do it, so that the box has its height in the same frame
            let mut job = LayoutJob::simple(self.message.clone(), font(Face::Regular, 13.0), p.ink, width - 16.0);
            job.keep_trailing_whitespace = true;
            ui.fonts_mut(|f| (f.row_height(&font(Face::Regular, 13.0)), f.layout_job(job).size().y))
        };
        let tall = text.clamp(row * ROWS.0 as f32, row * ROWS.1 as f32).ceil() + 10.0;
        let back = ui.painter().add(egui::Shape::Noop);
        let r = ui.scope(|ui| {
            ui.spacing_mut().scroll.fade.strength = 0.0;
            let area = ScrollArea::vertical().id_salt("message").max_height(tall).min_scrolled_height(tall);
            area.auto_shrink(false).show(ui, |ui| {
                ui.horizontal_top(|ui| {
                    ui.spacing_mut().item_spacing.x = 0.0;
                    ui.add_space(8.0);
                    Field::new(&mut self.message)
                        .hint(hint)
                        .name(tr("Message to the Assistant"))
                        .id(id)
                        .rows(ROWS.0)
                        .width(width - 16.0)
                        .bare()
                        .show(ui)
                })
                .inner
            })
        });
        let field = r.inner.inner;
        let rect = Rect::from_min_size(r.inner.inner_rect.min, vec2(width, tall));
        let corners = CornerRadius::same(6);
        ui.painter().set(back, egui::epaint::RectShape::filled(rect, corners, p.field));
        let stroke = if field.has_focus() { Stroke::new(2.0, p.app) } else { Stroke::new(1.0, p.edge) };
        ui.painter().rect_stroke(rect, corners, stroke, StrokeKind::Inside);
        if std::mem::take(&mut self.view.want_focus) {
            field.request_focus();
            self.view.caret_to_end = true;
            ctx.request_repaint();
        }
        if std::mem::take(&mut self.view.caret_to_end)
            && let Some(mut st) = egui::text_edit::TextEditState::load(&ctx, id)
        {
            let end = CCursor::new(self.message.chars().count());
            st.cursor.set_char_range(Some(CCursorRange::one(end)));
            st.store(&ctx, id);
        }
    }
}

// ---- pieces ----------------------------------------------------------------------------------------------------------

fn private(ui: &mut Ui, out: &mut Vec<Event>) {
    reaching(ui, 0.0, 0.0, |ui| strong(ui, tr("Assistant")));
    ui.add_space(4.0);
    paragraph(ui, tr("This script is Private. Nothing in it is sent to Claude or ChatGPT."), 13.0, pal(ui).ink2);
    ui.add_space(4.0);
    if link(ui, tr("Change in Script Info…")).clicked() {
        out.push(Event::OpenPrivate);
    }
}

pub(crate) fn jump(s: &mut Session, para: usize, out: &mut Vec<Event>) {
    s.place_cursor(Pos::new(para, 0), false);
    out.push(Event::Reveal);
}

/// A hairline from side to side of the panel.
pub(crate) fn edge_to_edge(ui: &mut Ui) {
    let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), 1.0), Sense::hover());
    ui.painter().hline(r.x_range().expand(PAD), r.center().y, Stroke::new(1.0, pal(ui).line));
}

/// A row of controls that reaches into the margins, so that the words of quiet buttons keep the column's edges.
pub(crate) fn reaching<R>(ui: &mut Ui, left: f32, right: f32, add: impl FnOnce(&mut Ui) -> R) -> R {
    let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), CONTROL), Sense::hover());
    let r = Rect::from_min_max(pos2(r.left() - left, r.top()), pos2(r.right() + right, r.bottom()));
    add(&mut ui.new_child(UiBuilder::new().max_rect(r).layout(Layout::left_to_right(Align::Center))))
}

/// What lies behind a row: it reaches a little into the margin, so that the words keep the column's edge.
pub(crate) fn behind(ui: &Ui, r: &Response, rect: Rect, chosen: bool, over: bool) {
    let p = pal(ui);
    let b = rect.expand2(vec2(8.0, 0.0));
    if chosen || over {
        ui.painter().rect_filled(b, CornerRadius::same(6), if chosen { p.chosen } else { p.hover });
    }
    if r.has_focus() {
        ui.painter().rect_stroke(b, CornerRadius::same(6), Stroke::new(2.0, p.app), StrokeKind::Inside);
    }
    follow(r);
}

/// Tab goes on to what is out of view: bring it into view.
pub(crate) fn follow(r: &Response) {
    if r.gained_focus() {
        r.scroll_to_me(None);
    }
}

pub(crate) fn wrapped(ui: &mut Ui, t: &str, face: Face, c: Color32) {
    let mut job = LayoutJob::default();
    job.append(t, 0.0, TextFormat { line_height: Some(19.0), ..TextFormat::simple(font(face, 13.0), c) });
    lay(ui, job, t);
}

/// A name and its value, wrapped together.
fn two(ui: &mut Ui, a: &str, b: &str) {
    let p = pal(ui);
    let f = |face, c| TextFormat { line_height: Some(17.0), ..TextFormat::simple(font(face, 12.0), c) };
    let mut job = LayoutJob::default();
    job.append(a, 0.0, f(Face::Medium, p.ink));
    job.append(b, 4.0, f(Face::Regular, p.ink2));
    lay(ui, job, &format!("{a} {b}"));
}

fn lay(ui: &mut Ui, mut job: LayoutJob, name: &str) {
    job.wrap.max_width = ui.available_width();
    let g = ui.fonts_mut(|f| f.layout_job(job));
    let (rect, r) = ui.allocate_exact_size(g.size(), Sense::hover());
    ui.painter().galley(rect.min, g, pal(ui).ink);
    r.widget_info(|| WidgetInfo::labeled(Role::Label, true, name));
}
