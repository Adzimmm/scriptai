//! Find and Replace: a strip above the page.

use crate::Event;
use crate::parts::{say, take_over};
use egui::{Align, Id, Key, Layout, Modifiers, Rect, Response, Sense, Ui, UiBuilder, pos2, vec2};
use sa_kit::{Button, Face, Field, Icon, Kind, font, line, menu, menu_item, menu_line, pal, tr, trf};
use sa_model::Element;
use sa_session::{Find, Found, Session};

#[derive(Default)]
pub struct FindBar {
    pub open: bool,
    find: Find,
    with: String,
    replace: bool,
    /// Take the keyboard in the next frame.
    focus: bool,
    /// One of the fields had the keyboard in the last frame. egui takes it away on Esc before we see the key.
    had: bool,
    /// Matches, and what they were counted for.
    found: Vec<Found>,
    counted: Option<(Find, String, u64, usize)>,
    /// How many places Replace all changed, and the script's revision after it.
    replaced: Option<(usize, u64)>,
}

const ROW: f32 = 40.0;

impl FindBar {
    /// Opens (or takes the keyboard again), with Replace when asked. Starts with the selected words.
    pub fn start(&mut self, s: &Session, replace: bool) {
        self.open = true;
        self.replace |= replace;
        self.focus = true;
        self.had = false;
        let (a, b) = (s.selection().start(), s.selection().end());
        if a.para == b.para && a.at < b.at && b.at - a.at <= 200 {
            self.find.text = s.paras()[a.para].text[a.at..b.at].to_owned();
        }
    }

    /// ⌘G and ⇧⌘G.
    pub fn next(&mut self, s: &mut Session, back: bool) -> bool {
        s.find_next(&self.find, back).is_some()
    }

    fn count(&mut self, s: &Session) {
        let at = s.paras().as_ptr() as usize;
        let same = self
            .counted
            .as_ref()
            .is_some_and(|c| c.2 == s.revision() && c.3 == at && c.0 == self.find && c.1 == s.project().uid);
        if !same {
            self.found = s.find(&self.find);
            self.counted = Some((self.find.clone(), s.project().uid.clone(), s.revision(), at));
        }
    }

    /// "2 of 14", "14 found", "Not found".
    fn result(&self, s: &Session) -> String {
        if let Some((n, _)) = self.replaced.filter(|r| r.1 == s.revision()) {
            return trf("{} replaced", &[&n]);
        }
        if self.find.text.is_empty() {
            return String::new();
        }
        let (a, b) = (s.selection().start(), s.selection().end());
        let i = self.found.binary_search_by_key(&(a.para, a.at), |f| (f.para, f.range.start)).ok();
        match i.filter(|i| a.para == b.para && self.found[*i].range.end == b.at) {
            Some(i) => trf("{} of {}", &[&(i + 1), &self.found.len()]),
            None if self.found.is_empty() => tr("Not found").into(),
            None => trf("{} found", &[&self.found.len()]),
        }
    }

    /// A strip above the page. A match is selected in the session and nothing is sent for it: the page goes after its
    /// cursor by itself, and the keyboard stays here.
    pub fn show(&mut self, ui: &mut Ui, s: &mut Session) -> Vec<Event> {
        let mut out = Vec::new();
        if !self.open {
            self.had = false;
            return out;
        }
        if self.had && ui.input(|i| i.key_pressed(Key::Escape)) {
            self.open = false;
            self.had = false;
            return vec![Event::Reveal];
        }
        let p = pal(ui);
        let h = if self.replace { 2.0 * ROW - 6.0 } else { ROW };
        let (bar, _) = ui.allocate_exact_size(vec2(ui.available_width(), h), Sense::hover());
        ui.painter().rect_filled(bar, 0.0, p.panel);

        let (field, with) = (ui.scope_id().with("find-text"), ui.scope_id().with("find-with"));
        if std::mem::take(&mut self.focus) {
            take_over(ui.ctx(), field, &self.find.text);
        }
        // Return is taken before the field sees it, or the field would let go of the keyboard
        let on = |id: Id| ui.memory(|m| m.has_focus(id));
        let key = |m: Modifiers| ui.input_mut(|i| i.consume_key(m, Key::Enter));
        let (mut step, mut one) = (None, false);
        if on(field) {
            if key(Modifiers::SHIFT) {
                step = Some(true);
            } else if key(Modifiers::NONE) {
                step = Some(false);
            }
        } else if on(with) && key(Modifiers::NONE) {
            one = true;
        }

        // the field takes what the buttons leave
        let roomy = bar.width() >= 660.0;
        // beside two open panels in a small window: the arrows go, Return and the menu step too
        let tiny = bar.width() < 330.0;
        let taken = [262.0, 530.0, 180.0][if tiny { 2 } else { usize::from(roomy) }];
        let width = (bar.width() - taken).clamp(56.0, 260.0);
        let row = |n: f32| {
            let top = bar.top() + n * (ROW - 6.0);
            Rect::from_min_max(pos2(bar.left() + 12.0, top), pos2(bar.right() - 12.0, top + ROW))
        };
        let lay = |r: Rect, name: &str| {
            UiBuilder::new().id_salt(name.to_owned()).max_rect(r).layout(Layout::left_to_right(Align::Center))
        };

        let before = self.find.clone();
        let mut typed = ui
            .scope_builder(lay(row(0.0), "find"), |ui| {
                ui.spacing_mut().item_spacing.x = 4.0;
                let f = Field::new(&mut self.find.text).id(field).hint(tr("Find")).icon(Icon::Search);
                let r = f.width(width).show(ui);
                self.count(s);
                let t = self.result(s);
                let room = [70.0, 84.0, 56.0][if tiny { 2 } else { usize::from(roomy) }];
                let (rect, _) = ui.allocate_exact_size(vec2(room, 26.0), Sense::hover());
                let g = line(ui, &t, font(Face::Regular, 12.0), p.ink2, rect.width() - 6.0);
                crate::parts::at(ui, rect.left() + 6.0, rect.center().y, false, g);
                say(ui, rect, ui.scope_id().with("find-count"), &t);
                let some = !self.found.is_empty();
                for (icon, name, keys, back) in
                    [(Icon::Up, tr("Previous"), "⇧⌘G", true), (Icon::Down, tr("Next"), "⌘G", false)]
                {
                    let b = Button::icon_only(icon, name).tip(name, keys).enabled(some);
                    if !tiny && b.show(ui).clicked() {
                        step = Some(back);
                    }
                }
                if roomy {
                    ui.add_space(8.0);
                    let b = Button::new("Aa").kind(Kind::Quiet).chosen(self.find.match_case);
                    if b.tip(tr("Match capitals"), "").show(ui).clicked() {
                        self.find.match_case = !self.find.match_case;
                    }
                    let b = Button::new(tr("Whole words")).kind(Kind::Quiet).chosen(self.find.whole_words);
                    if b.show(ui).clicked() {
                        self.find.whole_words = !self.find.whole_words;
                    }
                    let name = self.find.element.map_or(tr("Everywhere"), Element::name);
                    let b = Button::new(name).kind(Kind::Quiet).menu().tip(tr("Where to look"), "").show(ui);
                    menu(&b, 190.0, |ui| self.places(ui));
                } else {
                    let on = self.find.match_case || self.find.whole_words || self.find.element.is_some();
                    let b = Button::icon_only(Icon::More, tr("Find options")).chosen(on).show(ui);
                    menu(&b, 190.0, |ui| {
                        if menu_item(ui, tr("Match capitals"), "", Some(self.find.match_case), true) {
                            self.find.match_case = !self.find.match_case;
                        }
                        if menu_item(ui, tr("Whole words"), "", Some(self.find.whole_words), true) {
                            self.find.whole_words = !self.find.whole_words;
                        }
                        menu_line(ui);
                        self.places(ui);
                    });
                }
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if Button::icon_only(Icon::Close, tr("Close")).tip(tr("Close"), "Esc").show(ui).clicked() {
                        self.open = false;
                        out.push(Event::Reveal);
                    }
                    let b = Button::icon_only(Icon::Replace, tr("Replace")).chosen(self.replace);
                    if b.tip(tr("Replace"), "⌥⌘F").show(ui).clicked() {
                        self.replace = !self.replace;
                    }
                });
                r
            })
            .inner;

        if self.find != before {
            // look again from where this match began, so that typing on stays on it
            typed.mark_changed();
            s.place_cursor(s.selection().start(), false);
            s.find_next(&self.find, false);
        } else if let Some(back) = step {
            self.next(s, back);
        }

        let mut second: Option<Response> = None;
        if self.replace {
            ui.scope_builder(lay(row(1.0), "replace"), |ui| {
                ui.spacing_mut().item_spacing.x = 8.0;
                let f = Field::new(&mut self.with).id(with).hint(tr("Replace with")).icon(Icon::Replace);
                second = Some(f.width(if tiny { bar.width() - 160.0 } else { width }).show(ui));
                let can = !self.found.is_empty() && !s.is_read_only();
                one |= Button::new(tr("Replace")).enabled(can).show(ui).clicked();
                if one && can {
                    s.replace_one(&self.find, &self.with);
                }
                let all = Button::new(if tiny { tr("All") } else { tr("Replace all") });
                if all.enabled(can).show(ui).clicked() {
                    let n = s.replace_all(&self.find, &self.with);
                    self.replaced = Some((n, s.revision()));
                }
            });
        }
        self.had = typed.has_focus() || second.is_some_and(|r| r.has_focus());
        out
    }

    fn places(&mut self, ui: &mut Ui) {
        if menu_item(ui, tr("Everywhere"), "", Some(self.find.element.is_none()), true) {
            self.find.element = None;
        }
        for e in Element::PICK {
            if menu_item(ui, e.name(), "", Some(self.find.element == Some(e)), true) {
                self.find.element = Some(e);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use sa_model::{Pos, Selection};

    #[test]
    fn starts_with_the_selected_words() {
        let mut s = Session::sample();
        s.select(Selection { anchor: Pos::new(4, 0), head: Pos::new(4, 7) });
        let mut f = FindBar::default();
        f.start(&s, false);
        assert_eq!(f.find.text, "Pak Man");
        f.count(&s);
        assert_eq!(f.result(&s), format!("{} of {}", 2, f.found.len()));
        // over two paragraphs: keep the old words
        s.select(Selection { anchor: Pos::new(4, 0), head: Pos::new(5, 2) });
        f.start(&s, true);
        assert_eq!(f.find.text, "Pak Man");
        assert_eq!(f.result(&s), format!("{} found", f.found.len()));
        assert!(f.replace);
    }

    #[test]
    fn steps_round_and_says_when_there_is_nothing() {
        let mut s = Session::sample();
        let mut f = FindBar::default();
        assert!(!f.next(&mut s, false), "nothing to look for");
        f.find.text = "clipboard".into();
        assert!(f.next(&mut s, false) && f.next(&mut s, false) && f.next(&mut s, true));
        f.count(&s);
        assert_eq!(f.result(&s), "1 of 1");
        f.find.text = "é😀".into();
        f.count(&s);
        assert_eq!(f.result(&s), "Not found");
    }

    #[test]
    fn counts_again_after_a_change() {
        let mut s = Session::sample();
        let mut f = FindBar::default();
        f.find.text = "lamp".into();
        f.count(&s);
        let n = f.found.len();
        s.insert_text("lamp ");
        f.count(&s);
        assert_eq!(f.found.len(), n + 1);
    }
}
