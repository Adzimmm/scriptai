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
