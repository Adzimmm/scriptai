mod common;
use common::*;
use sa_model::{
    Element::{self, *},
    Id, Project, Style,
};
use sa_text::*;

fn check(text: &str, want: &[(Element, &str)]) -> Import {
    let got = import_text(text, SourceKind::Pasted);
    assert_eq!(score(&got, want), (want.len(), want.len()), "{}", show(&got));
    got
}

/// Every Guess's parts hold the words of its line, no more and no fewer.
fn words_kept(i: &Import) {
    let words = |s: &str| {
        s.split(|c: char| !c.is_alphanumeric()).filter(|w| !w.is_empty()).map(str::to_owned).collect::<Vec<_>>()
    };
    for g in &i.lines {
        let said: Vec<String> = g.parts.iter().flat_map(|p| words(&p.1)).collect();
        let mut raw = words(&g.raw.text);
        // a scene number in front is kept on the scene, not in the heading's text
        if g.parts[0].0 == SceneHeading
            && raw.first().is_some_and(|w| w.chars().all(|c| c.is_ascii_digit()))
            && raw.len() > said.len()
        {
            raw.remove(0);
        }
        assert_eq!(said, raw, "{g:?}");
    }
}

#[test]
fn whatsapp_the_wireframe() {
    let text = "INT. LIGHTHOUSE - NIGHT\nRain hammers the windows.\n\nAINA\nPak Man, is the big lamp dead?\n\nPAK MAN (without turning)\nNot yet. She's just tired.\n\nThe phone rings. ZUL\nKak, the boat is at six. Don't be late.\n\njetty dawn\n";
    let got = check(
        text,
        &[
            (SceneHeading, "INT. LIGHTHOUSE - NIGHT"),
            (Action, "Rain hammers the windows."),
            (Character, "AINA"),
            (Dialogue, "Pak Man, is the big lamp dead?"),
            (Character, "PAK MAN"),
            (Parenthetical, "(without turning)"),
            (Dialogue, "Not yet. She's just tired."),
            (Action, "The phone rings. ZUL"),
            (Dialogue, "Kak, the boat is at six. Don't be late."),
            (SceneHeading, "jetty dawn"),
        ],
    );
    let unsure: Vec<&str> = got.lines.iter().filter(|g| !g.sure).map(|g| g.raw.text.as_str()).collect();
    assert_eq!(unsure, ["The phone rings. ZUL", "Kak, the boat is at six. Don't be late.", "jetty dawn"]);
    let cut = got.lines.iter().find_map(|g| g.split.map(|s| (&g.raw.text[s.0..], s.1)));
    assert_eq!(cut, Some(("ZUL", Character)));
    words_kept(&got);
}

#[test]
fn colon_dialogue_in_malay_and_chat_stamps() {
    let text = "[24/12/26, 10:41] Sofia: INT. RUMAH API - MALAM\n*Hujan lebat. AINA masuk.*\nAINA: Pak Man, lampu tu mati ke?\nPAK MAN (tanpa menoleh): Belum. Dia penat je.\nAina: Esok orang pejabat datang.\nNota: bawa lampu suluh\nCUT TO:\nDALAM. BILIK LAMPU - SIANG\n";
    let got = check(
        text,
        &[
            (SceneHeading, "INT. RUMAH API - MALAM"),
            (Action, "Hujan lebat. AINA masuk."),
            (Character, "AINA"),
            (Dialogue, "Pak Man, lampu tu mati ke?"),
            (Character, "PAK MAN"),
            (Parenthetical, "(tanpa menoleh)"),
            (Dialogue, "Belum. Dia penat je."),
            (Character, "Aina"),
            (Dialogue, "Esok orang pejabat datang."),
            (Action, "Nota: bawa lampu suluh"),
            (Transition, "CUT TO:"),
            (SceneHeading, "DALAM. BILIK LAMPU - SIANG"),
        ],
    );
    words_kept(&got);
    assert!(got.lines.iter().filter(|g| g.parts[0].0 == Character).all(|g| g.sure), "{}", show(&got));
}

#[test]
fn prose_is_sure_and_wrapped_lines_join() {
    let got = check(
        "Dalam hati dia tahu lampu itu takkan menyala lagi malam ini,\nwalaupun dia cuba sekali lagi.\n\nAINA climbs the stairs.\nAINA puts down the toolbox.",
        &[
            (Action, "Dalam hati dia tahu lampu itu takkan menyala lagi malam ini, walaupun dia cuba sekali lagi."),
            (Action, "AINA climbs the stairs."),
            (Action, "AINA puts down the toolbox."),
        ],
    );
    assert!(got.lines.iter().all(|g| g.sure));
}

#[test]
fn edges() {
    assert!(import_text("", SourceKind::Text).lines.is_empty());
    assert!(import_text(" \n\t\n", SourceKind::Text).lines.is_empty());
    let long = "é’🙂 ".repeat(5000);
    assert_eq!(import_text(&long, SourceKind::Text).lines.len(), 1);
    for odd in ["(", ")", ":", "#1#", "AINA:", "é:", "[1:2]", ".", "ß:ß", "12 12", "A. ", "🙂. ZUL\nx"] {
        words_kept(&import_text(odd, SourceKind::Text));
    }
    assert_eq!(Import::into_project(import_text("", SourceKind::Text), "u").paras.len(), 1);
}

fn built(paras: &[(Element, &str)]) -> Project {
    let mut p = Project::blank("u");
    p.paras.clear();
    for (e, t) in paras {
        let para = p.para(*e, *t);
        p.paras.push(para);
    }
    p
}

#[test]
fn txt_is_laid_out_and_read_back() {
    let mut want = script();
    want.push((OnScreenText, "Tiga perkara."));
    let mut p = built(&want);
    let side = std::sync::Arc::make_mut(&mut p.side);
    side.title_page.title = "THE LAST LAMP".into();
    side.title_page.writer = "Sofia".into();
    side.title_page.draft = "Draft 2".into();
    side.title_page.date = "24 December 2026".into();
    side.title_page.phone = "012-555 0142".into();
    side.title_page.episode = "3".into();
    let txt = write_txt(&p, None);
    assert!(txt.contains("\x0c1 INT. LIGHTHOUSE - NIGHT\n"), "{txt}");
    assert!(txt.contains(&format!("\n{}AINA\n{}Pak Man", " ".repeat(20), " ".repeat(10))));
    assert!(txt.contains(&format!("\n{}CUT TO:\n", " ".repeat(53))));
    assert!(txt.lines().all(|l| l.chars().count() <= 60), "{txt}");
    let got = import_text(&txt, SourceKind::Text);
    // "ON-SCREEN TEXT:" is the label, not the text
    assert_eq!(score(&got, &want), (want.len(), want.len()), "{}", show(&got));
    assert_eq!(got.title_page, p.side.title_page);
    words_kept(&got);
    let back = got.into_project("u");
    assert_eq!(back.paras[0].scene.as_ref().and_then(|s| s.number.as_deref()), Some("1"));

    std::sync::Arc::make_mut(&mut p.side).settings.scene_numbers = false;
    assert!(write_txt(&p, None).contains("\x0cINT. LIGHTHOUSE - NIGHT\n"));
    let second = sa_model::scenes(&p.paras)[1].id;
    let one = write_txt(&p, Some(&[second]));
    assert!(one.contains("EXT. JETTY") && !one.contains("LIGHTHOUSE - NIGHT") && !one.contains("LAMP ROOM"));
}

fn same(a: &Project, b: &Project) {
    let view = |p: &Project| {
        p.paras
            .iter()
            .map(|p| {
                let notes: Vec<(usize, String)> = p.notes().map(|(m, n)| (m.start, n.text.clone())).collect();
                (p.element, p.text.clone(), p.styles.clone(), notes, p.scene.clone(), p.dual)
            })
            .collect::<Vec<_>>()
    };
    assert_eq!(view(a), view(b));
    assert_eq!(a.side.title_page, b.side.title_page);
}

const FOUNTAIN: &str = r#"Title: THE LAST LAMP
Credit: written by
Author: Sofia
Draft date: 24 December 2026
Contact:
    012-555 0142
Nonsense: ignored

/* a scene
we cut */
INT. LIGHTHOUSE - NIGHT #12A#

= AINA comes home.

Rain *hammers* the **windows**. ***PAK MAN*** pours _oil_ into an old lantern.[[check the lantern]]

AINA
Pak Man, lampu besar tu mati ke?
  
Jawablah.

PAK MAN
(without turning)
Not yet. 2 \* 3 = 6.

# Act Two

ZUL
Kak!

AINA ^
Sabar.

.JETI TUA

!INT. THIS IS ACTION

@McAvoy
Oi.

> THE END <

> BURN OUT.

CUT TO:

DALAM. BILIK LAMPU - SIANG

!ON-SCREEN TEXT: Tiga perkara.

CLOSE ON THE LAMP

[[a lone note]]

!BOOM
BOOM
"#;

#[test]
fn fountain_read() {
    let p = read_fountain(FOUNTAIN, "u");
    let got: Vec<(Element, &str)> = p.paras.iter().map(|p| (p.element, p.text.as_str())).collect();
    assert_eq!(
        got,
        [
            (SceneHeading, "INT. LIGHTHOUSE - NIGHT"),
            (Action, "Rain hammers the windows. PAK MAN pours oil into an old lantern."),
            (Character, "AINA"),
            (Dialogue, "Pak Man, lampu besar tu mati ke?"),
            (Dialogue, ""),
            (Dialogue, "Jawablah."),
            (Character, "PAK MAN"),
            (Parenthetical, "(without turning)"),
            (Dialogue, "Not yet. 2 * 3 = 6."),
            (Character, "ZUL"),
            (Dialogue, "Kak!"),
            (Character, "AINA"),
            (Dialogue, "Sabar."),
            (SceneHeading, "JETI TUA"),
            (Action, "INT. THIS IS ACTION"),
            (Character, "McAvoy"),
            (Dialogue, "Oi."),
            (Action, "THE END"),
            (Transition, "BURN OUT."),
            (Transition, "CUT TO:"),
            (SceneHeading, "DALAM. BILIK LAMPU - SIANG"),
            (OnScreenText, "Tiga perkara."),
            (Shot, "CLOSE ON THE LAMP"),
            (Action, "BOOM"),
            (Action, "BOOM"),
        ]
    );
    let t = &p.side.title_page;
    assert_eq!((t.title.as_str(), t.writer.as_str(), t.phone.as_str()), ("THE LAST LAMP", "Sofia", "012-555 0142"));
    let first = p.paras[0].scene.as_ref().unwrap();
    assert_eq!((first.number.as_deref(), first.summary.as_str()), (Some("12A"), "AINA comes home."));
    let a = &p.paras[1];
    let styled = |s: &str, style: Style| {
        let at = a.text.find(s).unwrap();
        a.has_style(at..at + s.len(), style)
    };
    assert!(styled("hammers", Style::ITALIC) && styled("windows", Style::BOLD) && styled("oil", Style::UNDERLINE));
    assert!(styled("PAK MAN", Style::BOLD.with(Style::ITALIC)));
    assert_eq!(a.notes().next().map(|(m, n)| (m.start, n.text.as_str())), Some((a.text.len(), "check the lantern")));
    assert_eq!(p.paras[11].dual, Some(sa_model::Dual::Right));
    assert_eq!(p.paras[9].dual, Some(sa_model::Dual::Left));
    assert_eq!(p.paras[22].notes().count(), 1);
}

#[test]
fn fountain_round_trip() {
    let a = read_fountain(FOUNTAIN, "u");
    let text = write_fountain(&a, None);
    let b = read_fountain(&text, "u");
    same(&a, &b);
    assert_eq!(write_fountain(&b, None), text);
    // forced only where a reader would guess wrong
    for plain in [
        "\nINT. LIGHTHOUSE - NIGHT #12A#\n",
        "\nAINA\n",
        "\nCUT TO:\n",
        "\n= AINA comes home.\n",
        "\n!ON-SCREEN TEXT: Tiga",
    ] {
        assert!(text.contains(plain), "{plain:?} in\n{text}");
    }
    assert!(text.contains("\n.JETI TUA\n") && text.contains("\n@McAvoy\n") && text.contains("\n> BURN OUT.\n"));
}

#[test]
fn fountain_keeps_awkward_text() {
    let mut p = built(&[
        (Action, "Title: not a title page"),
        (SceneHeading, "int. dapur - pagi"),
        (Action, ".38 revolver on the table"),
        (Action, "AINA"),
        (Action, "a_b * c [[not a note]] /* kept */ \\_"),
        (Character, "PAK MAN (O.S.)"),
        (Dialogue, "(not a parenthetical)"),
        (Parenthetical, "(pause)"),
        (Dialogue, "é ’ 🙂"),
        (Action, "#second"),
        (Action, "=third"),
        (Shot, "CLOSE ON ZUL"),
        (Transition, "SMASH CUT TO:"),
    ]);
    let styled = std::sync::Arc::make_mut(&mut p.paras[2]);
    styled.set_style(0..13, Style::BOLD, true);
    styled.set_style(4..12, Style::ITALIC, true);
    let text = write_fountain(&p, None);
    let back = read_fountain(&text, "u");
    let view = |p: &Project| p.paras.iter().map(|p| (p.element, p.text.clone())).collect::<Vec<_>>();
    assert_eq!(view(&back), view(&p), "{text}");
    assert!(back.paras[2].has_style(0..3, Style::BOLD) && back.paras[2].has_style(4..12, Style::ITALIC));
    same(&back, &read_fountain(&write_fountain(&back, None), "u"));
}

#[test]
fn fountain_edges() {
    assert_eq!(read_fountain("", "u").paras.len(), 1);
    assert_eq!(write_fountain(&Project::blank("u"), None), "");
    for odd in [
        "[[",
        "/*",
        "*",
        "**a*",
        "_",
        "^",
        "@",
        ".",
        ">",
        "!",
        "#",
        "=",
        "\\",
        "A\n^",
        "[[only]]",
        "é*é*",
        "x\n\n\n\ny",
    ] {
        let a = read_fountain(odd, "u");
        let b = read_fountain(&write_fountain(&a, None), "u");
        let c = read_fountain(&write_fountain(&b, None), "u");
        same(&b, &c);
    }
    let p = built(&[(Action, "x")]);
    assert_eq!(write_fountain(&p, Some(&[Id(999)])), "");
}

#[test]
fn two_dialogue_lines_are_two_paragraphs() {
    let long = "Lampu tu dah lama rosak tapi Pak Man tak pernah nak mengaku pun";
    let p = built(&[
        (Character, "AINA"),
        (Dialogue, long),
        (Dialogue, "Sebab tu dia diam."),
        (Dialogue, "Kan?"),
        (Action, "Hujan."),
    ]);
    let view = |p: &Project| p.paras.iter().map(|p| (p.element, p.text.clone())).collect::<Vec<_>>();
    assert_eq!(view(&read_fountain(&write_fountain(&p, None), "u")), view(&p));
    let back = import_text(&write_txt(&p, None), SourceKind::Text);
    assert!(back.lines.iter().all(|g| g.sure), "{}", show(&back));
    assert_eq!(view(&back.into_project("u")), view(&p));
    let soft = read_fountain("He waits for the boat\nthat never comes.\nThen he leaves.", "u");
    let text: Vec<&str> = soft.paras.iter().map(|p| p.text.as_str()).collect();
    assert_eq!(text, ["He waits for the boat that never comes.", "Then he leaves."]);
}
