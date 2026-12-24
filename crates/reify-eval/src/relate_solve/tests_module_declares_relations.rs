//! Kernel-free unit tests of [`module_declares_relations`], the predicate
//! drivers route on so a relate block reaches [`super::solve_scopes`].
//!
//! A child file rather than another in-file test module, as in
//! `tests_relation_kind.rs`. The operands are pure datums, so no geometry
//! kernel is involved.

use reify_test_support::bootstrap_parse_and_compile_with_stdlib;

use super::module_declares_relations;

const PARTS: &str = r#"
structure Pin {
    let shank_axis : Axis = axis_z(point3(0mm, 0mm, 0mm))
}
structure Bore {
    let hole_axis : Axis = axis_z(point3(0mm, 0mm, 0mm))
}
"#;

#[test]
fn a_module_with_a_relate_block_declares_relations() {
    let module = bootstrap_parse_and_compile_with_stdlib(&format!(
        "{PARTS}
structure PinInBore {{
    sub pin : Pin
    sub bore : Bore
    relate {{
        concentric(pin.shank_axis, bore.hole_axis)
    }}
}}
"
    ));
    assert!(
        module_declares_relations(&module),
        "PinInBore's relate block must count as declared relations"
    );
}

#[test]
fn a_module_without_a_relate_block_declares_none() {
    let module = bootstrap_parse_and_compile_with_stdlib(&format!(
        "{PARTS}
structure PinBesideBore {{
    sub pin : Pin
    sub bore : Bore
}}
"
    ));
    assert!(
        !module_declares_relations(&module),
        "the same subs with no relate block must declare no relations"
    );
}
