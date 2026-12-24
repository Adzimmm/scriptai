//! The app's set and the writer's own templates on the first screen: pages under the four of the app, by group.

use crate::Event;
use crate::pages::{self, Peek};
use egui::{Rect, Sense, Ui, UiBuilder, Vec2, WidgetInfo, pos2, vec2};
use sa_file::Own;
use sa_kit::{Button, Face, Icon, font, line, pal, tr};
use std::collections::HashMap;
use std::path::PathBuf;

/// The name under a page, and the space to the next row.
const UNDER: f32 = pages::CAPTION + 6.0;
/// A group's name.
const NAME: f32 = 34.0;

pub type Peeks = HashMap<PathBuf, Peek>;

/// Does the template have what was typed in the search box?
pub fn fits(t: &Own, want: &str) -> bool {
    want.is_empty() || format!("{} {}", t.group, t.name).to_lowercase().contains(want)
}

/// Rows of four under each other, from where `ui` is now. `step`: from one page to the next.
pub fn rows(ui: &mut Ui, seen: &[&Own], peeks: &Peeks, page: Vec2, step: f32, detail: bool, out: &mut Vec<Event>) {
    let width = ui.available_width();
    for group in seen.chunk_by(|a, b| a.group == b.group) {
        // Final Draft's own folder "Script" says little on a screen where all of them are scripts
        let name = match group[0].group.as_str() {
            "" => tr("My templates"),
            "Script" => tr("Templates"),
            other => other,
        };
        let (r, _) = ui.allocate_exact_size(vec2(width, NAME), Sense::hover());
        let g = line(ui, name, font(Face::Semibold, 13.0), pal(ui).ink, width);
        ui.painter().galley(r.min, g, pal(ui).ink);
        for row in group.chunks(4) {
            let (r, _) = ui.allocate_exact_size(vec2(width, page.y + UNDER), Sense::hover());
            // only the pages in sight are drawn
            if !ui.is_rect_visible(r) {
                continue;
            }
            for (i, t) in row.iter().enumerate() {
                let at = pos2(r.left() + i as f32 * step, r.top());
                match one(ui, t, peeks.get(&t.path), Rect::from_min_size(at, page), detail) {
                    Hit::Open => out.push(Event::NewFrom((*t).clone())),
                    Hit::Remove => out.push(Event::RemoveTemplate(t.path.clone())),
                    Hit::None => {}
                }
            }
        }
    }
}

enum Hit {
    None,
    Open,
    Remove,
}

fn one(ui: &mut Ui, t: &Own, peek: Option<&Peek>, paper: Rect, detail: bool) -> Hit {
    let p = pal(ui);
    let id = ui.scope_id().with(&t.path);
    let whole = Rect::from_min_max(paper.min, pos2(paper.right(), paper.bottom() + 46.0));
    let r = ui.interact(whole, id, Sense::click());
    r.widget_info(|| WidgetInfo::labeled(egui::Role::Button, true, &t.name));
    let over = ui.rect_contains_pointer(whole);
    let on = ui.ctx().animate_bool(id, over || r.has_focus());
    let top = pages::peek(ui, paper, &t.name, peek, on, r.has_focus());

    let g = line(ui, &t.name, font(Face::Medium, 13.0), p.ink, paper.width());
    let cut = g.elided;
    ui.painter().galley(pos2(paper.left(), paper.bottom() + 14.0), g, p.ink);
    if let Some(v) = peek.filter(|_| detail) {
        let g = line(ui, &pages::holds(v), font(Face::Regular, 12.0), p.ink2, paper.width());
        ui.painter().galley(pos2(paper.left(), paper.bottom() + 32.0), g, p.ink2);
    }

    let remove = || tr("Remove from my templates");
    let mut hit = Hit::None;
    let mine = !t.in_set();
    if over && mine {
        let at = Rect::from_min_size(pos2(top.right() - 34.0, top.top() + 6.0), vec2(28.0, 26.0));
        ui.painter().rect_filled(at, 6.0, p.panel);
        // a child of its own: a scope would move the place of the next row
        let mut on_page = ui.new_child(UiBuilder::new().max_rect(at).id_salt(&t.path));
        if Button::icon_only(Icon::Trash, remove()).show(&mut on_page).clicked() {
            hit = Hit::Remove;
        }
    }
    if mine {
        r.context_menu(|ui| {
            if ui.button(remove()).clicked() {
                hit = Hit::Remove;
                ui.close();
            }
        });
    }
    let r = if cut { sa_kit::tip(r, &t.name, "") } else { r };
    let r = r.on_hover_cursor(egui::CursorIcon::PointingHand);
    if matches!(hit, Hit::None) && r.clicked() { Hit::Open } else { hit }
}
