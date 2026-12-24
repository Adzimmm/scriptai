use super::*;
use crate::xml::Node;
use sa_model::{Card, Dual, Mark, Note, PaperColor, Paragraph, Style, Versions};
use std::sync::Arc;

const SMALL: &str = r##"<?xml version="1.0" encoding="UTF-8" standalone="no" ?>
<FinalDraft DocumentType="Script" Template="No" Version="1">
  <Content>
    <Paragraph Type="Scene Heading" Number="1">
      <Text>INT. LIGHTHOUSE - NIGHT</Text>
    </Paragraph>
    <Paragraph Type="Action">
      <Text>Aina opens the </Text><Text Style="Italic">old chest</Text><Text>.</Text>
    </Paragraph>
    <Paragraph Type="Character"><Text>AINA</Text></Paragraph>
    <Paragraph Type="Dialogue"><Text>"Kak" &amp; &lt;Zul&gt; said: it’s 🔥</Text></Paragraph>
  </Content>
</FinalDraft>
"##;

const RICH: &str = r##"<?xml version="1.0" encoding="UTF-8" standalone="no" ?>
<FinalDraft DocumentType="Script" Template="No" Version="5" Mystery="a &amp; b">
  <Content>
    <Paragraph Type="Scene Heading" Number="1" StartsNewPage="Yes">
      <SceneProperties Length="1/8" Page="1" Title="Storm" Color="#FFFF00000000">
        <Summary><Paragraph><Text>Pak Man fills the lamp.</Text></Paragraph></Summary>
      </SceneProperties>
      <Text>INT. LIGHTHOUSE - NIGHT</Text>
    </Paragraph>
    <Paragraph Type="Action" Weird="yes">
      <ScriptNote ID="1" Color="#0000FFFF0000"><Paragraph><Text>Check the rain.</Text></Paragraph></ScriptNote>
      <Text Font="Courier" RevisionID="1" TagNumber="3">Rain hits the </Text><Text Style="Bold+AllCaps">lantern</Text>
      <Unknown a="1"><Deep>x &amp; y</Deep></Unknown>
    </Paragraph>
    <Paragraph Type="General">
      <DualDialogue>
        <Paragraph Type="Character"><Text>AINA</Text></Paragraph>
        <Paragraph Type="Dialogue"><Text>Now?</Text></Paragraph>
        <Paragraph Type="Character"><Text>ZUL</Text></Paragraph>
        <Paragraph Type="Parenthetical"><Text>(over her)</Text></Paragraph>
        <Paragraph Type="Dialogue"><Text AdornmentStyle="-1">Never.</Text></Paragraph>
      </DualDialogue>
    </Paragraph>
    <Paragraph Type="Lyrics"><Text>la la</Text></Paragraph>
    <Paragraph Type="Action"><Text>ON-SCREEN TEXT: THE LAST LAMP</Text></Paragraph>
    <Novelty at="content"/>
    <Paragraph Type="Scene Heading" Number="12A"><Text>EXT. JETTY - DAWN</Text></Paragraph>
    <Paragraph Type="Action"><Text>The boat leaves.</Text></Paragraph>
  </Content>
  <TitlePage>
    <HeaderAndFooter FooterVisible="No"/>
    <Content>
      <Paragraph Alignment="Center"><Text Style="Underline">THE LAST LAMP</Text></Paragraph>
      <Paragraph Alignment="Center"><Text>Written by</Text></Paragraph>
      <Paragraph Alignment="Center"><Text>Aina Sample</Text></Paragraph>
      <Paragraph><Text>Second Draft</Text></Paragraph>
      <Paragraph><Text>12 December 2026</Text></Paragraph>
      <Paragraph><Text>+60 12-345 6789</Text></Paragraph>
      <Paragraph><Text>Somewhere by the sea</Text></Paragraph>
    </Content>
  </TitlePage>
  <ElementSettings Type="Action"><FontSpec Font="Courier"/></ElementSettings>
  <ScriptNotes>
    <ScriptNote Range="136,140" Color="#FFFF00000000"><Paragraph><Text>Which boat?</Text></Paragraph></ScriptNote>
  </ScriptNotes>
  <SmartType><Characters><Character>AINA</Character><Character>PAK MAN</Character></Characters></SmartType>
  <TagData><TagDefinitions><TagDefinition Label="Lantern" Id="t1" Number="3"/></TagDefinitions></TagData>
  <Revisions ActiveSet="1"><Revision ID="1" Name="Blue" Color="#00000000FFFF"/></Revisions>
  <SpellCheckIgnoreLists><IgnoredRanges><Range Start="5" End="9"/><Range Start="120" End="124"/></IgnoredRanges></SpellCheckIgnoreLists>
  <SomethingNew version="9"><![CDATA[<keep me>]]></SomethingNew>
</FinalDraft>
"##;

fn load(s: &str) -> Project {
    read(s.as_bytes(), "u").unwrap()
}

fn out(p: &Project) -> String {
    write(p, &FdxOptions::default())
}

/// The XML by meaning: names, sorted attributes, text, and children in order.
fn meaning(n: &Node) -> String {
    let mut attrs = n.attrs.clone();
    attrs.sort();
    let text = if n.kids.is_empty() || !n.text.trim().is_empty() { n.text.trim_matches(['\n', ' ']) } else { "" };
    let text = if n.name == "Text" { n.text.as_str() } else { text };
    format!("({} {attrs:?} {text:?} {})", n.name, n.kids.iter().map(meaning).collect::<String>())
}

fn same_xml(a: &str, b: &str) {
    let parse = |s: &str| meaning(&xml::parse(s, Some("FinalDraft")).unwrap());
    assert_eq!(parse(a), parse(b));
}

fn para<'a>(p: &'a Project, text: &str) -> &'a Paragraph {
    p.paras.iter().find(|x| x.text == text).unwrap_or_else(|| panic!("no paragraph {text}"))
}

fn edit(p: &mut Project, text: &str, f: impl FnOnce(&mut Paragraph)) {
    let i = p.paras.iter().position(|x| x.text == text).unwrap();
    f(Arc::make_mut(&mut p.paras[i]));
}

fn roundtrip(src: &str) {
    let a = load(src);
    let x = out(&a);
    same_xml(src, &x);
    let b = load(&x);
    assert_eq!(a.paras, b.paras);
    assert_eq!(a.side.title_page, b.side.title_page);
    assert_eq!(a.side.settings, b.side.settings);
    assert_eq!(out(&b), x);
}

#[test]
fn nothing_is_lost() {
    roundtrip(SMALL);
    roundtrip(RICH);
    assert_eq!(left_out(&load(SMALL), &FdxOptions::default()), Vec::new());
}

#[test]
fn reads_what_it_understands() {
    let p = load(RICH);
    let head = para(&p, "INT. LIGHTHOUSE - NIGHT");
    let s = head.scene.as_ref().unwrap();
    assert_eq!((s.label.as_str(), s.summary.as_str()), ("Storm", "Pak Man fills the lamp."));
    assert_eq!((s.color, s.number.clone()), (PaperColor::Cherry, None));
    assert_eq!(para(&p, "EXT. JETTY - DAWN").scene.as_ref().unwrap().number.as_deref(), Some("12A"));
    let rain = para(&p, "Rain hits the LANTERN");
    assert!(rain.has_style(14..21, Style::BOLD));
    assert_eq!(rain.notes().next().unwrap().1.text, "Check the rain.");
    assert_eq!(para(&p, "AINA").dual, Some(Dual::Left));
    assert_eq!(para(&p, "ZUL").dual, Some(Dual::Right));
    assert_eq!(para(&p, "la la").foreign.as_ref().unwrap().kind.as_deref(), Some("Lyrics"));
    assert_eq!(para(&p, "THE LAST LAMP").element, Element::OnScreenText);
    let boat = para(&p, "The boat leaves.");
    let (m, n) = boat.notes().next().unwrap();
    assert_eq!((&boat.text[m.start..m.end], n.text.as_str()), ("boat", "Which boat?"));
    let t = &p.side.title_page;
    assert_eq!((t.title.as_str(), t.writer.as_str()), ("THE LAST LAMP", "Aina Sample"));
    assert_eq!((t.draft.as_str(), t.date.as_str()), ("Second Draft", "12 December 2026"));
    assert_eq!(t.phone, "+60 12-345 6789");
}

#[test]
fn editing_one_paragraph_changes_only_its_data() {
    let mut p = load(RICH);
    edit(&mut p, "Now?", |x| x.replace(0..3, "When"));
    let same = out(&p);
    assert!(same.contains("RevisionID=\"1\"") && same.contains("AdornmentStyle=\"-1\""));
    // only the pointer past the edit goes; the one before it stays
    assert!(same.contains("Start=\"5\"") && !same.contains("Start=\"120\""));
    assert_eq!(left_out(&p, &FdxOptions::default()).last().unwrap().detail, "1 place, the text there has changed");

    edit(&mut p, "Rain hits the LANTERN", |x| x.replace(0..4, "Hail"));
    let x = out(&p);
    assert!(!x.contains("RevisionID=\"1\" TagNumber"));
    assert!(x.contains("AdornmentStyle=\"-1\"") && x.contains("<Deep>x &amp; y</Deep>") && x.contains("Weird=\"yes\""));
    assert!(x.contains("Check the rain.") && x.contains("<Text Style=\"Bold\">LANTERN</Text>"));
    let rows = left_out(&p, &FdxOptions::default());
    let unknown = rows.iter().find(|r| r.what == "Unknown FDX data").unwrap();
    assert_eq!(unknown.detail, "2 places, the text there has changed");
    // the text before the Range pointers kept its length but not its words
    assert!(x.contains("Which boat?") && x.contains("Start=\"5\""));
    assert_eq!(para(&load(&x), "The boat leaves.").notes().count(), 1);
}

#[test]
fn ranges_follow_their_note_and_others_are_left_out() {
    let mut p = load(RICH);
    edit(&mut p, "Rain hits the LANTERN", |x| x.replace(0..0, "Cold. "));
    let x = out(&p);
    assert!(x.contains("Range=\"142,146\""), "{x}");
    assert!(!x.contains("sa-"));
    let rows = left_out(&p, &FdxOptions::default());
    assert_eq!(rows.last().unwrap().detail, "2 places, the text there has changed");
    let q = load(&x);
    let boat = para(&q, "The boat leaves.");
    let m = boat.notes().next().unwrap().0;
    assert_eq!(&boat.text[m.start..m.end], "boat");
}

#[test]
fn what_the_writer_changes_is_written() {
    let mut p = load(RICH);
    edit(&mut p, "INT. LIGHTHOUSE - NIGHT", |x| {
        let s = x.scene.as_mut().unwrap();
        (s.color, s.summary, s.label) = (PaperColor::Blue, "Aina & \"Zul\"".into(), String::new());
    });
    edit(&mut p, "The boat leaves.", |x| {
        let MarkKind::Note(n) = &mut x.marks[0].kind else { panic!() };
        n.text = "Line one\nLine two".into();
    });
    let mut side = (*p.side).clone();
    side.title_page.draft = "Third Draft".into();
    p.side = Arc::new(side);
    let q = load(&out(&p));
    let s = para(&q, "INT. LIGHTHOUSE - NIGHT").scene.clone().unwrap();
    assert_eq!((s.color, s.summary.as_str(), s.label.as_str()), (PaperColor::Blue, "Aina & \"Zul\"", ""));
    assert_eq!(para(&q, "The boat leaves.").notes().next().unwrap().1.text, "Line one\nLine two");
    assert_eq!(q.side.title_page, p.side.title_page);
}

#[test]
fn options_leave_things_out() {
    let p = load(RICH);
    let jetty = para(&p, "EXT. JETTY - DAWN").id;
    let o = FdxOptions { title_page: false, notes: false, scene_colors: false, only: None };
    let x = write(&p, &o);
    assert!(!x.contains("<TitlePage") && !x.contains("ScriptNote") && !x.contains("Color=\"#FFFF00000000\">"));
    let x = write(&p, &FdxOptions { only: Some(vec![jetty]), ..FdxOptions::default() });
    let q = load(&x);
    assert_eq!(q.paras[0].text, "EXT. JETTY - DAWN");
    assert_eq!(q.paras.len(), 2);
    assert_eq!(para(&q, "The boat leaves.").notes().count(), 1);
}

#[test]
fn a_script_made_here() {
    let mut p = Project::blank("u");
    p.paras.clear();
    for (e, t) in [
        (Element::SceneHeading, "int. rumah api - malam"),
        (Element::OnScreenText, "Tamat ’ é 🔥 <&\">"),
        (Element::Character, "AINA"),
        (Element::Dialogue, "Siapa?"),
        (Element::Character, "ZUL"),
        (Element::Dialogue, ""),
        (Element::Action, "Hujan lebat malam ini. \u{1}"),
    ] {
        let para = p.para(e, t);
        p.paras.push(para);
    }
    let note = |id, start, end| Mark {
        id: Id(id),
        start,
        end,
        kind: MarkKind::Note(Note { text: "nota".into(), color: PaperColor::Pink, ..Note::default() }),
    };
    edit(&mut p, "AINA", |x| x.dual = Some(Dual::Left));
    edit(&mut p, "ZUL", |x| x.dual = Some(Dual::Right));
    edit(&mut p, "Siapa?", |x| {
        x.versions = Some(Box::new(Versions { options: vec!["Siapa?".into(), "Who?".into()], active: 0 }));
    });
    edit(&mut p, "Hujan lebat malam ini. \u{1}", |x| {
        x.set_style(6..11, Style::BOLD.with(Style::UNDERLINE), true);
        x.marks = vec![note(50, 0, 0), note(51, 6, 11)];
    });
    let mut side = (*p.side).clone();
    side.cards = vec![Card::default(); 5];
    side.title_page.title = "Lampu Terakhir".into();
    side.title_page.writer = "Aina".into();
    p.side = Arc::new(side);

    let x = out(&p);
    assert!(x.starts_with("<?xml") && x.contains("Version=\"5\"") && x.contains("<ElementSettings"));
    assert!(x.contains("<DualDialogue>") && x.contains("Number=\"1\"") && x.contains("Style=\"Bold+Underline\""));
    let q = load(&x);
    let texts: Vec<_> = q.paras.iter().map(|x| (x.element, x.text.as_str(), x.dual)).collect();
    let mut want: Vec<_> = p.paras.iter().map(|x| (x.element, x.text.as_str(), x.dual)).collect();
    want.last_mut().unwrap().1 = "Hujan lebat malam ini. ";
    assert_eq!(texts, want);
    assert_eq!(q.side.title_page, p.side.title_page);
    let places: Vec<_> = q.paras.last().unwrap().notes().map(|(m, n)| (m.start, m.end, n.color)).collect();
    assert_eq!(places, [(0, 0, PaperColor::Pink), (6, 11, PaperColor::Pink)]);
    let rows = left_out(&p, &FdxOptions::default());
    let got: Vec<_> = rows.iter().map(|r| (r.what, r.detail.as_str())).collect();
    assert_eq!(
        got,
        [
            ("Idea Cards and Storyline", "5 cards"),
            ("Dialogue Versions", "2 options, only the active one goes"),
            ("On-Screen Text", "1 line, becomes Action starting with ON-SCREEN TEXT:"),
        ]
    );
}

#[test]
fn utf16_and_bom() {
    let want = load(SMALL);
    let mut le = vec![0xFF, 0xFE];
    let mut be = vec![0xFE, 0xFF];
    for u in SMALL.replace("UTF-8", "UTF-16").encode_utf16() {
        le.extend(u.to_le_bytes());
        be.extend(u.to_be_bytes());
    }
    let mut bom = vec![0xEF, 0xBB, 0xBF];
    bom.extend(SMALL.bytes());
    for bytes in [le, be, bom] {
        assert_eq!(read(&bytes, "u").unwrap().paras, want.paras);
    }
}

#[test]
fn wrong_and_broken_files() {
    let err = |s: &[u8]| read(s, "u").unwrap_err().to_string();
    let not = FdxError::NotFdx.to_string();
    for s in [&b""[..], b"hello", b"\x00\x01\x02\xff", b"<html></html>", b"<?xml version=\"1.0\"?>"] {
        assert_eq!(err(s), not, "{s:?}");
    }
    let line = |n| FdxError::BadXml(n).to_string();
    assert_eq!(err(b"<FinalDraft>\n<Content>\n</Wrong>"), line(3));
    assert_eq!(err(b"<FinalDraft>\n<Content>"), line(2));
    assert_eq!(err(b"<FinalDraft>\n&mine;</FinalDraft>"), line(2));
    assert_eq!(err(b"<FinalDraft>\n\n<a x=1/></FinalDraft>"), line(3));
    let bomb = "<!DOCTYPE FinalDraft [<!ENTITY a \"aaaa\">]><FinalDraft>&a;</FinalDraft>";
    assert_eq!(err(bomb.as_bytes()), line(1));
    let deep = format!("<FinalDraft>{}{}</FinalDraft>", "<a>".repeat(100_000), "</a>".repeat(100_000));
    assert_eq!(err(deep.as_bytes()), line(1));
    // every cut of a real file is an error or a script, never a panic
    for i in 0..RICH.len() {
        let _ = read(&RICH.as_bytes()[..i], "u");
    }
    assert_eq!(load("<FinalDraft/>").paras.len(), 1);
}

#[test]
fn breaks_count_after_empty_paragraphs_and_xml_stays_outside_dual() {
    let src = r#"<FinalDraft><Content><Paragraph Type="Action"><Text></Text></Paragraph><Odd/>
        <Paragraph Type="General"><DualDialogue><Paragraph Type="Character"><Text>AINA</Text></Paragraph>
        <Paragraph Type="Character"><Text>ZUL</Text></Paragraph></DualDialogue></Paragraph></Content>
        <ScriptNotes><ScriptNote Range="1,3"><Paragraph><Text>n</Text></Paragraph></ScriptNote></ScriptNotes></FinalDraft>"#;
    let p = load(src);
    let x = out(&p);
    assert!(x.contains("Range=\"1,3\""), "{x}");
    assert!(x.find("<Odd/>").unwrap() < x.find("<DualDialogue").unwrap(), "{x}");
    assert_eq!(load(&x).paras, p.paras);
}

#[test]
fn a_template_brings_its_acts_and_cards() {
    let beat = |id: &str, title: &str, text: &str, part: &str| {
        format!(
            "<ListItem Id=\"{id}\" Title=\"{title}\" Type=\"Beat\" Color=\"#FFFFFFFFFFFF\">{part}<Content><Paragraph><Text>{text}</Text></Paragraph></Content></ListItem>"
        )
    };
    let part = |from, long| format!("<SubordinateTo Level=\"Outline 1\" Number=\"{from}\" Length=\"{long}\"/>");
    let x = format!(
        "<FinalDraft DocumentType=\"Script\" Template=\"Yes\" Version=\"5\"><Content>\
         <Paragraph Type=\"Outline 1\"><Text>One</Text></Paragraph>\
         <Paragraph Type=\"Summary\"><Text>It  begins.</Text></Paragraph>\
         <Paragraph Type=\"Summary\"><Text>Only here.</Text></Paragraph></Content>\
         <TitlePage><Content><Paragraph><Text>Script Title</Text></Paragraph></Content></TitlePage>\
         <ListItems>{}{}{}{}<ListItem Type=\"PeerLink\"/></ListItems>\
         <DisplayBoards><DisplayBoard Type=\"Beat\"><Item Id=\"c\" Left=\"20\" Top=\"20\"/><Item Id=\"d\" Left=\"60\" Top=\"30\"/>\
         </DisplayBoard></DisplayBoards></FinalDraft>",
        beat("b", "Two", "It ends.", &part(30, 60)),
        beat("a", "One", "It begins.", &part(0, 30)),
        beat("c", "Idea", "", ""),
        beat("d", "Other", "", ""),
    );
    let p = crate::read_template(x.as_bytes(), "u").unwrap();
    let acts: Vec<_> = p.side.acts.iter().map(|a| (a.name.as_str(), a.text.as_str(), a.pages)).collect();
    assert_eq!(acts, [("One", "It begins.", 30.0), ("Two", "It ends.", 60.0)]);
    let cards: Vec<_> = p.side.cards.iter().map(|c| c.title.as_str()).collect();
    assert_eq!(cards, ["Idea", "Other", "Notes"]);
    assert_eq!(p.side.cards[2].text, "Only here.");
    assert!(p.side.cards[1].y >= p.side.cards[0].y + 132.0, "no card lies on another");
    assert_eq!((p.paras.len(), p.paras[0].text.as_str()), (1, ""));
    assert!(p.side.title_page.is_empty());
    assert!(!write(&p, &FdxOptions::default()).contains("Template=\"Yes\""));
}
