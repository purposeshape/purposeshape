//! The premise check for a committed `.ri` fixture PAIR: two files whose models
//! are identical except for one field's literal, so any difference in their
//! results is attributable to that literal and to nothing else.
//!
//! Not a test binary. A consumer includes it with
//! `#[path = "common/fixture_pair.rs"] mod fixture_pair;`.

/// Everything after a fixture's `structure … {` line, with `//` comment lines
/// removed: the MODEL, which the pair must share verbatim.
///
/// Excluded by construction rather than by a filter list: the two headers and
/// the `module` / `structure` NAMES, which must differ for the two files to
/// coexist in one gate. What remains is exactly what the headers' claim covers.
///
/// The declaration is found by LINE, never by `split_once("structure ")`:
/// fixture headers discuss `.ri` structure bodies in prose, so a substring split
/// lands inside a comment and silently folds the `module` and `structure` lines
/// back into the comparison.
fn structure_body(source: &str) -> Vec<&str> {
    let lines: Vec<&str> = source.lines().map(str::trim_end).collect();
    let decl = lines
        .iter()
        .position(|line| line.trim_start().starts_with("structure "))
        .expect("every fixture declares a `structure`");
    lines[decl + 1..]
        .iter()
        .copied()
        .filter(|line| !line.trim_start().starts_with("//"))
        .collect()
}

/// Assert the pair's models differ in EXACTLY ONE line, and that the line in
/// both files starts with `field_key` (e.g. `"sigma:"`).
///
/// This is the premise a fixture-pair e2e rests on, made executable: a later
/// edit to geometry, material or another option in only one file would leave a
/// comparison of the two results passing while it silently stopped being about
/// the field under test.
pub fn assert_fixtures_differ_only_in(field_key: &str, first: &str, second: &str) {
    let (a, b) = (structure_body(first), structure_body(second));
    assert_eq!(
        a.len(),
        b.len(),
        "the fixture pair must have the same number of model lines \
         ({} vs {}); the pair is no longer a controlled comparison",
        a.len(),
        b.len(),
    );

    let differing: Vec<usize> = (0..a.len()).filter(|&i| a[i] != b[i]).collect();
    assert_eq!(
        differing.len(),
        1,
        "the fixture pair must differ in EXACTLY ONE model line, or a result \
         difference is no longer attributable to `{field_key}`; differing lines: {:?}",
        differing
            .iter()
            .map(|&i| (a[i], b[i]))
            .collect::<Vec<(&str, &str)>>(),
    );

    let i = differing[0];
    for (label, line) in [("first", a[i]), ("second", b[i])] {
        assert!(
            line.trim_start().starts_with(field_key),
            "the one differing line must be the `{field_key}` literal; the {label} \
             fixture differs at {line:?} instead",
        );
    }
}
