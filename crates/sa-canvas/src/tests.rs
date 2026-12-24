//! The page played like a writer would: keys and mouse in, then a look at the session.

use crate::geo::Geo;
use crate::{Canvas, Event, text};
use egui::{Context, ImeEvent, Key, Modifiers, PointerButton, Pos2, RawInput, Rect, pos2, vec2};
use sa_ai::{Brain, Feature};
use sa_model::{Element, PaperColor, Pos, Project, Selection, Style, Template};
use sa_session::{Op, Session};
use std::time::Duration;

const CMD: Modifiers = Modifiers { mac_cmd: true, command: true, alt: false, ctrl: false, shift: false };

struct Rig {
    ctx: Context,
    canvas: Canvas,
    s: Session,
    time: f64,
    events: Vec<Event>,
    copied: Vec<String>,
    ime: Option<egui::output::IMEOutput>,
    /// Another part of the window lies over the page.
    sheet: bool,
    /// What VoiceOver finds: names and places.
    named: Vec<(String, Rect)>,
    /// How long egui may sleep after the last frame.
    sleep: Duration,
    /// Turn the shapes into triangles too, as a window does.
    whole: bool,
    drawn: usize,
}

impl Rig {
    fn new(s: Session) -> Rig {
        let ctx = Context::default();
        sa_kit::setup(&ctx, false);
        let (canvas, events) = (Canvas::default(), Vec::new());
        let mut r = Rig {
            ctx,
            canvas,
            s,
            time: 0.0,
            events,
            copied: Vec::new(),
            ime: None,
            sheet: false,
            named: Vec::new(),
            sleep: Duration::ZERO,
            whole: false,
            drawn: 0,
        };
        r.canvas.reveal();
        r.rest();
        r
    }
    fn blank() -> Rig {
        Rig::new(Session::from_template(Template::Blank))
    }
    fn frame(&mut self, mut events: Vec<egui::Event>) {
        self.time += 1.0 / 60.0;
        let modifiers = events.iter().find_map(|e| match e {
            egui::Event::Key { modifiers, .. } | egui::Event::PointerButton { modifiers, .. } => Some(*modifiers),
            _ => None,
        });
        if !events.is_empty() {
            events.insert(0, egui::Event::ModifiersChanged(modifiers.unwrap_or_default()));
        }
        let raw = RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(1000.0, 700.0))),
            time: Some(self.time),
            events,
            ..Default::default()
        };
        let (canvas, s, sheet) = (&mut self.canvas, &mut self.s, self.sheet);
        let mut got = Vec::new();
        let mut out = self.ctx.clone().run_ui(raw, |ui| {
            got.extend(canvas.show(ui, s));
            if sheet {
                egui::Modal::new(egui::Id::unique("sheet")).show(ui.ctx(), |ui| ui.label("Export"));
            }
        });
        out.textures_delta.clear();
        self.drawn = out.shapes.len();
        self.sleep = out.viewport_output[&egui::ViewportId::ROOT].repaint_delay;
        if self.whole {
            self.drawn = self.ctx.tessellate(out.shapes, out.pixels_per_point).len();
        }
        if let Some(t) = out.platform_output.accesskit_update {
            let place = |n: &egui::accesskit::Node| {
                let b = n.bounds()?;
                let name = n.label().or(n.value())?.to_owned();
                Some((name, Rect::from_min_max(pos2(b.x0 as f32, b.y0 as f32), pos2(b.x1 as f32, b.y1 as f32))))
            };
            self.named = t.nodes.iter().filter_map(|(_, n)| place(n)).collect();
        }
        self.events.extend(got);
        self.ime = out.platform_output.ime;
        for c in out.platform_output.commands {
            if let egui::OutputCommand::CopyText(t) = c {
                self.copied.push(t);
            }
        }
    }
    fn rest(&mut self) {
        for _ in 0..40 {
            self.frame(vec![]);
        }
    }
    fn key(&mut self, key: Key, modifiers: Modifiers) {
        let e = |pressed| egui::Event::Key { key, physical_key: None, pressed, repeat: false, modifiers };
        self.frame(vec![e(true)]);
        self.frame(vec![e(false)]);
    }
    fn plain(&mut self, key: Key) {
        self.key(key, Modifiers::NONE);
    }
    fn text(&mut self, t: &str) {
        for c in t.chars() {
            self.frame(vec![egui::Event::Text(c.to_string())]);
        }
    }
    fn button(&mut self, pos: Pos2, button: PointerButton, pressed: bool, modifiers: Modifiers) {
        self.frame(vec![
            egui::Event::PointerMoved(pos),
            egui::Event::PointerButton { pos, button, pressed, modifiers },
        ]);
    }
    fn click(&mut self, pos: Pos2, modifiers: Modifiers) {
        self.frame(vec![egui::Event::PointerMoved(pos)]);
        self.button(pos, PointerButton::Primary, true, modifiers);
        self.button(pos, PointerButton::Primary, false, modifiers);
    }
    fn right_click(&mut self, pos: Pos2) {
        self.frame(vec![egui::Event::PointerMoved(pos)]);
        self.button(pos, PointerButton::Secondary, true, Modifiers::NONE);
        self.button(pos, PointerButton::Secondary, false, Modifiers::NONE);
        self.frame(vec![]);
    }
    fn names(&mut self) -> Vec<String> {
        self.ctx.enable_accesskit();
        self.frame(vec![]);
        self.frame(vec![]);
        self.named.iter().map(|x| x.0.clone()).collect()
    }
    /// The middle of the control with this name.
    fn find(&mut self, name: &str) -> Pos2 {
        let names = self.names();
        let found = self.named.iter().find(|x| x.0 == name);
        found.unwrap_or_else(|| panic!("no {name:?} in {names:?}")).1.center()
    }
    fn press(&mut self, name: &str) {
        let at = self.find(name);
        self.click(at, Modifiers::NONE);
    }
    /// Where a place of the script is on the screen, in the middle of its line.
    fn at(&self, p: Pos) -> Pos2 {
        let g: &Geo = self.canvas.state.geo.as_ref().unwrap();
        let l = self.s.layout().place(self.s.paras(), p);
        pos2(g.x(f32::from(l.col)), g.row_y(l.page, l.row) + g.row / 2.0) - self.canvas.state.offset
    }
    fn lines(&self) -> Vec<(Element, &str)> {
        self.s.paras().iter().map(|p| (p.element, p.text.as_str())).collect()
    }
}

fn long(scenes: usize) -> Session {
    let mut p = Project::blank("long");
    p.paras.clear();
    for i in 0..scenes {
        p.paras.push(p_(&mut p.next_id, Element::SceneHeading, &format!("INT. LIGHTHOUSE ROOM {i} - NIGHT")));
        for _ in 0..4 {
            for (e, t) in [
                (
                    Element::Action,
                    "PAK MAN pours oil into an old lantern. His hands shake. The rain does not stop, and somewhere above them metal knocks against metal.",
                ),
                (Element::Character, "AINA"),
                (
                    Element::Dialogue,
                    "The office is sending people tomorrow morning. If she won't light, they close this place.",
                ),
                (Element::Character, "PAK MAN"),
                (Element::Parenthetical, "(without turning)"),
                (Element::Dialogue, "Not yet. She's just tired."),
            ] {
                p.paras.push(p_(&mut p.next_id, e, t));
            }
        }
    }
    Session::new(p)
}

fn p_(next: &mut u64, e: Element, t: &str) -> sa_model::Para {
    *next += 1;
    std::sync::Arc::new(sa_model::Paragraph::new(sa_model::Id(*next), e, t))
}

fn rewrite(s: &mut Session, para: usize, options: &[&str]) -> u64 {
    let p = s.paras()[para].clone();
    let options = options.iter().map(|o| o.to_string()).collect();
    let op =
        Op::Rewrite { para: p.id, seen: p.fingerprint(), seen_text: p.text.clone(), options, chosen: 0, element: None };
    let job = s.new_job();
    s.suggest(job, Feature::Rewrite, Brain::Claude, op, "Shorter.".into())
}

#[test]
fn a_scene_from_the_keyboard_alone() {
    use Element::*;
    let mut r = Rig::blank();
    r.text("int. lighthouse");
    r.plain(Key::Tab);
    r.text("ni");
    assert_eq!(r.canvas.completion(), Some("NIGHT"));
    r.plain(Key::Enter);
    r.plain(Key::Enter);
    r.text("Rain.");
    r.plain(Key::Tab);
    r.text("Aina");
    r.plain(Key::Enter);
    r.text("Hello");
    r.plain(Key::Enter);
    r.plain(Key::Tab);
    r.text("a");
    assert_eq!(r.canvas.completion(), Some("AINA"));
    r.plain(Key::Tab);
    assert_eq!(r.canvas.completion(), None);
    assert_eq!(r.s.para().text, "AINA");
    // Return goes on now that the name is in
    r.plain(Key::Enter);
    r.text("Bye");
    assert_eq!(
        r.lines(),
        [
            (SceneHeading, "int. lighthouse - NIGHT"),
            (Action, "Rain."),
            (Character, "Aina"),
            (Dialogue, "Hello"),
            (Character, "AINA"),
            (Dialogue, "Bye"),
        ]
    );
}

#[test]
fn autocomplete_shows_only_while_typing() {
    let mut r = Rig::new(Session::sample());
    let end = r.s.paras().len() - 1;
    r.s.place_cursor(Pos::new(end, 9), false);
    r.plain(Key::Enter);
    r.plain(Key::Escape);
    r.plain(Key::ArrowUp);
    r.key(Key::Num3, CMD);
    assert_eq!(r.canvas.completion(), None);
    let mut r = Rig::new(Session::sample());
    r.s.new_after(1, Element::Character);
    r.rest();
    r.text("P");
    assert_eq!(r.canvas.completion(), Some("PAK MAN"));
    r.plain(Key::ArrowDown);
    assert_eq!(r.canvas.completion(), Some("PAK MAN (O.S.)"));
    r.plain(Key::Escape);
    assert_eq!(r.canvas.completion(), None);
    r.plain(Key::Backspace);
    assert_eq!(r.s.para().text, "");
    r.text("P");
    assert!(r.canvas.completion().is_some(), "the next letter brings it back");
    r.plain(Key::ArrowLeft);
    assert_eq!(r.canvas.completion(), None, "moving closes it");
    r.plain(Key::ArrowRight);
    assert_eq!(r.canvas.completion(), None);
}

#[test]
fn the_element_menu() {
    let mut r = Rig::blank();
    r.plain(Key::Enter);
    assert_eq!(r.canvas.state.menu, Some(1), "opens on the line's own Element");
    r.text("5");
    assert_eq!((r.s.element(), r.s.para().text.as_str()), (Element::Dialogue, ""));
    r.plain(Key::Enter);
    r.plain(Key::ArrowDown);
    r.plain(Key::Enter);
    assert_eq!((r.s.element(), r.canvas.state.menu), (Element::Transition, None));
    r.plain(Key::Enter);
    r.plain(Key::Escape);
    assert_eq!((r.s.element(), r.canvas.state.menu), (Element::Transition, None));
    r.plain(Key::Enter);
    r.text("x9");
    assert_eq!((r.s.para().text.as_str(), r.canvas.state.menu), ("x9", None));
    r.canvas.open_element_menu();
    r.rest();
    assert_eq!(r.canvas.state.menu, Some(5));
    // a click on the third line
    let menu = r.at(r.s.cursor()) + vec2(20.0, 7.5 + 5.0 + 6.0 + 2.5 * 24.0);
    r.click(menu, Modifiers::NONE);
    assert_eq!((r.s.element(), r.canvas.state.menu), (Element::Character, None));
    r.text("y");
    assert_eq!(r.s.para().text, "x9y", "the page still has the keyboard");
}

#[test]
fn a_press_outside_closes_the_element_menu() {
    let mut r = Rig::blank();
    r.canvas.zoom = 0.5;
    let open = |r: &mut Rig| {
        r.canvas.open_element_menu();
        r.rest();
        assert_eq!(r.canvas.state.menu, Some(1));
    };
    open(&mut r);
    let desk = r.canvas.state.geo.as_ref().unwrap().size.y + 50.0;
    r.click(pos2(500.0, desk), Modifiers::NONE);
    assert_eq!((r.canvas.state.menu, r.s.element()), (None, Element::Action));
    // a press on a line of it is a choice
    open(&mut r);
    let line = r.find("Character");
    r.click(line, Modifiers::NONE);
    r.rest();
    assert_eq!((r.canvas.state.menu, r.s.element()), (None, Element::Character));
    r.canvas.open_element_menu();
    r.rest();
    assert!(r.canvas.state.menu.is_some());
    r.sheet = true;
    r.rest();
    assert_eq!(r.canvas.state.menu, None);
}

#[test]
fn deleting_and_moving_the_mac_way() {
    let alt = Modifiers::ALT;
    let mut r = Rig::blank();
    r.text("one two three four");
    r.key(Key::Backspace, alt);
    assert_eq!(r.s.para().text, "one two three ");
    r.key(Key::ArrowLeft, alt);
    r.key(Key::ArrowLeft, alt);
    r.key(Key::Delete, alt);
    assert_eq!(r.s.para().text, "one  three ");
    r.key(Key::Backspace, CMD);
    assert_eq!((r.s.para().text.as_str(), r.s.cursor().at), (" three ", 0));
    r.plain(Key::Delete);
    r.key(Key::ArrowRight, CMD | Modifiers::SHIFT);
    assert_eq!(r.s.selection(), Selection { anchor: Pos::new(0, 0), head: Pos::new(0, 6) });
    r.frame(vec![egui::Event::Copy]);
    r.key(Key::ArrowRight, Modifiers::NONE);
    r.frame(vec![egui::Event::Paste("X\"y".into())]);
    assert_eq!((r.s.para().text.as_str(), r.copied.as_slice()), ("three X\"y", &["three ".to_owned()][..]));
    r.key(Key::Z, CMD);
    r.key(Key::Z, CMD | Modifiers::SHIFT);
    assert_eq!(r.s.para().text, "three X\"y");
    r.key(Key::A, CMD);
    r.key(Key::B, CMD);
    assert!(r.s.style_is_on(Style::BOLD));
    r.frame(vec![egui::Event::Cut]);
    assert_eq!((r.s.para().text.as_str(), r.copied.len()), ("", 2));
}

#[test]
fn tab_never_leaves_the_page() {
    let mut r = Rig::blank();
    for _ in 0..5 {
        r.plain(Key::Tab);
    }
    r.text("a");
    assert_eq!(r.s.para().text.matches('a').count(), 1);
    // ⇧Tab on an empty line goes back through the Elements
    let mut r = Rig::blank();
    r.key(Key::Tab, Modifiers::SHIFT);
    assert_eq!(r.s.element(), Element::SceneHeading);
}

#[test]
fn composed_text_waits_outside_the_script() {
    let mut r = Rig::blank();
    r.text("caf");
    let preedit = |t: &str| egui::Event::Ime(ImeEvent::Preedit { text: t.into(), active_range_chars: None });
    r.frame(vec![preedit("´")]);
    assert_eq!((r.s.para().text.as_str(), r.canvas.state.preedit.as_str()), ("caf", "´"));
    let ime = r.ime.clone().expect("the input method is told where the cursor is");
    assert!((ime.cursor_rect.left() - r.at(Pos::new(0, 3)).x).abs() < 1.0);
    r.frame(vec![preedit(""), egui::Event::Ime(ImeEvent::Commit("é".into()))]);
    assert_eq!((r.s.para().text.as_str(), r.canvas.state.preedit.as_str()), ("café", ""));
    // the letter that was held down is taken back
    let back = ImeEvent::DeleteSurroundingBytes { before_bytes: 2, after_bytes: 0 };
    r.frame(vec![egui::Event::Ime(back), egui::Event::Ime(ImeEvent::Commit("è".into()))]);
    assert_eq!(r.s.para().text, "cafè");
}

#[test]
fn the_mouse_selects() {
    let mut r = Rig::new(Session::sample());
    let at = r.at(Pos::new(1, 6));
    r.click(at, Modifiers::NONE);
    assert_eq!(r.s.selection(), Selection::at(Pos::new(1, 6)));
    r.click(at, Modifiers::NONE);
    assert_eq!(r.s.selection(), Selection { anchor: Pos::new(1, 5), head: Pos::new(1, 12) }, "a word");
    r.click(at, Modifiers::NONE);
    assert_eq!((r.s.selection().start().at, r.s.selection().end().at), (0, r.s.paras()[1].text.len()));
    for _ in 0..40 {
        r.frame(vec![]);
    }
    r.click(at, Modifiers::NONE);
    r.click(r.at(Pos::new(2, 4)), Modifiers::SHIFT);
    assert_eq!(r.s.selection(), Selection { anchor: Pos::new(1, 6), head: Pos::new(2, 4) });
    r.rest();
    let (a, b) = (r.at(Pos::new(4, 3)), r.at(Pos::new(2, 5)));
    r.button(a, PointerButton::Primary, true, Modifiers::NONE);
    r.frame(vec![egui::Event::PointerMoved(b)]);
    r.button(b, PointerButton::Primary, false, Modifiers::NONE);
    assert_eq!(r.s.selection(), Selection { anchor: Pos::new(4, 3), head: Pos::new(2, 5) });
    assert!(r.events.is_empty());
}

#[test]
fn a_drag_past_the_edge_scrolls() {
    let mut r = Rig::new(long(10));
    let a = r.at(Pos::new(1, 3));
    r.button(a, PointerButton::Primary, true, Modifiers::NONE);
    for i in 0..120 {
        r.frame(vec![egui::Event::PointerMoved(pos2(a.x, 730.0 + (i % 2) as f32))]);
    }
    assert!(r.canvas.state.offset.y > 300.0, "{:?}", r.canvas.state.offset);
    assert_eq!(r.s.selection().anchor, Pos::new(1, 3));
    assert!(r.s.cursor().para > 20);
}

#[test]
fn a_click_on_a_note_opens_it() {
    let mut r = Rig::new(Session::sample());
    let id = r.s.notes()[0].id;
    r.click(r.at(Pos::new(1, 56)) + vec2(3.0, 0.0), Modifiers::NONE);
    assert!(matches!(r.events[..], [Event::OpenNote(x)] if x == id));
    r.events.clear();
    r.click(r.at(Pos::new(1, 20)), Modifiers::NONE);
    assert!(r.events.is_empty());
    r.canvas.command(crate::Command::AddNote, &mut r.s, &r.ctx.clone());
    r.rest();
    assert!(matches!(r.events[..], [Event::OpenNote(_)]) && r.s.notes().len() == 3);
}

#[test]
fn a_suggestion_is_accepted_or_rejected_at_the_cursor() {
    let mut s = Session::sample();
    let old = s.paras()[7].text.clone();
    rewrite(&mut s, 7, &["Not yet. She's only tired.", "No."]);
    s.place_cursor(Pos::new(8, 0), false);
    let pages = s.layout().clone();
    let mut r = Rig::new(s);
    assert_eq!(*r.s.layout(), pages, "room on the screen only");
    assert_eq!(r.s.paras()[7].text, old);
    r.key(Key::Enter, CMD);
    assert_eq!((r.s.paras()[7].text.as_str(), r.s.suggestions().len()), ("Not yet. She's only tired.", 0));
    r.key(Key::Z, CMD);
    assert_eq!(r.s.paras()[7].text, old);
    rewrite(&mut r.s, 7, &["No."]);
    r.s.place_cursor(Pos::new(8, 4), false);
    r.rest();
    r.key(Key::Backspace, CMD);
    assert_eq!((r.s.suggestions().len(), r.s.paras()[8].text.starts_with("AINA puts")), (0, true));
    // with none left the keys are the usual ones
    r.key(Key::Backspace, CMD);
    assert!(r.s.paras()[8].text.starts_with(" puts"));
}

fn insert(s: &mut Session, after: usize, e: Element, t: &str) -> u64 {
    let p = s.paras()[after].clone();
    let op = Op::Insert { after: p.id, seen: p.fingerprint(), paras: vec![(e, t.into())] };
    let job = s.new_job();
    s.suggest(job, Feature::Rewrite, Brain::ChatGpt, op, "Goes on.".into())
}

#[test]
fn new_wording_comes_before_new_paragraphs() {
    let mut s = Session::sample();
    let more = insert(&mut s, 7, Element::Action, "The lamp flickers.");
    let other = rewrite(&mut s, 7, &["No."]);
    s.place_cursor(Pos::new(8, 0), false);
    let mut r = Rig::new(s);
    let order = |r: &Rig| r.canvas.state.extras.list.iter().map(|e| e.id).collect::<Vec<_>>();
    assert_eq!(order(&r), [other, more], "right under the old text");
    let struck: Vec<_> = r.canvas.state.extras.struck(7).map(|x| (x.start, x.end)).collect();
    assert_eq!(struck, [(0, r.s.paras()[7].text.len())]);
    assert_eq!(r.canvas.active_suggestion(&r.s), Some(other), "the upper one has the keys");
    r.key(Key::Backspace, CMD);
    assert_eq!((order(&r), r.canvas.active_suggestion(&r.s)), (vec![more], Some(more)));
    r.key(Key::Enter, CMD);
    assert_eq!(r.lines()[8], (Element::Action, "The lamp flickers."));
}

#[test]
fn marks_stop_at_the_last_letter_of_a_line() {
    let s = Session::sample();
    let p = &s.paras()[1];
    let (m, _) = p.notes().next().expect("a note on the lantern");
    let lines: Vec<_> = s.layout().pages[0].lines.iter().filter(|l| l.para == 1).collect();
    assert_eq!(&p.text[m.start..lines[0].end], "an old ");
    let wide = |l| crate::page::noted(p, l, m).map(|(a, b)| b - a);
    assert_eq!((wide(lines[0]), wide(lines[1])), (Some(6.0), Some(7.0)));
    // and an underline that goes on in the next line
    let mut r = Rig::new(s);
    r.s.select(Selection { anchor: Pos::new(1, 0), head: Pos::new(1, r.s.paras()[1].text.len()) });
    r.s.toggle_style(Style::UNDERLINE);
    r.rest();
    let kept = r.canvas.state.text.letters();
    let first = kept.iter().find(|x| x.0.id == r.s.paras()[1].id && x.1 == 0).expect("its first line");
    assert_eq!(first.3.len(), first.0.text[..first.2].trim_end().len());
}

#[test]
fn a_suggestion_out_of_view_is_not_decided_on() {
    let mut s = long(10);
    let old = s.paras()[2].text.clone();
    rewrite(&mut s, 2, &["ZUL"]);
    let far = s.paras().len() - 1;
    s.place_cursor(Pos::new(far, 3), false);
    let mut r = Rig::new(s);
    r.key(Key::Backspace, CMD);
    assert_eq!(r.s.suggestions().len(), 1);
    assert_eq!(r.s.cursor(), Pos::new(far, 0));
    r.key(Key::Enter, CMD);
    r.rest();
    assert_eq!((r.s.cursor().para, r.s.paras()[2].text.as_str()), (2, old.as_str()), "it is shown first");
    r.key(Key::Enter, CMD);
    assert_eq!(r.s.paras()[2].text, "ZUL");
    assert!(!r.canvas.next_suggestion(&mut r.s, true));
}

#[test]
fn the_keys_that_go_to_a_suggestion_show_all_of_it() {
    let mut s = long(10);
    let far: Vec<usize> = (0..s.paras().len()).filter(|i| s.paras()[*i].text.starts_with("Not yet")).collect();
    for i in [far[5], far[20]] {
        rewrite(&mut s, i, &["Not yet. She's only very tired, and so am I, and so is the sea."]);
    }
    s.place_cursor(Pos::new(0, 0), false);
    let mut r = Rig::new(s);
    let whole = |r: &Rig, i: usize| {
        let (st, slot) = (&r.canvas.state, &r.canvas.state.extras.list[i].slot);
        let top = st.geo.as_ref().unwrap().slot_y(i) - st.offset.y;
        assert!(top > 0.0 && top + slot.h < st.view.y, "{i}: {top} and {} high in {}", slot.h, st.view.y);
    };
    let alt = Modifiers { alt: true, ..CMD };
    for (key, i) in [(Key::ArrowDown, 0), (Key::ArrowDown, 1), (Key::ArrowUp, 0)] {
        r.key(key, alt);
        r.rest();
        assert_eq!(r.s.cursor().para, far[[5, 20][i]]);
        whole(&r, i);
    }
    // ⌘Return with the nearest one out of view goes there the same way
    let end = r.s.paras().len() - 1;
    r.s.place_cursor(Pos::new(end, 0), false);
    r.rest();
    r.key(Key::Enter, CMD);
    r.rest();
    assert_eq!(r.s.suggestions().len(), 2);
    whole(&r, 1);
}

#[test]
fn the_suggestion_keys_do_what_the_buttons_in_view_say() {
    let mut s = long(10);
    let here = (0..s.paras().len()).filter(|i| s.paras()[*i].text.starts_with("Not yet")).nth(5).unwrap();
    rewrite(&mut s, here, &["No."]);
    s.place_cursor(Pos::new(here + 3, 4), false);
    let mut r = Rig::new(s);
    let to = |r: &mut Rig, y: f32| {
        let st = &mut r.canvas.state;
        st.pull = st.geo.as_ref().unwrap().slot_y(0) - st.offset.y - y;
        r.rest();
    };
    // only its reason is left at the top: ⌘⌫ is the delete key
    let high = r.canvas.state.extras.list[0].slot.h;
    to(&mut r, 32.0 - high);
    let before = r.s.paras()[here + 3].text.clone();
    r.key(Key::Backspace, CMD);
    assert_eq!((r.s.suggestions().len(), r.s.paras()[here + 3].text.as_str()), (1, &before[4..]));
    // its buttons are under the window's edge: ⌘Return shows them, then accepts
    let old = r.s.paras()[here].text.clone();
    to(&mut r, 670.0);
    r.key(Key::Enter, CMD);
    r.rest();
    assert_eq!(r.s.paras()[here].text, old);
    r.key(Key::Enter, CMD);
    assert_eq!(r.s.paras()[here].text, "No.");
}

#[test]
fn a_comparison_opens_in_view() {
    let mut s = long(10);
    let here = (0..s.paras().len()).filter(|i| s.paras()[*i].text.starts_with("Not yet")).nth(5).unwrap();
    rewrite(&mut s, here, &["No."]);
    s.place_cursor(Pos::new(here, 0), false);
    s.insert_text("X");
    let mut r = Rig::new(s);
    let slot = |r: &Rig| {
        let st = &r.canvas.state;
        (st.geo.as_ref().unwrap().slot_y(0) - st.offset.y, st.extras.list[0].slot.h)
    };
    r.canvas.state.pull = slot(&r).0 - 620.0;
    r.rest();
    let closed = slot(&r).1;
    r.key(Key::Enter, CMD);
    r.rest();
    let (top, high) = slot(&r);
    assert!(high > closed + 50.0 && top > 0.0 && top + high < 700.0, "{top}, {high} high");
    // opened from further down the script, it grows away from its buttons
    r.key(Key::Enter, CMD);
    r.s.place_cursor(Pos::new(here + 2, 0), false);
    r.rest();
    let (top, _) = slot(&r);
    r.key(Key::Enter, CMD);
    r.rest();
    assert_eq!(slot(&r), (top, high));
}

#[test]
fn a_suggestion_higher_than_the_window_can_be_accepted() {
    for focus_mode in [false, true] {
        let mut s = long(10);
        let p = s.paras()[60].clone();
        let paras = (0..60).map(|i| (Element::Action, format!("The sea, line {i}."))).collect();
        let job = s.new_job();
        let op = Op::Insert { after: p.id, seen: p.fingerprint(), paras };
        s.suggest(job, Feature::Continue, Brain::Claude, op, "Goes on.".into());
        s.place_cursor(Pos::new(100, 0), false);
        let n = s.paras().len();
        let mut r = Rig::new(s);
        r.canvas.focus_mode = focus_mode;
        r.rest();
        r.key(Key::Enter, CMD);
        r.rest();
        assert_eq!((r.s.cursor().para, r.s.paras().len()), (60, n), "it is shown first");
        r.key(Key::Enter, CMD);
        assert_eq!(r.s.paras().len(), n + 60);
    }
}

#[test]
fn an_outdated_suggestion_cannot_be_accepted() {
    let mut s = Session::sample();
    rewrite(&mut s, 7, &["No."]);
    s.place_cursor(Pos::new(7, 0), false);
    let mut r = Rig::new(s);
    r.text("X");
    r.key(Key::Enter, CMD);
    assert!(r.s.paras()[7].text.starts_with("XNot"));
    assert_eq!((r.canvas.state.compare, r.s.suggestions().len()), (Some(r.s.suggestions()[0].id), 1));
}

#[test]
fn the_buttons_of_a_suggestion() {
    let mut s = Session::sample();
    let old = s.paras()[7].text.clone();
    rewrite(&mut s, 7, &["One.", "Two.", "Three."]);
    s.place_cursor(Pos::new(7, 0), false);
    let mut r = Rig::new(s);
    r.press("Next option");
    assert!(r.names().contains(&"2/3".to_owned()));
    r.press("Previous option");
    r.press("Previous option");
    assert!(r.names().contains(&"Claude suggests: Three.".to_owned()));
    assert_eq!(r.s.paras()[7].text, old, "looking changes nothing");
    r.press("Accept  ⌘⏎");
    assert_eq!((r.s.paras()[7].text.as_str(), r.s.suggestions().len()), ("Three.", 0));
    r.text("x");
    assert!(r.s.para().text.contains('x'), "the page still has the keyboard");

    // each button belongs to its own suggestion, wherever the cursor is
    let (far, near) = (rewrite(&mut r.s, 4, &["A."]), rewrite(&mut r.s, 8, &["B."]));
    r.s.place_cursor(Pos::new(8, 0), false);
    r.rest();
    assert_eq!(r.canvas.active_suggestion(&r.s), Some(near));
    r.press("Reject");
    assert_eq!(r.s.suggestions().iter().map(|x| x.id).collect::<Vec<_>>(), [near]);
    assert!(far != near && r.s.paras()[4].text.starts_with("Pak Man"));
}

#[test]
fn a_suggestion_that_comes_or_goes_does_not_move_the_writers_line() {
    let mut r = Rig::new(long(10));
    r.s.place_cursor(Pos::new(60, 2), false);
    r.rest();
    let y = r.at(r.s.cursor()).y;
    let near = rewrite(&mut r.s, 58, &["No."]);
    rewrite(&mut r.s, 10, &["Far above."]);
    rewrite(&mut r.s, 62, &["Under it."]);
    r.rest();
    assert!((r.at(r.s.cursor()).y - y).abs() < 1.0, "came: {} was {y}", r.at(r.s.cursor()).y);
    r.s.reject(near);
    r.rest();
    assert!((r.at(r.s.cursor()).y - y).abs() < 1.0, "went: {} was {y}", r.at(r.s.cursor()).y);
    // the same for what is being read far from the cursor
    r.canvas.state.pull = 2500.0;
    r.rest();
    let g = r.canvas.state.geo.as_ref().unwrap();
    let (page, row) = g.at(r.canvas.state.offset.y + 300.0);
    let read = r.s.layout().hit(r.s.paras(), page, row, 0.0);
    let y = r.at(read).y;
    rewrite(&mut r.s, 58, &["Yes."]);
    r.rest();
    assert!((r.at(read).y - y).abs() < 1.0, "read: {} was {y}", r.at(read).y);
}

#[test]
fn a_button_stays_under_the_pointer() {
    let mut s = Session::sample();
    rewrite(
        &mut s,
        7,
        &["One.", "Every night I climb, and every night there is one more step than the night before.", "Three."],
    );
    s.place_cursor(Pos::new(8, 4), false);
    let mut r = Rig::new(s);
    let at = r.find("Next option");
    for _ in 0..3 {
        r.press("Next option");
        assert_eq!(r.find("Next option"), at);
    }
    // the cursor's line is under it, but the writer looks at what was clicked
    r.s.place_cursor(Pos::new(7, 0), false);
    r.text("X");
    r.s.place_cursor(Pos::new(8, 4), false);
    r.rest();
    let at = r.find("Compare  ⌘⏎");
    r.press("Compare  ⌘⏎");
    r.rest();
    assert_eq!(r.find("Compare  ⌘⏎"), at);
}

#[test]
fn an_outdated_suggestion_is_compared_copied_and_rejected() {
    let mut s = Session::sample();
    rewrite(&mut s, 7, &["She sleeps."]);
    s.place_cursor(Pos::new(7, 0), false);
    let mut r = Rig::new(s);
    r.text("X");
    let has = |r: &mut Rig, t: &str| r.names().iter().any(|n| n == t);
    assert!(!has(&mut r, "Accept  ⌘⏎") && !has(&mut r, "She sleeps."));
    r.press("Compare  ⌘⏎");
    assert!(has(&mut r, "She sleeps.") && has(&mut r, "Not yet. She's just tired."));
    r.press("Copy suggestion");
    assert_eq!(r.copied, ["She sleeps."]);
    r.press("Reject  ⌘⌫");
    assert_eq!((r.s.suggestions().len(), r.s.paras()[7].text.as_str()), (0, "XNot yet. She's just tired."));
}

#[test]
fn the_right_click_menu() {
    let mut r = Rig::new(Session::sample());
    let sel = Selection { anchor: Pos::new(2, 5), head: Pos::new(2, 12) };
    r.s.select(sel);
    r.rest();
    r.right_click(r.at(Pos::new(2, 8)));
    assert_eq!(r.s.selection(), sel, "a right click on the selection keeps it");
    r.press("Add Note");
    r.rest();
    let id = r.s.paras()[2].notes().find(|(m, _)| (m.start, m.end) == (5, 12)).expect("a note on the words").0.id;
    assert!(matches!(r.events[..], [Event::OpenNote(x)] if x == id));

    r.right_click(r.at(Pos::new(8, 3)));
    assert_eq!(r.s.selection(), Selection::at(Pos::new(8, 3)));
    r.press("Shot");
    assert_eq!(r.s.element(), Element::Shot);
    r.text("x");
    assert_eq!(&r.s.para().text[..5], "AINxA", "the page has the keyboard again");
    r.right_click(r.at(Pos::new(8, 3)));
    r.press("Continue from here");
    assert!(matches!(r.events.last(), Some(Event::Ask(Feature::Continue))));

    // a private script is never offered to an AI
    let ai = ["Rewrite", "Continue from here", "Ask about this"];
    r.right_click(r.at(Pos::new(8, 3)));
    let names = r.names();
    assert!(ai.iter().all(|n| names.iter().any(|x| x == n)), "{names:?}");
    r.plain(Key::Escape);
    r.s.edit_side("Private", |x| x.settings.private = true);
    r.right_click(r.at(Pos::new(8, 3)));
    let names = r.names();
    assert!(names.contains(&"Paste".to_owned()) && !ai.iter().any(|n| names.iter().any(|x| x == n)), "{names:?}");
}

#[test]
fn a_sheet_over_the_page_has_the_keyboard() {
    let mut r = Rig::blank();
    r.text("a");
    r.sheet = true;
    r.rest();
    r.text("b");
    r.plain(Key::Enter);
    r.key(Key::Num1, CMD);
    assert_eq!(r.lines(), [(Element::Action, "a")]);
    r.sheet = false;
    r.rest();
    r.text("c");
    assert_eq!(r.lines(), [(Element::Action, "ac")], "and gives it back");
}

#[test]
fn whole_letters_and_a_very_long_paragraph() {
    let mut r = Rig::blank();
    // a family of three characters, and an x with an accent that no single letter has
    for t in ["a", "👩\u{200d}👧", "é", "x\u{301}", "b"] {
        r.frame(vec![egui::Event::Text(t.into())]);
    }
    let steps: Vec<usize> = (0..5)
        .map(|_| {
            r.plain(Key::ArrowLeft);
            r.s.cursor().at
        })
        .collect();
    assert_eq!(steps, [17, 14, 12, 1, 0]);
    r.plain(Key::Delete);
    r.plain(Key::Delete);
    assert_eq!(r.s.para().text, "éx\u{301}b");

    for t in ["word ".repeat(8000), "x".repeat(9000)] {
        r.key(Key::A, CMD);
        r.frame(vec![egui::Event::Paste(t.clone())]);
        r.rest();
        r.text("z");
        let y = r.at(r.s.cursor()).y;
        assert!(r.s.layout().pages.len() > 2 && (10.0..690.0).contains(&y), "the end is in view: {y}");
        let middle = Pos::new(0, t.len() / 2);
        r.s.place_cursor(middle, false);
        r.rest();
        r.click(r.at(middle), Modifiers::NONE);
        assert_eq!(r.s.cursor(), middle);
    }
}

#[test]
fn the_page_sleeps_between_blinks() {
    let mut r = Rig::new(Session::sample());
    let sleeps: Vec<f32> = (0..70)
        .map(|_| {
            r.frame(vec![]);
            r.sleep.as_secs_f32()
        })
        .collect();
    let (least, most) = sleeps.iter().fold((9.0_f32, 0.0_f32), |(a, b), x| (a.min(*x), b.max(*x)));
    assert!(least > 0.0 && (0.4..0.6).contains(&most), "{least} to {most}");
}

#[test]
fn a_pinch_keeps_the_place_under_the_pointer() {
    let mut r = Rig::new(long(10));
    r.s.place_cursor(Pos::new(60, 2), false);
    r.rest();
    let p = pos2(480.0, 200.0);
    let under = |r: &Rig| {
        let g = r.canvas.state.geo.as_ref().unwrap();
        let at = r.canvas.state.offset + p.to_vec2();
        let (page, row) = g.at(at.y);
        (page, row, g.col(at.x))
    };
    r.frame(vec![egui::Event::PointerMoved(p)]);
    r.frame(vec![egui::Event::Zoom(2.0)]);
    assert_eq!(r.canvas.zoom, 2.0);
    let was = under(&r);
    for by in [1.25, 0.9] {
        r.frame(vec![egui::Event::Zoom(by)]);
        r.rest();
        let now = under(&r);
        assert!(now.0 == was.0 && (now.1 - was.1).abs() < 0.1 && (now.2 - was.2).abs() < 0.2, "{was:?} {now:?}");
    }
    for (by, end) in [(1.5, 3.0), (0.5, 0.5)] {
        for _ in 0..8 {
            r.frame(vec![egui::Event::Zoom(by)]);
        }
        assert_eq!(r.canvas.zoom, end);
    }
}

#[test]
fn the_view_follows_the_cursor() {
    let mut r = Rig::new(long(10));
    let end = r.s.paras().len() - 1;
    for focus in [false, true] {
        r.canvas.focus_mode = focus;
        for p in [Pos::new(end, 3), Pos::new(0, 0), Pos::new(60, 2)] {
            r.s.place_cursor(p, false);
            r.rest();
            let y = r.at(p).y;
            assert!((10.0..690.0).contains(&y), "{p:?} at {y}");
            assert!(!focus || (y - 315.0).abs() < 2.0, "in the middle: {y}");
        }
    }
    // the writer's own scrolling is left alone
    let was = r.canvas.state.offset.y;
    r.frame(vec![egui::Event::PointerMoved(pos2(500.0, 300.0))]);
    let delta = vec2(0.0, -400.0);
    let (phase, source) = (egui::TouchPhase::Move, egui::MouseWheelSource::Unknown);
    let unit = egui::MouseWheelUnit::Point;
    r.frame(vec![egui::Event::MouseWheel { unit, delta, phase, source, modifiers: Modifiers::NONE }]);
    r.rest();
    assert!(r.canvas.state.offset.y > was + 300.0);
}

#[test]
fn a_zoom_keeps_the_cursor_in_place() {
    let mut r = Rig::new(long(10));
    r.s.place_cursor(Pos::new(60, 2), false);
    r.rest();
    let y = r.at(r.s.cursor()).y;
    for z in [2.0, 0.6, 1.0] {
        r.canvas.zoom = z;
        r.rest();
        assert!((r.at(r.s.cursor()).y - y).abs() < 12.0, "zoom {z}: {} was {y}", r.at(r.s.cursor()).y);
    }
}

#[test]
fn a_read_only_script_does_not_change() {
    let bundle = sa_file::Bundle::new(Session::sample().project().clone());
    let opened = sa_file::Opened { bundle, stamp: None, read_only: true, repaired: Vec::new() };
    let mut r = Rig::new(Session::from_file(opened, None));
    r.s.place_cursor(Pos::new(0, 3), true);
    r.rest();
    let was = r.lines().into_iter().map(|(e, t)| (e, t.to_owned())).collect::<Vec<_>>();
    r.text("x");
    r.plain(Key::Enter);
    r.plain(Key::Tab);
    r.plain(Key::Backspace);
    r.key(Key::Num4, CMD);
    r.frame(vec![egui::Event::Ime(ImeEvent::Commit("é".into()))]);
    r.frame(vec![egui::Event::Cut]);
    r.frame(vec![egui::Event::Paste("y".into())]);
    r.canvas.command(crate::Command::AddNote, &mut r.s, &r.ctx.clone());
    r.rest();
    assert_eq!(r.lines().into_iter().map(|(e, t)| (e, t.to_owned())).collect::<Vec<_>>(), was);
    assert_eq!((r.copied.as_slice(), r.s.notes().len()), (&["INT".to_owned()][..], 2));
}

#[test]
fn letters_stay_on_the_grid() {
    let ctx = Rig::blank().ctx;
    ctx.set_pixels_per_point(2.0);
    for zoom in [0.5_f32, 0.7, 1.0, 1.1, 1.37, 2.0, 3.0] {
        let size = 15.0 * zoom;
        let mut out = ctx.run_ui(RawInput::default(), |ui| {
            let ppp = ui.ctx().pixels_per_point();
            // the Greek letter and the arrow come from another font, the last e has an accent of its own
            for t in [
                "AVA Te fi “café”… Ω→ To. e\u{301}x end",
                "The office is sending people tomorrow. If she won't light, stop",
            ] {
                let bold = |i| if i < 6 { Style::BOLD } else { Style::NONE };
                let spots = text::spots(&text::pieces(ui, t, size, bold), size * 0.6);
                let count = t.chars().count();
                for (back, want) in t.chars().rev().enumerate().take(3) {
                    let (c, x) = spots[spots.len() - 1 - back];
                    let grid = (count - 1 - back) as f32 * size * 0.6;
                    // a letter's place is given in whole pixels, its picture holds the rest
                    assert!(c == want && (x - grid).abs() < 1.05 / ppp, "{c} at {x}, grid {grid}, zoom {zoom}");
                }
            }
        });
        out.textures_delta.clear();
    }
}

/// egui throws the picture of all letters away when it is full: lines kept from before would show other letters.
#[test]
fn kept_lines_follow_the_letters_to_a_new_atlas() {
    let mut s = Session::sample();
    rewrite(&mut s, 7, &["No."]);
    let mut r = Rig::new(s);
    let generation = |r: &Rig| r.ctx.fonts_mut(|f| f.atlas_generation());
    let before = generation(&r);
    let mut fonts = r.ctx.fonts(|f| f.definitions().clone());
    fonts.families.insert(egui::FontFamily::Name("another".into()), vec!["script-bold".into()]);
    r.ctx.set_fonts(fonts);
    // something else is drawn first, so that the letters get other places
    r.frame(vec![]);
    let ctx = r.ctx.clone();
    ctx.fonts_mut(|f| f.layout_no_wrap("ZYXWVU".into(), sa_kit::script(40.0), egui::Color32::RED));
    r.rest();
    assert_ne!(generation(&r), before);
    let kept = r.canvas.state.text.letters();
    assert!(kept.len() > 20);
    let mut out = ctx.run_ui(RawInput::default(), |ui| {
        for (p, start, end, letters) in &kept {
            let bold = if p.element == Element::SceneHeading { Style::BOLD } else { Style::NONE };
            let fresh = text::pieces(ui, &p.shown()[*start..*end], 15.0, |_| bold);
            assert_eq!(*letters, text::letters(&fresh), "{}", p.text);
        }
    });
    out.textures_delta.clear();
}

#[test]
fn a_changed_paragraph_is_laid_out_again() {
    let mut r = Rig::new(Session::sample());
    let id = r.s.scenes()[0].id;
    r.s.edit_scene(id, |i| i.color = PaperColor::Blue);
    r.s.place_cursor(Pos::new(4, 0), false);
    r.text("Z");
    r.canvas.command(crate::Command::Undo, &mut r.s, &r.ctx.clone());
    r.rest();
    assert_eq!(r.s.paras()[4].text, "Pak Man, is the big lamp dead?");
}

/// `cargo test --release -p sa-canvas -- --ignored --nocapture speed`
#[test]
#[ignore = "measures"]
fn speed() {
    let s = long(130);
    let pages = s.layout().pages.len();
    let mut r = Rig::new(s);
    r.whole = true;
    let n = r.s.paras().len();
    let letters = |r: &Rig| r.s.paras().iter().map(|p| p.text.len()).sum::<usize>();
    let report = |what: &str, r: &mut Rig, step: &mut dyn FnMut(&mut Rig, usize) -> Vec<egui::Event>| {
        let mut t: Vec<f64> = (0..300)
            .map(|i| {
                let e = step(r, i);
                let at = std::time::Instant::now();
                r.frame(e);
                at.elapsed().as_secs_f64() * 1000.0
            })
            .collect();
        t.sort_by(f64::total_cmp);
        println!(
            "{pages} pages, {n} paragraphs, {what}: half {:.2} ms, 95% {:.2} ms, worst {:.2} ms",
            t[150], t[285], t[299]
        );
        assert!(r.drawn > 0 && r.canvas.state.text.letters().len() > 20, "the page was drawn");
    };
    r.s.place_cursor(Pos::new(n / 2, 0), false);
    r.rest();
    report("resting", &mut r, &mut |_, _| vec![]);
    let before = letters(&r);
    report("typing in the middle", &mut r, &mut |_, i| {
        vec![egui::Event::Text(if i % 6 == 5 { " " } else { "a" }.into())]
    });
    assert_eq!(letters(&r), before + 300, "every letter arrived");
    // Voice or Translate over a whole script leaves one at every speech
    let speech = |p: &sa_model::Para| p.element == Element::Dialogue && p.text.starts_with("Not yet");
    let speeches: Vec<usize> = (0..n).filter(|i| speech(&r.s.paras()[*i])).take(300).collect();
    let mut many = Rig::new(Session::new(r.s.project().clone()));
    many.whole = true;
    for i in &speeches {
        rewrite(&mut many.s, *i, &["Not yet. She's only very tired.", "No."]);
    }
    assert_eq!(many.s.suggestions().len(), 300);
    many.s.place_cursor(Pos::new(n / 4, 0), false);
    many.rest();
    report("resting, 300 suggestions", &mut many, &mut |_, _| vec![]);
    report("typing, 300 suggestions", &mut many, &mut |_, i| {
        vec![egui::Event::Text(if i % 6 == 5 { " " } else { "a" }.into())]
    });
    r.s.place_cursor(Pos::new(1, 3), false);
    r.rest();
    report("typing on page 1", &mut r, &mut |_, i| vec![egui::Event::Text(if i % 6 == 5 { " " } else { "a" }.into())]);
    r.s.new_after(1, Element::Character);
    r.rest();
    report("a name with Autocomplete", &mut r, &mut |r, i| {
        if i % 2 == 0 {
            vec![egui::Event::Text("P".into())]
        } else {
            r.s.backspace(sa_session::Unit::Letter);
            vec![]
        }
    });
    r.canvas.zoom = 0.5;
    r.rest();
    report("scrolling, zoom 0.5", &mut r, &mut |r, i| {
        r.canvas.state.pull = if i < 150 { 90.0 } else { -60.0 };
        vec![]
    });
}
