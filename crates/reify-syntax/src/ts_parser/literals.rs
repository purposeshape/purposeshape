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
    /// Byte range within the raw body passed to [`decode_string_body`],
    /// starting at the backslash.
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
            // Quote a visible char exactly as the user wrote it. Never
            // `escape_debug`: it renders `\'` as `\\'`, a sequence the user
            // never wrote (and a line break as `\\n`, which reads as the valid
            // `\\` escape). An invisible char is named by its code point.
            InvalidEscapeKind::Unknown(c) if c.is_control() || c.is_whitespace() => format!(
                "invalid escape in string literal: a backslash followed by U+{:04X}; \
                 the valid escapes are {VALID}",
                u32::from(c)
            ),
            InvalidEscapeKind::Unknown(c) => {
                format!("invalid escape `\\{c}` in string literal: the valid escapes are {VALID}")
            }
            InvalidEscapeKind::Brace(c) => format!(
                "invalid escape `\\{c}` in string literal: write a literal `{c}` as `{c}{c}`"
            ),
            InvalidEscapeKind::MalformedUnicode => format!(
                "invalid unicode escape in string literal: `\\u` needs exactly {HEX_DIGITS} hex \
                 digits"
            ),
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
                Some('u') => {
                    let (consumed, decoded) = unicode_escape_at(raw, i);
                    match decoded {
                        Ok(decoded) => text.push(decoded),
                        Err(bad) => {
                            invalid.push(bad);
                            // The recovery value: the consumed `\u`, verbatim.
                            text.push_str(&raw[i..i + consumed]);
                        }
                    }
                    // Skip the rest of what the escape consumed.
                    while chars.next_if(|&(j, _)| j < i + consumed).is_some() {}
                }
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

/// The `\u` that opens a unicode escape.
const UNICODE_PREFIX: &str = "\\u";
/// Hex digits a unicode escape takes: exactly this many, no more, no fewer.
const HEX_DIGITS: usize = 4;
/// Byte length of a whole well-formed unicode escape.
const UNICODE_ESCAPE_LEN: usize = UNICODE_PREFIX.len() + HEX_DIGITS;

/// Decode the unicode escape at byte `at` of `raw` (where `raw[at..]` begins
/// with `\u`). Returns the bytes it consumes from `at`, and the char it names
/// or the invalid escape to report.
///
/// A valid escape consumes the whole `\uXXXX`. An invalid one consumes only
/// the `\u`, so decoding resumes after the `u` and swallows no text, while the
/// reported range still covers the digits the writer evidently meant.
fn unicode_escape_at(raw: &str, at: usize) -> (usize, Result<char, InvalidEscape>) {
    let s = &raw[at..];
    let invalid = |len: usize, kind| InvalidEscape {
        range: at..at + len,
        kind,
    };
    match unicode_escape(s) {
        UnicodeEscape::Scalar(c) => (UNICODE_ESCAPE_LEN, Ok(c)),
        UnicodeEscape::Surrogate(code) => (
            UNICODE_PREFIX.len(),
            Err(invalid(
                UNICODE_ESCAPE_LEN,
                InvalidEscapeKind::Surrogate(code),
            )),
        ),
        UnicodeEscape::Malformed => (
            UNICODE_PREFIX.len(),
            Err(invalid(
                malformed_unicode_len(s),
                InvalidEscapeKind::MalformedUnicode,
            )),
        ),
    }
}

/// What the `\u` escape at the start of `s` (which begins with `\u`) denotes.
enum UnicodeEscape {
    /// [`HEX_DIGITS`] hex digits naming a Unicode scalar value.
    Scalar(char),
    /// [`HEX_DIGITS`] hex digits naming a surrogate code point.
    Surrogate(u32),
    /// Not followed by exactly [`HEX_DIGITS`] hex digits.
    Malformed,
}

fn unicode_escape(s: &str) -> UnicodeEscape {
    let Some(digits) = s.get(UNICODE_PREFIX.len()..UNICODE_ESCAPE_LEN) else {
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
/// up to [`HEX_DIGITS`] following ASCII alphanumerics, the digits the writer
/// evidently meant. It stops early at anything else (end of input, another
/// escape's backslash), so the reported range never overlaps a following
/// escape.
fn malformed_unicode_len(s: &str) -> usize {
    UNICODE_PREFIX.len()
        + s[UNICODE_PREFIX.len()..]
            .bytes()
            .take(HEX_DIGITS)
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
