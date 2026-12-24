use super::*;
use sa_model::{Element as E, Side, TitlePage};
use sa_page::Engine;
use std::sync::Arc;

fn script(paras: &[(E, &str)]) -> Project {
    let mut p = Project::blank("t");
    p.paras.clear();
    for &(e, t) in paras {
        let para = p.para(e, t);
        p.paras.push(para);
    }
    p
}

fn layout(p: &Project) -> Layout {
    Engine::new(&p.paras).layout().clone()
}

/// A piece of text as a reader of the file gets it: (x, y, face, letters).
type Piece = (f32, f32, usize, String);

fn read(p: &Project, o: &PdfOptions) -> Vec<Vec<Piece>> {
    let mut all = compose(p, &layout(p), o).unwrap();
    // the letters behind each glyph are what the ToUnicode map is written from
    let letters: Vec<_> = all.d.faces.iter_mut().map(|f| f.letters().clone()).collect();
    all.sheets
        .iter()
        .map(|s| {
            s.ops
                .iter()
                .filter_map(|op| match op {
                    Op::Text { face, x, y, glyphs } => {
                        let text =
                            glyphs.chunks(2).map(|g| letters[*face][&u16::from_be_bytes([g[0], g[1]])]).collect();
                        Some((*x, *y, *face, text))
                    }
                    _ => None,
                })
                .collect()
        })
        .collect()
}

fn joined(pages: &[Vec<Piece>]) -> String {
    pages.iter().flatten().map(|p| p.3.as_str()).collect::<Vec<_>>().join("\n")
}

fn find<'a>(page: &'a [Piece], text: &str) -> &'a Piece {
    page.iter().find(|p| p.3.trim_end() == text).unwrap_or_else(|| panic!("no {text:?} in {page:?}"))
}

fn near(a: f32, b: f32) {
    assert!((a - b).abs() < 0.01, "{a} is not {b}");
}

#[test]
fn places_are_those_of_a_script_page() {
    let p = script(&[
        (E::SceneHeading, "int. lighthouse - night"),
        (E::Character, "Aina"),
        (E::Dialogue, "Padam."),
        (E::Transition, "cut to:"),
    ]);
    let pages = read(&p, &PdfOptions::default());
    assert_eq!(pages.len(), 1, "no title page when it is empty");
    let heading = find(&pages[0], "INT. LIGHTHOUSE - NIGHT");
    near(heading.0, 108.0);
    near(heading.1, 841.89 - 72.0 - 9.0);
    assert_eq!(heading.2, BOLD);
    let numbers: Vec<f32> = pages[0].iter().filter(|x| x.3 == "1").map(|x| x.0).collect();
    assert_eq!(numbers.len(), 2);
    near(numbers[0], 54.0);
    near(numbers[1], 547.2);
    near(find(&pages[0], "AINA").0, 108.0 + 20.0 * 7.2);
    near(find(&pages[0], "Padam.").0, 108.0 + 10.0 * 7.2);
    near(find(&pages[0], "CUT TO:").0 + 7.0 * 7.2, 108.0 + 432.0);
    assert!(!joined(&pages).contains("1."), "no page number on the first page");

    let off = PdfOptions { scene_numbers: false, ..PdfOptions::default() };
    assert!(!read(&p, &off)[0].iter().any(|x| x.3 == "1"));
}

#[test]
fn letter_paper_keeps_the_left_margin() {
    let mut p = script(&[(E::Action, "Hujan.")]);
    Arc::make_mut(&mut p.side).settings.paper = Paper::Letter;
    let piece = read(&p, &PdfOptions::default())[0][0].clone();
    near(piece.0, 108.0);
    near(piece.1, 792.0 - 81.0);
}

#[test]
fn later_pages_are_numbered_and_every_word_is_there() {
    let mut list = Vec::new();
    for i in 0..60 {
        list.push((E::Action, format!("Line {i}: Kabus di Café, “bot” dah sampai — she’s here.")));
    }
    list.push((E::Action, "perkataan ".repeat(900)));
    let list: Vec<(E, &str)> = list.iter().map(|(e, t)| (*e, t.as_str())).collect();
    let p = script(&list);
    let pages = read(&p, &PdfOptions::default());
    assert!(pages.len() > 3);
    let two = find(&pages[1], "2.");
    near(two.0 + 2.0 * 7.2, 540.0);
    near(two.1, 841.89 - 36.0 - 9.0);

    let text = joined(&pages);
    let got: Vec<&str> = text.split_whitespace().filter(|w| !w.ends_with('.') || w.len() > 3).collect();
    let want: Vec<&str> = p.paras.iter().flat_map(|p| p.text.split_whitespace()).collect();
    assert_eq!(got, want);

    let some = PdfOptions { pages: Some(1..2), ..PdfOptions::default() };
    let one = read(&p, &some);
    assert_eq!(one.len(), 1);
    assert_eq!(one[0][0].3, "2.", "a page keeps its own number");
    let past = PdfOptions { pages: Some(90..99), ..PdfOptions::default() };
    assert_eq!(read(&p, &past), vec![Vec::new()]);
}

#[test]
fn styles_pick_faces_and_draw_lines() {
    let mut p = script(&[(E::Action, "plain bold slanted both under struck")]);
    let para = Arc::make_mut(&mut p.paras[0]);
    for (from, to, style) in [
        (6, 10, Style::BOLD),
        (11, 18, Style::ITALIC),
        (19, 23, Style::BOLD.with(Style::ITALIC)),
        (24, 29, Style::UNDERLINE),
        (30, 36, Style::STRIKE),
    ] {
        para.set_style(from..to, style, true);
    }
    let pages = read(&p, &PdfOptions::default());
    for (word, face) in [("plain", 0), ("bold", BOLD), ("slanted", ITALIC), ("both", BOLD + ITALIC), ("under", 0)] {
        assert_eq!(find(&pages[0], word).2, face, "{word}");
    }
    near(find(&pages[0], "slanted").0, 108.0 + 11.0 * 7.2);
    let all = compose(&p, &layout(&p), &PdfOptions::default()).unwrap();
    let rules: Vec<&Rect> =
        all.sheets[0].ops.iter().filter_map(|o| if let Op::Rule(r) = o { Some(r) } else { None }).collect();
    assert_eq!(rules.len(), 2);
    near(rules[0].x2 - rules[0].x1, 5.0 * 7.2);
    assert!(rules[0].y1 < rules[1].y1, "underline below, strikeout through");
}

#[test]
fn title_page_has_only_what_was_filled_in() {
    let mut p = script(&[(E::Action, "Satu.")]);
    let mut side =
        Side { title_page: TitlePage { title: "The Last Lamp".into(), ..TitlePage::default() }, ..Side::default() };
    p.side = Arc::new(side.clone());
    let pages = read(&p, &PdfOptions::default());
    assert_eq!(pages.len(), 2);
    assert_eq!(joined(&pages[..1]), "THE LAST LAMP", "no \"written by\" without a writer");
    assert!(!joined(&pages).contains("1."), "the title page is not counted");

    side.title_page = TitlePage {
        title: "The Last Lamp".into(),
        writer: "Sofia".into(),
        draft: "Draft 2".into(),
        date: "24 December 2026".into(),
        phone: "012-555 0142".into(),
        episode: "Episode 4: The Letter".into(),
    };
    p.side = Arc::new(side);
    let pages = read(&p, &PdfOptions::default());
    assert_eq!(
        joined(&pages[..1]),
        "THE LAST LAMP\nEpisode 4: The Letter\nwritten by\nSofia\nDraft 2\n24 December 2026\n012-555 0142"
    );
    let title = find(&pages[0], "THE LAST LAMP");
    near(title.0 + 13.0 * 3.6, 595.28 / 2.0);
    assert!(title.1 > 500.0 && title.1 < 600.0, "about a third down");
    near(find(&pages[0], "012-555 0142").1, 72.0);
    let without = PdfOptions { title_page: false, ..PdfOptions::default() };
    assert_eq!(read(&p, &without).len(), 1);
}

#[test]
fn letters_the_font_lacks_are_reported_and_seen() {
    let p = script(&[(E::Action, "Café ’ 灯 🔦\u{fe0f} 灯\u{a0}x\ty")]);
    assert_eq!(missing_letters(&p), vec!['灯', '🔦']);
    let text = joined(&read(&p, &PdfOptions::default()));
    let stand = if Face::load(0).unwrap().has('\u{25a1}') { '□' } else { '?' };
    assert_eq!(text, format!("Café ’ {stand} {stand}  {stand} x y"));
}

#[test]
fn a_decomposed_accent_sits_over_its_letter() {
    let p = script(&[(E::Action, "Cafe\u{301} lama")]);
    let page = &read(&p, &PdfOptions::default())[0];
    if Face::load(0).unwrap().has('\u{301}') {
        near(find(page, "\u{301}").0, 108.0 + 3.0 * 7.2);
        near(find(page, " lama").0, 108.0 + 5.0 * 7.2);
    }
}

fn inflate_streams(pdf: &[u8]) -> Vec<Vec<u8>> {
    let find = |from: usize, what: &[u8]| pdf[from..].windows(what.len()).position(|w| w == what).map(|i| from + i);
    let (mut at, mut out) = (0, Vec::new());
    while let Some(start) = find(at, b"stream\n") {
        let end = find(start, b"\nendstream").unwrap();
        out.extend(miniz_oxide::inflate::decompress_to_vec_zlib(&pdf[start + 7..end]).ok());
        at = end + 10;
    }
    out
}

#[test]
fn the_file_holds_small_searchable_fonts_and_bookmarks() {
    let mut p = script(&[(E::SceneHeading, "int. jetty - dawn"), (E::Action, "Ré’s lamp.")]);
    Arc::make_mut(&mut p.side).title_page.writer = "Sofia".into();
    let o = PdfOptions { watermark: Some("RAHSIA".into()), ..PdfOptions::default() };
    let pdf = write(&p, &layout(&p), &o).unwrap();
    assert!(pdf.starts_with(b"%PDF-1.7"));
    let text = String::from_utf8_lossy(&pdf);
    for key in
        ["/CIDFontType2", "/Identity-H", "/ToUnicode", "/FontFile2", "/Outlines", "/Lang (en)", "(ScriptAI)", "(Sofia)"]
    {
        assert!(text.contains(key), "{key}");
    }
    assert!(pdf.len() < 40_000, "the fonts are subsets: {}", pdf.len());
    let streams = inflate_streams(&pdf);
    let maps: String = streams.iter().map(|s| String::from_utf8_lossy(s).into_owned()).collect();
    for code in ["<00E9>", "<2019>"] {
        assert!(maps.contains(code), "{code} is not mapped back");
    }
}

#[test]
fn an_empty_script_is_one_empty_page() {
    let p = Project::blank("e");
    let pages = read(&p, &PdfOptions::default());
    assert_eq!(pages.len(), 1);
    assert_eq!(joined(&pages).trim(), "");
    assert!(write(&p, &layout(&p), &PdfOptions::default()).unwrap().starts_with(b"%PDF"));
}
