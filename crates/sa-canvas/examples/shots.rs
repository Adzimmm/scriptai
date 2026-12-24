//! `cargo run -p sa-canvas --example shots [name…]`: pictures of the page in target/shots/sa-canvas.

use egui::{Event, ImeEvent, Key, Modifiers, PointerButton, Pos2, pos2, vec2};
use sa_ai::{Brain, Feature};
use sa_canvas::Canvas;
use sa_kit::shot::{Do, Shot};
use sa_model::{Element, Paper, PaperColor, Pos, Selection, Style, Template};
use sa_session::{Op, Session};

const CMD: Modifiers = Modifiers { mac_cmd: true, command: true, alt: false, ctrl: false, shift: false };

fn wanted(name: &str) -> bool {
    let only: Vec<String> = std::env::args().skip(1).collect();
    only.is_empty() || only.iter().any(|o| name.starts_with(o.as_str()))
}

fn shot(name: &str, size: (f32, f32), dark: bool, zoom: f32, focus_mode: bool, mut s: Session, steps: Vec<Do>) {
    if !wanted(name) {
        return;
    }
    let mut c = Canvas { zoom, focus_mode, ..Default::default() };
    c.reveal();
    let mut shot = Shot::new(size.0, size.1).dark(dark);
    for d in steps {
        shot = shot.then(d);
    }
    shot.run(format!("target/shots/sa-canvas/{name}.png"), move |ui| {
        ui.painter().rect_filled(ui.max_rect(), 0.0, sa_kit::pal(ui).desk);
        c.show(ui, &mut s);
    });
}

/// For what `Shot` has no step for: a right click, an input method. One list of events a frame.
fn raw(name: &str, dark: bool, mut s: Session, frames: Vec<Vec<Event>>) {
    if !wanted(name) {
        return;
    }
    let mut c = Canvas::default();
    c.reveal();
    let builder = egui_kittest::Harness::builder().with_size(vec2(1280.0, 800.0)).with_pixels_per_point(2.0);
    let mut h = builder.allow_missing_glyphs().wgpu().build_ui(move |ui| {
        sa_kit::setup(ui.ctx(), dark);
        ui.painter().rect_filled(ui.max_rect(), 0.0, sa_kit::pal(ui).desk);
        c.show(ui, &mut s);
    });
    h.run_steps(3);
    // the app finds letters Courier lacks in the system's fonts; here one of them stands in
    if let Ok(bytes) = std::fs::read("/System/Library/Fonts/Hiragino Sans GB.ttc") {
        use egui::epaint::text::{FontInsert, FontPriority, InsertFontFamily};
        let family = egui::FontFamily::Name("script".into());
        let last = InsertFontFamily { family, priority: FontPriority::Lowest };
        h.ctx.add_font(FontInsert::new("system", egui::FontData::from_owned(bytes), vec![last]));
    }
    h.run_steps(3);
    for f in frames {
        h.input_mut().events.extend(f);
        h.step();
    }
    h.run_steps(12);
    h.render().expect("draw the page").save(format!("target/shots/sa-canvas/{name}.png")).expect("write the picture");
}

fn right_click(pos: Pos2) -> Vec<Vec<Event>> {
    let button = PointerButton::Secondary;
    let press = |pressed| Event::PointerButton { pos, button, pressed, modifiers: Modifiers::NONE };
    vec![vec![Event::PointerMoved(pos)], vec![press(true)], vec![press(false)]]
}

fn at(mut s: Session, para: usize, at: usize) -> Session {
    s.place_cursor(Pos::new(para, at), false);
    s
}

fn suggest(s: &mut Session, op: Op, reason: &str) {
    let job = s.new_job();
    s.suggest(job, Feature::Rewrite, Brain::Claude, op, reason.into());
}

fn rewrite(s: &mut Session, para: usize, options: &[&str], reason: &str) {
    let p = s.paras()[para].clone();
    let op = Op::Rewrite {
        para: p.id,
        seen: p.fingerprint(),
        seen_text: p.text.clone(),
        options: options.iter().map(|o| o.to_string()).collect(),
        chosen: 0,
        element: None,
    };
    suggest(s, op, reason);
}

fn insert(s: &mut Session, after: usize, e: Element, text: &str) {
    let p = s.paras()[after].clone();
    suggest(s, Op::Insert { after: p.id, seen: p.fingerprint(), paras: vec![(e, text.into())] }, "a sign of trouble.");
}

fn suggested() -> Session {
    let mut s = at(Session::sample(), 10, 5);
    rewrite(
        &mut s,
        10,
        &[
            "They're here at eight tomorrow. The lamp dies, this place dies.",
            "They come in the morning.",
            "Unless she lights.",
        ],
        "shorter, and the exact time adds pressure. \"Dies\" is repeated so the lamp and the place share one fate.",
    );
    rewrite(&mut s, 7, &["Not yet. She's only very tired."], "softer.");
    let p = s.paras()[11].clone();
    let paras = vec![
        (
            Element::Action,
            "AINA takes the can from his hand and sets it upright. Neither of them looks at the puddle.".into(),
        ),
        (Element::Character, "Aina".into()),
        (Element::Dialogue, "Then let me look at her.".into()),
    ];
    suggest(&mut s, Op::Insert { after: p.id, seen: p.fingerprint(), paras }, "gives AINA the next move.");
    s
}

fn main() {
    let big = (1280.0, 800.0);
    let none = Vec::new;
    let sample = || at(Session::sample(), 11, 46);
    shot("sample-light", big, false, 1.0, false, at(Session::sample(), 8, 20), none());
    shot("sample-dark", big, true, 1.0, false, at(Session::sample(), 8, 20), none());
    shot("zoom-07", big, false, 0.7, false, sample(), none());
    shot("zoom-2", big, false, 2.0, false, sample(), none());
    let mut s = Session::sample();
    s.select(Selection { anchor: Pos::new(2, 12), head: Pos::new(8, 30) });
    shot("selection", big, false, 1.0, false, s, none());
    let mut s = Session::sample();
    s.select(Selection { anchor: Pos::new(2, 12), head: Pos::new(8, 30) });
    shot("selection-dark", big, true, 1.0, false, s, none());

    let name = || {
        let mut s = Session::sample();
        s.new_after(11, Element::Character);
        s
    };
    shot("autocomplete", big, false, 1.0, false, name(), vec![Do::Text("P")]);
    shot("autocomplete-dark", big, true, 1.0, false, name(), vec![Do::Text("P")]);
    let mut s = Session::sample();
    s.new_after(28, Element::SceneHeading);
    shot(
        "autocomplete-time",
        big,
        false,
        1.0,
        false,
        s,
        vec![Do::Text("int. jetty"), Do::Key(Key::Tab, Modifiers::NONE)],
    );
    let mut s = Session::sample();
    s.new_after(11, Element::Action);
    shot("element-menu", big, false, 1.0, false, s, vec![Do::Key(Key::Enter, Modifiers::NONE)]);
    shot("suggestions", big, false, 1.0, false, suggested(), none());
    shot("suggestions-dark", big, true, 1.0, false, suggested(), none());
    let mut s = suggested();
    insert(&mut s, 7, Element::Action, "The lamp above them flickers, once.");
    let id = s.suggestions().iter().find(|x| x.target() == s.paras()[10].id).map(|x| x.id);
    s.choose_option(id.expect("three options"), 2);
    shot("suggestions-together", big, false, 1.0, false, s, none());
    shot("suggestions-small", (700.0, 700.0), false, 0.6, false, suggested(), none());
    let mut s = suggested();
    s.place_cursor(Pos::new(10, 0), false);
    s.insert_text("No. ");
    shot("outdated", big, false, 1.0, false, s, vec![Do::Key(Key::Enter, CMD)]);
    shot("page-break", big, false, 1.0, false, split(), none());
    shot("page-break-dark", big, true, 1.0, false, split(), none());
    shot("focus-light", big, false, 1.0, true, at(Session::sample(), 13, 60), none());
    shot("focus-dark", big, true, 1.0, true, at(Session::sample(), 13, 60), none());
    let mut s = sample();
    s.edit_side("Paper", |x| x.settings.paper = Paper::Letter);
    let id = s.scenes()[0].id;
    s.edit_scene(id, |i| i.color = PaperColor::Blue);
    s.place_cursor(Pos::new(0, 4), false);
    shot("letter", big, false, 1.0, false, s, none());
    let bundle = sa_file::Bundle::new(Session::sample().project().clone());
    let opened = sa_file::Opened { bundle, stamp: None, read_only: true, repaired: Vec::new() };
    shot("read-only", big, false, 1.0, false, Session::from_file(opened, None), none());
    let mut s = Session::sample();
    s.select(Selection { anchor: Pos::new(2, 12), head: Pos::new(2, 24) });
    raw("right-click", false, s, right_click(pos2(560.0, 200.0)));
    let mut s = Session::sample();
    s.edit_side("Private", |x| x.settings.private = true);
    raw("right-click-private-dark", true, s, right_click(pos2(560.0, 200.0)));
    let mut s = Session::sample();
    s.new_after(1, Element::Action);
    s.insert_text("雨下个不停。 She reads 灯塔 aloud, then ");
    let text = "ni hao".into();
    raw("composing", false, s, vec![vec![Event::Ime(ImeEvent::Preedit { text, active_range_chars: None })]]);
    shot("empty", big, false, 1.0, false, Session::from_template(Template::Blank), none());
    shot("empty-dark", big, true, 1.0, false, Session::from_template(Template::Blank), none());
    shot("narrow", (520.0, 600.0), false, 1.0, false, sample(), none());
    let mut s = Session::sample();
    s.new_after(11, Element::Action);
    s.insert_text("bold italic under struck café “ok”… Ωμέγα → 日本 e\u{301} done");
    for (a, b, st) in [(0, 4, Style::BOLD), (5, 11, Style::ITALIC), (12, 17, Style::UNDERLINE), (18, 24, Style::STRIKE)]
    {
        s.select(Selection { anchor: Pos::new(12, a), head: Pos::new(12, b) });
        s.toggle_style(st);
    }
    s.place_cursor(Pos::new(12, 3), false);
    shot("styles", big, false, 1.6, false, s, none());
    shot("note-hover", big, false, 1.0, false, sample(), vec![Do::Move(pos2(430.0, 170.0)), Do::Wait, Do::Wait]);
}

/// A speech that runs over the end of page 1, with the cursor in its last line there.
fn split() -> Session {
    let mut s = Session::sample();
    let next = s.layout().starts.iter().position(|x| x.0 == 1).expect("two pages");
    let before = (0..next - 4).rev().find(|i| s.paras()[*i].element == Element::Action).expect("an Action");
    s.new_after(before, Element::Character);
    s.insert_text("PAK MAN");
    s.enter();
    s.insert_text(&"Every night I climb. Every night I count the steps, and every night there is one more. ".repeat(7));
    let last = s.layout().pages[0].lines.iter().rev().find(|l| l.made.is_none()).map(|l| (l.para, l.start + 9));
    let (para, byte) = last.expect("page 1 has lines");
    at(s, para, byte)
}
