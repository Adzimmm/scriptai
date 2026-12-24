//! Controls. All are 26 points high or less, square-shouldered (6 pt corners) and quiet until the pointer is on them.

use crate::{Face, Icon, Palette, font, paint_icon, pal};
use egui::text::{LayoutJob, TextFormat};
use egui::{
    Align, Align2, Color32, CornerRadius, CursorIcon, FontId, Frame, Galley, Id, InnerResponse, Margin, Popup, Rect,
    Response, Role, Sense, Stroke, StrokeKind, TextEdit, Ui, Vec2, WidgetInfo, pos2, vec2,
};
use std::sync::Arc;

pub const CONTROL: f32 = 26.0;
const R: CornerRadius = CornerRadius::same(6);

// ---- text ------------------------------------------------------------------------------------------------------------

/// One line, cut with "…" when wider than `width`.
pub fn line(ui: &Ui, text: &str, font: FontId, color: Color32, width: f32) -> Arc<Galley> {
    let mut job = LayoutJob::simple_singleline(crate::keys_text(text).into_owned(), font, color);
    job.wrap = egui::text::TextWrapping::truncate_at_width(width.max(1.0));
    // digits of one width, so that numbers do not dance
    for s in &mut job.sections {
        s.format.extra_letter_spacing = tracking(&s.format.font_id);
        s.format.font_features = egui::epaint::text::FontFeatures::new([(b"tnum", 1)]);
    }
    ui.fonts_mut(|f| f.layout_job(job))
}

/// Apple's own letter spacing for the interface font.
fn tracking(f: &FontId) -> f32 {
    match (&f.family, f.size) {
        (egui::FontFamily::Name(n), _) if n.starts_with("script") => 0.0,
        (_, s) if s < 12.0 => 0.05,
        (_, s) if s < 13.0 => 0.0,
        (_, s) if s < 15.0 => -0.08,
        (_, s) if s < 17.0 => -0.23,
        _ => -0.43,
    }
}

fn put(ui: &mut Ui, text: &str, f: FontId, c: Color32) -> Response {
    let g = line(ui, text, f, c, ui.available_width());
    let (rect, r) = ui.allocate_exact_size(g.size(), Sense::hover());
    ui.painter().galley(rect.min, g, c);
    r.widget_info(|| WidgetInfo::labeled(Role::Label, true, text));
    r
}

/// Normal text, 13 pt.
pub fn text(ui: &mut Ui, t: &str) -> Response {
    let c = pal(ui).ink;
    put(ui, t, font(Face::Regular, 13.0), c)
}
/// Second text: details, units. 12 pt.
pub fn note(ui: &mut Ui, t: &str) -> Response {
    let c = pal(ui).ink2;
    put(ui, t, font(Face::Regular, 12.0), c)
}
pub fn strong(ui: &mut Ui, t: &str) -> Response {
    let c = pal(ui).ink;
    put(ui, t, font(Face::Semibold, 13.0), c)
}
/// The name of a screen or sheet, 17 pt.
pub fn title(ui: &mut Ui, t: &str) -> Response {
    let c = pal(ui).ink;
    put(ui, t, font(Face::Semibold, 17.0), c)
}
/// The name of a group in a panel. Not capitals.
pub fn section(ui: &mut Ui, t: &str) -> Response {
    let c = pal(ui).ink2;
    put(ui, t, font(Face::Medium, 12.0), c)
}
/// Text that wraps over several lines.
pub fn paragraph(ui: &mut Ui, t: &str, size: f32, color: Color32) -> Response {
    let mut job = LayoutJob::default();
    let f = TextFormat {
        line_height: Some((size * 1.45).round()),
        extra_letter_spacing: if size < 13.0 { 0.0 } else { -0.08 },
        ..TextFormat::simple(font(Face::Regular, size), color)
    };
    job.append(&crate::keys_text(t), 0.0, f);
    job.wrap.max_width = ui.available_width();
    let g = ui.fonts_mut(|f| f.layout_job(job));
    let (rect, r) = ui.allocate_exact_size(g.size(), Sense::hover());
    ui.painter().galley(rect.min, g, color);
    r.widget_info(|| WidgetInfo::labeled(Role::Label, true, t));
    r
}

// ---- buttons ---------------------------------------------------------------------------------------------------------

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Kind {
    /// White with an edge.
    #[default]
    Plain,
    /// Ink, white text. At most one in a view.
    Primary,
    /// No edge until the pointer is on it.
    Quiet,
    /// Accepts the AI's text: green.
    Ai,
    /// Takes something away: red text.
    Danger,
}

#[must_use = "call .show(ui)"]
pub struct Button<'a> {
    text: &'a str,
    icon: Option<Icon>,
    kind: Kind,
    enabled: bool,
    chosen: bool,
    menu: bool,
    tip: Option<(&'a str, &'a str)>,
    width: Option<f32>,
}

impl<'a> Button<'a> {
    pub fn new(text: &'a str) -> Self {
        Button {
            text,
            icon: None,
            kind: Kind::Plain,
            enabled: true,
            chosen: false,
            menu: false,
            tip: None,
            width: None,
        }
    }
    /// Only a symbol; `name` is read out and shown as the tip.
    pub fn icon_only(icon: Icon, name: &'a str) -> Self {
        Button { icon: Some(icon), tip: Some((name, "")), kind: Kind::Quiet, ..Button::new("") }
    }
    pub fn icon(mut self, i: Icon) -> Self {
        self.icon = Some(i);
        self
    }
    pub fn kind(mut self, k: Kind) -> Self {
        self.kind = k;
        self
    }
    pub fn enabled(mut self, e: bool) -> Self {
        self.enabled = e;
        self
    }
    /// Stays pressed: a panel that is open, a style that is on.
    pub fn chosen(mut self, c: bool) -> Self {
        self.chosen = c;
        self
    }
    /// A small arrow: opens a menu.
    pub fn menu(mut self) -> Self {
        self.menu = true;
        self
    }
    /// The tip under the pointer and its shortcut ("⌘E", or "").
    pub fn tip(mut self, text: &'a str, keys: &'a str) -> Self {
        self.tip = Some((text, keys));
        self
    }
    pub fn width(mut self, w: f32) -> Self {
        self.width = Some(w);
        self
    }

    pub fn show(self, ui: &mut Ui) -> Response {
        let p = pal(ui);
        let face = if self.kind == Kind::Quiet || self.kind == Kind::Plain { Face::Regular } else { Face::Medium };
        let base = match self.kind {
            Kind::Primary => p.panel,
            Kind::Ai => {
                if p.dark {
                    p.desk
                } else {
                    Color32::WHITE
                }
            }
            Kind::Danger => p.problem,
            _ => p.ink,
        };
        let color = if self.enabled { base } else { base.gamma_multiply(0.42) };
        let g = line(ui, self.text, font(face, 13.0), color, f32::INFINITY);
        let bare = self.text.is_empty();
        let iw = if self.icon.is_some() { 18.0 } else { 0.0 };
        let gap = if self.icon.is_some() && !bare { 5.0 } else { 0.0 };
        let mw = if self.menu { 14.0 } else { 0.0 };
        let inner = iw + gap + g.size().x + mw;
        let pad = if bare { 5.0 } else { 11.0 };
        let w = self.width.unwrap_or(inner + 2.0 * pad).max(CONTROL);
        let sense = if self.enabled { Sense::click() } else { Sense::hover() };
        let (rect, r) = ui.allocate_exact_size(vec2(w, CONTROL), sense);
        let name = if bare { self.tip.map_or("", |t| t.0) } else { self.text };
        r.widget_info(|| WidgetInfo::selected(Role::Button, self.enabled, self.chosen, name));
        if ui.is_rect_visible(rect) {
            let (over, down) = (self.enabled && r.hovered(), self.enabled && r.is_pointer_button_down_on());
            let (fill, edge) = match self.kind {
                Kind::Primary | Kind::Ai => {
                    let c = if self.kind == Kind::Ai { p.ai } else { p.ink };
                    let c = if !self.enabled {
                        c.gamma_multiply(0.35)
                    } else if down {
                        c.gamma_multiply(0.75)
                    } else if over {
                        c.gamma_multiply(0.88)
                    } else {
                        c
                    };
                    (c, Color32::TRANSPARENT)
                }
                Kind::Plain | Kind::Danger => (
                    if down || self.chosen {
                        p.chosen
                    } else if over {
                        p.hover
                    } else {
                        p.field
                    },
                    p.edge,
                ),
                Kind::Quiet => (
                    if down || self.chosen {
                        p.chosen
                    } else if over {
                        p.hover
                    } else {
                        Color32::TRANSPARENT
                    },
                    Color32::TRANSPARENT,
                ),
            };
            ui.painter().rect(rect, R, fill, Stroke::new(1.0, edge), StrokeKind::Inside);
            focus_ring(ui, &r, rect);
            let mut x = rect.center().x - inner / 2.0;
            if let Some(i) = self.icon {
                let ir = Rect::from_center_size(pos2(x + iw / 2.0, rect.center().y), Vec2::splat(iw));
                paint_icon(ui, i, ir, if bare { 14.0 } else { 13.0 }, color);
                x += iw + gap;
            }
            let gw = g.size().x;
            ui.painter().galley(pos2(x, rect.center().y - g.size().y / 2.0), g, color);
            if self.menu {
                let ir = Rect::from_center_size(pos2(x + gw + 9.0, rect.center().y), Vec2::splat(10.0));
                paint_icon(ui, Icon::Down, ir, 9.0, if self.enabled { p.ink2 } else { p.ink3 });
            }
        }
        match self.tip {
            Some((t, k)) => tip(r, t, k),
            None => r,
        }
    }
}

pub fn button(ui: &mut Ui, text: &str) -> bool {
    Button::new(text).show(ui).clicked()
}
pub fn primary(ui: &mut Ui, text: &str) -> bool {
    Button::new(text).kind(Kind::Primary).show(ui).clicked()
}
pub fn quiet(ui: &mut Ui, text: &str) -> bool {
    Button::new(text).kind(Kind::Quiet).show(ui).clicked()
}

/// Words that act: "Show", "Change…".
pub fn link(ui: &mut Ui, t: &str) -> Response {
    let p = pal(ui);
    let g = line(ui, t, font(Face::Regular, 13.0), p.app, ui.available_width());
    let (rect, r) = ui.allocate_exact_size(g.size(), Sense::click());
    let y = rect.bottom() - 1.0;
    if r.hovered() || r.has_focus() {
        ui.painter().hline(rect.x_range(), y, Stroke::new(1.0, p.app));
    }
    ui.painter().galley(rect.min, g, p.app);
    r.widget_info(|| WidgetInfo::labeled(Role::Link, true, t));
    r.on_hover_cursor(CursorIcon::PointingHand)
}

/// A tip with an optional shortcut in lighter text.
pub fn tip(r: Response, t: &str, keys: &str) -> Response {
    r.on_hover_ui(|ui| {
        ui.horizontal(|ui| {
            put(ui, t, font(Face::Regular, 12.0), pal(ui).ink);
            if !keys.is_empty() {
                put(ui, keys, font(Face::Regular, 12.0), pal(ui).ink3);
            }
        });
    })
}

/// Shown only when the keyboard put the focus there.
fn focus_ring(ui: &Ui, r: &Response, rect: Rect) {
    if r.has_focus() {
        ui.painter().rect_stroke(
            rect.expand(1.5),
            CornerRadius::same(7),
            Stroke::new(2.0, pal(ui).app),
            StrokeKind::Outside,
        );
    }
}

// ---- choices ---------------------------------------------------------------------------------------------------------

/// Two to five words side by side, one chosen. True when it changed.
pub fn segmented<T: PartialEq + Copy>(ui: &mut Ui, value: &mut T, items: &[(T, &str)]) -> bool {
    let p = pal(ui);
    let gs: Vec<_> = items
        .iter()
        .map(|(v, t)| {
            let on = v == value;
            line(
                ui,
                t,
                font(if on { Face::Medium } else { Face::Regular }, 13.0),
                if on { p.ink } else { p.ink2 },
                f32::INFINITY,
            )
        })
        .collect();
    let w: f32 = gs.iter().map(|g| g.size().x + 22.0).sum::<f32>() + 4.0;
    let (rect, whole) = ui.allocate_exact_size(vec2(w, CONTROL), Sense::hover());
    ui.painter().rect_filled(rect, R, p.chosen);
    let mut x = rect.left() + 2.0;
    let mut changed = false;
    for (i, ((v, t), g)) in items.iter().zip(gs).enumerate() {
        let cell = Rect::from_min_size(pos2(x, rect.top() + 2.0), vec2(g.size().x + 22.0, CONTROL - 4.0));
        x = cell.right();
        let r = ui.interact(cell, whole.id.with(i), Sense::click());
        let on = v == value;
        r.widget_info(|| WidgetInfo::selected(Role::RadioButton, true, on, *t));
        if on {
            let fill = if p.dark { p.ink3.gamma_multiply(0.55) } else { p.raised };
            ui.painter().rect(cell, CornerRadius::same(5), fill, Stroke::new(0.5, p.edge), StrokeKind::Inside);
        }
        focus_ring(ui, &r, cell);
        ui.painter().galley(cell.center() - g.size() / 2.0, g, p.ink);
        if r.clicked() && !on {
            *value = *v;
            changed = true;
        }
    }
    changed
}

/// On and off. Ink when on. True when it changed.
pub fn switch(ui: &mut Ui, on: &mut bool, name: &str) -> bool {
    let p = pal(ui);
    let (rect, r) = ui.allocate_exact_size(vec2(34.0, 20.0), Sense::click());
    if r.clicked() {
        *on = !*on;
    }
    r.widget_info(|| WidgetInfo::selected(Role::CheckBox, true, *on, name));
    let t = ui.ctx().animate_bool(r.id, *on);
    let track = p.edge.lerp_to_gamma(p.ink, t);
    ui.painter().rect_filled(rect, CornerRadius::same(10), track);
    let c = pos2(egui::lerp(rect.left() + 10.0..=rect.right() - 10.0, t), rect.center().y);
    ui.painter().circle_filled(c, 8.0, if p.dark && *on { p.panel } else { Color32::WHITE });
    focus_ring(ui, &r, rect);
    r.clicked()
}

/// A tick box with its words. True when it changed.
pub fn check(ui: &mut Ui, on: &mut bool, label: &str) -> bool {
    let p = pal(ui);
    let g = line(ui, label, font(Face::Regular, 13.0), p.ink, ui.available_width() - 24.0);
    let (rect, r) = ui.allocate_exact_size(vec2(24.0 + g.size().x, 22.0), Sense::click());
    if r.clicked() {
        *on = !*on;
    }
    r.widget_info(|| WidgetInfo::selected(Role::CheckBox, true, *on, label));
    let b = Rect::from_center_size(pos2(rect.left() + 8.0, rect.center().y), Vec2::splat(15.0));
    let (fill, edge) = if *on { (p.ink, p.ink) } else { (p.field, if r.hovered() { p.ink3 } else { p.edge }) };
    ui.painter().rect(b, CornerRadius::same(4), fill, Stroke::new(1.0, edge), StrokeKind::Inside);
    if *on {
        paint_icon(ui, Icon::Check, b, 9.0, p.panel);
    }
    focus_ring(ui, &r, b);
    ui.painter().galley(pos2(rect.left() + 24.0, rect.center().y - g.size().y / 2.0), g, p.ink);
    r.clicked()
}

/// A round choice with its words and a second line. True when it was picked.
pub fn radio(ui: &mut Ui, on: bool, label: &str, detail: &str) -> bool {
    let p = pal(ui);
    let w = ui.available_width();
    let a = line(ui, label, font(Face::Regular, 13.0), p.ink, w - 24.0);
    let b = (!detail.is_empty()).then(|| line(ui, detail, font(Face::Regular, 12.0), p.ink2, w - 24.0));
    let h = if b.is_some() { 40.0 } else { 24.0 };
    let (rect, r) = ui.allocate_exact_size(vec2(w, h), Sense::click());
    r.widget_info(|| WidgetInfo::selected(Role::RadioButton, true, on, label));
    let c = pos2(rect.left() + 8.0, rect.top() + 12.0);
    ui.painter().circle(c, 7.5, if on { p.ink } else { p.field }, Stroke::new(1.0, if on { p.ink } else { p.edge }));
    if on {
        ui.painter().circle_filled(c, 3.0, p.panel);
    }
    if r.has_focus() {
        ui.painter().circle_stroke(c, 10.0, Stroke::new(2.0, p.app));
    }
    ui.painter().galley(pos2(rect.left() + 24.0, c.y - a.size().y / 2.0), a, p.ink);
    if let Some(b) = b {
        ui.painter().galley(pos2(rect.left() + 24.0, rect.top() + 21.0), b, p.ink2);
    }
    r.clicked() && !on
}

// ---- fields ----------------------------------------------------------------------------------------------------------

#[must_use = "call .show(ui)"]
pub struct Field<'a> {
    text: &'a mut String,
    hint: &'a str,
    name: &'a str,
    id: Option<Id>,
    width: f32,
    rows: usize,
    font: FontId,
    icon: Option<Icon>,
    bare: bool,
}

impl<'a> Field<'a> {
    pub fn new(text: &'a mut String) -> Self {
        Field {
            text,
            hint: "",
            name: "",
            id: None,
            width: f32::INFINITY,
            rows: 1,
            font: font(Face::Regular, 13.0),
            icon: None,
            bare: false,
        }
    }
    pub fn hint(mut self, h: &'a str) -> Self {
        self.hint = h;
        self
    }
    /// Read out by VoiceOver; the hint is used when it is not given.
    pub fn name(mut self, n: &'a str) -> Self {
        self.name = n;
        self
    }
    pub fn id(mut self, id: Id) -> Self {
        self.id = Some(id);
        self
    }
    pub fn width(mut self, w: f32) -> Self {
        self.width = w;
        self
    }
    /// More than one line; Return adds a line.
    pub fn rows(mut self, r: usize) -> Self {
        self.rows = r;
        self
    }
    /// Text that belongs to the script.
    pub fn script(mut self) -> Self {
        self.font = crate::script(13.0);
        self
    }
    pub fn icon(mut self, i: Icon) -> Self {
        self.icon = Some(i);
        self
    }
    /// No box around it (inside a row or a box of its own).
    pub fn bare(mut self) -> Self {
        self.bare = true;
        self
    }

    pub fn show(self, ui: &mut Ui) -> Response {
        let p = pal(ui);
        let width = self.width.min(ui.available_width());
        let left = if self.icon.is_some() {
            26
        } else if self.bare {
            0
        } else {
            8
        };
        let margin = Margin { left, right: if self.bare { 0 } else { 8 }, top: 5, bottom: 5 };
        let hint = egui::RichText::new(self.hint).color(p.ink3).font(self.font.clone());
        let mut e = if self.rows > 1 { TextEdit::multiline(self.text) } else { TextEdit::singleline(self.text) };
        if let Some(id) = self.id {
            e = e.id(id);
        }
        let e = e
            .font(self.font)
            .hint_text(hint)
            .text_color(p.ink)
            .desired_rows(self.rows)
            .desired_width(width)
            .min_size(vec2(0.0, CONTROL))
            .align(if self.rows > 1 { Align2::LEFT_TOP } else { Align2::LEFT_CENTER })
            .frame(Frame::new().inner_margin(margin));
        let back = ui.painter().add(egui::Shape::Noop);
        let r = e.show(ui).response.response;
        let name = if self.name.is_empty() { self.hint } else { self.name }.to_owned();
        if !name.is_empty() {
            ui.ctx().accesskit_node_builder(r.id, |n| n.set_label(name));
        }
        if !self.bare {
            let stroke = if r.has_focus() { Stroke::new(2.0, p.app) } else { Stroke::new(1.0, p.edge) };
            let s = egui::epaint::RectShape::new(r.rect, R, p.field, stroke, StrokeKind::Inside);
            ui.painter().set(back, s);
        }
        if let Some(i) = self.icon {
            let ir = Rect::from_min_size(r.rect.min, vec2(26.0, CONTROL));
            paint_icon(ui, i, ir, 12.0, p.ink3);
        }
        r
    }
}

// ---- menus -----------------------------------------------------------------------------------------------------------

/// Opens under a button; closes by itself on a click, Esc or a click outside.
pub fn menu<R>(opener: &Response, width: f32, add: impl FnOnce(&mut Ui) -> R) -> Option<InnerResponse<R>> {
    Popup::menu(opener).gap(4.0).frame(menu_frame_ctx(&opener.ctx)).width(width).show(|ui| {
        ui.set_width(width);
        ui.spacing_mut().item_spacing.y = 0.0;
        add(ui)
    })
}

/// The same menu for a right click.
pub fn context_menu<R>(on: &Response, width: f32, add: impl FnOnce(&mut Ui) -> R) -> Option<InnerResponse<R>> {
    Popup::context_menu(on).frame(menu_frame_ctx(&on.ctx)).width(width).show(|ui| {
        ui.set_width(width);
        ui.spacing_mut().item_spacing.y = 0.0;
        add(ui)
    })
}

fn menu_frame_ctx(ctx: &egui::Context) -> Frame {
    menu_frame(&if ctx.global_style().visuals.dark_mode { crate::theme::DARK } else { crate::theme::LIGHT })
}

/// The box of a menu or popover.
pub fn menu_frame(p: &Palette) -> Frame {
    Frame::new()
        .fill(p.raised)
        .stroke(Stroke::new(1.0, p.line))
        .corner_radius(CornerRadius::same(8))
        .shadow(p.popup_shadow())
        .inner_margin(Margin::same(5))
}

/// A line of a menu. `tick`: None when the menu has no ticks at all.
pub fn menu_item(ui: &mut Ui, text: &str, keys: &str, tick: Option<bool>, enabled: bool) -> bool {
    let p = pal(ui);
    let sense = if enabled { Sense::click() } else { Sense::hover() };
    let (rect, r) = ui.allocate_exact_size(vec2(ui.available_width(), 24.0), sense);
    r.widget_info(|| WidgetInfo::selected(Role::Button, enabled, tick == Some(true), text));
    if enabled && (r.hovered() || r.has_focus()) {
        ui.painter().rect_filled(rect, CornerRadius::same(5), p.chosen);
    }
    let left = if tick.is_some() { 24.0 } else { 8.0 };
    if tick == Some(true) {
        let b = Rect::from_center_size(pos2(rect.left() + 12.0, rect.center().y), Vec2::splat(12.0));
        paint_icon(ui, Icon::Check, b, 10.0, p.ink);
    }
    let k = line(ui, keys, font(Face::Regular, 12.0), p.ink3, f32::INFINITY);
    let c = if enabled { p.ink } else { p.ink3 };
    let g = line(ui, text, font(Face::Regular, 13.0), c, rect.width() - left - k.size().x - 20.0);
    ui.painter().galley(pos2(rect.left() + left, rect.center().y - g.size().y / 2.0), g, c);
    ui.painter().galley(pos2(rect.right() - 8.0 - k.size().x, rect.center().y - k.size().y / 2.0), k, p.ink3);
    let hit = r.clicked();
    if hit {
        ui.close();
    }
    hit
}

pub fn menu_line(ui: &mut Ui) {
    let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), 9.0), Sense::hover());
    ui.painter().hline(rect.x_range().shrink(8.0), rect.center().y, Stroke::new(1.0, pal(ui).line));
}

// ---- rows, lines, boxes ----------------------------------------------------------------------------------------------

/// A row in a list that can be clicked and dragged: background, then `add` in its padded inside.
/// `add` must not take clicks it does not need.
pub fn row<R>(ui: &mut Ui, id: Id, height: f32, chosen: bool, add: impl FnOnce(&mut Ui) -> R) -> InnerResponse<R> {
    let p = pal(ui);
    let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), height), Sense::hover());
    let r = ui.interact(rect, id, Sense::click_and_drag());
    if chosen || r.hovered() {
        ui.painter().rect_filled(rect, R, if chosen { p.chosen } else { p.hover });
    }
    focus_ring(ui, &r, rect);
    let inside = rect.shrink2(vec2(8.0, 0.0));
    let b = egui::UiBuilder::new().max_rect(inside).layout(egui::Layout::left_to_right(Align::Center));
    let inner = ui.scope_builder(b, add).inner;
    InnerResponse::new(inner, r)
}

pub fn hairline(ui: &mut Ui) {
    let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), 1.0), Sense::hover());
    ui.painter().hline(rect.x_range(), rect.center().y, Stroke::new(1.0, pal(ui).line));
}

/// A strip that says something happened, with buttons on the right: `who` gives its colour.
pub fn strip<R>(
    ui: &mut Ui,
    who: crate::Who,
    i: Icon,
    title: &str,
    detail: &str,
    buttons: impl FnOnce(&mut Ui) -> R,
) -> R {
    let p = pal(ui);
    Frame::new()
        .fill(p.soft(who))
        .corner_radius(CornerRadius::same(8))
        .inner_margin(Margin::symmetric(12, 9))
        .show(ui, |ui| {
            ui.horizontal(|ui| {
                crate::icon(ui, i, 14.0, p.who(who));
                ui.with_layout(egui::Layout::right_to_left(Align::Center), |ui| {
                    let r = buttons(ui);
                    ui.with_layout(egui::Layout::top_down(Align::Min), |ui| {
                        ui.spacing_mut().item_spacing.y = 2.0;
                        put(ui, title, font(Face::Medium, 13.0), p.ink);
                        if !detail.is_empty() {
                            note(ui, detail);
                        }
                    });
                    r
                })
                .inner
            })
            .inner
        })
        .inner
}

/// A sheet over the window: `add` gets its inside. Esc or a click outside gives `false` in `open`.
pub fn sheet<R>(ctx: &egui::Context, name: &str, size: Vec2, open: &mut bool, add: impl FnOnce(&mut Ui) -> R) -> R {
    let p = if ctx.global_style().visuals.dark_mode { crate::theme::DARK } else { crate::theme::LIGHT };
    let screen = ctx.content_rect().size() - vec2(48.0, 48.0);
    let size = size.min(screen);
    let m = egui::Modal::new(Id::unique(("sheet", name)))
        .backdrop_color(Color32::from_black_alpha(if p.dark { 120 } else { 60 }))
        .frame(
            Frame::new()
                .fill(p.panel)
                .stroke(Stroke::new(1.0, p.line))
                .corner_radius(CornerRadius::same(12))
                .shadow(p.popup_shadow()),
        )
        .show(ctx, |ui| {
            ui.set_width(size.x);
            ui.set_height(size.y);
            add(ui)
        });
    if m.should_close() {
        *open = false;
    }
    m.inner
}

/// Text painted at a point, for screens that place things themselves.
pub fn paint_text(ui: &Ui, at: egui::Pos2, align: Align2, t: &str, f: FontId, c: Color32) -> Rect {
    let g = line(ui, t, f, c, f32::INFINITY);
    let rect = align.anchor_size(at, g.size());
    ui.painter().galley(rect.min, g, c);
    rect
}
