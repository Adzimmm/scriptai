//! AI suggestions in their place on the page. They take room on the screen only.

use crate::geo::{Geo, Slot, sheet};
use crate::{page, text};
use egui::text::{LayoutJob, TextFormat};
use egui::{Color32, CornerRadius, Galley, Pos2, Rect, Role, Sense, Stroke, Ui, UiBuilder, WidgetInfo, pos2, vec2};
use sa_kit::{Button, Face, Icon, Kind, Language, Palette, font, tr, trf};
use sa_model::{Element, Paper, Para, Style, caps};
use sa_page::{COLS, LEFT_IN, Layout, LineKind, breaks, rule};
use sa_session::{Op, Session, Standing, Suggestion};
use std::ops::Range;
use std::sync::Arc;

/// Above this share of words in common, only the changed words are marked.
const LITTLE_CHANGED: f32 = 0.5;
pub const CONTROLS: f32 = 26.0;
/// Accept, Reject and the arrows side by side.
const CONTROLS_WIDE: f32 = 300.0;
/// Under the reason, before the script goes on.
const FOOT: f32 = 12.0;

/// What a click on a control asks for. Done after the page is drawn.
pub enum Act {
    Accept(u64),
    Reject(u64),
    Choose(u64, usize),
    /// Open or close the comparison of an outdated one.
    Compare(u64),
    Copy(String),
}

impl Act {
    pub fn id(&self) -> Option<u64> {
        match self {
            Act::Accept(id) | Act::Reject(id) | Act::Choose(id, _) | Act::Compare(id) => Some(*id),
            Act::Copy(_) => None,
        }
    }
}

/// One line of suggested text, `row` lines under the first.
struct NewLine {
    row: u16,
    col: u16,
    text: String,
    added: Vec<Range<usize>>,
}

enum Body {
    New {
        lines: Vec<NewLine>,
        rows: u16,
        reason: Arc<Galley>,
        /// For VoiceOver.
        said: String,
    },
    /// Rows of a name and a text, when Compare is open.
    Old { why: Arc<Galley>, rows: Vec<(String, Arc<Galley>, Color32)>, copy: String },
}

pub struct Extra {
    pub id: u64,
    pub para: usize,
    held: Para,
    pub slot: Slot,
    body: Body,
    options: (usize, usize),
    /// The words of the script it would take away.
    struck: Vec<Range<usize>>,
    /// The Element it would change to.
    turned: Option<Element>,
    /// Column and width of the controls and the reason.
    left: u16,
    wide: f32,
}

impl Extra {
    /// From the top of its room down to its buttons.
    pub fn buttons(&self, g: &Geo) -> f32 {
        match &self.body {
            Body::New { rows, .. } => 4.0 * g.zoom + f32::from(*rows) * g.row + 6.0,
            Body::Old { why, .. } => 6.0 + why.size().y + 6.0,
        }
    }
}

#[derive(PartialEq, Clone)]
struct Key {
    uid: String,
    revision: u64,
    script: usize,
    chosen: Vec<(u64, usize)>,
    zoom: f32,
    dark: bool,
    open: Option<u64>,
    malay: bool,
    /// Pixels a point and the letters' atlas: the galleys kept here belong to them.
    letters: (f32, u64),
}

#[derive(Default)]
pub struct Extras {
    key: Option<Key>,
    /// In script order.
    pub list: Vec<Extra>,
}

fn chosen(s: &Suggestion) -> usize {
    match &s.op {
        Op::Rewrite { chosen, .. } => *chosen,
        Op::Insert { .. } => 0,
    }
}

impl Extras {
    /// Work out again what changed since the last frame.
    pub fn refresh(&mut self, ui: &Ui, s: &Session, p: &Palette, zoom: f32, open: Option<u64>) {
        if s.suggestions().is_empty() {
            self.list.clear();
            self.key = None;
            return;
        }
        let key = Key {
            uid: s.project().uid.clone(),
            revision: s.revision(),
            script: s.paras().as_ptr() as usize,
            chosen: s.suggestions().iter().map(|x| (x.id, chosen(x))).collect(),
            zoom,
            dark: p.dark,
            open,
            malay: sa_kit::language() == Language::Malay,
            letters: (ui.ctx().pixels_per_point(), text::atlas(ui)),
        };
        let same = |e: &Extra| s.paras().get(e.para).is_some_and(|q| Arc::ptr_eq(q, &e.held));
        if self.key.as_ref() == Some(&key) && self.list.iter().all(same) {
            return;
        }
        self.key = Some(key);
        self.list = on_page(s).into_iter().filter_map(|(_, x)| extra(ui, s, p, x, zoom, open == Some(x.id))).collect();
    }

    /// The words of a paragraph that a suggestion would take away.
    pub fn struck(&self, para: usize) -> impl Iterator<Item = &Range<usize>> {
        self.list.iter().filter(move |e| e.para == para).flat_map(|e| &e.struck)
    }

    pub fn slots(&self) -> Vec<Slot> {
        self.list.iter().map(|e| e.slot).collect()
    }
}

/// The suggestions from top to bottom, with their paragraphs. New wording is right under the old text, before new
/// paragraphs that go after it.
fn on_page(s: &Session) -> Vec<(usize, &Suggestion)> {
    let mut all: Vec<_> = s.suggestions().iter().filter_map(|x| Some((s.index_of(x.target())?, x))).collect();
    all.sort_by_key(|(para, x)| (*para, matches!(x.op, Op::Insert { .. }), x.id));
    all
}

/// The suggestion at the cursor's paragraph, or the nearest one above it. The upper one when there are two.
pub fn at_cursor(s: &Session) -> Option<u64> {
    let here = s.cursor().para;
    let all = on_page(s);
    let para = all.iter().rev().find(|x| x.0 <= here)?.0;
    all.iter().find(|x| x.0 == para).map(|x| x.1.id)
}

/// The next (or previous) suggestion on the page after the one the cursor is at, going round at the end.
pub fn beside(s: &Session, forward: bool) -> Option<(usize, u64)> {
    let mut all: Vec<(usize, u64)> = on_page(s).into_iter().map(|(para, x)| (para, x.id)).collect();
    all.dedup_by_key(|x| x.0);
    let here = s.cursor().para;
    if forward {
        all.iter().find(|x| x.0 > here).or(all.first()).copied()
    } else {
        all.iter().rev().find(|x| x.0 < here).or(all.last()).copied()
    }
}

/// Page and row of a paragraph's last line.
fn last_line(l: &Layout, para: usize) -> Option<(usize, u16)> {
    let &(page, line) = l.starts.get(para)?;
    let mut found = None;
    for (pg, p) in l.pages.iter().enumerate().skip(page as usize) {
        let from = if pg == page as usize { line as usize } else { 0 };
        for x in p.lines.iter().skip(from).filter(|x| x.kind == LineKind::Text) {
            if x.para != para {
                return found;
            }
            found = Some((pg, x.row));
        }
    }
    found
}

fn extra(ui: &Ui, s: &Session, p: &Palette, x: &Suggestion, zoom: f32, open: bool) -> Option<Extra> {
    let para = s.index_of(x.target())?;
    let held = s.paras()[para].clone();
    let (page, row) = last_line(s.layout(), para)?;
    let waiting = s.standing(x) == Standing::Waiting;
    let (mut struck, mut turned, mut options) = (Vec::new(), None, (0, 1));
    let line = 15.0 * zoom;
    let paper = s.side().settings.paper;
    let mut under = held.element;
    let (body, h) = if waiting {
        let mut lines = Vec::new();
        let mut rows = 0;
        match &x.op {
            Op::Rewrite { options: o, chosen, element, .. } => {
                options = (*chosen, o.len());
                turned = element.filter(|e| *e != held.element);
                let e = element.unwrap_or(held.element);
                under = e;
                let new = o.get(*chosen)?;
                let d = differ(&held.text, new);
                let little = d.common >= LITTLE_CHANGED;
                struck = if little { d.removed } else { std::iter::once(0..held.text.len()).collect() };
                column(&mut lines, 0, e, new, if little { &d.added } else { &[] });
                // room for the longest one, so that the arrows stay under the pointer
                rows = o.iter().map(|t| column(&mut Vec::new(), 0, e, t, &[])).max().unwrap_or(0);
            }
            Op::Insert { paras, .. } => {
                for (i, (e, t)) in paras.iter().enumerate() {
                    if i == 0 {
                        under = *e;
                    }
                    rows += rule(*e).before.min(if i == 0 { 1 } else { 2 });
                    rows = column(&mut lines, rows, *e, t, &[]);
                }
            }
        }
        let reason = reason(ui, p, x, controls(under, paper, zoom).1);
        let words = lines.iter().map(|l| l.text.as_str()).collect::<Vec<_>>().join(" ");
        let said = format!("{}: {words}", trf("{} suggests", &[&x.brain.name()]));
        let h = f32::from(rows) * line + 6.0 + CONTROLS + 4.0 + reason.size().y + FOOT;
        (Body::New { lines, rows, reason, said }, h + 4.0 * zoom)
    } else {
        let mut rows = Vec::new();
        let mut copy = String::new();
        let wide = controls(under, paper, zoom).1;
        let old = (tr("Outdated"), font(Face::Medium, 12.0), p.ink2);
        let changed = format!("  {}", tr("This line changed after the AI read it."));
        let why = wrapped(ui, &[old, (&changed, font(Face::Regular, 12.0), p.ink2)], wide);
        if open {
            let w = wide - LABEL;
            let mut add = |name: String, t: &str, c: Color32| {
                rows.push((name, wrapped(ui, &[(t, sa_kit::script(13.0), p.ink)], w), c));
            };
            match &x.op {
                Op::Rewrite { seen_text, options: o, chosen, .. } => {
                    copy = o.get(*chosen).cloned().unwrap_or_default();
                    add(trf("{} read", &[&x.brain.name()]), seen_text, p.ink2);
                }
                Op::Insert { paras, .. } => {
                    copy = paras.iter().map(|(_, t)| t.as_str()).collect::<Vec<_>>().join("\n");
                }
            }
            add(tr("Now").into(), &held.text, p.ink2);
            add(trf("{} suggests", &[&x.brain.name()]), &copy, p.ai);
        }
        let text: f32 = rows.iter().map(|r| r.1.size().y + 8.0).sum();
        let h = 6.0 + why.size().y + 6.0 + CONTROLS + if open { text + 8.0 } else { 0.0 } + FOOT;
        (Body::Old { why, rows, copy }, h)
    };
    let (left, wide) = controls(under, paper, zoom);
    Some(Extra { id: x.id, para, held, slot: Slot { page, row, h }, body, options, struck, turned, left, wide })
}

const LABEL: f32 = 124.0;

/// Column and width of the controls: under the text they belong to, or from the left of the script's text when they
/// would run off a small page.
fn controls(e: Element, paper: Paper, zoom: f32) -> (u16, f32) {
    let room = |col: u16| ((sheet(paper).x - LEFT_IN) * 90.0 - f32::from(col) * 9.0) * zoom - 12.0;
    let under = if rule(e).left > 10 { 0 } else { rule(e).left };
    let col = if room(under) < CONTROLS_WIDE { 0 } else { under };
    (col, (f32::from(COLS - col) * 9.0 * zoom).max(330.0).min(room(col)))
}

/// Lay a paragraph out in its Element's column, under row `row`. Returns the row after it.
fn column(out: &mut Vec<NewLine>, mut row: u16, e: Element, text: &str, added: &[Range<usize>]) -> u16 {
    let r = rule(e);
    let shown = if e.is_caps() { caps(text) } else { text.into() };
    for (a, b) in breaks(text, usize::from(r.width)) {
        let t = shown[a..b].trim_end();
        let n = u16::try_from(t.chars().count()).unwrap_or(u16::MAX);
        let col = if r.right { COLS.saturating_sub(n) } else { r.left };
        let added = added.iter().map(|x| x.start.max(a)..x.end.min(a + t.len())).filter(|x| x.start < x.end);
        out.push(NewLine { row, col, text: t.to_owned(), added: added.map(|x| x.start - a..x.end - a).collect() });
        row = row.saturating_add(1);
    }
    row
}

fn wrapped(ui: &Ui, parts: &[(&str, egui::FontId, Color32)], width: f32) -> Arc<Galley> {
    let mut job = LayoutJob::default();
    for (t, f, c) in parts {
        let line_height = Some((f.size * 1.4).round());
        job.append(&sa_kit::keys_text(t), 0.0, TextFormat { line_height, ..TextFormat::simple(f.clone(), *c) });
    }
    job.wrap.max_width = width;
    ui.fonts_mut(|f| f.layout_job(job))
}

fn reason(ui: &Ui, p: &Palette, x: &Suggestion, width: f32) -> Arc<Galley> {
    let name = (x.brain.name(), font(Face::Medium, 12.0), p.ai);
    let text = format!("  {}", x.reason.trim());
    let why = (text.as_str(), font(Face::Regular, 12.0), p.ink2);
    if x.reason.trim().is_empty() { wrapped(ui, &[name], width) } else { wrapped(ui, &[name, why], width) }
}

/// Everything under the paragraph: the new text, then the controls. `active`: the one the shortcuts act on.
#[allow(clippy::too_many_arguments)]
pub fn draw(ui: &mut Ui, g: &Geo, origin: egui::Pos2, i: usize, x: &Extra, active: bool, locked: bool) -> Vec<Act> {
    let p = sa_kit::pal(ui);
    let mut acts = Vec::new();
    let top = origin.y + g.slot_y(i);
    let left = origin.x + g.x(f32::from(x.left));
    let (yes, no) = if active { ("  ⌘⏎", "  ⌘⌫") } else { ("", "") };
    let reject = format!("{}{no}", tr("Reject"));
    let y = top + x.buttons(g);
    match &x.body {
        Body::New { lines, rows, reason, said } => {
            let top = top + 4.0 * g.zoom;
            let all = Rect::from_min_size(
                pos2(origin.x + g.x(0.0), top),
                vec2(f32::from(COLS) * g.cell, f32::from(*rows) * g.row),
            );
            let r = ui.interact(all, ui.scope_id().with(("suggested", x.id)), Sense::hover());
            r.widget_info(|| WidgetInfo::labeled(Role::Label, true, said));
            for l in lines {
                let at = pos2(origin.x + g.x(f32::from(l.col)), top + f32::from(l.row) * g.row);
                let n = l.text.chars().count().max(1) as f32;
                let ground = Rect::from_min_size(at, vec2(n * g.cell, g.row)).expand2(vec2(g.cell * 0.4, 0.0));
                ui.painter().rect_filled(ground, CornerRadius::ZERO, p.ai_soft);
                for a in &l.added {
                    let (c0, c1) = (count(&l.text[..a.start]), count(&l.text[..a.end]));
                    let r = Rect::from_x_y_ranges(
                        at.x + c0 * g.cell..=at.x + c1 * g.cell,
                        at.y + g.row - 1.5 * g.zoom.max(0.8)..=at.y + g.row - 0.2,
                    );
                    ui.painter().rect_filled(r, CornerRadius::ZERO, p.ai);
                }
                let t = text::pieces(ui, &l.text, 15.0 * g.zoom, |_| Style::NONE);
                text::paint(ui.painter(), &t, at, g.cell, g.row, p.ai);
            }
            if let Some(e) = x.turned {
                page::margin_name(ui, pos2(origin.x + g.x(-1.5), top + g.row / 2.0), e, g.zoom, p.ai);
            }
            strip(ui, x, pos2(left, y), |ui| {
                let accept = format!("{}{yes}", tr("Accept"));
                let kind = if active { Kind::Ai } else { Kind::Plain };
                if Button::new(&accept).kind(kind).enabled(!locked).tip(tr("Put this text in"), "").show(ui).clicked() {
                    acts.push(Act::Accept(x.id));
                }
                if Button::new(&reject).tip(tr("Keep my text"), "").show(ui).clicked() {
                    acts.push(Act::Reject(x.id));
                }
                let (now, all) = x.options;
                if all > 1 {
                    ui.add_space(4.0);
                    ui.spacing_mut().item_spacing.x = 0.0;
                    if Button::icon_only(Icon::Left, tr("Previous option")).show(ui).clicked() {
                        acts.push(Act::Choose(x.id, (now + all - 1) % all));
                    }
                    sa_kit::note(ui, &format!("{}/{}", now + 1, all));
                    if Button::icon_only(Icon::Right, tr("Next option")).show(ui).clicked() {
                        acts.push(Act::Choose(x.id, (now + 1) % all));
                    }
                }
            });
            words(ui, pos2(left, y + CONTROLS + 4.0), reason);
        }
        Body::Old { why, rows, copy } => {
            words(ui, pos2(left, top + 6.0), why);
            strip(ui, x, pos2(left, y), |ui| {
                let compare = format!("{}{yes}", tr("Compare"));
                if Button::new(&compare).chosen(!rows.is_empty()).show(ui).clicked() {
                    acts.push(Act::Compare(x.id));
                }
                if Button::new(&reject).tip(tr("Keep my text"), "").show(ui).clicked() {
                    acts.push(Act::Reject(x.id));
                }
                if !rows.is_empty() && sa_kit::quiet(ui, tr("Copy suggestion")) {
                    acts.push(Act::Copy(copy.clone()));
                }
            });
            let mut y = y + CONTROLS + 8.0;
            for (name, g, c) in rows {
                let label = sa_kit::line(ui, name, font(Face::Regular, 12.0), *c, LABEL - 12.0);
                words(ui, pos2(left, y + 1.0), &label);
                words(ui, pos2(left + LABEL, y), g);
                y += g.size().y + 8.0;
            }
        }
    }
    acts
}

fn count(s: &str) -> f32 {
    s.chars().count() as f32
}

/// Laid out text, as a label so that VoiceOver finds it. A click goes through to the page.
fn words(ui: &mut Ui, at: Pos2, g: &Arc<Galley>) {
    ui.put(Rect::from_min_size(at, g.size()), egui::Label::new(g.clone()).selectable(false));
}

fn strip(ui: &mut Ui, x: &Extra, at: Pos2, add: impl FnOnce(&mut Ui)) {
    let rect = Rect::from_min_size(at, vec2(x.wide, CONTROLS));
    let layout = egui::Layout::left_to_right(egui::Align::Center);
    let mut c = ui.new_child(UiBuilder::new().id_salt(("suggestion", x.id)).max_rect(rect).layout(layout));
    c.spacing_mut().item_spacing.x = 6.0;
    add(&mut c);
}

/// The line through words that would go.
pub fn strike(ui: &Ui, from: egui::Pos2, to: f32, zoom: f32, color: Color32) {
    ui.painter().hline(from.x..=to, from.y, Stroke::new((1.1 * zoom).max(1.0), color));
}

struct Differ {
    removed: Vec<Range<usize>>,
    added: Vec<Range<usize>>,
    /// 0 nothing, 1 every word.
    common: f32,
}

/// Which words went and which came.
fn differ(old: &str, new: &str) -> Differ {
    let cut = |s: &str| -> Vec<Range<usize>> {
        s.split_whitespace()
            .map(|w| {
                let at = w.as_ptr() as usize - s.as_ptr() as usize;
                at..at + w.len()
            })
            .collect()
    };
    let (a, b) = (cut(old), cut(new));
    if a.is_empty() || b.is_empty() || a.len() * b.len() > 250_000 {
        return Differ { removed: Vec::new(), added: Vec::new(), common: 0.0 };
    }
    let w = b.len() + 1;
    let same = |i: usize, j: usize| old[a[i].clone()] == new[b[j].clone()];
    // the longest run of words both have, from the end back
    let mut t = vec![0u32; (a.len() + 1) * w];
    for i in (0..a.len()).rev() {
        for j in (0..b.len()).rev() {
            t[i * w + j] =
                if same(i, j) { t[(i + 1) * w + j + 1] + 1 } else { t[(i + 1) * w + j].max(t[i * w + j + 1]) };
        }
    }
    let (mut i, mut j) = (0, 0);
    let (mut removed, mut added): (Vec<Range<usize>>, Vec<Range<usize>>) = (Vec::new(), Vec::new());
    // words side by side are one piece, with the space between them
    let (mut last_a, mut last_b) = (usize::MAX, usize::MAX);
    let push = |list: &mut Vec<Range<usize>>, last: &mut usize, k: usize, r: &Range<usize>| {
        match list.last_mut() {
            Some(l) if last.wrapping_add(1) == k => l.end = r.end,
            _ => list.push(r.clone()),
        }
        *last = k;
    };
    while i < a.len() || j < b.len() {
        if i < a.len() && j < b.len() && same(i, j) {
            (i, j) = (i + 1, j + 1);
        } else if j >= b.len() || (i < a.len() && t[(i + 1) * w + j] >= t[i * w + j + 1]) {
            push(&mut removed, &mut last_a, i, &a[i]);
            i += 1;
        } else {
            push(&mut added, &mut last_b, j, &b[j]);
            j += 1;
        }
    }
    Differ { removed, added, common: 2.0 * t[0] as f32 / (a.len() + b.len()) as f32 }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_changed_words_are_marked() {
        let (old, new) = ("Not yet. She's just tired.", "Not yet. She's only very tired.");
        let d = differ(old, new);
        let words = |t: &str, r: &[Range<usize>]| r.iter().map(|r| t[r.clone()].to_owned()).collect::<Vec<_>>();
        assert_eq!(words(old, &d.removed), ["just"]);
        assert_eq!(words(new, &d.added), ["only very"]);
        assert!(d.common > LITTLE_CHANGED);
        assert!(differ("The office is sending people.", "They're here at eight.").common < LITTLE_CHANGED);
        assert_eq!(differ("", "é").common, 0.0);
    }

    #[test]
    fn new_text_sits_in_its_column() {
        let mut l = Vec::new();
        let they = 0..7;
        let n = column(
            &mut l,
            0,
            Element::Dialogue,
            "They're here at eight tomorrow. The lamp dies.",
            std::slice::from_ref(&they),
        );
        assert_eq!((n, l[0].col, l[1].row, l[0].added.clone(), l[1].added.len()), (2, 10, 1, vec![they], 0));
        assert_eq!(l[0].text, "They're here at eight tomorrow. The");
        l.clear();
        column(&mut l, 3, Element::Transition, "cut to:", &[]);
        assert_eq!((l[0].text.as_str(), l[0].col, l[0].row), ("CUT TO:", 53, 3));
    }
}
