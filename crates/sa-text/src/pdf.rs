//! PDF text through macOS PDFKit: each visual line with its place on the page.

use crate::shape::{is_number, scene_number, unnumbered};
use crate::{Import, RawLine, SourceKind, TextError, guess, import};
use objc2::AnyThread;
use objc2::rc::{Retained, autoreleasepool};
use objc2_foundation::NSData;
use objc2_pdf_kit::{PDFDisplayBox, PDFDocument, PDFPage};
use std::collections::HashMap;
use std::path::Path;

const MAX_FILE: u64 = 200 << 20;
const MAX_PAGES: usize = 2000;

/// A piece of one visual line, in points from the left and top of the page.
#[derive(Debug)]
struct Piece {
    text: String,
    left: f32,
    right: f32,
    base: f32,
}

struct Line {
    text: String,
    left: f32,
    base: f32,
    page: u32,
    height: f32,
}

/// "I N T .  R U M A H": every letter placed by itself. Two spaces or more were a real space.
fn unspace(s: &str) -> String {
    let tokens: Vec<&str> = s.split(' ').filter(|t| !t.is_empty()).collect();
    let single = tokens.iter().filter(|t| t.chars().count() == 1).count();
    if tokens.len() < 6 || single * 10 < tokens.len() * 9 || !s.contains("  ") {
        return s.trim().to_owned();
    }
    s.trim().split("  ").map(|w| w.replace(' ', "")).filter(|w| !w.is_empty()).collect::<Vec<_>>().join(" ")
}

fn pieces(page: &PDFPage) -> Vec<Piece> {
    // SAFETY: plain PDFKit getters on a live page, on the thread that made the document.
    unsafe {
        let area = page.boundsForBox(PDFDisplayBox::CropBox);
        let Some(all) = page.selectionForRect(area) else { return Vec::new() };
        let lines = all.selectionsByLine();
        let mut out = Vec::with_capacity(lines.len());
        for s in lines.iter() {
            let Some(text) = s.string() else { continue };
            let b = s.boundsForPage(page);
            let text = unspace(&text.to_string().replace(['\n', '\r', '\t', '\u{a0}'], " "));
            if text.is_empty() {
                continue;
            }
            let left = (b.origin.x - area.origin.x) as f32;
            out.push(Piece {
                text,
                left,
                right: left + b.size.width as f32,
                base: (area.origin.y + area.size.height - b.origin.y) as f32,
            });
        }
        out
    }
}

/// PDFKit may hand both margins' scene numbers over as one line, "12 12", across the heading between them.
fn split_margin_numbers(pieces: &mut Vec<Piece>) {
    let mut more = Vec::new();
    for p in pieces.iter_mut() {
        if let Some((a, b)) = p.text.split_once(' ')
            && a == b
            && is_number(a)
            && p.right - p.left > 300.0
        {
            let wide = 7.2 * a.len() as f32;
            more.push(Piece { text: a.to_owned(), left: p.right - wide, right: p.right, base: p.base });
            p.text = a.to_owned();
            p.right = p.left + wide;
        }
    }
    pieces.extend(more);
}

/// Reading order, with the pieces of one line put together.
fn lines_of(mut pieces: Vec<Piece>, page: u32, height: f32) -> Vec<Line> {
    split_margin_numbers(&mut pieces);
    pieces.sort_by(|a, b| a.base.total_cmp(&b.base));
    let mut rows: Vec<Vec<Piece>> = Vec::new();
    for p in pieces {
        match rows.last_mut() {
            Some(r) if (p.base - r[0].base).abs() < 4.0 => r.push(p),
            _ => rows.push(vec![p]),
        }
    }
    let mut out = Vec::new();
    for mut row in rows {
        row.sort_by(|a, b| a.left.total_cmp(&b.left));
        let base = row[0].base;
        let mut joined: Vec<Piece> = Vec::new();
        for p in row {
            // a revision mark in the margin
            if p.text == "*" && p.left > 500.0 {
                continue;
            }
            match joined.last_mut() {
                // Courier letters are 7.2 points: under half a letter apart is one word
                Some(l) if p.left - l.right < 30.0 || is_number(&p.text) || is_number(&l.text) => {
                    if p.left - l.right > 2.5 {
                        l.text.push(' ');
                    }
                    // the scene number in the margin does not move the heading
                    if is_number(l.text.trim_end()) && p.text.len() > 4 {
                        l.left = p.left;
                    }
                    l.text.push_str(&p.text);
                    l.right = l.right.max(p.right);
                }
                _ => joined.push(p),
            }
        }
        out.extend(joined.into_iter().map(|p| Line { text: p.text, left: p.left, base, page, height }));
    }
    out
}

/// Page numbers and running headers: text in the page's margins.
fn margins(lines: &mut Vec<Line>) {
    let edge = |l: &Line| l.base < 56.0 || l.base > l.height - 45.0;
    let key = |s: &str| s.chars().filter(|c| !c.is_ascii_digit()).collect::<String>();
    let mut seen: HashMap<String, u32> = HashMap::new();
    for l in lines.iter().filter(|l| edge(l)) {
        *seen.entry(key(&l.text)).or_default() += 1;
    }
    lines.retain(|l| {
        !edge(l) || !(is_number(&l.text) || seen[&key(&l.text)] >= 3 || l.text.to_uppercase().contains("CONTINUED"))
    });
}

/// A scene number in the left margin must not move its heading: put the heading back at the text's margin.
fn margin_numbers(lines: &mut [Line]) {
    let plain: Vec<f32> = lines.iter().filter(|l| scene_number(&l.text).is_none()).map(|l| l.left).collect();
    for l in lines.iter_mut().filter(|l| l.left < 80.0 && scene_number(&l.text).is_some()) {
        let right_of = plain.iter().copied().filter(|x| *x > l.left + 7.0 && *x < l.left + 90.0);
        let shared = right_of.filter(|x| plain.iter().filter(|y| (*y - x).abs() < 3.0).count() >= 2);
        if let Some(margin) = shared.min_by(f32::total_cmp) {
            l.left = margin;
        }
    }
}

fn raw_lines(lines: Vec<Line>) -> Vec<RawLine> {
    let mut last: Option<(u32, f32)> = None;
    let raw = lines.into_iter().map(|l| {
        // lines are 12 points apart; a bigger step is empty lines
        let gap = match last {
            Some((page, base)) if page == l.page => ((l.base - base) / 12.0 - 0.6).max(0.0) as u16,
            _ => 0,
        };
        last = Some((l.page, l.base));
        RawLine { text: sa_model::join_accents(&l.text).into_owned(), indent: Some(l.left / 72.0), gap, page: l.page }
    });
    raw.collect()
}

/// The file says it holds a picture: an image's own dictionary is never packed away.
fn has_images(bytes: &[u8]) -> bool {
    [&b"/Subtype /Image"[..], b"/Subtype/Image"].iter().any(|n| bytes.windows(n.len()).any(|w| w == *n))
}

pub fn import_pdf(path: &Path) -> Result<Import, TextError> {
    if std::fs::metadata(path)?.len() > MAX_FILE {
        return Err(TextError::Unreadable);
    }
    let bytes = std::fs::read(path)?;
    let (lines, pages) = autoreleasepool(|_| read(&bytes))?;
    let letters: usize = lines.iter().map(|l| l.text.chars().count()).sum();
    if letters < 25 * pages as usize && has_images(&bytes) {
        return Err(TextError::Scanned);
    }
    if letters == 0 {
        return Err(TextError::Unreadable);
    }
    let mut lines = lines;
    margins(&mut lines);
    margin_numbers(&mut lines);
    let mut raw = raw_lines(lines);
    let title_page = import::take_title(&mut raw, pages > 1);
    let name = path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    // numbers in both margins: keep the one in front
    for l in &mut raw {
        let plain = unnumbered(&l.text);
        if plain.len() < l.text.len() {
            let end = l.text.rfind(plain).map_or(l.text.len(), |i| i + plain.len());
            l.text.truncate(end);
        }
    }
    Ok(Import { name, kind: SourceKind::Pdf, pages, title_page, lines: guess(raw) })
}

fn read(bytes: &[u8]) -> Result<(Vec<Line>, u32), TextError> {
    let data = NSData::with_bytes(bytes);
    // SAFETY: initWithData copies what it needs and returns None for anything that is not a PDF.
    let doc: Retained<PDFDocument> =
        unsafe { PDFDocument::initWithData(PDFDocument::alloc(), &data) }.ok_or(TextError::Unreadable)?;
    // SAFETY: simple getters on the document just made.
    let (locked, count) = unsafe { (doc.isLocked(), doc.pageCount()) };
    if locked {
        return Err(TextError::Locked);
    }
    if count > MAX_PAGES {
        return Err(TextError::Unreadable);
    }
    let mut lines = Vec::new();
    for i in 0..count {
        autoreleasepool(|_| {
            // SAFETY: the index is below pageCount.
            let Some(page) = (unsafe { doc.pageAtIndex(i) }) else { return };
            // SAFETY: a getter.
            let height = unsafe { page.boundsForBox(PDFDisplayBox::CropBox) }.size.height as f32;
            lines.extend(lines_of(pieces(&page), i as u32 + 1, height));
        });
    }
    Ok((lines, count as u32))
}
