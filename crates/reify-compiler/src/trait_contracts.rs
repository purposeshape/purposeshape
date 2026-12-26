//! What the trait contracts in a module's scope give an entity's expressions:
//! the members each trait declares, for qualified access; the instance
//! associated fns an `obj.(Trait::fn)(…)` call can dispatch to; and the member
//! types of the traits a type parameter is bound by.

use std::collections::{HashMap, HashSet};

use reify_core::Type;

use crate::scope::{AssocFnDispatchCandidate, CompilationScope};
use crate::types::{
    CompiledAssocFn, CompiledTrait, DefaultKind, RequirementKind, default_fn_type_param_names,
};

/// The trait contracts of one module's scope, as its entities' expressions
/// read them.
#[derive(Debug, Clone)]
pub struct TraitContracts {
    /// Each trait's member names, required or default-providing.
    members: HashMap<String, HashSet<String>>,
    /// Each trait's instance assoc fns, every overload of each method.
    assoc_fn_overloads: HashMap<String, HashMap<String, Vec<AssocFnDispatchCandidate>>>,
    /// The value-bearing member types of each trait [`Self::build`] was asked
    /// for.
    member_types: HashMap<String, HashMap<String, Type>>,
}

impl TraitContracts {
    /// The contracts of the traits `trait_registry` binds, each trait fn's
    /// signature as its trait's compile resolved it. Only a trait
    /// `member_types_of` accepts gets its member types, since only a
    /// type-parameter bound reads them.
    pub(crate) fn build(
        trait_registry: &HashMap<String, &CompiledTrait>,
        member_types_of: impl Fn(&str) -> bool,
    ) -> Self {
        let mut contracts = Self {
            members: HashMap::new(),
            assoc_fn_overloads: HashMap::new(),
            member_types: HashMap::new(),
        };
        for (trait_name, compiled_trait) in trait_registry {
            contracts
                .members
                .insert(trait_name.clone(), member_names(compiled_trait));
            let overloads = assoc_fn_overloads(compiled_trait);
            if !overloads.is_empty() {
                contracts
                    .assoc_fn_overloads
                    .insert(trait_name.clone(), overloads);
            }
            if member_types_of(trait_name) {
                let member_types: HashMap<String, Type> = compiled_trait
                    .value_bearing_members()
                    .map(|(name, ty)| (name.to_owned(), ty.clone()))
                    .collect();
                contracts
                    .member_types
                    .insert(trait_name.clone(), member_types);
            }
        }
        contracts
    }

    /// The traits this holds a contract for.
    #[cfg(test)]
    pub(crate) fn trait_names(&self) -> impl Iterator<Item = &str> {
        self.members.keys().map(String::as_str)
    }

    /// Fill `scope` as [`Self::apply_calls`] and [`Self::apply_bounds`] do,
    /// moving the contracts into it rather than copying them, for a scope
    /// built with its own contracts.
    pub(crate) fn apply(
        mut self,
        scope: &mut CompilationScope<'_>,
        type_params: impl IntoIterator<Item = (String, Vec<String>)>,
    ) {
        fill_bounds(scope, type_params, |bound| self.member_types.remove(bound));
        scope.trait_members.extend(self.members);
        scope
            .trait_assoc_fn_overloads
            .extend(self.assoc_fn_overloads);
    }

    /// Fill `scope`'s trait member index, for qualified access, and its
    /// instance assoc-fn dispatch candidates.
    pub fn apply_calls(&self, scope: &mut CompilationScope<'_>) {
        for (trait_name, members) in &self.members {
            scope
                .trait_members
                .insert(trait_name.clone(), members.clone());
        }
        for (trait_name, overloads) in &self.assoc_fn_overloads {
            scope
                .trait_assoc_fn_overloads
                .insert(trait_name.clone(), overloads.clone());
        }
    }

    /// Fill `scope`'s type-parameter bounds from `type_params`, each a type
    /// parameter's name and the names of the traits bounding it, and the
    /// member types of each bound trait, for a member read through a type
    /// parameter.
    pub fn apply_bounds(
        &self,
        scope: &mut CompilationScope<'_>,
        type_params: impl IntoIterator<Item = (String, Vec<String>)>,
    ) {
        fill_bounds(scope, type_params, |bound| {
            self.member_types.get(bound).cloned()
        });
    }
}

/// Fill `scope`'s type-parameter bounds from `type_params`, and the member
/// types `member_types` gives each bound trait, asked once per bound written.
fn fill_bounds(
    scope: &mut CompilationScope<'_>,
    type_params: impl IntoIterator<Item = (String, Vec<String>)>,
    mut member_types: impl FnMut(&str) -> Option<HashMap<String, Type>>,
) {
    for (name, bounds) in type_params {
        for bound in &bounds {
            if let Some(types) = member_types(bound) {
                scope.trait_member_types.insert(bound.clone(), types);
            }
        }
        scope.type_param_bounds.insert(name, bounds);
    }
}

/// The symbol a call of `assoc_fn`, an instance associated function of the
/// conformer `conformer`, lowers to: the one the post-entity registration
/// pass names its per-conformer function by.
// G-allow: reify-eval-source's unit_content::dispatched_by_meaning calls this, reached in production from the session layer (#10551); the corpus runner exercises it until then
pub fn assoc_fn_symbol(conformer: &str, assoc_fn: &CompiledAssocFn) -> String {
    crate::expr::instance_assoc_fn_symbol(conformer, &assoc_fn.trait_name, &assoc_fn.fn_name)
}

/// The names of `compiled_trait`'s members: each it requires, and each
/// default it provides.
fn member_names(compiled_trait: &CompiledTrait) -> HashSet<String> {
    let mut members: HashSet<String> = compiled_trait
        .required_members
        .iter()
        .map(|m| m.name.clone())
        .collect();
    for default in &compiled_trait.defaults {
        if let Some(n) = &default.name {
            members.insert(n.clone());
        }
    }
    members
}

/// `(method) → Vec<AssocFnDispatchCandidate>` for `compiled_trait`, so the
/// `obj.(Trait::fn)(…)` dispatch arm (expr.rs, ε #3943) can resolve the
/// correct overload by arg types and type the lowered call from the RESOLVED
/// candidate — registration-order independent (the per-conformer
/// CompiledFunction is injected into ctx.functions only by the post-entity
/// pass).
///
/// Every candidate reads the signature the trait's compile resolved, in the
/// trait's module; no written type is resolved here. A required (bodyless)
/// fn's `CompiledAssocFnSig` was resolved with no type params in scope. A
/// default-providing fn's stored `sig` was resolved with the fn's and the
/// trait's type params in scope ([`default_fn_type_param_names`]; PRD
/// cross-module-lexical-scoping C-E8), and its candidate is generic iff that
/// scope is non-empty.
///
/// Accumulates ALL overloads into per-method Vecs (replaces the old
/// name-keyed `assoc_fn_returns: HashMap<String, Type>` which was
/// last-write-wins). Required fns and defaults with the same name push
/// independently; the dispatch arm resolves by arity + param types.
fn assoc_fn_overloads(
    compiled_trait: &CompiledTrait,
) -> HashMap<String, Vec<AssocFnDispatchCandidate>> {
    let mut assoc_fn_overloads: HashMap<String, Vec<AssocFnDispatchCandidate>> = HashMap::new();
    for req in &compiled_trait.required_members {
        if let RequirementKind::Fn(sig) = &req.kind
            && sig.has_self
        {
            assoc_fn_overloads
                .entry(sig.name.clone())
                .or_default()
                .push(AssocFnDispatchCandidate::new(sig.clone(), &HashSet::new()));
        }
    }
    for default in &compiled_trait.defaults {
        if let DefaultKind::Fn { fn_def, sig } = &default.kind
            && sig.has_self
        {
            // The scope the trait's compile resolved `sig` with: the fn's own
            // type params and the trait's, so a generic default's candidate is
            // generic.
            let sig_type_params = default_fn_type_param_names(
                fn_def,
                compiled_trait.type_params.iter().map(|tp| tp.name.as_str()),
            );
            assoc_fn_overloads
                .entry(sig.name.clone())
                .or_default()
                .push(AssocFnDispatchCandidate::new(sig.clone(), &sig_type_params));
        }
    }
    assoc_fn_overloads
}
