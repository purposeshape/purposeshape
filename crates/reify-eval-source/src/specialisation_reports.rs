//! What a specialisation's lowering reports. A specialisation's text is its
//! generic's, so a report at a site and code that the generic's own lowering,
//! or an earlier specialisation's, already made is a repeat. A report that
//! substitution alone causes is kept.

use std::collections::HashSet;

use reify_core::{Diagnostic, DiagnosticCode, SourceSpan};

/// Append each of `found` to `diagnostics`, unless one already there (one
/// appended from `found` earlier included) has its code and its first
/// label's span. A diagnostic with no label names no site, so it is always
/// appended. The message is not part of the key, since a report names the
/// definition by its path text, which differs between a generic and each of
/// its specialisations.
pub(crate) fn report_unrepeated(
    diagnostics: &mut Vec<Diagnostic>,
    found: impl IntoIterator<Item = Diagnostic>,
) {
    let mut reported: HashSet<(Option<DiagnosticCode>, SourceSpan)> =
        diagnostics.iter().filter_map(site).collect();
    for diagnostic in found {
        if site(&diagnostic).is_none_or(|key| reported.insert(key)) {
            diagnostics.push(diagnostic);
        }
    }
}

/// The code of `diagnostic` and the site its first label marks, if it has
/// one.
fn site(diagnostic: &Diagnostic) -> Option<(Option<DiagnosticCode>, SourceSpan)> {
    let label = diagnostic.labels.first()?;
    Some((diagnostic.code, label.span))
}
