//! Plain text with spaces, laid out as on the page.

use crate::shape::ON_SCREEN;
use sa_model::{Element, Id, Project, scenes};

const WIDTH: usize = 60;

/// The paragraph indexes to write: all of them, or those of the chosen scenes.
pub(crate) fn chosen(p: &Project, only: Option<&[Id]>) -> Vec<bool> {
    match only {
        None => vec![true; p.paras.len()],
        Some(ids) => {
            let mut keep = vec![false; p.paras.len()];
            for s in scenes(&p.paras).iter().filter(|s| ids.contains(&s.id)) {
                keep[s.paras.clone()].fill(true);
            }
            keep
        }
    }
}

/// Words wrapped to `width` letters; a word longer than that is cut.
fn wrap(text: &str, width: usize) -> Vec<String> {
    let mut out = Vec::new();
    for hard in text.split('\n') {
        let mut line = String::new();
        let mut n = 0;
        for word in hard.split_whitespace() {
            let mut len = word.chars().count();
            if n > 0 && n + 1 + len > width {
                out.push(std::mem::take(&mut line));
                n = 0;
            }
            if n > 0 {
                line.push(' ');
                n += 1;
            }
            let mut word = word;
            while n == 0 && len > width {
                let cut = word.char_indices().nth(width).map_or(word.len(), |x| x.0);
                out.push(word[..cut].to_owned());
                word = &word[cut..];
                len -= width;
            }
            line.push_str(word);
            n += len;
        }
        if n > 0 {
            out.push(line);
        }
    }
    out
}

/// Plain text laid out with spaces as on the page, scene numbers in front of headings. PremiereAI's Script panel and
/// `import_text` can read it back.
pub fn write_txt(p: &Project, only: Option<&[Id]>) -> String {
    let mut out = title(p);
    let numbers: std::collections::HashMap<Id, String> =
        scenes(&p.paras).into_iter().map(|s| (s.id, s.number)).collect();
    let keep = chosen(p, only);
    let mut before: Option<Element> = None;
    for (para, _) in p.paras.iter().zip(keep).filter(|(para, keep)| *keep && !para.is_blank()) {
        let e = para.element;
        let speech = matches!(e, Element::Parenthetical | Element::Dialogue) && before.is_some_and(Element::is_speech);
        // two lines of one speech need a space, or they would read back as one
        let two = e == Element::Dialogue && before == Some(Element::Dialogue);
        if before.is_some() && (!speech || two) {
            out.push('\n');
        }
        before = Some(e);
        let (left, width) = match e {
            Element::Character => (20, 37),
            Element::Parenthetical => (15, 25),
            Element::Dialogue => (10, 35),
            _ => (0, WIDTH),
        };
        let mut text = para.shown().into_owned();
        if e == Element::OnScreenText {
            text = format!("{ON_SCREEN} {text}");
        }
        if e == Element::SceneHeading
            && p.side.settings.scene_numbers
            && let Some(n) = numbers.get(&para.id)
        {
            text = format!("{n} {text}");
        }
        for line in wrap(&text, width) {
            let left = if e == Element::Transition { WIDTH.saturating_sub(line.chars().count()) } else { left };
            out.extend(std::iter::repeat_n(' ', left));
            out.push_str(&line);
            out.push('\n');
        }
    }
    out
}

/// The title page, centred, closed by a form feed.
fn title(p: &Project) -> String {
    let t = &p.side.title_page;
    if t.is_empty() {
        return String::new();
    }
    let episode = match t.episode.trim() {
        "" => String::new(),
        n if n.chars().all(|c| c.is_ascii_digit()) => format!("Episode {n}"),
        n => n.to_owned(),
    };
    let credit = if t.writer.trim().is_empty() { "" } else { "written by" };
    let mut out = String::new();
    for block in [&t.title, &episode, credit, &t.writer, &t.draft, &t.date, &t.phone] {
        for line in wrap(block, 40) {
            let left = (WIDTH.saturating_sub(line.chars().count()) / 2).max(8);
            out.extend(std::iter::repeat_n(' ', left));
            out.push_str(&line);
            out.push_str("\n\n");
        }
    }
    out.push('\x0c');
    out
}
