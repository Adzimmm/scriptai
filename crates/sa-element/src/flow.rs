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

/// The Element a line turns into while it is typed: "int. " at the start of an Action makes a Scene Heading.
/// None = leave it. STUB.
pub fn recognise(e: Element, text: &str) -> Option<Element> {
    let t = text.trim_start().to_lowercase();
    let head = ["int. ", "ext. ", "int./ext. ", "i/e. ", "ext./int. "].iter().any(|h| t.starts_with(h));
    (e == Element::Action && head).then_some(Element::SceneHeading)
}
