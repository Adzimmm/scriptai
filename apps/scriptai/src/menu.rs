//! The menu bar.

use eframe::egui::{self, Event, Key, Modifiers};
use muda::accelerator::Accelerator;
use muda::{Menu, MenuEvent, MenuItem, PredefinedMenuItem, Submenu};
use sa_kit::tr;
use std::sync::Mutex;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Cmd {
    // app
    Settings,
    Quit,
    // file
    New,
    NewWindow,
    Open,
    Save,
    SaveAs,
    SaveVersion,
    ScriptInfo,
    Export,
    ShowFile,
    CloseScript,
    // edit
    Undo,
    Redo,
    Cut,
    Copy,
    Paste,
    SelectAll,
    Find,
    Replace,
    FindNext,
    FindBack,
    AddNote,
    // format
    Element(u8),
    ElementMenu,
    Bold,
    Italic,
    Underline,
    // view
    Script,
    Scenes,
    Board,
    Breakdown,
    Characters,
    Map,
    Assistant,
    Focus,
    ZoomIn,
    ZoomOut,
    ZoomReset,
    // assistant
    Ask,
    Continue,
    Rewrite,
    CleanUp,
    AskScript,
    NextSuggestion,
}

static CHOSEN: Mutex<Vec<Cmd>> = Mutex::new(Vec::new());

pub fn chosen() -> Vec<Cmd> {
    CHOSEN.lock().map(|mut c| std::mem::take(&mut *c)).unwrap_or_default()
}

/// The key the menu took away from the window, to give to whatever has the keyboard (the page or a text field).
pub fn as_key(c: Cmd) -> Option<Event> {
    let key = |key, modifiers| Event::Key { key, physical_key: None, pressed: true, repeat: false, modifiers };
    let cmd = Modifiers { mac_cmd: true, command: true, ..Modifiers::NONE };
    Some(match c {
        Cmd::Undo => key(Key::Z, cmd),
        Cmd::Redo => key(Key::Z, cmd | Modifiers::SHIFT),
        Cmd::SelectAll => key(Key::A, cmd),
        Cmd::Bold => key(Key::B, cmd),
        Cmd::Italic => key(Key::I, cmd),
        Cmd::Underline => key(Key::U, cmd),
        Cmd::Element(n) => {
            let k = [Key::Num1, Key::Num2, Key::Num3, Key::Num4, Key::Num5, Key::Num6, Key::Num7, Key::Num8];
            key(*k.get(usize::from(n))?, cmd)
        }
        _ => return None,
    })
}

pub struct Bar {
    menu: Menu,
    items: Vec<(MenuItem, Cmd)>,
}

impl Bar {
    pub fn new(ctx: &egui::Context) -> Bar {
        let mut b = Bar { menu: Menu::new(), items: Vec::new() };
        b.fill();
        b.menu.init_for_nsapp();
        let map: Vec<_> = b.items.iter().map(|(i, c)| (i.id().clone(), *c)).collect();
        let ctx = ctx.clone();
        MenuEvent::set_event_handler(Some(move |e: MenuEvent| {
            if let Some((_, c)) = map.iter().find(|(i, _)| *i == e.id) {
                if let Ok(mut q) = CHOSEN.lock() {
                    q.push(*c);
                }
                ctx.request_repaint();
            }
        }));
        b
    }

    /// Grey out what needs a script.
    pub fn has_script(&self, yes: bool) {
        for (i, c) in &self.items {
            let always = matches!(
                c,
                Cmd::Settings
                    | Cmd::Quit
                    | Cmd::New
                    | Cmd::NewWindow
                    | Cmd::Open
                    | Cmd::Cut
                    | Cmd::Copy
                    | Cmd::Paste
                    | Cmd::SelectAll
                    | Cmd::Undo
                    | Cmd::Redo
            );
            if i.is_enabled() != (yes || always) {
                i.set_enabled(yes || always);
            }
        }
    }

    fn sub(&mut self, title: &str, items: &[Option<(&'static str, &str, Cmd)>]) -> Submenu {
        let m = Submenu::new(title, true);
        for i in items {
            match i {
                Some((text, keys, c)) => {
                    let a: Option<Accelerator> = keys.parse().ok();
                    let it = MenuItem::new(tr(text), true, a);
                    let _ = m.append(&it);
                    self.items.push((it, *c));
                }
                None => {
                    let _ = m.append(&PredefinedMenuItem::separator());
                }
            }
        }
        let _ = self.menu.append(&m);
        m
    }

    fn fill(&mut self) {
        let app = Submenu::new("ScriptAI", true);
        let settings = MenuItem::new(tr("Settings…"), true, "Cmd+,".parse().ok());
        let quit = MenuItem::new(tr("Quit ScriptAI"), true, "Cmd+Q".parse().ok());
        let about = muda::AboutMetadata {
            name: Some("ScriptAI".into()),
            version: Some(env!("CARGO_PKG_VERSION").into()),
            ..Default::default()
        };
        let _ = app.append_items(&[
            &PredefinedMenuItem::about(Some(tr("About ScriptAI")), Some(about)),
            &PredefinedMenuItem::separator(),
            &settings,
            &PredefinedMenuItem::separator(),
            &PredefinedMenuItem::hide(Some(tr("Hide ScriptAI"))),
            &PredefinedMenuItem::hide_others(Some(tr("Hide Others"))),
            &PredefinedMenuItem::show_all(Some(tr("Show All"))),
            &PredefinedMenuItem::separator(),
            &quit,
        ]);
        let _ = self.menu.append(&app);
        self.items.push((settings, Cmd::Settings));
        self.items.push((quit, Cmd::Quit));
        self.sub(
            tr("File"),
            &[
                Some(("New…", "Cmd+N", Cmd::New)),
                Some(("New Window", "Cmd+Alt+N", Cmd::NewWindow)),
                Some(("Open…", "Cmd+O", Cmd::Open)),
                None,
                Some(("Save", "Cmd+S", Cmd::Save)),
                Some(("Save As…", "Cmd+Alt+S", Cmd::SaveAs)),
                Some(("Save Version…", "Cmd+Shift+S", Cmd::SaveVersion)),
                Some(("Show in Finder", "", Cmd::ShowFile)),
                None,
                Some(("Script Info…", "Cmd+Shift+I", Cmd::ScriptInfo)),
                Some(("Export…", "Cmd+E", Cmd::Export)),
                None,
                Some(("Close Script", "Cmd+W", Cmd::CloseScript)),
            ],
        );
        self.sub(
            tr("Edit"),
            &[
                Some(("Undo", "Cmd+Z", Cmd::Undo)),
                Some(("Redo", "Cmd+Shift+Z", Cmd::Redo)),
                None,
                Some(("Cut", "Cmd+X", Cmd::Cut)),
                Some(("Copy", "Cmd+C", Cmd::Copy)),
                Some(("Paste", "Cmd+V", Cmd::Paste)),
                Some(("Select All", "Cmd+A", Cmd::SelectAll)),
                None,
                Some(("Find…", "Cmd+F", Cmd::Find)),
                Some(("Find and Replace…", "Cmd+Alt+F", Cmd::Replace)),
                Some(("Find Next", "Cmd+G", Cmd::FindNext)),
                Some(("Find Previous", "Cmd+Shift+G", Cmd::FindBack)),
                None,
                Some(("Add Note", "Cmd+Shift+N", Cmd::AddNote)),
            ],
        );
        let mut e: Vec<_> = vec![
            Some(("Scene Heading", "Cmd+1", Cmd::Element(0))),
            Some(("Action", "Cmd+2", Cmd::Element(1))),
            Some(("Character", "Cmd+3", Cmd::Element(2))),
            Some(("Parenthetical", "Cmd+4", Cmd::Element(3))),
            Some(("Dialogue", "Cmd+5", Cmd::Element(4))),
            Some(("Transition", "Cmd+6", Cmd::Element(5))),
            Some(("Shot", "Cmd+7", Cmd::Element(6))),
            Some(("On-Screen Text", "Cmd+8", Cmd::Element(7))),
        ];
        e.extend([
            Some(("Element Menu", "", Cmd::ElementMenu)),
            None,
            Some(("Bold", "Cmd+B", Cmd::Bold)),
            Some(("Italic", "Cmd+I", Cmd::Italic)),
            Some(("Underline", "Cmd+U", Cmd::Underline)),
        ]);
        self.sub(tr("Format"), &e);
        let view = self.sub(
            tr("View"),
            &[
                Some(("Script", "Ctrl+1", Cmd::Script)),
                Some(("Scenes", "Ctrl+2", Cmd::Scenes)),
                Some(("Board", "Ctrl+3", Cmd::Board)),
                Some(("Breakdown", "Ctrl+4", Cmd::Breakdown)),
                Some(("Characters", "Ctrl+5", Cmd::Characters)),
                None,
                Some(("Script Map", "Cmd+\\", Cmd::Map)),
                Some(("Assistant", "Cmd+Alt+\\", Cmd::Assistant)),
                Some(("Focus Mode", "Cmd+Shift+F", Cmd::Focus)),
                None,
                Some(("Zoom In", "Cmd+=", Cmd::ZoomIn)),
                Some(("Zoom Out", "Cmd+-", Cmd::ZoomOut)),
                Some(("Actual Size", "Cmd+0", Cmd::ZoomReset)),
                None,
            ],
        );
        let _ = view.append(&PredefinedMenuItem::fullscreen(Some(tr("Full Screen"))));
        self.sub(
            tr("Assistant"),
            &[
                Some(("Message the Assistant", "Cmd+K", Cmd::Ask)),
                None,
                Some(("Continue", "", Cmd::Continue)),
                Some(("Rewrite", "", Cmd::Rewrite)),
                Some(("Clean Up Text", "", Cmd::CleanUp)),
                Some(("Ask the Script", "", Cmd::AskScript)),
                None,
                Some(("Next Suggestion", "Cmd+Alt+Down", Cmd::NextSuggestion)),
            ],
        );
        let w = Submenu::new(tr("Window"), true);
        let _ = w.append_items(&[
            &PredefinedMenuItem::minimize(Some(tr("Minimize"))),
            &PredefinedMenuItem::maximize(Some(tr("Zoom"))),
        ]);
        let _ = self.menu.append(&w);
        w.set_as_windows_menu_for_nsapp();
    }
}
