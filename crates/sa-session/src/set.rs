//! ScriptAI's own set of templates (`set.txt`): written for this app, so they may go to everybody. The writer's own
//! templates from Final Draft are something else, see `sa_file::templates`.

use crate::Session;
use crate::files::new_uid;
use sa_model::{Act, Card, Element, Paper, PaperColor, Project, Settings, Side, Template};
use std::path::{Path, PathBuf};
use std::sync::Arc;

const SET: &str = include_str!("set.txt");
/// One card and the space around it on the Idea Board.
const STEP: (f32, f32) = (236.0, 148.0);

struct One {
    /// The English name: what it is known by, in every language.
    key: &'static str,
    project: Project,
    titled: bool,
}

/// The part of `s` in the language asked for.
fn part(s: &'static str, malay: bool) -> &'static str {
    match s.split_once(" // ") {
        Some((a, b)) => if malay { b } else { a }.trim(),
        None => s.trim(),
    }
}

fn pair(s: &'static str) -> (String, String) {
    let (a, b) = s.split_once(": ").unwrap_or((s, ""));
    (a.trim().into(), b.trim().into())
}

fn element(c: char) -> Option<Element> {
    Some(match c {
        'H' => Element::SceneHeading,
        'A' => Element::Action,
        'C' => Element::Character,
        'P' => Element::Parenthetical,
        'D' => Element::Dialogue,
        'T' => Element::Transition,
        'S' => Element::Shot,
        'O' => Element::OnScreenText,
        _ => return None,
    })
}

fn read(block: &'static str, malay: bool) -> One {
    const COLORS: [PaperColor; 5] =
        [PaperColor::Yellow, PaperColor::Blue, PaperColor::Pink, PaperColor::Green, PaperColor::Goldenrod];
    let mut lines = block.lines();
    let first = lines.next().unwrap_or_default();
    let key = part(first, false);
    let mut p = Project::blank(new_uid());
    p.paras.clear();
    let mut side = Side { settings: Settings { template: Template::Film, ..Default::default() }, ..Default::default() };
    let mut titled = false;
    let mut under = 0;
    for l in lines.map(str::trim).filter(|l| !l.is_empty()) {
        let (kind, rest) = l.split_at(1);
        let text = part(rest, malay);
        match kind.chars().next().unwrap_or(' ') {
            '@' => {
                for w in rest.split_whitespace() {
                    match w {
                        "titled" => titled = true,
                        "episode" => {
                            side.settings.template = Template::Episode;
                            side.title_page.episode = "1".into();
                        }
                        "unnumbered" => side.settings.scene_numbers = false,
                        w => side.settings.time_limit = w.strip_prefix("time=").and_then(|n| n.parse().ok()),
                    }
                }
            }
            '=' => {
                // the number stands once, before the English
                let (pages, _) = rest.trim().split_once(' ').unwrap_or_default();
                let (name, text) = pair(text.trim_start_matches(|c: char| c.is_ascii_digit()));
                side.acts.push(Act { id: p.new_id(), name, text, pages: pages.parse().unwrap_or(1.0) });
                under = 0;
            }
            '*' => {
                let (title, text) = pair(text);
                let act = side.acts.len().saturating_sub(1);
                side.cards.push(Card {
                    id: p.new_id(),
                    title,
                    text,
                    color: COLORS[act % COLORS.len()],
                    x: 20.0 + act as f32 * STEP.0,
                    y: 20.0 + under as f32 * STEP.1,
                    ..Default::default()
                });
                under += 1;
            }
            c => {
                if let Some(e) = element(c) {
                    let x = p.para(e, text);
                    p.paras.push(x);
                }
            }
        }
    }
    if p.paras.is_empty() {
        let h = p.para(Element::SceneHeading, "");
        p.paras.push(h);
    }
    p.side = Arc::new(side);
    One { key, project: p, titled }
}

fn blocks() -> impl Iterator<Item = &'static str> {
    SET.split("\n# ").skip(1)
}

/// The set, as the first screen lists templates. The group is the first of the writer's own too.
pub fn set(malay: bool) -> Vec<sa_file::Own> {
    let own = |b: &'static str| {
        let first = b.lines().next().unwrap_or_default();
        sa_file::Own {
            group: "Script".into(),
            name: part(first, malay).into(),
            path: PathBuf::from(format!("{}{}", sa_file::TEMPLATE_SET, part(first, false))),
        }
    };
    blocks().map(own).collect()
}

/// A template of either kind as a new project, and whether it starts with a title page.
pub fn open_template(path: &Path, malay: bool) -> Result<(Project, bool), String> {
    if let Some(key) = path.to_str().and_then(|p| p.strip_prefix(sa_file::TEMPLATE_SET)) {
        let one = blocks().map(|b| read(b, malay)).find(|o| o.key == key).ok_or("There is no such template.")?;
        return Ok((one.project, one.titled));
    }
    let b = std::fs::read(path).map_err(|e| e.to_string())?;
    let p = sa_fdx::read_template(&b, &new_uid()).map_err(|e| e.to_string())?;
    Ok((p, sa_fdx::has_title_page(&b)))
}

impl Session {
    /// A new script from a template of either kind.
    pub fn from_file_template(path: &Path, malay: bool, writer: &str, letter: bool) -> Result<Session, String> {
        let (p, titled) = open_template(path, malay)?;
        let mut s = Session::new(p);
        s.prepare(|side| {
            if titled {
                side.title_page.writer = writer.into();
                side.title_page.draft = "Draft 1".into();
                side.title_page.date = Session::today();
            }
            side.settings.paper = if letter { Paper::Letter } else { Paper::A4 };
        });
        Ok(s)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_template_of_the_set_is_whole_in_both_languages() {
        let (en, bm) = (set(false), set(true));
        assert_eq!(en.len(), 16);
        for (a, b) in en.iter().zip(&bm) {
            assert_eq!(a.path, b.path);
            assert!(a.in_set());
            let (x, titled) = open_template(&a.path, false).unwrap();
            let (y, _) = open_template(&b.path, true).unwrap();
            let look = |p: &Project| {
                (
                    p.paras.iter().map(|x| x.element).collect::<Vec<_>>(),
                    p.side.acts.iter().map(|a| a.pages).collect::<Vec<_>>(),
                    p.side.cards.iter().map(|c| (c.x, c.y)).collect::<Vec<_>>(),
                    p.side.settings.clone(),
                )
            };
            assert_eq!(look(&x), look(&y), "{}", a.name);
            for p in [&x, &y] {
                let board = !p.side.acts.is_empty();
                assert!(board || p.paras.len() > 4, "{}", a.name);
                assert!(board != p.paras.iter().any(|x| !x.text.is_empty()), "{}", a.name);
                assert!(p.side.acts.iter().all(|a| a.pages >= 1.0 && !a.name.is_empty() && !a.text.is_empty()));
                assert!(p.side.cards.iter().all(|c| !c.title.is_empty() && !c.text.is_empty()), "{}", a.name);
                assert!(p.side.acts.iter().all(|a| !a.name.starts_with(|c: char| c.is_ascii_digit())));
                let bare = |x: &&sa_model::Para| x.element == Element::Parenthetical && !x.text.starts_with('(');
                assert!(p.paras.iter().find(bare).is_none(), "{}", a.name);
                let all = p.paras.iter().map(|x| &x.text).chain(p.side.cards.iter().map(|c| &c.text));
                assert!(all.into_iter().all(|t| !t.contains("//")));
            }
            assert!(titled || !x.side.settings.scene_numbers, "{}", a.name);
        }
        assert!(open_template(Path::new("scriptai:No such"), false).is_err());
    }

    /// Every line of the file says something: a letter typed wrongly would be left out without a word.
    #[test]
    fn no_line_is_lost() {
        for l in blocks().flat_map(|b| b.lines().skip(1)).filter(|l| !l.trim().is_empty()) {
            let c = l.chars().next().unwrap();
            assert!(l.chars().nth(1) == Some(' ') && ("@=*".contains(c) || element(c).is_some()), "{l}");
        }
    }
}
