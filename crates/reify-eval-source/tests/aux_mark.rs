//! The `aux` mark of a member in the second output
//! (docs/prds/geometry-on-the-core.md 5.8): a `let` or a sub written `aux`
//! carries it, and every other member does not. An instance's display list
//! lists such a member hidden, and its export set leaves it out.

use std::path::Path;

use reify_eval_source::SourceOutput;

mod common;
#[path = "common/members.rs"]
mod members;
use members::{error_codes, member, table};

fn accepted(source: &str) -> SourceOutput {
    common::accepted(Path::new("aux.ri"), source)
}

const SUB: &str = "structure def Sub { pub let body = box(1mm, 1mm, 1mm) }";

#[test]
fn a_let_and_a_sub_written_aux_carry_the_mark_and_no_other_member_does() {
    let source = format!(
        "{SUB}\nstructure def A {{\n    param p : Length = 1mm\n    let b = box(1mm, 1mm, 1mm)\n    \
         aux let h = box(2mm, 2mm, 2mm)\n    sub t : Sub\n    aux sub s : Sub\n}}"
    );
    let output = accepted(&source);
    assert_eq!(error_codes(&output), Vec::new(), "{source}");
    let a = table(&output, "A");
    for (name, aux) in [
        ("h", true),
        ("s", true),
        ("b", false),
        ("t", false),
        ("p", false),
    ] {
        assert_eq!(member(a, name).aux, aux, "`{name}`'s aux mark");
    }
}

#[test]
fn a_let_written_aux_in_a_sub_s_braces_carries_the_mark_on_its_braces_member() {
    let source = format!(
        "{SUB}\nstructure def B {{\n    sub t : Sub {{\n        aux let k = box(1mm, 1mm, 1mm)\n    \
         }}\n}}"
    );
    let output = accepted(&source);
    assert_eq!(error_codes(&output), Vec::new(), "{source}");
    let t = member(table(&output, "B"), "t");
    assert!(!t.aux, "the sub itself is not written aux");
    let braces = t
        .braces
        .as_ref()
        .unwrap_or_else(|| panic!("`t` is written with braces: {t:#?}"));
    assert!(member(braces, "k").aux, "the braces' `k` is written aux");
}
