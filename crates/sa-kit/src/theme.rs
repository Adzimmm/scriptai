//! Colours and egui's style.

use egui::{Color32, Context, CornerRadius, Shadow, Stroke, Ui, Visuals, vec2};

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
    if ui.visuals().dark_mode { DARK } else { LIGHT }
}

pub(crate) fn apply(ctx: &Context, dark: bool) {
    let p = if dark { DARK } else { LIGHT };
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
