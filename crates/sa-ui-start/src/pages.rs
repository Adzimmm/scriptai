//! The four templates as small script pages: the same margins and columns as the real page, with larger letters.

use egui::{Align2, Color32, CornerRadius, Pos2, Rect, Sense, Stroke, StrokeKind, Ui, Vec2, WidgetInfo, pos2, vec2};
use sa_kit::{Face, Palette, font, line, pal, tr, trf};
use sa_model::{Element, Template, caps};

/// Height over width.
pub const A4: f32 = 11.69 / 8.27;
/// Letters across the text column (a real page has 60; these would be too small to read).
const COLS: f32 = 34.0;
/// The narrowest a page gets, and the room for the words under it.
pub const LEAST: f32 = 64.0;
pub const CAPTION: f32 = 64.0;

pub struct Preview {
    pub template: Template,
    pub at: Pos2,
    pub page: Vec2,
    /// Room for the words under it, and whether the second ones are shown.
    pub cell: f32,
    pub detail: bool,
}

pub fn words(t: Template) -> (&'static str, &'static str) {
    match t {
        Template::Film => (tr("Film"), tr("Title page, first Scene Heading")),
        Template::Episode => (tr("Drama Episode"), tr("Title page with episode number")),
        Template::Social => (tr("Social Video"), tr("VO, On-Screen Text, 30 seconds")),
        Template::Blank => (tr("Blank"), tr("Just write, nothing set up")),
    }
}

/// True when it was picked.
pub fn show(ui: &mut Ui, v: Preview) -> bool {
    let p = pal(ui);
    let paper = Rect::from_min_size(v.at, v.page);
    let whole = Rect::from_min_max(v.at, pos2(v.at.x + v.page.x, v.at.y + v.page.y + 46.0));
    let id = ui.scope_id().with(("template", v.template as u8));
    let r = ui.interact(whole, id, Sense::click());
    let (name, detail) = words(v.template);
    r.widget_info(|| WidgetInfo::labeled(egui::Role::Button, true, format!("{name}. {detail}")));
    let on = ui.ctx().animate_bool(id, r.hovered() || r.has_focus());

    let two = matches!(v.template, Template::Film | Template::Episode);
    if two {
        // page 1 lies under the title page and comes out a little when the pointer is on it
        let under = paper.translate(vec2(5.0 + 13.0 * on, 4.0 + 1.0 * on));
        let s = sheet(ui, &p, under);
        if on > 0.0 {
            s.heading(ui, tr("INT. PLACE - TIME"));
        }
    }
    let top = paper.translate(vec2(if two { -9.0 * on } else { 0.0 }, -3.0 * on));
    let s = sheet(ui, &p, top);
    match v.template {
        Template::Film => s.title_page(ui, tr("TITLE"), None),
        Template::Episode => s.title_page(ui, tr("SERIES TITLE"), Some(tr("Episode 1"))),
        Template::Social => {
            let row = s.para(ui, 0.0, Element::OnScreenText, tr("Three things."));
            let row = s.para(ui, row + 1.0, Element::Character, "VO");
            s.para(ui, row, Element::Dialogue, tr("Most people get this wrong."));
        }
        Template::Blank => {
            let a = s.at(0.0, 0.0);
            ui.painter().vline(a.x, a.y..=a.y + s.size * 1.15, Stroke::new(1.2, p.type_ink));
        }
    }
    if r.has_focus() {
        ui.painter().rect_stroke(top.expand(3.0), CornerRadius::same(4), Stroke::new(2.0, p.app), StrokeKind::Outside);
    }

    let y = paper.bottom() + 14.0;
    let g = line(ui, name, font(Face::Medium, 13.0), p.ink, v.cell);
    ui.painter().galley(pos2(v.at.x, y), g, p.ink);
    let r = if v.detail {
        let g = line(ui, detail, font(Face::Regular, 12.0), p.ink2, v.cell);
        ui.painter().galley(pos2(v.at.x, y + 18.0), g, p.ink2);
        r
    } else {
        sa_kit::tip(r, detail, "")
    };
    r.on_hover_cursor(egui::CursorIcon::PointingHand).clicked()
}

/// What a template of the writer's own begins with, for its small page.
#[derive(Clone, Debug, Default)]
pub struct Peek {
    /// It starts with a title page.
    pub titled: bool,
    pub lines: Vec<(Element, String)>,
    /// The acts and their lengths.
    pub acts: Vec<(String, f32)>,
    /// The names of the first Idea Cards.
    pub cards: Vec<String>,
}

/// What a template of the writer's own holds, in a few words.
pub fn holds(v: &Peek) -> String {
    let written = v.lines.iter().any(|l| !l.1.trim().is_empty());
    match (v.acts.len(), v.cards.len()) {
        (a, _) if a > 1 => trf("{} acts on the Storyline", &[&a]),
        (_, c) if c > 1 => trf("{} Idea Cards", &[&c]),
        _ if v.titled && written => tr("Title page, sample pages").into(),
        _ if v.titled => tr("Title page, blank page").into(),
        _ if written => tr("Sample pages").into(),
        _ => tr("Just write, nothing set up").into(),
    }
}

/// A page with a template's own name or beginning, the way the app's own four look. `on`: the pointer is on it.
/// Nothing on it while that is not read yet. Returns where the upper page is.
pub fn peek(ui: &Ui, paper: Rect, name: &str, v: Option<&Peek>, on: f32, focus: bool) -> Rect {
    let p = pal(ui);
    let titled = v.is_some_and(|v| v.titled);
    if titled {
        let s = sheet(ui, &p, paper.translate(vec2(5.0 + 13.0 * on, 4.0 + 1.0 * on)));
        if on > 0.0 {
            s.heading(ui, "");
        }
    }
    let rect = paper.translate(vec2(if titled { -9.0 * on } else { 0.0 }, -3.0 * on));
    let s = sheet(ui, &p, rect);
    if focus {
        ui.painter().rect_stroke(rect.expand(3.0), CornerRadius::same(4), Stroke::new(2.0, p.app), StrokeKind::Outside);
    }
    match v {
        Some(v) if v.titled => s.title_page(ui, &name.to_uppercase(), None),
        Some(v) => beginning(ui, &p, &s, v),
        None => {}
    }
    rect
}

fn beginning(ui: &Ui, p: &Palette, s: &Sheet, v: &Peek) {
    let rect = s.rect;
    let last = ((rect.height() - 1.6 * rect.width() / 8.27) / (s.size * 1.15)).floor();
    let written = v.lines.iter().any(|l| !l.1.trim().is_empty());
    if !v.acts.is_empty() {
        // the acts, each as high as it is long
        let area = rect.shrink2(vec2(rect.width() * 0.12, rect.height() * 0.09));
        let sum: f32 = v.acts.iter().map(|a| a.1).sum::<f32>().max(0.1);
        // enough for a name even when the act is short
        let least = (s.size * 1.6).min(area.height() / v.acts.len() as f32);
        let spare = area.height() - least * v.acts.len() as f32;
        let mut y = area.top();
        for (name, pages) in &v.acts {
            let h = least + spare * pages / sum;
            ui.painter().hline(area.x_range(), y, Stroke::new(0.7, p.ink3));
            let g = line(ui, name, font(Face::Script, s.size), s.ink, area.width());
            ui.painter().galley(pos2(area.left(), y + s.size * 0.3), g, s.ink);
            y += h;
        }
        ui.painter().hline(area.x_range(), y, Stroke::new(0.7, p.ink3));
    } else if written {
        let mut row = 0.0;
        for (i, (e, t)) in v.lines.iter().enumerate() {
            if i > 0 && !matches!(e, Element::Dialogue | Element::Parenthetical) {
                row += 1.0;
            }
            if row >= last {
                break;
            }
            row = s.para_to(ui, row, *e, t, last);
        }
    } else if !v.cards.is_empty() {
        // two columns of cards
        let area = rect.shrink2(vec2(rect.width() * 0.1, rect.height() * 0.08));
        let gap = rect.width() * 0.05;
        let size = vec2((area.width() - gap) / 2.0, s.size * 3.4);
        for (i, name) in v.cards.iter().enumerate() {
            let at = area.min + vec2((i % 2) as f32 * (size.x + gap), (i / 2) as f32 * (size.y + gap));
            let r = Rect::from_min_size(at, size);
            if r.bottom() > area.bottom() {
                break;
            }
            ui.painter().rect_stroke(r, CornerRadius::same(2), Stroke::new(0.7, p.ink3), StrokeKind::Inside);
            let g = line(ui, name, font(Face::Script, s.size), s.ink, size.x - s.size);
            ui.painter().galley(r.min + vec2(s.size * 0.5, s.size * 0.5), g, s.ink);
        }
    } else {
        let a = s.at(0.0, 0.0);
        ui.painter().vline(a.x, a.y..=a.y + s.size * 1.15, Stroke::new(1.2, p.type_ink));
    }
}

struct Sheet {
    rect: Rect,
    /// Letter size, and the width of one letter.
    size: f32,
    letter: f32,
    ink: Color32,
}

fn sheet(ui: &Ui, p: &Palette, rect: Rect) -> Sheet {
    let r = CornerRadius::same(1);
    ui.painter().add(p.page_shadow().as_shape(rect, r));
    ui.painter().rect(rect, r, p.paper, Stroke::new(0.5, p.line), StrokeKind::Outside);
    let letter = rect.width() * (6.0 / 8.27) / COLS;
    Sheet { rect, size: letter / 0.6, letter, ink: p.type_ink }
}

impl Sheet {
    fn at(&self, col: f32, row: f32) -> Pos2 {
        let inch = self.rect.width() / 8.27;
        self.rect.min + vec2(sa_page::LEFT_IN * inch + col * self.letter, inch + row * self.size * 1.15)
    }

    fn put(&self, ui: &Ui, at: Pos2, align: Align2, face: Face, t: &str) {
        let g = line(ui, t, font(face, self.size), self.ink, self.rect.width() * 0.9);
        let r = align.anchor_size(at, g.size());
        ui.painter().galley(r.min, g, self.ink);
    }

    fn heading(&self, ui: &Ui, t: &str) {
        let y = self.at(0.0, 0.0).y;
        self.put(ui, self.at(0.0, 0.0), Align2::LEFT_TOP, Face::ScriptBold, t);
        let inch = self.rect.width() / 8.27;
        self.put(ui, pos2(self.rect.left() + 0.9 * inch, y), Align2::LEFT_TOP, Face::ScriptBold, "1");
        self.put(ui, pos2(self.rect.right() - 0.45 * inch, y), Align2::CENTER_TOP, Face::ScriptBold, "1");
    }

    fn title_page(&self, ui: &Ui, title: &str, episode: Option<&str>) {
        let mut at = pos2(self.rect.center().x, self.rect.top() + self.rect.height() * 0.3);
        let step = self.size * 1.15;
        // a long name takes more lines
        let rows = sa_page::breaks(title, 24);
        at.y -= (rows.len() as f32 - 1.0) * step;
        for (a, b) in rows {
            self.put(ui, at, Align2::CENTER_TOP, Face::ScriptBold, title[a..b].trim());
            at.y += step;
        }
        at.y -= step;
        if let Some(e) = episode {
            at.y += 2.0 * step;
            self.put(ui, at, Align2::CENTER_TOP, Face::Script, e);
        }
        at.y += 2.0 * step;
        self.put(ui, at, Align2::CENTER_TOP, Face::Script, tr("written by"));
        at.y += 2.0 * step;
        self.put(ui, at, Align2::CENTER_TOP, Face::Script, tr("Writer"));
        let foot = pos2(self.at(0.0, 0.0).x, self.rect.bottom() - self.rect.width() / 8.27);
        self.put(ui, foot, Align2::LEFT_BOTTOM, Face::Script, tr("Draft 1"));
    }

    /// Returns the next free row.
    fn para(&self, ui: &Ui, row: f32, e: Element, t: &str) -> f32 {
        self.para_to(ui, row, e, t, f32::INFINITY)
    }

    /// No row from `last` on.
    fn para_to(&self, ui: &Ui, mut row: f32, e: Element, t: &str, last: f32) -> f32 {
        let rule = sa_page::rule(e);
        let part = COLS / f32::from(sa_page::COLS);
        let text = if e.is_caps() { caps(t) } else { t.into() };
        // no narrower than two short words a line
        let width = (f32::from(rule.width) * part).round().max(18.0) as usize;
        for (a, b) in sa_page::breaks(&text, width) {
            if row >= last {
                break;
            }
            self.put(
                ui,
                self.at(f32::from(rule.left) * part, row),
                Align2::LEFT_TOP,
                Face::Script,
                text[a..b].trim_end(),
            );
            row += 1.0;
        }
        row
    }
}
