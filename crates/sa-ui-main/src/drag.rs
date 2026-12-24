//! Moving a scene by hand: what it would do, the words beside the pointer, letting go.

use crate::parts::at;
use egui::{CornerRadius, CursorIcon, Id, Key, LayerId, Order, Rect, Stroke, StrokeKind, Ui, pos2, vec2};
use sa_kit::{Face, font, line, pal, tr, trf};
use sa_session::Session;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Drag {
    pub from: usize,
    /// It would stand before this scene (the count = last).
    pub to: usize,
    /// A change under way (an AI answer, autosave does not count) makes the numbers wrong: stop.
    revision: u64,
}

impl Drag {
    pub fn new(from: usize, s: &Session) -> Self {
        Drag { from, to: from, revision: s.revision() }
    }
    pub fn moves(&self) -> bool {
        self.to != self.from && self.to != self.from + 1
    }
    /// Where the scene stands afterwards.
    pub fn lands(&self) -> usize {
        if self.to > self.from { self.to - 1 } else { self.to }
    }
}

/// "Becomes scene 2. Pages 6 to 14 change."
pub fn effect(s: &Session, d: Drag) -> String {
    let scenes = s.scenes();
    let Some(me) = scenes.get(d.from) else { return String::new() };
    if !d.moves() {
        return trf("Stays scene {}.", &[&me.number]);
    }
    // the real numbering decides, because fixed numbers do not move up
    let mut heads: Vec<_> = scenes.iter().map(|x| s.paras()[x.paras.start].clone()).collect();
    let head = heads.remove(d.from);
    heads.insert(d.lands(), head);
    let number = &sa_model::scenes(&heads)[d.lands()].number;
    let (first, last) = (d.from.min(d.to), if d.to > d.from { d.to - 1 } else { d.from });
    let l = s.layout();
    let a = l.page_of(scenes[first].paras.start);
    let end = scenes[last].paras.end;
    let b = match l.starts.get(end) {
        None => l.pages.len() - 1,
        // the next scene begins on a fresh page
        Some(&(page, 0)) => (page as usize).saturating_sub(1),
        Some(&(page, _)) => page as usize,
    }
    .max(a);
    let (from, to) = (&l.pages[a].label, &l.pages[b].label);
    if a == b {
        trf("Becomes scene {}. Page {} changes.", &[number, from])
    } else {
        trf("Becomes scene {}. Pages {} to {} change.", &[number, from, to])
    }
}

/// Call at the end of the frame. Some(new place) when the scene was let go and moved.
pub fn finish(ui: &Ui, drag: &mut Option<Drag>, s: &mut Session) -> Option<usize> {
    let d = (*drag)?;
    let (esc, up, down) =
        ui.input(|i| (i.key_pressed(Key::Escape), i.pointer.primary_released(), i.pointer.primary_down()));
    if esc || d.revision != s.revision() {
        *drag = None;
        return None;
    }
    if up {
        *drag = None;
        if d.moves() {
            s.move_scene(d.from, d.to);
            return Some(d.lands());
        }
    } else if !down {
        *drag = None;
    }
    None
}

/// The scene under the pointer, with what letting go would do.
pub fn beside_pointer(ui: &Ui, s: &Session, d: Drag, heading: &str) {
    ui.ctx().set_cursor_icon(CursorIcon::Grabbing);
    let Some(at_) = ui.input(|i| i.pointer.interact_pos()) else { return };
    let p = pal(ui);
    let most = 300.0;
    let a = line(ui, heading, font(Face::ScriptBold, 13.0), p.ink, most);
    let b = line(ui, &effect(s, d), font(Face::Regular, 12.0), if d.moves() { p.ink } else { p.ink2 }, most);
    let c = line(ui, tr("Esc cancels"), font(Face::Regular, 11.0), p.ink3, most);
    let size = vec2(a.size().x.max(b.size().x).max(c.size().x) + 24.0, 68.0);
    let room = ui.ctx().content_rect().shrink(8.0);
    let min = pos2((at_.x + 14.0).min(room.right() - size.x), (at_.y + 12.0).min(room.bottom() - size.y));
    let rect = Rect::from_min_size(min, size);
    let mut top = ui.clone_top();
    top.set_clip_rect(ui.ctx().content_rect());
    let r = CornerRadius::same(6);
    top.painter().add(p.popup_shadow().as_shape(rect, r));
    top.painter().rect(rect, r, p.raised, Stroke::new(1.0, p.line), StrokeKind::Inside);
    for (g, y) in [(a, 16.0), (b, 35.0), (c, 53.0)] {
        at(&top, rect.left() + 12.0, rect.top() + y, false, g);
    }
}

trait Top {
    fn clone_top(&self) -> Ui;
}
impl Top for Ui {
    /// A Ui above everything, for painting only.
    fn clone_top(&self) -> Ui {
        let layer = LayerId::new(Order::Tooltip, Id::unique("sa-drag"));
        Ui::new(self.ctx().clone(), Id::unique("sa-drag-ui"), egui::UiBuilder::new().layer_id(layer))
    }
}

/// Scroll by itself while a drag is near the top or bottom of its list.
pub fn scroll_near_edge(ui: &Ui, view: Rect) {
    let Some(q) = ui.input(|i| i.pointer.interact_pos()) else { return };
    let near = 32.0;
    let push = if q.y < view.top() + near {
        view.top() + near - q.y
    } else if q.y > view.bottom() - near {
        view.bottom() - near - q.y
    } else {
        return;
    };
    let dt = ui.input(|i| i.stable_dt.min(0.05));
    ui.scroll_with_delta_animation(
        vec2(0.0, push.clamp(-near, near) * 14.0 * dt),
        egui::style::ScrollAnimation::none(),
    );
    ui.ctx().request_repaint();
}

/// The line where the scene would land.
pub fn drop_line(ui: &Ui, a: egui::Pos2, b: egui::Pos2) {
    let c = pal(ui).app;
    ui.painter().line_segment([a, b], Stroke::new(2.0, c));
    ui.painter().circle_filled(a, 3.0, c);
}

#[cfg(test)]
mod tests {
    use super::*;
    use sa_model::Id as ScriptId;

    fn try_it(s: &Session, from: usize, to: usize) -> String {
        effect(s, Drag { from, to, revision: s.revision() })
    }

    #[test]
    fn says_the_number_and_the_pages() {
        let s = Session::sample();
        let last = &s.layout().pages.last().unwrap().label;
        let start = &s.scene_rows()[1].page;
        assert_eq!(try_it(&s, 2, 1), format!("Becomes scene 2. Pages {start} to {last} change."));
        for to in [1, 2] {
            assert_eq!(try_it(&s, 1, to), "Stays scene 2.");
        }
        assert!(try_it(&s, 0, 3).starts_with("Becomes scene 3."));
    }

    #[test]
    fn says_what_really_happens() {
        let mut s = Session::sample();
        let ids: Vec<ScriptId> = s.scenes().iter().map(|x| x.id).collect();
        s.edit_scene(ids[1], |i| i.number = Some("7A".into()));
        for (from, to) in [(0, 3), (0, 2), (1, 0), (1, 3), (2, 0), (2, 1)] {
            let d = Drag { from, to, revision: s.revision() };
            let said = effect(&s, d);
            s.move_scene(from, to);
            let now = &s.scenes()[d.lands()];
            assert_eq!(now.id, s.paras()[now.paras.start].id);
            assert!(said.starts_with(&format!("Becomes scene {}.", now.number)), "{from} {to}: {said}");
            s.undo();
        }
    }
}
