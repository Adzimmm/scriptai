//! The suggestions that wait: how many, going to them, accepting and rejecting them all, and those that no longer fit.
//! Nothing here is accepted but by a click on Accept.

use crate::view::{behind, edge_to_edge, jump, reaching};
use crate::waiting::{Item, Waiting};
use crate::{Assistant, Event, words};
use egui::{Align, Id, Layout, Rect, Role, ScrollArea, Sense, Ui, UiBuilder, WidgetInfo, pos2, vec2};
use sa_kit::*;
use sa_session::{Session, Standing};

/// Outdated and missing ones: the height of one, and how many show before the list scrolls.
const ROW: f32 = 40.0;
const ROWS_SHOWN: usize = 3;
/// In a low window fewer show, so that this much is left for the talk.
const TALK: f32 = 100.0;

/// What was clicked. Done after drawing, so that no row is drawn from a list that is out of date.
enum Todo<'a> {
    AcceptAll,
    /// Some are outdated: say so first.
    Ask,
    NotNow,
    RejectAll,
    Go(usize),
    Again(&'a Item),
    Reject(&'a Item),
    Copy(&'a Item),
}

impl Assistant {
    pub(crate) fn suggestions(&mut self, ui: &mut Ui, s: &mut Session, out: &mut Vec<Event>) {
        ui.add_space(4.0);
        if self.waiting.is_empty() {
            self.view.sure = false;
            return;
        }
        let w = std::mem::take(&mut self.waiting);
        let todo = self.list(ui, s, &w);
        match todo {
            None => {}
            Some(Todo::AcceptAll) => {
                self.view.sure = false;
                // in one step: the two halves of a split line must go in together
                let ids: Vec<u64> = w.ready().flat_map(|x| x.ids.iter().copied()).collect();
                if s.accept_all(&ids) > 0 {
                    out.push(Event::Reveal);
                }
            }
            Some(Todo::Ask) => self.view.sure = true,
            Some(Todo::NotNow) => self.view.sure = false,
            Some(Todo::RejectAll) => w.on_page.iter().for_each(|x| x.reject(s)),
            Some(Todo::Go(i)) => jump(s, i, out),
            Some(Todo::Again(x)) => self.ask_again(s, x, out),
            Some(Todo::Reject(x)) => x.reject(s),
            Some(Todo::Copy(x)) => ui.ctx().copy_text(x.text(s)),
        }
        self.waiting = w;
        ui.add_space(6.0);
        edge_to_edge(ui);
    }

    fn list<'a>(&mut self, ui: &mut Ui, s: &Session, w: &'a Waiting) -> Option<Todo<'a>> {
        let mut todo = None;
        let ready = w.ready().count();
        let outdated: Vec<&Item> = w.outdated().collect();
        reaching(ui, 0.0, 6.0, |ui| {
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                ui.spacing_mut().item_spacing.x = 0.0;
                for (icon, name, forward) in
                    [(Icon::Down, tr("Next suggestion"), true), (Icon::Up, tr("Previous suggestion"), false)]
                {
                    let b = Button::icon_only(icon, name).enabled(!w.on_page.is_empty());
                    if b.show(ui).clicked() {
                        todo = w.step(s.cursor().para, forward).map(Todo::Go);
                    }
                }
                ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                    let t = match ready {
                        0 => tr("No suggestion fits any more").to_owned(),
                        1 => tr("1 suggestion waiting").to_owned(),
                        n => trf("{} suggestions waiting", &[&n]),
                    };
                    text(ui, &t);
                });
            });
        });
        self.view.sure &= ready > 0 && !outdated.is_empty();
        if self.view.sure {
            let t = match outdated.len() {
                1 => tr("1 line changed after the AI read it. It stays as it is.").to_owned(),
                n => trf("{} lines changed after the AI read them. They stay as they are.", &[&n]),
            };
            paragraph(ui, &t, 12.0, pal(ui).ink2);
            ui.add_space(2.0);
            ui.horizontal(|ui| {
                if button(ui, &trf("Accept the other {}", &[&ready])) {
                    todo = Some(Todo::AcceptAll);
                }
                if quiet(ui, tr("Cancel")) {
                    todo = Some(Todo::NotNow);
                }
            });
        } else if !w.on_page.is_empty() {
            ui.horizontal(|ui| {
                let name = if ready == 1 { tr("Accept") } else { tr("Accept all") };
                if Button::new(name).enabled(ready > 0 && !s.is_read_only()).show(ui).clicked() {
                    todo = Some(if outdated.is_empty() { Todo::AcceptAll } else { Todo::Ask });
                }
                if quiet(ui, if w.on_page.len() == 1 { tr("Reject") } else { tr("Reject all") }) {
                    todo = Some(Todo::RejectAll);
                }
            });
        }
        let rows: Vec<&Item> = outdated.into_iter().chain(&w.missing).collect();
        if !rows.is_empty() {
            ui.add_space(4.0);
            let room = ui.max_rect().bottom() - ui.cursor().top() - self.view.composer - TALK;
            let shown = ((room / ROW) as usize).clamp(1, ROWS_SHOWN);
            let h = ROW * rows.len().min(shown) as f32;
            ui.scope(|ui| {
                ui.spacing_mut().item_spacing.y = 0.0;
                let area = ScrollArea::vertical().id_salt("left-over").max_height(h).min_scrolled_height(h);
                area.auto_shrink([false, true]).show_rows(ui, ROW, rows.len(), |ui, range| {
                    ui.set_clip_rect(ui.clip_rect().expand2(vec2(8.0, 0.0)));
                    for x in &rows[range] {
                        todo = self.row(ui, s, x).or(todo.take());
                    }
                });
            });
        }
        todo
    }

    /// Two lines. What can be done comes when the pointer or the keyboard is on them, and with a right click.
    fn row<'a>(&mut self, ui: &mut Ui, s: &Session, x: &'a Item) -> Option<Todo<'a>> {
        let p = pal(ui);
        let id = x.ids[0];
        let gone = x.standing == Standing::Missing;
        let (name, why) = match gone {
            true => (x.text(s).lines().next().unwrap_or_default().to_owned(), tr("Its paragraph was deleted")),
            false => (words::one(s, x.para), tr("Changed after the AI read it")),
        };
        let first = if gone { (Icon::Copy, tr("Copy")) } else { (Icon::Again, tr("Ask again")) };
        let second = (Icon::Close, if gone { tr("Remove") } else { tr("Reject") });

        let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), ROW), Sense::hover());
        let r = ui.interact(rect, Id::unique(("left-over", id)), Sense::click());
        let spoken = format!("{}. {why}", name.trim_end_matches('.'));
        r.widget_info(|| WidgetInfo::labeled(Role::Button, true, &spoken));
        let on = ui.rect_contains_pointer(rect) || r.has_focus() || self.view.row == Some(id);
        behind(ui, &r, rect, false, on);
        let w = rect.width() - if on { 56.0 } else { 0.0 };
        let a = line(ui, &name, font(Face::Regular, 13.0), p.ink, w);
        let b = line(ui, why, font(Face::Regular, 11.0), p.ink2, w);
        ui.painter().galley(pos2(rect.left(), rect.top() + 4.0), a, p.ink);
        ui.painter().galley(pos2(rect.left(), rect.top() + 21.0), b, p.ink2);

        let mut hit = [false; 2];
        if on {
            let area =
                Rect::from_min_max(pos2(rect.right() - 46.0, rect.top()), pos2(rect.right() + 6.0, rect.bottom()));
            let b = UiBuilder::new().id_salt(id).max_rect(area).layout(Layout::left_to_right(Align::Center));
            let mut ui = ui.new_child(b);
            ui.spacing_mut().item_spacing.x = 0.0;
            let two = [first, second].map(|(i, t)| Button::icon_only(i, t).show(&mut ui));
            hit = [two[0].clicked(), two[1].clicked()];
            if two.iter().any(|b| b.has_focus()) {
                self.view.row = Some(id);
            } else if self.view.row == Some(id) {
                self.view.row = None;
            }
        }
        context_menu(&r, 180.0, |ui| {
            hit[0] |= menu_item(ui, first.1, "", None, true);
            hit[1] |= menu_item(ui, second.1, "", None, true);
        });
        match (hit, gone) {
            ([true, _], true) => Some(Todo::Copy(x)),
            ([true, _], false) => Some(Todo::Again(x)),
            ([_, true], _) => Some(Todo::Reject(x)),
            _ if r.clicked() && !gone => Some(Todo::Go(x.para)),
            _ => None,
        }
    }

    /// Chosen and filled in; it goes when the writer presses Send.
    pub(crate) fn ask_again(&mut self, s: &mut Session, x: &Item, out: &mut Vec<Event>) {
        let Some(feature) = s.suggestion(x.ids[0]).map(|x| x.feature) else { return };
        if self.message.trim().is_empty() {
            self.message = self.instruction_of(x.job).unwrap_or_default().to_owned();
        }
        jump(s, x.para, out);
        self.choose(feature);
    }
}
