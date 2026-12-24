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
