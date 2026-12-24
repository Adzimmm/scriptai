//! Small things the three screens share.

use egui::text::{LayoutJob, TextFormat, TextWrapping};
use egui::{Align, Color32, Context, CornerRadius, FontId, Galley, Id, Layout, Order, Pos2, Rect, Response, Role};
use egui::{Popup, PopupCloseBehavior, Sense, Stroke, StrokeKind, Ui, UiBuilder, WidgetInfo, pos2, vec2};
use egui::{TextBuffer, TextEdit};
use sa_kit::{Face, font, line, pal, tr, trf};
use sa_model::PaperColor;
use sa_session::Session;
use std::sync::Arc;

/// The strip with a screen's name and buttons.
pub const HEAD: f32 = 52.0;

/// "1 scene", "3 scenes".
pub fn many(n: usize, one: &'static str, more: &'static str) -> String {
    trf(if n == 1 { one } else { more }, &[&n])
}

/// Which script, as it is now. The address tells two openings of one file apart.
pub type Now = (u64, usize);
pub fn now(s: &Session) -> Now {
    (s.revision(), s.paras().as_ptr() as usize)
}

/// Text over several lines, cut with "…" after `rows` of them.
pub fn wrapped(
    ui: &Ui,
    text: &str,
    f: FontId,
    color: Color32,
    width: f32,
    rows: usize,
    line_height: f32,
) -> Arc<Galley> {
    let format = TextFormat { line_height: Some(line_height), ..TextFormat::simple(f, color) };
    let mut job = LayoutJob::default();
    job.append(text, 0.0, format);
    job.wrap = TextWrapping { max_width: width.max(1.0), max_rows: rows, ..Default::default() };
    ui.fonts_mut(|f| f.layout_job(job))
}

/// Read out by VoiceOver: words that are only painted.
pub fn say(ui: &Ui, rect: Rect, id: Id, text: &str) -> Response {
    let r = ui.interact(rect, id, Sense::hover());
    r.widget_info(|| WidgetInfo::labeled(Role::Label, true, text));
    r
}

/// Paint one line with its left end (or right end) at `x`, centred on `y`. Returns its width.
pub fn at(ui: &Ui, x: f32, y: f32, right: bool, g: Arc<Galley>) -> f32 {
    let w = g.size().x;
    ui.painter().galley(pos2(if right { x - w } else { x }, y - g.size().y / 2.0), g, Color32::PLACEHOLDER);
    w
}

/// A Ui in a place of its own. What follows in `ui` is not moved by it.
pub fn inside<R>(ui: &mut Ui, name: &str, rect: Rect, layout: Layout, add: impl FnOnce(&mut Ui) -> R) -> R {
    add(&mut ui.new_child(UiBuilder::new().id_salt(name).max_rect(rect).layout(layout)))
}

/// The kit's row for things that are only painted in it.
pub fn painted_row(ui: &mut Ui, id: Id, height: f32, chosen: bool, paint: impl FnOnce(&Ui, Rect)) -> Response {
    let add = |ui: &mut Ui| {
        let room = ui.max_rect();
        ui.expand_to_include_rect(room);
        paint(ui, room);
    };
    sa_kit::row(ui, id, height, chosen, add).response
}

/// The name of a screen, what it holds, and its buttons from the right. Returns what `tools` returns.
pub fn head<R>(ui: &mut Ui, rect: Rect, name: &str, detail: &str, tools: impl FnOnce(&mut Ui) -> R) -> R {
    let p = pal(ui);
    let room = rect.shrink2(vec2(24.0, 0.0));
    let (used, out) = inside(ui, "head", room, Layout::right_to_left(Align::Center), |ui| {
        ui.spacing_mut().item_spacing.x = 8.0;
        let out = tools(ui);
        (ui.min_rect().left(), out)
    });
    let room_left = used - room.left() - 16.0;
    let y = rect.center().y;
    let w = at(ui, room.left(), y, false, line(ui, name, font(Face::Semibold, 17.0), p.ink, room_left));
    if room_left - w > 60.0 {
        let g = line(ui, detail, font(Face::Regular, 13.0), p.ink2, room_left - w - 12.0);
        let x = room.left() + w + 12.0;
        let gw = at(ui, x, y + 1.0, false, g);
        say(ui, Rect::from_min_size(pos2(x, y - 10.0), vec2(gw, 20.0)), ui.scope_id().with("head-detail"), detail);
    }
    out
}

/// One line in the middle of an empty place.
pub fn empty(ui: &Ui, rect: Rect, words: &str) {
    let c = pal(ui).ink2;
    let g = wrapped(ui, words, font(Face::Regular, 13.0), c, (rect.width() - 48.0).min(380.0), 4, 19.0);
    let place = Rect::from_center_size(rect.center(), g.size());
    ui.painter().galley(place.min, g, c);
    say(ui, place, ui.scope_id().with(("empty", words)), words);
}

/// Production paper; at night a dark sheet with a tint of it, so that the ink on it stays light.
pub fn paper(ui: &Ui, c: PaperColor) -> Color32 {
    let p = pal(ui);
    if c == PaperColor::White {
        return p.paper;
    }
    if p.dark { p.paper.lerp_to_gamma(swatch(c), 0.34) } else { Color32::WHITE.lerp_to_gamma(swatch(c), 0.72) }
}

fn swatch(c: PaperColor) -> Color32 {
    let v: u32 = match c {
        PaperColor::White => 0xFFFFFF,
        PaperColor::Blue => 0xBBD8F0,
        PaperColor::Pink => 0xF5BFCF,
        PaperColor::Yellow => 0xF8E681,
        PaperColor::Green => 0xBFE0B4,
        PaperColor::Goldenrod => 0xEDBC4A,
        PaperColor::Buff => 0xE6D0A2,
        PaperColor::Salmon => 0xF6AE90,
        PaperColor::Cherry => 0xDE7380,
    };
    let [_, r, g, b] = v.to_be_bytes();
    Color32::from_rgb(r, g, b)
}

/// The nine papers in a row. Returns the one that was picked.
pub fn swatches(ui: &mut Ui, now: PaperColor) -> Option<PaperColor> {
    let p = pal(ui);
    let mut hit = None;
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 4.0;
        for c in PaperColor::ALL {
            let (rect, r) = ui.allocate_exact_size(vec2(18.0, 22.0), Sense::click());
            r.widget_info(|| WidgetInfo::selected(Role::RadioButton, true, c == now, tr(c.name())));
            let b = Rect::from_center_size(rect.center(), vec2(15.0, 15.0));
            ui.painter().rect(b, CornerRadius::same(3), swatch(c), Stroke::new(1.0, p.edge), StrokeKind::Inside);
            if c == now || r.hovered() || r.has_focus() {
                let k = if c == now { p.ink } else { p.ink3 };
                let ring = b.expand(1.5);
                ui.painter().rect_stroke(ring, CornerRadius::same(4), Stroke::new(1.5, k), StrokeKind::Outside);
            }
            if r.clicked() && c != now {
                hit = Some(c);
            }
            sa_kit::tip(r, tr(c.name()), "");
        }
    });
    hit
}

/// The right-click menu of a card or row. Swatches in it can be clicked; the lines close it themselves.
pub fn right_menu<R>(on: &Response, width: f32, add: impl FnOnce(&mut Ui) -> R) -> Option<R> {
    let p = theme(&on.ctx);
    Popup::context_menu(on)
        .close_behavior(PopupCloseBehavior::CloseOnClickOutside)
        .frame(sa_kit::menu_frame(&p))
        .width(width)
        .show(|ui| {
            ui.set_width(width);
            ui.spacing_mut().item_spacing.y = 0.0;
            add(ui)
        })
        .map(|r| r.inner)
}

pub fn theme(ctx: &Context) -> sa_kit::Palette {
    if ctx.global_style().visuals.dark_mode { sa_kit::theme::DARK } else { sa_kit::theme::LIGHT }
}

/// A box over the window beside what it belongs to. The second value: a click outside asks it to close.
pub fn popover<R>(ctx: &Context, id: Id, to: Pos2, width: f32, add: impl FnOnce(&mut Ui) -> R) -> (R, bool) {
    let p = theme(ctx);
    let layer = egui::LayerId::new(Order::Foreground, id);
    // the click that opened it is still going on in its first frame
    let old = egui::AreaState::load(ctx, id).is_some() && ctx.memory(|m| m.areas().visible_last_frame(&layer));
    let r = egui::Area::new(id)
        .order(Order::Foreground)
        .fixed_pos(to)
        .constrain_to(ctx.content_rect().shrink(8.0))
        .fade_in(false)
        .show(ctx, |ui| {
            sa_kit::menu_frame(&p).inner_margin(egui::Margin::same(14)).show(ui, |ui| {
                ui.set_width(width);
                add(ui)
            })
        });
    let out = ctx
        .input(|i| i.pointer.any_pressed() && i.pointer.interact_pos().is_some_and(|q| !r.response.rect.contains(q)));
    (r.inner.inner, old && out)
}

/// A dashed green edge: made by the AI and not kept yet.
pub fn dashed(ui: &Ui, rect: Rect) {
    let r = rect.shrink(0.5);
    let path = [r.left_top(), r.right_top(), r.right_bottom(), r.left_bottom(), r.left_top()];
    ui.painter().extend(egui::Shape::dashed_line(&path, Stroke::new(1.0, pal(ui).ai), 4.0, 3.0));
}

/// Painting above everything else, for what is under the pointer in a drag.
pub fn on_top(ctx: &Context) -> Ui {
    let layer = egui::LayerId::new(Order::Tooltip, Id::unique("plan-drag"));
    let mut ui = Ui::new(ctx.clone(), Id::unique("plan-drag-ui"), UiBuilder::new().layer_id(layer));
    ui.set_clip_rect(ctx.content_rect());
    ui
}

/// Words beside the pointer: a name and what letting go does.
pub fn beside_pointer(ctx: &Context, name: &str, script: bool, effect: &str) {
    let Some(q) = ctx.input(|i| i.pointer.interact_pos()) else { return };
    let ui = on_top(ctx);
    let p = pal(&ui);
    let f = if script { font(Face::ScriptBold, 13.0) } else { font(Face::Medium, 13.0) };
    let a = line(&ui, name, f, p.ink, 300.0);
    let b = line(&ui, effect, font(Face::Regular, 12.0), p.ink2, 300.0);
    let size = vec2(a.size().x.max(b.size().x) + 24.0, 48.0);
    let room = ctx.content_rect().shrink(8.0);
    let min = pos2((q.x + 14.0).min(room.right() - size.x), (q.y - 12.0 - size.y).max(room.top()));
    let rect = Rect::from_min_size(min, size);
    let r = CornerRadius::same(6);
    ui.painter().add(p.popup_shadow().as_shape(rect, r));
    ui.painter().rect(rect, r, p.raised, Stroke::new(1.0, p.line), StrokeKind::Inside);
    at(&ui, rect.left() + 12.0, rect.top() + 16.0, false, a);
    at(&ui, rect.left() + 12.0, rect.top() + 34.0, false, b);
}

/// Put the keyboard in a field, with the cursor at its end.
pub fn put_cursor(ctx: &Context, id: Id, text: &str) {
    ctx.memory_mut(|m| m.request_focus(id));
    let mut st = egui::text_edit::TextEditState::load(ctx, id).unwrap_or_default();
    let end = egui::text::CCursor::new(text.chars().count());
    st.cursor.set_char_range(Some(egui::text::CCursorRange::one(end)));
    st.store(ctx, id);
}

/// One quiet line about what was just done, with Undo, until the script changes again.
pub struct Said {
    text: String,
    now: Now,
}

impl Said {
    pub fn new(text: String, s: &Session) -> Self {
        Said { text, now: now(s) }
    }
}

/// A small sheet at the bottom centre of `room`.
pub fn show_said(ui: &mut Ui, said: &mut Option<Said>, room: Rect, s: &mut Session) {
    if said.as_ref().is_some_and(|x| x.now != now(s)) {
        *said = None;
    }
    let Some(x) = said else { return };
    let p = pal(ui);
    let g = line(ui, &x.text, font(Face::Regular, 13.0), p.ink, room.width() - 140.0);
    let size = vec2(g.size().x + 90.0, 36.0);
    let rect = Rect::from_center_size(pos2(room.center().x, room.bottom() - 34.0), size);
    let round = CornerRadius::same(8);
    ui.painter().add(p.popup_shadow().as_shape(rect, round));
    ui.painter().rect(rect, round, p.raised, Stroke::new(1.0, p.line), StrokeKind::Inside);
    say(ui, rect, ui.scope_id().with("said"), &x.text);
    at(ui, rect.left() + 14.0, rect.center().y, false, g);
    let undo = Rect::from_min_max(pos2(rect.right() - 66.0, rect.top()), rect.max - vec2(5.0, 0.0));
    let hit = inside(ui, "said-undo", undo, Layout::right_to_left(Align::Center), |ui| sa_kit::quiet(ui, tr("Undo")));
    if hit {
        s.undo();
        *said = None;
    }
}

/// Writing on the same lines the text has when it is only painted, with no box around it.
pub struct Lined<'a> {
    pub id: Id,
    pub font: FontId,
    pub line_height: f32,
    /// Read out by VoiceOver.
    pub name: &'a str,
    pub hint: &'a str,
    /// Return adds a line.
    pub enter: bool,
}

impl Lined<'_> {
    /// Fills the width of `ui`.
    pub fn show(self, ui: &mut Ui, t: &mut String) -> Response {
        let p = pal(ui);
        let (f, line_height, w) = (self.font, self.line_height, ui.max_rect().width());
        let mut layouter = |ui: &Ui, buf: &dyn TextBuffer, wrap: f32| {
            let format = TextFormat { line_height: Some(line_height), ..TextFormat::simple(f.clone(), p.ink) };
            let mut job = LayoutJob::default();
            job.append(buf.as_str(), 0.0, format);
            job.wrap.max_width = wrap;
            job.keep_trailing_whitespace = true;
            ui.fonts_mut(|x| x.layout_job(job))
        };
        let empty = t.is_empty();
        let at = ui.max_rect().min;
        // the theme makes a field as tall as a button
        ui.spacing_mut().interact_size.y = 0.0;
        let mut e = TextEdit::multiline(t)
            .id(self.id)
            .layouter(&mut layouter)
            .desired_width(w)
            .desired_rows(1)
            .frame(egui::Frame::NONE);
        if !self.enter {
            e = e.return_key(None);
        }
        let r = e.show(ui).response.response;
        if empty && !self.hint.is_empty() {
            let g = wrapped(ui, self.hint, f, p.ink3, w, 1, line_height);
            ui.painter().galley(at, g, p.ink3);
        }
        ui.ctx().accesskit_node_builder(self.id, |n| n.set_label(self.name));
        r
    }
}
