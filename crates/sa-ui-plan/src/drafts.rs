//! Fields that write into the script's side data. What is typed goes in when the writer leaves the field or pauses:
//! one Undo step, as with typing on the page.

use egui::{Id as Slot, Response, Ui};
use sa_model::{Act, BreakdownItem, CharacterProfile, Id, Shot, eq_ignore_case};
use sa_session::Session;

/// The pause that ends a step, in seconds.
const PAUSE: f64 = 1.5;

/// What a field shows and changes.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum Place {
    Item(Id, ItemPart),
    /// A column of a shot, 0 to 4: size, angle, move, content, items.
    Shot(Id, usize),
    /// A character by name; the profile is made with the first word.
    Profile(String, ProfilePart),
    Act(Id, ActPart),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ItemPart {
    Name,
    Quantity,
    Status,
    Notes,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ActPart {
    Name,
    Text,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ProfilePart {
    Age,
    Role,
    Wants,
    Fears,
    Relations,
    Sound,
    Dialect,
    Calls,
    Avoid,
}

pub fn shot_part(x: &mut Shot, column: usize) -> &mut String {
    match column {
        0 => &mut x.size,
        1 => &mut x.angle,
        2 => &mut x.movement,
        3 => &mut x.content,
        _ => &mut x.items,
    }
}

fn item_part(x: &mut BreakdownItem, part: ItemPart) -> &mut String {
    match part {
        ItemPart::Name => &mut x.name,
        ItemPart::Quantity => &mut x.quantity,
        ItemPart::Status => &mut x.status,
        ItemPart::Notes => &mut x.notes,
    }
}

fn profile_text(c: &CharacterProfile, part: ProfilePart) -> String {
    match part {
        ProfilePart::Age => c.age.clone(),
        ProfilePart::Role => c.role.clone(),
        ProfilePart::Wants => c.wants.clone(),
        ProfilePart::Fears => c.fears.clone(),
        ProfilePart::Relations => c.relations.clone(),
        ProfilePart::Sound => c.sound.join(", "),
        ProfilePart::Dialect => c.dialect.clone(),
        ProfilePart::Calls => c.calls.clone(),
        ProfilePart::Avoid => c.avoid.join(", "),
    }
}

fn labels(t: &str) -> Vec<String> {
    t.split(',').map(str::trim).filter(|x| !x.is_empty()).map(str::to_owned).collect()
}

/// The profile with this name; made when there is none.
pub fn profile<'a>(list: &'a mut Vec<CharacterProfile>, name: &str, fresh: Id) -> &'a mut CharacterProfile {
    let i = list.iter().position(|c| eq_ignore_case(c.name.trim(), name.trim())).unwrap_or_else(|| {
        list.push(CharacterProfile { id: fresh, name: name.trim().to_owned(), ..Default::default() });
        list.len() - 1
    });
    &mut list[i]
}

impl Place {
    /// None when what it belongs to is gone.
    fn read(&self, s: &Session) -> Option<String> {
        let side = s.side();
        match self {
            Place::Item(id, part) => {
                side.items.iter().find(|x| x.id == *id).map(|x| item_part(&mut x.clone(), *part).clone())
            }
            Place::Shot(id, n) => {
                side.shots.iter().find(|x| x.id == *id).map(|x| shot_part(&mut x.clone(), *n).clone())
            }
            Place::Profile(name, part) => {
                let c = side.characters.iter().find(|c| eq_ignore_case(c.name.trim(), name.trim()));
                Some(c.map(|c| profile_text(c, *part)).unwrap_or_default())
            }
            Place::Act(id, part) => side.acts.iter().find(|x| x.id == *id).map(|x| match part {
                ActPart::Name => x.name.clone(),
                ActPart::Text => x.text.clone(),
            }),
        }
    }

    fn write(&self, s: &mut Session, text: &str) {
        let t = text.trim().to_owned();
        match self {
            // an item without a name could not be found again
            Place::Item(_, ItemPart::Name) if t.is_empty() => {}
            Place::Item(id, part) => s.edit_side("Item details", |side| {
                side.items.iter_mut().filter(|x| x.id == *id).for_each(|x| *item_part(x, *part) = t.clone());
            }),
            Place::Shot(id, n) => s.edit_side("Shot List", |side| {
                side.shots.iter_mut().filter(|x| x.id == *id).for_each(|x| *shot_part(x, *n) = t.clone());
            }),
            Place::Profile(name, part) => {
                let id = s.new_id();
                s.edit_side("Character details", |side| {
                    let c = profile(&mut side.characters, name, id);
                    match part {
                        ProfilePart::Age => c.age = t,
                        ProfilePart::Role => c.role = t,
                        ProfilePart::Wants => c.wants = t,
                        ProfilePart::Fears => c.fears = t,
                        ProfilePart::Relations => c.relations = t,
                        ProfilePart::Sound => c.sound = labels(&t),
                        ProfilePart::Dialect => c.dialect = t,
                        ProfilePart::Calls => c.calls = t,
                        ProfilePart::Avoid => c.avoid = labels(&t),
                    }
                });
            }
            Place::Act(id, part) => s.edit_side("Act", |side| {
                side.acts.iter_mut().filter(|x| x.id == *id).for_each(|x: &mut Act| match part {
                    ActPart::Name => x.name = t.clone(),
                    ActPart::Text => x.text = t.clone(),
                });
            }),
        }
    }

    pub fn slot(&self) -> Slot {
        Slot::unique(("plan-field", self))
    }
}

struct Draft {
    place: Place,
    text: String,
    /// What the script had when the text was last the same.
    base: String,
    typed: f64,
    /// It was just written: what the script has now may be tidier than what was typed.
    written: bool,
    seen: bool,
}

#[derive(Default)]
pub struct Drafts(Vec<Draft>);

impl Drafts {
    /// `show` draws the field for the text under this id.
    pub fn field(
        &mut self,
        ui: &mut Ui,
        s: &mut Session,
        place: &Place,
        show: impl FnOnce(&mut Ui, &mut String, Slot) -> Response,
    ) -> Option<Response> {
        let now = place.read(s)?;
        let mut mine = self.0.iter().position(|d| d.place == *place);
        if let Some(i) = mine {
            let d = &mut self.0[i];
            if std::mem::take(&mut d.written) {
                d.base.clone_from(&now);
            }
            // changed elsewhere (Undo, the AI): the script is right
            if d.base != now {
                self.0.remove(i);
                mine = None;
            }
        }
        let mut text = mine.map_or_else(|| now.clone(), |i| self.0[i].text.clone());
        let r = show(ui, &mut text, place.slot());
        let time = ui.input(|i| i.time);
        if mine.is_none() && (r.changed() || r.has_focus()) {
            self.0.push(Draft {
                place: place.clone(),
                text: text.clone(),
                base: now,
                typed: time,
                written: false,
                seen: true,
            });
            mine = Some(self.0.len() - 1);
        }
        if let Some(i) = mine {
            let d = &mut self.0[i];
            d.seen = true;
            if d.text != text {
                d.text = text;
                d.typed = time;
            }
            let open = d.text.trim() != d.base.trim();
            if open && (!r.has_focus() || time - d.typed > PAUSE) {
                let (place, text) = (d.place.clone(), d.text.clone());
                d.written = true;
                place.write(s, &text);
            } else if open {
                ui.ctx().request_repaint_after_secs(PAUSE as f32 + 0.05);
            }
            if !r.has_focus() {
                self.0.remove(i);
            }
        }
        Some(r)
    }

    /// Call after the fields of a frame: what was typed in one that is no longer on the screen goes in too.
    pub fn end_frame(&mut self, s: &mut Session) {
        for d in std::mem::take(&mut self.0) {
            if d.seen {
                self.0.push(Draft { seen: false, ..d });
            } else {
                d.put(s);
            }
        }
    }

    /// Everything typed goes in now.
    pub fn finish(&mut self, s: &mut Session) {
        std::mem::take(&mut self.0).into_iter().for_each(|d| d.put(s));
    }
}

impl Draft {
    fn put(self, s: &mut Session) {
        let same = self.place.read(s).is_some_and(|now| self.written || now == self.base);
        if same && self.text.trim() != self.base.trim() && !self.written {
            self.place.write(s, &self.text);
        }
    }
}
