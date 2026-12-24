//! Colours and egui's style, plain or as glass over a coloured light.

use egui::{Color32, Context, CornerRadius, Rect, Shadow, Stroke, StrokeKind, Ui, Visuals, pos2, vec2};
use std::sync::atomic::{AtomicU32, Ordering};

const fn rgb(v: u32) -> Color32 {
    Color32::from_rgb((v >> 16) as u8, (v >> 8) as u8, v as u8)
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Palette {
    pub dark: bool,
    /// Behind the page.
    pub desk: Color32,
    /// Toolbar, side panels, status bar.
    pub panel: Color32,
    /// Popovers, menus, sheets.
    pub raised: Color32,
    /// Text fields, plain buttons.
    pub field: Color32,
    pub paper: Color32,
    /// Text: main, second, hints.
    pub ink: Color32,
    pub ink2: Color32,
    pub ink3: Color32,
    /// Script text on the page.
    pub type_ink: Color32,
    /// Borders of controls, and hairlines between areas.
    pub edge: Color32,
    pub line: Color32,
    /// Behind a row under the pointer, and a chosen one.
    pub hover: Color32,
    pub chosen: Color32,
    /// Selected text.
    pub selection: Color32,
    pub app: Color32,
    pub app_soft: Color32,
    pub ai: Color32,
    pub ai_soft: Color32,
    pub file: Color32,
    pub file_soft: Color32,
    pub problem: Color32,
    pub problem_soft: Color32,
}

pub const LIGHT: Palette = Palette {
    dark: false,
    desk: rgb(0xE4E4E2),
    panel: rgb(0xF6F6F5),
    raised: rgb(0xFFFFFF),
    field: rgb(0xFFFFFF),
    paper: rgb(0xFFFFFF),
    ink: rgb(0x1B1B1A),
    ink2: rgb(0x5C5C59),
    ink3: rgb(0x74746F),
    type_ink: rgb(0x141413),
    edge: rgb(0xC9C9C5),
    line: rgb(0xDCDCD8),
    hover: rgb(0xEBEBE9),
    chosen: rgb(0xDFDFDC),
    selection: rgb(0xC5DAF3),
    app: rgb(0x1D5FAF),
    app_soft: rgb(0xE5EEF8),
    ai: rgb(0x167345),
    ai_soft: rgb(0xE0F1E6),
    file: rgb(0x855600),
    file_soft: rgb(0xF8EDD3),
    problem: rgb(0xB3372B),
    problem_soft: rgb(0xFAE6E2),
};

pub const DARK: Palette = Palette {
    dark: true,
    desk: rgb(0x171716),
    panel: rgb(0x232322),
    raised: rgb(0x2E2E2C),
    field: rgb(0x31312F),
    paper: rgb(0x262625),
    ink: rgb(0xEDEDEA),
    ink2: rgb(0xB0B0AB),
    ink3: rgb(0x92928C),
    type_ink: rgb(0xE6E6E2),
    edge: rgb(0x4A4A47),
    line: rgb(0x383836),
    hover: rgb(0x2F2F2D),
    chosen: rgb(0x3D3D3A),
    selection: rgb(0x2F4F74),
    app: rgb(0x7FB2EE),
    app_soft: rgb(0x22344A),
    ai: rgb(0x72C995),
    ai_soft: rgb(0x1D3A2A),
    file: rgb(0xE2B455),
    file_soft: rgb(0x3D311A),
    problem: rgb(0xF0897C),
    problem_soft: rgb(0x46261F),
};

/// Who is acting: the only meaning colour has.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Who {
    You,
    App,
    Ai,
    File,
    Problem,
}

impl Palette {
    pub fn who(&self, w: Who) -> Color32 {
        match w {
            Who::You => self.ink,
            Who::App => self.app,
            Who::Ai => self.ai,
            Who::File => self.file,
            Who::Problem => self.problem,
        }
    }
    pub fn soft(&self, w: Who) -> Color32 {
        match w {
            Who::You => self.hover,
            Who::App => self.app_soft,
            Who::Ai => self.ai_soft,
            Who::File => self.file_soft,
            Who::Problem => self.problem_soft,
        }
    }
    /// The page's shadow on the desk.
    pub fn page_shadow(&self) -> Shadow {
        Shadow {
            offset: [0, 2],
            blur: 14,
            spread: 0,
            color: Color32::from_black_alpha(if self.dark { 110 } else { 34 }),
        }
    }
    pub fn popup_shadow(&self) -> Shadow {
        Shadow {
            offset: [0, 8],
            blur: 28,
            spread: 0,
            color: Color32::from_black_alpha(if self.dark { 140 } else { 48 }),
        }
    }
}

/// The colours of this window.
pub fn pal(ui: &Ui) -> Palette {
    palette(ui.visuals().dark_mode)
}

pub(crate) fn palette(dark: bool) -> Palette {
    let plain = if dark { DARK } else { LIGHT };
    match glass() {
        None => plain,
        Some(c) if dark => Palette {
            desk: mix(rgb(0x0F0F13), c, 0.22),
            panel: mix(rgb(0x1E1E22), c, 0.16),
            raised: mix(rgb(0x2A2A2E), c, 0.14),
            field: Color32::from_white_alpha(20),
            ink3: rgb(0xA6A6A2),
            edge: Color32::from_white_alpha(46),
            line: Color32::from_white_alpha(26),
            hover: Color32::from_white_alpha(16),
            chosen: Color32::from_white_alpha(34),
            ..plain
        },
        Some(c) => Palette {
            desk: mix(rgb(0xF0F0F4), c, 0.26),
            panel: mix(rgb(0xFBFBFD), c, 0.10),
            raised: mix(rgb(0xFFFFFF), c, 0.05),
            field: Color32::from_white_alpha(190),
            ink2: rgb(0x4C4C4A),
            ink3: rgb(0x5E5E5B),
            edge: Color32::from_black_alpha(46),
            line: Color32::from_black_alpha(26),
            hover: Color32::from_black_alpha(14),
            chosen: Color32::from_black_alpha(28),
            ..plain
        },
    }
}

// ---- glass -----------------------------------------------------------------------------------------------------------

/// The light behind the glass: 0 when it is off, else 0x01RRGGBB.
static GLASS: AtomicU32 = AtomicU32::new(0);

/// Turn the glass on with a colour, or off. `setup` must follow.
pub fn set_glass(c: Option<[u8; 3]>) {
    GLASS.store(c.map_or(0, |[r, g, b]| u32::from_be_bytes([1, r, g, b])), Ordering::Relaxed);
}

pub fn glass() -> Option<Color32> {
    Some(GLASS.load(Ordering::Relaxed)).filter(|v| *v != 0).map(rgb)
}

fn mix(a: Color32, b: Color32, t: f32) -> Color32 {
    let m = |a: u8, b: u8| (f32::from(a) + (f32::from(b) - f32::from(a)) * t).round() as u8;
    Color32::from_rgb(m(a.r(), b.r()), m(a.g(), b.g()), m(a.b(), b.b()))
}

/// The parts of the window that lie under everything else.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Area {
    Desk,
    Panel,
    /// A panel that floats as a sheet of glass of its own.
    Pane,
}

/// Fill a part of the window. As glass, one light runs through all parts: each shows its own piece of it.
pub fn area(ui: &Ui, rect: Rect, kind: Area) {
    let dark = ui.visuals().dark_mode;
    let p = palette(dark);
    let Some(c) = glass() else {
        ui.painter().rect_filled(rect, 0.0, if kind == Area::Desk { p.desk } else { p.panel });
        return;
    };
    let window = ui.ctx().content_rect();
    let hsva = egui::ecolor::Hsva::from(c);
    let turned = |by: f32| Color32::from(egui::ecolor::Hsva { h: (hsva.h + by).rem_euclid(1.0), ..hsva });
    // where each light stands in the window, how wide it is, its colour
    let lights =
        [(0.05, 0.0, 0.55, c), (1.0, 0.15, 0.5, turned(0.09)), (0.75, 1.05, 0.6, turned(-0.10)), (0.1, 1.0, 0.4, c)];
    let (ground, most) = if dark { (rgb(0x0C0C10), 0.46) } else { (rgb(0xF4F4F8), 0.52) };
    let at = |q: egui::Pos2| {
        let (x, y) = ((q.x - window.left()) / window.width().max(1.0), (q.y - window.top()) / window.height().max(1.0));
        lights.iter().fold(ground, |now, (lx, ly, wide, light)| {
            let d = ((x - lx).powi(2) + (y - ly).powi(2)) / (wide * wide);
            mix(now, *light, most * (-d * 1.6).exp())
        })
    };
    let (across, down) = ((rect.width() / 60.0).ceil().max(1.0) as u32, (rect.height() / 60.0).ceil().max(1.0) as u32);
    let mut mesh = egui::Mesh::default();
    for j in 0..=down {
        for i in 0..=across {
            let t = vec2(i as f32 / across as f32, j as f32 / down as f32);
            let q = rect.min + t * rect.size();
            mesh.colored_vertex(q, at(q));
            if i < across && j < down {
                let k = j * (across + 1) + i;
                mesh.add_triangle(k, k + 1, k + across + 1);
                mesh.add_triangle(k + 1, k + across + 1, k + across + 2);
            }
        }
    }
    ui.painter().add(mesh);
    let veil = Color32::from_white_alpha(if dark { 14 } else { 135 });
    match kind {
        Area::Desk => {}
        Area::Panel => {
            ui.painter().rect_filled(rect, 0.0, veil);
        }
        Area::Pane => {
            let r = rect.shrink(4.0);
            let round = CornerRadius::same(14);
            let shadow = Shadow {
                offset: [0, 2],
                blur: 10,
                spread: 0,
                color: Color32::from_black_alpha(if dark { 70 } else { 22 }),
            };
            ui.painter().add(shadow.as_shape(r, round));
            ui.painter().rect_filled(r, round, veil);
            // the rim catches the light, most of all along the top
            let rim = |a| Stroke::new(1.0, Color32::from_white_alpha(a));
            ui.painter().rect_stroke(r, round, rim(if dark { 34 } else { 170 }), StrokeKind::Inside);
            let top = [pos2(r.left() + 14.0, r.top() + 0.5), pos2(r.right() - 14.0, r.top() + 0.5)];
            ui.painter().line_segment(top, rim(if dark { 70 } else { 255 }));
        }
    }
}

pub(crate) fn apply(ctx: &Context, dark: bool) {
    let p = palette(dark);
    let mut v = if dark { Visuals::dark() } else { Visuals::light() };
    v.panel_fill = p.panel;
    v.window_fill = p.raised;
    v.extreme_bg_color = p.field;
    v.faint_bg_color = p.hover;
    v.override_text_color = Some(p.ink);
    v.selection.bg_fill = p.selection;
    v.selection.stroke = Stroke::new(1.0, p.ink);
    v.hyperlink_color = p.app;
    v.window_stroke = Stroke::new(1.0, p.line);
    v.window_corner_radius = CornerRadius::same(10);
    v.menu_corner_radius = CornerRadius::same(8);
    v.window_shadow = p.popup_shadow();
    v.popup_shadow = p.popup_shadow();
    v.text_cursor.stroke = Stroke::new(1.5, p.ink);
    v.striped = false;
    for w in [
        &mut v.widgets.noninteractive,
        &mut v.widgets.inactive,
        &mut v.widgets.hovered,
        &mut v.widgets.active,
        &mut v.widgets.open,
    ] {
        w.corner_radius = CornerRadius::same(6);
        w.expansion = 0.0;
        w.fg_stroke = Stroke::new(1.0, p.ink);
        w.bg_stroke = Stroke::new(1.0, p.edge);
        w.bg_fill = p.field;
        w.weak_bg_fill = p.field;
    }
    v.widgets.noninteractive.bg_stroke = Stroke::new(1.0, p.line);
    v.widgets.hovered.weak_bg_fill = p.hover;
    v.widgets.active.weak_bg_fill = p.chosen;
    ctx.set_theme(if dark { egui::Theme::Dark } else { egui::Theme::Light });
    ctx.all_styles_mut(|s| {
        s.visuals = v.clone();
        s.spacing.item_spacing = vec2(8.0, 6.0);
        s.spacing.button_padding = vec2(10.0, 4.0);
        s.spacing.interact_size = vec2(26.0, 26.0);
        s.spacing.scroll = egui::style::ScrollStyle::floating();
        s.interaction.selectable_labels = false;
        s.interaction.tooltip_delay = 0.6;
        s.animation_time = 0.12;
        use egui::TextStyle as T;
        for (t, size) in [(T::Body, 13.0), (T::Button, 13.0), (T::Small, 11.0), (T::Heading, 17.0)] {
            s.text_styles.insert(t, crate::font(crate::Face::Regular, size));
        }
        s.text_styles.insert(T::Monospace, crate::script(12.0));
    });
}
