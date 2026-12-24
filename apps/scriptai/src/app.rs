//! What is on screen, and what connects the screens.

use crate::doc::{self, Loaded};
use crate::menu::{Bar, Cmd, as_key, chosen};
use crate::system;
use eframe::egui::{self, Context, Panel, Ui, ViewportCommand};
use sa_ai::{Brain, Feature, Runner};
use sa_canvas::Canvas;
use sa_file::{Home, Recent, Unsaved};
use sa_kit::{Language, pal, tr, trf};
use sa_model::{PaperColor, Template};
use sa_session::{ExportJob, Format, SaveState, SendTo, Session};
use sa_ui_files::{ExportSheet, ImportReview, Look, Outcome, Prefs, ScriptInfo, SettingsSheet};
use sa_ui_main::{Chrome, FindBar, Scenes, ScriptMap, View};
use sa_ui_plan::{Board, Breakdown, Characters};
use sa_ui_start::{Start, Welcome};
use std::path::PathBuf;
use std::sync::mpsc::Receiver;
use std::time::{Duration, Instant};

enum Screen {
    Start,
    Loading(Receiver<Result<Loaded, String>>, String),
    Import(Box<ImportReview>),
    Script(Box<Desk>),
}

/// An open script and the state of the views on it.
struct Desk {
    s: Session,
    canvas: Canvas,
    map: ScriptMap,
    find: FindBar,
    scenes: Scenes,
    board: Board,
    breakdown: Breakdown,
    characters: Characters,
    /// Closing it untouched loses nothing: a new template, or a file that is still where it was. Never for
    /// recovered or imported work.
    fresh: bool,
    /// The view of the last frame.
    was: View,
    info: ScriptInfo,
    export: ExportSheet,
    /// The save time already noted under Recent files.
    noted: Option<i64>,
}

impl Desk {
    fn new(s: Session, zoom: f32) -> Box<Desk> {
        let mut canvas = Canvas { zoom, ..Default::default() };
        canvas.reveal();
        Box::new(Desk {
            noted: s.saved_at(),
            s,
            canvas,
            map: Default::default(),
            find: Default::default(),
            scenes: Default::default(),
            board: Default::default(),
            breakdown: Default::default(),
            characters: Default::default(),
            fresh: false,
            was: View::Script,
            info: Default::default(),
            export: Default::default(),
        })
    }

    /// Put text still in a field of the planning screens into the script.
    fn finish(&mut self) {
        self.board.finish(&mut self.s);
        self.breakdown.finish(&mut self.s);
        self.characters.finish(&mut self.s);
        self.info.finish(&mut self.s);
    }
}

pub struct App {
    home: Home,
    prefs: Prefs,
    kept: Prefs,
    menu: Bar,
    menu_malay: bool,
    /// The language the templates of the set are shown in.
    set_malay: bool,
    dark: Option<bool>,
    title: String,
    screen: Screen,
    start: Start,
    /// Small pages being read for the templates.
    peeking: Option<std::sync::mpsc::Receiver<sa_ui_start::Peeks>>,
    welcome: Welcome,
    settings: SettingsSheet,
    chrome: Chrome,
    plan_ai: sa_ui_plan::Ai,
    runner: Runner,
    unsaved: Vec<Unsaved>,
    recent: Vec<Recent>,
    problem: Option<String>,
    /// A line at the bottom for a few seconds.
    toast: Option<(String, Instant)>,
    commands: Vec<Cmd>,
    quitting: bool,
    agent: Option<crate::agent::Link>,
}

/// The app's own set, then the writer's.
fn all_templates(home: &Home, malay: bool) -> Vec<sa_file::Own> {
    let mut all = sa_session::template_set(malay);
    all.extend(sa_file::templates(home));
    all
}

impl App {
    pub fn new(cc: &eframe::CreationContext<'_>) -> App {
        let ctx = &cc.egui_ctx;
        let _ = system::WAKE.set(ctx.clone());
        ctx.options_mut(|o| o.zoom_with_keyboard = false);
        let home = Home::locate();
        let prefs: Prefs = std::fs::read(home.0.join("prefs.json"))
            .ok()
            .and_then(|b| serde_json::from_slice(&b).ok())
            .unwrap_or_default();
        sa_kit::set_language(if prefs.malay { Language::Malay } else { Language::English });
        let runner = Runner::new(home.0.join("work"));
        let agent = crate::agent::Link::open(&home.0, ctx);
        let brain = if prefs.chatgpt { Brain::ChatGpt } else { Brain::Claude };
        App {
            menu: Bar::new(ctx),
            menu_malay: prefs.malay,
            unsaved: sa_file::find_unsaved(&home),
            recent: sa_file::recents(&home),
            start: Start::with(all_templates(&home, prefs.malay)),
            set_malay: prefs.malay,
            chrome: Chrome { map: prefs.map, assistant: prefs.assistant, plan: true, ..Default::default() },
            plan_ai: sa_ui_plan::Ai::new(runner.clone(), brain),
            runner,
            home,
            kept: prefs.clone(),
            prefs,
            dark: None,
            title: String::new(),
            screen: Screen::Start,
            peeking: None,
            welcome: Welcome::default(),
            settings: SettingsSheet::default(),
            problem: None,
            toast: None,
            commands: Vec::new(),
            quitting: false,
            agent,
        }
    }

    /// The brain for the planning screens and the import. The Agent has its own choice, in its panel.
    fn brain(&self) -> Brain {
        if self.prefs.chatgpt { Brain::ChatGpt } else { Brain::Claude }
    }

    fn say(&mut self, t: impl Into<String>) {
        self.toast = Some((t.into(), Instant::now()));
    }

    // ---- opening and closing -------------------------------------------------------------------------------------

    fn show(&mut self, mut s: Session) {
        if let Err(e) = s.start_journal(&self.home) {
            log::error!("journal: {e}");
        }
        self.chrome.view = View::Script;
        self.problem = None;
        if let Some(a) = &mut self.agent {
            a.agent = Default::default();
        }
        self.screen = Screen::Script(Desk::new(s, self.prefs.zoom));
        self.note_recent();
    }

    /// Leave the open script. False when the writer pressed Cancel.
    fn leave(&mut self) -> bool {
        let Screen::Script(d) = &mut self.screen else {
            if matches!(self.screen, Screen::Import(_)) && !ask_drop_import() {
                return false;
            }
            self.screen = Screen::Start;
            return true;
        };
        d.finish();
        let _ = d.s.finish_saving();
        if d.s.is_dirty() && !d.s.is_read_only() {
            let untouched = d.fresh && d.s.path().is_none() && d.s.can_undo().is_none();
            if !untouched {
                let saved = if d.s.path().is_some() && d.s.save_state() != SaveState::ChangedOutside {
                    d.s.save() && d.s.finish_saving().is_ok()
                } else {
                    false
                };
                if !saved {
                    match ask_save(d.s.title()) {
                        Some(true) => {
                            if !self.save_as() {
                                return false;
                            }
                        }
                        Some(false) => {}
                        None => return false,
                    }
                }
            }
        }
        self.note_recent();
        if let Screen::Script(d) = std::mem::replace(&mut self.screen, Screen::Start) {
            d.s.close();
        }
        self.recent = sa_file::recents(&self.home);
        self.unsaved = sa_file::find_unsaved(&self.home);
        true
    }

    fn open(&mut self, path: PathBuf, ctx: &Context) {
        if let Screen::Script(d) = &self.screen
            && d.s.path() == Some(path.as_path())
        {
            return;
        }
        if !self.leave() {
            return;
        }
        let (tx, rx) = std::sync::mpsc::channel();
        let name = path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
        let ctx = ctx.clone();
        std::thread::spawn(move || {
            let _ = tx.send(doc::load(&path));
            ctx.request_repaint();
        });
        self.problem = None;
        self.screen = Screen::Loading(rx, name);
    }

    fn choose_file(&mut self, ctx: &Context) {
        let d = rfd::FileDialog::new().add_filter(tr("Scripts"), doc::TYPES);
        let dir = doc::folder();
        let d = if dir.exists() { d.set_directory(dir) } else { d };
        if let Some(p) = d.pick_file() {
            self.open(p, ctx);
        }
    }

    fn new_script(&mut self, t: Template) {
        let mut s = Session::from_template(t);
        let (writer, letter) = (self.prefs.writer.clone(), self.prefs.letter);
        s.prepare(|side| {
            if !matches!(t, Template::Blank) {
                side.title_page.writer = writer;
            }
            if letter {
                side.settings.paper = sa_model::Paper::Letter;
            }
        });
        self.show(s);
        self.fresh();
    }

    /// A new script from one of the writer's own templates.
    fn new_from(&mut self, t: &sa_file::Own) {
        match Session::from_file_template(&t.path, self.prefs.malay, &self.prefs.writer, self.prefs.letter) {
            Ok(s) => {
                let board = s.is_empty_script() && !(s.side().acts.is_empty() && s.side().cards.is_empty());
                self.problem = None;
                self.show(s);
                self.fresh();
                if board {
                    // a story structure: the page is empty, all there is stands on the board
                    self.chrome.view = View::Board;
                }
            }
            Err(e) => self.problem = Some(format!("{}: {e}", t.name)),
        }
    }

    /// Read what the templates in view begin with, away from the window: there may be many.
    fn peek_templates(&mut self, ctx: &Context) {
        if let Some(rx) = &self.peeking {
            match rx.try_recv() {
                Ok(p) => {
                    self.start.peeks.extend(p);
                    self.peeking = None;
                }
                Err(std::sync::mpsc::TryRecvError::Empty) => return,
                Err(_) => self.peeking = None,
            }
        }
        // a few at a time, so that the first are seen at once
        let mut paths = self.start.unread();
        paths.truncate(8);
        if paths.is_empty() {
            return;
        }
        let (tx, rx) = std::sync::mpsc::channel();
        self.peeking = Some(rx);
        let ctx = ctx.clone();
        let malay = self.prefs.malay;
        std::thread::spawn(move || {
            let read = |path: PathBuf| {
                let set = path.to_str().is_some_and(|p| p.starts_with(sa_file::TEMPLATE_SET));
                let peek = sa_session::open_template(&path, malay).ok().map(|(p, titled)| sa_ui_start::Peek {
                    // the set shows what is in it: its names are under the pages
                    titled: titled && !set,
                    lines: p.paras.iter().take(40).map(|x| (x.element, x.text.chars().take(1500).collect())).collect(),
                    acts: p.side.acts.iter().map(|a| (a.name.clone(), a.pages)).collect(),
                    cards: p.side.cards.iter().filter(|c| !c.title.is_empty()).map(|c| c.title.clone()).collect(),
                });
                (path, peek.unwrap_or_default())
            };
            let _ = tx.send(paths.into_iter().map(read).collect());
            ctx.request_repaint();
        });
    }

    /// Copy templates (or zips of them) into the writer's own, and show them.
    fn add_templates(&mut self, files: &[PathBuf]) {
        let good = |b: &[u8]| sa_fdx::read_template(b, "check").is_ok();
        let (mut n, mut why) = (0, None);
        for f in files {
            match sa_file::add_templates(&self.home, f, good) {
                Ok(k) => n += k,
                Err(e) => why = Some(trf("Not added: {}", &[&e])),
            }
        }
        self.start.templates = all_templates(&self.home, self.prefs.malay);
        // one may have replaced another with the same name
        self.start.peeks.clear();
        // what is being read now may be the one that was replaced
        self.peeking = None;
        let said = why.unwrap_or_else(|| match n {
            0 => tr("There is no Final Draft template in it.").into(),
            1 => tr("1 template added.").into(),
            _ => trf("{} templates added.", &[&n]),
        });
        self.start.say(said);
    }

    fn fresh(&mut self) {
        if let Screen::Script(d) = &mut self.screen {
            d.fresh = true;
        }
    }

    /// Ask where, then save. False when the writer pressed Cancel or it failed.
    fn save_as(&mut self) -> bool {
        let Screen::Script(d) = &mut self.screen else { return false };
        d.finish();
        let title = d.s.title().to_owned();
        let dir = d.s.path().and_then(|p| p.parent()).map_or_else(doc::folder, PathBuf::from);
        let _ = std::fs::create_dir_all(&dir);
        let picked = rfd::FileDialog::new()
            .set_directory(&dir)
            .set_file_name(format!("{}.scriptai", doc::file_name(&title)))
            .add_filter("ScriptAI", &["scriptai"])
            .save_file();
        let Some(mut path) = picked else { return false };
        if path.extension().is_none_or(|e| e != "scriptai") {
            path.as_mut_os_string().push(".scriptai");
        }
        if d.s.side().title_page.title.trim().is_empty() {
            let name = path.file_stem().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
            d.s.edit_side("Name the script", |x| x.title_page.title = name);
        }
        d.s.save_as(path);
        match d.s.finish_saving() {
            Ok(()) => {
                self.note_recent();
                true
            }
            Err(e) => {
                self.say(trf("Not saved: {}", &[&e]));
                false
            }
        }
    }

    fn note_recent(&mut self) {
        if let Screen::Script(d) = &mut self.screen
            && let Some(path) = d.s.path()
        {
            let r = Recent {
                path: path.to_owned(),
                title: d.s.title().to_owned(),
                pages: d.s.layout().pages.len() as u32,
                seconds: d.s.total_seconds(),
                time: now(),
            };
            sa_file::add_recent(&self.home, r);
        }
    }

    fn recover(&mut self, i: usize) {
        if i >= self.unsaved.len() {
            return;
        }
        let u = self.unsaved.remove(i);
        match sa_file::recover(&u) {
            Ok(o) => {
                let why = o.repaired.last().cloned();
                let path = if o.repaired.is_empty() { u.path.clone() } else { None };
                self.show(Session::from_file(o, path));
                // the work is in the new journal now
                let _ = sa_file::ignore(&self.home, &u);
                if let Some(why) = why {
                    self.say(tr(why.leak()));
                }
            }
            Err(e) => self.problem = Some(e.to_string()),
        }
    }

    fn quit(&mut self, ctx: &Context) {
        if self.leave() {
            self.quitting = true;
            ctx.send_viewport_cmd(ViewportCommand::Close);
        }
    }

    // ---- commands ------------------------------------------------------------------------------------------------

    fn command(&mut self, c: Cmd, ctx: &Context) {
        match c {
            Cmd::Settings => return self.settings.open = true,
            Cmd::Quit => return self.quit(ctx),
            Cmd::LightDark => {
                return self.prefs.look = if self.dark == Some(true) { Look::Light } else { Look::Dark };
            }
            Cmd::New => {
                self.leave();
                return;
            }
            Cmd::NewWindow => return system::new_window(None),
            Cmd::Open => return self.choose_file(ctx),
            Cmd::Cut => return ctx.send_viewport_cmd(ViewportCommand::RequestCut),
            Cmd::Copy => return ctx.send_viewport_cmd(ViewportCommand::RequestCopy),
            Cmd::Paste => return ctx.send_viewport_cmd(ViewportCommand::RequestPaste),
            Cmd::CloseScript if !matches!(self.screen, Screen::Script(_)) => {
                return ctx.send_viewport_cmd(ViewportCommand::Close);
            }
            Cmd::CloseScript => {
                self.leave();
                return;
            }
            Cmd::SaveAs => {
                self.save_as();
                return;
            }
            Cmd::Save => {
                if let Screen::Script(d) = &mut self.screen {
                    d.finish();
                    if !d.s.save() && d.s.path().is_none() {
                        self.save_as();
                    }
                }
                return;
            }
            _ => {}
        }
        let Screen::Script(d) = &mut self.screen else { return };
        d.finish();
        match c {
            Cmd::SaveVersion => d.info.name_version(),
            Cmd::ScriptInfo => d.info.open = true,
            Cmd::Export => d.export.open = true,
            Cmd::ShowFile => {
                if let Some(p) = d.s.path() {
                    system::show_in_finder(p);
                }
            }
            Cmd::Find | Cmd::Replace => {
                self.chrome.view = View::Script;
                d.find.start(&d.s, c == Cmd::Replace);
            }
            Cmd::FindNext | Cmd::FindBack => {
                if d.find.next(&mut d.s, c == Cmd::FindBack) {
                    d.canvas.reveal();
                }
            }
            Cmd::AddNote => {
                let id = d.s.add_note("", PaperColor::Yellow);
                self.chrome.view = View::Script;
                self.chrome.map = true;
                d.map.open_note(id);
            }
            Cmd::ElementMenu => d.canvas.open_element_menu(),
            Cmd::Script => {
                self.chrome.view = View::Script;
                d.canvas.reveal();
            }
            Cmd::Scenes => self.chrome.view = View::Scenes,
            Cmd::Board => self.chrome.view = View::Board,
            Cmd::Breakdown => self.chrome.view = View::Breakdown,
            Cmd::Characters => self.chrome.view = View::Characters,
            Cmd::Map => self.chrome.map = !self.chrome.map,
            Cmd::Assistant => self.chrome.assistant = !self.chrome.assistant,
            Cmd::Focus => {
                d.canvas.focus_mode = !d.canvas.focus_mode;
                self.chrome.view = View::Script;
                d.canvas.reveal();
            }
            Cmd::ZoomIn => d.canvas.zoom = (d.canvas.zoom * 1.1).min(3.0),
            Cmd::ZoomOut => d.canvas.zoom = (d.canvas.zoom / 1.1).max(0.5),
            Cmd::ZoomReset => d.canvas.zoom = 1.0,
            Cmd::Ask | Cmd::Continue | Cmd::Rewrite | Cmd::CleanUp => {
                d.canvas.focus_mode = false;
                self.chrome.assistant = true;
                compose(match c {
                    Cmd::Continue => Some(Feature::Continue),
                    Cmd::Rewrite => Some(Feature::Rewrite),
                    Cmd::CleanUp => Some(Feature::CleanUp),
                    _ => None,
                });
            }
            _ => {}
        }
    }

    // ---- the screens ---------------------------------------------------------------------------------------------

    fn draw_start(&mut self, ui: &mut Ui) {
        use sa_ui_start::Event as E;
        let ctx = ui.ctx().clone();
        if self.set_malay != self.prefs.malay {
            // the app's own set is in the language of the app
            self.set_malay = self.prefs.malay;
            self.start.templates = all_templates(&self.home, self.prefs.malay);
            self.start.peeks.clear();
            self.peeking = None;
        }
        self.peek_templates(&ctx);
        for e in self.start.show(ui, &self.unsaved, &self.recent, self.problem.as_deref()) {
            match e {
                E::New(t) => self.new_script(t),
                E::NewFrom(t) => self.new_from(&t),
                E::AddTemplates => {
                    let d = rfd::FileDialog::new().add_filter(tr("Templates"), &["fdxt", "fdx", "zip"]);
                    if let Some(files) = d.pick_files() {
                        self.add_templates(&files);
                    }
                }
                E::RemoveTemplate(p) => {
                    if let Err(e) = sa_file::remove_template(&self.home, &p) {
                        self.problem = Some(e.to_string());
                    }
                    self.start.templates = all_templates(&self.home, self.prefs.malay);
                }
                E::Choose => self.choose_file(&ctx),
                E::Open(p) => self.open(p, &ctx),
                E::PasteText(t) => {
                    let i = sa_text::import_text(&t, sa_text::SourceKind::Pasted);
                    self.screen = Screen::Import(Box::new(ImportReview::new(i)));
                }
                E::Recover(i) => self.recover(i),
                E::Ignore(i) => {
                    if i < self.unsaved.len() {
                        let u = self.unsaved.remove(i);
                        if let Err(e) = sa_file::ignore(&self.home, &u) {
                            self.problem = Some(e.to_string());
                        }
                        if let Some(p) = u.path {
                            self.open(p, &ctx);
                        }
                    }
                }
                E::Language(l) => self.prefs.malay = l == Language::Malay,
                E::ShowFolder => system::open_folder(&doc::folder()),
            }
        }
    }

    fn draw_script(&mut self, ui: &mut Ui) {
        let ctx = ui.ctx().clone();
        // room for the Mac's window buttons, which are on the toolbar
        let full = cfg!(not(target_os = "macos")) || ctx.input(|i| i.viewport().fullscreen.unwrap_or(false));
        let p = pal(ui);
        let Screen::Script(d) = &mut self.screen else { return };
        let plain = |fill| egui::Frame::new().fill(fill);
        let focus = d.canvas.focus_mode && self.chrome.view == View::Script;
        let mut around = Vec::new();
        let mut agent_shown = false;
        if !focus {
            Panel::top("toolbar").exact_size(52.0).frame(plain(p.panel)).show_separator_line(false).show(ui, |ui| {
                around.extend(sa_ui_main::toolbar(ui, &mut d.s, &mut self.chrome, !full));
            });
            Panel::bottom("status").exact_size(28.0).frame(plain(p.panel)).show_separator_line(true).show(ui, |ui| {
                let c = (self.chrome.view == View::Script).then(|| d.canvas.completion()).flatten().map(str::to_owned);
                around.extend(sa_ui_main::status_bar_in(ui, &mut d.s, self.chrome.view, c.as_deref()));
            });
            if self.chrome.view == View::Script && self.chrome.map {
                let f = plain(p.panel);
                Panel::left("map").default_size(224.0).size_range(180.0..=340.0).frame(f).resizable(true).show(
                    ui,
                    |ui| {
                        around.extend(d.map.show(ui, &mut d.s));
                    },
                );
            }
            if self.chrome.assistant && self.agent.is_some() {
                let f = plain(p.panel);
                let shown =
                    Panel::right("agent").default_size(330.0).size_range(300.0..=480.0).frame(f).resizable(true);
                let closed = shown.show(ui, |ui| {
                    sa_kit::area(ui, ui.max_rect(), sa_kit::Area::Pane);
                    let inside = egui::Frame::new().inner_margin(egui::Margin::same(14));
                    inside.show(ui, |ui| adzim_agent::docked(ui, "ScriptAI")).inner
                });
                self.chrome.assistant = !closed.inner;
                agent_shown = true;
            }
        }
        if !agent_shown {
            adzim_agent::undocked(ui.ctx());
        }
        if d.was != self.chrome.view {
            d.finish();
            d.was = self.chrome.view;
        }
        let mut planned = Vec::new();
        let mut asked = None;
        egui::CentralPanel::default().frame(plain(p.desk)).show(ui, |ui| {
            sa_kit::area(ui, ui.max_rect(), sa_kit::Area::Desk);
            match self.chrome.view {
                View::Scenes => around.extend(d.scenes.show(ui, &mut d.s)),
                View::Board => planned = d.board.show(ui, &mut d.s, &mut self.plan_ai),
                View::Breakdown => planned = d.breakdown.show(ui, &mut d.s, &mut self.plan_ai),
                View::Characters => planned = d.characters.show(ui, &mut d.s, &mut self.plan_ai),
                View::Script => {
                    if d.find.open {
                        Panel::top("find")
                            .frame(plain(p.panel))
                            .show(ui, |ui| around.extend(d.find.show(ui, &mut d.s)));
                    }
                    for e in d.canvas.show(ui, &mut d.s) {
                        match e {
                            sa_canvas::Event::Ask(f) => asked = Some(f),
                            sa_canvas::Event::OpenNote(id) => {
                                self.chrome.map = true;
                                d.map.open_note(id);
                            }
                        }
                    }
                }
            }
        });
        if let Some(f) = asked {
            self.chrome.assistant = true;
            compose(Some(f));
        }

        let (mut copy, mut sent, mut wrote) = (None, None, None);
        let mut trouble = None;
        for e in planned {
            use sa_ui_plan::Event as E;
            match e {
                E::Reveal => around.push(sa_ui_main::Event::Reveal),
                E::PickPicture => {
                    let pick = rfd::FileDialog::new().add_filter(tr("Pictures"), &["png", "jpg", "jpeg"]).pick_file();
                    if let Some(p) = pick {
                        let name = p.file_name().unwrap_or_default().to_string_lossy();
                        let done = std::fs::read(&p).map_err(|e| e.to_string());
                        trouble = done.and_then(|b| d.board.add_picture(&mut d.s, &name, b)).err();
                    }
                }
                E::SendToGridAi => {
                    d.finish();
                    let to = doc::free(d.s.export_path(Format::Xlsx));
                    match d.s.export(&ExportJob::new(Format::Xlsx), &to, false) {
                        Ok(()) => sent = Some((SendTo::GridAi, to)),
                        Err(e) => trouble = Some(trf("The file was not made. {}", &[&e])),
                    }
                }
            }
        }
        for e in d.info.show(&ctx, &mut d.s).into_iter().chain(d.export.show(&ctx, &mut d.s)) {
            use sa_ui_files::Event as E;
            match e {
                E::Reveal => around.push(sa_ui_main::Event::Reveal),
                E::OpenCopy(id) => copy = Some(id),
                E::PickFolder => {
                    if let Some(dir) = rfd::FileDialog::new().pick_folder() {
                        d.export.set_folder(dir);
                    }
                }
                E::Written(p) => wrote = Some(p),
                E::SendTo(app, p) => sent = Some((app, p)),
            }
        }
        for e in around {
            use sa_ui_main::Event as E;
            match e {
                E::Reveal => {
                    self.chrome.view = View::Script;
                    if let Screen::Script(d) = &mut self.screen {
                        d.canvas.reveal();
                    }
                }
                E::ScriptInfo => self.command(Cmd::ScriptInfo, &ctx),
                E::Export => self.command(Cmd::Export, &ctx),
                E::Find => self.command(Cmd::Find, &ctx),
                E::Save => self.command(Cmd::Save, &ctx),
                E::SaveAs => self.command(Cmd::SaveAs, &ctx),
                E::SaveOver => {
                    if let Screen::Script(d) = &mut self.screen
                        && let Some(p) = d.s.path().map(PathBuf::from)
                    {
                        d.s.save_as(p);
                    }
                }
            }
        }
        if let Some(t) = trouble {
            self.say(t);
        }
        if let Some(p) = wrote {
            system::show_in_finder(&p);
            self.say(trf("Saved {}", &[&p.file_name().unwrap_or_default().to_string_lossy()]));
        }
        if let Some((app, p)) = sent {
            self.send_to(app, &p);
        }
        if let Some(id) = copy {
            self.open_copy(id);
        }
    }

    fn send_to(&mut self, app: SendTo, file: &std::path::Path) {
        // PremiereAI takes the script through its Script panel; opening a .txt would load it as media
        let direct = matches!(app, SendTo::GridAi | SendTo::WordAi);
        if !system::open_app(app.name(), direct.then_some(file)) {
            system::show_in_finder(file);
            self.say(trf("{} is not on this Mac. The file is shown in Finder.", &[&app.name()]));
        } else if app == SendTo::PremiereAi {
            self.say(tr("In PremiereAI, press Import in the Script panel."));
        }
    }

    /// An old version as a file of its own, in a window of its own.
    fn open_copy(&mut self, id: u64) {
        let Screen::Script(d) = &self.screen else { return };
        let (Some(p), Some(v)) = (d.s.version_copy(id), d.s.versions().iter().find(|v| v.id == id)) else { return };
        let dir = d.s.path().and_then(|p| p.parent()).map_or_else(doc::folder, PathBuf::from);
        let _ = std::fs::create_dir_all(&dir);
        let name = doc::file_name(&format!("{} ({})", d.s.title(), v.name));
        let path = doc::free(dir.join(format!("{name}.scriptai")));
        match sa_file::save(&path, &sa_file::Bundle::new(p)) {
            Ok(_) => system::new_window(Some(&path)),
            Err(e) => self.say(trf("Not saved: {}", &[&e])),
        }
    }

    fn draw_toast(&mut self, ctx: &Context) {
        let Some((t, at)) = &self.toast else { return };
        let left = Duration::from_secs(6).saturating_sub(at.elapsed());
        if left.is_zero() {
            self.toast = None;
            return;
        }
        ctx.request_repaint_after(left);
        egui::Area::new(egui::Id::unique("toast"))
            .anchor(egui::Align2::CENTER_BOTTOM, [0.0, -44.0])
            .order(egui::Order::Foreground)
            .interactable(false)
            .show(ctx, |ui| {
                let p = pal(ui);
                sa_kit::menu_frame(&p).inner_margin(egui::Margin::symmetric(14, 8)).show(ui, |ui| sa_kit::text(ui, t));
            });
    }

    /// Language, look and what is open, kept between runs.
    fn keep_prefs(&mut self, ctx: &Context) {
        let mut look_changed = false;
        if let Screen::Script(d) = &self.screen {
            self.prefs.zoom = d.canvas.zoom;
            self.prefs.map = self.chrome.map;
            self.prefs.assistant = self.chrome.assistant;
        }
        self.plan_ai.brain = self.brain();
        if self.prefs != self.kept {
            look_changed = (self.prefs.look, self.prefs.ambience) != (self.kept.look, self.kept.ambience);
            sa_kit::set_language(if self.prefs.malay { Language::Malay } else { Language::English });
            self.kept = self.prefs.clone();
            let _ = std::fs::create_dir_all(&self.home.0);
            if let Ok(b) = serde_json::to_vec_pretty(&self.prefs) {
                let _ = std::fs::write(self.home.0.join("prefs.json"), b);
            }
        }
        if self.menu_malay != self.prefs.malay {
            self.menu_malay = self.prefs.malay;
            self.menu = Bar::new(ctx);
        }
        let dark = match self.prefs.look {
            Look::Light => false,
            Look::Dark => true,
            Look::Mac => ctx.system_theme() == Some(egui::Theme::Dark),
        };
        if self.dark != Some(dark) || look_changed {
            self.dark = Some(dark);
            sa_kit::set_glass(Some(self.prefs.ambience));
            sa_kit::setup(ctx, dark);
            let t = match self.prefs.look {
                Look::Mac => egui::SystemTheme::SystemDefault,
                Look::Light => egui::SystemTheme::Light,
                Look::Dark => egui::SystemTheme::Dark,
            };
            ctx.send_viewport_cmd(ViewportCommand::SetTheme(t));
        }
    }
}

impl eframe::App for App {
    fn raw_input_hook(&mut self, _ctx: &Context, raw: &mut egui::RawInput) {
        // files dropped on the Agent are for it
        adzim_agent::take_escape(raw);
        adzim_agent::take_drop(raw);
        #[cfg(not(target_os = "macos"))]
        self.menu.take_keys(raw);
        for c in chosen() {
            match as_key(c) {
                Some(e) => {
                    let Some(m) = (if let egui::Event::Key { modifiers, .. } = &e { Some(*modifiers) } else { None })
                    else {
                        continue;
                    };
                    raw.events.extend([
                        egui::Event::ModifiersChanged(m),
                        e,
                        egui::Event::ModifiersChanged(egui::Modifiers::NONE),
                    ]);
                }
                None => self.commands.push(c),
            }
        }
    }

    fn logic(&mut self, ctx: &Context, frame: &mut eframe::Frame) {
        self.keep_prefs(ctx);
        #[cfg(target_os = "macos")]
        frame.set_traffic_lights_position(ctx, egui::Rangef::new(0.0, 52.0), 20.0);
        #[cfg(not(target_os = "macos"))]
        let _ = frame;
        if ctx.input(|i| i.viewport().close_requested()) && !self.quitting {
            ctx.send_viewport_cmd(ViewportCommand::CancelClose);
            self.commands.push(Cmd::Quit);
        }
        for c in std::mem::take(&mut self.commands) {
            self.command(c, ctx);
        }
        let mut files: Vec<PathBuf> = system::OPEN.lock().map(|mut o| std::mem::take(&mut *o)).unwrap_or_default();
        files.extend(ctx.input(|i| i.raw.dropped_files.iter().map(|f| f.path().to_owned()).collect::<Vec<_>>()));
        if matches!(self.screen, Screen::Script(_)) && self.chrome.view == View::Board {
            // the Board takes these itself
            files.retain(|f| !sa_ui_plan::is_picture(&f.to_string_lossy()));
        }
        if matches!(self.screen, Screen::Start) {
            let own: Vec<PathBuf>;
            (own, files) = files.into_iter().partition(|f| {
                f.extension().is_some_and(|e| e.eq_ignore_ascii_case("fdxt") || e.eq_ignore_ascii_case("zip"))
            });
            if !own.is_empty() {
                self.add_templates(&own);
            }
        }
        if !files.is_empty() {
            let first = files.remove(0);
            files.iter().for_each(|f| system::new_window(Some(f)));
            self.open(first, ctx);
        }
        if let Screen::Loading(rx, _) = &self.screen
            && let Ok(r) = rx.try_recv()
        {
            match r {
                Ok(Loaded::Script { session, repaired }) => {
                    self.show(*session);
                    self.fresh();
                    if let Some(first) = repaired.first() {
                        self.say(trf("The file was damaged and opens as a copy. {}", &[first]));
                    }
                }
                Ok(Loaded::Import(i)) => self.screen = Screen::Import(Box::new(ImportReview::new(i))),
                Err(e) => {
                    self.problem = Some(e);
                    self.screen = Screen::Start;
                }
            }
        }
        if let Some(a) = &mut self.agent {
            if a.waiting()
                && let Screen::Script(d) = &mut self.screen
            {
                d.finish();
            }
            a.tick(match &mut self.screen {
                Screen::Script(d) => Some(&mut d.s),
                _ => None,
            });
        }
        let mut title = "ScriptAI".to_owned();
        let mut saved = false;
        if let Screen::Script(d) = &mut self.screen {
            d.s.tick();
            self.plan_ai.tick(&mut d.s, ctx);
            if d.s.is_dirty() || d.s.save_state() == SaveState::Saving {
                ctx.request_repaint_after(Duration::from_secs(1));
            }
            title = d.s.title().to_owned();
            saved = d.noted != d.s.saved_at();
            d.noted = d.s.saved_at();
        }
        if saved {
            self.note_recent();
        }
        self.menu.has_script(matches!(self.screen, Screen::Script(_)));
        if title != self.title {
            ctx.send_viewport_cmd(ViewportCommand::Title(title.clone()));
            self.title = title;
        }
    }

    fn ui(&mut self, ui: &mut Ui, _: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        // under everything: the thin gaps between panels show it
        sa_kit::area(ui, ctx.content_rect(), sa_kit::Area::Desk);
        // room for the Mac's window buttons, which are on the toolbar
        let full = cfg!(not(target_os = "macos")) || ctx.input(|i| i.viewport().fullscreen.unwrap_or(false));
        #[cfg(not(target_os = "macos"))]
        if !ctx.input(|i| i.viewport().fullscreen.unwrap_or(false)) {
            let f = egui::Frame::new();
            Panel::top("menus").exact_size(28.0).frame(f).show_separator_line(false).show(ui, |ui| self.menu.show(ui));
        }
        let brain = self.brain();
        match &mut self.screen {
            Screen::Start => self.draw_start(ui),
            Screen::Loading(_, name) => {
                let t = trf("Opening {}…", &[name]);
                ui.centered_and_justified(|ui| ui.label(t));
            }
            Screen::Import(r) => match r.show(ui, &self.runner, brain, !full) {
                Some(Outcome::Cancel) => self.screen = Screen::Start,
                Some(Outcome::Open(i)) => self.show(Session::from_import(i)),
                None => {}
            },
            Screen::Script(_) => self.draw_script(ui),
        }
        // also when it is closed: it then forgets what it found, to look again the next time
        self.settings.show(&ctx, &mut self.prefs, &self.runner);
        self.draw_toast(&ctx);
        if matches!(self.screen, Screen::Start) {
            self.welcome.show(ui, self.start.rest);
            self.start.arrived = self.welcome.over();
        } else {
            // a file opened at once: no waiting
            self.welcome.end();
        }
        if !matches!(self.screen, Screen::Script(_)) {
            adzim_agent::undocked(ui.ctx());
        }
    }
}

/// A request in the Agent's chat box, ready to send.
fn compose(f: Option<Feature>) {
    let words = match f {
        Some(Feature::Continue) => tr("Continue the script from my cursor."),
        Some(Feature::Rewrite) => tr("Rewrite the lines I selected."),
        Some(Feature::CleanUp) => tr("Put each line I selected in the right Element. Keep the words."),
        _ => "",
    };
    adzim_agent::compose("ScriptAI", words);
}

fn now() -> i64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs() as i64)
}

/// The lines of an import the writer has been checking are kept nowhere yet.
fn ask_drop_import() -> bool {
    use rfd::{MessageButtons, MessageDialogResult as R};
    let (yes, stay) = (tr("Close"), tr("Cancel"));
    let r = rfd::MessageDialog::new()
        .set_title(tr("Close this import?"))
        .set_description(tr("What you changed in its lines is lost. The old file stays as it is."))
        .set_buttons(MessageButtons::OkCancelCustom(yes.into(), stay.into()))
        .show();
    matches!(r, R::Ok) || matches!(r, R::Custom(c) if c == yes)
}

/// The Mac's own question. Some(true) = save, Some(false) = don't, None = stay.
fn ask_save(title: &str) -> Option<bool> {
    use rfd::{MessageButtons, MessageDialogResult as R};
    let (yes, no, stay) = (tr("Save…"), tr("Don’t Save"), tr("Cancel"));
    let r = rfd::MessageDialog::new()
        .set_title(trf("Save “{}”?", &[&title]))
        .set_description(tr("If you don’t save, your changes are lost."))
        .set_buttons(MessageButtons::YesNoCancelCustom(yes.into(), no.into(), stay.into()))
        .show();
    match r {
        R::Yes => Some(true),
        R::No => Some(false),
        R::Custom(c) if c == yes => Some(true),
        R::Custom(c) if c == no => Some(false),
        _ => None,
    }
}
