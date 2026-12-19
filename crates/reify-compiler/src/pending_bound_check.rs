//! The deferred bound-check queue entry, [`PendingBoundCheck`].
//!
//! A leaf module: it imports only `reify_core` and `reify_ir`, so every
//! producer (`entity`, `connect`, `forall_elaborate`) and the consumer
//! (`compile_builder::entities_phase::phase_pending_bound_checks`) import it
//! downward without closing a module cycle (INV-ARCH-1,
//! `scripts/module-scc-baseline.json`).

use reify_core::{SourceSpan, Type};
use reify_ir::{CompiledExpr, TypeParam};

/// A deferred bound check to be executed after all structures are compiled.
/// This ensures forward references are resolved correctly.
///
/// Two distinct paths produce pending bound checks:
/// - **SubComponent**: a `sub x = Foo<Bar>()` instantiation where type_params
///   are not yet known (resolved from the template registry in the post-pass).
/// - **TraitConformance**: a `structure def X : Trait<Arg>` declaration where
///   type_params are already known from the compiled trait definition.
pub(crate) enum PendingBoundCheck {
    /// Deferred check for a sub-component instantiation of a generic structure.
    /// The type_params are resolved from the template registry during the
    /// post-compilation pass, since the target structure may not yet be compiled.
    SubComponent {
        type_args: Vec<Type>,
        target_name: String,
        span: SourceSpan,
    },
    /// Deferred check for trait conformance with type arguments.
    /// The type_params are known at construction time from the compiled trait.
    TraitConformance {
        type_params: Vec<TypeParam>,
        type_args: Vec<Type>,
        target_name: String,
        span: SourceSpan,
    },
    /// Deferred call-site conformance check for a trait-typed param slot.
    /// Enqueued at the sub-compile site; dispatched in the post-compilation
    /// pass where both the template registry and trait registry are available.
    ///
    /// Carries the full `CompiledExpr` so the conformance walker can recurse
    /// into nested `OptionSome` / `ListLiteral` / `SetLiteral` / `MapLiteral`
    /// nodes and derive `arg_call_name` from any nested `FunctionCall` for the
    /// existing `Real|Int → StructureRef` promotion.
    ///
    /// **Why owned, not `Rc`/borrowed (task 2280):** storing an `Rc<CompiledExpr>`
    /// here instead of an owned value yields no benefit in practice: the
    /// `compiled_args` local that produces this field is subsequently moved into
    /// `SubComponentDecl.args: Vec<(String, CompiledExpr)>` (see the
    /// `MemberDecl::Sub` arm of `entity::compile_entity`, which clones each arg
    /// into its `TraitArgConformance` push and later moves `compiled_args` into
    /// `SubComponentDecl { args: compiled_args, .. }`).  If the pending check
    /// holds an `Rc`, converting back to the owned vec requires
    /// `Rc::try_unwrap`, which fails (refcount > 1) and falls back to
    /// `(*rc).clone()` — still one full deep clone per arg.
    /// A real win needs a broader refactor: either switch `SubComponentDecl.args`
    /// globally to `Vec<(String, Rc<CompiledExpr>)>` (~15 touch-sites across four
    /// crates) or introduce a `CompilationCtx`-owned arena (see
    /// `compile_builder/ctx.rs`).  Both are out of scope for this observational
    /// task.  Timing bench:
    ///   `crates/reify-compiler/tests/harness_traits/trait_arg_conformance_bench.rs`
    ///   `cargo test -p reify-compiler --test harness_traits -- trait_arg_conformance_bench:: --ignored --nocapture`
    TraitArgConformance {
        target_name: String,
        arg_name: String,
        compiled_arg: CompiledExpr,
        span: SourceSpan,
    },
    /// Deferred full per-argument constructor check, field NAME then field
    /// TYPE (`conformance::arg_conformance::check_ctor_named_arg`), for a
    /// construction surface whose argument names nothing else validates:
    /// today the `connect` connector block, `connect a -> b : T { field = v }`.
    /// The sub `= T(...)` form still queues `TraitArgConformance`; its
    /// unknown-name gap is #6946.
    CtorNamedArg {
        target_name: String,
        arg_name: String,
        compiled_arg: CompiledExpr,
        span: SourceSpan,
    },
}
