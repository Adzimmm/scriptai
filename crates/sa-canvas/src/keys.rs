//! The keyboard, the Mac way.

use crate::popup::List;
use crate::view::{Follow, State};
use crate::{Command, Event, view};
use egui::{ImeEvent, Key, Modifiers, Ui, ViewportCommand};
use sa_model::{Element, PaperColor, Pos, Selection, Style};
use sa_session::{Did, Session, Step, Unit};

impl State {
    pub(crate) fn keys(&mut self, ui: &Ui, s: &mut Session) {
        let now = ui.input(|i| i.time);
        for e in ui.input(|i| i.filtered_events(&view::KEYS)) {
            let before = (s.revision(), s.selection());
            match e {
                egui::Event::Text(t) => self.typed(&t, s),
                egui::Event::Key { key, pressed: true, modifiers, .. } => self.key(key, modifiers, s, ui.ctx()),
                egui::Event::Copy => self.command(Command::Copy, s, ui.ctx()),
                egui::Event::Cut => self.command(Command::Cut, s, ui.ctx()),
                egui::Event::Paste(t) => {
                    self.close_popups();
                    s.paste(&t);
                }
                egui::Event::Ime(i) => self.ime(i, s),
                _ => continue,
            }
            if before != (s.revision(), s.selection()) {
                self.follow.get_or_insert(Follow::Near);
            }
            self.touched = now;
        }
    }

    /// Letters from the keyboard, or from an input method that is done.
    fn typed(&mut self, t: &str, s: &mut Session) {
        if let Some(_open) = self.menu.take()
            && let Some(e) = t.parse().ok().and_then(Element::from_number)
        {
            return self.command_element(e, s);
        }
        self.preedit.clear();
        if s.insert_text(t) == Did::Edited {
            self.typing = true;
            self.list = List::new(s);
        }
    }

    fn ime(&mut self, e: ImeEvent, s: &mut Session) {
        match e {
            ImeEvent::Preedit { text, .. } => {
                if !matches!(text.as_str(), "\n" | "\r") && !s.is_read_only() {
                    self.list = None;
                    self.menu = None;
                    self.preedit = text;
                }
            }
            ImeEvent::Commit(text) => {
                self.preedit.clear();
                if !matches!(text.as_str(), "" | "\n" | "\r") {
                    self.from_ime = true;
                    self.typed(&text, s);
                }
            }
            ImeEvent::DeleteSurroundingBytes { before_bytes, after_bytes } => {
                self.ime_delete(s, |text, a, b| (a.saturating_sub(before_bytes), (b + after_bytes).min(text.len())));
            }
            ImeEvent::DeleteSurrounding { before_chars, after_chars } => self.ime_delete(s, |text, a, b| {
                let from = text[..a].char_indices().rev().take(before_chars).last().map_or(a, |(i, _)| i);
                let to = text[b..].char_indices().nth(after_chars).map_or(text.len(), |(i, _)| b + i);
                (from, to)
            }),
            _ => {}
        }
    }

    /// An input method takes back letters around the cursor (é in place of the e that was held down).
    fn ime_delete(&mut self, s: &mut Session, range: impl Fn(&str, usize, usize) -> (usize, usize)) {
        let (a, b) = (s.selection().start(), s.selection().end());
        if a.para != b.para || s.is_read_only() {
            return;
        }
        let (from, to) = range(&s.paras()[a.para].text, a.at, b.at);
        if from < to {
            s.select(Selection { anchor: Pos::new(a.para, from), head: Pos::new(a.para, to) });
            s.delete_selection("Typing");
            self.from_ime = true;
        }
    }

    fn key(&mut self, key: Key, m: Modifiers, s: &mut Session, ctx: &egui::Context) {
        if self.popup_key(key, m, s) {
            return;
        }
        let (cmd, alt, shift) = (m.command || m.mac_cmd, m.alt, m.shift);
        let ctrl = m.ctrl && !cmd;
        let step = match key {
            Key::ArrowUp | Key::ArrowDown if cmd && alt => {
                self.close_popups();
                self.go_to_suggestion(s, key == Key::ArrowDown);
                return;
            }
            Key::ArrowLeft if cmd => Step::LineStart,
            Key::ArrowLeft if alt => Step::WordLeft,
            Key::ArrowLeft => Step::Left,
            Key::ArrowRight if cmd => Step::LineEnd,
            Key::ArrowRight if alt => Step::WordRight,
            Key::ArrowRight => Step::Right,
            Key::ArrowUp if cmd => Step::DocStart,
            Key::ArrowUp if alt => Step::ParaUp,
            Key::ArrowUp => Step::Up,
            Key::ArrowDown if cmd => Step::DocEnd,
            Key::ArrowDown if alt => Step::ParaDown,
            Key::ArrowDown => Step::Down,
            Key::Home if cmd => Step::DocStart,
            Key::Home => Step::LineStart,
            Key::End if cmd => Step::DocEnd,
            Key::End => Step::LineEnd,
            Key::PageUp => Step::PageUp,
            Key::PageDown => Step::PageDown,
            Key::A if ctrl => Step::LineStart,
            Key::E if ctrl => Step::LineEnd,
            Key::B if ctrl => Step::Left,
            Key::F if ctrl => Step::Right,
            Key::P if ctrl => Step::Up,
            Key::N if ctrl => Step::Down,
            _ => return self.other_key(key, cmd, alt, ctrl, shift, s, ctx),
        };
        self.close_popups();
        s.step(step, shift);
    }

    #[allow(clippy::too_many_arguments)]
    fn other_key(
        &mut self,
        key: Key,
        cmd: bool,
        alt: bool,
        ctrl: bool,
        shift: bool,
        s: &mut Session,
        ctx: &egui::Context,
    ) {
        let unit = match (cmd, alt) {
            (true, _) => Unit::Line,
            (_, true) => Unit::Word,
            _ => Unit::Letter,
        };
        let number = [Key::Num1, Key::Num2, Key::Num3, Key::Num4, Key::Num5, Key::Num6, Key::Num7, Key::Num8];
        match key {
            Key::Enter if cmd => {
                self.decide(s, true, ctx);
            }
            Key::Enter => {
                self.close_popups();
                if s.enter() == Did::OpenElementMenu {
                    self.open_menu(s);
                }
            }
            Key::Tab if cmd || ctrl => {}
            Key::Tab if shift => self.back_tab(s),
            Key::Tab => {
                self.close_popups();
                // the next part of a heading has a list of its own
                if s.tab() == Did::Edited && s.element() == Element::SceneHeading {
                    self.typing = true;
                    self.list = List::new(s);
                }
            }
            Key::Backspace if cmd && s.selection().is_empty() && self.decide(s, false, ctx) => {}
            Key::Backspace => {
                self.menu = None;
                s.backspace(unit);
                self.list = if self.typing { List::new(s) } else { None };
            }
            Key::Delete => {
                self.close_popups();
                s.delete_forward(unit);
            }
            Key::D if ctrl => {
                s.delete_forward(Unit::Letter);
            }
            Key::H if ctrl => {
                s.backspace(Unit::Letter);
            }
            Key::K if ctrl => {
                s.delete_forward(Unit::Line);
            }
            Key::A if cmd => self.command(Command::SelectAll, s, ctx),
            Key::Z if cmd && shift => self.command(Command::Redo, s, ctx),
            Key::Z if cmd => self.command(Command::Undo, s, ctx),
            Key::B if cmd => self.command(Command::Bold, s, ctx),
            Key::I if cmd => self.command(Command::Italic, s, ctx),
            Key::U if cmd => self.command(Command::Underline, s, ctx),
            _ if cmd && !alt && !shift => {
                if let Some(i) = number.iter().position(|k| *k == key) {
                    self.command_element(Element::PICK[i], s);
                }
            }
            _ => {}
        }
    }

    /// On an empty line: the Element before this one in the ⌘1 to ⌘8 order.
    fn back_tab(&mut self, s: &mut Session) {
        let text = s.para().text.trim();
        if text.is_empty() || text == "()" {
            let i = Element::PICK.iter().position(|e| *e == s.element()).unwrap_or(0);
            self.command_element(Element::PICK[(i + 7) % 8], s);
        }
    }

    fn command_element(&mut self, e: Element, s: &mut Session) {
        self.close_popups();
        s.set_element(e);
    }

    pub(crate) fn command(&mut self, c: Command, s: &mut Session, ctx: &egui::Context) {
        let before = (s.revision(), s.selection());
        match c {
            Command::Copy | Command::Paste | Command::ElementMenu => {}
            _ => self.close_popups(),
        }
        match c {
            Command::Undo => {
                s.undo();
            }
            Command::Redo => {
                s.redo();
            }
            Command::Cut => {
                // a script that cannot be changed is still copied from
                let t = if s.is_read_only() { s.copy() } else { s.cut() };
                if let Some(t) = t {
                    ctx.copy_text(t);
                }
            }
            Command::Copy => {
                if let Some(t) = s.copy() {
                    ctx.copy_text(t);
                }
            }
            Command::Paste => ctx.send_viewport_cmd(ViewportCommand::RequestPaste),
            Command::SelectAll => {
                s.select_all();
                // the view stays where it is
                return self.stay(s);
            }
            Command::Bold => s.toggle_style(Style::BOLD),
            Command::Italic => s.toggle_style(Style::ITALIC),
            Command::Underline => s.toggle_style(Style::UNDERLINE),
            Command::Strike => s.toggle_style(Style::STRIKE),
            Command::Element(e) => s.set_element(e),
            Command::ElementMenu => {
                self.want_menu = true;
                self.want_focus = true;
            }
            Command::AddNote if s.is_read_only() => {}
            Command::AddNote => {
                let id = s.add_note("", PaperColor::Yellow);
                self.events.push(Event::OpenNote(id));
            }
            Command::Accept => {
                self.decide(s, true, ctx);
            }
            Command::Reject => {
                self.decide(s, false, ctx);
            }
            Command::NextSuggestion => {
                self.go_to_suggestion(s, true);
            }
            Command::PreviousSuggestion => {
                self.go_to_suggestion(s, false);
            }
        }
        if before != (s.revision(), s.selection()) {
            self.follow.get_or_insert(Follow::Near);
        }
    }
}
