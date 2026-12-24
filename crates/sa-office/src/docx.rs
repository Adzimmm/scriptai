//! The script as a Word file: each Element is a named style with the indents of a script page.

use crate::{OfficeError, content_types, esc, package, relationships};
use sa_model::{Element, Paper, Paragraph, Project, Style, caps, scenes};
use sa_page::{COLS, rule};

const NS: &str = r#"xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships""#;
/// Twips (1440 an inch): a letter is a tenth of an inch wide, a line a sixth of an inch high.
const CELL: u32 = 144;
const ROW: u32 = 240;
/// Room to spare on the right, so a full line never wraps early.
const SLACK: u32 = 40;

fn style_id(e: Element) -> String {
    e.name().replace([' ', '-'], "")
}

fn style_xml(id: &str, name: &str, paragraph: &str, run: &str) -> String {
    format!(
        r#"<w:style w:type="paragraph" w:styleId="{id}"><w:name w:val="{name}"/><w:basedOn w:val="Normal"/><w:qFormat/><w:pPr>{paragraph}</w:pPr><w:rPr>{run}</w:rPr></w:style>"#
    )
}

fn styles() -> String {
    let mut out = String::new();
    for e in Element::PICK.into_iter().chain([Element::General]) {
        let r = rule(e);
        let keep = matches!(e, Element::SceneHeading | Element::Character | Element::Parenthetical);
        let mut ppr = String::new();
        if keep {
            ppr.push_str("<w:keepNext/>");
        }
        ppr.push_str(&format!(r#"<w:spacing w:before="{}"/>"#, u32::from(r.before) * ROW));
        let right = if r.right { 0 } else { u32::from(COLS.saturating_sub(r.left + r.width)) * CELL };
        ppr.push_str(&format!(r#"<w:ind w:left="{}" w:right="{right}"/>"#, u32::from(r.left) * CELL));
        if r.right {
            ppr.push_str(r#"<w:jc w:val="right"/>"#);
        }
        let run = if e == Element::SceneHeading { "<w:b/>" } else { "" };
        out.push_str(&style_xml(&style_id(e), e.name(), &ppr, run));
    }
    out.push_str(&style_xml("TitlePage", "Title Page", r#"<w:jc w:val="center"/>"#, ""));
    out.push_str(&style_xml("TitleDetails", "Title Details", r#"<w:ind w:left="720"/>"#, ""));
    out.push_str(&style_xml(
        "PageNumber",
        "Page Number",
        &format!(r#"<w:ind w:right="{SLACK}"/><w:jc w:val="right"/>"#),
        "",
    ));
    format!(
        r#"<w:styles {NS}><w:docDefaults><w:rPrDefault><w:rPr><w:rFonts w:ascii="Courier Prime" w:hAnsi="Courier Prime" w:cs="Courier Prime" w:eastAsia="Courier Prime"/><w:sz w:val="24"/><w:szCs w:val="24"/></w:rPr></w:rPrDefault><w:pPrDefault><w:pPr><w:spacing w:before="0" w:after="0" w:line="{ROW}" w:lineRule="auto"/></w:pPr></w:pPrDefault></w:docDefaults><w:style w:type="paragraph" w:default="1" w:styleId="Normal"><w:name w:val="Normal"/></w:style>{out}</w:styles>"#
    )
}

/// Courier New where Courier Prime is not installed.
const FONTS: &str = r#"<w:fonts xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main"><w:font w:name="Courier Prime"><w:altName w:val="Courier New"/><w:family w:val="modern"/><w:pitch w:val="fixed"/></w:font></w:fonts>"#;

/// A run of text with a style; tabs and line breaks become Word's own.
fn run(text: &str, style: Style) -> String {
    let mut rpr = String::new();
    for (s, tag) in [
        (Style::BOLD, "<w:b/>"),
        (Style::ITALIC, "<w:i/>"),
        (Style::STRIKE, "<w:strike/>"),
        (Style::UNDERLINE, r#"<w:u w:val="single"/>"#),
    ] {
        if style.has(s) {
            rpr.push_str(tag);
        }
    }
    let mut body = String::new();
    let mut rest = text;
    loop {
        let cut = rest.find(['\t', '\n']);
        let piece = &rest[..cut.unwrap_or(rest.len())];
        if !piece.is_empty() {
            body.push_str(&format!(r#"<w:t xml:space="preserve">{}</w:t>"#, esc(piece)));
        }
        let Some(i) = cut else { break };
        body.push_str(if rest.as_bytes()[i] == b'\t' { "<w:tab/>" } else { "<w:br/>" });
        rest = &rest[i + 1..];
    }
    format!("<w:r><w:rPr>{rpr}</w:rPr>{body}</w:r>")
}

/// The paragraph's text in capitals where its Element asks, cut where the style changes.
fn runs(p: &Paragraph) -> String {
    let shown = p.shown();
    let mut cuts: Vec<usize> = p.styles.iter().flat_map(|s| [s.start, s.end]).chain([0, shown.len()]).collect();
    cuts.retain(|&c| shown.is_char_boundary(c));
    cuts.sort_unstable();
    cuts.dedup();
    cuts.windows(2).map(|w| run(&shown[w[0]..w[1]], p.style_at(w[0]))).collect()
}

fn para(style: &str, extra: &str, content: &str) -> String {
    format!(r#"<w:p><w:pPr><w:pStyle w:val="{style}"/>{extra}</w:pPr>{content}</w:p>"#)
}

struct Page {
    width: u32,
    height: u32,
}

impl Page {
    fn section(&self, left: u32, right: u32, bottom: u32, extra: &str, after: &str) -> String {
        let Page { width, height } = *self;
        format!(
            r#"<w:sectPr>{extra}<w:pgSz w:w="{width}" w:h="{height}"/><w:pgMar w:top="1440" w:right="{right}" w:bottom="{bottom}" w:left="{left}" w:header="720" w:footer="720" w:gutter="0"/>{after}</w:sectPr>"#
        )
    }
}

/// Paragraphs of the title page: the empty rows waiting above the next one, and the rows used so far.
struct Block {
    out: String,
    rows: u32,
    gap: u32,
}

impl Block {
    fn add(&mut self, style: &str, text: &str, bold: Style) {
        for line in text.lines().map(str::trim).filter(|l| !l.is_empty()) {
            let space = format!(r#"<w:spacing w:before="{}"/>"#, self.gap * ROW);
            self.out.push_str(&para(style, &space, &run(line, bold)));
            self.rows += self.gap + 1;
            self.gap = 0;
        }
    }
}

/// The title page as a section of its own, so the script's page count starts after it.
fn title_page(p: &Project, page: &Page) -> String {
    let t = &p.side.title_page;
    let mut block = Block { out: String::new(), rows: 0, gap: (page.height * 32 / 100).saturating_sub(1440) / ROW };
    block.add("TitlePage", &caps(&t.title), Style::BOLD);
    if !t.episode.trim().is_empty() {
        block.gap += 1;
        block.add("TitlePage", &t.episode, Style::NONE);
    }
    if !t.writer.trim().is_empty() {
        block.gap += if t.episode.trim().is_empty() { 1 } else { 2 };
        block.add("TitlePage", "written by", Style::NONE);
        block.gap += 1;
        block.add("TitlePage", &t.writer, Style::NONE);
    }
    let foot: Vec<&str> =
        [&t.draft, &t.date, &t.phone].into_iter().map(|f| f.trim()).filter(|f| !f.is_empty()).collect();
    // push the details to the foot of the page, one line short so they never spill over
    let rows = (page.height - 2880) / ROW - 1;
    block.gap = rows.saturating_sub(block.rows + foot.len() as u32);
    for f in foot {
        block.add("TitleDetails", f, Style::NONE);
    }
    let mut out = block.out;
    let section = page.section(1440, 1440, 1440, r#"<w:headerReference w:type="default" r:id="rId4"/>"#, "");
    // the section ends on the last line itself: an extra empty paragraph could spill onto a page of its own
    match out.rfind("</w:pPr>") {
        Some(at) => out.insert_str(at, &section),
        None => out.push_str(&format!("<w:p><w:pPr>{section}</w:pPr></w:p>")),
    }
    out
}

/// The script with its Elements as Word styles.
pub fn docx(p: &Project) -> Result<Vec<u8>, OfficeError> {
    let page = match p.side.settings.paper {
        Paper::A4 => Page { width: 11_906, height: 16_838 },
        Paper::Letter => Page { width: 12_240, height: 15_840 },
    };
    let mut body = String::new();
    let has_title = !p.side.title_page.is_empty();
    if has_title {
        body.push_str(&title_page(p, &page));
    }

    let numbers = if p.side.settings.scene_numbers { scenes(&p.paras) } else { Vec::new() };
    let mut next = numbers.iter().peekable();
    for (i, q) in p.paras.iter().enumerate() {
        let mut extra = String::new();
        // nothing above the first line of the script
        let first = if i == 0 { r#"<w:spacing w:before="0"/>"# } else { "" };
        let mut content = runs(q);
        if let Some(scene) = next.next_if(|s| s.paras.start == i) {
            // the number hangs in the left margin and stands again past the right one
            extra.push_str(r#"<w:tabs><w:tab w:val="left" w:pos="0"/><w:tab w:val="left" w:pos="8784"/></w:tabs>"#);
            extra.push_str(first);
            extra.push_str(r#"<w:ind w:left="0" w:right="-720" w:hanging="1080"/>"#);
            let number = run(&scene.number, Style::BOLD);
            let tab = run("\t", Style::NONE);
            content = format!("{number}{tab}{content}{tab}{number}");
        } else {
            extra.push_str(first);
        }
        body.push_str(&para(&style_id(q.element), &extra, &content));
    }

    let right = page.width - 2160 - u32::from(COLS) * CELL - SLACK;
    let bottom = page.height - 1440 - u32::from(sa_page::LINES) * ROW;
    body.push_str(&page.section(
        2160,
        right,
        bottom,
        r#"<w:headerReference w:type="default" r:id="rId3"/><w:headerReference w:type="first" r:id="rId4"/>"#,
        r#"<w:pgNumType w:start="1"/><w:titlePg/>"#,
    ));

    let number = para(
        "PageNumber",
        "",
        &format!(r#"<w:fldSimple w:instr=" PAGE ">{}</w:fldSimple>{}"#, run("2", Style::NONE), run(".", Style::NONE)),
    );
    let core = format!(
        r#"<cp:coreProperties xmlns:cp="http://schemas.openxmlformats.org/package/2006/metadata/core-properties" xmlns:dc="http://purl.org/dc/elements/1.1/"><dc:title>{}</dc:title><dc:creator>{}</dc:creator></cp:coreProperties>"#,
        esc(p.title()),
        esc(p.side.title_page.writer.trim())
    );

    let types = [
        ("word/document.xml", "wordprocessingml.document.main"),
        ("word/styles.xml", "wordprocessingml.styles"),
        ("word/fontTable.xml", "wordprocessingml.fontTable"),
        ("word/header1.xml", "wordprocessingml.header"),
        ("word/header2.xml", "wordprocessingml.header"),
    ]
    .map(|(a, b)| (a.to_owned(), b));
    let mut types = content_types(&types);
    types = types.replace(
        "</Types>",
        r#"<Override PartName="/docProps/core.xml" ContentType="application/vnd.openxmlformats-package.core-properties+xml"/></Types>"#,
    );
    let mut root = relationships(&[("officeDocument", "word/document.xml".to_owned())]);
    root = root.replace(
        "</Relationships>",
        r#"<Relationship Id="rId2" Type="http://schemas.openxmlformats.org/package/2006/relationships/metadata/core-properties" Target="docProps/core.xml"/></Relationships>"#,
    );
    let rels = [
        ("styles", "styles.xml"),
        ("fontTable", "fontTable.xml"),
        ("header", "header1.xml"),
        ("header", "header2.xml"),
    ]
    .map(|(a, b)| (a, b.to_owned()));

    package(&[
        ("[Content_Types].xml".to_owned(), types),
        ("_rels/.rels".to_owned(), root),
        ("docProps/core.xml".to_owned(), core),
        ("word/_rels/document.xml.rels".to_owned(), relationships(&rels)),
        ("word/document.xml".to_owned(), format!("<w:document {NS}><w:body>{body}</w:body></w:document>")),
        ("word/styles.xml".to_owned(), styles()),
        ("word/fontTable.xml".to_owned(), FONTS.to_owned()),
        ("word/header1.xml".to_owned(), format!("<w:hdr {NS}>{number}</w:hdr>")),
        ("word/header2.xml".to_owned(), format!("<w:hdr {NS}><w:p/></w:hdr>")),
    ])
}
