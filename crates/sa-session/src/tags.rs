//! What the planning screens change: breakdown tags, cards sent to the script, names in the Character Book.

use crate::Session;
use crate::find::Find;
use sa_model::{
    BreakdownItem, Change, Element, Id, Mark, MarkKind, Paragraph, Side, Splice, TagCategory, Transaction,
    eq_ignore_case,
};
use std::ops::Range;
use std::sync::Arc;

impl Session {
    /// Everything `f` changes becomes one Undo step called `label`.
    pub fn one_step<R>(&mut self, label: &str, f: impl FnOnce(&mut Session) -> R) -> R {
        self.typing = None;
        let old = std::mem::take(&mut self.undo);
        let r = f(self);
        let new = std::mem::replace(&mut self.undo, old);
        if let (Some(first), Some(last)) = (new.first(), new.last()) {
            let (before, after) = (first.before, last.after);
            let changes = new.into_iter().flat_map(|t| t.changes).collect();
            self.undo.push(Transaction { label: label.to_owned(), changes, before, after });
            if self.undo.len() > crate::UNDO_STEPS {
                self.undo.remove(0);
            }
        }
        self.typing = None;
        r
    }

    /// The confirmed tags of these paragraphs in script order: the paragraph, the mark and the
    /// [`BreakdownItem`] it stands for. Tags in several scenes may share one.
    pub fn tags(&self, paras: Range<usize>) -> Vec<(Id, Mark, Id)> {
        let mut out = Vec::new();
        for p in &self.paras()[paras] {
            let from = out.len();
            out.extend(p.marks.iter().filter_map(|m| match m.kind {
                MarkKind::Tag { item, sure: true } => Some((p.id, m.clone(), item)),
                _ => None,
            }));
            out[from..].sort_by_key(|t: &(Id, Mark, Id)| t.1.start);
        }
        out
    }

    /// Tag words (paragraph, bytes, category), all in one Undo step. Words with the name and category of a known item
    /// share its record. A word has one tag: older tags under the new words go. Returns the ids of the tags made.
    pub fn add_tags(&mut self, list: &[(Id, Range<usize>, TagCategory)]) -> Vec<Id> {
        if self.read_only {
            return Vec::new();
        }
        self.one_step("Tag", |s| list.iter().filter_map(|(p, r, c)| s.add_tag(*p, r.clone(), *c)).collect())
    }

    fn add_tag(&mut self, para: Id, range: Range<usize>, category: TagCategory) -> Option<Id> {
        let i = self.index_of(para)?;
        let text = &self.paras()[i].text;
        let piece = text.get(range.clone())?;
        let start = range.start + piece.len() - piece.trim_start().len();
        let name = piece.trim().to_owned();
        let end = start + name.len();
        if name.is_empty() {
            return None;
        }
        let known = self.side().items.iter().find(|x| x.category == category && eq_ignore_case(x.name.trim(), &name));
        let item = match known.map(|x| x.id) {
            Some(id) => id,
            None => {
                let id = self.new_id();
                let new = BreakdownItem { id, category, name, ..Default::default() };
                self.edit_side("Tag", |side| side.items.push(new));
                id
            }
        };
        let id = self.new_id();
        let mut gone = Vec::new();
        self.change_para("Tag", i, |p| {
            p.marks.retain(|m| match m.kind {
                MarkKind::Tag { item, .. } if m.start < end && start < m.end => {
                    gone.push(item);
                    false
                }
                _ => true,
            });
            p.marks.push(Mark { id, start, end, kind: MarkKind::Tag { item, sure: true } });
        });
        self.drop_unused(&gone);
        Some(id)
    }

    /// Take tags off, in one Undo step. A record with something written in it stays for when the words are tagged
    /// again; an empty one goes with its last tag.
    pub fn remove_tags(&mut self, ids: &[Id]) {
        if self.read_only {
            return;
        }
        self.one_step("Remove tag", |s| {
            let mut gone = Vec::new();
            for i in 0..s.paras().len() {
                if s.paras()[i].marks.iter().any(|m| ids.contains(&m.id)) {
                    s.change_para("Remove tag", i, |p| {
                        p.marks.retain(|m| match m.kind {
                            MarkKind::Tag { item, .. } if ids.contains(&m.id) => {
                                gone.push(item);
                                false
                            }
                            _ => true,
                        });
                    });
                }
            }
            s.drop_unused(&gone);
        });
    }

    fn drop_unused(&mut self, items: &[Id]) {
        let used = |id: Id| {
            let mut marks = self.paras().iter().flat_map(|p| &p.marks);
            marks.any(|m| matches!(m.kind, MarkKind::Tag { item, .. } if item == id))
        };
        let gone: Vec<Id> = items.iter().copied().filter(|id| !used(*id)).collect();
        let empty = |x: &BreakdownItem| [&x.quantity, &x.status, &x.notes].iter().all(|t| t.trim().is_empty());
        if self.side().items.iter().any(|x| gone.contains(&x.id) && empty(x)) {
            self.edit_side("Remove tag", |side| side.items.retain(|x| !(gone.contains(&x.id) && empty(x))));
        }
    }

    /// Change an item's category wherever it is tagged. When the list already has that name there, the two become one
    /// record. Returns the record that is left.
    pub fn set_item_category(&mut self, item: Id, to: TagCategory) -> Id {
        let Some(me) = self.side().items.iter().find(|x| x.id == item).cloned() else { return item };
        if self.read_only || me.category == to {
            return item;
        }
        let twin = |x: &&BreakdownItem| x.category == to && eq_ignore_case(x.name.trim(), me.name.trim());
        let Some(twin) = self.side().items.iter().find(twin).map(|x| x.id) else {
            self.edit_side("Item category", |side| {
                side.items.iter_mut().filter(|x| x.id == item).for_each(|x| x.category = to);
            });
            return item;
        };
        self.one_step("Item category", |s| {
            for i in 0..s.paras().len() {
                let mine = |m: &Mark| matches!(m.kind, MarkKind::Tag { item: x, .. } if x == item);
                if s.paras()[i].marks.iter().any(mine) {
                    s.change_para("Item category", i, |p| {
                        for m in &mut p.marks {
                            if let MarkKind::Tag { item: x, .. } = &mut m.kind
                                && *x == item
                            {
                                *x = twin;
                            }
                        }
                    });
                }
            }
            s.edit_side("Item category", |side| {
                if let Some(t) = side.items.iter_mut().find(|x| x.id == twin) {
                    // what was written on either record is kept
                    for (to, from) in
                        [(&mut t.quantity, &me.quantity), (&mut t.status, &me.status), (&mut t.notes, &me.notes)]
                    {
                        if to.trim().is_empty() {
                            to.clone_from(from);
                        } else if !from.trim().is_empty() && to != from {
                            *to = format!("{to}; {from}");
                        }
                    }
                }
                side.items.retain(|x| x.id != item);
            });
        });
        twin
    }

    /// A card's text becomes the summary of a scene (None: of a new scene at the end). The card stays and remembers
    /// the scene. One Undo step. Returns the scene.
    pub fn send_card(&mut self, card: Id, scene: Option<Id>) -> Option<Id> {
        let c = self.side().cards.iter().find(|c| c.id == card)?;
        let words = if c.text.trim().is_empty() { &c.title } else { &c.text };
        let summary = sa_ai::tidy(words);
        if self.read_only || summary.is_empty() || scene.is_some_and(|id| self.index_of(id).is_none()) {
            return None;
        }
        Some(self.one_step("Send card to script", |s| {
            let id = scene.unwrap_or_else(|| {
                let id = s.new_id();
                let new = vec![Arc::new(Paragraph::new(id, Element::SceneHeading, "INT. "))];
                let end = s.paras().len();
                // a script with nothing in it but one empty line begins with the scene
                let blank = end == 1 && s.paras()[0].is_blank();
                let (at, removed) = if blank { (0, s.paras().to_vec()) } else { (end, Vec::new()) };
                let c = Change::Paras(Splice { at, removed, inserted: new });
                s.commit("New scene", vec![c], s.selection, false);
                id
            });
            s.edit_scene(id, |i| i.summary = summary);
            s.edit_side("Send card", |side: &mut Side| {
                side.cards.iter_mut().filter(|c| c.id == card).for_each(|c| c.scene = Some(id));
            });
            id
        }))
    }

    /// How many places [`Session::rename_in_book`] would change in the script.
    pub fn count_name(&self, name: &str) -> usize {
        let text = name.trim().to_owned();
        if text.is_empty() { 0 } else { self.find(&Find { text, whole_words: true, ..Default::default() }).len() }
    }

    /// Rename a character in the script and in the Character Book, as one Undo step. Returns how many places in the
    /// script. When the new name has a profile already, that one is kept as it is.
    pub fn rename_in_book(&mut self, old: &str, new: &str) -> usize {
        let new = sa_ai::tidy(new);
        if self.read_only || new.is_empty() || old.trim().is_empty() || new == old.trim() {
            return 0;
        }
        self.one_step("Rename character", |s| {
            let n = s.rename_character(old, &new);
            let same = eq_ignore_case(old.trim(), &new);
            let taken = !same && s.side().characters.iter().any(|c| eq_ignore_case(c.name.trim(), &new));
            if !taken {
                s.edit_side("Rename character", |side| {
                    let mine = side.characters.iter_mut().filter(|c| eq_ignore_case(c.name.trim(), old.trim()));
                    mine.for_each(|c| c.name.clone_from(&new));
                });
            }
            n
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use sa_model::{Card, CharacterProfile, Pos};

    fn tag(s: &Session, para: usize, word: &str, category: TagCategory) -> (Id, Range<usize>, TagCategory) {
        let p = &s.paras()[para];
        let a = p.text.find(word).expect("the word");
        (p.id, a..a + word.len(), category)
    }

    fn words(s: &Session) -> Vec<String> {
        let at = |t: &(Id, Mark, Id)| s.project().find(t.0).unwrap().text[t.1.start..t.1.end].to_owned();
        s.tags(0..s.paras().len()).iter().map(at).collect()
    }

    #[test]
    fn a_tag_follows_its_words() {
        let mut s = Session::sample();
        let t = tag(&s, 1, "old lantern", TagCategory::Props);
        assert_eq!(s.add_tags(&[t]).len(), 1);
        s.place_cursor(Pos::new(1, 0), false);
        s.insert_text("Hujan é ’ 🌧. ");
        assert_eq!(words(&s), ["old lantern"]);
        // cut in two before it, the tag goes with the second half
        s.place_cursor(Pos::new(1, 20), false);
        s.enter();
        assert_eq!(words(&s), ["old lantern"]);
        s.move_scene(0, 2);
        assert_eq!(words(&s), ["old lantern"]);
    }

    #[test]
    fn one_undo_step_for_a_whole_answer() {
        let mut s = Session::sample();
        let before = s.project().clone();
        let list = [
            tag(&s, 1, "old lantern", TagCategory::Props),
            tag(&s, 1, "Rain", TagCategory::Sfx),
            tag(&s, 2, "Toolbox", TagCategory::Props),
        ];
        assert_eq!(s.add_tags(&list).len(), 3);
        assert_eq!((words(&s).len(), s.side().items.len()), (3, 3));
        s.undo();
        assert_eq!((&s.project().paras, &s.project().side), (&before.paras, &before.side));
        assert!(s.can_undo().is_none());
        s.redo();
        assert_eq!(words(&s), ["Rain", "old lantern", "Toolbox"]);
    }

    #[test]
    fn scenes_share_the_record_and_notes_are_not_lost() {
        let mut s = Session::sample();
        let ids = s.add_tags(&[tag(&s, 2, "Toolbox", TagCategory::Props), tag(&s, 8, "toolbox", TagCategory::Props)]);
        assert_eq!(s.side().items.len(), 1);
        s.edit_side("Item", |x| x.items[0].notes = "Red one".into());
        s.remove_tags(&ids);
        assert_eq!((words(&s).len(), s.side().items.len()), (0, 1));
        // a space caught with the word is not part of it
        let t = tag(&s, 8, " toolbox", TagCategory::Props);
        s.add_tags(&[t]);
        assert_eq!((words(&s), s.side().items.len()), (vec!["toolbox".to_owned()], 1));
        // an empty record goes with its last tag
        let ids = s.add_tags(&[tag(&s, 1, "oil", TagCategory::Props)]);
        s.remove_tags(&ids);
        assert_eq!(s.side().items.len(), 1);
    }

    #[test]
    fn a_word_has_one_tag_and_twins_become_one() {
        let mut s = Session::sample();
        s.add_tags(&[tag(&s, 1, "lantern", TagCategory::Set)]);
        s.add_tags(&[tag(&s, 1, "old lantern", TagCategory::Props)]);
        assert_eq!((words(&s), s.side().items.len()), (vec!["old lantern".to_owned()], 1));
        s.add_tags(&[tag(&s, 2, "Toolbox", TagCategory::Set), tag(&s, 8, "toolbox", TagCategory::Props)]);
        let set = s.side().items.iter().find(|i| i.category == TagCategory::Set).unwrap().id;
        let left = s.set_item_category(set, TagCategory::Props);
        assert_ne!(left, set);
        assert_eq!(s.tags(0..s.paras().len()).iter().filter(|t| t.2 == left).count(), 2);
        s.undo();
        assert!(s.side().items.iter().any(|i| i.id == set));
    }

    #[test]
    fn a_card_becomes_a_summary() {
        let mut s = Session::sample();
        s.edit_side("Card", |x| {
            x.cards.push(Card {
                id: Id(900),
                title: "Ending".into(),
                text: "The lamp\nlights.".into(),
                ..Card::default()
            })
        });
        let (scene, steps) = (s.scenes()[1].id, s.undo.len());
        assert_eq!(s.send_card(Id(900), Some(scene)), Some(scene));
        assert_eq!(s.scene_rows()[1].summary, "The lamp lights.");
        assert_eq!((s.side().cards[0].scene, s.undo.len()), (Some(scene), steps + 1));
        s.undo();
        assert!(s.scene_rows()[1].summary.starts_with("ZUL") && s.side().cards[0].scene.is_none());
        s.send_card(Id(900), None);
        assert_eq!((s.scenes().len(), s.undo.len()), (4, steps + 1));
        s.undo();
        assert_eq!(s.scenes().len(), 3);
    }

    #[test]
    fn a_new_name_goes_everywhere_in_one_step() {
        let mut s = Session::sample();
        s.edit_side("P", |x| x.characters.push(CharacterProfile { name: "Pak Man".into(), ..Default::default() }));
        let (steps, n) = (s.undo.len(), s.count_name("PAK MAN"));
        assert_eq!(s.rename_in_book("PAK MAN", "Pak Din"), n);
        assert_eq!((s.side().characters[0].name.as_str(), s.undo.len()), ("Pak Din", steps + 1));
        assert!(s.cast().iter().all(|c| c.name != "PAK MAN"));
        s.undo();
        assert_eq!(s.side().characters[0].name, "Pak Man");
        assert!(s.cast().iter().any(|c| c.name == "PAK MAN"));
    }
}
