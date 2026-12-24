mod common;
use common::*;
use sa_model::Element::*;
use sa_text::{TextError, import_docx};
use std::io::{Cursor, Write};

fn docx(body: &str, styles: &str) -> Vec<u8> {
    let mut z = zip::ZipWriter::new(Cursor::new(Vec::new()));
    let ns = r#"xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main""#;
    z.start_file("word/document.xml", zip::write::SimpleFileOptions::default()).unwrap();
    write!(z, "<?xml version=\"1.0\"?><w:document {ns}><w:body>{body}</w:body></w:document>").unwrap();
    z.start_file("word/styles.xml", zip::write::SimpleFileOptions::default()).unwrap();
    write!(z, "<w:styles {ns}>{styles}</w:styles>").unwrap();
    z.finish().unwrap().into_inner()
}

fn para(props: &str, text: &str) -> String {
    format!("<w:p><w:pPr>{props}</w:pPr><w:r><w:t xml:space=\"preserve\">{text}</w:t></w:r></w:p>")
}

#[test]
fn styles_decide() {
    let styles = r#"<w:style w:styleId="a1"><w:name w:val="Scene Heading"/></w:style>
        <w:style w:styleId="a2"><w:name w:val="Character"/></w:style>
        <w:style w:styleId="a3"><w:name w:val="Dialogue"/></w:style>
        <w:style w:styleId="a4"><w:name w:val="My talk"/><w:basedOn w:val="a3"/></w:style>"#;
    let s = |id: &str| format!(r#"<w:pStyle w:val="{id}"/>"#);
    let body = [
        para(&s("a1"), "rumah api"),
        para(&s("a2"), "Pak Man"),
        para(&s("a4"), "Lampu &amp; minyak &#233;."),
        "<w:p/>".into(),
        para("", "He waits."),
    ]
    .join("");
    let got = import_docx(&docx(&body, styles)).unwrap();
    let want =
        [(SceneHeading, "rumah api"), (Character, "Pak Man"), (Dialogue, "Lampu & minyak é."), (Action, "He waits.")];
    assert_eq!(score(&got, &want), (4, 4), "{}", show(&got));
    assert_eq!(got.lines[3].raw.gap, 1);
}

#[test]
fn indents_tabs_and_breaks() {
    let ind = |tw: u32| format!(r#"<w:ind w:left="{tw}"/>"#);
    let mut body = para("", "INT. LIGHTHOUSE - NIGHT")
        + "<w:p/>"
        + &para("", "Rain hammers the windows.")
        + &para("", "AINA waits by the door.");
    body += "<w:p/>";
    body += &para(&ind(2880), "AINA");
    body += &para(&ind(1440), "Pak Man, is it dead?");
    body += "<w:p/>";
    // typed with tabs, and a manual line break
    body += "<w:p><w:r><w:tab/><w:tab/><w:tab/><w:tab/><w:t>PAK MAN</w:t><w:br/><w:tab/><w:tab/><w:t>Not yet.</w:t></w:r></w:p>";
    body += r#"<w:sectPr><w:pgMar w:left="2160"/></w:sectPr>"#;
    let got = import_docx(&docx(&body, "")).unwrap();
    let want = [
        (SceneHeading, "INT. LIGHTHOUSE - NIGHT"),
        (Action, "Rain hammers the windows."),
        (Action, "AINA waits by the door."),
        (Character, "AINA"),
        (Dialogue, "Pak Man, is it dead?"),
        (Character, "PAK MAN"),
        (Dialogue, "Not yet."),
    ];
    assert_eq!(score(&got, &want), (7, 7), "{}", show(&got));
}

#[test]
fn flat_word_file_goes_by_the_words() {
    let body = ["INT. DAPUR - PAGI", "AINA: Dah masak?", "ZUL", "Belum."].map(|t| para("", t)).join("");
    let got = import_docx(&docx(&body, "")).unwrap();
    let want = [
        (SceneHeading, "INT. DAPUR - PAGI"),
        (Character, "AINA"),
        (Dialogue, "Dah masak?"),
        (Character, "ZUL"),
        (Dialogue, "Belum."),
    ];
    assert_eq!(score(&got, &want), (5, 5), "{}", show(&got));
}

#[test]
fn bad_files() {
    assert!(matches!(import_docx(b"nope"), Err(TextError::Unreadable)));
    assert!(matches!(import_docx(&docx("<w:p><w:r><w:t>x</w:r>", "")), Err(TextError::Unreadable)));
    // 31 MB of nothing packs to a few kB
    let bomb = docx(&" ".repeat(31 << 20), "");
    assert!(bomb.len() < 100_000);
    assert!(matches!(import_docx(&bomb), Err(TextError::Unreadable)));
}

#[test]
fn soft_breaks_leave_no_newline() {
    let br = |a: &str, b: &str| format!("<w:p><w:r><w:t>{a}</w:t><w:br/><w:t>{b}</w:t></w:r></w:p>");
    let body = br("He waits for the boat", "that never comes.") + &br("Rain.", "Wind.");
    let got = import_docx(&docx(&body, "")).unwrap();
    let text: Vec<String> = parts(&got.lines).into_iter().map(|p| p.1).collect();
    assert_eq!(text, ["He waits for the boat that never comes.", "Rain.", "Wind."]);
}
