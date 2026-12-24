//! What the page remembers, and the order of a frame.

use crate::geo::Geo;
use crate::mouse::Drag;
use crate::popup::List;
use crate::suggest::{Act, Extras};
use crate::text::TextCache;
use crate::{Event, suggest};
use egui::scroll_area::{DragScroll, ScrollArea, ScrollSource};
use egui::{EventFilter, Id, LayerId, Order, Pos2, Rect, Sense, Ui, Vec2, vec2};
use sa_kit::{Face, font, pal, tr};
use sa_model::Selection;
use sa_session::{Session, Standing};

pub(crate) const KEYS: EventFilter =
    EventFilter { tab: true, horizontal_arrows: true, vertical_arrows: true, escape: true };

/// How the view goes after the cursor.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Follow {
    /// Just into view.
    Near,
    /// To a comfortable height, when it was out of view, or a suggestion under it was.
    Show,
}

#[derive(Default)]
pub struct State {
    pub(crate) text: TextCache,
    pub(crate) extras: Extras,
    pub(crate) geo: Option<Geo>,
    /// The view's top left corner in the scrolled area, and its size.
    pub(crate) offset: Vec2,
    pub(crate) view: Vec2,
    /// Where the middle of the view is when the page is wider than it: 0 left, 1 right.
    side: Option<f32>,
    /// The height the view is gliding to.
    glide: Option<f32>,
    pub(crate) follow: Option<Follow>,
    pub(crate) want_focus: bool,
    pub(crate) want_menu: bool,
    /// The selection at the end of the last frame: another one now was made outside.
    seen: Selection,
    /// Letters are being typed: Autocomplete may show.
    pub(crate) typing: bool,
    pub(crate) list: Option<List>,
    /// The Element Menu is open, with this line chosen.
    pub(crate) menu: Option<usize>,
    /// Text an input method is still composing. Not in the script yet.
    pub(crate) preedit: String,
    pub(crate) from_ime: bool,
    ime_turn: u64,
    had_focus: bool,
    /// A sheet over the page took the keyboard from it.
    lent: bool,
    /// When a key or click last moved the cursor.
    pub(crate) touched: f64,
    pub(crate) press: (f64, Pos2, u32),
    pub(crate) drag: Option<Drag>,
    /// Scroll by this much: a selection is dragged past the edge.
    pub(crate) pull: f32,
    /// The point of the view a zoom goes out from.
    zoom_at: Option<Vec2>,
    /// The outdated suggestion whose comparison is open.
    pub(crate) compare: Option<u64>,
    /// Suggestions the shortcuts may decide on: in the last frame their buttons were in view, or most of the view was
    /// theirs.
    pub(crate) on_screen: Vec<u64>,
    /// The room each suggestion had in the last frame, by the paragraph it stands under.
    rooms: Vec<(sa_model::Id, f32)>,
    /// The paragraph that stays where it is on the screen when suggestions above it come, go or grow: the writer's
    /// own, or the first one in view when that is elsewhere.
    pub(crate) anchor: Option<sa_model::Id>,
    pub(crate) events: Vec<Event>,
}

impl State {
    pub(crate) fn reveal(&mut self) {
        self.follow = Some(Follow::Show);
        self.want_focus = true;
    }

    pub(crate) fn completion(&self) -> Option<&str> {
        self.list.as_ref().map(|l| l.items[l.chosen].text.as_str())
    }

    pub(crate) fn close_popups(&mut self) {
        self.list = None;
        self.menu = None;
        self.typing = false;
    }

    pub(crate) fn go_to_suggestion(&mut self, s: &mut Session, forward: bool) -> bool {
        let Some((para, _)) = suggest::beside(s, forward) else { return false };
        let end = s.paras()[para].text.len();
        s.place_cursor(sa_model::Pos::new(para, end), false);
        self.reveal();
        true
    }

    pub(crate) fn show(&mut self, ui: &mut Ui, s: &mut Session, zoom: &mut f32, focus_mode: bool) -> Vec<Event> {
        ui.spacing_mut().item_spacing = Vec2::ZERO;
        ui.spacing_mut().scroll.fade.strength = 0.0;
        if s.is_read_only() {
            read_only(ui);
        }
        let view = ui.available_rect_before_wrap();
        let id = ui.scope_id().with("page");
        let p = pal(ui);
        let now = ui.input(|i| i.time);
        *zoom = zoom.clamp(0.5, 3.0);

        if s.selection() != self.seen {
            self.close_popups();
            self.follow.get_or_insert(Follow::Near);
            self.touched = now;
        }

        // the keyboard
        let reachable = ui.memory(|m| m.allows_interaction(ui.layer_id()));
        if !reachable {
            self.lent |= self.had_focus || self.want_focus;
        } else if std::mem::take(&mut self.lent) && ui.memory(|m| m.focused().is_none()) {
            self.want_focus = true;
        }
        if std::mem::take(&mut self.want_focus) && reachable {
            ui.memory_mut(|m| m.request_focus_with_filter(id, KEYS));
        }
        let focused = reachable && ui.memory(|m| m.has_focus(id));
        if focused {
            ui.memory_mut(|m| {
                m.set_focus_lock_filter(id, KEYS);
                // as on the Mac: a click on a toolbar or the desk leaves the keyboard here
                m.set_focus_surrender(id, egui::SurrenderFocusOn::Never);
            });
            if !self.had_focus {
                self.ime_turn += 1;
                self.touched = now;
            }
        } else {
            self.preedit.clear();
            self.close_popups();
        }
        self.had_focus = focused;
        // a press anywhere else closes the lists, also one that is not on the page
        let list = LayerId::new(Order::Foreground, id.with("list"));
        let pressed = ui.input(|i| i.pointer.interact_pos().filter(|_| i.pointer.any_pressed()));
        if pressed.is_some_and(|at| ui.ctx().layer_id_at(at) != Some(list)) {
            self.close_popups();
        }
        self.from_ime = false;
        // a menu or list of another part of the window has the keys while it is open
        if focused && !egui::Popup::is_any_open(ui.ctx()) {
            self.keys(ui, s);
        }
        if std::mem::take(&mut self.want_menu) {
            self.open_menu(s);
        }

        // where everything is
        self.pinch(ui, view, zoom);
        self.extras.refresh(ui, s, &p, *zoom, self.compare);
        let paper = s.side().settings.paper;
        let pages = s.layout().pages.len();
        let geo = Geo::new(paper, *zoom, pages, view.size(), focus_mode, self.extras.slots());
        let forced = self.scroll(ui, s, &geo, view, focus_mode);

        // the page
        let mut acts = Vec::new();
        let mut area = ScrollArea::both()
            .id_salt("page")
            .auto_shrink(false)
            .animated(false)
            .scroll_source(ScrollSource { scroll_bar: true, drag: DragScroll::Never, mouse_wheel: true });
        if forced {
            area = area.scroll_offset(self.offset);
        }
        let out = area.show_viewport(ui, |ui, _| {
            let (rect, _) = ui.allocate_exact_size(geo.size, Sense::hover());
            let r = ui.interact(rect, id, Sense::click_and_drag());
            self.mouse(ui, s, &geo, &r, view);
            acts = self.draw(ui, s, &geo, rect.min, view, focused, focus_mode);
            self.describe(ui, s, &r);
            self.context_menu(&r, s);
            rect.min
        });
        self.offset = out.state.clamped_offset();
        self.view = view.size();
        let over = geo.size.x - view.width();
        if over > 1.0 {
            self.side = Some(self.offset.x / over);
        }

        let origin = out.inner;
        if focused {
            self.input_method(ui, s, &geo, origin, id, view);
        }
        self.popups(ui, s, &geo, origin, view, id);
        self.geo = Some(geo);
        for a in acts {
            // the eye is on what was clicked
            if let Some(x) = a.id().and_then(|id| s.suggestion(id)) {
                self.anchor = Some(x.target());
            }
            self.act(a, s, ui.ctx());
        }
        self.seen = s.selection();
        std::mem::take(&mut self.events)
    }

    pub(crate) fn act(&mut self, a: Act, s: &mut Session, ctx: &egui::Context) {
        match a {
            Act::Accept(id) => {
                if s.accept(id) {
                    self.follow = Some(Follow::Near);
                    self.want_focus = true;
                }
            }
            Act::Reject(id) => s.reject(id),
            Act::Choose(id, n) => s.choose_option(id, n),
            Act::Compare(id) => {
                self.compare = (self.compare != Some(id)).then_some(id);
                // it opens down from its buttons
                self.anchor = s.suggestion(id).map(|x| x.target());
                if self.anchor == Some(s.para().id) {
                    self.follow = Some(Follow::Show);
                }
            }
            Act::Copy(t) => ctx.copy_text(t),
        }
        ctx.request_repaint();
    }

    /// ⌘Return and ⌘⌫. False when there is no suggestion for the key. A suggestion out of view is never decided on
    /// unseen: ⌘Return goes there, ⌘⌫ stays the writer's delete key.
    pub(crate) fn decide(&mut self, s: &mut Session, accept: bool, ctx: &egui::Context) -> bool {
        let Some(id) = suggest::at_cursor(s) else { return false };
        if !self.on_screen.contains(&id) {
            if accept && let Some(para) = s.suggestion(id).and_then(|x| s.index_of(x.target())) {
                s.place_cursor(sa_model::Pos::new(para, s.paras()[para].text.len()), false);
                self.reveal();
            }
            return accept;
        }
        let waiting = s.suggestion(id).is_some_and(|x| s.standing(x) == Standing::Waiting);
        let act = match (accept, waiting) {
            (true, true) => Act::Accept(id),
            (true, false) => Act::Compare(id),
            (false, _) => Act::Reject(id),
        };
        self.act(act, s, ctx);
        true
    }

    /// Pinch, or ⌘ and scroll: the place under the pointer stays where it is. A zoom from outside keeps the cursor
    /// (or the middle of the view) in place.
    fn pinch(&mut self, ui: &Ui, view: Rect, zoom: &mut f32) {
        let hover = ui.input(|i| i.pointer.hover_pos()).filter(|p| view.contains(*p));
        let by = ui.input(|i| i.zoom_delta());
        if by != 1.0 && hover.is_some() && ui.rect_contains_pointer(view) {
            *zoom = (*zoom * by).clamp(0.5, 3.0);
        } else if self.geo.as_ref().is_none_or(|g| g.zoom == *zoom) {
            return;
        }
        self.zoom_at = hover.filter(|_| by != 1.0).map(|h| h - view.min);
    }

    /// Set `offset`. True when the scroll area has to be told.
    fn scroll(&mut self, ui: &Ui, s: &Session, geo: &Geo, view: Rect, focus_mode: bool) -> bool {
        let was = self.offset;
        let max = (geo.size - view.size()).max(Vec2::ZERO);
        let place = s.layout().place(s.paras(), s.cursor());
        let top = geo.row_y(place.page, place.row);
        let mut forced = false;

        if let Some(old) = self.geo.take_if(|g| g.zoom != geo.zoom) {
            let at = self.zoom_at.take().unwrap_or_else(|| {
                let y = top_in(&old, place.page, place.row) - self.offset.y;
                if (0.0..self.view.y).contains(&y) { vec2(self.view.x / 2.0, y) } else { self.view / 2.0 }
            });
            self.offset = old.carry(self.offset + at, geo) - at;
            self.glide = None;
            forced = true;
        }
        forced |= self.hold(s, geo);
        if max.x > 0.0 {
            let side = self.side.unwrap_or(0.5);
            if self.view.x != view.width() || self.side.is_none() {
                self.offset.x = side * max.x;
                forced = true;
            }
        }

        let wheel = ui.input(|i| i.smooth_scroll_delta().y != 0.0) && ui.rect_contains_pointer(view);
        if wheel {
            self.glide = None;
        }
        let h = view.height();
        if let Some(f) = self.follow.take() {
            let from = self.glide.unwrap_or(self.offset.y);
            let to = if focus_mode {
                top + geo.row / 2.0 - h * 0.45
            } else {
                let (over, mut under) = ((geo.row * 2.0).min(h / 6.0), (geo.row * 4.0).min(h / 4.0));
                if f == Follow::Show {
                    let here = self.extras.list.iter().filter(|e| e.para == s.cursor().para);
                    under = under.max(here.map(|e| e.slot.h).sum::<f32>().min(h * 0.6));
                }
                let seen = top - over >= from && top + geo.row + under <= from + h;
                match f {
                    _ if seen => from,
                    Follow::Show => top - h * 0.35,
                    Follow::Near if top - over < from => top - over,
                    Follow::Near => top + geo.row + under - h,
                }
            };
            let to = to.clamp(0.0, max.y);
            if (to - self.offset.y).abs() > h * 1.5 || self.geo.is_none() && self.view == Vec2::ZERO {
                self.offset.y = to;
                self.glide = None;
                forced = true;
            } else if (to - self.offset.y).abs() > 0.5 {
                self.glide = Some(to);
            }
            let x = geo.x(f32::from(place.col));
            let edge = 24.0_f32.min(view.width() / 4.0);
            let x =
                self.offset.x.clamp((x + edge - view.width()).min(x - edge), (x - edge).max(x + edge - view.width()));
            if max.x > 0.0 && x != self.offset.x {
                self.offset.x = x;
                forced = true;
            }
        }
        if let Some(to) = self.glide {
            let dt = ui.input(|i| i.stable_dt).min(0.05);
            let left = to - self.offset.y;
            if left.abs() < 0.6 {
                self.offset.y = to;
                self.glide = None;
            } else {
                self.offset.y += left * (1.0 - (-18.0 * dt).exp());
                ui.ctx().request_repaint();
            }
            forced = true;
        }
        if self.pull != 0.0 {
            self.offset.y += std::mem::take(&mut self.pull);
            forced = true;
        }
        self.offset = self.offset.clamp(Vec2::ZERO, max);
        forced || self.offset != was
    }

    /// Suggestions take room on the screen. What the writer looks at must not jump when that changes.
    fn hold(&mut self, s: &Session, geo: &Geo) -> bool {
        let rooms: Vec<_> = self.extras.list.iter().map(|e| (s.paras()[e.para].id, e.slot.h)).collect();
        if rooms == self.rooms {
            return false;
        }
        let was = std::mem::replace(&mut self.rooms, rooms);
        // after a zoom `scroll` has found the place already
        if self.geo.as_ref().is_none_or(|g| g.zoom != geo.zoom) {
            return false;
        }
        let Some(here) = self.anchor.and_then(|id| s.index_of(id)) else { return false };
        let above = |r: &[(sa_model::Id, f32)]| -> f32 {
            r.iter().filter(|x| s.index_of(x.0).is_some_and(|i| i < here)).map(|x| x.1).sum()
        };
        let by = above(&self.rooms) - above(&was);
        self.offset.y += by;
        self.glide = self.glide.map(|g| g + by);
        by != 0.0
    }

    /// For VoiceOver.
    fn describe(&self, ui: &Ui, s: &Session, r: &egui::Response) {
        r.widget_info(|| {
            let mut w = egui::WidgetInfo::labeled(egui::Role::MultilineTextInput, ui.is_enabled(), tr("Script"));
            w.current_text_value = Some(s.para().shown().into_owned());
            w
        });
    }

    fn input_method(&mut self, ui: &Ui, s: &Session, geo: &Geo, origin: Pos2, id: Id, view: Rect) {
        let place = s.layout().place(s.paras(), s.cursor());
        let at = origin + vec2(geo.x(f32::from(place.col)), geo.row_y(place.page, place.row));
        let whole = ui.ctx().layer_transform_to_global(ui.layer_id()).unwrap_or_default();
        let cursor = Rect::from_min_size(at, vec2(1.0, geo.row));
        let mut out =
            egui::output::IMEOutput::new(id, self.ime_turn, egui::IMEPurpose::Normal, whole * view, whole * cursor);
        let sel = s.selection();
        let anchor = if sel.anchor.para == sel.head.para { sel.anchor.at } else { sel.head.at };
        out.surrounding_text = egui::output::IMESurroundingText::from_text(&s.para().text, sel.head.at, anchor, None);
        if self.from_ime {
            out.change_cause = egui::output::ImeChangeCause::InputMethod;
        }
        ui.output_mut(|o| o.ime = Some(out));
    }
}

fn top_in(g: &Geo, page: usize, row: u16) -> f32 {
    g.row_y(page.min(g.pages.saturating_sub(1)), row)
}

fn read_only(ui: &mut Ui) {
    let p = pal(ui);
    let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), 28.0), Sense::hover());
    ui.painter().rect_filled(rect, 0.0, p.panel);
    ui.painter().hline(rect.x_range(), rect.bottom() - 0.5, egui::Stroke::new(1.0, p.line));
    let t = tr("Read only: a newer ScriptAI made this script. Update the app to change it.");
    let g = sa_kit::line(ui, t, font(Face::Regular, 12.0), p.ink2, rect.width() - 24.0);
    ui.painter().galley(rect.center() - g.size() / 2.0, g, p.ink2);
}

impl State {
    /// The selection was changed here and the view must not go after it.
    pub(crate) fn stay(&mut self, s: &Session) {
        self.seen = s.selection();
        self.follow = None;
    }
}
