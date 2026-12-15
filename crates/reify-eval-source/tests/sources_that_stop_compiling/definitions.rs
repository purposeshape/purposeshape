//! The member names of the definition a sub's written type names, as part
//! 2's test T5 reads them.

use std::collections::BTreeSet;

use reify_compiler::TopologyTemplate;
use reify_compiler::program::CompiledProgram;
use reify_compiler::stdlib_loader::load_stdlib;

/// The member names of the definition `written_type` names: a value cell, a
/// sub or a port, under a guard or not. It is sought in `program`'s entry,
/// then each module the entry imports, then the standard library; with no
/// program, in the standard library alone.
pub fn declared_names(
    program: Option<&CompiledProgram>,
    written_type: &str,
) -> Option<BTreeSet<String>> {
    let entry = program.into_iter().map(|program| program.entry());
    let imports = program
        .into_iter()
        .flat_map(|program| program.imports.iter().map(|unit| &unit.module));
    let template = entry
        .chain(imports)
        .chain(load_stdlib())
        .flat_map(|module| &module.templates)
        .find(|template| template.name == written_type)?;
    Some(member_names(template))
}

fn member_names(template: &TopologyTemplate) -> BTreeSet<String> {
    let guarded = template
        .guarded_groups
        .iter()
        .flat_map(|group| group.members.iter().chain(&group.else_members));
    template
        .value_cells
        .iter()
        .chain(guarded)
        .map(|cell| cell.id.member.clone())
        .chain(template.sub_components.iter().map(|sub| sub.name.clone()))
        .chain(template.ports.iter().map(|port| port.name.clone()))
        .collect()
}
