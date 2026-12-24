//! The top of the window. It is also the title bar: empty parts move the window.

use crate::parts::at;
use crate::{Chrome, Event, View};
use egui::{Align, Layout, Rect, Role, Sense, Stroke, Ui, UiBuilder, ViewportCommand, WidgetInfo, pos2, vec2};
use sa_kit::{Button, Face, Icon, font, line, menu, menu_item, pal, segmented, tip, tr};
use sa_model::Element;
use sa_session::Session;

const HEIGHT: f32 = 52.0;
/// Room for the Mac's three buttons.
const BUTTONS: f32 = 84.0;

fn views(plan: bool) -> Vec<(View, &'static str)> {
    let mut v = vec![(View::Script, tr("Script")), (View::Scenes, tr("Scenes"))];
    if plan {
        v.extend([
            (View::Board, tr("Board")),
            (View::Breakdown, tr("Breakdown")),
            (View::Characters, tr("Characters")),
        ]);
    }
    v
}

/// 52 points high, drawn under the Mac's own window buttons: keep the first 84 points free (`buttons`: false in
/// full screen). Empty parts drag the window.
pub fn toolbar(ui: &mut Ui, s: &mut Session, c: &mut Chrome, buttons: bool) -> Vec<Event> {
    let p = pal(ui);
    let mut out = Vec::new();
    let (bar, _) = ui.allocate_exact_size(vec2(ui.available_width(), HEIGHT), Sense::hover());
    // not a stop for the Tab key: there is nothing to do here with it
    let back = ui.interact(bar, ui.scope_id().with("toolbar"), Sense::CLICK | Sense::DRAG);
    back.widget_info(|| WidgetInfo::labeled(Role::TitleBar, true, tr("Title bar")));
    sa_kit::area(ui, bar, sa_kit::Area::Pane);
    if sa_kit::glass().is_none() {
        ui.painter().hline(bar.x_range(), bar.bottom() - 0.5, Stroke::new(1.0, p.line));
    }
    if back.double_clicked() {
        let zoomed = ui.input(|i| i.viewport().maximized.unwrap_or(false));
        ui.ctx().send_viewport_cmd(ViewportCommand::Maximized(!zoomed));
    } else if back.drag_started_by(egui::PointerButton::Primary) {
        ui.ctx().send_viewport_cmd(ViewportCommand::StartDrag);
    }

    // words go first when it is narrow, icons stay
    let tight = bar.width() < if c.plan { 1080.0 } else { 860.0 };
    let writing = c.view == View::Script;
    let start = bar.left() + if buttons { BUTTONS } else { 12.0 };
    let area = Rect::from_min_max(pos2(start, bar.top()), pos2(bar.right() - 12.0, bar.bottom()));

    let b = UiBuilder::new().id_salt("left").max_rect(area).layout(Layout::left_to_right(Align::Center));
    let left = ui.scope_builder(b, |ui| {
        ui.spacing_mut().item_spacing.x = 8.0;
        // the map stands beside the page only
        let map = Button::icon_only(Icon::SidebarLeft, tr("Script Map")).tip(tr("Script Map"), "⌘\\");
        if map.chosen(c.map && writing).enabled(writing).show(ui).clicked() {
            c.map = !c.map;
        }
        let list = views(c.plan);
        if c.plan && bar.width() < 960.0 {
            let now = list.iter().find(|v| v.0 == c.view).map_or("", |v| v.1);
            let r = Button::new(now).menu().show(ui);
            menu(&r, 160.0, |ui| {
                for (v, name) in list {
                    if menu_item(ui, name, "", Some(v == c.view), true) {
                        c.view = v;
                    }
                }
            });
        } else {
            segmented(ui, &mut c.view, &list);
        }
    });

    let b = UiBuilder::new().id_salt("right").max_rect(area).layout(Layout::right_to_left(Align::Center));
    let right = ui.scope_builder(b, |ui| {
        ui.spacing_mut().item_spacing.x = 6.0;
        let r = Button::icon_only(Icon::SidebarRight, tr("Assistant")).tip(tr("Assistant"), "⌥⌘\\");
        if r.chosen(c.assistant).show(ui).clicked() {
            c.assistant = !c.assistant;
        }
        let export = if tight {
            Button::icon_only(Icon::Export, tr("Export"))
        } else {
            Button::new(tr("Export")).icon(Icon::Export).kind(sa_kit::Kind::Quiet)
        };
        if export.tip(tr("Export"), "⌘E").show(ui).clicked() {
            out.push(Event::Export);
        }
        if Button::icon_only(Icon::Search, tr("Find")).tip(tr("Find"), "⌘F").show(ui).clicked() {
            out.push(Event::Find);
        }
        if writing {
            ui.add_space(4.0);
            element_button(ui, s, &mut out);
        }
    });

    let gap = Rect::from_min_max(
        pos2(left.response.rect.right() + 16.0, bar.top()),
        pos2(right.response.rect.left() - 16.0, bar.bottom()),
    );
    if gap.width() >= 48.0 && title(ui, s, bar, gap) {
        out.push(Event::ScriptInfo);
    }
    out
}

fn element_button(ui: &mut Ui, s: &mut Session, out: &mut Vec<Event>) {
    let now = s.element();
    let b = Button::new(now.name()).menu().width(136.0).enabled(!s.is_read_only());
    let r = b.tip(tr("Element at the cursor"), "").show(ui);
    let mut pick = None;
    menu(&r, 200.0, |ui| {
        for e in Element::PICK {
            let keys = e.number().map_or(String::new(), |n| format!("⌘{n}"));
            if menu_item(ui, e.name(), &keys, Some(e == now), true) {
                pick = Some(e);
            }
        }
    });
    if let Some(e) = pick {
        s.set_element(e);
        out.push(Event::Reveal);
    }
}

/// Centred on the window when there is room, else in the space that is left. True when it was clicked.
fn title(ui: &mut Ui, s: &Session, bar: Rect, gap: Rect) -> bool {
    let p = pal(ui);
    let pad = 9.0;
    let dirty = s.is_dirty();
    let dot = if dirty { 12.0 } else { 0.0 };
    let most = (gap.width() - 2.0 * pad - dot).min(480.0);
    let draft = s.side().title_page.draft.trim();
    let name = line(ui, s.title(), font(Face::Semibold, 13.0), p.ink, most);
    let second = (!draft.is_empty()).then(|| line(ui, draft, font(Face::Regular, 13.0), p.ink2, 140.0));
    // the draft goes before the title is cut
    let second = second.filter(|g| name.size().x + 8.0 + g.size().x <= most);
    let w = dot + name.size().x + second.as_ref().map_or(0.0, |g| 8.0 + g.size().x) + 2.0 * pad;
    let left = (bar.center().x - w / 2.0).max(gap.left()).min(gap.right() - w);
    let rect = Rect::from_min_size(pos2(left, bar.center().y - 13.0), vec2(w, 26.0));
    let r = ui.interact(rect, ui.scope_id().with("title"), Sense::click());
    r.widget_info(|| WidgetInfo::labeled(Role::Button, true, format!("{} {draft}", s.title())));
    if r.hovered() || r.has_focus() {
        ui.painter().rect_filled(rect, 6.0, if r.is_pointer_button_down_on() { p.chosen } else { p.hover });
    }
    let (mut x, y) = (rect.left() + pad, rect.center().y);
    if dirty {
        ui.painter().circle_filled(pos2(x + 2.5, y), 2.5, p.ink3);
        x += dot;
    }
    x += at(ui, x, y, false, name) + 8.0;
    if let Some(g) = second {
        at(ui, x, y, false, g);
    }
    let hit = r.clicked();
    tip(r, if dirty { tr("Script info. There are changes not in the file yet") } else { tr("Script info") }, "");
    hit
}
