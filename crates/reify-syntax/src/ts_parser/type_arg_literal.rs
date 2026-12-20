//! Reading a type argument's `number_literal` (the `2` and `3` in `Matrix<2, 3, Real>`).
//!
//! A numeric type-argument slot takes an unsigned integer literal, but the grammar's
//! `number_literal` token also admits fractions and exponents. A `_` digit separator is
//! value-faithful, as at every other number-literal site (`1_000` is 1000), while a
//! fractional or exponent form (`2.5`, `2.0`, `1e2`) is real-form and is refused even when its
//! value is integral, as is a value above `u32::MAX`. Nothing is read as a placeholder value
//! (INV-SF-7).
//!
//! Like its sibling `unit_exponent`, it reads only the token text and no lowering state. Each
//! refusal comes back as the diagnostic message; the caller pushes it as a located error.

/// The value of a type argument's `number_literal` text (`3`, `1_000`, `4294967295`), or the
/// message refusing it.
pub(super) fn parse_type_arg_integer(text: &str) -> Result<u32, String> {
    let digits: String = text.chars().filter(|&c| c != '_').collect();
    if digits.is_empty() || !digits.bytes().all(|b| b.is_ascii_digit()) {
        return Err(format!(
            "type argument `{text}` is not an integer literal: a numeric type argument must \
             be written in whole decimal digits, such as `3`"
        ));
    }
    // Every character is an ASCII digit, so the parse fails only on overflow.
    digits.parse::<u32>().map_err(|_| {
        format!(
            "type argument `{text}` is out of range: a numeric type argument must be at most {}",
            u32::MAX
        )
    })
}
