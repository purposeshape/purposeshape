//! Where a row is asked (docs/prds/solve-on-the-core.md 5.4, leaf η
//! #11843): a decision row at its unknown's decision node, below its
//! owner's `solves` at the unknown's own step, or, where a writer above
//! claimed the unknown by writing `auto` for the place the row names, at
//! that writer's decision node, read from the planning nodes; a `check` row
//! at its instance's summary; a `problem` row at its instance's `problem`
//! (leaf ψ₄, #12087); every other row at its path. evaluate_step asks the
//! rows where this module says.

use std::collections::HashMap;

use reify_core::{AutoAnchor, AutoSite, AutoSiteSegment, DefinitionName, InstancePath, PathStep};
use reify_eval_instances::affect::{Input, Reached};
use reify_eval_instances::{Host, HostAnswer, Loaded};

use crate::expectation::Form;

/// Where the row at `path` of `form` is asked: a decision row at its
/// unknown's decision node, below its owner's `solves` at the unknown's own
/// step (docs/prds/solve-on-the-core.md 5.4), which the host answers with
/// the decision; a `check` row at its instance's summary, whose `check`
/// meets it (leaf η #11843); a `problem` row at its instance's `problem`
/// (leaf ψ₄ #12087); every other row at its path. A decision row whose last
/// step names no unknown is asked at its path, and its answer misses it.
pub fn asked_at(path: &InstancePath, form: &Form) -> InstancePath {
    match form {
        Form::Decision(_) => decision_node(path).unwrap_or_else(|| path.clone()),
        Form::Check(_) => summary_below(path),
        Form::Problem(_) => problem_below(path),
        _ => path.clone(),
    }
}

/// Where a decision row is asked, by its path, where that is not its
/// owner's own decision node ([`decision_node`]): an unknown a writer
/// above claimed by writing `auto` for the place the row names.
pub type DecisionNodes = HashMap<InstancePath, InstancePath>;

/// Where the row at `path` of `form` is asked: as [`asked_at`] says, a
/// decision row where `nodes` names a claimed unknown's decision node.
pub fn asked_in(path: &InstancePath, form: &Form, nodes: &DecisionNodes) -> InstancePath {
    match (form, nodes.get(path)) {
        (Form::Decision(_), Some(node)) => node.clone(),
        _ => asked_at(path, form),
    }
}

/// The decision node of each decision row of `rows` whose place an
/// instance above its owner claimed, read from the planning nodes of
/// `loaded` on `host`, which must be a host of its own, so that the rows'
/// sessions ask nothing the rows do not (leaf η #11843). A row names the
/// place the unknown's value is, and the corpus writes a claimed unknown's
/// rows there (`Asm.a.len` for `Asm/auto[a.len]`): where the owner's
/// planning node lists no unknown at the row's last step, the nearest
/// instance above whose planning node lists an unknown at the `/auto` site
/// of exactly that place (the row's steps below it, a member as the
/// argument it fills, a made instance as its call chain) is the owner. A
/// row no planning node claims is asked at its owner's node, and its
/// answer misses it.
pub fn decision_nodes(
    host: &mut Host,
    loaded: &Loaded,
    rows: &[(&InstancePath, &Form)],
) -> DecisionNodes {
    let mut plannings: HashMap<(DefinitionName, Vec<PathStep>), Vec<Vec<PathStep>>> =
        HashMap::new();
    let mut unknowns_at = |host: &mut Host, root: &DefinitionName, instance: &[PathStep]| {
        plannings
            .entry((root.clone(), instance.to_vec()))
            .or_insert_with(|| {
                let steps = instance.iter().cloned().chain([PathStep::Solves]).collect();
                let Ok(solves) = InstancePath::from_steps(root.clone(), steps) else {
                    return Vec::new();
                };
                match host.answer(loaded, &solves) {
                    Ok(HostAnswer::Planning(planning)) => planning
                        .groups
                        .into_iter()
                        .flat_map(|group| group.unknowns)
                        .collect(),
                    _ => Vec::new(),
                }
            })
            .clone()
    };
    let mut nodes = DecisionNodes::new();
    for (path, form) in rows {
        if !matches!(form, Form::Decision(_)) || nodes.contains_key(*path) {
            continue;
        }
        let mut steps = path.steps().to_vec();
        for _ in 0..path.steps().len() {
            let Some((last, owner)) = steps.split_last() else {
                break;
            };
            let node = if unknowns_at(host, path.root(), owner).contains(&vec![last.clone()]) {
                (steps != path.steps()).then(|| {
                    owner
                        .iter()
                        .cloned()
                        .chain([PathStep::Solves, last.clone()])
                        .collect::<Vec<_>>()
                })
            } else {
                (0..owner.len()).rev().find_map(|depth| {
                    let (instance, below) = steps.split_at(depth);
                    unknowns_at(host, path.root(), instance)
                        .into_iter()
                        .find(|unknown| {
                            matches!(unknown.as_slice(), [PathStep::Auto(site)] if site_names(site, below))
                        })
                        .map(|unknown| {
                            instance
                                .iter()
                                .cloned()
                                .chain([PathStep::Solves])
                                .chain(unknown)
                                .collect::<Vec<_>>()
                        })
                })
            };
            if let Some(node) = node {
                if let Ok(node) = InstancePath::from_steps(path.root().clone(), node) {
                    nodes.insert((*path).clone(), node);
                }
                break;
            }
            if unknowns_at(host, path.root(), owner).contains(&vec![last.clone()]) {
                break;
            }
            match passed_through(host, loaded, path.root(), &steps) {
                Some(next) => steps = next,
                None => break,
            }
        }
    }
    nodes
}

/// The place whose value the argument at `steps` passes through: where
/// that argument is written for a parameter of an instance whose writer
/// gives it from one parameter of its own alone (`t = leaf_t`), that
/// parameter of the writer, so a row written where the value lands is asked
/// at the unknown that decides it (`TopPass.m.leaf.t` for
/// `TopPass/auto[m.leaf_t]`); none where no one input of the writer reaches
/// that parameter, read from the writer's `problem` on `host`.
fn passed_through(
    host: &mut Host,
    loaded: &Loaded,
    root: &DefinitionName,
    steps: &[PathStep],
) -> Option<Vec<PathStep>> {
    let [writer @ .., child, PathStep::Member(parameter)] = steps else {
        return None;
    };
    let problem = writer
        .iter()
        .cloned()
        .chain([PathStep::Problem])
        .collect();
    let problem = InstancePath::from_steps(root.clone(), problem).ok()?;
    let Ok(HostAnswer::Problem(problem)) = host.answer(loaded, &problem) else {
        return None;
    };
    let mut from = problem.relation.inputs.iter().filter_map(|input| {
        let reaches = input.reach.below.iter().any(|below| {
            below.steps == [child.clone()]
                && matches!(
                    &below.reached,
                    Reached::Inputs(inputs) if inputs.contains(&Input::Parameter(parameter.clone()))
                )
        });
        match &input.input {
            Input::Parameter(name) if reaches => Some(name.clone()),
            _ => None,
        }
    });
    let name = from.next()?;
    if from.next().is_some() {
        return None;
    }
    Some(writer.iter().cloned().chain([PathStep::Member(name)]).collect())
}

/// Whether the `/auto` site `site` names the place at `below`, steps below
/// its owner: its anchor the first step's member, and each further step
/// the argument it fills or the call chain of the made instance it opens.
fn site_names(site: &AutoSite, below: &[PathStep]) -> bool {
    let Some((PathStep::Member(first), rest)) = below.split_first() else {
        return false;
    };
    let anchored = matches!(site.anchor(), AutoAnchor::Member { name, key: None } if name == first);
    anchored
        && site.segments().len() == rest.len()
        && site
            .segments()
            .iter()
            .zip(rest)
            .all(|(segment, step)| match (segment, step) {
                (AutoSiteSegment::Argument(name), PathStep::Member(member)) => name == member,
                (AutoSiteSegment::Chain(chain), PathStep::Made(made)) => chain == made,
                _ => false,
            })
}

/// The summary of the instance at `path`.
fn summary_below(path: &InstancePath) -> InstancePath {
    let steps = path
        .steps()
        .iter()
        .cloned()
        .chain([PathStep::Summary])
        .collect();
    InstancePath::from_steps(path.root().clone(), steps)
        .unwrap_or_else(|error| panic!("an instance's summary is a path: {error}"))
}

/// The problem of the instance at `path`, where a `problem` row is asked
/// (leaf ψ₄, #12087).
fn problem_below(path: &InstancePath) -> InstancePath {
    let steps = path
        .steps()
        .iter()
        .cloned()
        .chain([PathStep::Problem])
        .collect();
    InstancePath::from_steps(path.root().clone(), steps)
        .unwrap_or_else(|error| panic!("an instance's problem is a path: {error}"))
}

/// The decision node of the unknown at `path`: its owner's `solves`, then
/// the unknown's own step, a member or an `/auto[...]`.
pub fn decision_node(path: &InstancePath) -> Option<InstancePath> {
    let (last, owner) = path.steps().split_last()?;
    if !matches!(last, PathStep::Member(_) | PathStep::Auto(_)) {
        return None;
    }
    let steps = owner
        .iter()
        .cloned()
        .chain([PathStep::Solves, last.clone()])
        .collect();
    InstancePath::from_steps(path.root().clone(), steps).ok()
}

/// The instance whose solve decides the unknown of the decision node
/// `node`: the one above its `solves`. None where `node` is no decision
/// node.
pub fn owner_of(node: &InstancePath) -> Option<InstancePath> {
    let solves = node
        .steps()
        .iter()
        .rposition(|step| *step == PathStep::Solves)?;
    InstancePath::from_steps(node.root().clone(), node.steps()[..solves].to_vec()).ok()
}

/// The summary of the instance at `root`.
pub fn summary_of(root: &DefinitionName) -> InstancePath {
    InstancePath::from_steps(root.clone(), vec![PathStep::Summary])
        .unwrap_or_else(|error| panic!("a root's summary is a path: {error}"))
}
