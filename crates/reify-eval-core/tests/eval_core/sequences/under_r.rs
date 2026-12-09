//! Builders the tests of a probe's trials share for small designs under
//! one root scope, r over the members input "r.m": the design itself, paths
//! and bindings by named steps, and the reference once it has answered a
//! probe.

use super::design::{
    Bind, Decl, Inputs, Key, ModelPath, Val, declaration, declarer, inputs, members, named, path,
    root, scope, step,
};
use super::reference::Reference;

/// The root scope r over "r.m" holding `held`, beside `others`.
pub fn r<'a>(
    held: impl IntoIterator<Item = (&'a str, Decl)>,
    others: impl IntoIterator<Item = (Key, Val)>,
) -> Inputs {
    let held = members(held.into_iter().map(|(name, decl)| (step(name), decl)));
    let mut all = inputs([(root("r"), declaration(scope("r.m"))), (named("r.m"), held)]);
    all.extend(others);
    all
}

/// The path `steps` down from r, each step named.
pub fn at(steps: &[&str]) -> ModelPath {
    path("r", steps.iter().map(|name| step(name)))
}

/// A binding to the place `steps` down from the declarer, each named.
pub fn read(steps: &[&str]) -> Bind {
    declarer(steps.iter().map(|name| step(name)))
}

/// The reference of `design` once it has answered the probe at `probe`.
pub fn probed(design: &Inputs, probe: &ModelPath) -> Reference {
    let mut reference = Reference::new(design.clone());
    reference.answer(probe).expect("the design is valid");
    reference
}
