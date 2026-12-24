//! The menu bar: the system's own on a Mac, drawn at the top of the window elsewhere.

use eframe::egui::{self, Event, Key, Modifiers};
use sa_kit::tr;
use std::sync::Mutex;

#[cfg(target_os = "macos")]
pub use on_mac::Bar;
#[cfg(not(target_os = "macos"))]
pub use on_pc::Bar;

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
    LightDark,
    Glass,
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
    let mac = cfg!(target_os = "macos");
    let cmd = Modifiers { mac_cmd: mac, ctrl: !mac, command: true, ..Modifiers::NONE };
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

type Item = Option<(&'static str, &'static str, Cmd)>;

fn always(c: Cmd) -> bool {
    use Cmd::*;
    matches!(
        c,
        LightDark | Glass | Settings | Quit | New | NewWindow | Open | Cut | Copy | Paste | SelectAll | Undo | Redo
    )
}

const FILE: &[Item] = &[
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
];
const EDIT: &[Item] = &[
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
];
const FORMAT: &[Item] = &[
    Some(("Scene Heading", "Cmd+1", Cmd::Element(0))),
    Some(("Action", "Cmd+2", Cmd::Element(1))),
    Some(("Character", "Cmd+3", Cmd::Element(2))),
    Some(("Parenthetical", "Cmd+4", Cmd::Element(3))),
    Some(("Dialogue", "Cmd+5", Cmd::Element(4))),
    Some(("Transition", "Cmd+6", Cmd::Element(5))),
    Some(("Shot", "Cmd+7", Cmd::Element(6))),
    Some(("On-Screen Text", "Cmd+8", Cmd::Element(7))),
    Some(("Element Menu", "", Cmd::ElementMenu)),
    None,
    Some(("Bold", "Cmd+B", Cmd::Bold)),
    Some(("Italic", "Cmd+I", Cmd::Italic)),
    Some(("Underline", "Cmd+U", Cmd::Underline)),
];
const VIEW: &[Item] = &[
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
    Some(("Light or Dark", "Cmd+Shift+L", Cmd::LightDark)),
    Some(("Liquid Glass", "", Cmd::Glass)),
];
const ASSISTANT: &[Item] = &[
    Some(("Message the Assistant", "Cmd+K", Cmd::Ask)),
    None,
    Some(("Continue", "", Cmd::Continue)),
    Some(("Rewrite", "", Cmd::Rewrite)),
    Some(("Clean Up Text", "", Cmd::CleanUp)),
    Some(("Ask the Script", "", Cmd::AskScript)),
    None,
    Some(("Next Suggestion", "Cmd+Alt+Down", Cmd::NextSuggestion)),
    None,
    Some(("Log In or Log Out…", "", Cmd::Settings)),
];

#[cfg(target_os = "macos")]
mod on_mac {
    use super::*;
    use muda::accelerator::Accelerator;
    use muda::{Menu, MenuEvent, MenuItem, PredefinedMenuItem, Submenu};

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
                let always = always(*c);
                if i.is_enabled() != (yes || always) {
                    i.set_enabled(yes || always);
                }
            }
        }

        fn sub(&mut self, title: &str, items: &[Item]) -> Submenu {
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
            self.sub(tr("File"), FILE);
            self.sub(tr("Edit"), EDIT);
            self.sub(tr("Format"), FORMAT);
            let view = self.sub(tr("View"), VIEW);
            let _ = view.append_items(&[
                &PredefinedMenuItem::separator(),
                &PredefinedMenuItem::fullscreen(Some(tr("Full Screen"))),
            ]);
            self.sub(tr("Assistant"), ASSISTANT);
            let w = Submenu::new(tr("Window"), true);
            let _ = w.append_items(&[
                &PredefinedMenuItem::minimize(Some(tr("Minimize"))),
                &PredefinedMenuItem::maximize(Some(tr("Zoom"))),
            ]);
            let _ = self.menu.append(&w);
            w.set_as_windows_menu_for_nsapp();
        }
    }
}

#[cfg(not(target_os = "macos"))]
mod on_pc {
    use super::*;
    use egui::{Id, Popup, Rect, Sense, ViewportCommand, vec2};
    use sa_kit::{Face, font, pal};

    const APP: &[Item] =
        &[Some(("Settings…", "Cmd+,", Cmd::Settings)), None, Some(("Quit ScriptAI", "Cmd+Q", Cmd::Quit))];
    const MENUS: [(&str, &[Item]); 6] = [
        ("ScriptAI", APP),
        ("File", FILE),
        ("Edit", EDIT),
        ("Format", FORMAT),
        ("View", VIEW),
        ("Assistant", ASSISTANT),
    ];

    /// "Cmd+Shift+S" as keys here. The Mac's Ctrl+1 to 5 are Alt+1 to 5, as Ctrl+1 is taken.
    fn keys(k: &str) -> Option<(Key, bool, bool, bool)> {
        let (mut ctrl, mut alt, mut shift) = (false, false, false);
        let mut parts = k.split('+').peekable();
        while let Some(p) = parts.next() {
            match p {
                _ if parts.peek().is_none() => return Some((Key::from_name(p)?, ctrl, alt, shift)),
                "Cmd" => ctrl = true,
                "Alt" | "Ctrl" => alt = true,
                "Shift" => shift = true,
                _ => return None,
            }
        }
        None
    }

    fn label(k: &str) -> String {
        k.replace("Ctrl+", "Alt+").replace("Cmd+Alt+", "Ctrl+Alt+").replace("Cmd+", "Ctrl+").replace("Down", "↓")
    }

    pub struct Bar {
        has_script: bool,
        /// Had the keyboard before a menu was opened.
        before: Option<Id>,
    }

    impl Bar {
        pub fn new(_: &egui::Context) -> Bar {
            Bar { has_script: false, before: None }
        }

        pub fn has_script(&mut self, yes: bool) {
            self.has_script = yes;
        }

        /// The shortcuts of the menus, taken out of what the window is given.
        pub fn take_keys(&self, raw: &mut egui::RawInput) {
            let mut taken = false;
            raw.events.retain_mut(|e| {
                let Event::Key { key, pressed: true, modifiers: m, .. } = e else { return true };
                if *key == Key::Y && m.command && !m.alt && !m.shift {
                    (*key, m.shift) = (Key::Z, true);
                    return true;
                }
                let now = (*key, m.command, m.alt, m.shift);
                let all = MENUS.iter().flat_map(|(_, l)| l.iter()).flatten();
                let Some(&(_, _, c)) = all.into_iter().find(|i| keys(i.1) == Some(now)) else { return true };
                // these belong to whatever has the keyboard
                if as_key(c).is_some() || matches!(c, Cmd::Cut | Cmd::Copy | Cmd::Paste) {
                    return true;
                }
                if (self.has_script || always(c))
                    && let Ok(mut q) = CHOSEN.lock()
                {
                    q.push(c);
                }
                taken = true;
                false
            });
            if taken {
                raw.events.retain(|e| !matches!(e, Event::Text(_)));
            }
        }

        pub fn show(&mut self, ui: &mut egui::Ui) {
            let p = pal(ui);
            let rect = ui.max_rect();
            sa_kit::area(ui, rect, sa_kit::Area::Panel);
            let open = MENUS.iter().any(|(n, _)| Popup::is_id_open(ui.ctx(), pop(n)));
            if !open && let Some(f) = ui.memory(|m| m.focused()) {
                self.before = Some(f);
            }
            let mut x = rect.left() + 6.0;
            for (name, items) in MENUS {
                let title = if name == "ScriptAI" { name } else { tr(name) };
                let g = sa_kit::line(ui, title, font(Face::Regular, 12.5), p.ink, f32::INFINITY);
                let place =
                    Rect::from_min_size(egui::pos2(x, rect.top() + 2.0), vec2(g.size().x + 16.0, rect.height() - 4.0));
                x = place.right();
                let r = ui.interact(place, Id::unique(("menu-title", name)), Sense::click());
                r.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, title));
                let mine = Popup::is_id_open(ui.ctx(), pop(name));
                if mine || r.hovered() {
                    ui.painter().rect_filled(place, 5.0, if mine { p.chosen } else { p.hover });
                }
                ui.painter().galley(place.center() - g.size() / 2.0, g, p.ink);
                if r.clicked() {
                    Popup::toggle_id(ui.ctx(), pop(name));
                } else if open && !mine && r.hovered() {
                    Popup::open_id(ui.ctx(), pop(name));
                }
                let chosen = Popup::from_response(&r)
                    .id(pop(name))
                    .open_memory(None)
                    .gap(2.0)
                    .frame(sa_kit::menu_frame(&p))
                    .width(270.0)
                    .show(|ui| self.items(ui, name, items));
                if let Some(c) = chosen.and_then(|r| r.inner) {
                    if (as_key(c).is_some() || matches!(c, Cmd::Cut | Cmd::Copy | Cmd::Paste))
                        && let Some(b) = self.before
                    {
                        ui.memory_mut(|m| m.request_focus(b));
                    }
                    if let Ok(mut q) = CHOSEN.lock() {
                        q.push(c);
                    }
                    ui.ctx().request_repaint();
                }
            }
            ui.painter().hline(rect.x_range(), rect.bottom() - 0.5, egui::Stroke::new(1.0, p.line));
        }

        fn items(&self, ui: &mut egui::Ui, name: &str, items: &[Item]) -> Option<Cmd> {
            ui.set_width(270.0);
            ui.spacing_mut().item_spacing.y = 0.0;
            let mut hit = None;
            for i in items {
                match i {
                    Some((t, k, c)) => {
                        if sa_kit::menu_item(ui, tr(t), &label(k), None, self.has_script || always(*c)) {
                            hit = Some(*c);
                        }
                    }
                    None => sa_kit::menu_line(ui),
                }
            }
            if name == "View" {
                sa_kit::menu_line(ui);
                let full = ui.input(|i| i.viewport().fullscreen.unwrap_or(false));
                if sa_kit::menu_item(ui, tr("Full Screen"), "", None, true) {
                    ui.ctx().send_viewport_cmd(ViewportCommand::Fullscreen(!full));
                }
            }
            hit
        }
    }

    fn pop(name: &str) -> Id {
        Id::unique(("menu", name))
    }

    #[test]
    fn every_shortcut_is_known_and_its_own() {
        let mut seen = std::collections::HashSet::new();
        for (t, k, _) in MENUS.iter().flat_map(|(_, l)| l.iter()).flatten().filter(|i| !i.1.is_empty()) {
            let k = keys(k).unwrap_or_else(|| panic!("{t}: {k}"));
            assert!(seen.insert(k), "{t}");
        }
        assert_eq!(label("Cmd+Alt+Down"), "Ctrl+Alt+↓");
    }
}
