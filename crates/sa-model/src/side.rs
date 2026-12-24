use crate::{Id, PaperColor};
use serde::{Deserialize, Serialize};

/// Everything in a project that is not a paragraph. Swapped as a whole in a [`crate::Transaction`].
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Side {
    pub title_page: TitlePage,
    pub settings: Settings,
    pub characters: Vec<CharacterProfile>,
    pub cards: Vec<Card>,
    pub acts: Vec<Act>,
    pub items: Vec<BreakdownItem>,
    pub shots: Vec<Shot>,
    /// Top-level XML of the FDX file this script came from, to be written back.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub fdx: Option<String>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct TitlePage {
    pub title: String,
    pub writer: String,
    pub draft: String,
    pub date: String,
    pub phone: String,
    /// Drama Episode only: "1", "Episode 4: The Letter".
    pub episode: String,
}

impl TitlePage {
    pub fn is_empty(&self) -> bool {
        *self == TitlePage::default()
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Paper {
    #[default]
    A4,
    Letter,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Template {
    Film,
    Episode,
    Social,
    #[default]
    Blank,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    pub template: Template,
    pub paper: Paper,
    /// No text of this script may reach the AI.
    pub private: bool,
    /// The running time to stay under, in seconds.
    pub time_limit: Option<u32>,
    /// Scene numbers in both margins, on screen and in the PDF.
    pub scene_numbers: bool,
}

impl Default for Settings {
    fn default() -> Self {
        Settings { template: Template::Blank, paper: Paper::A4, private: false, time_limit: None, scene_numbers: true }
    }
}

/// Character Book. Matched to the script by `name`, ignoring capitals.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct CharacterProfile {
    pub id: Id,
    pub name: String,
    pub age: String,
    pub role: String,
    pub wants: String,
    pub fears: String,
    pub relations: String,
    pub sound: Vec<String>,
    pub dialect: String,
    pub calls: String,
    pub avoid: Vec<String>,
    /// Dialogue paragraphs that sound the most like them (at most 15).
    pub samples: Vec<Id>,
}

/// A free card on the Idea Board. Positions and sizes are in points on the board.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Card {
    pub id: Id,
    pub title: String,
    pub text: String,
    pub color: PaperColor,
    pub x: f32,
    pub y: f32,
    /// File name inside the project's media folder.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub picture: Option<String>,
    /// The scene it was sent to.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub scene: Option<Id>,
}

/// One block of the Act lane, in order.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Act {
    pub id: Id,
    pub name: String,
    pub text: String,
    /// Target length in pages.
    pub pages: f32,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
pub enum TagCategory {
    #[default]
    Props,
    Costume,
    Set,
    Sfx,
    Sound,
    Vehicles,
    Extras,
}

impl TagCategory {
    /// In number-key order, 1 to 7.
    pub const ALL: [TagCategory; 7] = [
        TagCategory::Props,
        TagCategory::Costume,
        TagCategory::Set,
        TagCategory::Sfx,
        TagCategory::Sound,
        TagCategory::Vehicles,
        TagCategory::Extras,
    ];
    pub fn name(self) -> &'static str {
        match self {
            TagCategory::Props => "Props",
            TagCategory::Costume => "Costume",
            TagCategory::Set => "Set",
            TagCategory::Sfx => "SFX",
            TagCategory::Sound => "Sound",
            TagCategory::Vehicles => "Vehicles",
            TagCategory::Extras => "Extras",
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct BreakdownItem {
    pub id: Id,
    pub category: TagCategory,
    pub name: String,
    pub quantity: String,
    pub status: String,
    pub notes: String,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Shot {
    pub id: Id,
    /// The scene (its Scene Heading's id). The shot's number is the scene's number and a letter, worked out.
    pub scene: Id,
    pub size: String,
    pub angle: String,
    pub movement: String,
    pub content: String,
    pub items: String,
    /// Suggested by the AI and checked by the writer.
    pub from_ai: bool,
}
