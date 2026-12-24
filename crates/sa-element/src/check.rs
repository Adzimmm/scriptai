use sa_model::{Id, Para};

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

/// STUB.
pub fn check(paras: &[Para]) -> Vec<Issue> {
    let _ = paras;
    Vec::new()
}
