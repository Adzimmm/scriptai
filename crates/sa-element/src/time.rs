use sa_model::{Element, Para, words};

/// Time Estimate in seconds for some paragraphs. Dialogue: 150 words a minute. Action and Shot: 1 page (54 lines) a
/// minute, 60 letters a line. On-Screen Text: 3 words a second, at least 2 seconds. Assumptions, to be adjusted.
pub fn seconds(paras: &[Para]) -> f32 {
    paras
        .iter()
        .map(|p| match p.element {
            Element::Dialogue => words(&p.text) as f32 * 60.0 / 150.0,
            Element::Action | Element::Shot | Element::General if !p.is_blank() => {
                (p.text.chars().count() as f32 / 60.0).ceil() * 60.0 / 54.0
            }
            Element::OnScreenText if !p.is_blank() => (words(&p.text) as f32 / 3.0).max(2.0),
            _ => 0.0,
        })
        .sum()
}

/// "4:50", "1:02:05".
pub fn clock(seconds: f32) -> String {
    let s = seconds.round().max(0.0) as u32;
    if s >= 3600 {
        format!("{}:{:02}:{:02}", s / 3600, s / 60 % 60, s % 60)
    } else {
        format!("{}:{:02}", s / 60, s % 60)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use sa_model::{Id, Paragraph};
    use std::sync::Arc;

    fn one(e: Element, t: &str) -> f32 {
        seconds(&[Arc::new(Paragraph::new(Id(1), e, t))])
    }

    fn near(a: f32, b: f32) {
        assert!((a - b).abs() < 0.001, "{a} != {b}");
    }

    #[test]
    fn dialogue_is_150_words_a_minute() {
        near(one(Element::Dialogue, &"lampu ".repeat(150)), 60.0);
        near(one(Element::Dialogue, "Not yet. She's just tired."), 2.0);
    }

    #[test]
    fn action_is_a_page_a_minute() {
        let line = 60.0 / 54.0;
        for e in [Element::Action, Element::Shot, Element::General] {
            near(one(e, "a"), line);
            near(one(e, &"é".repeat(60)), line);
            near(one(e, &"é".repeat(61)), 2.0 * line);
            near(one(e, &"a".repeat(60 * 54)), 60.0);
            near(one(e, "  "), 0.0);
        }
    }

    #[test]
    fn on_screen_text_is_3_words_a_second_and_at_least_2_seconds() {
        near(one(Element::OnScreenText, "Sold out"), 2.0);
        near(one(Element::OnScreenText, &"beli ".repeat(12)), 4.0);
        near(one(Element::OnScreenText, ""), 0.0);
    }

    #[test]
    fn other_lines_take_no_time_and_an_empty_script_none() {
        for e in [Element::SceneHeading, Element::Character, Element::Parenthetical, Element::Transition] {
            near(one(e, "INT. LIGHTHOUSE - NIGHT"), 0.0);
        }
        near(seconds(&[]), 0.0);
    }

    #[test]
    fn clock_text() {
        assert_eq!(clock(0.0), "0:00");
        assert_eq!(clock(290.4), "4:50");
        assert_eq!(clock(3725.0), "1:02:05");
        assert_eq!(clock(-3.0), "0:00");
    }
}
