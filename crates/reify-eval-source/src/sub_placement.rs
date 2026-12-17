//! A single sub's placement, `sub b : T at pose` (PRD 5.2): the unit of
//! its pose, compiled in the sub's own scope with no expected type, as the
//! existing compile compiles it, or, written `at auto`, an unknown of the
//! declarer, which has no unit; the seed parameters of `at auto(..)` are
//! the solve's (#10610) and are not lowered here. A list or keyed sub is
//! placed per element, which is out of scope, so `at` on one is an error.

use reify_ast::SubDecl;
use reify_core::{Diagnostic, DiagnosticCode, DiagnosticLabel};

use crate::table_collections::list_or_keyed;
use crate::unit::{Reader, UnitScope, UnitSink};
use crate::unit_id::UnitId;
use crate::written_auto::is_auto;

/// Where a single sub is placed.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum At {
    /// At the value of its pose, this unit; `None` where no unit is built,
    /// at or below an alternative.
    Pose(Option<UnitId>),
    /// Where the solve decides: an unknown of the declarer.
    Auto,
}

/// Where `sub` is placed, its pose compiled in `own` when there is one, in
/// the braces of the sub `braces_of` when given; `None` for a sub written
/// with no `at`, and for a list or keyed one, which is reported.
pub(crate) fn lower(
    sub: &SubDecl,
    own: Option<&UnitScope<'_, '_>>,
    braces_of: Option<&str>,
    diagnostics: &mut Vec<Diagnostic>,
    sink: &mut UnitSink,
) -> Option<At> {
    let pose = sub.pose_expr.as_ref()?;
    if list_or_keyed(sub).is_some() {
        diagnostics.push(
            Diagnostic::error(
                "'at' placement is not supported on collection subs; per-element placement is \
                 out of scope in v1",
            )
            .with_code(DiagnosticCode::AtOnCollectionSub)
            .with_label(DiagnosticLabel::new(
                pose.span,
                "'at' not allowed on collection sub",
            )),
        );
        return None;
    }
    if is_auto(pose) {
        return Some(At::Auto);
    }
    let reader = Reader::Placement(sub.name.clone()).written_in(braces_of);
    Some(At::Pose(
        own.map(|own| own.unit(pose, None, reader, diagnostics, sink)),
    ))
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use reify_core::{DefinitionName, PathName};

    use super::{At, WrittenAuto};
    use crate::member_table::MemberTable;
    use crate::{SourceOutput, compile_entry};

    /// One sub placed each way: `auto(free)`, `auto`, `auto` with a
    /// parameter, and at a pose.
    const SOURCE: &str = "structure def Part { param len : Length = 1mm }\n\
                          structure def Asm {\n    let p : Length = 2mm\n    sub a : Part at \
                          auto(free)\n    sub b : Part at auto\n    sub c : Part at auto(seed = \
                          3mm)\n    sub d : Part at p\n}\n";

    fn asm(output: &SourceOutput) -> &MemberTable {
        let asm = DefinitionName::new(None, PathName::new("Asm").expect("an identifier"));
        &output
            .definitions
            .get(&asm)
            .expect("SOURCE defines Asm")
            .members
    }

    fn at<'t>(table: &'t MemberTable, sub: &str) -> Option<&'t At> {
        table
            .iter()
            .find(|member| member.name.as_ref().is_some_and(|n| n.as_str() == sub))
            .unwrap_or_else(|| panic!("no member `{sub}`"))
            .at
            .as_ref()
    }

    /// The form of the `auto` the sub `sub` is placed at.
    fn written<'t>(table: &'t MemberTable, sub: &str) -> &'t WrittenAuto {
        match at(table, sub) {
            Some(At::Auto(form)) => form,
            other => panic!("`{sub}` is placed at an `auto`: {other:?}"),
        }
    }

    #[test]
    fn a_placement_written_auto_records_how_it_is_written() {
        let output = compile_entry(Path::new("placements.ri"), SOURCE)
            .unwrap_or_else(|refusal| panic!("SOURCE was refused: {refusal:?}"));
        assert!(output.diagnostics.is_empty(), "{:#?}", output.diagnostics);
        let table = asm(&output);
        let free = written(table, "a");
        assert!(free.free, "`at auto(free)` is marked free: {free:?}");
        assert!(free.parameters.is_empty(), "{free:?}");
        let plain = written(table, "b");
        assert!(!plain.free, "`at auto` is not free: {plain:?}");
        assert!(plain.parameters.is_empty(), "{plain:?}");
        let seeded = written(table, "c");
        assert!(!seeded.free, "{seeded:?}");
        let names: Vec<&str> = seeded
            .parameters
            .iter()
            .map(|parameter| parameter.name.as_str())
            .collect();
        assert_eq!(names, ["seed"]);
        assert!(
            matches!(at(table, "d"), Some(At::Pose(Some(_)))),
            "{:?}",
            at(table, "d")
        );
    }
}
