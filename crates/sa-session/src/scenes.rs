//! The Scene List: moving scenes, summaries, colours.

use crate::Session;
use sa_model::{Change, Element, Id, Paragraph, Pos, SceneInfo, Selection, Splice};
use std::sync::Arc;

/// One row of the Scene List.
#[derive(Clone, Debug, PartialEq)]
pub struct SceneRow {
    pub id: Id,
    pub number: String,
    /// The heading in capitals.
    pub heading: String,
    /// The writer's summary, or empty.
    pub summary: String,
    /// Shown grey when there is no summary: the first Action line.
    pub first_action: String,
    /// The label of the first page.
    pub page: String,
    pub eighths: u32,
    pub seconds: f32,
    pub info: SceneInfo,
    /// Speaking characters, in order of appearance.
    pub names: Vec<String>,
}

impl Session {
    pub fn scene_rows(&self) -> Vec<SceneRow> {
        self.scenes().iter().enumerate().map(|(i, s)| self.scene_row(i, s)).collect()
    }

    fn scene_row(&self, i: usize, s: &sa_model::Scene) -> SceneRow {
        let paras = &self.paras()[s.paras.clone()];
        let info = paras[0].scene.as_deref().cloned().unwrap_or_default();
        let mut names: Vec<String> = Vec::new();
        for p in paras.iter().filter(|p| p.element == Element::Character) {
            let n = sa_model::caps(sa_element::cue_name(&p.text)).into_owned();
            if !n.is_empty() && !names.contains(&n) {
                names.push(n);
            }
        }
        let first = paras.iter().find(|p| p.element == Element::Action && !p.is_blank());
        SceneRow {
            id: s.id,
            number: s.number.clone(),
            heading: paras[0].shown().trim().to_owned(),
            summary: info.summary.clone(),
            first_action: first.map_or(String::new(), |p| p.text.clone()),
            page: self.layout().pages[self.layout().page_of(s.paras.start)].label.clone(),
            eighths: self.layout().eighths(s.paras.clone()),
            seconds: self.scene_seconds()[i],
            info,
            names,
        }
    }

    /// Move scene `from` so that it stands before scene `to` (`to == scenes().len()` puts it last). Heading, text and
    /// notes go together. An automatic version is kept first.
    pub fn move_scene(&mut self, from: usize, to: usize) {
        let s = self.scenes();
        if from >= s.len() || to > s.len() || to == from || to == from + 1 || self.read_only {
            return;
        }
        let r = s[from].paras.clone();
        let dest = s.get(to).map_or(self.paras().len(), |t| t.paras.start);
        self.keep_version("Before reordering scenes", true);
        let block = self.paras()[r.clone()].to_vec();
        let at = if dest > r.start { dest - block.len() } else { dest };
        let changes = vec![
            Change::Paras(Splice { at: r.start, removed: block.clone(), inserted: Vec::new() }),
            Change::Paras(Splice { at, removed: Vec::new(), inserted: block }),
        ];
        self.commit("Move scene", changes, Selection::at(Pos::new(at, 0)), false);
    }

    /// Change a scene's summary, colour, label or number.
    pub fn edit_scene(&mut self, id: Id, f: impl FnOnce(&mut SceneInfo)) {
        if !self.editable() {
            return;
        }
        let Some(i) = self.index_of(id) else { return };
        self.change_para("Scene details", i, |p| {
            let mut info = p.scene.take().unwrap_or_default();
            f(&mut info);
            p.scene = (*info != SceneInfo::default()).then_some(info);
        });
    }

    /// A new empty scene after scene `after` (None = at the end), with the cursor in its heading.
    pub fn new_scene(&mut self, after: Option<usize>) {
        if !self.editable() {
            return;
        }
        let at = after.and_then(|i| self.scenes().get(i)).map_or(self.paras().len(), |s| s.paras.end);
        let id = self.new_id();
        let p = Arc::new(Paragraph::new(id, Element::SceneHeading, "INT. "));
        self.put("New scene", at, 0, vec![p], Pos::new(at, 5), false);
    }

    /// Take a whole scene out.
    pub fn delete_scene(&mut self, i: usize) {
        if !self.editable() {
            return;
        }
        let Some(r) = self.scenes().get(i).map(|s| s.paras.clone()) else { return };
        let whole = r.len() == self.paras().len();
        let id = self.new_id();
        let new = if whole { vec![Arc::new(Paragraph::new(id, Element::Action, ""))] } else { Vec::new() };
        let c = Change::Paras(Splice { at: r.start, removed: self.paras()[r.clone()].to_vec(), inserted: new });
        self.commit("Delete scene", vec![c], Selection::at(Pos::new(r.start.saturating_sub(1), 0)), false);
    }
}
