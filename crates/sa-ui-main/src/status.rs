//! The line under everything: where you are, what the next key does, how long it is, whether it is saved.

use crate::parts::{at, say};
use crate::{Event, View};
use egui::{Popup, Rect, Role, Sense, Ui, WidgetInfo, pos2, vec2};
use sa_element::{AfterReturn, AfterTab, after_return, after_tab, clock, heading, next_part};
use sa_kit::{Face, font, line, pal, tr, trf};
use sa_model::{Element, Paragraph};
use sa_session::{SaveState, Session, when};

/// A key and what it does.
type Hint = (&'static str, String);

fn blank(p: &Paragraph) -> bool {
    p.is_blank() || (p.element == Element::Parenthetical && matches!(p.text.trim(), "(" | ")" | "()"))
}

/// What Return and Tab will do with the cursor at byte `cursor` of `p`.
fn hints(p: &Paragraph, cursor: usize, completion: Option<&str>) -> Vec<Hint> {
    let (ret, tab) = ("Return", "Tab");
    if let Some(c) = completion {
        let mut v = vec![(ret, trf("accepts {}", &[&c.trim_end()]))];
        // the parts of a heading come one by one, so nothing is sure yet
        if let (true, AfterReturn::New(e)) = (p.element != Element::SceneHeading, after_return(p.element, false)) {
            v.push((tr("then Return"), e.name().into()));
        }
        return v;
    }
    let empty = blank(p);
    let rest = p.text.get(cursor..).unwrap_or("").trim();
    let done = rest.is_empty() || (p.element == Element::Parenthetical && rest == ")");
    let first = match after_return(p.element, empty) {
        AfterReturn::Menu => tr("choose the Element").to_owned(),
        AfterReturn::New(_) if !done && cursor == 0 => tr("empty line above").to_owned(),
        AfterReturn::New(_) if !done && matches!(p.element, Element::Action | Element::Dialogue | Element::General) => {
            tr("splits the line").to_owned()
        }
        AfterReturn::New(e) => e.name().to_owned(),
    };
    let second = match after_tab(p.element, empty) {
        AfterTab::Become(e) => trf("change to {}", &[&e.name()]),
        AfterTab::New(e) => e.name().to_owned(),
        AfterTab::HeadingPart => match next_part(&p.text, cursor) {
            None => Element::Action.name().to_owned(),
            Some(_) => {
                let kind = heading(&p.text).kind;
                if kind.is_empty() || cursor > kind.end { tr("time") } else { tr("place") }.to_owned()
            }
        },
    };
    vec![(ret, first), (tab, second)]
}

/// In three parts; the middle one is the script's time, and the bool says that it is over the limit.
fn estimate(s: &Session, with_scene: bool) -> ([String; 3], bool) {
    let total = s.total_seconds();
    let limit = s.side().settings.time_limit;
    let over = limit.is_some_and(|l| total.round() > l as f32);
    let script = match limit {
        Some(l) => trf("{} of {}", &[&clock(total), &clock(l as f32)]),
        None => clock(total),
    };
    let here = s.scene_here().filter(|_| with_scene).map(|i| clock(s.scene_seconds()[i]));
    let t = match here {
        Some(h) => trf("Estimate: scene {}, script {}", &[&h, &script]),
        None => trf("Estimate: {}", &[&script]),
    };
    let (a, b) = t.split_at(t.rfind(&script).unwrap_or(0));
    let (b, c) = b.split_at(script.len().min(b.len()));
    ([a, b, c].map(str::to_owned), over)
}

fn saved(time: i64) -> String {
    match when(time) {
        (d, t) if d == "Today" => trf("Saved {}", &[&t]),
        (d, t) if d == "Yesterday" => trf("Saved yesterday {}", &[&t]),
        (d, t) => trf("Saved {} {}", &[&d, &t]),
    }
}

/// The words, and whether the writer has to do something.
fn save_text(state: &SaveState, last: Option<i64>, dirty: bool) -> (String, bool) {
    match state {
        // nothing is lost with a script nobody wrote in
        SaveState::NoName => (tr("Not saved yet").into(), dirty),
        // it saves itself within a minute, so the last time is what matters
        SaveState::Unsaved => match last {
            Some(t) => (saved(t), false),
            None => (tr("Not saved yet").into(), true),
        },
        SaveState::Saving => (tr("Saving…").into(), false),
        SaveState::Saved(t) => (saved(*t), false),
        SaveState::Failed(_) => (tr("Could not save").into(), true),
        SaveState::ChangedOutside => (tr("Changed by another program").into(), true),
        SaveState::ReadOnly => (tr("Read only").into(), false),
    }
}

/// 28 points high. `completion`: what Return would accept now.
pub fn status_bar(ui: &mut Ui, s: &mut Session, completion: Option<&str>) -> Vec<Event> {
    status_bar_in(ui, s, View::Script, completion)
}

/// The same under another view: without the cursor's page and the key hints, which say nothing there.
pub fn status_bar_in(ui: &mut Ui, s: &mut Session, view: View, completion: Option<&str>) -> Vec<Event> {
    let p = pal(ui);
    let mut out = Vec::new();
    // a panel keeps a point of the height for its line
    let high = ui.available_height().min(28.0);
    let (bar, _) = ui.allocate_exact_size(vec2(ui.available_width(), high), Sense::hover());
    ui.painter().rect_filled(bar, 0.0, p.panel);
    let writing = view == View::Script;
    let f = || font(Face::Regular, 12.0);
    let (left, right, y) = (bar.left() + 16.0, bar.right() - 16.0, bar.center().y - 0.75);

    // the file: always there
    let state = s.save_state();
    let (words, needs) = save_text(&state, s.saved_at(), s.is_dirty());
    let c = if needs { p.file } else { p.ink2 };
    let g = line(ui, &words, f(), c, (right - left).max(20.0));
    let save_left = right - g.size().x;
    let hit = Rect::from_min_max(pos2(save_left - 7.0, bar.top() + 4.0), pos2(right + 7.0, bar.bottom() - 3.0));
    let r = ui.interact(hit, ui.scope_id().with("save-state"), Sense::click());
    r.widget_info(|| WidgetInfo::labeled(Role::Button, true, &words));
    if r.hovered() || r.has_focus() {
        ui.painter().rect_filled(hit, 5.0, p.hover);
    }
    at(ui, right, y, true, g);
    save_menu(ui, &r, &state, &mut out);

    // everything else, the least important dropped first until it fits
    let place = s.layout().place(s.paras(), s.cursor());
    let pages = &s.layout().pages;
    let page = writing.then(|| trf("Page {} of {}", &[&pages[place.page].label, &pages.len()]));
    let n = s.scenes().len();
    let scene = s.scene_here().filter(|_| writing).map(|i| trf("Scene {} of {}", &[&s.scenes()[i].number, &n]));
    let keys = if writing && s.selection().is_empty() && !s.is_read_only() {
        hints(s.para(), s.cursor().at, completion)
    } else {
        Vec::new()
    };
    let measure = |t: &str| line(ui, t, f(), p.ink2, f32::INFINITY).size().x;
    let key_width = |k: &Hint| {
        line(ui, k.0, font(Face::Medium, 12.0), p.ink, f32::INFINITY).size().x + 5.0 + measure(&k.1).min(200.0)
    };
    let (gap, far) = (16.0, 28.0);
    let page_w = page.as_deref().map_or(0.0, |t| measure(t) + gap);
    let scene_w = scene.as_deref().map_or(0.0, |t| measure(t) + gap);
    let key_w: Vec<f32> = keys.iter().map(|k| key_width(k) + gap).collect();
    let long = estimate(s, writing);
    let short = estimate(s, false);
    let wide = |t: &[String; 3]| t.iter().map(|t| measure(t)).sum::<f32>() + gap;
    let (long_w, short_w) = (wide(&long.0), wide(&short.0));
    let room = save_left - left - gap;
    // (page, scene, how many keys, estimate: 2 long, 1 short, 0 none)
    let plans = [(1, 1, 2, 2), (1, 1, 2, 1), (1, 0, 2, 1), (1, 0, 1, 1), (1, 0, 0, 1), (0, 0, 0, 1), (0, 0, 0, 0)];
    let fits = |&(a, b, k, e): &(i32, i32, usize, i32)| {
        let keys: f32 = key_w.iter().take(k).sum();
        let e = [0.0, short_w, long_w][e as usize];
        a as f32 * page_w + b as f32 * scene_w + keys + if keys > 0.0 { 2.0 * (far - gap) } else { 0.0 } + e <= room
    };
    let (a, b, k, e) = plans.iter().copied().find(fits).unwrap_or((0, 0, 0, 0));

    let mut x = left;
    for (i, t) in [page.filter(|_| a == 1), scene.filter(|_| b == 1)].into_iter().flatten().enumerate() {
        let w = at(ui, x, y, false, line(ui, &t, f(), p.ink2, f32::INFINITY));
        say(ui, Rect::from_min_size(pos2(x, bar.top()), vec2(w, high)), ui.scope_id().with(("status", i)), &t);
        x += w + gap;
    }
    let mut stop = save_left - gap;
    if e > 0 {
        let (t, over) = if e == 2 { &long } else { &short };
        let from = stop - wide(t) + gap;
        let mut x = from;
        for (i, t) in t.iter().enumerate() {
            let c = if *over && i == 1 { p.problem } else { p.ink2 };
            x += at(ui, x, y, false, line(ui, t, f(), c, f32::INFINITY));
        }
        let rect = Rect::from_min_max(pos2(from, bar.top()), pos2(stop, bar.bottom()));
        let about = tr("A guess: Dialogue 150 words a minute, Action a page a minute, On-Screen Text 3 words a second");
        sa_kit::tip(say(ui, rect, ui.scope_id().with("estimate"), &t.concat()), about, "");
        stop = from - gap;
    }
    let all: f32 = key_w.iter().take(k).sum();
    if all > 0.0 {
        // begins at one place near the middle, so that it does not jump while typing
        let mut x = (bar.center().x - 120.0).max(x + far - gap).min(stop - (far - gap) - all);
        for (i, (key, does)) in keys.iter().take(k).enumerate() {
            let from = x;
            x += at(ui, x, y, false, line(ui, key, font(Face::Medium, 12.0), p.ink, f32::INFINITY)) + 5.0;
            x += at(ui, x, y, false, line(ui, does, f(), p.ink2, 200.0));
            let rect = Rect::from_min_max(pos2(from, bar.top()), pos2(x, bar.bottom()));
            say(ui, rect, ui.scope_id().with(("key", i)), &format!("{key}: {does}"));
            x += gap;
        }
    }
    out
}

fn save_menu(ui: &Ui, r: &egui::Response, state: &SaveState, out: &mut Vec<Event>) {
    let p = pal(ui);
    let (title, detail) = match state {
        SaveState::Failed(why) => {
            // the system's number for it says nothing to a writer
            let why = why.split(" (os error").next().unwrap_or(why);
            (tr("The script could not be saved"), why.to_owned())
        }
        SaveState::ChangedOutside => (
            tr("Another program changed this file"),
            tr("Your script here is safe. Saving over the file replaces what the other program wrote.").to_owned(),
        ),
        SaveState::ReadOnly => {
            (tr("This file can only be read here"), tr("Save a copy to go on writing in it.").to_owned())
        }
        _ => {
            let about = match state {
                SaveState::NoName => tr("Give it a name and a place"),
                SaveState::Unsaved => tr("It saves itself within a minute. Save now"),
                _ => tr("Save"),
            };
            if r.clicked() {
                out.push(Event::Save);
            }
            sa_kit::tip(r.clone(), about, "⌘S");
            return;
        }
    };
    Popup::menu(r).gap(4.0).frame(sa_kit::menu_frame(&p)).width(280.0).show(|ui| {
        ui.set_width(280.0);
        ui.spacing_mut().item_spacing.y = 0.0;
        egui::Frame::new().inner_margin(egui::Margin { left: 8, right: 8, top: 6, bottom: 2 }).show(ui, |ui| {
            sa_kit::strong(ui, title);
            ui.add_space(2.0);
            sa_kit::paragraph(ui, &detail, 12.0, p.ink2);
        });
        sa_kit::menu_line(ui);
        match state {
            SaveState::Failed(_) => {
                if sa_kit::menu_item(ui, tr("Try again"), "⌘S", None, true) {
                    out.push(Event::Save);
                }
            }
            SaveState::ChangedOutside => {
                if sa_kit::menu_item(ui, tr("Save over it"), "", None, true) {
                    out.push(Event::SaveOver);
                }
            }
            _ => {}
        }
        if sa_kit::menu_item(ui, tr("Save As…"), "", None, true) {
            out.push(Event::SaveAs);
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use sa_model::{Id, Pos};

    fn say_at(e: Element, t: &str, cursor: usize, c: Option<&str>) -> String {
        let h = hints(&Paragraph::new(Id(1), e, t), cursor, c);
        h.iter().map(|(k, d)| format!("{k} {d}")).collect::<Vec<_>>().join(", ")
    }

    #[test]
    fn the_hint_is_what_the_keys_do() {
        use Element::*;
        assert_eq!(say_at(Character, "PA", 2, Some("PAK MAN")), "Return accepts PAK MAN, then Return Dialogue");
        assert_eq!(say_at(SceneHeading, "i", 1, Some("INT. ")), "Return accepts INT.");
        assert_eq!(say_at(Dialogue, "Not yet.", 8, None), "Return Action, Tab Parenthetical");
        assert_eq!(say_at(Dialogue, "Not yet.", 3, None), "Return splits the line, Tab Parenthetical");
        assert_eq!(say_at(Action, "Rain.", 0, None), "Return empty line above, Tab Character");
        assert_eq!(say_at(Action, "", 0, None), "Return choose the Element, Tab change to Character");
        assert_eq!(say_at(Parenthetical, "()", 1, None), "Return choose the Element, Tab change to Dialogue");
        assert_eq!(say_at(Parenthetical, "(softly)", 7, None), "Return Dialogue, Tab Dialogue");
        assert_eq!(say_at(SceneHeading, "INT. LAMP ROOM", 14, None), "Return Action, Tab time");
        assert_eq!(say_at(SceneHeading, "INT. LAMP ROOM - DAY", 20, None), "Return Action, Tab Action");
        assert_eq!(say_at(SceneHeading, "INT.", 4, None), "Return Action, Tab place");
    }

    /// The words must match what the session does, for every Element.
    #[test]
    fn the_hint_agrees_with_the_session() {
        for e in Element::PICK {
            for text in ["", "Lamp"] {
                let mut s = Session::new(sa_model::Project::blank("t"));
                s.set_element(e);
                if !text.is_empty() {
                    s.insert_text(text);
                }
                let e = s.element();
                let h = hints(s.para(), s.cursor().at, None);
                s.tab();
                let did = s.element().name();
                if h[1].1 != "time" && h[1].1 != "place" {
                    assert!(h[1].1.ends_with(did), "Tab in {e:?} {text:?}: {} but {did}", h[1].1);
                }
                s.undo();
                s.enter();
                if h[0].1 != "choose the Element" {
                    assert_eq!(h[0].1, s.element().name(), "Return in {e:?} {text:?}");
                }
            }
        }
    }

    #[test]
    fn over_the_limit_only_when_over() {
        let mut s = Session::sample();
        assert!(!estimate(&s, true).1);
        let total = s.total_seconds();
        s.edit_side("Limit", |x| x.settings.time_limit = Some(total.round() as u32));
        assert!(!estimate(&s, true).1);
        s.edit_side("Limit", |x| x.settings.time_limit = Some(total.round() as u32 - 1));
        let (t, over) = estimate(&s, true);
        assert!(over);
        // only the script's own time turns red, not the scene's
        assert_eq!(t[1], format!("{} of {}", clock(total), clock(total.round() - 1.0)));
        assert!(t[0].starts_with("Estimate: scene ") && t[2].is_empty());
        s.edit_side("Limit", |x| x.settings.time_limit = None);
        assert!(!estimate(&s, true).1 && !estimate(&s, true).0.concat().contains("of"));
    }

    #[test]
    fn amber_only_when_the_writer_must_act() {
        let act = |state, last| save_text(&state, last, true).1;
        assert!(act(SaveState::NoName, None));
        assert!(act(SaveState::Failed("full".into()), Some(1)));
        assert!(act(SaveState::ChangedOutside, Some(1)));
        assert!(!act(SaveState::Unsaved, Some(1)));
        assert!(!act(SaveState::Saving, None));
        assert!(!act(SaveState::Saved(1), None));
        let new = Session::new(sa_model::Project::blank("t"));
        assert!(!save_text(&new.save_state(), None, new.is_dirty()).1, "a new script with nothing in it");
    }

    #[test]
    fn a_cursor_in_a_letter_of_two_bytes_does_not_stop_the_app() {
        let mut s = Session::sample();
        s.place_cursor(Pos::new(0, 0), false);
        s.insert_text("é’😀");
        hints(s.para(), 1, None);
    }
}
