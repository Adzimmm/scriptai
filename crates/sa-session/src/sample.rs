//! THE LAST LAMP, the made-up script every drawing and test uses.

use crate::Session;
use sa_model::Element::{self, *};
use sa_model::{PaperColor, Pos, Project, Settings, Side, Template, TitlePage};
use std::sync::Arc;

const TEXT: &[(Element, &str)] = &[
    (SceneHeading, "int. lighthouse - night"),
    (Action, "Rain hammers the windows. PAK MAN (61) pours oil into an old lantern. His hands shake."),
    (Action, "AINA (28) enters, soaking wet. Toolbox in her right hand."),
    (Character, "AINA"),
    (Dialogue, "Pak Man, is the big lamp dead?"),
    (Character, "PAK MAN"),
    (Parenthetical, "(without turning)"),
    (Dialogue, "Not yet. She's just tired."),
    (Action, "AINA puts down the toolbox. She looks up at the iron stairs spiraling to the top."),
    (Character, "AINA"),
    (Dialogue, "The office is sending people tomorrow morning. If she won't light, they close this place."),
    (Action, "PAK MAN stops pouring. Oil drips on the floor."),
    (Character, "PAK MAN"),
    (
        Dialogue,
        "They said that last year. And the year before. Every year somebody comes with a clipboard and a nice car, and every year the sea sends him home.",
    ),
    (Character, "AINA"),
    (Dialogue, "This one has a buyer."),
    (Action, "Silence. The rain. Somewhere above them, metal knocks against metal, slow, like a door nobody closed."),
    (Action, "She takes a torch from the wall and shakes it. The light comes, goes, comes back."),
    (Character, "AINA (CONT'D)"),
    (Dialogue, "I'm going up."),
    (Character, "PAK MAN"),
    (Dialogue, "In the morning. The stairs are wet."),
    (Character, "AINA"),
    (Parenthetical, "(already climbing)"),
    (Dialogue, "You always say in the morning."),
    (Shot, "CLOSE ON THE LOGBOOK"),
    (Action, "It lies open on the table. The last three pages are empty."),
    (OnScreenText, "Three nights earlier"),
    (Transition, "CUT TO:"),
    (SceneHeading, "ext. jetty - dawn"),
    (
        Action,
        "Fog. The sea is flat now, as if it had done nothing. ZUL (19) ties up a small blue boat. An envelope sticks out of his jacket.",
    ),
    (Action, "AINA walks down the jetty with two cups of coffee."),
    (Character, "ZUL"),
    (Dialogue, "Kak, the boat goes back at six. Don't be late."),
    (Character, "AINA"),
    (Dialogue, "You came all this way to tell me the time?"),
    (Character, "ZUL"),
    (Parenthetical, "(holding out the envelope)"),
    (Dialogue, "From the office."),
    (Action, "She does not take it. She knows what is in it."),
    (Character, "AINA"),
    (Dialogue, "That lamp has been dark for three nights."),
    (Character, "ZUL"),
    (Dialogue, "Kak, why didn't you say so last night?"),
    (Character, "AINA"),
    (Dialogue, "Because Pak Man has never told a lie in his life, and last night he told me one."),
    (Action, "ZUL looks up at the tower. The glass is grey. A gull sits where the light should be."),
    (Character, "ZUL"),
    (Dialogue, "If a ship had come…"),
    (Character, "AINA"),
    (Dialogue, "I know."),
    (SceneHeading, "int. lamp room - day"),
    (Action, "AINA has the panel open. Screws in a row on a cloth, smallest to largest."),
    (Character, "AINA"),
    (Dialogue, "Fuse is fine. Wiring is fine. So why won't you light?"),
    (Action, "PAK MAN appears at the door, out of breath. He is holding the logbook against his chest."),
    (Character, "PAK MAN"),
    (Dialogue, "Because I turned her off."),
    (Action, "AINA does not turn round. She puts down the screwdriver, very carefully, at the end of the row."),
    (Character, "AINA"),
    (Dialogue, "Three nights you left the sea dark?"),
    (Character, "PAK MAN"),
    (Dialogue, "I wanted to see who would come."),
    (Action, "He opens the logbook to the empty pages and gives it to her, with a pencil."),
    (Character, "PAK MAN"),
    (Dialogue, "Hold this. The main switch is at the back."),
    (Transition, "FADE OUT."),
];

impl Session {
    /// For tests and pictures only: 3 scenes, summaries and two notes, cursor in Scene 1.
    pub fn sample() -> Session {
        let mut p = Project::blank("sample");
        p.paras = TEXT.iter().map(|(e, t)| p.para(*e, *t)).collect();
        let title_page = TitlePage {
            title: "The Last Lamp".into(),
            writer: "Sofia".into(),
            draft: "Draft 2".into(),
            date: "24 December 2026".into(),
            phone: "012-555 0142".into(),
            ..Default::default()
        };
        let settings = Settings { template: Template::Film, time_limit: Some(900), ..Default::default() };
        p.side = Arc::new(Side { title_page, settings, ..Default::default() });
        let mut s = Session::new(p);
        let ids: Vec<_> = s.scenes().iter().map(|x| x.id).collect();
        for (id, t) in ids.into_iter().zip([
            "AINA arrives in the rain. PAK MAN will not admit the lamp is dead.",
            "ZUL arrives by boat. AINA admits the lamp has been dark for three nights.",
            "AINA opens the lamp panel and finds out why it died.",
        ]) {
            s.edit_scene(id, |i| i.summary = t.into());
        }
        for (words, note, color) in [
            ("an old lantern", "Lantern: borrow or buy?", PaperColor::Yellow),
            ("the boat goes back at six", "What time is the boat?", PaperColor::Blue),
        ] {
            let p = s.paras().iter().find(|p| p.text.contains(words)).expect("the sample has these words").clone();
            let at = p.text.find(words).unwrap_or(0);
            s.add_note_at(p.id, at, at + words.len(), note, color);
        }
        s.undo.clear();
        s.saved_revision = s.revision;
        s.place_cursor(Pos::new(8, 0), false);
        s
    }
}
