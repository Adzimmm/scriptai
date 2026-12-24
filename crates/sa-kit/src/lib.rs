//! What every screen is drawn with: colours, fonts, icons, controls, languages.
//!
//! The look is a Mac tool for paper: neutral grey desk, white page, black ink, hairlines. Colour is kept for one
//! meaning, who is acting: blue ScriptAI, green the AI, amber a file, red a problem. The writer is ink.
//! No gradients, glows, sparkles, emoji, badges in pill shapes or cards inside cards.

pub mod fonts;
pub mod icons;
mod lang;
#[cfg(feature = "shot")]
pub mod shot;
pub mod theme;
pub mod widgets;

pub use fonts::{Face, font, script};
pub use icons::{Icon, icon, paint_icon};
pub use lang::{Language, keys_text, language, set_language, tr, trf};
pub use theme::{Area, Palette, Who, area, glass, pal, set_glass};
pub use widgets::*;

/// Fonts and style, once per context; again when the Mac switches between light and dark.
pub fn setup(ctx: &egui::Context, dark: bool) {
    fonts::install(ctx);
    theme::apply(ctx, dark);
}
