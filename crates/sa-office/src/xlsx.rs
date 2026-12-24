//! A workbook of five plain lists, written by hand: bold frozen header row, wrapped cells, numbers as numbers.

use crate::{OfficeError, content_types, esc, package, relationships};
use sa_element::{cast, clock, heading, seconds};
use sa_model::{Id, MarkKind, Project, Scene, eq_ignore_case, scenes};
use sa_page::{Layout, eighths_text};

enum Cell {
    Text(String),
    Number(u64),
}

/// A number where the whole text is one, so it sorts and adds up.
fn value(s: &str) -> Cell {
    match s.parse::<u64>() {
        Ok(n) if n.to_string() == s => Cell::Number(n),
        _ => Cell::Text(s.to_owned()),
    }
}

fn text(s: impl Into<String>) -> Cell {
    Cell::Text(s.into())
}

struct Sheet {
    name: &'static str,
    /// Header and width in characters.
    columns: &'static [(&'static str, u8)],
    rows: Vec<Vec<Cell>>,
}

/// Sheets: Breakdown, Shot List, Scenes, Characters, Locations.
pub fn xlsx(p: &Project, layout: &Layout) -> Result<Vec<u8>, OfficeError> {
    let list = scenes(&p.paras);
    let sheets = [
        breakdown(p, &list),
        shots(p, &list),
        scene_list(p, layout, &list),
        characters(p, layout),
        locations(p, layout, &list),
    ];

    let mut types = vec![
        ("xl/workbook.xml".to_owned(), "spreadsheetml.sheet.main"),
        ("xl/styles.xml".to_owned(), "spreadsheetml.styles"),
    ];
    let mut rels = Vec::new();
    let mut tabs = String::new();
    let mut parts = Vec::new();
    for (i, s) in sheets.iter().enumerate() {
        let n = i + 1;
        types.push((format!("xl/worksheets/sheet{n}.xml"), "spreadsheetml.worksheet"));
        rels.push(("worksheet", format!("worksheets/sheet{n}.xml")));
        tabs.push_str(&format!(r#"<sheet name="{}" sheetId="{n}" r:id="rId{n}"/>"#, s.name));
        parts.push((format!("xl/worksheets/sheet{n}.xml"), worksheet(s)));
    }
    rels.push(("styles", "styles.xml".to_owned()));
    let workbook = format!(
        r#"<workbook xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships"><sheets>{tabs}</sheets></workbook>"#
    );
    parts.extend([
        ("[Content_Types].xml".to_owned(), content_types(&types)),
        ("_rels/.rels".to_owned(), relationships(&[("officeDocument", "xl/workbook.xml".to_owned())])),
        ("xl/workbook.xml".to_owned(), workbook),
        ("xl/_rels/workbook.xml.rels".to_owned(), relationships(&rels)),
        ("xl/styles.xml".to_owned(), STYLES.to_owned()),
    ]);
    package(&parts)
}

/// Style 0 is a wrapped cell, style 1 the header.
const STYLES: &str = r#"<styleSheet xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main"><fonts count="2"><font><sz val="12"/><name val="Calibri"/></font><font><b/><sz val="12"/><name val="Calibri"/></font></fonts><fills count="2"><fill><patternFill patternType="none"/></fill><fill><patternFill patternType="gray125"/></fill></fills><borders count="1"><border><left/><right/><top/><bottom/><diagonal/></border></borders><cellStyleXfs count="1"><xf numFmtId="0" fontId="0" fillId="0" borderId="0"/></cellStyleXfs><cellXfs count="2"><xf numFmtId="0" fontId="0" fillId="0" borderId="0" xfId="0" applyAlignment="1"><alignment vertical="top" wrapText="1"/></xf><xf numFmtId="0" fontId="1" fillId="0" borderId="0" xfId="0" applyFont="1" applyAlignment="1"><alignment vertical="top" wrapText="1"/></xf></cellXfs><cellStyles count="1"><cellStyle name="Normal" xfId="0" builtinId="0"/></cellStyles></styleSheet>"#;

fn worksheet(s: &Sheet) -> String {
    let cols: String = s
        .columns
        .iter()
        .enumerate()
        .map(|(i, (_, w))| format!(r#"<col min="{0}" max="{0}" width="{w}" customWidth="1"/>"#, i + 1))
        .collect();
    let header: Vec<Cell> = s.columns.iter().map(|(h, _)| text(*h)).collect();
    let rows: String = std::iter::once(&header)
        .chain(&s.rows)
        .enumerate()
        .map(|(r, cells)| {
            let style = u8::from(r == 0);
            let cells: String = cells
                .iter()
                .enumerate()
                .map(|(c, cell)| {
                    let at = format!("{}{}", char::from(b'A' + c as u8), r + 1);
                    match cell {
                        Cell::Number(n) => format!(r#"<c r="{at}" s="{style}"><v>{n}</v></c>"#),
                        Cell::Text(t) if t.is_empty() => String::new(),
                        Cell::Text(t) => {
                            // the most one cell may hold
                            let t: String = t.chars().take(32_767).collect();
                            format!(
                                r#"<c r="{at}" s="{style}" t="inlineStr"><is><t xml:space="preserve">{}</t></is></c>"#,
                                esc(&t)
                            )
                        }
                    }
                })
                .collect();
            format!(r#"<row r="{}">{cells}</row>"#, r + 1)
        })
        .collect();
    format!(
        r#"<worksheet xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main"><sheetViews><sheetView workbookViewId="0"><pane ySplit="1" topLeftCell="A2" activePane="bottomLeft" state="frozen"/></sheetView></sheetViews><sheetFormatPr defaultRowHeight="16"/><cols>{cols}</cols><sheetData>{rows}</sheetData></worksheet>"#
    )
}

fn heading_text(p: &Project, s: &Scene) -> String {
    p.paras[s.paras.start].shown().trim().to_owned()
}

/// Confirmed tags only, each item once a scene, grouped by category.
fn breakdown(p: &Project, list: &[Scene]) -> Sheet {
    let before = 0..list.first().map_or(p.paras.len(), |s| s.paras.start);
    let parts = std::iter::once((None, before)).chain(list.iter().map(|s| (Some(s), s.paras.clone())));
    let mut rows = Vec::new();
    for (scene, range) in parts {
        let mut ids: Vec<Id> = Vec::new();
        for m in p.paras[range].iter().flat_map(|p| &p.marks) {
            if let MarkKind::Tag { item, sure: true } = m.kind
                && !ids.contains(&item)
            {
                ids.push(item);
            }
        }
        let mut items: Vec<_> = ids.iter().filter_map(|id| p.side.items.iter().find(|i| i.id == *id)).collect();
        items.sort_by_key(|i| i.category);
        for i in items {
            rows.push(vec![
                value(scene.map_or("", |s| &s.number)),
                text(scene.map_or_else(String::new, |s| heading_text(p, s))),
                text(i.category.name()),
                text(&i.name),
                value(&i.quantity),
                text(&i.status),
                text(&i.notes),
            ]);
        }
    }
    Sheet {
        name: "Breakdown",
        columns: &[
            ("Scene", 8),
            ("Heading", 34),
            ("Category", 12),
            ("Item", 26),
            ("Quantity", 14),
            ("Status", 14),
            ("Notes", 44),
        ],
        rows,
    }
}

/// A, B … Z, AA, AB …
fn letters(mut n: usize) -> String {
    let mut out = Vec::new();
    loop {
        out.push(char::from(b'A' + (n % 26) as u8));
        if n < 26 {
            break;
        }
        n = n / 26 - 1;
    }
    out.iter().rev().collect()
}

fn shots(p: &Project, list: &[Scene]) -> Sheet {
    let row = |shot: String, scene: &str, s: &sa_model::Shot| {
        vec![
            text(shot),
            value(scene),
            text(&s.size),
            text(&s.angle),
            text(&s.movement),
            text(&s.content),
            text(&s.items),
        ]
    };
    let mut rows = Vec::new();
    for scene in list {
        for (n, s) in p.side.shots.iter().filter(|s| s.scene == scene.id).enumerate() {
            rows.push(row(format!("{}{}", scene.number, letters(n)), &scene.number, s));
        }
    }
    // shots whose scene is gone still go out, without a number
    rows.extend(
        p.side.shots.iter().filter(|s| list.iter().all(|c| c.id != s.scene)).map(|s| row(String::new(), "", s)),
    );
    Sheet {
        name: "Shot List",
        columns: &[
            ("Shot", 8),
            ("Scene", 8),
            ("Size", 14),
            ("Angle", 14),
            ("Move", 16),
            ("Content", 52),
            ("Items", 28),
        ],
        rows,
    }
}

fn place_and_time(p: &Project, s: &Scene) -> (String, String) {
    let t = p.paras[s.paras.start].shown();
    let h = heading(&t);
    (t[h.place].trim().to_owned(), t[h.time].trim().to_owned())
}

fn scene_list(p: &Project, layout: &Layout, list: &[Scene]) -> Sheet {
    let rows = list
        .iter()
        .map(|s| {
            let paras = &p.paras[s.paras.clone()];
            let (place, time) = place_and_time(p, s);
            let info = paras[0].scene.as_deref();
            let omitted = if info.is_some_and(|i| i.omitted) { " (omitted)" } else { "" };
            let names: Vec<String> = cast(paras).into_iter().map(|c| c.name).collect();
            vec![
                value(&s.number),
                text(heading_text(p, s) + omitted),
                text(place),
                text(time),
                text(eighths_text(layout.eighths(s.paras.clone()))),
                text(clock(seconds(paras))),
                text(names.join(", ")),
                text(info.map_or("", |i| &i.summary)),
            ]
        })
        .collect();
    Sheet {
        name: "Scenes",
        columns: &[
            ("Number", 9),
            ("Heading", 36),
            ("Place", 24),
            ("Time", 12),
            ("Pages", 9),
            ("Estimate", 10),
            ("Characters", 28),
            ("Summary", 52),
        ],
        rows,
    }
}

fn characters(p: &Project, layout: &Layout) -> Sheet {
    let rows = cast(&p.paras)
        .into_iter()
        .map(|c| {
            let mut ids: Vec<Id> = c.scenes.iter().map(|s| s.0).filter(|id| !id.is_none()).collect();
            ids.sort_unstable();
            ids.dedup();
            let page = p.index_of(c.first).and_then(|i| layout.pages.get(layout.page_of(i)));
            vec![
                text(c.name),
                Cell::Number(c.lines.into()),
                Cell::Number(c.words.into()),
                Cell::Number(ids.len() as u64),
                value(page.map_or("", |p| &p.label)),
            ]
        })
        .collect();
    Sheet {
        name: "Characters",
        columns: &[("Name", 28), ("Speeches", 11), ("Words", 9), ("Scenes", 9), ("First page", 12)],
        rows,
    }
}

fn locations(p: &Project, layout: &Layout, list: &[Scene]) -> Sheet {
    // in order of first appearance: (place, scenes, eighths)
    let mut places: Vec<(String, u64, u32)> = Vec::new();
    for s in list {
        let (place, _) = place_and_time(p, s);
        if place.is_empty() {
            continue;
        }
        let e = layout.eighths(s.paras.clone());
        match places.iter_mut().find(|x| eq_ignore_case(&x.0, &place)) {
            Some(x) => (x.1, x.2) = (x.1 + 1, x.2 + e),
            None => places.push((place, 1, e)),
        }
    }
    Sheet {
        name: "Locations",
        columns: &[("Place", 36), ("Scenes", 9), ("Pages", 9)],
        rows: places.into_iter().map(|(n, s, e)| vec![text(n), Cell::Number(s), text(eighths_text(e))]).collect(),
    }
}
