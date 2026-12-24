use unicode_segmentation::GraphemeCursor;

/// The lines of a text, `width` letters at most: byte ranges that cover it with no gap. Spaces at a break hang past
/// the width, so a line never starts with one (only the text itself can). A '\n' ends its line and belongs to it; after
/// a last '\n' comes an empty line.
pub fn breaks(text: &str, width: usize) -> Vec<(usize, usize)> {
    let width = width.max(1);
    let ascii = text.is_ascii();
    let mut out = Vec::with_capacity(if ascii { text.len() / width + 1 } else { 1 });
    let mut start = 0;
    for (end, _) in text.match_indices('\n') {
        wrap(&text[..end], start, width, ascii, &mut out);
        if let Some(last) = out.last_mut() {
            last.1 = end + 1;
        }
        start = end + 1;
    }
    wrap(text, start, width, ascii, &mut out);
    out
}

/// The lines from `start` to the end of `text`, which has no '\n' there. At least one.
fn wrap(text: &str, mut start: usize, width: usize, ascii: bool, out: &mut Vec<(usize, usize)>) {
    let bytes = text.as_bytes();
    loop {
        // the first letter that does not fit
        let full = if ascii {
            (start + width < text.len()).then_some(start + width)
        } else {
            text[start..].char_indices().nth(width).map(|(i, _)| start + i)
        };
        let Some(full) = full else { break };
        let cut = if bytes[full] == b' ' {
            full + bytes[full..].iter().take_while(|b| **b == b' ').count()
        } else {
            (start + 1..=full)
                .rev()
                .find(|&at| may_break(text, at))
                .unwrap_or_else(|| cut_word(text, start, full, ascii))
        };
        if cut >= text.len() {
            break;
        }
        out.push((start, cut));
        start = cut;
    }
    out.push((start, text.len()));
}

/// After a space, or after the hyphen of a "well-known" word (not after a dash that stands before a word).
fn may_break(text: &str, at: usize) -> bool {
    let bytes = text.as_bytes();
    match bytes[at - 1] {
        b' ' => true,
        b'-' => {
            text[at..].starts_with(char::is_alphanumeric)
                && text[..at].trim_end_matches('-').ends_with(|c: char| !c.is_whitespace())
        }
        _ => false,
    }
}

/// Where to cut a word that is longer than a line: at `full`, or before the emoji (or accented letter) it is inside.
fn cut_word(text: &str, start: usize, full: usize, ascii: bool) -> usize {
    if ascii {
        return full;
    }
    let mut c = GraphemeCursor::new(full, text.len(), true);
    if c.is_boundary(text, 0) == Ok(true) {
        return full;
    }
    match c.prev_boundary(text, 0) {
        Ok(Some(at)) if at > start => at,
        _ => full,
    }
}
