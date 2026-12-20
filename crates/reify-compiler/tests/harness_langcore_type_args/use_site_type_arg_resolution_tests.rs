//! Use-site type-argument resolution — task 7839.
//!
//! A use site is a `sub x = Target<A>()` instantiation or a parameterized trait
//! bound (`structure def S : Container<A>`). These tests drive the public seam:
//! compile a source string, then read the lowered `SubComponentDecl.type_args`
//! and the module diagnostics.
//!
//! The fixtures name their trait `Sturdy` rather than `Rigid`, because the
//! stdlib declares a `trait Rigid` of its own.

use reify_core::{Severity, Type};
use reify_test_support::bootstrap_compile_source;

/// Messages of every Error diagnostic in `module`.
fn error_messages(module: &reify_compiler::CompiledModule) -> Vec<&str> {
    module
        .diagnostics
        .iter()
        .filter(|d| d.severity == Severity::Error)
        .map(|d| d.message.as_str())
        .collect()
}

/// `Box<Gen<Widget>>()`: the argument filling `T: Sturdy` is judged by its head
/// `Gen`, which declares no `Sturdy`; `Box<Wrap<Widget>>()` conforms through
/// `Wrap<T> : Sturdy`. Guards that lowering the argument to a full applied type
/// keeps the outer bound check.
#[test]
fn sub_applied_argument_bound_checked_by_its_head() {
    let source = r#"
        trait Sturdy {}
        structure def Bolt : Sturdy { param d : Real = 1.0 }
        structure def Widget { param w : Real = 1.0 }
        structure def Gen<T> { param n : Real = 1.0 }
        structure def Wrap<T> : Sturdy { param n : Real = 1.0 }
        structure def Box<T: Sturdy> { param n : Real = 1.0 }
        structure def Asm {
            sub bad = Box<Gen<Widget>>()
            sub ok = Box<Wrap<Widget>>()
        }
    "#;
    let module = bootstrap_compile_source(source);

    let bound_errors: Vec<&str> = error_messages(&module)
        .into_iter()
        .filter(|m| m.contains("does not satisfy bound"))
        .collect();
    assert_eq!(
        bound_errors.len(),
        1,
        "exactly one bound error expected (Gen does not implement Sturdy); got: {bound_errors:?}"
    );
    assert!(
        bound_errors[0].contains("'Gen'"),
        "the bound error must name the applied argument's head 'Gen'; got: {:?}",
        bound_errors[0]
    );
}
