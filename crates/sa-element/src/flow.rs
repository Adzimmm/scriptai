use sa_model::Element;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AfterReturn {
    /// Start a new paragraph of this Element (or split, when the cursor is inside the text).
    New(Element),
    /// The line is empty: open the Element Menu.
    Menu,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AfterTab {
    /// The line has text: start a new paragraph of this Element.
    New(Element),
    /// The line is empty: change it to this Element.
    Become(Element),
    /// Scene Heading with text: go to its next part (INT., place, time); after the time, a new Action.
    HeadingPart,
}

/// The Return column of the table (blueprint, section 6).
pub fn after_return(e: Element, blank: bool) -> AfterReturn {
    use Element::*;
    if blank {
        return AfterReturn::Menu;
    }
    AfterReturn::New(match e {
        SceneHeading | Action | Dialogue | Shot | OnScreenText => Action,
        Character | Parenthetical => Dialogue,
        Transition => SceneHeading,
        General => General,
    })
}

/// The Tab columns of the table.
pub fn after_tab(e: Element, blank: bool) -> AfterTab {
    use Element::*;
    let to = match (e, blank) {
        (SceneHeading, false) => return AfterTab::HeadingPart,
        (SceneHeading, true) => Action,
        (Action, _) => Character,
        (Character, false) => Parenthetical,
        (Character, true) => Transition,
        (Parenthetical, _) => Dialogue,
        (Dialogue, _) => Parenthetical,
        (Transition, _) => SceneHeading,
        (Shot, _) => Action,
        (OnScreenText, _) => Character,
        (General, _) => Action,
    };
    if blank { AfterTab::Become(to) } else { AfterTab::New(to) }
}

/// The Element a line turns into while it is typed: "int. " at the start of an Action makes a Scene Heading, and a
/// whole line such as "CUT TO:" a Transition. None = leave it.
pub fn recognise(e: Element, text: &str) -> Option<Element> {
    if e != Element::Action {
        return None;
    }
    let start = text.trim_start().as_bytes();
    let heading = ["int. ", "ext. ", "int./ext. ", "ext./int. ", "int/ext. ", "i/e. ", "e/i. "]
        .iter()
        .any(|h| start.get(..h.len()).is_some_and(|s| s.eq_ignore_ascii_case(h.as_bytes())));
    if heading {
        return Some(Element::SceneHeading);
    }
    // capitals only: "Dia pergi ke pintu, then to:" is still a sentence
    let line = text.trim();
    let capitals = !line.chars().any(char::is_lowercase);
    let transition = matches!(line, "FADE OUT." | "FADE IN:") || line.ends_with(" TO:");
    (capitals && transition).then_some(Element::Transition)
}

#[cfg(test)]
mod tests {
    use super::*;
    use Element::*;

    #[test]
    fn every_cell_of_the_table() {
        let new = AfterReturn::New;
        let (n, b) = (AfterTab::New, AfterTab::Become);
        let table = [
            (SceneHeading, new(Action), AfterTab::HeadingPart, b(Action)),
            (Action, new(Action), n(Character), b(Character)),
            (Character, new(Dialogue), n(Parenthetical), b(Transition)),
            (Parenthetical, new(Dialogue), n(Dialogue), b(Dialogue)),
            (Dialogue, new(Action), n(Parenthetical), b(Parenthetical)),
            (Transition, new(SceneHeading), n(SceneHeading), b(SceneHeading)),
            (Shot, new(Action), n(Action), b(Action)),
            (OnScreenText, new(Action), n(Character), b(Character)),
            (General, new(General), n(Action), b(Action)),
        ];
        for (e, ret, full, empty) in table {
            assert_eq!(after_return(e, false), ret, "Return {e:?}");
            assert_eq!(after_return(e, true), AfterReturn::Menu, "Return, empty {e:?}");
            assert_eq!(after_tab(e, false), full, "Tab {e:?}");
            assert_eq!(after_tab(e, true), empty, "Tab, empty {e:?}");
        }
    }

    #[test]
    fn int_and_ext_make_a_scene_heading() {
        for t in ["int. ", "EXT. jetty", "Int./Ext. ", "i/e. kereta"] {
            assert_eq!(recognise(Action, t), Some(SceneHeading), "{t}");
        }
        for t in ["Internal memo", "exterior", "int.", "int ", "He said int. ", "é", "😀 int. ", ""] {
            assert_eq!(recognise(Action, t), None, "{t}");
        }
        assert_eq!(recognise(Dialogue, "int. "), None);
    }

    #[test]
    fn transitions_are_whole_capital_lines() {
        for t in ["CUT TO:", "FADE OUT.", "FADE IN:", "DISSOLVE TO:", "SMASH CUT TO:", "MATCH CUT TO:", "BALIK TO:"] {
            assert_eq!(recognise(Action, t), Some(Transition), "{t}");
        }
        for t in ["cut to:", "AINA walks TO:", "CUT TO", "TO:", "FADE OUT", "CUT TO: the jetty", "PINTU DIBUKA."] {
            assert_eq!(recognise(Action, t), None, "{t}");
        }
        assert_eq!(recognise(Dialogue, "CUT TO:"), None);
    }
}
