use crate::*;
use Element::{Action, Character, Dialogue, General, OnScreenText, Parenthetical, SceneHeading, Shot, Transition};
use sa_model::{Id, Paragraph};
use std::sync::Arc;
use std::time::Instant;

fn para(e: Element, text: &str) -> Para {
    Arc::new(Paragraph::new(Id(1), e, text))
}

fn script(ps: &[(Element, &str)]) -> Vec<Para> {
    ps.iter().map(|(e, t)| para(*e, t)).collect()
}

/// Text that fills exactly `n` lines of an Element, with no sentence end inside.
fn rows(e: Element, n: usize) -> String {
    let w = rule(e).width as usize;
    vec!["x".repeat(w); n].join(" ")
}

/// Empty Actions and one filler so that the next line drawn (after its spaces) would be row `row`.
fn fill_to(next: Element, row: u16) -> Vec<Para> {
    let used = row - rule(next).before;
    // each one-line Action after the first takes two rows
    let mut v = if used.is_multiple_of(2) {
        script(&[(Shot, &rows(Shot, 2)), (Action, "a")])
    } else {
        script(&[(Action, "a")])
    };
    let mut at = if used.is_multiple_of(2) { 4 } else { 1 };
    while at < used {
        v.push(para(Action, "a"));
        at += 2;
    }
    assert_eq!(at, used);
    assert_eq!(whole(&v).pages[0].lines.last().unwrap().row + 1, used);
    v
}

fn whole(paras: &[Para]) -> Layout {
    let l = Engine::new(paras).layout().clone();
    sound(paras, &l);
    l
}

/// `head` pushed so that its first line would be on `row`, then what follows.
fn at_row(row: u16, rest: &[(Element, &str)]) -> (Vec<Para>, usize, Layout) {
    let mut v = fill_to(rest[0].0, row);
    let n = v.len();
    v.extend(script(rest));
    let l = whole(&v);
    (v, n, l)
}

/// Lines of a paragraph on a page.
fn count(l: &Layout, page: usize, para: usize) -> usize {
    l.pages[page].lines.iter().filter(|x| x.para == para && x.kind == LineKind::Text).count()
}

/// Nothing lost or shown twice, rows in order, `starts` right.
fn sound(paras: &[Para], l: &Layout) {
    assert!(!l.pages.is_empty());
    assert_eq!(l.starts.len(), paras.len());
    let mut next = (0, 0); // paragraph and byte that must come next
    for (pg, page) in l.pages.iter().enumerate() {
        assert_eq!(page.label, (pg + 1).to_string());
        let mut row = None;
        for (n, x) in page.lines.iter().enumerate() {
            assert!(x.row < LINES && row.is_none_or(|r| r < x.row));
            row = Some(x.row);
            if x.kind != LineKind::Text {
                assert!(x.start == x.end && x.made.is_some());
                let place = if x.kind == LineKind::More { page.lines.len() - 1 } else { 0 };
                assert_eq!(n, place);
                continue;
            }
            if x.start == 0 {
                assert_eq!(l.starts[x.para], (pg as u32, n as u32));
            }
            assert_eq!((x.para, x.start), next);
            let text = &paras[x.para].text;
            let more = x.end > x.start && text[x.start..x.end].ends_with('\n');
            next = if x.end == text.len() && !more { (x.para + 1, 0) } else { (x.para, x.end) };
        }
        assert!(paras.is_empty() || page.lines.iter().any(|x| x.kind == LineKind::Text));
    }
    assert_eq!(next, (paras.len(), 0));
}

fn lines(text: &str, width: usize) -> Vec<&str> {
    breaks(text, width).into_iter().map(|(a, b)| &text[a..b]).collect()
}

#[test]
fn wrapping() {
    assert_eq!(lines("", 5), [""]);
    assert_eq!(lines("aaa bbb", 7), ["aaa bbb"]);
    assert_eq!(lines("aaa bbb", 5), ["aaa ", "bbb"]);
    assert_eq!(lines("aaaaa   bbb", 5), ["aaaaa   ", "bbb"]);
    assert_eq!(lines("aaaaa    ", 5), ["aaaaa    "]);
    assert_eq!(lines("a well-known", 8), ["a well-", "known"]);
    assert_eq!(lines("a well-known", 6), ["a ", "well-", "known"]);
    assert_eq!(lines("so - and -5", 9), ["so - and ", "-5"]);
    assert_eq!(lines("aaaa -5", 6), ["aaaa ", "-5"]);
    assert_eq!(lines("a bcdefghij", 4), ["a ", "bcde", "fghi", "j"]);
    assert_eq!(lines("ééé ééé", 3), ["ééé ", "ééé"]);
    assert_eq!(lines("“it’s” ok", 6), ["“it’s” ", "ok"]);
    assert_eq!(lines("aa\nbb", 5), ["aa\n", "bb"]);
    assert_eq!(lines("aaaaa\n\nb ccccc\n", 5), ["aaaaa\n", "\n", "b ", "ccccc\n", ""]);
    assert_eq!(lines("aaaaa  \nb", 5), ["aaaaa  \n", "b"]);
    // the family is 5 characters and stays whole
    assert_eq!(lines("aaa👨‍👩‍👧bb", 6), ["aaa", "👨‍👩‍👧b", "b"]);
    assert_eq!(breaks(&"w".repeat(10_000), 35).len(), 286);
    // a cluster wider than the line still ends
    let odd = format!("e{}", "\u{301}".repeat(100));
    assert!(breaks(&odd, 10).len() >= 10);
}

#[test]
fn page_holds_54_lines_and_drops_spaces_at_the_top() {
    let v = vec![para(Action, "a"); 28];
    let l = whole(&v);
    assert_eq!(l.pages[0].lines.len(), 27);
    assert_eq!((l.pages.len(), l.pages[1].lines[0].row), (2, 0));
    assert_eq!(whole(&fill_to(Action, 54)).pages.len(), 1);
    assert_eq!(whole(&[]).pages.len(), 1);
    assert_eq!(whole(&script(&[(Action, "")])).pages[0].lines.len(), 1);
}

#[test]
fn heading_needs_two_lines_after_it() {
    for head in [SceneHeading, Shot] {
        let two = rows(Action, 2);
        // heading 50, space, action 52 and 53
        let (_, n, l) = at_row(50, &[(head, "EXT. JETTY - DAWN"), (Action, &two)]);
        assert_eq!((l.page_of(n), l.pages.len()), (0, 1));
        let (_, n, l) = at_row(51, &[(head, "EXT. JETTY - DAWN"), (Action, &two)]);
        assert_eq!((l.page_of(n), l.pages[1].lines[0].row), (1, 0));
        // a long Action after it is split
        let (_, n, l) = at_row(50, &[(head, "EXT. JETTY - DAWN"), (Action, &rows(Action, 6))]);
        assert_eq!((l.page_of(n), count(&l, 0, n + 1)), (0, 2));
        // 3 lines cannot be split 2 and 1
        let (_, n, l) = at_row(50, &[(head, "EXT. JETTY - DAWN"), (Action, &rows(Action, 3))]);
        assert_eq!(l.page_of(n), 1);
        // the last paragraph of the script may sit anywhere
        let (_, n, l) = at_row(53, &[(head, "EXT. JETTY - DAWN")]);
        assert_eq!(l.page_of(n), 0);
        // heading and shot move together
        let (_, n, l) = at_row(49, &[(head, "EXT. JETTY - DAWN"), (Shot, "ON THE LAMP"), (Action, &two)]);
        assert_eq!(l.page_of(n), 1);
    }
}

#[test]
fn action_splits_two_and_two() {
    for e in [Action, OnScreenText, General] {
        let (_, n, l) = at_row(51, &[(e, &rows(e, 4))]);
        assert_eq!((count(&l, 0, n), count(&l, 1, n)), (2, 2));
        let (_, n, l) = at_row(51, &[(e, &rows(e, 5))]);
        assert_eq!((count(&l, 0, n), count(&l, 1, n)), (3, 2));
        let (_, n, l) = at_row(51, &[(e, &rows(e, 3))]);
        assert_eq!(l.page_of(n), 0);
        let (_, n, l) = at_row(52, &[(e, &rows(e, 3))]);
        assert_eq!(l.page_of(n), 1);
        let (_, n, l) = at_row(53, &[(e, &rows(e, 9))]);
        assert_eq!(l.page_of(n), 1);
    }
}

#[test]
fn action_prefers_a_sentence_end() {
    let line = "x".repeat(60);
    let stop = format!("{}.”", "x".repeat(58));
    let with = |ends: &[usize], n: usize| {
        (0..n).map(|i| if ends.contains(&i) { stop.clone() } else { line.clone() }).collect::<Vec<_>>().join(" ")
    };
    // room for 6 of 10 lines
    let kept = |ends: &[usize]| {
        let (_, n, l) = at_row(48, &[(Action, &with(ends, 10))]);
        count(&l, 0, n)
    };
    assert_eq!(kept(&[]), 6);
    assert_eq!(kept(&[3]), 4);
    assert_eq!(kept(&[2, 3]), 4);
    assert_eq!(kept(&[1]), 2);
    // one line alone is not allowed, sentence or not
    assert_eq!(kept(&[0]), 6);
}

#[test]
fn a_cue_keeps_its_dialogue() {
    let d = |n| rows(Dialogue, n);
    // the whole Dialogue is shorter than two lines
    let (_, n, l) = at_row(52, &[(Character, "AINA"), (Dialogue, "Yes.")]);
    assert_eq!(l.page_of(n), 0);
    let (_, n, l) = at_row(53, &[(Character, "AINA"), (Dialogue, "Yes.")]);
    assert_eq!(l.page_of(n), 1);
    // cue 50, two lines, (MORE) on 53
    let (_, n, l) = at_row(50, &[(Character, "AINA"), (Dialogue, &d(4))]);
    assert_eq!((count(&l, 0, n + 1), count(&l, 1, n + 1)), (2, 2));
    // no room for (MORE)
    let (_, n, l) = at_row(51, &[(Character, "AINA"), (Dialogue, &d(4))]);
    assert_eq!(l.page_of(n), 1);
    // three lines cannot be split
    let (_, n, l) = at_row(51, &[(Character, "AINA"), (Dialogue, &d(3))]);
    assert_eq!(l.page_of(n), 1);
    // a cue with no Dialogue is not left alone either
    let (_, n, l) = at_row(53, &[(Character, "AINA"), (Action, "She waits.")]);
    assert_eq!(l.page_of(n), 1);
}

#[test]
fn more_and_contd() {
    // the blueprint's example: 6 lines, room for 4 of which one is (MORE)
    let (v, n, l) = at_row(49, &[(Character, "Pak Man (V.O.)"), (Dialogue, &rows(Dialogue, 6))]);
    assert_eq!((count(&l, 0, n + 1), count(&l, 1, n + 1)), (3, 3));
    let more = l.pages[0].lines.last().unwrap();
    assert_eq!((more.row, more.col, &more.kind, more.para), (53, 20, &LineKind::More, n + 1));
    assert_eq!((more.made.as_deref(), more.start), (Some("(MORE)"), 108));
    let contd = &l.pages[1].lines[0];
    assert_eq!((contd.row, contd.col, &contd.kind, contd.para), (0, 20, &LineKind::Contd, n + 1));
    assert_eq!((contd.made.as_deref(), contd.start), (Some("PAK MAN (CONT'D)"), 108));
    assert_eq!(l.pages[1].lines[1].row, 1);
    round_trip(&v, &l);
    // the writer's own (CONT'D) is not doubled
    let (_, _, l) = at_row(49, &[(Character, "ZUL (CONT'D)"), (Dialogue, &rows(Dialogue, 6))]);
    assert_eq!(l.pages[1].lines[0].made.as_deref(), Some("ZUL (CONT'D)"));
    // a very long name stays on one line
    let (_, _, l) = at_row(48, &[(Character, &"n".repeat(40)), (Dialogue, &rows(Dialogue, 6))]);
    let made = l.pages[1].lines[0].made.clone().unwrap();
    assert!(made.chars().count() == 37 && made.ends_with("… (CONT'D)"));
    // with nobody to name there is nothing to add
    let (_, n, l) = at_row(49, &[(Dialogue, &rows(Dialogue, 9))]);
    assert_eq!((count(&l, 0, n), l.pages[1].lines[0].kind.clone()), (5, LineKind::Text));
}

#[test]
fn a_parenthetical_is_not_left_at_the_bottom() {
    let two = rows(Dialogue, 2);
    let speech = [(Character, "AINA"), (Dialogue, &*two), (Parenthetical, "(quietly)"), (Dialogue, &*two)];
    // cue 49, dialogue 50 and 51, parenthetical 52, 53: it goes over with a (MORE) before it
    let (_, n, l) = at_row(49, &speech);
    assert_eq!((l.page_of(n), l.page_of(n + 1), l.page_of(n + 2)), (0, 0, 1));
    let (more, contd) = (l.pages[0].lines.last().unwrap(), &l.pages[1].lines[0]);
    assert_eq!((&more.kind, more.para, more.row), (&LineKind::More, n + 1, 52));
    assert_eq!((contd.made.as_deref(), contd.para), (Some("AINA (CONT'D)"), n + 2));
    // and all of it stays when it fits
    let (_, _, l) = at_row(48, &speech);
    assert_eq!(l.pages.len(), 1);
    // right after the cue it takes the cue along
    let (_, n, l) = at_row(51, &[(Character, "AINA"), (Parenthetical, "(quietly)"), (Dialogue, &two)]);
    assert_eq!(l.page_of(n), 1);
}

#[test]
fn a_transition_is_not_alone_at_the_top() {
    let (_, n, l) = at_row(51, &[(Action, &rows(Action, 2)), (Transition, "CUT TO:"), (Action, "a")]);
    assert_eq!((l.page_of(n), l.page_of(n + 1), l.pages[1].lines[2].row), (1, 1, 3));
    // only the last two lines of a longer Action move
    let (_, n, l) = at_row(48, &[(Action, &rows(Action, 6)), (Transition, "CUT TO:")]);
    assert_eq!((count(&l, 0, n), count(&l, 1, n), l.page_of(n + 1)), (4, 2, 1));
    // the end of a speech moves with a (CONT'D)
    let (_, n, l) = at_row(47, &[(Character, "ZUL"), (Dialogue, &rows(Dialogue, 6)), (Transition, "CUT TO:")]);
    assert_eq!((count(&l, 0, n + 1), count(&l, 1, n + 1), l.page_of(n + 2)), (4, 2, 1));
    // it fits on the last line
    let (_, n, l) = at_row(53, &[(Transition, "CUT TO:")]);
    assert_eq!((l.page_of(n), l.pages[0].lines.last().unwrap().col), (0, 53));
}

#[test]
fn what_cannot_be_kept_together_is_split_by_force() {
    for e in Element::PICK.into_iter().chain([General]) {
        for text in ["", "AINA", "(", &"w".repeat(10_000), &" ".repeat(10_000), &rows(e, 200)] {
            for n in [1, 2, 300] {
                if n * text.len() < 100_000 {
                    whole(&vec![para(e, text); n]);
                }
            }
        }
    }
    let l = whole(&vec![para(Character, "AINA"); 270]);
    assert_eq!(l.pages.len(), 10);
}

/// Every cursor position is drawn at a place that a click there gives back.
fn round_trip(paras: &[Para], l: &Layout) {
    for (i, p) in paras.iter().enumerate() {
        for at in p.text.grapheme_indices(true).map(|g| g.0).chain([p.text.len()]) {
            let pos = Pos::new(i, at);
            let to = l.place(paras, pos);
            let line = &l.pages[to.page].lines[to.line];
            assert!(line.kind == LineKind::Text && line.para == i && line.row == to.row);
            assert_eq!(l.hit(paras, to.page, f32::from(to.row) + 0.5, f32::from(to.col)), pos);
        }
    }
}

#[test]
fn place_and_hit_are_inverses() {
    let long = "The old well-known lamp — “Pak Man’s” — has never gone out, é 👨‍👩‍👧 not once.   ".repeat(9);
    let word = "é👨‍👩‍👧w".repeat(60);
    let all: Vec<(Element, &str)> = Element::PICK
        .into_iter()
        .chain([General, Character, Dialogue, Dialogue])
        .flat_map(|e| [(e, &*long), (e, "\nLampu\n\ntu é.\n"), (e, ""), (e, &*word), (e, "Lampu tu.")])
        .collect();
    let v = script(&all);
    let l = whole(&v);
    assert!(l.pages.iter().any(|p| p.lines[0].kind == LineKind::Contd));
    round_trip(&v, &l);
    // far outside the text: the nearest place on the same line
    let v = script(&[(Action, &rows(Action, 2))]);
    let l = whole(&v);
    assert_eq!(l.hit(&v, 9, -5.0, -5.0), Pos::new(0, 0));
    assert_eq!(l.hit(&v, 0, 0.5, 500.0), Pos::new(0, 60));
    assert_eq!(l.hit(&v, 0, 99.0, 500.0), Pos::new(0, 121));
}

struct Lcg(u64);

impl Lcg {
    fn below(&mut self, n: usize) -> usize {
        self.0 = self.0.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1_442_695_040_888_963_407);
        ((self.0 >> 33) as usize) % n.max(1)
    }
    fn text(&mut self) -> String {
        const WORDS: [&str; 12] = [
            "lamp",
            "tide.",
            "well-known",
            "é",
            "never",
            "“out”?\n",
            "👨‍👩‍👧",
            "a",
            "the",
            "jetty,",
            "- ",
            "Pulauxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxx",
        ];
        let n = match self.below(10) {
            0 => 0,
            1..=5 => self.below(8),
            6..=8 => self.below(60),
            _ => self.below(400),
        };
        (0..n).map(|_| WORDS[self.below(12)]).collect::<Vec<_>>().join(" ")
    }
    fn element(&mut self) -> Element {
        const MANY: [Element; 14] = [
            Action,
            Action,
            Character,
            Character,
            Character,
            Dialogue,
            Dialogue,
            Dialogue,
            Dialogue,
            Parenthetical,
            SceneHeading,
            Transition,
            Shot,
            General,
        ];
        MANY[self.below(14)]
    }
    fn paras(&mut self, most: usize) -> Vec<Para> {
        (0..self.below(most + 1)).map(|_| self.one()).collect()
    }
    fn one(&mut self) -> Para {
        let e = self.element();
        let text =
            if e == Character { ["AINA", "pak man (V.O.)", "ZUL", ""][self.below(4)].into() } else { self.text() };
        para(e, &text)
    }
}

fn shows(paras: &[Para], page: &Page) -> Vec<String> {
    page.lines.iter().map(|l| paras[l.para].shown()[l.start..l.end].to_string()).collect()
}

#[test]
fn random_edits_equal_a_full_layout() {
    let mut skipped = 0;
    for seed in 0..5 {
        let mut r = Lcg(seed * 7919 + 1);
        let mut v = r.paras(160);
        let mut e = Engine::new(&v);
        for step in 0..400 {
            let at = r.below(v.len());
            let edits: Vec<(usize, usize, Vec<Para>)> = match r.below(if v.is_empty() { 1 } else { 9 }) {
                0 => vec![(at, 0, r.paras(6))],
                1 => vec![(at, r.below(6).min(v.len() - at), Vec::new())],
                // typing, or the same length again
                2..=4 => {
                    let mut t = v[at].text.clone();
                    let c = t.grapheme_indices(true).map(|g| g.0).chain([t.len()]).collect::<Vec<_>>();
                    let i = r.below(c.len());
                    if r.below(2) == 0 {
                        t.insert_str(c[i], ["b", " ", "é", "-", "\n"][r.below(5)]);
                    } else if i + 1 < c.len() {
                        t.replace_range(c[i]..c[i + 1], if r.below(2) == 0 { "" } else { "q" });
                    }
                    vec![(at, 1, vec![para(v[at].element, &t)])]
                }
                5 => {
                    let t = &v[at].text;
                    let mid = t.char_indices().map(|c| c.0).nth(r.below(t.chars().count())).unwrap_or(0);
                    vec![(at, 1, vec![para(v[at].element, &t[..mid]), para(r.element(), &t[mid..])])]
                }
                6 if at + 1 < v.len() => {
                    let t = format!("{}{}", v[at].text, v[at + 1].text);
                    vec![(at, 2, vec![para(v[at].element, &t)])]
                }
                7 => vec![(at, 1, vec![para(r.element(), &v[at].text)])],
                _ => {
                    let n = (r.below(20) + 1).min(v.len() - at);
                    let block = v[at..at + n].to_vec();
                    vec![(at, n, Vec::new()), (r.below(v.len() - n + 1), 0, block)]
                }
            };
            for (at, removed, new) in edits {
                let (old, before) = (e.layout().clone(), v.clone());
                let inserted = new.len();
                v.splice(at..at + removed, new);
                let changed = e.splice(&v, at, removed, inserted);
                let full = Engine::new(&v);
                assert!(e.layout() == full.layout(), "seed {seed} step {step}");
                sound(&v, e.layout());
                let pages = &e.layout().pages;
                assert!(changed.start <= changed.end && changed.end <= pages.len());
                for i in (0..pages.len()).filter(|i| !changed.contains(i)) {
                    assert!(pages[i] == old.pages[i], "seed {seed} step {step} page {i}");
                    assert_eq!(shows(&v, &pages[i]), shows(&before, &old.pages[i]));
                    skipped += 1;
                }
            }
        }
    }
    assert!(skipped > 3_000, "it lays out too much: only {skipped} pages were left alone");
}

/// A script a person could have written: no block is longer than a page, so no rule has to give way.
fn natural(r: &mut Lcg, paras: usize) -> Vec<Para> {
    let mut v = Vec::new();
    let words = |r: &mut Lcg, n: usize| {
        let n = r.below(n) + 1;
        (0..n)
            .map(|_| ["the lamp", "never", "goes", "out.", "on the jetty", "tonight"][r.below(6)])
            .collect::<Vec<_>>()
            .join(" ")
    };
    while v.len() < paras {
        v.push(para(SceneHeading, "INT. RUMAH API - NIGHT"));
        for _ in 0..r.below(8) + 1 {
            let n = if r.below(6) == 0 { 90 } else { 25 };
            v.push(para(Action, &words(r, n)));
            for _ in 0..r.below(5) {
                v.push(para(Character, ["AINA", "PAK MAN (O.S.)", "ZUL"][r.below(3)]));
                if r.below(4) == 0 {
                    v.push(para(Parenthetical, "(quietly)"));
                }
                v.push(para(Dialogue, &words(r, 30)));
                if r.below(6) == 0 {
                    v.push(para(Parenthetical, "(beat)"));
                    v.push(para(Dialogue, &words(r, 30)));
                }
            }
        }
        if r.below(3) == 0 {
            v.push(para(Transition, "CUT TO:"));
        }
    }
    v
}

#[test]
fn every_page_of_a_natural_script_keeps_the_rules() {
    for seed in 0..40 {
        let v = natural(&mut Lcg(seed), 400);
        let l = whole(&v);
        for w in l.pages.windows(2) {
            let text = |p: &Page| p.lines.iter().filter(|x| x.kind == LineKind::Text).cloned().collect::<Vec<_>>();
            let (up, down) = (text(&w[0]), text(&w[1]));
            let (a, b) = (up.last().unwrap(), &down[0]);
            let (ea, eb) = (v[a.para].element, v[b.para].element);
            assert!(!matches!(ea, SceneHeading | Character | Parenthetical) && eb != Transition);
            let (more, contd) = (w[0].lines.last().unwrap(), &w[1].lines[0]);
            let split = eb.is_speech() && eb != Character;
            assert_eq!((more.kind == LineKind::More, contd.kind == LineKind::Contd), (split, split));
            if a.para == b.para {
                assert!(up.iter().filter(|x| x.para == a.para).count() >= 2);
                assert!(down.iter().filter(|x| x.para == a.para).count() >= 2);
            }
        }
    }
}

/// `cargo test --release -p sa-page -- --ignored --nocapture`
#[test]
#[ignore = "prints timings"]
fn speed() {
    let mut r = Lcg(5);
    let mut v = natural(&mut r, 3000);
    while Engine::new(&v).layout().pages.len() < 120 {
        v.extend(natural(&mut r, 100));
    }
    let t = Instant::now();
    let mut pages = 0;
    for _ in 0..50 {
        pages = Engine::new(&v).layout().pages.len();
    }
    println!("{} paragraphs, {pages} pages, from scratch: {:?}", v.len(), t.elapsed() / 50);
    let mut e = Engine::new(&v);
    let mut times = Vec::new();
    for _ in 0..3000 {
        let at = r.below(v.len());
        let t = format!("{}e", v[at].text);
        v[at] = para(v[at].element, &t);
        let t = Instant::now();
        e.splice(&v, at, 1, 1);
        times.push(t.elapsed());
    }
    times.sort();
    println!("one letter: middle {:?}, 99% {:?}, worst {:?}", times[1500], times[2970], times[2999]);
    let mut times = Vec::new();
    for _ in 0..1000 {
        let at = r.below(v.len());
        v.insert(at, para(Action, ""));
        let t = Instant::now();
        e.splice(&v, at, 0, 1);
        times.push(t.elapsed());
        v.remove(at);
        e.splice(&v, at, 1, 0);
    }
    times.sort();
    println!("a new paragraph: middle {:?}, worst {:?}", times[500], times[999]);
}
