//! The window around a page, put together as the app does it, for the pictures and the tests.
#![allow(dead_code)]

use egui::{CentralPanel, Context, Event as Input, Frame, Panel, Pos2, Rect, Ui, pos2, vec2};
use sa_kit::pal;
use sa_model::{Element, PaperColor, Project};
use sa_session::Session;
use sa_ui_main::*;
use std::path::PathBuf;

pub struct Window {
    pub s: Session,
    pub c: Chrome,
    pub map: ScriptMap,
    pub map_width: f32,
    pub assistant_width: f32,
    pub find: FindBar,
    pub scenes: Scenes,
    pub completion: Option<&'static str>,
    /// Press the right button here after a few frames; `Shot` has only the left one.
    pub right: Option<Pos2>,
    pub events: Vec<Event>,
}

pub fn window(s: Session, view: View) -> Window {
    let c = Chrome { view, map: true, ..Default::default() };
    Window {
        s,
        c,
        map: ScriptMap::default(),
        map_width: 224.0,
        assistant_width: 280.0,
        find: FindBar::default(),
        scenes: Scenes::default(),
        completion: None,
        right: None,
        events: Vec::new(),
    }
}

impl Window {
    pub fn draw(&mut self, ui: &mut Ui) {
        if let Some(at) = self.right.take() {
            ui.ctx().add_plugin(RightClick { at, frame: 0 });
        }
        let p = pal(ui);
        let plain = |fill| Frame::new().fill(fill);
        let writing = self.c.view == View::Script;
        let mut out = Vec::new();
        for (i, c) in [0xFF5F57u32, 0xFEBC2E, 0x28C840].into_iter().enumerate() {
            let [_, r, g, b] = c.to_be_bytes();
            let at = ui.max_rect().min + vec2(20.0 + 20.0 * i as f32, 26.0);
            let dot = egui::Shape::circle_filled(at, 6.0, egui::Color32::from_rgb(r, g, b));
            ui.ctx().debug_painter().add(dot);
        }
        Panel::top("toolbar").exact_size(52.0).frame(plain(p.panel)).show_separator_line(false).show(ui, |ui| {
            out.extend(toolbar(ui, &mut self.s, &mut self.c, true));
        });
        Panel::bottom("status").exact_size(28.0).frame(plain(p.panel)).show(ui, |ui| {
            out.extend(status_bar_in(ui, &mut self.s, self.c.view, self.completion));
        });
        if writing && self.c.map {
            let map = Panel::left("map").default_size(self.map_width).size_range(180.0..=340.0);
            map.frame(plain(p.panel)).resizable(true).show(ui, |ui| out.extend(self.map.show(ui, &mut self.s)));
        }
        if self.c.assistant {
            let f = plain(p.panel);
            Panel::right("assistant").default_size(self.assistant_width).size_range(250.0..=420.0).frame(f).show(
                ui,
                |ui| {
                    ui.allocate_space(ui.available_size());
                },
            );
        }
        CentralPanel::default().frame(plain(p.desk)).show(ui, |ui| {
            if !writing {
                out.extend(self.scenes.show(ui, &mut self.s));
                return;
            }
            if self.find.open {
                let strip = Panel::top("find").frame(plain(p.panel));
                strip.show(ui, |ui| out.extend(self.find.show(ui, &mut self.s)));
            }
            let r = ui.available_rect_before_wrap();
            let page = Rect::from_min_size(pos2(r.center().x - 250.0, r.top() + 40.0), vec2(500.0, 900.0));
            ui.painter_at(r).rect_filled(page, 0.0, p.paper);
        });
        for e in out {
            match e {
                Event::Reveal => self.c.view = View::Script,
                Event::Find => self.find.start(&self.s, false),
                _ => {}
            }
            self.events.push(e);
        }
    }
}

struct RightClick {
    at: Pos2,
    frame: u32,
}

impl egui::Plugin for RightClick {
    fn debug_name(&self) -> &'static str {
        "right click"
    }
    fn input_hook(&mut self, _: &Context, input: &mut egui::RawInput) {
        self.frame += 1;
        let press = |pressed| Input::PointerButton {
            pos: self.at,
            button: egui::PointerButton::Secondary,
            pressed,
            modifiers: Default::default(),
        };
        match self.frame {
            3 => input.events.push(Input::PointerMoved(self.at)),
            4 => input.events.push(press(true)),
            5 => input.events.push(press(false)),
            _ => {}
        }
    }
}

/// This many scenes, eight characters, fourteen notes. The cursor is in the middle.
pub fn long(scenes: usize) -> Session {
    let places = ["LIGHTHOUSE", "JETTY", "LAMP ROOM", "PAK MAN'S KITCHEN AT THE BACK OF THE OLD HOUSE", "BOAT"];
    let names = ["AINA", "PAK MAN", "ZUL", "HARBOUR MASTER", "NURSE", "BUYER", "RADIO", "MOTHER"];
    let mut p = Project::blank("long");
    p.paras.clear();
    for i in 0..scenes {
        let kind = if i % 3 == 0 { "EXT." } else { "INT." };
        let time = ["DAY", "NIGHT", "DAWN"][i % 3];
        let h = p.para(Element::SceneHeading, format!("{kind} {} - {time}", places[i % 5]));
        p.paras.push(h);
        for k in 0..(2 + i % 7) {
            let t =
                "Rain on the glass. Somebody has left the door open, and the floor shines all the way to the stairs.";
            let a = p.para(Element::Action, t);
            let c = p.para(Element::Character, names[(i + k) % 8]);
            let d = p.para(Element::Dialogue, "Nobody comes here in the winter. Not even the birds.");
            p.paras.extend([a, c, d]);
        }
    }
    let mut s = Session::new(p);
    let said = [
        "AINA finds the letter.",
        "PAK MAN lies about the light, and AINA lets him. ZUL hears it from the stairs and says nothing until the boat \
         is gone.",
    ];
    let ids: Vec<_> = s.scenes().iter().map(|x| x.id).collect();
    for (i, id) in ids.iter().enumerate() {
        s.edit_scene(*id, |x| {
            if i % 4 != 1 {
                x.summary = said[i % 2].into();
            }
            x.color = PaperColor::ALL[(i * 5) % 9];
            if i % 3 == 0 {
                x.label = "Fix dialogue".into();
            }
        });
    }
    let paras: Vec<_> = s.paras().iter().map(|p| p.id).collect();
    for i in 0..14 {
        let t = "Is the door open here? Check with the set list before the second draft.";
        let n = s.add_note_at(paras[(i * 17 + 1) % paras.len()], 0, 4, t, PaperColor::ALL[i % 9]);
        if i % 4 == 0 {
            s.edit_note(n, |n| n.done = true);
        }
    }
    s.go_to(ids[scenes / 2 + 1]);
    s
}

/// A place for files of the pictures and tests, never the writer's own folders.
pub fn scratch(name: &str) -> PathBuf {
    let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../target/shots/sa-ui-main/files");
    std::fs::create_dir_all(&dir).expect("make the folder");
    let file = dir.join(name);
    // a file that is there would be backed up in the writer's Library first
    let _ = std::fs::remove_file(&file);
    file
}

pub fn saved(mut s: Session, name: &str) -> Session {
    s.save_as(scratch(name));
    s.finish_saving().expect("save");
    s
}

/// The same script out of the file of a later ScriptAI: it may only be read.
pub fn read_only(s: Session, name: &str) -> Session {
    let path = scratch(name);
    drop(saved(s, name));
    let mut file = std::fs::read(&path).expect("read");
    let place = |file: &[u8], what: &[u8]| file.windows(what.len()).position(|w| w == what).expect("in the file");
    // the parts lie in the file as they are, each with a checksum in two places
    let head = place(&file, b"manifest.json") - 30;
    let number = |at: usize, n: usize| (0..n).fold(0, |v, i| v | usize::from(file[at + i]) << (8 * i));
    let from = head + 30 + number(head + 26, 2) + number(head + 28, 2);
    let part = from..from + number(head + 18, 4);
    let old = sum(&file[part.clone()]).to_le_bytes();
    let version = part.start + place(&file[part.clone()], b"\"format\"");
    let digit = version + 8 + file[version + 8..].iter().position(u8::is_ascii_digit).expect("a version");
    file[digit] = b'9';
    let new = sum(&file[part]).to_le_bytes();
    for i in 0..file.len() - 4 {
        if file[i..i + 4] == old {
            file[i..i + 4].copy_from_slice(&new);
        }
    }
    std::fs::write(&path, file).expect("write");
    let s = Session::open(&path).expect("open");
    assert!(s.is_read_only());
    s
}

/// CRC-32, as zip files have it.
fn sum(bytes: &[u8]) -> u32 {
    !bytes.iter().fold(!0u32, |c, b| {
        (0..8).fold(c ^ u32::from(*b), |c, _| if c & 1 == 1 { c >> 1 ^ 0xEDB8_8320 } else { c >> 1 })
    })
}
