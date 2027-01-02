//! The builders the tests of the second output's `TableAffects` share
//! (`can_affect`'s, `gap_places`'s and `reached_directly`'s): a source
//! compiled with no error, a definition's table and what its sources
//! affect, a sub's braces table, and the sources a table lists for a place
//! where a gap can start.

use std::path::Path;

use reify_core::{DefinitionName, DiagnosticCode, PathKey, PathName, Severity};

use crate::handed_in::HandedIn;
use crate::member_table::MemberTable;
use crate::table_affects::{GapPlace, HandedPath, Source, TableAffects, WriterRead};
use crate::{SourceOutput, compile_entry};

/// `source` compiled, with no error but the reports on an objective by what
/// it can choose (`ObjectiveCanChooseNothing`, `ObjectiveInert`): what the
/// passes record of a line, and what it reads, is the same whatever that is.
pub(crate) fn accepted(source: &str) -> SourceOutput {
    let output = compile_entry(Path::new("affects.ri"), source)
        .unwrap_or_else(|refusal| panic!("the source was refused: {refusal:?}\n{source}"));
    let errors: Vec<_> = output
        .diagnostics
        .iter()
        .filter(|d| d.severity == Severity::Error)
        .filter(|d| {
            !matches!(
                d.code,
                Some(DiagnosticCode::ObjectiveCanChooseNothing | DiagnosticCode::ObjectiveInert)
            )
        })
        .collect();
    assert!(
        errors.is_empty(),
        "the source has errors: {errors:#?}\n{source}"
    );
    output
}

pub(crate) fn name(text: &str) -> PathName {
    PathName::new(text).expect("an identifier")
}

/// The handed path `text` names, its names joined by `.`.
pub(crate) fn handed_path(text: &str) -> HandedPath {
    let mut names: Vec<PathName> = text.split('.').map(name).collect();
    let parameter = names.pop().expect("a path names its parameter");
    HandedPath::new(names, parameter).expect("a handed path passes through a sub")
}

/// What braces read of their writer as its own member `member`.
pub(crate) fn writer(member: &str) -> WriterRead {
    WriterRead::own(name(member))
}

/// What braces read of their writer as the member `member` of its sub `sub`,
/// of the entry `entry` where it names one.
pub(crate) fn writer_below(sub: &str, entry: Option<&str>, member: &str) -> WriterRead {
    WriterRead::below(vec![(name(sub), entry.map(PathKey::new))], name(member))
}

/// What braces read of their writer as the value of its sub `sub`, of the
/// entry `entry` where it names one.
pub(crate) fn writer_value(sub: &str, entry: Option<&str>) -> WriterRead {
    WriterRead::as_value(vec![(name(sub), entry.map(PathKey::new))])
}

/// The member table of `definition`.
pub(crate) fn table<'o>(output: &'o SourceOutput, definition: &str) -> &'o MemberTable {
    &output
        .definitions
        .get(&DefinitionName::new(None, name(definition)))
        .unwrap_or_else(|| panic!("the source defines `{definition}`"))
        .members
}

/// What the sources of `definition`'s own table affect.
pub(crate) fn affects<'o>(output: &'o SourceOutput, definition: &str) -> &'o TableAffects {
    table(output, definition).affects()
}

/// What the sources of `definition`'s own table affect where its instance
/// is handed `paths`, each as text and whether it is under a guard.
pub(crate) fn affects_handed<'o>(
    output: &'o SourceOutput,
    definition: &str,
    paths: &[(&str, bool)],
) -> &'o TableAffects {
    table(output, definition)
        .affects_by_handed()
        .where_handed(&handed_in(paths))
}

/// `paths`, each as text and whether it is under a guard, as what an
/// instance is handed.
pub(crate) fn handed_in(paths: &[(&str, bool)]) -> HandedIn {
    HandedIn::of(
        paths
            .iter()
            .map(|(path, guarded)| (handed_path(path), *guarded)),
    )
}

/// What the sources of the braces table of the sub `sub` of `definition`
/// affect.
pub(crate) fn braces_affects<'o>(
    output: &'o SourceOutput,
    definition: &str,
    sub: &str,
) -> &'o TableAffects {
    braces_table(output, definition, sub).affects()
}

/// [`braces_affects`] where the sub's instance is handed `paths`, as
/// [`affects_handed`] takes them.
pub(crate) fn braces_affects_handed<'o>(
    output: &'o SourceOutput,
    definition: &str,
    sub: &str,
    paths: &[(&str, bool)],
) -> &'o TableAffects {
    braces_table(output, definition, sub)
        .affects_by_handed()
        .where_handed(&handed_in(paths))
}

/// The braces table of the sub `sub` of `definition`.
fn braces_table<'o>(output: &'o SourceOutput, definition: &str, sub: &str) -> &'o MemberTable {
    let sub = name(sub);
    let member = table(output, definition)
        .iter()
        .find(|member| member.name.as_ref() == Some(&sub))
        .unwrap_or_else(|| panic!("`{definition}` declares `{}`", sub.as_str()));
    member
        .braces
        .as_ref()
        .expect("the sub is written with braces")
}

/// The sources that can affect `place`, where `affects` lists it.
pub(crate) fn place_sources<'a>(
    affects: &'a TableAffects,
    place: &GapPlace,
) -> Option<&'a [Source]> {
    affects
        .places
        .iter()
        .find(|held| &held.place == place)
        .map(|held| held.sources.as_slice())
}
