//! The paths each definition is handed (leaf ψ₄ #12087). Every argument
//! written by path in the program, plain or `auto`, is a candidate, and so
//! is each path it continues as below its first hop, one hop shorter at a
//! time while a hop is left: `m.leaf.t = auto` hands `leaf.t` on. A
//! definition is handed each candidate that resolves in it: its first hop
//! names a single sub of the definition, the next a single sub of that
//! sub's definition, and so on, the last name a parameter, through every
//! declaration of each name, by the rule [`crate::path_arguments`] reports
//! a path against ([`crate::hop_declarations`]).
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
//!
//! Beside them stand the paths that may bring an instance: those an argument
//! written for which may make one ([`HandedPaths::bringing`], #13325). The mark
//! goes by the path's text, as the paths do, so a definition copied under
//! another name has the original's. A definition of the same shape that is
//! given no such argument has it too, which errs to an instance being there.
//!
//! This is every path some instance of a definition of that shape may be
//! handed. Which of them one instance is handed, where that decides which
//! of the definition's arguments hold, is its form
//! ([`crate::definition_forms`]), which takes them from [`written_paths`].

use std::collections::{BTreeMap, BTreeSet, HashMap};

use reify_core::DefinitionName;

use crate::definition_list::Definition;
use crate::hop_declarations::next_definitions;
use crate::table_affects::HandedPath;
use crate::table_walk::{argument_units, walk, written_instances};
use crate::unit::PathArgument;

/// What the arguments written by path in a program hand its definitions.
pub(crate) struct HandedPaths<'d> {
    /// The paths each definition is handed, each ordered; a definition handed
    /// none is not listed.
    pub(crate) by_definition: HashMap<&'d DefinitionName, Vec<HandedPath>>,
    /// Of every path written and each it continues as, those that may bring an
    /// instance: an argument written for one, or its guard, may make one.
    pub(crate) bringing: BTreeSet<HandedPath>,
}

impl<'d> HandedPaths<'d> {
    /// Of the arguments written in the tables of `definitions`.
    pub(crate) fn of(definitions: &HashMap<&'d DefinitionName, &'d Definition>) -> Self {
        let candidates = candidates(definitions);
        let by_definition = definitions
            .values()
            .filter_map(|definition| {
                let handed: Vec<HandedPath> = candidates
                    .keys()
                    .filter(|path| resolves(definitions, definition, path))
                    .cloned()
                    .collect();
                (!handed.is_empty()).then_some((&definition.name, handed))
            })
            .collect();
        let bringing = candidates
            .into_iter()
            .filter_map(|(path, brings)| brings.then_some(path))
            .collect();
        Self {
            by_definition,
            bringing,
        }
    }
}

/// Every path written by path in `definitions`' tables, and each path it
/// continues as below its first hop, with whether an argument written for it
/// may make an instance, looking into the functions it calls.
fn candidates(definitions: &HashMap<&DefinitionName, &Definition>) -> BTreeMap<HandedPath, bool> {
    let mut found = BTreeMap::new();
    for definition in definitions.values() {
        walk(&definition.members, &mut Vec::new(), &mut |member, _| {
            for written in written_instances(member) {
                for argument in written.path_arguments {
                    let brings = argument_units(&argument.argument).any(|unit| {
                        let unit = definition.units.get(unit);
                        unit.may_make_instances_looking_into_functions()
                    });
                    let mut next = path_handed(argument);
                    while let Some(path) = next {
                        next = path.below();
                        *found.entry(path).or_default() |= brings;
                    }
                }
            }
        });
    }
    found
}

/// The path `path`, an argument written by path, hands the instance its
/// braces are written on: the one conversion of such an argument. `None`
/// for one that passes through no sub, which no lowering writes
/// ([`PathArgument::through`]).
pub(crate) fn path_handed(path: &PathArgument) -> Option<HandedPath> {
    HandedPath::new(path.through.clone(), path.argument.parameter.clone()).ok()
}

/// The arguments `paths`, written by path in one braces body, as what they
/// hand the instance the braces are written on: the path of each, and
/// whether it is under a braces guard.
pub fn written_paths(paths: &[PathArgument]) -> impl Iterator<Item = (HandedPath, bool)> + '_ {
    paths
        .iter()
        .filter_map(|path| Some((path_handed(path)?, path.argument.guard.is_some())))
}

/// Whether `path` resolves in `definition`: a path may pass through its
/// first hop there, by [`next_definitions`], and through every declaration
/// of that name the rest resolves, its last name a parameter.
fn resolves(
    definitions: &HashMap<&DefinitionName, &Definition>,
    definition: &Definition,
    path: &HandedPath,
) -> bool {
    next_definitions(definition, path.first(), |name| {
        definitions.get(name).copied()
    })
    .is_some_and(|next| {
        next.iter().all(|next| match path.below() {
            Some(below) => resolves(definitions, next.definition, &below),
            None => next
                .definition
                .members
                .declares_parameter(path.parameter().as_str()),
        })
    })
}
