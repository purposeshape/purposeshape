//! Decoding of literal token text (the bytes between a string literal's quotes, or one interpolated `string_chunk`) into the value it denotes, per spec §2.4.

use std::ops::Range;

/// The value a string body denotes, and every escape in it outside §2.4.
pub(super) struct DecodedString {
    /// The decoded text. An invalid escape is kept verbatim here as the
    /// recovery value.
    pub(super) text: String,
    /// Every invalid escape, in source order.
    pub(super) invalid: Vec<InvalidEscape>,
}

/// One backslash sequence outside the §2.4 escape set.
pub(super) struct InvalidEscape {
    /// Byte range within the decoded body, starting at the backslash.
    pub(super) range: Range<usize>,
    pub(super) kind: InvalidEscapeKind,
}

/// Why a backslash sequence is not a §2.4 escape.
pub(super) enum InvalidEscapeKind {
    /// `\X` for an `X` that names no escape.
    Unknown(char),
    /// `\{` or `\}`: a literal brace is written `{{` or `}}`.
    Brace(char),
    /// `\u` not followed by exactly four hex digits.
    MalformedUnicode,
    /// `\uXXXX` naming a surrogate code point, which is not a Unicode scalar
    /// value.
    Surrogate(u32),
    /// A backslash with nothing after it.
    Unterminated,
}

impl InvalidEscape {
    /// One-line diagnostic text.
    pub(super) fn message(&self) -> String {
        const VALID: &str = r#"`\n`, `\t`, `\\`, `\"` and `\uXXXX` (spec §2.4)"#;
        match self.kind {
            InvalidEscapeKind::Unknown(c) => format!(
                "invalid escape `\\{}` in string literal: the valid escapes are {VALID}",
                c.escape_debug()
            ),
            InvalidEscapeKind::Brace(c) => format!(
                "invalid escape `\\{c}` in string literal: write a literal `{c}` as `{c}{c}`"
            ),
            InvalidEscapeKind::MalformedUnicode => {
                "invalid unicode escape in string literal: `\\u` needs exactly four hex digits"
                    .to_string()
            }
            InvalidEscapeKind::Surrogate(code) => format!(
                "invalid unicode escape `\\u{code:04X}` in string literal: U+{code:04X} is a \
                 surrogate, not a Unicode scalar value"
            ),
            InvalidEscapeKind::Unterminated => {
                "string literal ends in a lone backslash: write `\\\\` for a backslash".to_string()
            }
        }
    }
}

/// Decode one string body: the §2.4 escapes `\n` `\t` `\\` `\"` and `\uXXXX`
/// (exactly four hex digits naming a Unicode scalar value), plus the `{{` → `{`
/// and `}}` → `}` collapse. A `string_literal` body admits no bare brace, so the
/// collapse is a no-op there and one function serves both literal forms.
///
/// Every other backslash sequence is recorded in [`DecodedString::invalid`] and
/// copied through verbatim, backslash included. A malformed `\u` keeps `\u`
/// and decoding resumes after the `u`, so one bad escape swallows no text.
pub(super) fn decode_string_body(raw: &str) -> DecodedString {
    let mut text = String::with_capacity(raw.len());
    let mut invalid = Vec::new();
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
                    UnicodeEscape::Scalar(decoded) => {
                        // Consume the `u` and its four hex digits.
                        for _ in 0..5 {
                            chars.next();
                        }
                        text.push(decoded);
                    }
                    bad => {
                        let (len, kind) = match bad {
                            UnicodeEscape::Surrogate(code) => {
                                (6, InvalidEscapeKind::Surrogate(code))
                            }
                            _ => (
                                malformed_unicode_len(&raw[i..]),
                                InvalidEscapeKind::MalformedUnicode,
                            ),
                        };
                        invalid.push(InvalidEscape {
                            range: i..i + len,
                            kind,
                        });
                        // Keep `\u` verbatim; resume after the `u`.
                        chars.next();
                        text.push_str("\\u");
                    }
                },
                Some(other) => {
                    chars.next();
                    let kind = match other {
                        '{' | '}' => InvalidEscapeKind::Brace(other),
                        _ => InvalidEscapeKind::Unknown(other),
                    };
                    invalid.push(InvalidEscape {
                        range: i..i + 1 + other.len_utf8(),
                        kind,
                    });
                    text.push('\\');
                    text.push(other);
                }
                None => {
                    invalid.push(InvalidEscape {
                        range: i..i + 1,
                        kind: InvalidEscapeKind::Unterminated,
                    });
                    text.push('\\');
                }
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
    DecodedString { text, invalid }
}

/// What the `\u` escape at the start of `s` (which begins with `\u`) denotes.
enum UnicodeEscape {
    /// Four hex digits naming a Unicode scalar value.
    Scalar(char),
    /// Four hex digits naming a surrogate code point.
    Surrogate(u32),
    /// Not followed by exactly four hex digits.
    Malformed,
}

fn unicode_escape(s: &str) -> UnicodeEscape {
    let Some(digits) = s.get(2..6) else {
        return UnicodeEscape::Malformed;
    };
    if !digits.bytes().all(|b| b.is_ascii_hexdigit()) {
        return UnicodeEscape::Malformed;
    }
    let Ok(code) = u32::from_str_radix(digits, 16) else {
        return UnicodeEscape::Malformed;
    };
    match char::from_u32(code) {
        Some(c) => UnicodeEscape::Scalar(c),
        None => UnicodeEscape::Surrogate(code),
    }
}

/// Byte length of a malformed `\u` escape at the start of `s`: the `\u` plus
/// up to four following ASCII alphanumerics, the digits the writer evidently
/// meant. It stops early at anything else (end of input, another escape's
/// backslash), so the reported range never overlaps a following escape.
fn malformed_unicode_len(s: &str) -> usize {
    2 + s[2..]
        .bytes()
        .take(4)
        .take_while(|b| b.is_ascii_alphanumeric())
        .count()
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

    /// A unicode escape consumes exactly four hex digits: the `B` and `C`
    /// after `0041` are hex digits too, so a decoder that took three or five
    /// would not yield `ABC`.
    #[test]
    fn a_unicode_escape_consumes_exactly_four_hex_digits() {
        let decoded = decode_string_body(r"\u0041BC");
        assert_eq!(decoded.text, "ABC");
        assert!(decoded.invalid.is_empty());
    }
}
