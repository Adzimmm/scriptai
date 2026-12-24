//! Writes THE LAST LAMP as a PDF, to look at: `cargo run -p sa-pdf --example sample -- out.pdf [letter] [mark]`.

use sa_model::{Element as E, Paper, Project, Side, Style, TitlePage};
use sa_pdf::PdfOptions;
use std::sync::Arc;

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let mut p = Project::blank("sample");
    p.paras.clear();
    let script = [
        (E::SceneHeading, "int. lighthouse - night"),
        (E::Action, "Rain hammers the windows. PAK MAN (61) pours oil into an old lantern. His hands shake."),
        (E::Action, "AINA (28) enters, soaking wet. Toolbox in her right hand."),
        (E::Character, "Aina"),
        (E::Dialogue, "Pak Man, is the big lamp dead?"),
        (E::Character, "Pak Man"),
        (E::Parenthetical, "(without turning)"),
        (E::Dialogue, "Not yet. She’s just tired."),
        (E::Action, "Bold words, italic words, both at once, underlined words and struck words."),
        (E::OnScreenText, "Tiga malam sebelum itu, di Café Réné."),
        (E::Shot, "close on the cracked lens"),
        (E::Character, "Zul (V.O.)"),
        (
            E::Dialogue,
            "Kak, lampu tu tak pernah padam. Jangan cakap macam tu depan Pak Man, dia dah jaga lampu ni empat puluh tahun.",
        ),
        (E::Transition, "cut to:"),
        (E::SceneHeading, "ext. jetty - dawn"),
        (E::Action, "Kabus di atas air. “Bot tu dah sampai,” kata AINA — perlahan."),
    ];
    for (e, t) in script {
        let para = p.para(e, t);
        p.paras.push(para);
    }
    let line = Arc::make_mut(&mut p.paras[8]);
    for (word, style) in [
        ("Bold words", Style::BOLD),
        ("italic words", Style::ITALIC),
        ("both at once", Style::BOLD.with(Style::ITALIC)),
        ("underlined words", Style::UNDERLINE),
        ("struck words", Style::STRIKE),
    ] {
        let at = line.text.find(word).ok_or("word")?;
        line.set_style(at..at + word.len(), style, true);
    }
    for n in 1..=12 {
        let h = p.para(E::SceneHeading, format!("int. lamp room {n} - day"));
        let a = p.para(E::Action, "AINA shines a flashlight on the cracked lens. PAK MAN waits by the iron stairs.");
        let c = p.para(E::Character, "Aina");
        let d = p.para(
            E::Dialogue,
            "The office is sending people tomorrow morning. If she won't light, they close this place.",
        );
        p.paras.extend([h, a, c, d]);
    }
    p.side = Arc::new(Side {
        title_page: TitlePage {
            title: "The Last Lamp".into(),
            writer: "Adzim".into(),
            draft: "Draft 2".into(),
            date: "24 December 2026".into(),
            phone: "012-555 0142".into(),
            episode: String::new(),
        },
        ..Side::default()
    });
    let mut o = PdfOptions::default();
    if args.iter().any(|a| a == "letter") {
        Arc::make_mut(&mut p.side).settings.paper = Paper::Letter;
    }
    if args.iter().any(|a| a == "mark") {
        o.watermark = Some("Salinan PAK MAN".into());
    }
    let layout = sa_page::Engine::new(&p.paras).layout().clone();
    let out = args.first().ok_or("say where to write the file")?;
    std::fs::write(out, sa_pdf::write(&p, &layout, &o)?)?;
    Ok(())
}
