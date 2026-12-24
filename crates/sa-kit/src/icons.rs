//! The system's own symbols: SF Symbols on a Mac (drawn by AppKit once per size and tinted when painted), Segoe's
//! symbol font on Windows.

use egui::{Color32, Rect, Response, Sense, Ui, Vec2, vec2};
#[cfg(target_os = "macos")]
use egui::{ColorImage, Context, TextureHandle, TextureOptions, pos2};

macro_rules! icons {
    ($($name:ident = $symbol:literal $code:literal,)*) => {
        #[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
        pub enum Icon { $($name,)* }
        impl Icon {
            pub const ALL: &[Icon] = &[$(Icon::$name,)*];
            #[cfg(target_os = "macos")]
            fn symbol(self) -> &'static str { match self { $(Icon::$name => $symbol,)* } }
            #[cfg(not(target_os = "macos"))]
            fn code(self) -> char { match self { $(Icon::$name => $code,)* } }
        }
    };
}

icons! {
    SidebarLeft = "sidebar.left" '\u{E90C}',
    SidebarRight = "sidebar.right" '\u{E90D}',
    Search = "magnifyingglass" '\u{E721}',
    Plus = "plus" '\u{E710}',
    Minus = "minus" '\u{E738}',
    Close = "xmark" '\u{E711}',
    Check = "checkmark" '\u{E73E}',
    Down = "chevron.down" '\u{E70D}',
    Up = "chevron.up" '\u{E70E}',
    Right = "chevron.right" '\u{E76C}',
    Left = "chevron.left" '\u{E76B}',
    UpDown = "chevron.up.chevron.down" '\u{E8CB}',
    More = "ellipsis" '\u{E712}',
    Export = "square.and.arrow.up" '\u{E72D}',
    Import = "square.and.arrow.down" '\u{E896}',
    Doc = "doc.text" '\u{E8A5}',
    Folder = "folder" '\u{E8B7}',
    Clipboard = "doc.on.clipboard" '\u{E77F}',
    Copy = "doc.on.doc" '\u{E8C8}',
    Note = "note.text" '\u{E70B}',
    Tag = "tag" '\u{E8EC}',
    Person = "person" '\u{E77B}',
    People = "person.2" '\u{E716}',
    Lock = "lock" '\u{E72E}',
    Unlock = "lock.open" '\u{E785}',
    Hand = "hand.raised" '\u{E72E}',
    Clock = "clock" '\u{E823}',
    History = "clock.arrow.circlepath" '\u{E81C}',
    Undo = "arrow.uturn.backward" '\u{E7A7}',
    Redo = "arrow.uturn.forward" '\u{E7A6}',
    Again = "arrow.clockwise" '\u{E72C}',
    Send = "arrow.up" '\u{E74A}',
    Stop = "stop.fill" '\u{E71A}',
    Warning = "exclamationmark.triangle" '\u{E7BA}',
    Info = "info.circle" '\u{E946}',
    Offline = "wifi.slash" '\u{F384}',
    Grip = "line.3.horizontal" '\u{E76F}',
    List = "list.bullet" '\u{E8FD}',
    Grid = "square.grid.2x2" '\u{F0E2}',
    Board = "rectangle.3.group" '\u{F0E2}',
    Focus = "arrow.up.left.and.arrow.down.right" '\u{E740}',
    Trash = "trash" '\u{E74D}',
    Pencil = "pencil" '\u{E70F}',
    Text = "text.alignleft" '\u{E8E4}',
    Continue = "text.append" '\u{E8E4}',
    Rewrite = "pencil.line" '\u{E8AC}',
    CleanUp = "text.badge.checkmark" '\u{E73E}',
    Question = "text.magnifyingglass" '\u{E897}',
    Picture = "photo" '\u{E8B9}',
    Link = "link" '\u{E71B}',
    Camera = "video" '\u{E714}',
    Split = "scissors" '\u{E8C6}',
    Jump = "arrow.right" '\u{E72A}',
    Settings = "gearshape" '\u{E713}',
    Bold = "bold" '\u{E8DD}',
    Italic = "italic" '\u{E8DB}',
    Underline = "underline" '\u{E8DC}',
    Strike = "strikethrough" '\u{EDE0}',
    Replace = "arrow.left.arrow.right" '\u{E8AB}',
}

/// The symbol's coverage as white pixels, `px` high. Empty when the Mac does not have it.
#[cfg(target_os = "macos")]
fn draw(symbol: &str, points: f32, scale: f32) -> Option<ColorImage> {
    use objc2::AnyThread;
    use objc2_app_kit::{
        NSBitmapImageRep, NSCompositingOperation, NSDeviceRGBColorSpace, NSFontWeightRegular, NSGraphicsContext,
        NSImage, NSImageSymbolConfiguration,
    };
    use objc2_foundation::{NSPoint, NSRect, NSSize, NSString};
    objc2::rc::autoreleasepool(|_| {
        let name = NSString::from_str(symbol);
        let image = NSImage::imageWithSystemSymbolName_accessibilityDescription(&name, None)?;
        // SAFETY: a constant of AppKit.
        let weight = unsafe { NSFontWeightRegular };
        let conf = NSImageSymbolConfiguration::configurationWithPointSize_weight(f64::from(points), weight);
        let image = image.imageWithSymbolConfiguration(&conf)?;
        let size = image.size();
        let (w, h) = ((size.width as f32 * scale).ceil() as usize, (size.height as f32 * scale).ceil() as usize);
        // SAFETY: null planes ask AppKit to own the pixels; the other numbers describe 8-bit RGBA.
        let rep = unsafe {
            NSBitmapImageRep::initWithBitmapDataPlanes_pixelsWide_pixelsHigh_bitsPerSample_samplesPerPixel_hasAlpha_isPlanar_colorSpaceName_bytesPerRow_bitsPerPixel(
                NSBitmapImageRep::alloc(), std::ptr::null_mut(), w as isize, h as isize, 8, 4, true, false,
                NSDeviceRGBColorSpace, (w * 4) as isize, 32,
            )
        }?;
        let gc = NSGraphicsContext::graphicsContextWithBitmapImageRep(&rep)?;
        NSGraphicsContext::saveGraphicsState_class();
        NSGraphicsContext::setCurrentContext(Some(&gc));
        let to = NSRect::new(NSPoint::new(0.0, 0.0), NSSize::new(w as f64, h as f64));
        image.drawInRect_fromRect_operation_fraction(to, NSRect::ZERO, NSCompositingOperation::SourceOver, 1.0);
        gc.flushGraphics();
        NSGraphicsContext::restoreGraphicsState_class();
        let data = rep.bitmapData();
        if data.is_null() {
            return None;
        }
        // SAFETY: the rep above owns w * h * 4 bytes and is still alive.
        let bytes = unsafe { std::slice::from_raw_parts(data, w * h * 4) };
        let pixels = bytes.chunks_exact(4).map(|p| Color32::from_white_alpha(p[3])).collect();
        Some(ColorImage::new([w, h], pixels))
    })
}

#[cfg(target_os = "macos")]
fn texture(ctx: &Context, icon: Icon, points: f32) -> Option<(TextureHandle, f32)> {
    let scale = ctx.pixels_per_point();
    let id = egui::Id::unique(("sa-icon", icon, points.to_bits(), scale.to_bits()));
    if let Some(t) = ctx.data(|d| d.get_temp::<Option<TextureHandle>>(id)) {
        return t.map(|t| (t, scale));
    }
    let t = draw(icon.symbol(), points, scale).map(|i| ctx.load_texture(icon.symbol(), i, TextureOptions::LINEAR));
    ctx.data_mut(|d| d.insert_temp(id, t.clone()));
    t.map(|t| (t, scale))
}

/// Paint a symbol centred in `rect`. `points` is its text size: 13 beside 13 pt text, 15 in the toolbar.
pub fn paint_icon(ui: &Ui, icon: Icon, rect: Rect, points: f32, color: Color32) {
    #[cfg(not(target_os = "macos"))]
    {
        let font = egui::FontId::new(points + 1.0, egui::FontFamily::Name(crate::fonts::SYMBOLS.into()));
        ui.painter().text(rect.center(), egui::Align2::CENTER_CENTER, icon.code(), font, color);
    }
    #[cfg(target_os = "macos")]
    if let Some((t, scale)) = texture(ui.ctx(), icon, points) {
        let size = t.size_vec2() / scale;
        // on whole pixels, or it blurs
        let min = ((rect.center() - size / 2.0).to_vec2() * scale).round() / scale;
        let uv = Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0));
        ui.painter().image(t.id(), Rect::from_min_size(min.to_pos2(), size), uv, color);
    }
}

/// A symbol in the flow of a row.
pub fn icon(ui: &mut Ui, icon: Icon, points: f32, color: Color32) -> Response {
    let (rect, r) = ui.allocate_exact_size(Vec2::splat(points + 5.0) + vec2(0.0, 0.0), Sense::hover());
    paint_icon(ui, icon, rect, points, color);
    r
}
