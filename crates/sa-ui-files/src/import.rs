//! The import screen: the old file's lines, what the app takes them for, and the few it is not sure about.

mod ai;
mod table;
mod words;

use crate::{Outcome, part, short};
use ai::Cleaner;
use egui::{
    Align, Align2, Key, Layout, Modifiers, Rect, Role, Sense, Stroke, Ui, ViewportCommand, WidgetInfo, pos2, vec2,
};
use sa_ai::{Brain, Runner};
use sa_kit::{Button, Face, Icon, Kind, font, line, pal, tr, trf};
use sa_model::Element;
use sa_text::{Guess, Import, SourceKind};
use table::Table;
use words::Cleaned;

const HEAD: f32 = 52.0;
const DECIDE: f32 = 74.0;
const FOOT: f32 = 52.0;

#[derive(Clone)]
struct Row {
    guess: Guess,
    /// The AI's reading, not accepted yet.
    ai: Option<Cleaned>,
}

/// The import screen; fills the window.
pub struct ImportReview {
    /// Name, kind and title page. Its lines are in `rows`.
    import: Import,
    rows: Vec<Row>,
    /// The chosen line, and which of its Elements.
    at: usize,
    part: usize,
    /// Goes up with every change of a line.
    version: u64,
    /// The lines as they were before each step.
    undo: Vec<Vec<(usize, Row)>>,
    table: Table,
    cleaner: Cleaner,
}

impl ImportReview {
    pub fn new(mut i: Import) -> Self {
        let rows: Vec<Row> = std::mem::take(&mut i.lines).into_iter().map(|guess| Row { guess, ai: None }).collect();
        let at = rows.iter().position(|r| !r.guess.sure).unwrap_or(0);
        ImportReview {
            import: i,
            rows,
            at,
            part: 0,
            version: 1,
            undo: Vec::new(),
            table: Table::default(),
            cleaner: Cleaner::default(),
        }
    }

    pub fn show(&mut self, ui: &mut Ui, runner: &Runner, brain: Brain, buttons: bool) -> Option<Outcome> {
        let all = ui.max_rect();
        let p = pal(ui);
        ui.painter().rect_filled(all, 0.0, p.panel);
        self.take_answers(runner, ui.ctx());
        self.keys(ui);

        let (head, rest) = all.split_top_bottom_at_y(all.top() + HEAD);
        let (rest, foot) = rest.split_top_bottom_at_y(rest.bottom() - FOOT);
        let (rest, decide) = rest.split_top_bottom_at_y(rest.bottom() - DECIDE);
        let (body, ai) = rest.split_top_bottom_at_y(rest.bottom() - self.ai_height());
        self.head(ui, head, runner, brain, buttons);
        if self.rows.is_empty() {
            let at = pos2(all.center().x, (head.bottom() + foot.top()) / 2.0);
            let f = font(Face::Regular, 13.0);
            sa_kit::paint_text(ui, at, Align2::CENTER_CENTER, tr("There is no text in it."), f, p.ink2);
            return part(ui, foot.shrink2(vec2(24.0, 0.0)), |ui| self.foot(ui));
        }
        self.table(ui, body);
        for y in [head.bottom(), decide.top(), foot.top()] {
            ui.painter().hline(all.x_range(), y, Stroke::new(1.0, p.line));
        }
        if ai.height() > 1.0 {
            ui.painter().hline(all.x_range(), ai.top(), Stroke::new(1.0, p.line));
            part(ui, ai.shrink2(vec2(24.0, 10.0)), |ui| self.ai(ui, runner));
        }
        part(ui, decide.shrink2(vec2(24.0, 8.0)), |ui| self.decide(ui));
        part(ui, foot.shrink2(vec2(24.0, 0.0)), |ui| self.foot(ui))
    }

    // ---- what the writer does ------------------------------------------------------------------------------------

    fn change(&mut self, i: usize, f: impl FnOnce(&mut Row)) {
        self.undo.push(vec![(i, self.rows[i].clone())]);
        f(&mut self.rows[i]);
        self.version += 1;
    }

    fn step_back(&mut self) {
        if let Some(old) = self.undo.pop() {
            if let [(i, _)] = &old[..] {
                self.choose(*i);
            }
            for (i, r) in old {
                self.rows[i] = r;
            }
            self.version += 1;
        }
    }

    fn choose(&mut self, i: usize) {
        self.at = i.min(self.rows.len().saturating_sub(1));
        self.part = 0;
        self.table.reveal = true;
    }

    fn unsure(&self) -> usize {
        self.rows.iter().filter(|r| !r.guess.sure).count()
    }

    fn next_unsure(&self, back: bool) -> Option<usize> {
        let n = self.rows.len();
        let around = (1..n).map(|k| if back { (self.at + n - k) % n } else { (self.at + k) % n });
        around.into_iter().find(|i| !self.rows[*i].guess.sure)
    }

    /// To the next line that needs a decision, or simply the next line when there is none.
    fn go(&mut self, back: bool) {
        match self.next_unsure(back) {
            Some(i) => self.choose(i),
            None if self.unsure() > 0 => self.table.reveal = true,
            None if back => self.choose(self.at.saturating_sub(1)),
            None => self.choose(self.at + 1),
        }
    }

    fn set(&mut self, i: usize, k: usize, e: Element) {
        if i >= self.rows.len() {
            return;
        }
        let was_unsure = !self.rows[i].guess.sure;
        let last = k + 1 >= self.rows[i].guess.parts.len();
        self.change(i, |r| {
            // the writer's word goes over the AI's
            r.ai = None;
            if let Some(x) = r.guess.parts.get_mut(k) {
                x.0 = e;
                if e == Element::Parenthetical && !x.1.starts_with('(') {
                    x.1 = format!("({})", x.1);
                }
            }
            r.guess.sure = r.guess.sure || last;
        });
        self.at = i;
        self.table.reveal = true;
        if !last {
            self.part = k + 1;
        } else if was_unsure {
            self.go(false);
        } else {
            self.choose(i + 1);
        }
    }

    fn split(&mut self) {
        let i = self.at;
        let Some((a, b, e)) = self.rows.get(i).and_then(|r| halves(&r.guess)) else { return };
        self.change(i, |r| {
            let first = r.guess.parts.first().map_or(Element::Action, |x| x.0);
            r.guess.parts = vec![(first, a), (e, b)];
            r.guess.sure = true;
            r.ai = None;
        });
        self.go(false);
    }

    /// Accept or reject the AI's lines: one of them, or all.
    fn answer_ai(&mut self, only: Option<usize>, accept: bool) {
        let mut old = Vec::new();
        for (i, r) in self.rows.iter_mut().enumerate().filter(|(i, r)| r.ai.is_some() && only.is_none_or(|o| o == *i)) {
            old.push((i, r.clone()));
            if let Some(c) = r.ai.take().filter(|_| accept) {
                r.guess.parts = c.parts;
                r.guess.sure = true;
            }
        }
        if !old.is_empty() {
            self.undo.push(old);
            self.version += 1;
        }
    }

    fn keys(&mut self, ui: &Ui) {
        if ui.ctx().egui_wants_keyboard_input() || ui.ctx().any_popup_open() || self.rows.is_empty() {
            return;
        }
        let hit = |m: Modifiers, k: Key| ui.input_mut(|i| i.consume_key(m, k));
        // most particular first: a plain arrow would take these too
        if hit(Modifiers::SHIFT, Key::ArrowDown) {
            self.choose(self.at + 1);
        } else if hit(Modifiers::SHIFT, Key::ArrowUp) {
            self.choose(self.at.saturating_sub(1));
        } else if hit(Modifiers::NONE, Key::ArrowDown) {
            self.go(false);
        } else if hit(Modifiers::NONE, Key::ArrowUp) {
            self.go(true);
        } else if hit(Modifiers::COMMAND, Key::Z) {
            self.step_back();
        }
        let numbers = [Key::Num1, Key::Num2, Key::Num3, Key::Num4, Key::Num5, Key::Num6, Key::Num7, Key::Num8];
        for (k, e) in numbers.into_iter().zip(Element::PICK) {
            if hit(Modifiers::NONE, k) {
                self.set(self.at, self.part, e);
            }
        }
    }

    /// The import as it is now. The AI's lines count only when they were accepted.
    fn result(&self) -> Import {
        Import { lines: self.rows.iter().map(|r| r.guess.clone()).collect(), ..self.import.clone() }
    }

    // ---- drawing -------------------------------------------------------------------------------------------------

    fn head(&mut self, ui: &mut Ui, rect: Rect, runner: &Runner, brain: Brain, buttons: bool) {
        if ui.interact(rect, ui.scope_id().with("drag"), Sense::drag()).drag_started() {
            ui.ctx().send_viewport_cmd(ViewportCommand::StartDrag);
        }
        let left = if buttons { 84.0 } else { 24.0 };
        let r = Rect::from_min_max(rect.min + vec2(left, 0.0), rect.max - vec2(24.0, 0.0));
        let unsure = self.unsure();
        part(ui, r, |ui| {
            ui.allocate_ui_with_layout(r.size(), Layout::right_to_left(Align::Center), |ui| {
                if unsure > 0 {
                    let b = Button::new(tr("Next unsure line")).icon(Icon::Down);
                    if b.tip(tr("Next unsure line"), "↓").show(ui).clicked() {
                        self.go(false);
                    }
                    self.clean_button(ui, runner, brain);
                }
                ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                    let name = if self.import.name.is_empty() { tr("Pasted text") } else { &self.import.name };
                    let kind = match self.import.kind {
                        SourceKind::Pdf => tr("PDF with text"),
                        SourceKind::Word => tr("Word file"),
                        SourceKind::Text => tr("Text file"),
                        SourceKind::Pasted => "",
                    };
                    let mut about = match (self.import.pages, kind) {
                        (0, k) => k.to_owned(),
                        (1, k) => format!("{}, {k}", tr("1 page")),
                        (n, k) => format!("{}, {k}", trf("{} pages", &[&n])),
                    };
                    // its lines are not in the list below
                    if !self.import.title_page.title.is_empty() {
                        about += if about.is_empty() { "" } else { ". " };
                        about += &trf("Title page: {}", &[&self.import.title_page.title]);
                    }
                    let w = (ui.available_width() - 160.0).max(120.0);
                    ui.scope(|ui| {
                        ui.set_max_width(w);
                        sa_kit::strong(ui, name)
                    });
                    sa_kit::note(ui, &about);
                });
            });
        });
    }

    fn decide(&mut self, ui: &mut Ui) {
        ui.spacing_mut().item_spacing.y = 4.0;
        let Some(row) = self.rows.get(self.at) else { return };
        let g = &row.guess;
        let halves = halves(g).filter(|_| !g.sure);
        let (has_ai, sure) = (row.ai.is_some(), g.sure);
        let n = self.at + 1;
        let say = match &halves {
            _ if has_ai => trf("Line {}: the AI has a suggestion.", &[&n]),
            Some((_, b, e)) => trf(
                "Line {} may hold two Elements: {}, then {} “{}”.",
                &[&n, &g.parts.first().map_or("", |x| x.0.name()), &e.name(), &short(b)],
            ),
            None if !sure => trf("Line {} is not certain. Press a number, or leave it.", &[&n]),
            None => trf("Line {}", &[&n]),
        };
        ui.allocate_ui_with_layout(vec2(ui.available_width(), 26.0), Layout::right_to_left(Align::Center), |ui| {
            if has_ai {
                if Button::new(tr("Use the AI’s line")).show(ui).clicked() {
                    self.answer_ai(Some(self.at), true);
                    self.go(false);
                } else if sa_kit::quiet(ui, tr("Keep the original")) {
                    self.answer_ai(Some(self.at), false);
                }
            } else if !sure {
                let split = halves.as_ref().map(|(_, b, _)| trf("Split at “{}”", &[&short(b)]));
                let split = split.is_some_and(|t| sa_kit::button(ui, &t));
                let kind = if halves.is_some() { Kind::Quiet } else { Kind::Plain };
                let leave = Button::new(tr("Leave it")).kind(kind);
                if leave.tip(tr("Keep it as it is. The new script marks it with a Note."), "").show(ui).clicked() {
                    self.go(false);
                } else if split {
                    self.split();
                }
            }
            ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                if sure {
                    sa_kit::note(ui, &say)
                } else {
                    sa_kit::text(ui, &say)
                };
            });
        });
        let now = self.rows[self.at].guess.parts.get(self.part).map(|x| x.0);
        if let Some(e) = legend(ui, now) {
            self.set(self.at, self.part, e);
        }
    }

    fn foot(&mut self, ui: &mut Ui) -> Option<Outcome> {
        let mut out = None;
        let size = ui.available_size();
        ui.allocate_ui_with_layout(size, Layout::right_to_left(Align::Center), |ui| {
            if self.rows.is_empty() {
                if sa_kit::button(ui, tr("Close")) {
                    out = Some(Outcome::Cancel);
                }
                return;
            }
            // with the AI's lines waiting, answering them comes first
            let kind = if self.suggestions() > 0 { Kind::Plain } else { Kind::Primary };
            let go = Button::new(tr("Open as a new script")).kind(kind);
            if go.tip(tr("The old file is not changed"), "").show(ui).clicked() {
                out = Some(Outcome::Open(self.result()));
            }
            if sa_kit::quiet(ui, tr("Cancel")) {
                out = Some(Outcome::Cancel);
            }
            ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                ui.spacing_mut().item_spacing.x = 16.0;
                let (n, unsure) = (self.rows.len(), self.unsure());
                sa_kit::note(ui, &if n == 1 { tr("1 line").into() } else { trf("{} lines", &[&n]) });
                if unsure > 0 {
                    let p = pal(ui);
                    let t = trf("{} unsure", &[&unsure]);
                    let g = line(ui, &t, font(Face::Regular, 12.0), p.problem, 120.0);
                    let (r, resp) = ui.allocate_exact_size(g.size(), Sense::hover());
                    ui.painter().galley(r.min, g, p.problem);
                    resp.widget_info(|| WidgetInfo::labeled(Role::Label, true, &t));
                    sa_kit::note(ui, tr("Unsure lines are carried over with a Note."));
                } else {
                    sa_kit::note(ui, tr("Every line has its Element."));
                }
            });
        });
        out
    }
}

/// The eight Elements with their numbers. The one that was clicked.
fn legend(ui: &mut Ui, now: Option<Element>) -> Option<Element> {
    let p = pal(ui);
    let mut hit = None;
    let area = ui.available_rect_before_wrap();
    // the names close up in a narrow window
    let pad = if area.width() > 960.0 { 9.0 } else { 5.0 };
    let mut x = area.left() - pad;
    let size = if area.width() > 880.0 { 13.0 } else { 12.0 };
    for (i, e) in Element::PICK.into_iter().enumerate() {
        let on = now == Some(e);
        let d = line(ui, &(i + 1).to_string(), font(Face::Regular, size), p.ink3, 20.0);
        let face = if on { Face::Semibold } else { Face::Regular };
        let g = line(ui, e.name(), font(face, size), if on { p.ink } else { p.ink2 }, f32::INFINITY);
        let w = d.size().x + 5.0 + g.size().x + 2.0 * pad;
        let rect = Rect::from_min_size(pos2(x, area.top()), vec2(w, 24.0));
        let r = ui.interact(rect, ui.scope_id().with(("legend", i)), Sense::click());
        r.widget_info(|| WidgetInfo::selected(Role::Button, true, on, e.name()));
        if r.hovered() || r.has_focus() {
            ui.painter().rect_filled(rect, 5.0, p.hover);
        }
        let y = rect.center().y;
        ui.painter().galley(pos2(x + pad, y - d.size().y / 2.0), d.clone(), p.ink3);
        ui.painter().galley(pos2(x + pad + d.size().x + 5.0, y - g.size().y / 2.0), g, p.ink);
        x = rect.right() + if area.width() > 960.0 { 6.0 } else { 0.0 };
        if r.clicked() {
            hit = Some(e);
        }
    }
    hit
}

/// The two texts an unsure line may be cut into, and the second one's Element.
fn halves(g: &Guess) -> Option<(String, String, Element)> {
    let (at, e) = g.split?;
    let (a, b) = (g.raw.text.get(..at)?.trim(), g.raw.text.get(at..)?.trim());
    (!a.is_empty() && !b.is_empty()).then(|| (a.to_owned(), b.to_owned(), e))
}

#[cfg(test)]
mod tests {
    use super::*;
    use Element::*;

    fn review(lines: &[(&str, bool)]) -> ImportReview {
        let one = |(t, sure): &(&str, bool)| Guess {
            raw: sa_text::RawLine { text: t.to_string(), ..Default::default() },
            parts: vec![(Action, t.to_string())],
            sure: *sure,
            split: t.find("ZUL").map(|i| (i, Character)),
        };
        let lines = lines.iter().map(one).collect();
        let kind = SourceKind::Text;
        ImportReview::new(Import { name: "a.txt".into(), kind, pages: 0, title_page: Default::default(), lines })
    }

    #[test]
    fn numbers_decide_and_go_on_to_the_next_unsure_line() {
        let mut r = review(&[("a", true), ("b", false), ("c", true), ("d", false)]);
        assert_eq!(r.at, 1);
        r.set(1, 0, Dialogue);
        assert_eq!((r.at, r.unsure()), (3, 1));
        r.set(3, 0, Parenthetical);
        assert_eq!((r.unsure(), r.rows[3].guess.parts[0].1.as_str()), (0, "(d)"));
        // a sure line that is corrected goes on to the line after it
        r.choose(0);
        r.set(0, 0, Shot);
        assert_eq!(r.at, 1);
        r.step_back();
        r.step_back();
        assert_eq!((r.at, r.unsure(), r.rows[0].guess.parts[0].0), (3, 1, Action));
    }

    #[test]
    fn down_goes_round_the_unsure_lines_and_never_off_the_end() {
        let mut r = review(&[("a", false), ("b", true), ("c", false)]);
        r.go(false);
        assert_eq!(r.at, 2);
        r.go(false);
        assert_eq!(r.at, 0);
        r.go(true);
        assert_eq!(r.at, 2);
        let mut one = review(&[("a", true)]);
        one.go(false);
        one.set(0, 0, Shot);
        assert_eq!(one.at, 0);
        review(&[]).go(false);
    }

    #[test]
    fn split_makes_two_and_keeps_every_letter() {
        let mut r = review(&[("The phone rings. ZUL", false)]);
        r.split();
        let want = [(Action, "The phone rings.".to_owned()), (Character, "ZUL".to_owned())];
        assert_eq!(r.rows[0].guess.parts, want);
        assert!(r.rows[0].guess.sure);
        // nothing before the cut: nothing to split
        assert!(halves(&review(&[("ZUL", false)]).rows[0].guess).is_none());
    }

    #[test]
    fn the_original_is_used_until_the_ai_line_is_accepted() {
        let mut r = review(&[("jetty dawn", false), ("b", false)]);
        for i in 0..2 {
            let old = r.rows[i].guess.parts.clone();
            r.rows[i].ai = Some(Cleaned::new(old, vec![(SceneHeading, "EXT. JETTY - DAWN".into())]));
        }
        assert_eq!(r.result().lines[0].parts[0].1, "jetty dawn");
        assert!(!r.result().lines[0].sure);
        r.answer_ai(Some(0), true);
        assert_eq!(r.result().lines[0].parts, [(SceneHeading, "EXT. JETTY - DAWN".to_owned())]);
        r.answer_ai(None, false);
        assert_eq!((r.result().lines[1].parts[0].1.as_str(), r.unsure()), ("b", 1));
        r.step_back();
        assert!(r.rows[1].ai.is_some());
    }
}
