//! The four ways to start.

use crate::Session;
use crate::files::new_uid;
use sa_model::{Element, Project, Settings, Side, Template, TitlePage};
use std::sync::Arc;

impl Session {
    pub fn from_template(t: Template) -> Session {
        let mut p = Project::blank(new_uid());
        let mut side = Side { settings: Settings { template: t, ..Default::default() }, ..Default::default() };
        let today = Session::today();
        match t {
            Template::Film => {
                side.title_page = TitlePage { draft: "Draft 1".into(), date: today, ..Default::default() };
                let h = p.para(Element::SceneHeading, "INT. ");
                p.paras = vec![h];
            }
            Template::Episode => {
                side.title_page =
                    TitlePage { draft: "Draft 1".into(), date: today, episode: "1".into(), ..Default::default() };
                let h = p.para(Element::SceneHeading, "INT. ");
                p.paras = vec![h];
            }
            Template::Social => {
                side.settings.time_limit = Some(30);
                side.settings.scene_numbers = false;
                p.paras = vec![
                    p.para(Element::OnScreenText, ""),
                    p.para(Element::Character, "VO"),
                    p.para(Element::Dialogue, ""),
                ];
            }
            Template::Blank => {}
        }
        p.side = Arc::new(side);
        let end = p.paras[0].text.len();
        let mut s = Session::new(p);
        s.place_cursor(sa_model::Pos::new(0, end), false);
        s
    }

    /// The date as a title page has it.
    pub fn today() -> String {
        chrono::Local::now().format("%-d %B %Y").to_string()
    }

    /// Nothing is written on the pages yet.
    pub fn is_empty_script(&self) -> bool {
        self.project.paras.iter().all(|p| p.text.trim().is_empty())
    }

    /// Set up a script nobody has typed in yet (the writer's name, paper): not an Undo step.
    pub fn prepare(&mut self, f: impl FnOnce(&mut Side)) {
        f(Arc::make_mut(&mut self.project.side));
    }

    /// The import screen's result, as a script of its own.
    pub fn from_import(i: sa_text::Import) -> Session {
        // it is in no file yet, so closing it must ask
        Session::from_project(i.into_project(&new_uid()))
    }

    /// A project from another file format (FDX, Fountain) with no `.scriptai` file yet.
    pub fn from_project(p: Project) -> Session {
        let mut s = Session::new(p);
        s.saved_revision = 0;
        s
    }

    pub fn new_uid() -> String {
        new_uid()
    }
}
