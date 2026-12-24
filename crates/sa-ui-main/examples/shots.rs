//! Pictures of everything in this crate: `cargo run -p sa-ui-main --example shots [part of a name]`.

#[path = "../tests/common/mod.rs"]
mod common;

use common::{Window, long, saved, scratch, window};
use egui::{Key, Modifiers, Pos2, pos2};
use sa_kit::shot::{Do, Shot};
use sa_model::{Element, PaperColor, Pos, Project, Selection};
use sa_session::Session;
use sa_ui_main::View;

fn main() {
    let only = std::env::args().nth(1).unwrap_or_default();
    let shot = |name: &str, size: (f32, f32), dark: bool, steps: Vec<Do>, make: &dyn Fn() -> Window| {
        if !name.contains(&only) {
            return;
        }
        let mut shot = Shot::new(size.0, size.1).dark(dark);
        for s in steps {
            shot = shot.then(s);
        }
        let mut w = make();
        shot.run(format!("target/shots/sa-ui-main/{name}.png"), move |ui| w.draw(ui));
    };
    let (big, small) = ((1280.0, 800.0), (900.0, 600.0));
    let at = |x: f32, y: f32| -> Pos2 { pos2(x, y) };
    let sample = || window(saved(Session::sample(), "The Last Lamp.scriptai"), View::Script);
    let scenes = || window(saved(Session::sample(), "The Last Lamp.scriptai"), View::Scenes);
    let many = |v| window(saved(long(60), "Long.scriptai"), v);
    let title = "The Very Long and Winding Story of the Last Lamp on the Northern Coast, and of the Woman Who Lit It";

    // new scripts from the app's own set
    for (name, n, malay) in [("set-stage", 10, false), ("set-commercial", 9, true), ("set-interview", 14, false)] {
        shot(name, big, false, vec![], &|| {
            let t = &sa_session::template_set(malay)[n];
            window(Session::from_file_template(&t.path, malay, "Writer", false).expect("one of the set"), View::Script)
        });
    }

    // the window
    shot("window", big, false, vec![], &sample);
    shot("window-dark", big, true, vec![], &sample);
    sa_kit::set_glass(Some([0x2F, 0x86, 0xE8]));
    shot("glass-ocean", big, false, vec![], &sample);
    sa_kit::set_glass(Some([0xF2, 0x7A, 0x3D]));
    shot("glass-sunset-dark", big, true, vec![], &sample);
    sa_kit::set_glass(None);
    shot("window-small", small, false, vec![], &|| {
        let mut w = sample();
        w.completion = Some("PAK MAN");
        w.s.place_cursor(Pos::new(1, 0), false);
        w.s.step(sa_session::Step::ParaDown, false);
        w.s.enter();
        w.s.set_element(Element::Character);
        w.s.insert_text("PA");
        w
    });
    shot("window-small-dark", small, true, vec![], &|| {
        let mut w = window(Session::sample(), View::Script);
        w.s.edit_side("t", |x| x.settings.time_limit = Some(100));
        w.map_width = 180.0;
        w
    });
    shot("window-plan", small, false, vec![], &|| {
        let mut w = sample();
        w.c.plan = true;
        w
    });
    shot("window-plan-big-dark", big, true, vec![], &|| {
        let mut w = many(View::Script);
        w.c.plan = true;
        w.c.assistant = true;
        w.map_width = 340.0;
        w.s.edit_side("t", |x| x.title_page.title = title.into());
        w
    });
    shot("window-title", small, false, vec![], &|| {
        let mut w = sample();
        w.s.edit_side("t", |x| x.title_page.title = title.into());
        w
    });
    shot("window-empty", small, false, vec![], &|| window(Session::new(Project::blank("empty")), View::Script));
    shot("window-long", big, false, vec![], &|| many(View::Script));
    shot("element-menu", big, false, vec![Do::Click(at(1080.0, 26.0))], &sample);

    // the map
    shot("map-drag", small, false, vec![Do::Hold(at(100.0, 190.0), at(120.0, 95.0))], &sample);
    shot("map-hover", small, false, vec![Do::Move(at(100.0, 150.0))], &sample);
    shot("map-tick", small, true, vec![Do::Move(at(31.0, 377.0))], &sample);
    shot("map-menu", small, false, vec![], &|| {
        let mut w = sample();
        w.right = Some(at(110.0, 150.0));
        w
    });
    shot("map-deleted", small, false, vec![Do::Click(at(180.0, 265.0))], &|| {
        let mut w = sample();
        w.right = Some(at(110.0, 150.0));
        w
    });
    let open = || {
        let mut w = sample();
        let id = w.s.notes()[0].id;
        w.map.open_note(id);
        w
    };
    shot("note", small, false, vec![], &open);
    shot("note-dark", small, true, vec![], &open);
    shot("rename", small, false, vec![Do::Click(at(180.0, 300.0))], &|| {
        let mut w = sample();
        w.right = Some(at(60.0, 288.0));
        w
    });

    // find
    shot("find", big, false, vec![], &|| {
        let mut w = sample();
        w.s.select(Selection { anchor: Pos::new(4, 25), head: Pos::new(4, 29) });
        w.find.start(&w.s, false);
        w
    });
    let replace = || {
        let mut w = sample();
        w.find.start(&w.s, true);
        w
    };
    let look = || vec![Do::Text("lamp"), Do::Key(Key::Enter, Modifiers::NONE)];
    shot("find-replace-small-dark", (640.0, 500.0), true, look(), &replace);
    shot("find-replace", small, false, look(), &replace);

    // the file
    shot("save-failed", small, false, vec![Do::Click(at(860.0, 578.0))], &|| {
        let mut w = window(Session::sample(), View::Script);
        w.s.save_as("/no such folder/The Last Lamp.scriptai".into());
        let _ = w.s.finish_saving();
        w
    });
    shot("save-changed", small, true, vec![Do::Click(at(800.0, 578.0))], &|| {
        let file = scratch("Changed.scriptai");
        let mut s = Session::sample();
        s.save_as(file.clone());
        s.finish_saving().expect("save");
        std::fs::write(&file, "from another program").expect("write");
        s.insert_text("x");
        s.save();
        window(s, View::Script)
    });

    // as narrow as the window gets, with both panels open
    let least = (760.0, 480.0);
    let crowded = |v| {
        let mut w = many(v);
        w.c.assistant = true;
        w
    };
    shot("least", least, false, vec![], &|| {
        let mut w = crowded(View::Script);
        w.find.start(&w.s, true);
        w
    });
    shot("least-scenes-dark", least, true, vec![], &|| crowded(View::Scenes));
    shot("least-scenes-both", least, false, vec![Do::Click(at(390.0, 88.0))], &|| crowded(View::Scenes));
    shot("least-scenes-wide-assistant", least, false, vec![], &|| {
        let mut w = crowded(View::Scenes);
        w.assistant_width = 420.0;
        w
    });

    // scenes
    let mode = |x: f32| Do::Click(at(x, 88.0));
    let (cards, both) = (1068.0, 1122.0);
    shot("scenes-list", big, false, vec![], &scenes);
    shot("scenes-list-small-dark", small, true, vec![], &scenes);
    shot("scenes-list-drag", big, false, vec![Do::Hold(at(24.0, 285.0), at(80.0, 150.0))], &scenes);
    shot("scenes-list-hover", small, false, vec![Do::Move(at(400.0, 220.0))], &scenes);
    shot("scenes-menu", small, false, vec![], &|| {
        let mut w = scenes();
        w.right = Some(at(300.0, 215.0));
        w
    });
    shot("scenes-deleted", small, false, vec![Do::Key(Key::Backspace, Modifiers::COMMAND)], &scenes);
    shot("scenes-cards", big, false, vec![mode(cards)], &scenes);
    shot("scenes-both", big, false, vec![mode(both)], &scenes);
    shot("scenes-both-dark", big, true, vec![mode(both)], &|| many(View::Scenes));
    shot("scenes-both-small", small, false, vec![Do::Click(at(740.0, 88.0))], &|| many(View::Scenes));
    shot("scenes-long", big, false, vec![], &|| many(View::Scenes));
    shot("scenes-long-cards", big, false, vec![mode(cards)], &|| many(View::Scenes));
    shot("scenes-cards-drag", big, false, vec![mode(cards), Do::Hold(at(600.0, 200.0), at(280.0, 210.0))], &scenes);
    shot("scenes-empty", small, false, vec![], &|| window(Session::new(Project::blank("e")), View::Scenes));
    let blank = || {
        let mut w = scenes();
        let id = w.s.scenes()[1].id;
        w.s.edit_scene(id, |x| {
            x.summary.clear();
            x.color = PaperColor::Pink;
            x.label = "Fix dialogue".into();
        });
        w
    };
    shot("scenes-summary", big, false, vec![Do::Click(at(160.0, 236.0))], &blank);
}
