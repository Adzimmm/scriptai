use sa_model::{Element, Id, Para, caps, eq_ignore_case, words};

/// One speaking character, counted from the script.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CastMember {
    /// In capitals.
    pub name: String,
    /// Speeches (Character lines).
    pub lines: u32,
    pub words: u32,
    /// Speeches in each scene they speak in, in order: (the scene's id, or [`Id::NONE`] before the first; speeches).
    pub scenes: Vec<(Id, u32)>,
    /// Their first Character paragraph.
    pub first: Id,
}

/// Everyone who speaks, most speeches first (then by first appearance).
pub fn cast(paras: &[Para]) -> Vec<CastMember> {
    let mut out: Vec<CastMember> = Vec::new();
    let (mut scene, mut now) = (Id::NONE, None::<usize>);
    for p in paras {
        match p.element {
            Element::SceneHeading => (scene, now) = (p.id, None),
            Element::Character => {
                let name = crate::cue_name(&p.text);
                if name.is_empty() {
                    now = None;
                    continue;
                }
                let i = out.iter().position(|c| eq_ignore_case(&c.name, name)).unwrap_or_else(|| {
                    out.push(CastMember {
                        name: caps(name).into_owned(),
                        lines: 0,
                        words: 0,
                        scenes: Vec::new(),
                        first: p.id,
                    });
                    out.len() - 1
                });
                out[i].lines += 1;
                match out[i].scenes.last_mut() {
                    Some((s, n)) if *s == scene => *n += 1,
                    _ => out[i].scenes.push((scene, 1)),
                }
                now = Some(i);
            }
            Element::Dialogue => {
                if let Some(i) = now {
                    out[i].words += words(&p.text) as u32;
                }
            }
            Element::Parenthetical => {}
            _ => now = None,
        }
    }
    out.sort_by_key(|c| std::cmp::Reverse(c.lines));
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tests::script;
    use Element::*;

    #[test]
    fn counts_speeches_words_and_scenes() {
        let s = script(&[
            (SceneHeading, "INT. LIGHTHOUSE - NIGHT"),
            (Character, "Aina"),
            (Dialogue, "Pak Man, is the big lamp dead?"),
            (Character, "PAK MAN"),
            (Parenthetical, "(without turning)"),
            (Dialogue, "Not yet."),
            (SceneHeading, "EXT. JETTY - DAWN"),
            (Character, "PAK MAN (O.S.)"),
            (Dialogue, "Aina!"),
        ]);
        let c = cast(&s);
        assert_eq!((c[0].name.as_str(), c[0].lines, c[0].words), ("PAK MAN", 2, 3));
        assert_eq!(c[0].scenes, [(s[0].id, 1), (s[6].id, 1)]);
        assert_eq!((c[1].name.as_str(), c[1].words, c[1].first), ("AINA", 7, s[1].id));
        assert!(cast(&[]).is_empty());
    }
}
