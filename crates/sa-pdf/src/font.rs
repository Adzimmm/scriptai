//! The four Courier Prime faces: which glyph draws a letter, and the subset that goes into the file.

use crate::PdfError;
use pdf_writer::types::{CidFontType, FontFlags, SystemInfo, UnicodeCmap};
use pdf_writer::{Filter, Finish, Name, Pdf, Rect, Ref, Str};
use skrifa::instance::{LocationRef, Size};
use skrifa::metrics::GlyphMetrics;
use skrifa::outline::{DrawSettings, OutlinePen};
use skrifa::{FontRef, MetadataProvider};
use std::collections::BTreeMap;
use subsetter::GlyphRemapper;

pub(crate) const BOLD: usize = 1;
pub(crate) const ITALIC: usize = 2;

const FILES: [(&str, &[u8]); 4] = [
    ("CourierPrime-Regular", include_bytes!("../../../assets/fonts/CourierPrime-Regular.ttf")),
    ("CourierPrime-Bold", include_bytes!("../../../assets/fonts/CourierPrime-Bold.ttf")),
    ("CourierPrime-Italic", include_bytes!("../../../assets/fonts/CourierPrime-Italic.ttf")),
    ("CourierPrime-BoldItalic", include_bytes!("../../../assets/fonts/CourierPrime-BoldItalic.ttf")),
];

/// What a letter becomes on the page: spaces of every kind are one space, so words stay words when copied.
pub(crate) fn plain(c: char) -> char {
    match c {
        '\u{a0}' | '\u{2000}'..='\u{200a}' | '\u{202f}' | '\u{205f}' | '\u{3000}' => ' ',
        '\u{ad}' | '\u{2011}' => '-',
        c if c.is_control() => ' ',
        c => c,
    }
}

/// Marks that only change their neighbour (joiners, variation selectors, skin tones): nothing to draw or report.
pub(crate) fn invisible(c: char) -> bool {
    matches!(c, '\u{200b}'..='\u{200f}' | '\u{2060}' | '\u{feff}' | '\u{fe00}'..='\u{fe0f}' | '\u{1f3fb}'..='\u{1f3ff}')
}

pub(crate) fn is_combining(c: char) -> bool {
    matches!(c, '\u{300}'..='\u{36f}' | '\u{1ab0}'..='\u{1aff}' | '\u{20d0}'..='\u{20ff}')
}

pub(crate) enum Step {
    Move(f32, f32),
    Line(f32, f32),
    Curve([f32; 6]),
    Close,
}

struct Pen {
    steps: Vec<Step>,
    x: f32,
    at: (f32, f32),
}

impl OutlinePen for Pen {
    fn move_to(&mut self, x: f32, y: f32) {
        self.at = (x + self.x, y);
        self.steps.push(Step::Move(self.at.0, y));
    }
    fn line_to(&mut self, x: f32, y: f32) {
        self.at = (x + self.x, y);
        self.steps.push(Step::Line(self.at.0, y));
    }
    fn quad_to(&mut self, cx: f32, cy: f32, x: f32, y: f32) {
        // PDF has only cubic curves
        let (cx, end) = (cx + self.x, (x + self.x, y));
        let third = |from: f32, ctrl: f32| from + (ctrl - from) * 2.0 / 3.0;
        let a = (third(self.at.0, cx), third(self.at.1, cy));
        let b = (third(end.0, cx), third(end.1, cy));
        self.steps.push(Step::Curve([a.0, a.1, b.0, b.1, end.0, end.1]));
        self.at = end;
    }
    fn curve_to(&mut self, a: f32, b: f32, c: f32, d: f32, x: f32, y: f32) {
        self.at = (x + self.x, y);
        self.steps.push(Step::Curve([a + self.x, b, c + self.x, d, self.at.0, y]));
    }
    fn close(&mut self) {
        self.steps.push(Step::Close);
    }
}

pub(crate) struct Face {
    name: &'static str,
    data: &'static [u8],
    font: FontRef<'static>,
    remap: GlyphRemapper,
    /// New glyph id to the letter it stands for.
    letters: BTreeMap<u16, char>,
}

impl Face {
    pub(crate) fn load(i: usize) -> Result<Face, PdfError> {
        let (name, data) = FILES[i];
        let font = FontRef::new(data).map_err(|e| PdfError::Font(e.to_string()))?;
        Ok(Face { name, data, font, remap: GlyphRemapper::new(), letters: BTreeMap::new() })
    }

    pub(crate) fn has(&self, c: char) -> bool {
        self.font.charmap().map(c).is_some_and(|g| g.to_u32() != 0)
    }

    #[cfg(test)]
    pub(crate) fn letters(&self) -> &BTreeMap<u16, char> {
        &self.letters
    }

    pub(crate) fn used(&self) -> bool {
        !self.letters.is_empty()
    }

    /// The glyph ids of a text as the string a CID font is shown with.
    pub(crate) fn encode(&mut self, text: &str) -> Vec<u8> {
        let mut out = Vec::with_capacity(text.len() * 2);
        for c in text.chars() {
            let (c, glyph) = match self.font.charmap().map(c).filter(|g| g.to_u32() != 0) {
                Some(g) => (c, g),
                None => {
                    // a box where the font has one, so the gap is seen
                    let stand = if self.has('\u{25a1}') { '\u{25a1}' } else { '?' };
                    (stand, self.font.charmap().map(stand).unwrap_or_default())
                }
            };
            let id = self.remap.remap(glyph.to_u32() as u16);
            let letter = self.letters.entry(id).or_insert(c);
            // two letters can share a glyph; the plainer one is what a search expects
            *letter = (*letter).min(c);
            out.extend_from_slice(&id.to_be_bytes());
        }
        out
    }

    /// The shapes of a text on one line, in points, starting at 0 on the baseline.
    pub(crate) fn outline(&self, text: &str, size: f32) -> Vec<Step> {
        let outlines = self.font.outline_glyphs();
        let advance = GlyphMetrics::new(&self.font, Size::new(size), LocationRef::default());
        let mut pen = Pen { steps: Vec::new(), x: 0.0, at: (0.0, 0.0) };
        for c in text.chars() {
            let glyph = self.font.charmap().map(c).or_else(|| self.font.charmap().map('?')).unwrap_or_default();
            if let Some(g) = outlines.get(glyph) {
                let _ = g.draw(DrawSettings::unhinted(Size::new(size), LocationRef::default()), &mut pen);
            }
            pen.x += advance.advance_width(glyph).unwrap_or(size * 0.6);
        }
        pen.steps
    }

    /// Write the font objects; `id` is the Type0 font the pages point at, and four more follow it.
    pub(crate) fn embed(&self, pdf: &mut Pdf, id: Ref) -> Result<(), PdfError> {
        let [cid, descriptor, file, cmap] = [1, 2, 3, 4].map(|n| Ref::new(id.get() + n));
        let sub = subsetter::subset(self.data, 0, &self.remap).map_err(|e| PdfError::Font(e.to_string()))?;
        let metrics = self.font.metrics(Size::unscaled(), LocationRef::default());
        let k = 1000.0 / f32::from(metrics.units_per_em);
        let widths = GlyphMetrics::new(&self.font, Size::unscaled(), LocationRef::default());
        let advance = self.font.charmap().map(' ').and_then(|g| widths.advance_width(g)).unwrap_or(600.0) * k;
        // six capitals that differ between subsets, as the PDF rules ask
        let mut h = self.remap.remapped_gids().fold(0x811c_9dc5u32, |h, g| (h ^ u32::from(g)).wrapping_mul(16_777_619));
        let tag: String = (0..6)
            .map(|_| {
                let c = char::from(b'A' + (h % 26) as u8);
                h /= 26;
                c
            })
            .collect();
        let base = format!("{tag}+{}", self.name);
        let base = Name(base.as_bytes());
        let system = SystemInfo { registry: Str(b"Adobe"), ordering: Str(b"Identity"), supplement: 0 };

        pdf.type0_font(id)
            .base_font(base)
            .encoding_predefined(Name(b"Identity-H"))
            .descendant_font(cid)
            .to_unicode(cmap);
        let mut f = pdf.cid_font(cid);
        f.subtype(CidFontType::Type2).base_font(base).system_info(system).font_descriptor(descriptor);
        f.default_width(advance).cid_to_gid_map_predefined(Name(b"Identity"));
        f.finish();

        let b = metrics.bounds.unwrap_or_default();
        let italic = self.name.ends_with("Italic");
        let bold = self.name.contains("Bold");
        let mut flags = FontFlags::FIXED_PITCH | FontFlags::SERIF | FontFlags::NON_SYMBOLIC;
        flags.set(FontFlags::ITALIC, italic);
        pdf.font_descriptor(descriptor)
            .name(base)
            .flags(flags)
            .bbox(Rect::new(b.x_min * k, b.y_min * k, b.x_max * k, b.y_max * k))
            .italic_angle(metrics.italic_angle)
            .ascent(metrics.ascent * k)
            .descent(metrics.descent * k)
            .cap_height(metrics.cap_height.unwrap_or(metrics.ascent) * k)
            .stem_v(if bold { 120.0 } else { 80.0 })
            .font_file2(file);

        let packed = crate::deflate(&sub);
        pdf.stream(file, &packed).filter(Filter::FlateDecode).pair(Name(b"Length1"), sub.len() as i32);

        let mut map = UnicodeCmap::<u16>::new(Name(b"Adobe-Identity-UCS"), system);
        for (&g, &c) in &self.letters {
            map.pair(g, c);
        }
        let map = map.finish();
        let packed = crate::deflate(map.as_slice());
        pdf.cmap(cmap, &packed).filter(Filter::FlateDecode);
        Ok(())
    }
}
