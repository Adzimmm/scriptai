//! Small things the panels share.

use egui::text::{LayoutJob, TextFormat, TextWrapping};
use egui::text_selection::CCursorRange;
use egui::{Color32, Context, FontId, Galley, Id, Order, Pos2, Rect, Response, Role, Sense, Stroke, Ui, WidgetInfo};
use egui::{CornerRadius, Popup, PopupCloseBehavior, StrokeKind, pos2, vec2};
use sa_kit::{Face, font, line, pal, tr, trf};
use sa_model::PaperColor;
use sa_session::{SceneRow, Session};
use std::rc::Rc;
use std::sync::Arc;

/// "1 scene", "3 scenes".
pub fn many(n: usize, one: &'static str, more: &'static str) -> String {
    trf(if n == 1 { one } else { more }, &[&n])
}

/// The scene rows of the script as it is now, worked out again only when it changed.
#[derive(Default)]
pub struct Seen {
    /// The address tells two openings of one file apart: both start at the same revision.
    key: Option<(String, u64, usize)>,
    pub rows: Rc<Vec<SceneRow>>,
}

impl Seen {
    /// True when the script is another one than last time.
    pub fn read(&mut self, s: &Session) -> bool {
        let at = s.paras().as_ptr() as usize;
        if self.key.as_ref().is_some_and(|k| k.1 == s.revision() && k.2 == at && k.0 == s.project().uid) {
            return false;
        }
        self.key = Some((s.project().uid.clone(), s.revision(), at));
        self.rows = Rc::new(s.scene_rows());
        true
    }
}

/// Text over several lines, cut with "…" after `rows` of them.
pub fn wrapped(ui: &Ui, text: &str, f: FontId, color: Color32, width: f32, rows: usize) -> Arc<Galley> {
    let size = f.size;
    let format = TextFormat {
        line_height: Some((size * 1.4).round()),
        extra_letter_spacing: if size < 13.0 { 0.0 } else { -0.08 },
        ..TextFormat::simple(f, color)
    };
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

/// How far under the middle of a 13 pt line its letters stand: the same as in the kit's buttons.
const BASE: f32 = 5.25;

/// Paint text with its left end (or right end) at `x`. `y` is the middle of a line of 13 pt text, and the first row
/// stands on that line's baseline whatever its font and size, so that things side by side agree. Returns its width.
pub fn at(ui: &Ui, x: f32, y: f32, right: bool, g: Arc<Galley>) -> f32 {
    let w = g.size().x;
    let first = g.rows.first().and_then(|r| r.glyphs.first().map(|c| r.pos.y + c.pos.y));
    let up = first.map_or(g.size().y / 2.0, |b| b - BASE);
    ui.painter().galley(pos2(if right { x - w } else { x }, y - up), g, Color32::PLACEHOLDER);
    w
}

/// Production paper, a little darker at night.
pub fn paper(c: PaperColor, dark: bool) -> Color32 {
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
    let c = Color32::from_rgb(r, g, b);
    if dark { Color32::BLACK.lerp_to_gamma(c, 0.8) } else { c }
}

/// The nine papers in a row. Returns the one that was picked.
pub fn swatches(ui: &mut Ui, now: PaperColor, enabled: bool) -> Option<PaperColor> {
    let p = pal(ui);
    let mut hit = None;
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 4.0;
        for c in PaperColor::ALL {
            let sense = if enabled { Sense::click() } else { Sense::hover() };
            let (rect, r) = ui.allocate_exact_size(vec2(18.0, 22.0), sense);
            r.widget_info(|| WidgetInfo::selected(Role::RadioButton, enabled, c == now, tr(c.name())));
            // the first one stands on the left edge of what is above it
            let b = Rect::from_min_size(pos2(rect.left(), rect.center().y - 7.5), vec2(15.0, 15.0));
            let fill = if enabled { paper(c, p.dark) } else { paper(c, p.dark).gamma_multiply(0.5) };
            ui.painter().rect(b, CornerRadius::same(3), fill, Stroke::new(1.0, p.edge), StrokeKind::Inside);
            if c == now || (enabled && r.hovered()) || r.has_focus() {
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

/// The right-click menu of a row. Fields in it can be clicked; the lines close it themselves.
pub fn row_menu<R>(on: &Response, width: f32, add: impl FnOnce(&mut Ui) -> R) -> Option<R> {
    let p = if on.ctx.global_style().visuals.dark_mode { sa_kit::theme::DARK } else { sa_kit::theme::LIGHT };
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

/// The small name above the swatches in a menu.
pub fn menu_name(ui: &mut Ui, t: &str) {
    let p = pal(ui);
    let (rect, r) = ui.allocate_exact_size(vec2(ui.available_width(), 22.0), Sense::hover());
    r.widget_info(|| WidgetInfo::labeled(Role::Label, true, t));
    let g = line(ui, t, font(Face::Regular, 12.0), p.ink2, rect.width() - 16.0);
    at(ui, rect.left() + 8.0, rect.center().y, false, g);
}

/// A box over the window beside what it belongs to. The second value: a click outside asks it to close.
pub fn popover<R>(ctx: &Context, id: Id, to: Pos2, width: f32, add: impl FnOnce(&mut Ui) -> R) -> (R, bool) {
    let p = if ctx.global_style().visuals.dark_mode { sa_kit::theme::DARK } else { sa_kit::theme::LIGHT };
    // the click that opened it is still going on in its first frame
    let old = egui::AreaState::load(ctx, id).is_some() && ctx.memory(|m| m.areas().visible_last_frame(&layer(id)));
    let r = egui::Area::new(id)
        .order(Order::Foreground)
        .fixed_pos(to)
        .constrain_to(ctx.content_rect().shrink(8.0))
        .fade_in(false)
        .show(ctx, |ui| {
            sa_kit::menu_frame(&p).inner_margin(egui::Margin::same(12)).show(ui, |ui| {
                ui.set_width(width);
                add(ui)
            })
        });
    let out = ctx
        .input(|i| i.pointer.any_pressed() && i.pointer.interact_pos().is_some_and(|q| !r.response.rect.contains(q)));
    (r.inner.inner, old && out)
}

fn layer(id: Id) -> egui::LayerId {
    egui::LayerId::new(Order::Foreground, id)
}

/// Words typed outside the page go into the script when the writer pauses, each time as one Undo step. Not later than
/// the hand goes to ⌘, Control or the pointer: a save, another view or Quit may come next.
pub fn time_to_keep(ctx: &Context, typed: f64) -> bool {
    let pause = 1.5;
    let (now, away) = ctx.input(|i| (i.time, i.modifiers.command || i.modifiers.ctrl || i.pointer.is_moving()));
    let wait = pause - (now - typed);
    if away || wait <= 0.0 {
        return true;
    }
    ctx.request_repaint_after_secs(wait as f32 + 0.05);
    false
}

/// Put the keyboard in a field with all its text selected.
pub fn take_over(ctx: &Context, id: Id, text: &str) {
    ctx.memory_mut(|m| m.request_focus(id));
    let mut st = egui::text_edit::TextEditState::load(ctx, id).unwrap_or_default();
    st.cursor.set_char_range(Some(CCursorRange::select_all_str(text)));
    st.store(ctx, id);
}

/// One quiet line about what was just done, until the script changes again.
pub struct Said {
    text: String,
    revision: u64,
}

impl Said {
    pub fn new(text: String, s: &Session) -> Self {
        Said { text, revision: s.revision() }
    }
}

/// Shows the line (`rect` is its place) with Undo at its end. Gone after the next change.
pub fn show_said(ui: &mut Ui, said: &mut Option<Said>, rect: Rect, s: &mut Session) {
    if said.as_ref().is_some_and(|x| x.revision != s.revision()) {
        *said = None;
    }
    let Some(x) = said else { return };
    let p = pal(ui);
    ui.painter().rect_filled(rect, CornerRadius::ZERO, p.panel);
    ui.painter().hline(rect.x_range(), rect.top() + 0.5, Stroke::new(1.0, p.line));
    let inside = rect.shrink2(vec2(16.0, 0.0));
    let y = rect.center().y - 0.5;
    let undo = line(ui, tr("Undo"), font(Face::Regular, 12.0), p.app, 80.0);
    let hit =
        Rect::from_min_max(pos2(inside.right() - undo.size().x - 6.0, rect.top() + 4.0), rect.max - vec2(10.0, 3.0));
    let r = ui
        .interact(hit, ui.scope_id().with("said-undo"), Sense::click())
        .on_hover_cursor(egui::CursorIcon::PointingHand);
    r.widget_info(|| WidgetInfo::labeled(Role::Button, true, tr("Undo")));
    if r.hovered() || r.has_focus() {
        ui.painter().rect_filled(hit, CornerRadius::same(5), p.hover);
    }
    at(ui, inside.right(), y, true, undo);
    let g = line(ui, &x.text, font(Face::Regular, 12.0), p.ink2, hit.left() - inside.left() - 8.0);
    let w = at(ui, inside.left(), y, false, g);
    say(ui, Rect::from_min_size(inside.min, vec2(w, rect.height())), ui.scope_id().with("said"), &x.text);
    if sa_kit::tip(r, tr("Undo"), "⌘Z").clicked() {
        s.undo();
        *said = None;
    }
}
