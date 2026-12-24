//! The scripts opened last.

use crate::Event;
use egui::{Align, Layout, Rect, Role, Ui, UiBuilder, WidgetInfo, pos2};
use sa_file::Recent;
use sa_kit::{Face, font, line, pal, tr, trf};
use std::path::Path;

const ROW: f32 = 32.0;

pub fn show(ui: &mut Ui, recent: &[Recent], out: &mut Vec<Event>) {
    ui.spacing_mut().item_spacing.y = 0.0;
    let head = ui.available_rect_before_wrap();
    let r = sa_kit::strong(ui, tr("Recent"));
    let right = Rect::from_min_max(pos2(r.rect.right() + 12.0, r.rect.top()), pos2(head.right(), r.rect.bottom()));
    ui.scope_builder(UiBuilder::new().max_rect(right).layout(Layout::right_to_left(Align::Min)), |ui| {
        if sa_kit::tip(sa_kit::link(ui, tr("Open file…")), tr("Find another script"), "⌘O").clicked() {
            out.push(Event::Choose);
        }
    });
    // the ground of a row under the pointer reaches past the words, which stay on the column's edge
    let area =
        Rect::from_min_max(pos2(head.left() - 8.0, r.rect.bottom() + 6.0), pos2(head.right() + 8.0, head.bottom()));
    ui.scope_builder(UiBuilder::new().max_rect(area), |ui| {
        ui.spacing_mut().item_spacing.y = 0.0;
        let list = egui::ScrollArea::vertical().id_salt("recent").auto_shrink(false);
        list.show_rows(ui, ROW, recent.len(), |ui, seen| {
            for r in &recent[seen] {
                if row(ui, r) {
                    out.push(Event::Open(r.path.clone()));
                }
            }
        });
    });
}

fn row(ui: &mut Ui, r: &Recent) -> bool {
    let p = pal(ui);
    let name = name(r);
    let id = ui.scope_id().with(&r.path);
    let row = sa_kit::row(ui, id, ROW, false, |ui| {
        let a = ui.max_rect();
        ui.expand_to_include_rect(a);
        let small = font(Face::Regular, 12.0);
        let y = a.center().y;
        let put = |x: f32, w: f32, right: bool, t: &str, f, c| {
            let g = line(ui, t, f, c, w);
            let x = if right { x + w - g.size().x } else { x };
            ui.painter().galley(pos2(x, y - g.size().y / 2.0), g, c);
        };
        // the numbers keep their room, the names share the rest
        let (day_w, size_w, gap) = (78.0, 118.0, 16.0);
        let rest = a.width() - day_w - size_w - 2.0 * gap;
        let place_w = if rest < 260.0 { 0.0 } else { rest * 0.32 };
        put(a.left(), rest - place_w - gap, false, &name, font(Face::Regular, 13.0), p.ink);
        if place_w > 0.0 {
            put(a.left() + rest - place_w, place_w, false, &place(&r.path), small.clone(), p.ink3);
        }
        put(a.left() + rest + gap, size_w, false, &size(r), small.clone(), p.ink2);
        put(a.right() - day_w, day_w, true, &day(r.time), small, p.ink2);
    });
    let r = row.response;
    r.widget_info(|| WidgetInfo::labeled(Role::Button, true, &name));
    r.on_hover_cursor(egui::CursorIcon::PointingHand).clicked()
}

fn name(r: &Recent) -> String {
    let t = r.title.trim();
    if !t.is_empty() {
        return t.to_owned();
    }
    r.path.file_stem().map_or_else(|| tr("Script with no name").into(), |s| s.to_string_lossy().into_owned())
}

/// The folder it is in, short: a script's own folder says nothing its name does not.
fn place(path: &Path) -> String {
    let Some(dir) = path.parent() else { return String::new() };
    let own = path.file_stem().is_some_and(|s| dir.file_name() == Some(s));
    let dir = if own { dir.parent().unwrap_or(dir) } else { dir };
    dir.file_name().map_or_else(|| "/".into(), |n| n.to_string_lossy().into_owned())
}

/// "14 pages, 13 min", or the file's type when it was never counted.
fn size(r: &Recent) -> String {
    let pages = match r.pages {
        0 => {
            let ext = r.path.extension().map(|e| e.to_string_lossy().to_uppercase()).unwrap_or_default();
            return if ext == "SCRIPTAI" || ext.is_empty() { String::new() } else { trf("{} file", &[&ext]) };
        }
        1 => tr("1 page").to_owned(),
        n => trf("{} pages", &[&n]),
    };
    let s = r.seconds.round() as u32;
    match s {
        0 => pages,
        1..60 => trf("{}, {} sec", &[&pages, &s]),
        _ => trf("{}, {} min", &[&pages, &((s + 30) / 60)]),
    }
}

/// The clock only for today.
fn day(time: i64) -> String {
    let (day, clock) = sa_session::when(time);
    match day.as_str() {
        "Today" => format!("{} {clock}", tr("Today")),
        "Yesterday" => tr("Yesterday").into(),
        _ => day,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn recent(path: &str, title: &str, pages: u32, seconds: f32) -> Recent {
        Recent { path: path.into(), title: title.into(), pages, seconds, time: 0 }
    }

    #[test]
    fn words_of_a_row() {
        let r = recent("/U/a/Documents/ScriptAI/The Last Lamp/The Last Lamp.scriptai", "The Last Lamp", 14, 805.0);
        assert_eq!((place(&r.path).as_str(), size(&r).as_str()), ("ScriptAI", "14 pages, 13 min"));
        assert_eq!(size(&recent("/a/b.scriptai", "", 1, 28.0)), "1 page, 28 sec");
        assert_eq!(size(&recent("/a/b.fdx", "", 0, 0.0)), "FDX file");
        assert_eq!(size(&recent("/a/b.scriptai", "", 0, 0.0)), "");
        assert_eq!(name(&recent("/a/old draft.fdx", " ", 0, 0.0)), "old draft");
        assert_eq!(place(Path::new("/b.fdx")), "/");
    }
}
