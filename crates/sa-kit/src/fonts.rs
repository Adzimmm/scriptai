//! The Mac's own interface font, read from the system at start, and Courier Prime for anything that is script.

use egui::{Context, FontData, FontDefinitions, FontFamily, FontId, FontTweak};
use std::sync::Arc;

/// Interface text. 13 pt for almost everything, 11 pt for second lines, 15–22 pt for titles.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Face {
    Regular,
    Medium,
    Semibold,
    /// Courier Prime.
    Script,
    ScriptBold,
    ScriptItalic,
    ScriptBoldItalic,
}

impl Face {
    fn key(self) -> &'static str {
        match self {
            Face::Regular => "ui",
            Face::Medium => "ui-medium",
            Face::Semibold => "ui-semibold",
            Face::Script => "script",
            Face::ScriptBold => "script-bold",
            Face::ScriptItalic => "script-italic",
            Face::ScriptBoldItalic => "script-bold-italic",
        }
    }
}

pub fn font(face: Face, size: f32) -> FontId {
    FontId::new(size, FontFamily::Name(face.key().into()))
}

/// Script text. One letter is 0.6 of the size wide: 12 pt is 10 letters an inch.
pub fn script(size: f32) -> FontId {
    font(Face::Script, size)
}

/// The system's own interface font, with every weight in one file: San Francisco, or Segoe UI Variable (Windows 11).
/// Without it, Inter.
fn system_font() -> Option<Vec<u8>> {
    std::fs::read(if cfg!(windows) {
        windows_fonts().join("SegUIVar.ttf")
    } else {
        "/System/Library/Fonts/SFNS.ttf".into()
    })
    .ok()
}

pub(crate) fn windows_fonts() -> std::path::PathBuf {
    std::path::PathBuf::from(std::env::var_os("WINDIR").unwrap_or_else(|| "C:\\Windows".into())).join("Fonts")
}

/// Windows' symbols: Segoe Fluent Icons (Windows 11) or MDL2 Assets (Windows 10), with the same numbers.
pub(crate) const SYMBOLS: &str = "symbols";

pub(crate) fn install(ctx: &Context) {
    let flag = egui::Id::unique("sa-fonts");
    if ctx.data(|d| d.get_temp::<bool>(flag)).unwrap_or(false) {
        return;
    }
    ctx.data_mut(|d| d.insert_temp(flag, true));
    let mut defs = FontDefinitions::default();
    let sys = system_font();
    let ui: [(Face, f32, &'static [u8]); 3] = [
        (Face::Regular, 400.0, include_bytes!("../../../assets/fonts/Inter-Regular.ttf")),
        (Face::Medium, 510.0, include_bytes!("../../../assets/fonts/Inter-Medium.ttf")),
        (Face::Semibold, 600.0, include_bytes!("../../../assets/fonts/Inter-SemiBold.ttf")),
    ];
    let blob: Option<Arc<dyn AsRef<[u8]> + Send + Sync>> = sys.map(|b| Arc::new(b) as _);
    for (face, weight, spare) in ui {
        let data = match &blob {
            Some(b) => {
                let coords = egui::epaint::text::VariationCoords::new([(b"wght", weight), (b"opsz", 17.0)]);
                FontData::from_blob(b.clone(), 0).tweak(FontTweak { coords, ..Default::default() })
            }
            None => FontData::from_static(spare),
        };
        defs.font_data.insert(face.key().into(), Arc::new(data));
    }
    let courier: [(Face, &'static [u8]); 4] = [
        (Face::Script, include_bytes!("../../../assets/fonts/CourierPrime-Regular.ttf")),
        (Face::ScriptBold, include_bytes!("../../../assets/fonts/CourierPrime-Bold.ttf")),
        (Face::ScriptItalic, include_bytes!("../../../assets/fonts/CourierPrime-Italic.ttf")),
        (Face::ScriptBoldItalic, include_bytes!("../../../assets/fonts/CourierPrime-BoldItalic.ttf")),
    ];
    for (face, bytes) in courier {
        defs.font_data.insert(face.key().into(), Arc::new(FontData::from_static(bytes)));
    }
    for face in [
        Face::Regular,
        Face::Medium,
        Face::Semibold,
        Face::Script,
        Face::ScriptBold,
        Face::ScriptItalic,
        Face::ScriptBoldItalic,
    ] {
        // a letter Courier lacks is looked for in the interface font
        let mut list = vec![face.key().to_owned()];
        if face != Face::Regular {
            list.push(Face::Regular.key().into());
        }
        defs.families.insert(FontFamily::Name(face.key().into()), list);
    }
    defs.families.insert(FontFamily::Proportional, vec!["ui".into()]);
    defs.families.insert(FontFamily::Monospace, vec!["script".into(), "ui".into()]);
    #[cfg(not(target_os = "macos"))]
    {
        let found = ["SegoeIcons.ttf", "segmdl2.ttf"].iter().find_map(|f| std::fs::read(windows_fonts().join(f)).ok());
        let has = found.is_some();
        if let Some(b) = found {
            defs.font_data.insert(SYMBOLS.into(), Arc::new(FontData::from_owned(b)));
        }
        defs.families
            .insert(FontFamily::Name(SYMBOLS.into()), vec![if has { SYMBOLS } else { Face::Regular.key() }.into()]);
    }
    ctx.set_fonts(defs);
}
