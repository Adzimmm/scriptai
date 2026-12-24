use super::*;
use quick_xml::events::Event;
use sa_model::{BreakdownItem, Element as E, Id, Mark, MarkKind, Project, Shot, Side, Style, TagCategory, TitlePage};
use sa_page::{Engine, Layout};
use std::io::Read;
use std::sync::Arc;

fn script() -> Project {
    let mut p = Project::blank("t");
    p.paras.clear();
    for (e, t) in [
        (E::SceneHeading, "int. lighthouse - night"),
        (E::Action, "Rain & <wind>. PAK MAN pours oil into an old lantern."),
        (E::Character, "Aina"),
        (E::Parenthetical, "(softly)"),
        (E::Dialogue, "Pak Man, is the big lamp dead? She’s café-tired."),
        (E::Transition, "cut to:"),
        (E::SceneHeading, "ext. jetty - dawn"),
        (E::Shot, "close on the lens"),
        (E::OnScreenText, "Tiga malam."),
        (E::Character, "Zul"),
        (E::Dialogue, "Kak."),
    ] {
        let para = p.para(e, t);
        p.paras.push(para);
    }
    let item = |id, category, name: &str, quantity: &str| BreakdownItem {
        id: Id(id),
        category,
        name: name.into(),
        quantity: quantity.into(),
        ..BreakdownItem::default()
    };
    let action = Arc::make_mut(&mut p.paras[1]);
    action.set_style(0..4, Style::BOLD.with(Style::UNDERLINE), true);
    for (mark, item, sure) in [(101, 201, true), (102, 201, true), (103, 202, false), (104, 203, true)] {
        action.marks.push(Mark { id: Id(mark), start: 0, end: 4, kind: MarkKind::Tag { item: Id(item), sure } });
    }
    let scene = p.paras[0].id;
    let shot = |content: &str| Shot { scene, content: content.into(), ..Shot::default() };
    p.side = Arc::new(Side {
        title_page: TitlePage { title: "The Last Lamp".into(), writer: "Adzim".into(), ..TitlePage::default() },
        items: vec![
            item(201, TagCategory::Sound, "rain", "2, one spare"),
            item(202, TagCategory::Props, "unconfirmed", ""),
            item(203, TagCategory::Props, "lantern", "2"),
        ],
        shots: vec![shot("Wide"), shot("Oil")],
        ..Side::default()
    });
    p
}

fn layout(p: &Project) -> Layout {
    Engine::new(&p.paras).layout().clone()
}

/// Every part of the package, each one checked to be well-formed XML.
fn parts(bytes: &[u8]) -> std::collections::BTreeMap<String, String> {
    let mut zip = zip::ZipArchive::new(Cursor::new(bytes)).unwrap();
    (0..zip.len())
        .map(|i| {
            let mut file = zip.by_index(i).unwrap();
            let name = file.name().unwrap().into_owned();
            let mut xml = String::new();
            file.read_to_string(&mut xml).unwrap();
            let mut reader = quick_xml::Reader::from_str(&xml);
            reader.config_mut().check_end_names = true;
            let mut depth = 0;
            loop {
                match reader.read_event().unwrap_or_else(|e| panic!("{}: {e}", name)) {
                    Event::Start(_) => depth += 1,
                    Event::End(_) => depth -= 1,
                    Event::Eof => break,
                    _ => {}
                }
            }
            assert_eq!(depth, 0, "{name}");
            (name, xml)
        })
        .collect()
}

/// The cells of a sheet, row by row, as "A1=value".
fn cells(xml: &str) -> Vec<Vec<String>> {
    xml.split("<row ")
        .skip(1)
        .map(|row| {
            row.split("<c r=\"")
                .skip(1)
                .map(|c| {
                    let at = c.split('"').next().unwrap();
                    let (open, close) = if c.contains("<v>") { ("<v>", "</v>") } else { ("preserve\">", "</t>") };
                    let value = c.split(open).nth(1).unwrap().split(close).next().unwrap();
                    let kind = if open == "<v>" { "#" } else { "" };
                    format!("{at}={kind}{value}")
                })
                .collect()
        })
        .collect()
}

#[test]
fn workbook_has_the_five_lists() {
    let p = script();
    let all = parts(&xlsx(&p, &layout(&p)).unwrap());
    for name in ["Breakdown", "Shot List", "Scenes", "Characters", "Locations"] {
        assert!(all["xl/workbook.xml"].contains(&format!("name=\"{name}\"")), "{name}");
    }
    let sheet = |n: u8| &all[&format!("xl/worksheets/sheet{n}.xml")];
    assert!(sheet(1).contains(r#"state="frozen""#));
    let b = cells(sheet(1));
    assert_eq!(b[0][0], "A1=Scene");
    assert_eq!(b.len(), 3, "one row an item, none for the suggestion");
    assert_eq!(b[1], ["A2=#1", "B2=INT. LIGHTHOUSE - NIGHT", "C2=Props", "D2=lantern", "E2=#2"]);
    assert_eq!(b[2][4], "E3=2, one spare");
    let shots = cells(sheet(2));
    assert_eq!(shots[1], ["A2=1A", "B2=#1", "F2=Wide"]);
    assert_eq!(shots[2][0], "A3=1B");
    let scenes = cells(sheet(3));
    assert_eq!(scenes[2][..4], ["A3=#2", "B3=EXT. JETTY - DAWN", "C3=JETTY", "D3=DAWN"]);
    assert!(scenes[1][4].starts_with("E2=") && scenes[1][4].ends_with("/8"));
    let people = cells(sheet(4));
    assert_eq!(people[1], ["A2=AINA", "B2=#1", "C2=#9", "D2=#1", "E2=#1"]);
    assert_eq!(cells(sheet(5))[1][..2], ["A2=LIGHTHOUSE", "B2=#1"]);
}

#[test]
fn an_empty_script_still_makes_both_files() {
    let p = Project::blank("e");
    let book = parts(&xlsx(&p, &layout(&p)).unwrap());
    assert_eq!(cells(&book["xl/worksheets/sheet1.xml"]).len(), 1, "the header row");
    let doc = parts(&docx(&p).unwrap());
    assert!(!doc["word/document.xml"].contains("TitlePage"));
}

#[test]
fn word_file_has_named_styles_numbers_and_every_word() {
    let mut p = script();
    let all = parts(&docx(&p).unwrap());
    let styles = &all["word/styles.xml"];
    for e in E::PICK {
        assert!(styles.contains(&format!("<w:name w:val=\"{}\"/>", e.name())), "{}", e.name());
    }
    assert!(styles.contains("Courier Prime"));
    assert!(styles.contains(r#"w:styleId="Dialogue""#) && styles.contains(r#"<w:ind w:left="1440" w:right="2160"/>"#));
    let doc = &all["word/document.xml"];
    let plain = |xml: &str| -> String {
        xml.split("</w:p>")
            .map(|p| {
                p.split("<w:t xml:space=\"preserve\">")
                    .skip(1)
                    .map(|t| t.split("</w:t>").next().unwrap())
                    .collect::<String>()
            })
            .collect::<Vec<_>>()
            .join("\n")
    };
    let text = plain(doc);
    for q in &p.paras {
        assert!(text.contains(&esc(&q.shown())), "{}", q.text);
    }
    assert!(text.starts_with("THE LAST LAMP\nwritten by\nAdzim\n"), "{text}");
    assert!(text.contains("1INT. LIGHTHOUSE - NIGHT1") && text.contains("2EXT. JETTY - DAWN2"));
    assert!(doc.contains(r#"<w:r><w:rPr><w:b/><w:u w:val="single"/></w:rPr><w:t xml:space="preserve">Rain</w:t>"#));
    assert_eq!(doc.matches("<w:sectPr>").count(), 2);
    assert!(all["word/header1.xml"].contains("PAGE"));

    Arc::make_mut(&mut p.side).settings.scene_numbers = false;
    let without = parts(&docx(&p).unwrap());
    assert!(plain(&without["word/document.xml"]).contains("\nINT. LIGHTHOUSE - NIGHT\n"));
}
