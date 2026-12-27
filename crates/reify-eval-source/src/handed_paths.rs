//! The paths each definition is handed (leaf ψ₄ #12087). Every argument
//! written by path in the program, plain or `auto`, is a candidate, and so
//! is each path it continues as below its first hop, one hop shorter at a
//! time while a hop is left: `m.leaf.t = auto` hands `leaf.t` on. A
//! definition is handed each candidate that resolves in it: its first hop
//! names a single sub of the definition, the next a single sub of that
//! sub's definition, and so on, the last name a parameter, through any
//! declaration of each name, as [`crate::path_arguments`] resolves a path.
//! So which paths a definition holds is decided by its own body and the
//! paths written in the program, never by which definition writes its
//! instances: a definition copied under another name holds what the
//! original holds (scenario C1, docs/prds/instances-on-the-core.md section
//! 10). A definition is handed a path no instance of it is given only where
//! another definition of its shape is given it, which adds a source that
//! reaches nothing a problem names. The final receiver's parameter is an
//! input of its own, no handed path. The set is finite, since every
//! candidate is a suffix of a written path, so the affect pass that reads
//! it ([`crate::affect_closures`]) still settles.

use std::collections::{BTreeSet, HashMap};

use reify_core::DefinitionName;

use crate::definition_list::Definition;
use crate::member_kind::MemberKind;
use crate::member_table::DeclaredType;
use crate::table_affects::HandedPath;
use crate::table_walk::{named, walk, written_instances};

/// The paths each definition of `definitions` is handed, each ordered; a
/// definition handed none is not listed.
pub(crate) fn handed_paths<'d>(
    definitions: &HashMap<&'d DefinitionName, &'d Definition>,
) -> HashMap<&'d DefinitionName, Vec<HandedPath>> {
    let candidates = candidates(definitions);
    definitions
        .values()
        .filter_map(|definition| {
            let handed: Vec<HandedPath> = candidates
                .iter()
                .filter(|path| resolves(definitions, definition, path))
                .cloned()
                .collect();
            (!handed.is_empty()).then_some((&definition.name, handed))
        })
        .collect()
}

/// Every path written by path in `definitions`' tables, and each path it
/// continues as below its first hop.
fn candidates(definitions: &HashMap<&DefinitionName, &Definition>) -> BTreeSet<HandedPath> {
    let mut found = BTreeSet::new();
    for definition in definitions.values() {
        walk(&definition.members, &mut Vec::new(), &mut |member, _| {
            for written in written_instances(member) {
                for path in written.path_arguments {
                    let mut next =
                        HandedPath::new(path.through.clone(), path.argument.parameter.clone()).ok();
                    while let Some(path) = next {
                        next = path.below();
                        found.insert(path);
                    }
                }
            }
        });
    }
    found
}

/// Whether `path` resolves in `definition`: its first hop is a single sub
/// whose definition the rest resolves in, through any declaration of the
/// name, and its last name is a parameter.
fn resolves(
    definitions: &HashMap<&DefinitionName, &Definition>,
    definition: &Definition,
    path: &HandedPath,
) -> bool {
    named(&definition.members, path.first())
        .into_iter()
        .filter(|member| member.kind == MemberKind::Sub)
        .filter_map(|member| match &member.declared_type {
            DeclaredType::Definition(next) => definitions.get(next).copied(),
            _ => None,
        })
        .any(|next| match path.below() {
            Some(below) => resolves(definitions, next, &below),
            None => next.members.declares_parameter(path.parameter().as_str()),
        })
}
