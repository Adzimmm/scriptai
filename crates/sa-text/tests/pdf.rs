#![cfg(target_os = "macos")]
mod common;
use common::*;
use sa_model::Element::{self, *};
use sa_text::{TextError, import_pdf};

fn load(name: &str, bytes: &[u8]) -> Result<sa_text::Import, TextError> {
    let path = std::env::temp_dir().join(format!("sa-text-{}-{name}", std::process::id()));
    std::fs::write(&path, bytes).unwrap();
    let r = import_pdf(&path);
    std::fs::remove_file(&path).unwrap();
    r
}

fn with_title(mut body: Vec<Vec<Placed>>) -> Vec<Vec<Placed>> {
    let title = [
        (3.6, 15.0, "THE LAST LAMP"),
        (3.7, 18.0, "written by"),
        (3.9, 20.0, "Sofia"),
        (1.5, 45.0, "Draft 2"),
        (1.5, 46.0, "24 December 2026"),
        (1.5, 47.0, "012-555 0142"),
    ];
    body.insert(0, title.iter().map(|(x, y, t)| (*x, *y, t.to_string())).collect());
    body
}

#[test]
fn script_pdf_with_title_numbers_and_breaks() {
    let want = script();
    let mut right = 0;
    let mut total = 0;
    let mut breaks = 0;
    // different page lengths move the page breaks into different places
    for (rows, numbers, letters) in [
        (54, false, false),
        (30, true, false),
        (20, false, false),
        (17, true, false),
        (25, false, true),
        (12, false, false),
        (13, true, false),
        (14, false, false),
        (15, true, false),
        (16, false, false),
        (18, false, false),
    ] {
        let laid = pages(&want, rows, numbers);
        breaks += laid.iter().flatten().filter(|l| l.2 == "(MORE)").count();
        let n = laid.len() as u32 + 1;
        let got = load("script.pdf", &pdf(&with_title(laid), letters)).unwrap();
        assert_eq!(got.pages, n);
        assert_eq!(got.title_page.title, "THE LAST LAMP", "{}", show(&got));
        assert_eq!(got.title_page.writer, "Sofia");
        assert_eq!(got.title_page.draft, "Draft 2");
        assert_eq!(got.title_page.date, "24 December 2026");
        assert_eq!(got.title_page.phone, "012-555 0142");
        let (r, t) = score(&got, &want);
        println!("rows {rows} numbers {numbers} letters {letters}: {r}/{t}");
        if r != t {
            println!("{}", show(&got));
        }
        right += r;
        total += t;
        let all = parts(&got.lines).into_iter().map(|p| p.1).collect::<Vec<_>>().join(" ");
        assert!(!all.contains("(MORE)") && !all.contains("CONT'D") && !all.contains("2."), "{all}");
    }
    assert!(breaks > 0, "no speech was cut by a page: the fixtures test nothing");
    println!("PDF fixtures: {right}/{total} = {:.1}%", right as f32 * 100.0 / total as f32);
    assert!(right * 100 >= total * 95);
}

#[test]
fn other_margins_and_apostrophes() {
    // a file made with margins of its own: everything 0.4 in to the left, cues nearer
    let lines: [(Element, f32, f32, &str); 6] = [
        (SceneHeading, 1.1, 0.0, "EXT. JETTY - DAWN"),
        (Action, 1.1, 2.0, "Kabus. Café lama di tepi air."),
        (Character, 2.9, 4.0, "ZUL"),
        (Dialogue, 1.9, 5.0, "Kak, I can’t see the lamp."),
        (Character, 2.9, 7.0, "AINA"),
        (Dialogue, 1.9, 8.0, "Sabar."),
    ];
    let page = vec![lines.iter().map(|l| (l.1, l.2, l.3.to_string())).collect()];
    let got = load("margins.pdf", &pdf(&page, false)).unwrap();
    let want: Vec<(Element, &str)> = lines.iter().map(|l| (l.0, l.3)).collect();
    assert_eq!(score(&got, &want), (6, 6), "{}", show(&got));
    assert_eq!(got.lines[1].raw.gap, 1);
}

#[test]
fn not_text() {
    assert!(matches!(load("junk.pdf", b"not a pdf at all"), Err(TextError::Unreadable)));
    assert!(matches!(load("empty.pdf", &pdf(&[Vec::new()], false)), Err(TextError::Unreadable)));
    let mut scan = pdf(&[Vec::new()], false);
    scan.extend(b"\n% << /Subtype /Image >>\n");
    assert!(matches!(load("scan.pdf", &scan), Err(TextError::Scanned)));
    assert!(matches!(import_pdf(std::path::Path::new("/nowhere/x.pdf")), Err(TextError::Io(_))));
}

#[test]
fn long_script_is_quick() {
    let mut long = Vec::new();
    for _ in 0..120 {
        long.extend(script());
    }
    let mut laid = pages(&long, 54, true);
    laid.truncate(120);
    let bytes = pdf(&laid, false);
    let at = std::time::Instant::now();
    let got = load("long.pdf", &bytes).unwrap();
    let took = at.elapsed();
    println!("{} pages, {} paragraphs in {took:?}", got.pages, got.lines.len());
    assert_eq!(got.pages, 120);
    assert!(took.as_secs() < 8);
}

#[test]
fn running_header_and_split_speech() {
    let speech = "Saya dah tunggu lama sangat dekat jeti tu sampai hujan turun dan bot terakhir pun dah jalan";
    let page = |n: u32, body: &[(f32, f32, &str)]| {
        let mut v = vec![(1.5, -3.0, "THE LAST LAMP".to_string()), (7.0, -3.0, format!("{n}."))];
        v.extend(body.iter().map(|b| (b.0, b.1, b.2.to_string())));
        v
    };
    let (a, b) = speech.split_at(speech.find("sampai").unwrap());
    let laid = vec![
        page(1, &[(1.5, 0.0, "INT. JETTY - NIGHT"), (3.5, 2.0, "ZUL"), (2.5, 3.0, a.trim_end()), (3.5, 4.0, "(MORE)")]),
        page(2, &[(1.5, 0.0, "CONTINUED:"), (3.5, 2.0, "ZUL (CONT'D)"), (2.5, 3.0, b)]),
        page(3, &[(1.5, 0.0, "He waits.")]),
    ];
    let got = load("header.pdf", &pdf(&laid, false)).unwrap();
    let want = [(SceneHeading, "INT. JETTY - NIGHT"), (Character, "ZUL"), (Dialogue, speech), (Action, "He waits.")];
    assert_eq!(score(&got, &want), (4, 4), "{}", show(&got));
}

#[test]
fn two_lines_of_one_speech() {
    let page = vec![
        [(1.5, 0.0, "INT. JETI - PAGI"), (3.5, 2.0, "ZUL"), (2.5, 3.0, "Kak!"), (2.5, 4.0, "Tunggu saya.")]
            .map(|l| (l.0, l.1, l.2.to_string()))
            .to_vec(),
    ];
    let got = load("two.pdf", &pdf(&page, false)).unwrap();
    let want = [(SceneHeading, "INT. JETI - PAGI"), (Character, "ZUL"), (Dialogue, "Kak!"), (Dialogue, "Tunggu saya.")];
    assert_eq!(score(&got, &want), (4, 4), "{}", show(&got));
}
