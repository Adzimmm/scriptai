//! The suggestions that wait, in script order. Worked out again only when the script or the suggestions change.

use sa_model::Id;
use sa_session::{Op, Session, Standing, Suggestion};
use std::collections::HashMap;

#[derive(Default)]
pub struct Waiting {
    key: Option<(u64, usize, u64)>,
    /// From top to bottom.
    pub on_page: Vec<Item>,
    /// Their paragraph was deleted.
    pub missing: Vec<Item>,
}

/// What one answer suggests for one paragraph. That is one suggestion, or two when Clean Up Text splits a line; those
/// are accepted and rejected together.
pub struct Item {
    pub ids: Vec<u64>,
    pub job: u64,
    /// The index of its paragraph (0 when it was deleted).
    pub para: usize,
    pub standing: Standing,
}

/// [`Session::standing`] with the paragraph already found: asking one by one would walk the script for each.
fn standing(s: &Suggestion, para: Option<usize>, session: &Session) -> Standing {
    let (Op::Rewrite { seen, .. } | Op::Insert { seen, .. }) = &s.op;
    match para {
        None => Standing::Missing,
        Some(i) if session.paras()[i].fingerprint() == *seen => Standing::Waiting,
        Some(_) => Standing::Outdated,
    }
}

impl Waiting {
    pub fn update(&mut self, s: &Session) {
        let all = s.suggestions();
        let key = (s.revision(), all.len(), all.last().map_or(0, |x| x.id));
        if self.key == Some(key) {
            return;
        }
        *self = Waiting { key: Some(key), ..Waiting::default() };
        if all.is_empty() {
            return;
        }
        let places: HashMap<Id, usize> = s.paras().iter().enumerate().map(|(i, p)| (p.id, i)).collect();
        let mut items: Vec<Item> = Vec::new();
        let mut known: HashMap<(u64, Id), usize> = HashMap::new();
        for x in all {
            let n = *known.entry((x.job, x.target())).or_insert(items.len());
            if n == items.len() {
                let para = places.get(&x.target()).copied();
                items.push(Item {
                    ids: Vec::new(),
                    job: x.job,
                    para: para.unwrap_or(0),
                    standing: standing(x, para, s),
                });
            }
            items[n].ids.push(x.id);
        }
        (self.missing, self.on_page) = items.into_iter().partition(|x| x.standing == Standing::Missing);
        self.on_page.sort_by_key(|x| x.para);
    }

    pub fn is_empty(&self) -> bool {
        self.on_page.is_empty() && self.missing.is_empty()
    }
    pub fn ready(&self) -> impl Iterator<Item = &Item> {
        self.on_page.iter().filter(|x| x.standing == Standing::Waiting)
    }
    pub fn outdated(&self) -> impl Iterator<Item = &Item> {
        self.on_page.iter().filter(|x| x.standing == Standing::Outdated)
    }

    /// The paragraph of the next one after (or before) the cursor's paragraph, round and round.
    pub fn step(&self, from: usize, forward: bool) -> Option<usize> {
        let v = &self.on_page;
        let hit = match forward {
            true => v.iter().find(|x| x.para > from).or(v.first()),
            false => v.iter().rev().find(|x| x.para < from).or(v.last()),
        };
        hit.map(|x| x.para)
    }
}

impl Item {
    /// The text it would put in, for Copy.
    pub fn text(&self, s: &Session) -> String {
        let one = |id: &u64| match &s.suggestion(*id)?.op {
            Op::Rewrite { options, chosen, .. } => options.get(*chosen).cloned(),
            Op::Insert { paras, .. } => Some(paras.iter().map(|p| p.1.as_str()).collect::<Vec<_>>().join("\n")),
        };
        self.ids.iter().filter_map(one).collect::<Vec<_>>().join("\n")
    }

    pub fn reject(&self, s: &mut Session) {
        for id in &self.ids {
            s.reject(*id);
        }
    }
}
