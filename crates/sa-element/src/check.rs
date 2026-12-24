use crate::{cast, cue_name, heading};
use sa_model::{Element, Id, Para, caps, eq_ignore_case};

/// The five things Format Check looks for.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum IssueKind {
    CharacterWithoutDialogue,
    HeadingWithoutIntExt,
    HeadingWithoutTime,
    EmptyParagraph,
    NamesAlmostSame,
}

impl IssueKind {
    pub const ALL: [IssueKind; 5] = [
        IssueKind::CharacterWithoutDialogue,
        IssueKind::HeadingWithoutIntExt,
        IssueKind::HeadingWithoutTime,
        IssueKind::EmptyParagraph,
        IssueKind::NamesAlmostSame,
    ];
    /// English, for `tr()`.
    pub fn name(self) -> &'static str {
        match self {
            IssueKind::CharacterWithoutDialogue => "Character with no Dialogue",
            IssueKind::HeadingWithoutIntExt => "Scene Heading without INT. or EXT.",
            IssueKind::HeadingWithoutTime => "Scene Heading without a time",
            IssueKind::EmptyParagraph => "Empty paragraphs",
            IssueKind::NamesAlmostSame => "Names almost the same",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Issue {
    pub kind: IssueKind,
    /// The paragraph to jump to.
    pub para: Id,
    /// The name or heading itself: "ZUL", "AINA / AINNA".
    pub detail: String,
}

/// The list in the order of [`IssueKind::ALL`], then script order.
pub fn check(paras: &[Para]) -> Vec<Issue> {
    if paras.iter().all(|p| p.is_blank()) {
        return Vec::new();
    }
    let issue = |kind, p: &Para, detail: String| Issue { kind, para: p.id, detail };
    let (mut silent, mut no_kind, mut no_time, mut empty) = (Vec::new(), Vec::new(), Vec::new(), Vec::new());
    for (i, p) in paras.iter().enumerate() {
        if p.is_blank() {
            // the line the writer is about to type on is not a mistake
            let waiting = i + 1 == paras.len() && i > 0 && !paras[i - 1].is_blank();
            if !waiting {
                empty.push(issue(IssueKind::EmptyParagraph, p, String::new()));
            }
            continue;
        }
        match p.element {
            Element::Character if !has_dialogue(&paras[i + 1..]) => {
                let name = caps(cue_name(&p.text)).into_owned();
                silent.push(issue(IssueKind::CharacterWithoutDialogue, p, name));
            }
            Element::SceneHeading => {
                let text = p.text.trim();
                if eq_ignore_case(text, "omitted") || p.scene.as_ref().is_some_and(|s| s.omitted) {
                    continue;
                }
                let h = heading(&p.text);
                if h.kind.is_empty() {
                    no_kind.push(issue(IssueKind::HeadingWithoutIntExt, p, caps(text).into_owned()));
                }
                if h.time.is_empty() {
                    no_time.push(issue(IssueKind::HeadingWithoutTime, p, caps(text).into_owned()));
                }
            }
            _ => {}
        }
    }
    [silent, no_kind, no_time, empty, alike_names(paras)].concat()
}

fn has_dialogue(after: &[Para]) -> bool {
    after
        .iter()
        .take_while(|p| matches!(p.element, Element::Parenthetical | Element::Dialogue))
        .any(|p| p.element == Element::Dialogue && !p.is_blank())
}

fn alike_names(paras: &[Para]) -> Vec<Issue> {
    // most speeches first, so the second of a pair is the rarer one
    let names = cast(paras);
    let mut found: Vec<(usize, usize, Issue)> = Vec::new();
    for (i, a) in names.iter().enumerate() {
        for (j, b) in names.iter().enumerate().skip(i + 1) {
            if alike(&a.name, &b.name) {
                let at = paras.iter().position(|p| p.id == b.first).unwrap_or(0);
                let detail = format!("{} / {}", a.name, b.name);
                found.push((
                    at,
                    i * names.len() + j,
                    Issue { kind: IssueKind::NamesAlmostSame, para: b.first, detail },
                ));
            }
        }
    }
    found.sort_by_key(|f| (f.0, f.1));
    found.into_iter().map(|f| f.2).collect()
}

fn alike(a: &str, b: &str) -> bool {
    let letters = |s: &str| -> String {
        s.chars().filter(|c| !c.is_whitespace() && !matches!(c, '.' | '-' | '–' | '—')).map(plain).collect()
    };
    let (x, y) = (letters(a), letters(b));
    if x == y {
        return true;
    }
    // "BOY 1" and "BOY 2" are two people on purpose
    let unnumbered = |s: &str| s.chars().filter(|c| !c.is_numeric()).collect::<String>();
    if unnumbered(&x) == unnumbered(&y) {
        return false;
    }
    let long = |s: &str| s.chars().filter(|c| c.is_alphanumeric()).count() >= 4;
    long(a) && long(b) && one_edit(a, b)
}

fn plain(c: char) -> char {
    if c == '’' { '\'' } else { c }
}

/// One letter added, dropped or changed, or two neighbours swapped.
fn one_edit(a: &str, b: &str) -> bool {
    let (mut a, mut b): (Vec<char>, Vec<char>) = (a.chars().map(plain).collect(), b.chars().map(plain).collect());
    if a.len() > b.len() {
        std::mem::swap(&mut a, &mut b);
    }
    let same = a.iter().zip(&b).take_while(|(x, y)| x == y).count();
    let (a, b) = (&a[same..], &b[same..]);
    match b.len() - a.len() {
        0 => !a.is_empty() && (a[1..] == b[1..] || (a.len() > 1 && a[0] == b[1] && a[1] == b[0] && a[2..] == b[2..])),
        1 => a == &b[1..],
        _ => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tests::script;
    use Element::*;
    use IssueKind::*;

    fn found(lines: &[(Element, &str)]) -> Vec<(IssueKind, u64, String)> {
        check(&script(lines)).into_iter().map(|i| (i.kind, i.para.0, i.detail)).collect()
    }

    fn speakers(names: &[&str]) -> Vec<(IssueKind, u64, String)> {
        let lines: Vec<_> = names.iter().flat_map(|n| [(Character, *n), (Dialogue, "Ya.")]).collect();
        found(&lines)
    }

    #[test]
    fn a_clean_script_and_an_empty_one() {
        assert_eq!(found(&[]), []);
        assert_eq!(found(&[(Action, "")]), []);
        assert_eq!(found(&[(Action, ""), (Action, " ")]), []);
        let clean = [
            (SceneHeading, "INT. LIGHTHOUSE - NIGHT"),
            (Action, "Rain."),
            (Character, "AINA"),
            (Parenthetical, "(softly)"),
            (Dialogue, "Pak Man?"),
            (Action, ""),
        ];
        assert_eq!(found(&clean), []);
    }

    #[test]
    fn character_with_no_dialogue() {
        let got = found(&[
            (Character, "Zul"),
            (Action, "He waves."),
            (Character, "AINA (O.S.)"),
            (Parenthetical, "(beat)"),
            (Character, "PAK MAN"),
            (Dialogue, "Ya."),
        ]);
        assert_eq!(got, [(CharacterWithoutDialogue, 1, "ZUL".into()), (CharacterWithoutDialogue, 3, "AINA".into())]);
    }

    #[test]
    fn headings_and_order_of_kinds() {
        let got = found(&[
            (Action, ""),
            (SceneHeading, "rumah api - malam"),
            (SceneHeading, "INT. LAMP ROOM"),
            (SceneHeading, "I/E. KERETA - SENJA"),
            (SceneHeading, "OMITTED"),
            (Character, "ZUL"),
        ]);
        assert_eq!(
            got,
            [
                (CharacterWithoutDialogue, 6, "ZUL".into()),
                (HeadingWithoutIntExt, 2, "RUMAH API - MALAM".into()),
                (HeadingWithoutTime, 3, "INT. LAMP ROOM".into()),
                (EmptyParagraph, 1, String::new()),
            ]
        );
    }

    #[test]
    fn empty_paragraphs() {
        let got = found(&[(Action, "a"), (Dialogue, ""), (Action, "b"), (Action, ""), (Action, "")]);
        assert_eq!(got.iter().map(|g| g.1).collect::<Vec<_>>(), [2, 4, 5]);
    }

    #[test]
    fn names_almost_the_same() {
        let got = speakers(&["AINNA", "AINA", "AINA"]);
        assert_eq!(got, [(NamesAlmostSame, 1, "AINA / AINNA".into())]);
        for pair in [["AMIR", "AMIT"], ["AMIR", "AMRI"], ["PAK MAN", "PAKMAN"], ["DR. LIM", "DR LIM"], ["A-LI", "ALI"]]
        {
            assert_eq!(speakers(&pair).len(), 1, "{pair:?}");
        }
        for pair in [["ALI", "ALIA"], ["ZUL", "ZAL"], ["BOY 1", "BOY 2"], ["POLIS 1", "POLIS 12"], ["AINA", "AMIN"]] {
            assert_eq!(speakers(&pair), [], "{pair:?}");
        }
        // script order of the line pointed at
        let got = speakers(&["SITI", "SITI", "ZAIDI", "ZAIDI", "ZAIDY", "SITY"]);
        assert_eq!(got.iter().map(|g| g.2.as_str()).collect::<Vec<_>>(), ["ZAIDI / ZAIDY", "SITI / SITY"]);
    }
}
