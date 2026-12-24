//! Pictures on the board: made small before they go into the script's file, and drawn from smaller copies.

use egui::{ColorImage, Context, TextureHandle, TextureOptions, Vec2, vec2};
use image::{DynamicImage, GenericImageView, ImageDecoder, ImageFormat, ImageReader, imageops::FilterType};
use sa_kit::tr;
use sa_session::Session;
use std::collections::HashMap;
use std::io::Cursor;

/// The longest side that is kept in the file.
pub const KEPT: u32 = 1600;
/// The longest side that is kept in memory: a card at its largest on a Retina screen.
const DRAWN: u32 = 900;

/// Is this a picture the board can take?
pub fn is_picture(name: &str) -> bool {
    let ext = name.rsplit_once('.').map_or("", |x| x.1);
    ["png", "jpg", "jpeg"].iter().any(|e| ext.eq_ignore_ascii_case(e))
}

fn open(bytes: &[u8]) -> Option<(DynamicImage, ImageFormat, bool)> {
    let reader = ImageReader::new(Cursor::new(bytes)).with_guessed_format().ok()?;
    let format = reader.format()?;
    let mut decoder = reader.into_decoder().ok()?;
    // a phone writes which way it was held beside the pixels
    let turn = decoder.orientation().ok()?;
    let mut picture = DynamicImage::from_decoder(decoder).ok()?;
    picture.apply_orientation(turn);
    Some((picture, format, turn != image::metadata::Orientation::NoTransforms))
}

/// The bytes to keep and the file name for them. A picture that is small enough stays as it is.
pub fn shrink(name: &str, bytes: Vec<u8>) -> Result<(String, Vec<u8>), String> {
    let wrong = || tr("This picture could not be read. ScriptAI takes PNG and JPEG.").to_owned();
    let (picture, format, turned) = open(&bytes).ok_or_else(wrong)?;
    let (w, h) = picture.dimensions();
    if w == 0 || h == 0 {
        return Err(wrong());
    }
    let file = std::path::Path::new(name).file_stem().map(|n| n.to_string_lossy().into_owned());
    let stem = file.filter(|n| !n.trim().is_empty()).unwrap_or_else(|| "picture".into());
    let clear = picture.color().has_alpha();
    if w.max(h) <= KEPT && !turned {
        let ext = if format == ImageFormat::Png { "png" } else { "jpg" };
        return Ok((format!("{stem}.{ext}"), bytes));
    }
    let picture = if w.max(h) > KEPT { picture.resize(KEPT, KEPT, FilterType::CatmullRom) } else { picture };
    let mut out = Vec::new();
    let done = if clear {
        picture.write_to(&mut Cursor::new(&mut out), ImageFormat::Png)
    } else {
        let e = image::codecs::jpeg::JpegEncoder::new_with_quality(&mut out, 85);
        picture.to_rgb8().write_with_encoder(e)
    };
    done.map_err(|_| wrong())?;
    Ok((format!("{stem}.{}", if clear { "png" } else { "jpg" }), out))
}

/// The pictures on the screen, by their name in the file.
#[derive(Default)]
pub struct Pictures {
    /// None: the file has no such picture, or it is damaged.
    list: HashMap<String, Option<TextureHandle>>,
}

impl Pictures {
    /// Reads at most one picture a frame, so that opening a full board does not stop the screen.
    pub fn load(&mut self, ctx: &Context, s: &Session) -> bool {
        let named = || s.side().cards.iter().filter_map(|c| c.picture.as_ref());
        self.list.retain(|n, _| named().any(|x| x == n));
        let Some(name) = named().find(|n| !self.list.contains_key(*n)) else { return false };
        let t = s.picture(name).and_then(|b| open(b)).map(|(p, _, _)| {
            let (w, h) = p.dimensions();
            let p = if w.max(h) > DRAWN { p.resize(DRAWN, DRAWN, FilterType::Triangle) } else { p };
            let p = p.to_rgba8();
            let size = [p.width() as usize, p.height() as usize];
            let image = ColorImage::from_rgba_unmultiplied(size, &p);
            ctx.load_texture(format!("board-{name}"), image, TextureOptions::LINEAR)
        });
        self.list.insert(name.clone(), t);
        ctx.request_repaint();
        true
    }

    pub fn get(&self, name: &str) -> Option<&TextureHandle> {
        self.list.get(name).and_then(Option::as_ref)
    }

    /// The size on a card this wide. Tall pictures are made narrower, not cut.
    pub fn size(&self, name: &str, width: f32, most: f32) -> Vec2 {
        let Some(t) = self.get(name) else { return vec2(width, width * 0.6) };
        let s = t.size_vec2();
        s * (width / s.x).min(most / s.y)
    }
}
