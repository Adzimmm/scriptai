#![allow(dead_code)]
use sa_model::Element::{self, *};
use sa_text::{Guess, Import};

/// THE LAST LAMP, mixed Malay and English.
pub fn script() -> Vec<(Element, &'static str)> {
    vec![
        (SceneHeading, "INT. LIGHTHOUSE - NIGHT"),
        (
            Action,
            "Rain hammers the windows. PAK MAN (61) pours oil into an old lantern. His hands shake, and the flame keeps dying before it can catch.",
        ),
        (Action, "AINA (28) enters, soaking wet. Toolbox in her right hand."),
        (Character, "AINA"),
        (Dialogue, "Pak Man, lampu besar tu mati ke?"),
        (Character, "PAK MAN"),
        (Parenthetical, "(without turning)"),
        (Dialogue, "Not yet. She's just tired."),
        (Action, "AINA puts down the toolbox. She looks up at the iron stairs spiraling to the top."),
        (Character, "AINA"),
        (
            Dialogue,
            "Orang pejabat datang esok pagi. Kalau dia tak menyala, mereka tutup tempat ni. Pak Man faham tak apa maksud saya?",
        ),
        (Action, "PAK MAN stops pouring. Oil drips on the floor."),
        (Character, "PAK MAN"),
        (Dialogue, "Aku faham."),
        (Transition, "CUT TO:"),
        (SceneHeading, "EXT. JETTY - DAWN"),
        (Action, "Kabus tebal. A small boat bumps against the wooden posts."),
        (Shot, "CLOSE ON THE ROPE"),
        (Action, "It is frayed to a single thread."),
        (Character, "ZUL (O.S.)"),
        (Dialogue, "Kak! Tolong tangkap tali ni!"),
        (Character, "AINA"),
        (Parenthetical, "(shouting)"),
        (Dialogue, "Campak je!"),
        (SceneHeading, "INT. LAMP ROOM - DAY"),
        (
            Action,
            "The great lens sits in the middle of the room, cracked from top to bottom. AINA kneels beside the panel and opens it with a screwdriver.",
        ),
        (Character, "ZUL"),
        (Dialogue, "Fius okey. Wayar pun okey. So why won't you light?"),
        (Character, "PAK MAN"),
        (Dialogue, "Sebab aku yang tutup."),
        (Action, "Silence. The sea is very loud."),
        (Transition, "FADE OUT."),
    ]
}

fn wrap(text: &str, width: usize) -> Vec<String> {
    let mut out = vec![String::new()];
    for w in text.split(' ') {
        let line = out.last_mut().unwrap();
        if !line.is_empty() && line.chars().count() + 1 + w.chars().count() > width {
            out.push(w.to_owned());
        } else {
            if !line.is_empty() {
                line.push(' ');
            }
            line.push_str(w);
        }
    }
    out
}

/// (inches from the left, row from the top, words)
pub type Placed = (f32, f32, String);

/// Lay the script out on pages of `rows` lines the way a script program does, with page numbers, (MORE) and
/// (CONT'D). `numbers` prints scene numbers in both margins.
pub fn pages(script: &[(Element, &str)], rows: u32, numbers: bool) -> Vec<Vec<Placed>> {
    let mut pages: Vec<Vec<Placed>> = vec![Vec::new()];
    let (mut row, mut cue, mut scene) = (0u32, String::new(), 0);
    let mut prev = None;
    for &(e, text) in script {
        let (left, width) = match e {
            Character => (3.5, 37),
            Parenthetical => (3.0, 25),
            Dialogue => (2.5, 35),
            Transition => (6.0, 20),
            _ => (1.5, 60),
        };
        let speech = matches!(e, Parenthetical | Dialogue) && prev.is_some_and(Element::is_speech);
        if row > 0 && !speech {
            row += 1;
        }
        prev = Some(e);
        if e == Character {
            cue = text.to_owned();
        }
        // a name or a heading needs two lines under it
        if matches!(e, Character | SceneHeading) && row + 3 > rows {
            row = rows;
        }
        if e == SceneHeading {
            scene += 1;
        }
        for (n, line) in wrap(text, width).into_iter().enumerate() {
            let split = e == Dialogue && row + 1 >= rows && n > 0;
            if row >= rows || split {
                if split {
                    pages.last_mut().unwrap().push((3.5, row as f32, "(MORE)".into()));
                }
                let number = format!("{}.", pages.len() + 1);
                pages.push(vec![(7.0, -3.0, number)]);
                row = 0;
                if split {
                    pages.last_mut().unwrap().push((3.5, 0.0, format!("{cue} (CONT'D)")));
                    row = 1;
                }
            }
            let page = pages.last_mut().unwrap();
            if e == SceneHeading && numbers && n == 0 {
                page.push((0.8, row as f32, scene.to_string()));
                page.push((7.6, row as f32, scene.to_string()));
            }
            page.push((left, row as f32, line));
            row += 1;
        }
    }
    pages
}

/// A tiny PDF: A4, Courier 12, one line each 12 points. `letters` places every character by itself.
pub fn pdf(pages: &[Vec<Placed>], letters: bool) -> Vec<u8> {
    let esc = |s: &str| {
        let mut out = Vec::new();
        for c in s.chars() {
            if matches!(c, '(' | ')' | '\\') {
                out.push(b'\\');
            }
            out.push(match c {
                '’' => 0x92,
                'é' => 0xe9,
                c => c as u8,
            });
        }
        out
    };
    let mut objects: Vec<Vec<u8>> = vec![b"<< /Type /Catalog /Pages 2 0 R >>".to_vec(), Vec::new()];
    objects.push(b"<< /Type /Font /Subtype /Type1 /BaseFont /Courier /Encoding /WinAnsiEncoding >>".to_vec());
    let mut kids = String::new();
    for page in pages {
        let mut c: Vec<u8> = Vec::new();
        for (left, row, text) in page {
            let (x, y) = (left * 72.0, 842.0 - 72.0 - 12.0 * (row + 1.0));
            if letters {
                for (i, ch) in text.chars().enumerate().filter(|x| x.1 != ' ') {
                    c.extend(format!("BT /F1 12 Tf {} {y} Td (", x + 7.2 * i as f32).bytes());
                    c.extend(esc(&ch.to_string()));
                    c.extend(b") Tj ET\n");
                }
            } else {
                c.extend(format!("BT /F1 12 Tf {x} {y} Td (").bytes());
                c.extend(esc(text));
                c.extend(b") Tj ET\n");
            }
        }
        let n = objects.len() + 1;
        kids.push_str(&format!("{n} 0 R "));
        objects.push(
            format!("<< /Type /Page /Parent 2 0 R /MediaBox [0 0 595 842] /Resources << /Font << /F1 3 0 R >> >> /Contents {} 0 R >>", n + 1)
                .into_bytes(),
        );
        let mut stream = format!("<< /Length {} >>\nstream\n", c.len()).into_bytes();
        stream.extend(c);
        stream.extend(b"\nendstream");
        objects.push(stream);
    }
    objects[1] = format!("<< /Type /Pages /Kids [{kids}] /Count {} >>", pages.len()).into_bytes();
    let mut out = b"%PDF-1.4\n".to_vec();
    let mut at = Vec::new();
    for (i, o) in objects.iter().enumerate() {
        at.push(out.len());
        out.extend(format!("{} 0 obj\n", i + 1).bytes());
        out.extend(o);
        out.extend(b"\nendobj\n");
    }
    let xref = out.len();
    out.extend(format!("xref\n0 {}\n0000000000 65535 f \n", objects.len() + 1).bytes());
    for a in at {
        out.extend(format!("{a:010} 00000 n \n").bytes());
    }
    out.extend(format!("trailer\n<< /Size {} /Root 1 0 R >>\nstartxref\n{xref}\n%%EOF\n", objects.len() + 1).bytes());
    out
}

pub fn parts(lines: &[Guess]) -> Vec<(Element, String)> {
    lines.iter().flat_map(|g| g.parts.clone()).collect()
}

/// (right, total) of the wanted paragraphs found, in order, with the right Element and the same words.
pub fn score(import: &Import, want: &[(Element, &str)]) -> (usize, usize) {
    let got = parts(&import.lines);
    // longest common subsequence
    let mut row = vec![0usize; got.len() + 1];
    for w in want {
        let mut diag = 0;
        for j in 1..=got.len() {
            let up = row[j];
            let same = got[j - 1].0 == w.0 && got[j - 1].1 == w.1;
            row[j] = if same { diag + 1 } else { up.max(row[j - 1]) };
            diag = up;
        }
    }
    (row[got.len()], want.len().max(got.len()))
}

pub fn show(import: &Import) -> String {
    import
        .lines
        .iter()
        .map(|g| format!("{}{:?}", if g.sure { "  " } else { "? " }, g.parts))
        .collect::<Vec<_>>()
        .join("\n")
}
