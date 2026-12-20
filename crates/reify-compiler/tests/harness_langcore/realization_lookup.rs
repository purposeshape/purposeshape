//! What a member lowered to, for this harness's sub-member typing tests.

use reify_compiler::TopologyTemplate;

/// Assert no `RealizationDecl` on `tmpl` carries the user-facing name `name`.
///
/// A relaying `let` over a sub member is a VALUE read; emitting a realization
/// for it is the exact defect (`GeometryHandle { kernel_handle: None }` at
/// eval). Other realizations on the template are left alone.
pub(crate) fn assert_no_realization_named(tmpl: &TopologyTemplate, name: &str) {
    let offending: Vec<&reify_compiler::RealizationDecl> = tmpl
        .realizations
        .iter()
        .filter(|r| r.name.as_deref() == Some(name))
        .collect();
    assert!(
        offending.is_empty(),
        "template {}: `let {name}` reads a sub MEMBER VALUE and must not lower to a \
         RealizationDecl; got: {offending:?}",
        tmpl.name,
    );
}
