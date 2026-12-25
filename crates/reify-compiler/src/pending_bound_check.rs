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
/// Producers queue into `CompilationCtx::pending_bound_checks` while compiling
/// declarations; `phase_pending_bound_checks` drains the queue once every
/// template is in the registry. Each variant documents its own producer.
pub(crate) enum PendingBoundCheck {
    /// Deferred check for a sub-component instantiation of a generic structure,
    /// `sub x = Foo<Bar>()`. The type_params are resolved from the template
    /// registry during the post-compilation pass, since the target structure may
    /// not yet be compiled.
    SubComponent {
        type_args: Vec<Type>,
        target_name: String,
        span: SourceSpan,
    },
    /// Deferred check for trait conformance with type arguments,
    /// `structure def X : Trait<Arg>`. The type_params are known at
    /// construction time from the compiled trait.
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
    /// today the `connect` connector block, `connect a -> b : T { field = v }`,
    /// queued by `connect::compile_connection` and, for a `forall` over a
    /// deferred-count collection, by `forall_elaborate`'s capture.
    /// The sub `= T(...)` form still queues `TraitArgConformance`; its
    /// unknown-name gap is #6946.
    CtorNamedArg {
        target_name: String,
        arg_name: String,
        compiled_arg: CompiledExpr,
        span: SourceSpan,
        /// The span of the `forall` declaration whose per-element elaboration
        /// queued this check, or `None` when the check is queued once (a
        /// plain `connect`, or the deferred-count capture).
        ///
        /// This is the drain's dedup window. A resolved `forall` queues one
        /// copy per element, outside its `ForallDiagnosticSink`, so the drain
        /// keeps a diagnostic only if no check sharing the same `Some` span
        /// already reported an equal one: task 7195's invariant, one `forall`
        /// declaration reports each distinct diagnostic once, over the same
        /// one-declaration window the sink uses. A `None` check is never
        /// merged, so distinct statements always report, whatever their
        /// diagnostics' labels say.
        forall_decl: Option<SourceSpan>,
    },
    /// Deferred check of the applied nodes in a structure's declared
    /// type-parameter default, `structure def B<T = Pair<Widget>>`: each is
    /// judged against its head's own bounds once, at the type parameter's
    /// declaration, whether a use site omits the argument (taking the default,
    /// directly, padded into an applied node by the resolver (`H2<Bolt>` for
    /// `H2<A, B = Pair<Widget>>`), or seeded into an `auto:` monomorph) or
    /// not. Every other walk keeps that single home by not descending into a
    /// position holding its head's concrete declared default
    /// (`type_resolution::check_applied_nodes_in`). That is sound only for a
    /// concrete default: one that forwards an earlier parameter
    /// (`T = Pair<A>`) is never seeded into a monomorph
    /// (`classify_non_auto_type_args` rejects it, #6854), and where it is
    /// padded into a use the use-site walk judges it, per use. Queued by
    /// `entity::compile_entity` from the lowered head.
    TypeParamDefault { default: Type, span: SourceSpan },
}
