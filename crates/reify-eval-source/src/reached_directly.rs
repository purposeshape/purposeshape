//! What each source of a definition's own table reaches directly one level
//! below (docs/solve-specification.md 1, "Reads directly"; introduced by
//! #13160): each instance below its value comes into without passing
//! through another unknown some solve decides, and by what. The instance
//! layer composes this list down to an objective any number of levels
//! below.
//!
//! It is read over the closures that leave out the edges through a solve,
//! exactly as a source's reach of those instances is read over the others
//! ([`AffectClosures::below_instances`]), so every route the closures hold
//! a value by is in it, and none is listed again here: an argument by name
//! or by path, its guard, the `auto`s written in it, a path handed on, a
//! constructor call's arguments, and whether the instance exists. One route
//! is no input of the instance's: the names of the writer its braces read
//! ([`AffectClosures::braces_reads`]).

use std::collections::BTreeMap;

use reify_core::{DefinitionName, PathStep};

use crate::affect_closures::AffectClosures;
use crate::affect_forms::Form;
use crate::affect_sources::Sources;
use crate::table_affects::{BelowDirectly, ReachedDirectly, Source};
use crate::table_walk::walk;

/// The routes by which a form's sources come directly into the instances
/// one level below it, each instance once, in table order.
pub(crate) struct DirectRoutes {
    below: Vec<RoutesInto>,
}

/// The routes into one instance below.
struct RoutesInto {
    steps: Vec<PathStep>,
    /// The sources that reach it whole.
    whole: Sources,
    /// The sources that come in by each input, named as a source of the
    /// instance's tables: a parameter, a path it is handed, or a name of
    /// its writer its braces read.
    inputs: BTreeMap<Source, Sources>,
}

impl RoutesInto {
    /// Adds `sources`, of `definition`'s table, as coming in by `input`.
    ///
    /// # Panics
    ///
    /// If `input` is an `auto`: an instance is given parameters, paths and
    /// names of its writer, and an `auto` written in one of those is a
    /// source of it.
    fn comes_in_by(&mut self, definition: &DefinitionName, input: Source, sources: Sources) {
        assert!(
            !matches!(input, Source::Auto(_)),
            "what `{definition:?}` gives the instance below at {:?} is a parameter, a path or a \
             name of its writer, never an unknown: {input:?}",
            self.steps
        );
        self.inputs.entry(input).or_default().extend(sources);
    }
}

impl DirectRoutes {
    /// Those of `form`. `direct` must be the closures that leave out the
    /// edges through a solve: the others say what a source reaches by any
    /// route.
    pub(crate) fn of<'d>(direct: &AffectClosures<'_, 'd>, form: Form<'d>) -> Self {
        assert!(
            !direct.follows_solves(),
            "what a source reaches directly is read over the direct closures"
        );
        let definition = &form.definition.name;
        let mut routes = DirectRoutes { below: Vec::new() };
        for instance in direct.below_instances(form) {
            let into = routes.at(instance.steps);
            into.whole.extend(instance.whole);
            for (input, sources, _) in instance.inputs {
                into.comes_in_by(definition, input, sources);
            }
        }
        walk(
            &form.definition.members,
            &mut Vec::new(),
            &mut |member, _| {
                for below in direct.forms().written(form, member) {
                    for (name, sources) in direct.braces_reads(form, below) {
                        routes.at(below.key.steps()).comes_in_by(
                            definition,
                            Source::Writer(name),
                            sources,
                        );
                    }
                }
            },
        );
        routes
    }

    /// The routes into the instance at `steps`, which several members may
    /// write: a sub declared in both arms of a `where` is one instance.
    fn at(&mut self, steps: Vec<PathStep>) -> &mut RoutesInto {
        let at = match self.below.iter().position(|held| held.steps == steps) {
            Some(at) => at,
            None => {
                self.below.push(RoutesInto {
                    steps,
                    whole: Sources::new(),
                    inputs: BTreeMap::new(),
                });
                self.below.len() - 1
            }
        };
        &mut self.below[at]
    }

    /// Each instance `source` reaches directly, and how.
    pub(crate) fn reached_by(&self, source: &Source) -> Vec<BelowDirectly> {
        self.below
            .iter()
            .filter_map(|into| {
                let reached = if into.whole.contains(source) {
                    ReachedDirectly::Whole
                } else {
                    let inputs: Vec<Source> = into
                        .inputs
                        .iter()
                        .filter(|(_, sources)| sources.contains(source))
                        .map(|(input, _)| input.clone())
                        .collect();
                    if inputs.is_empty() {
                        return None;
                    }
                    ReachedDirectly::Inputs(inputs)
                };
                Some(BelowDirectly {
                    steps: into.steps.clone(),
                    reached,
                })
            })
            .collect()
    }
}

#[cfg(test)]
mod tests;
