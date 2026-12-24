use std::borrow::Cow;

/// Capitals that never move a byte offset: a letter is changed only when its capital is one character of the same
/// UTF-8 length. ("ß" stays "ß".)
pub fn caps(s: &str) -> Cow<'_, str> {
    if !s.chars().any(|c| up(c) != c) {
        return Cow::Borrowed(s);
    }
    Cow::Owned(s.chars().map(up).collect())
}

fn up(c: char) -> char {
    if c.is_ascii() {
        return c.to_ascii_uppercase();
    }
    let mut it = c.to_uppercase();
    match (it.next(), it.next()) {
        (Some(u), None) if u.len_utf8() == c.len_utf8() => u,
        _ => c,
    }
}

pub fn eq_ignore_case(a: &str, b: &str) -> bool {
    let (mut a, mut b) = (a.chars().flat_map(char::to_lowercase), b.chars().flat_map(char::to_lowercase));
    loop {
        match (a.next(), b.next()) {
            (None, None) => return true,
            (x, y) if x == y => {}
            _ => return false,
        }
    }
}

/// Accents typed as a letter plus a mark ("e" + "´", as PDFs and some web pages give them) become one letter, so that
/// each letter takes one place on the page. Use it on any text that comes from outside.
pub fn join_accents(s: &str) -> Cow<'_, str> {
    if s.is_ascii() { Cow::Borrowed(s) } else { icu_normalizer::ComposingNormalizerBorrowed::new_nfc().normalize(s) }
}

/// How many words: runs of characters between spaces that hold at least one letter or digit.
pub fn words(s: &str) -> usize {
    s.split_whitespace().filter(|w| w.chars().any(char::is_alphanumeric)).count()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn accents_join_their_letter() {
        assert_eq!(join_accents("cafe\u{301} né"), "café né");
        assert_eq!(join_accents("plain"), "plain");
    }

    #[test]
    fn capitals_keep_offsets() {
        for s in ["int. rumah api - malam", "café straße ŉ ﬁ", "ZUL", "kak, “okay”…"] {
            let c = caps(s);
            assert_eq!(c.len(), s.len());
            assert!(s.char_indices().zip(c.char_indices()).all(|(a, b)| a.0 == b.0));
        }
        assert_eq!(caps("int. rumah api"), "INT. RUMAH API");
        assert_eq!(words("Lampu tu - tak pernah padam."), 5);
        assert!(eq_ignore_case("Pak Man", "PAK MAN"));
    }
}
