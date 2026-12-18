//! Decoding of literal token text (the bytes between a string literal's quotes, or one interpolated `string_chunk`) into the value it denotes, per spec §2.4.

/// The value a string body denotes.
pub(super) struct DecodedString {
    pub(super) text: String,
}

/// Decode one string body: the §2.4 escapes `\n` `\t` `\\` `\"` and `\uXXXX`
/// (exactly four hex digits naming a Unicode scalar value), plus the `{{` → `{`
/// and `}}` → `}` collapse. A `string_literal` body admits no bare brace, so the
/// collapse is a no-op there and one function serves both literal forms.
///
/// Every other backslash sequence is copied through verbatim, backslash
/// included.
pub(super) fn decode_string_body(raw: &str) -> DecodedString {
    let mut text = String::with_capacity(raw.len());
    let mut chars = raw.char_indices().peekable();
    while let Some((i, c)) = chars.next() {
        match c {
            '\\' => match chars.peek().map(|&(_, n)| n) {
                Some('n') => {
                    chars.next();
                    text.push('\n');
                }
                Some('t') => {
                    chars.next();
                    text.push('\t');
                }
                Some('\\') => {
                    chars.next();
                    text.push('\\');
                }
                Some('"') => {
                    chars.next();
                    text.push('"');
                }
                Some('u') => match unicode_escape(&raw[i..]) {
                    Some(decoded) => {
                        // Consume the `u` and its four hex digits.
                        for _ in 0..5 {
                            chars.next();
                        }
                        text.push(decoded);
                    }
                    None => {
                        // Keep `\u` verbatim; resume after the `u`.
                        chars.next();
                        text.push_str("\\u");
                    }
                },
                Some(other) => {
                    chars.next();
                    text.push('\\');
                    text.push(other);
                }
                None => text.push('\\'),
            },
            '{' | '}' => {
                if chars.peek().map(|&(_, n)| n) == Some(c) {
                    chars.next();
                }
                text.push(c);
            }
            other => text.push(other),
        }
    }
    DecodedString { text }
}

/// Decode the `\uXXXX` escape at the start of `s` (which begins with `\u`).
/// `None` unless exactly four ASCII hex digits follow and name a Unicode
/// scalar value.
fn unicode_escape(s: &str) -> Option<char> {
    let digits = s.get(2..6)?;
    if !digits.bytes().all(|b| b.is_ascii_hexdigit()) {
        return None;
    }
    char::from_u32(u32::from_str_radix(digits, 16).ok()?)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A lone trailing backslash (unreachable through a clean CST) is one
    /// invalid escape covering the backslash, and the recovery text keeps it.
    #[test]
    fn a_lone_trailing_backslash_is_reported_and_kept() {
        let decoded = decode_string_body("x\\");
        assert_eq!(decoded.text, "x\\");
        assert_eq!(decoded.invalid.len(), 1);
        assert_eq!(decoded.invalid[0].range, 1..2);
        assert!(matches!(
            decoded.invalid[0].kind,
            InvalidEscapeKind::Unterminated
        ));
    }

    /// A `\u` with fewer than four characters before the end of input is
    /// reported, and the recovery text keeps `\u12`.
    #[test]
    fn a_truncated_unicode_escape_is_reported_and_kept() {
        let decoded = decode_string_body("\\u12");
        assert_eq!(decoded.text, "\\u12");
        assert_eq!(decoded.invalid.len(), 1);
        assert_eq!(decoded.invalid[0].range, 0..4);
        assert!(matches!(
            decoded.invalid[0].kind,
            InvalidEscapeKind::MalformedUnicode
        ));
    }
}
