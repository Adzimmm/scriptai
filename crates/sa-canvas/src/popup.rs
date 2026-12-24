//! The two small lists at the cursor: Autocomplete and the Element Menu.

use crate::geo::Geo;
use crate::view::{Follow, State};
use egui::{
    Align2, Area, CornerRadius, Id, Key, Modifiers, Order, Pos2, Rect, Role, Sense, Ui, WidgetInfo, pos2, vec2,
};
use sa_element::Completion;
use sa_kit::{Face, font, line, menu_frame, pal, tr};
use sa_model::{Element, Pos};
use sa_session::Session;

const LINE: f32 = 24.0;
/// The box around the lines, edge and padding.
const FRAME: f32 = 6.0;
const INSET: f32 = 8.0;

pub(crate) struct List {
    pub items: Vec<Completion>,
    pub chosen: usize,
}

impl List {
    pub fn new(s: &Session) -> Option<List> {
        // the other Elements have no list: do not read the whole script for them
        if !matches!(s.element(), Element::Character | Element::SceneHeading | Element::Transition) {
            return None;
        }
        let items = s.completions();
        (!items.is_empty()).then_some(List { items, chosen: 0 })
    }
}

impl State {
    pub(crate) fn open_menu(&mut self, s: &Session) {
        self.close_popups();
        if !s.is_read_only() {
            self.menu = Some(Element::PICK.iter().position(|e| *e == s.element()).unwrap_or(1));
        }
    }

    /// True when an open list used the key.
    pub(crate) fn popup_key(&mut self, key: Key, m: Modifiers, s: &mut Session) -> bool {
        if m.any() {
            return false;
        }
        let (chosen, n) = match (&mut self.menu, &mut self.list) {
            (Some(c), _) => (c, 8),
            (_, Some(l)) => (&mut l.chosen, l.items.len()),
            _ => return false,
        };
        match key {
            Key::ArrowDown => *chosen = (*chosen + 1) % n,
            Key::ArrowUp => *chosen = (*chosen + n - 1) % n,
            Key::Escape => self.close_popups(),
            Key::Enter | Key::Tab => {
                let i = *chosen;
                self.pick(i, s);
            }
            _ => return false,
        }
        true
    }

    fn pick(&mut self, i: usize, s: &mut Session) {
        let list = self.list.take();
        if self.menu.is_some() {
            s.set_element(Element::PICK[i]);
        } else if let Some(c) = list.as_ref().and_then(|l| l.items.get(i)) {
            s.accept_completion(c);
        }
        self.close_popups();
        self.follow = Some(Follow::Near);
    }

    pub(crate) fn popups(&mut self, ui: &Ui, s: &mut Session, geo: &Geo, origin: Pos2, view: Rect, id: Id) {
        let mut rows: Vec<(String, String, bool)> = Vec::new();
        let (chosen, from, name) = if let Some(c) = self.menu {
            rows.extend(Element::PICK.iter().enumerate().map(|(i, e)| (e.name().into(), format!("⌘{}", i + 1), false)));
            (c, s.cursor(), tr("Element Menu"))
        } else if let Some(l) = &self.list {
            rows.extend(l.items.iter().map(|c| {
                let d = if c.detail.is_empty() { "" } else { tr(c.detail) };
                (c.text.trim_start().to_owned(), d.to_owned(), true)
            }));
            let first = &l.items[l.chosen];
            (l.chosen, Pos::new(s.cursor().para, first.range.start), tr("Autocomplete"))
        } else {
            return;
        };
        let here = s.layout().place(s.paras(), s.cursor());
        let start = s.layout().place(s.paras(), from);
        let x = origin.x + geo.x(f32::from(start.col)) - INSET - FRAME;
        let top = origin.y + geo.row_y(here.page, here.row);
        if top + geo.row < view.top() || top > view.bottom() {
            return; // scrolled away
        }
        let p = pal(ui);
        let face = |script| if script { sa_kit::script(13.0) } else { font(Face::Regular, 13.0) };
        let made: Vec<_> = rows
            .iter()
            .map(|(t, d, script)| {
                let d = line(ui, d, font(Face::Regular, 12.0), p.ink2, 160.0);
                (line(ui, t, face(*script), p.ink, 340.0), d)
            })
            .collect();
        let wide = made.iter().map(|(t, d)| t.size().x + if d.size().x > 0.0 { d.size().x + 28.0 } else { 0.0 });
        let width = wide.fold(150.0, f32::max) + 2.0 * INSET;
        let high = rows.len() as f32 * LINE + 2.0 * FRAME;
        let under = top + geo.row + 5.0;
        let y = if under + high > view.bottom() && top - high - 5.0 > view.top() { top - high - 5.0 } else { under };
        let mut clicked = None;
        Area::new(id.with("list"))
            .order(Order::Foreground)
            .fixed_pos(pos2(x, y))
            .constrain_to(view.shrink(4.0))
            .fade_in(false)
            .accessible_name(name)
            .show(ui.ctx(), |ui| {
                menu_frame(&p).show(ui, |ui| {
                    ui.spacing_mut().item_spacing.y = 0.0;
                    for (i, (t, d)) in made.into_iter().enumerate() {
                        let (rect, r) = ui.allocate_exact_size(vec2(width, LINE), Sense::click());
                        r.widget_info(|| WidgetInfo::selected(Role::ListBoxOption, true, i == chosen, &rows[i].0));
                        if i == chosen || r.hovered() {
                            let fill = if i == chosen { p.chosen } else { p.hover };
                            ui.painter().rect_filled(rect, CornerRadius::same(5), fill);
                        }
                        let inside = rect.shrink2(vec2(INSET, 0.0));
                        let a = Align2::LEFT_CENTER.align_size_within_rect(t.size(), inside);
                        let b = Align2::RIGHT_CENTER.align_size_within_rect(d.size(), inside);
                        ui.painter().galley(a.min, t, p.ink);
                        ui.painter().galley(b.min, d, p.ink2);
                        if r.clicked() {
                            clicked = Some(i);
                        }
                    }
                });
            });
        if let Some(i) = clicked {
            self.pick(i, s);
            self.want_focus = true;
            ui.ctx().request_repaint();
        }
    }
}
