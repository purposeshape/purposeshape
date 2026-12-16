//! `auto(free)` written for a value is a compile error of the second output
//! (docs/prds/solve-on-the-core.md, section 5.7 and decision D14): every
//! `auto` for a value is plain. The two forms ruled to stay, a type argument
//! written `auto(free)` and a placement `at auto(free)`, are not refused.

use std::path::Path;

use reify_core::{Diagnostic, DiagnosticCode, Severity};

use crate::common::accepted;

/// Definitions a value site can name: one with an unknown to make, one with
/// a parameter to assign in braces, a port trait and a connect's definition.
const PRELUDE: &str = "structure def Plate { param t : Length   constraint t >= 3mm }\n\
                       structure def Beam { param len : Length }\n\
                       trait Signal {}\n\
                       structure def Spring { param gain : Length = 1mm }\n";

/// The message every refusal of a value written `auto(free)` carries.
const MESSAGE: &str = "`auto(free)` is not accepted for a value; write `auto`, and where \
                       several values are equally good, add a constraint or an objective that \
                       leaves one";

/// One source for each place a value is written, `{auto}` standing for the
/// `auto` written there.
const VALUE_SITES: [&str; 7] = [
    "structure def Asm { param n : Int = {auto} }",
    "structure def Asm { let u : Length = {auto} }",
    "structure def Asm { sub b : Beam { len = {auto} } }",
    "structure def Asm { sub ps : Keyed<Plate> { \"a\" => { t = {auto} } } }",
    "structure def Asm { let d = Plate(t: {auto}) }",
    "structure def Asm { sub p = Plate(t: {auto}) }",
    "structure def Asm {\n port a : out Signal {}\n port b : in Signal {}\n connect a -> b : \
     Spring { gain = {auto} }\n}",
];

/// The whole source of `body` after the prelude.
fn with_prelude(body: &str) -> String {
    format!("{PRELUDE}{body}\n")
}

/// The diagnostics with the code `code` compiling the whole `source` reports.
fn coded(source: &str, code: DiagnosticCode) -> Vec<Diagnostic> {
    accepted(Path::new("free_auto_value.ri"), source)
        .diagnostics
        .into_iter()
        .filter(|diagnostic| diagnostic.code == Some(code))
        .collect()
}

/// The text of `source` that `diagnostic`'s one label marks.
fn marked<'s>(source: &'s str, diagnostic: &Diagnostic) -> &'s str {
    match diagnostic.labels.as_slice() {
        [label] => &source[label.span.start as usize..label.span.end as usize],
        other => panic!("expected one label, got {other:#?}\n{source}"),
    }
}

#[test]
fn a_value_written_auto_free_is_refused_at_every_value_site() {
    for site in VALUE_SITES {
        let source = with_prelude(&site.replace("{auto}", "auto(free)"));
        let refused = coded(&source, DiagnosticCode::FreeAutoOnValue);
        let [one] = refused.as_slice() else {
            panic!("expected one FreeAutoOnValue for\n{source}\ngot {refused:#?}");
        };
        assert_eq!(one.severity, Severity::Error, "{source}");
        assert_eq!(one.message, MESSAGE, "{source}");
        assert_eq!(marked(&source, one), "auto(free)", "{source}");
    }
}

#[test]
fn a_value_written_plain_auto_is_not_refused() {
    for site in VALUE_SITES {
        let source = with_prelude(&site.replace("{auto}", "auto"));
        let refused = coded(&source, DiagnosticCode::FreeAutoOnValue);
        assert!(refused.is_empty(), "{source}\nreported {refused:#?}");
    }
}

#[test]
fn a_placement_and_a_type_argument_written_auto_free_are_not_refused() {
    let placement = "structure def Pin { param d : Length = 2mm }\n\
                     structure def Holder { sub pin : Pin at auto(free) }\n";
    let type_argument = "trait Seal {}\n\
                         structure def GasketSeal : Seal { param thickness : Length = 2mm }\n\
                         structure def Bearing<T: Seal> { param bore : Length = 25mm }\n\
                         structure def Asm { sub bearing = Bearing<auto(free): Seal>() }\n";
    for source in [placement, type_argument] {
        let refused = coded(source, DiagnosticCode::FreeAutoOnValue);
        assert!(refused.is_empty(), "{source}\nreported {refused:#?}");
    }
}
