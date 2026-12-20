//! End-to-end binding of an enum-typed ctor param on a user-module structure
//! (task #5429, PRD `docs/prds/v0_6/uniform-member-access.md` §4 M5 / D8).
//!
//! The defect: `std.tolerancing` is in the default prelude and declares
//! `structure def Fit` (`stdlib/tolerancing.ri:268`), so its name lands in the
//! resolver's `structure_names` set. A user module that declares its own
//! `enum Fit` and a `param fit : Fit` therefore had that param lowered to
//! `Type::StructureRef("Fit")` — the structure-name arm outranks both enum
//! fallbacks — and the ctor-conformance walker then rejected the `Enum(Fit)`
//! argument against a "structure type Fit" param.
//!
//! Which tests are which:
//!
//! * **RED on main** — [`enum_ctor_param_lowers_to_enum_type`] and
//!   [`enum_ctor_emits_no_structure_ref_mismatch`]. These are D8's root claim.
//!   The first forces the fix into the LOWERING (the param's `cell_type`) rather
//!   than into the conformance walker, which could have silenced the diagnostic
//!   while leaving the wrong type in the IR for `match`, member typing and trait
//!   matching to trip over later.
//! * **RED before the #6394 hoist (the enum-variant PAYLOAD axis)** —
//!   [`shadow_payload_field_lowers_to_enum_type`] and
//!   [`shadow_payload_binder_fixture_has_no_errors`]. They were RED while the
//!   `EnumShadowScope` was installed after payload resolution: an
//!   enum-variant payload field typed by the shadowed name lowered to
//!   `Type::StructureRef("Fit")` while every param/let/fn/trait position lowered
//!   to `Type::Enum("Fit")`, so passing that payload's `match` binder to a
//!   same-typed `fn` param failed overload resolution. The first test forces
//!   the fix into the LOWERING, the second pins the leaf `reify check … exits 0`
//!   signal. PRD `docs/prds/v0_6/enum-shadow-coherence.md` §2 R4 / §3 D1.
//! * **RED before #6399 (the type-parameter DEFAULT axis)** — the
//!   `Type-parameter default coherence` section. A `<T = Fit>` default naming a
//!   module-local enum lowered to `Type::StructureRef`, so a bare use filled
//!   from it disagreed with the explicit spelling. It must lower to
//!   `Type::Enum` in every declaration kind that carries type parameters. The
//!   section's conservation guards (green before AND after) keep `StructureRef`
//!   where the shadow set does not apply, and keep a sibling type parameter
//!   ahead of a same-named local enum.
//! * **Imported user-module enums (#5969)** — the section of that name: two
//!   RED rows (an imported `pub enum` shadows a std structure, in a param and
//!   in a type-parameter default) and six guards, green before AND after.
//!   Five fail against a fold admitting more than user enums from a strictly
//!   higher tier; one fails against a generic set that misses an imported
//!   generic enum (#6399).
//! * **Characterization (green on main, must stay green)** —
//!   [`enum_ctor_fixture_constraint_is_satisfied`] and
//!   [`enum_ctor_fixture_binds_the_variant`]. PRD boundary row 9's
//!   user-observable signal: the fixture already evaluates correctly today
//!   (the diagnostic is a Warning, not an Error), and must keep doing so.
//! * **No-overreach guards (green on main AND after)** — the three inline-source
//!   tests in the `No-overreach guards` section. They fail against an over-broad
//!   implementation: a PRELUDE enum must not shadow a LOCAL structure, the stdlib
//!   `Fit` structure must stay reachable from a module with no local `enum Fit`,
//!   and a same-module `structure def N` must still beat a same-module `enum N`.
//!   [`generic_local_enum_shadows_prelude_structure`] pins that a GENERIC local
//!   enum shadows the same way, and a bare use is the §3.9.2 arity error.
//! * **Payload-axis no-overreach guards (green on main AND after, #6394)** —
//!   [`prelude_enum_does_not_shadow_local_structure_in_payload`],
//!   [`payload_field_of_prelude_structure_name_unaffected_without_local_enum`] and
//!   [`local_structure_wins_over_same_named_local_enum_in_payload`]: the group
//!   above, mirrored 1:1 on the phase the #6394 hoist newly covers, so they fail
//!   against a hoist that ALSO widened what enters the shadow set.
//! * **Alias-position coherence (green on main AND after, #6394)** —
//!   [`alias_body_naming_shadowed_enum_agrees_with_param_position`]: with
//!   `phase_aliases` newly inside the scope, alias-position lowering must still
//!   agree with direct-param lowering on both sides of the local-structure
//!   subtraction.
//!
//! A failure in the last four groups is a BEHAVIOUR CHANGE, not an unimplemented
//! feature.
//!
//! **Every helper here goes through the `*_with_stdlib` test-support variants on
//! purpose.** The plain `bootstrap_compile_source` / `bootstrap_eval_source` / `bootstrap_check_source` compile
//! with an EMPTY prelude, where `Fit` is not a structure name at all and the bug
//! does not reproduce — a test written on those is green before AND after the
//! fix, pinning nothing. The one exception is [`compile_entry_importing`], which
//! compiles a multi-module program; its entries import `std.tolerancing`
//! explicitly wherever the std `Fit` structure must be in the prelude.

use reify_compiler::CompiledModule;
use reify_compiler::cfg::CfgSet;
use reify_compiler::module_dag::ModuleResolver;
use reify_compiler::program::{CompiledProgram, compile_program};
use reify_core::{DiagnosticCode, Severity, Type};
use reify_ir::{Satisfaction, TypeParam, Value, VariantPayload};
use reify_test_support::mocks::MockConstraintChecker;
use reify_test_support::{
    cell_value, bootstrap_check_source_with_stdlib, bootstrap_compile_source_with_stdlib, errors_only, get_function_in,
    bootstrap_make_engine, bootstrap_parse_and_compile_with_stdlib,
};

use crate::cell_type_lookup::member_cell_type;

/// The committed PRD fixture: `enum Fit` + `structure def Hole { param fit: Fit }`
/// + `Hole(fit: Fit.Close, nominal: 4mm)`. Landed by dep #5433.
const FIXTURE: &str = include_str!("../../../../tests/prd-gate/fixtures/member_enum_ctor.ri");

/// The committed PRD fixture for the payload axis: `enum Fit` (shadowing the
/// prelude's `structure def Fit`) + `enum Boxed { B { f: Fit } }` +
/// `fn use_fit(f: Fit)`, with a `match` arm handing the payload binder to the
/// fn. Landed with PRD `docs/prds/v0_6/enum-shadow-coherence.md`.
const PAYLOAD_FIXTURE: &str =
    include_str!("../../../../tests/prd-gate/fixtures/shadow_payload_binder.ri");

/// The RESOLVED type of `<enum_name>.<variant>`'s named payload field `<field>`,
/// or a panic naming what WAS available at whichever level missed.
///
/// Mirrors [`member_cell_type`]'s idiom one level deeper (`EnumDef` →
/// `EnumVariantDef` → `VariantPayload::Named`) and for the same reason: a
/// silently renamed enum, variant or field must surface as a named panic rather
/// than making the caller's `assert_eq!` vacuous. A `VariantPayload::Unit` where
/// `Named` was expected panics too — a variant that lost its payload shape would
/// otherwise be indistinguishable from a missing field.
fn variant_payload_field_type(
    module: &CompiledModule,
    enum_name: &str,
    variant: &str,
    field: &str,
) -> Type {
    let enum_def = module
        .enum_defs
        .iter()
        .find(|e| e.name == enum_name)
        .unwrap_or_else(|| {
            panic!(
                "enum {enum_name:?} not found; available: {:?}",
                module.enum_defs.iter().map(|e| &e.name).collect::<Vec<_>>()
            )
        });
    let variant_def = enum_def
        .variants
        .iter()
        .find(|v| v.name == variant)
        .unwrap_or_else(|| {
            panic!(
                "variant {variant:?} not found on enum {enum_name:?}; available: {:?}",
                enum_def
                    .variants
                    .iter()
                    .map(|v| &v.name)
                    .collect::<Vec<_>>()
            )
        });
    let fields = match &variant_def.payload {
        VariantPayload::Named(fields) => fields,
        VariantPayload::Unit => panic!(
            "{enum_name}.{variant} carries VariantPayload::Unit, but a NAMED \
             payload field {field:?} was expected"
        ),
    };
    fields
        .iter()
        .find(|(name, _)| name == field)
        .unwrap_or_else(|| {
            panic!(
                "payload field {field:?} not found on {enum_name}.{variant}; available: {:?}",
                fields.iter().map(|(name, _)| name).collect::<Vec<_>>()
            )
        })
        .1
        .clone()
}

// ── RED on main ──────────────────────────────────────────────────────────────

/// D8's root claim. `Hole.fit` must lower to `Type::Enum("Fit")`.
///
/// On main it is `Type::StructureRef("Fit")` — the prelude's
/// `std.tolerancing.Fit` structure def wins the bare-name race against the
/// module's own `enum Fit`.
#[test]
fn enum_ctor_param_lowers_to_enum_type() {
    let module = bootstrap_compile_source_with_stdlib(FIXTURE);
    let fit = member_cell_type(&module, "Hole", "fit");
    assert_eq!(
        fit,
        Type::Enum("Fit".to_string()),
        "Hole.fit must lower to the module-local `enum Fit`, not the prelude \
         `structure def Fit` from std.tolerancing; got {fit:?}"
    );
}

/// The user-visible symptom: `Hole(fit: Fit.Close, …)` must bind cleanly.
///
/// On main the module carries exactly one `TypeNotConformingToStructureRef`
/// warning — "argument 'fit' has type 'Enum(Fit)' but param 'fit' requires
/// structure type 'Fit'". It is only a Warning because
/// `CTOR_FIELD_CONFORMANCE_SEVERITY` is still `Severity::Warning`; PRD task δ
/// flips that const to Error, at which point this fixture would hard-fail.
///
/// Asserts on the FILTERED code, never a total diagnostic count: the fixture
/// legitimately emits `W_MODULE_DECL_MISSING` (it has no `module` decl).
#[test]
fn enum_ctor_emits_no_structure_ref_mismatch() {
    let module = bootstrap_compile_source_with_stdlib(FIXTURE);

    let mismatches: Vec<_> = module
        .diagnostics
        .iter()
        .filter(|d| d.code == Some(DiagnosticCode::TypeNotConformingToStructureRef))
        .collect();
    assert!(
        mismatches.is_empty(),
        "an enum-typed ctor argument must not be reported as a structure-type \
         mismatch; got: {mismatches:?}"
    );

    let errors: Vec<_> = module
        .diagnostics
        .iter()
        .filter(|d| d.severity == Severity::Error)
        .collect();
    assert!(
        errors.is_empty(),
        "the fixture must compile without errors; got: {errors:?}"
    );
}

// ── Enum-variant payload coherence (R4, #6394) ───────────────────────
//
// PRD `docs/prds/v0_6/enum-shadow-coherence.md` §2 R4 / §3 D1. Both were RED
// before the #6394 hoist, when `resolve_enum_variant_payloads` ran outside the
// `EnumShadowScope`, leaving the payload position the one declared-type
// position in the module that did not see the shadow set.

/// R4's root claim, pinned in the IR. `Boxed.B`'s payload field `f` must lower
/// to `Type::Enum("Fit")`.
///
/// Forces the fix into the LOWERING rather than into the overload/conformance
/// machinery, which could silence
/// [`shadow_payload_binder_fixture_has_no_errors`] while leaving the wrong type
/// in the IR for `match`, member typing and trait matching to trip over later.
/// That leaf test cannot stand in for this one: with shadowing switched off
/// wholesale it stays green, because the payload field and the `fn` param are
/// then both `StructureRef` and still agree.
#[test]
fn shadow_payload_field_lowers_to_enum_type() {
    let module = bootstrap_compile_source_with_stdlib(PAYLOAD_FIXTURE);
    let f = variant_payload_field_type(&module, "Boxed", "B", "f");
    assert_eq!(
        f,
        Type::Enum("Fit".to_string()),
        "`Boxed.B`'s payload field must lower through the SAME shadow set as \
         every param/let/fn/trait position; a `StructureRef` means payload \
         resolution did not see that set (ran outside the \
         `EnumShadowScope`); got {f:?}"
    );
}

/// The LEAF user-observable signal: `reify check
/// tests/prd-gate/fixtures/shadow_payload_binder.ri` exits 0.
///
/// Asserted in-process rather than by shelling out to the CLI: INV-SF-2
/// (`error-severity-exits-nonzero`) makes "zero Error-severity diagnostics" and
/// "exit 0" the same proposition, and the existing cross-phase oracles below
/// assert the same way.
#[test]
fn shadow_payload_binder_fixture_has_no_errors() {
    let module = bootstrap_compile_source_with_stdlib(PAYLOAD_FIXTURE);

    let errors = errors_only(&module);
    assert!(
        errors.is_empty(),
        "the payload-binder fixture must compile without errors \
         (`reify check …` exits 0); got: {:?}",
        errors.iter().map(|d| &d.message).collect::<Vec<_>>()
    );

    // Severity-INDEPENDENT, on purpose: a future change that merely downgraded
    // the overload failure to a Warning would green the check above without
    // fixing anything.
    let overload: Vec<_> = module
        .diagnostics
        .iter()
        .filter(|d| d.message.contains("no matching overload"))
        .map(|d| &d.message)
        .collect();
    assert!(
        overload.is_empty(),
        "no diagnostic of ANY severity may report an overload failure for the \
         payload binder's `use_fit(g)` call; got: {overload:?}"
    );
}

// ── Characterization: boundary row 9's user-observable signal ────────────────

/// `constraint hd > 4mm` with `hd = 4mm + 0.2mm` is satisfied — exactly one
/// constraint entry, and it is `Satisfied`.
#[test]
fn enum_ctor_fixture_constraint_is_satisfied() {
    let result = bootstrap_check_source_with_stdlib(FIXTURE);
    assert_eq!(
        result.constraint_results.len(),
        1,
        "the fixture declares exactly one constraint; got: {:?}",
        result.constraint_results
    );
    assert_eq!(
        result.constraint_results[0].satisfaction,
        reify_ir::Satisfaction::Satisfied,
        "hd (4mm + 0.2mm) > 4mm must be Satisfied; got {:?}",
        result.constraint_results[0]
    );
}

/// The `match fit { Close => … }` arm actually selected: `Test.hd` is 4.2mm and
/// `Test.h`'s `fit` field holds the `Fit::Close` variant.
///
/// Pins BOTH halves on purpose. The scalar alone would still pass if `fit` were
/// bound as some other representation that happened to select the first arm.
#[test]
fn enum_ctor_fixture_binds_the_variant() {
    let compiled = bootstrap_parse_and_compile_with_stdlib(FIXTURE);
    let mut engine = bootstrap_make_engine();
    let result = engine.eval(&compiled);

    match cell_value(&result, "Test", "hd") {
        Value::Scalar { si_value, .. } => assert!(
            (si_value - 0.0042).abs() < 1e-12,
            "Test.hd must stay 0.0042 m (4mm + the Close arm's 0.2mm); got {si_value}"
        ),
        other => panic!("Test.hd: expected Value::Scalar, got {other:?}"),
    }

    let h = cell_value(&result, "Test", "h");
    let fit = match &h {
        Value::StructureInstance(data) => data.fields.get("fit").cloned().unwrap_or_else(|| {
            panic!("Test.h has no `fit` field; got {h:?}");
        }),
        other => panic!("Test.h: expected Value::StructureInstance, got {other:?}"),
    };
    assert_eq!(
        fit,
        Value::enum_unit("Fit", "Close"),
        "Test.h.fit must be the Fit::Close enum variant; got {fit:?}"
    );
}

// ── No-overreach guards (green on main AND after the fix) ────────────────────
//
// Each source starts with a `module test.<name>` decl so `W_MODULE_DECL_MISSING`
// never pollutes these modules (mirrors struct_ctor_field_conformance_tests.rs).

/// A PRELUDE enum must NOT shadow a LOCAL structure. `std.ports_mechanical`
/// declares `enum ThreadSystem` (`ports_mechanical.ri:35`); a user who declares
/// their own `structure def ThreadSystem` must keep `param t : ThreadSystem`
/// lowering to `Type::StructureRef`.
///
/// This is why #5429 needs its own thread-local rather than hoisting the
/// existing `RESOLUTION_ENUM_NAMES` fallback above the structure arm: that set
/// is prelude ++ local, and hoisting it would silently retype this param to the
/// stdlib enum.
#[test]
fn prelude_enum_does_not_shadow_local_structure() {
    const SOURCE: &str = r#"
module test.prelude_enum_vs_local_structure

structure def ThreadSystem {
    param x: Length = 1mm
}

structure def Consumer {
    param t: ThreadSystem
}
"#;
    let module = bootstrap_compile_source_with_stdlib(SOURCE);
    let t = member_cell_type(&module, "Consumer", "t");
    assert_eq!(
        t,
        Type::StructureRef("ThreadSystem".to_string()),
        "a local `structure def ThreadSystem` must win over the PRELUDE \
         `enum ThreadSystem`; got {t:?}"
    );
}

/// With no local `enum Fit` in scope, `param f : Fit` must still reach the
/// stdlib `std.tolerancing.Fit` STRUCTURE (`tolerancing.ri:268`). The fix must
/// not make every `Fit` an enum.
#[test]
fn stdlib_fit_structure_param_unaffected_without_local_enum() {
    const SOURCE: &str = r#"
module test.stdlib_fit_structure

structure def Consumer {
    param f: Fit
}
"#;
    let module = bootstrap_compile_source_with_stdlib(SOURCE);
    let f = member_cell_type(&module, "Consumer", "f");
    assert_eq!(
        f,
        Type::StructureRef("Fit".to_string()),
        "with no local `enum Fit`, `param f : Fit` must keep resolving to the \
         stdlib structure def; got {f:?}"
    );
}

/// The degenerate same-module collision: a module declaring BOTH `enum Fit` and
/// `structure def Fit` keeps today's `StructureRef` answer. The shadow set
/// subtracts the local structure/occurrence names, so most-local-declaration-wins
/// is applied conservatively — no behaviour change where the current answer is
/// at least defensible.
#[test]
fn local_structure_wins_over_same_named_local_enum() {
    const SOURCE: &str = r#"
module test.local_structure_vs_local_enum

enum Fit { A }

structure def Fit {
    param x: Length = 1mm
}

structure def Consumer {
    param f: Fit
}
"#;
    let module = bootstrap_compile_source_with_stdlib(SOURCE);
    let f = member_cell_type(&module, "Consumer", "f");
    assert_eq!(
        f,
        Type::StructureRef("Fit".to_string()),
        "a same-module `structure def Fit` must still beat a same-module \
         `enum Fit`; got {f:?}"
    );
}

/// A GENERIC local enum is in the shadow set like a plain one (ruling
/// esc-6955-5; PRD `docs/prds/v0_6/enum-shadow-coherence.md` boundary row 7 as
/// amended). Its bare `Fit` is the local enum, not the prelude
/// `std.tolerancing` structure, and takes the spec §3.9.2 arity check: the
/// coded `enum 'Fit'` arity error names the enum, and the binder poisons the
/// cell with `Type::Error` (task 9358 α₁). Its applied `Fit<Length>` never
/// takes that bare-name check.
///
/// The applied form compiles in a module of its own: the exact diagnostic
/// count belongs to the bare use, which is what the ruling decides. The applied
/// form is not clean today: it is bound against the prelude structure `Fit`,
/// which takes no type arguments, so it is one coded TypeArgArity Error and a
/// `Type::Error` cell (task 9358 α₁'s anti-cascade). That defect is owned by
/// #11977, which can then assert `Type::Applied` and zero diagnostics here.
#[test]
fn generic_local_enum_shadows_prelude_structure() {
    const BARE: &str = r#"
module test.generic_enum_vs_prelude_structure

enum Fit<T> { A { v: T }, B }

structure def Consumer {
    param f: Fit
}
"#;
    const APPLIED: &str = r#"
module test.generic_enum_vs_prelude_structure

enum Fit<T> { A { v: T }, B }

structure def Consumer {
    param g: Fit<Length>
}
"#;
    const ARITY: &str = "E_TYPE_ARG_ARITY: enum 'Fit' expects 1 type argument(s), got 0";

    let bare = bootstrap_compile_source_with_stdlib(BARE);
    assert_eq!(
        bare.diagnostics.len(),
        1,
        "a bare use of a shadowing generic enum is exactly one diagnostic, the \
         §3.9.2 arity error; got: {:?}",
        bare.diagnostics
    );
    let arity = &bare.diagnostics[0];
    assert_eq!(
        arity.severity,
        Severity::Error,
        "the arity diagnostic must be an Error; got: {arity:?}"
    );
    assert!(
        arity.message.contains(ARITY),
        "the one diagnostic must be the §3.9.2 arity error; got: {arity:?}"
    );
    assert_eq!(
        arity.code,
        Some(DiagnosticCode::TypeArgArity),
        "the arity diagnostic is the binder's coded error; got: {arity:?}"
    );
    let f = member_cell_type(&bare, "Consumer", "f");
    assert_eq!(
        f,
        Type::Error,
        "the bare name of a GENERIC local `enum Fit<T>` with no default is the \
         enum's arity error, which poisons the cell; got {f:?}"
    );

    let applied = bootstrap_compile_source_with_stdlib(APPLIED);
    let g = member_cell_type(&applied, "Consumer", "g");
    assert_eq!(
        g,
        Type::Error,
        "the applied `Fit<Length>` is bound against the prelude structure `Fit` \
         (#11977), so its arity error poisons the cell; got {g:?}"
    );
    assert!(
        applied
            .diagnostics
            .iter()
            .any(|d| d.message
                == "E_TYPE_ARG_ARITY: structure 'Fit' expects 0 type argument(s), got 1"),
        "the applied form draws the structure arity error; got: {:?}",
        applied.diagnostics
    );
    let bare_arity: Vec<_> = applied
        .diagnostics
        .iter()
        .filter(|d| d.message.contains(ARITY))
        .collect();
    assert!(
        bare_arity.is_empty(),
        "the applied form must not take the bare-name arity check; got: {bare_arity:?}"
    );
}

// ── Payload-axis no-overreach guards (green on main AND after) ───────────────
//
// C3 conservation guards (PRD `docs/prds/v0_6/enum-shadow-coherence.md` §5 C3),
// green before AND after the #6394 hoist: the `No-overreach guards` group above,
// mirrored 1:1 on enum-variant payload resolution. They do not drive the fix;
// they fail against a hoist that ALSO widened what enters the shadow set. Same
// `module test.<name>` prologue convention as that group, so
// `W_MODULE_DECL_MISSING` never pollutes these modules.

/// A LOCAL `structure def ThreadSystem` must win over the PRELUDE
/// `enum ThreadSystem` (`stdlib/ports_mechanical.ri:35`) in a variant-payload
/// position, exactly as it does in a param position.
///
/// The payload-axis mirror of [`prelude_enum_does_not_shadow_local_structure`],
/// and the only guard in this group naming something the PRELUDE declares as an
/// `enum`. It pins the user-visible property that no prelude enum name may reach
/// the shadow set by ANY route — the nearest live route being the `prelude_enums`
/// slice `resolve_enum_variant_payloads` already receives for its own bare-name
/// fallback, one `.chain()` away from the shadow set.
#[test]
fn prelude_enum_does_not_shadow_local_structure_in_payload() {
    const SOURCE: &str = r#"
module test.payload_prelude_enum_vs_local_structure

structure def ThreadSystem {
    param x: Length = 1mm
}

enum Boxed { B { t: ThreadSystem } }
"#;
    let module = bootstrap_compile_source_with_stdlib(SOURCE);
    let t = variant_payload_field_type(&module, "Boxed", "B", "t");
    assert_eq!(
        t,
        Type::StructureRef("ThreadSystem".to_string()),
        "a local `structure def ThreadSystem` must win over the PRELUDE \
         `enum ThreadSystem` in a variant payload position; got {t:?}"
    );
}

/// With no local `enum Fit` in scope, a payload field `f: Fit` must still reach
/// the stdlib `std.tolerancing.Fit` STRUCTURE (`tolerancing.ri:268`).
///
/// The payload-axis mirror of
/// [`stdlib_fit_structure_param_unaffected_without_local_enum`]: the hoist must
/// not make every `Fit` an enum.
#[test]
fn payload_field_of_prelude_structure_name_unaffected_without_local_enum() {
    const SOURCE: &str = r#"
module test.payload_stdlib_fit_structure

enum Boxed { B { f: Fit } }
"#;
    let module = bootstrap_compile_source_with_stdlib(SOURCE);
    let f = variant_payload_field_type(&module, "Boxed", "B", "f");
    assert_eq!(
        f,
        Type::StructureRef("Fit".to_string()),
        "with no local `enum Fit`, the payload field `f: Fit` must keep resolving \
         to the stdlib structure def; got {f:?}"
    );
}

/// The degenerate same-module collision, on the payload axis: a module declaring
/// BOTH `enum Fit` and `structure def Fit` keeps `StructureRef` for a payload
/// field typed `Fit`.
///
/// The payload-axis mirror of [`local_structure_wins_over_same_named_local_enum`]:
/// `build_enum_shadow_set` leaves out an enum a same-module structure/occurrence
/// name outranks, and that must hold on the newly-covered phase too.
#[test]
fn local_structure_wins_over_same_named_local_enum_in_payload() {
    const SOURCE: &str = r#"
module test.payload_local_structure_vs_local_enum

enum Fit { A }

structure def Fit {
    param x: Length = 1mm
}

enum Boxed { B { f: Fit } }
"#;
    let module = bootstrap_compile_source_with_stdlib(SOURCE);
    let f = variant_payload_field_type(&module, "Boxed", "B", "f");
    assert_eq!(
        f,
        Type::StructureRef("Fit".to_string()),
        "a same-module `structure def Fit` must still beat a same-module \
         `enum Fit` in a variant payload position; got {f:?}"
    );
}

// ── Alias-position coherence (#6394 hoist, `phase_aliases`) ──────────────────
//
// A conservation guard, green before AND after the hoist, for `phase_aliases`,
// which the #6394 hoist newly runs inside the `EnumShadowScope`. Its alias
// DFS reaches the shadow override through `resolve_parameterized_builtin_type`'s
// inner-arg recursion, but with empty structure sets by design (see the
// `aliases_phase` module doc), so a `List<Fit>` alias body is resolved at its use
// site, where shadowing applies exactly as for a direct param. Complements
// `type_alias_compile_tests::{alias_body_shadow_semantics,
// parametric_alias_body_shadow_parity}` (#6259, #6477: bare and parametric bodies).

/// Alias-position lowering must agree with direct-param lowering about a
/// prelude-shadowing local enum, on both sides of the local-structure
/// subtraction.
///
/// Shape A pins that a `type Fits = List<Fit>` body naming a shadowed name
/// lowers its element to `Type::Enum`, exactly as a bare `param f: Fit` does;
/// shape B pins that a same-module `structure def Fit` still beats the local
/// `enum Fit` through the alias.
#[test]
fn alias_body_naming_shadowed_enum_agrees_with_param_position() {
    // Shape A — shadowing active through the alias.
    const SHADOWED: &str = r#"
module test.alias_shadowed_enum

enum Fit { A }

type Fits = List<Fit>

structure def Box {
    param xs: Fits = []
}
"#;
    let module = bootstrap_compile_source_with_stdlib(SHADOWED);
    let xs = member_cell_type(&module, "Box", "xs");
    assert_eq!(
        xs,
        Type::List(Box::new(Type::Enum("Fit".to_string()))),
        "an alias body naming the shadowing local `enum Fit` must lower its \
         element to Type::Enum, agreeing with a direct `param f: Fit`; got {xs:?}"
    );

    // Shape B — the local-structure subtraction, through the same alias.
    const LOCAL_STRUCTURE: &str = r#"
module test.alias_local_structure_vs_local_enum

enum Fit { A }

structure def Fit {
    param x: Length = 1mm
}

type Fits = List<Fit>

structure def Box {
    param xs: Fits = []
}
"#;
    let module = bootstrap_compile_source_with_stdlib(LOCAL_STRUCTURE);
    let xs = member_cell_type(&module, "Box", "xs");
    assert_eq!(
        xs,
        Type::List(Box::new(Type::StructureRef("Fit".to_string()))),
        "a same-module `structure def Fit` must still beat a same-module \
         `enum Fit` through an alias body; got {xs:?}"
    );
}

// ── Cross-phase agreement (esc-5429-1) ───────────────────────────────────────
//
// The shadow set must be visible to EVERY phase that lowers a declared type
// name in the module, not just `phase_entities`. `phase_traits` and
// `phase_fn_signatures` both run BEFORE `phase_entities` in
// `compile_with_prelude_context_checked_with_config`, so a scope installed only
// inside `phase_entities` left trait requirement types and fn signature params
// at `Type::StructureRef("Fit")` while the conforming structure's own param
// lowered to `Type::Enum("Fit")`. The two then disagreed and a module that
// compiled with a WARNING before #5429 failed with a hard ERROR after it —
// a warning-to-error severity regression on previously-valid user code.
//
// Both tests assert on ERROR-severity diagnostics only: the residual
// `TypeNotConformingToStructureRef` WARNING that the pre-#5429 compiler emitted
// is exactly what #5429 removes, but these tests are about the ERROR.

/// A trait requirement typed by a prelude-shadowing local enum must agree with
/// the conforming structure's param type. Regression oracle for
/// `TypeMismatchForTraitMember: expected Fit, got Enum(Fit)`.
#[test]
fn trait_member_typed_by_shadowing_local_enum_conforms() {
    const SOURCE: &str = r#"
module test.trait_member_shadowing_enum

enum Fit { Close, Medium }

trait HasFit {
    param f: Fit
}

structure def C : HasFit {
    param f: Fit = Fit.Close
}
"#;
    let module = bootstrap_compile_source_with_stdlib(SOURCE);
    let errors = errors_only(&module);
    assert!(
        errors.is_empty(),
        "a trait requirement `param f: Fit` must lower through the SAME shadow \
         set as the conforming structure's `param f: Fit`; got errors: {:?}",
        errors.iter().map(|d| &d.message).collect::<Vec<_>>()
    );

    // Pin the DIRECTION of agreement: both sides must be the ENUM, not both
    // left at StructureRef (which would also produce zero errors while silently
    // reverting #5429's root claim).
    let f = member_cell_type(&module, "C", "f");
    assert_eq!(
        f,
        Type::Enum("Fit".to_string()),
        "C.f must still lower to the shadowing local enum; got {f:?}"
    );
}

/// A module-level `fn` whose parameter names the shadowing enum must agree with
/// the calling structure's cell type. Regression oracle for `no matching
/// overload for pick(Enum(Fit)), candidates: pick(Fit) -> Scalar[m]`.
#[test]
fn fn_param_typed_by_shadowing_local_enum_resolves_call() {
    const SOURCE: &str = r#"
module test.fn_param_shadowing_enum

enum Fit { Close, Medium }

fn pick(f: Fit) -> Length {
    match f {
        Close => 1mm,
        Medium => 2mm
    }
}

structure def Consumer {
    param f: Fit = Fit.Close
    let d = pick(f)
}
"#;
    let module = bootstrap_compile_source_with_stdlib(SOURCE);
    let errors = errors_only(&module);
    assert!(
        errors.is_empty(),
        "`fn pick(f: Fit)` must lower its param through the SAME shadow set as \
         the caller's `param f: Fit`, so overload resolution finds the \
         candidate; got errors: {:?}",
        errors.iter().map(|d| &d.message).collect::<Vec<_>>()
    );

    let f = member_cell_type(&module, "Consumer", "f");
    assert_eq!(
        f,
        Type::Enum("Fit".to_string()),
        "Consumer.f must still lower to the shadowing local enum; got {f:?}"
    );
}

// ── Type-parameter default coherence (#6399) ─────────────────────────────────
//
// A type-parameter default (`<T = Fit>`) is a declared-type position like any
// other: when it names a module-local enum it must lower to `Type::Enum`, so a
// bare use filled from the default (`param a : Picked`) agrees with the explicit
// spelling (`param a : Picked<Fit>`). Same `module test.<name>` prologue
// convention as the guard groups above.

/// The declaration kinds whose compiled IR carries a `type_params` list.
#[derive(Debug, Clone, Copy)]
enum DeclKind {
    Structure,
    Trait,
    Function,
    ConstraintDef,
    TypeAlias,
    Enum,
}

/// The lowered `type_params` of the `kind` declaration called `name`, or a panic
/// naming the declarations of that kind that WERE available (mirrors
/// [`member_cell_type`]'s idiom). A function goes through [`get_function_in`],
/// which also rejects an overloaded name.
fn type_params_of(module: &CompiledModule, kind: DeclKind, name: &str) -> Vec<TypeParam> {
    fn find<T>(
        items: &[T],
        name_of: impl Fn(&T) -> &str,
        params_of: impl Fn(&T) -> &[TypeParam],
        kind: DeclKind,
        name: &str,
    ) -> Vec<TypeParam> {
        let item = items
            .iter()
            .find(|item| name_of(item) == name)
            .unwrap_or_else(|| {
                panic!(
                    "{kind:?} {name:?} not found; available: {:?}",
                    items.iter().map(&name_of).collect::<Vec<_>>()
                )
            });
        params_of(item).to_vec()
    }
    match kind {
        DeclKind::Structure => find(
            &module.templates,
            |t| &t.name,
            |t| &t.type_params,
            kind,
            name,
        ),
        DeclKind::Trait => find(
            &module.trait_defs,
            |t| &t.name,
            |t| &t.type_params,
            kind,
            name,
        ),
        DeclKind::Function => get_function_in(module, name).type_params.clone(),
        DeclKind::ConstraintDef => find(
            &module.constraint_defs,
            |c| &c.name,
            |c| &c.type_params,
            kind,
            name,
        ),
        DeclKind::TypeAlias => find(
            &module.type_aliases,
            |a| &a.name,
            |a| &a.type_params,
            kind,
            name,
        ),
        DeclKind::Enum => find(
            &module.enum_defs,
            |e| &e.name,
            |e| &e.type_params,
            kind,
            name,
        ),
    }
}

/// One row of a type-param-default table: the declaration's source, which kind
/// it is and its name.
struct DefaultRow {
    kind: DeclKind,
    name: &'static str,
    decl: &'static str,
}

/// Compiles `prologue` + each row's `decl` and returns one line per row whose
/// first type parameter's default is not `expected`.
fn default_mismatches(
    module_name: &str,
    prologue: &str,
    rows: &[DefaultRow],
    expected: &Type,
) -> Vec<String> {
    rows.iter()
        .filter_map(|row| {
            let source = format!("module test.{module_name}\n\n{prologue}\n\n{}\n", row.decl);
            let module = bootstrap_compile_source_with_stdlib(&source);
            let params = type_params_of(&module, row.kind, row.name);
            let default = params.first().and_then(|p| p.default.clone());
            (default.as_ref() != Some(expected)).then(|| {
                format!(
                    "{:?} `{}`: expected default Some({expected:?}), got {default:?}",
                    row.kind, row.name
                )
            })
        })
        .collect()
}

/// A generic enum whose one type parameter defaults to `Fit`.
const FIT_DEFAULTED_HOLDER: DefaultRow = DefaultRow {
    kind: DeclKind::Enum,
    name: "Holder",
    decl: "enum Holder<T = Fit> { H { v: T }, Empty }",
};

/// Every declaration kind that carries type parameters, with a `<T = Fit>`
/// default.
fn fit_default_rows() -> Vec<DefaultRow> {
    vec![
        DefaultRow {
            kind: DeclKind::Structure,
            name: "Foo",
            decl: "structure def Foo<T = Fit> { param x : Length = 1mm }",
        },
        DefaultRow {
            kind: DeclKind::Trait,
            name: "HasT",
            decl: "trait HasT<T = Fit> { param w : Length }",
        },
        DefaultRow {
            kind: DeclKind::Function,
            name: "pick",
            decl: "fn pick<T = Fit>(x: Length) -> Length { x }",
        },
        DefaultRow {
            kind: DeclKind::ConstraintDef,
            name: "K",
            decl: "constraint def K<T = Fit> {\n    param x : Length\n    x > 0mm\n}",
        },
        DefaultRow {
            kind: DeclKind::TypeAlias,
            name: "Picked",
            decl: "type Picked<T = Fit> = T",
        },
        FIT_DEFAULTED_HOLDER,
    ]
}

/// A `<T = Fit>` default naming the module's own `enum Fit`, which shadows the
/// prelude's `structure def Fit`, lowers to `Type::Enum("Fit")` in every
/// declaration kind, as `param f : Fit` does.
#[test]
fn type_param_default_naming_shadowed_enum_lowers_to_enum_in_every_declaration_kind() {
    let failures = default_mismatches(
        "type_param_default_shadowed_enum",
        "enum Fit { Loose, Tight }",
        &fit_default_rows(),
        &Type::Enum("Fit".to_string()),
    );
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

/// Why `module` does not bind cleanly: its Error diagnostics, and any diagnostic
/// of ANY severity containing one of `needles`, so a downgrade to a Warning
/// cannot green a check without fixing anything. Empty when it binds cleanly.
fn binding_problems(module: &CompiledModule, needles: &[&str]) -> Vec<String> {
    let errors: Vec<_> = errors_only(module).iter().map(|d| &d.message).collect();
    let hits: Vec<_> = module
        .diagnostics
        .iter()
        .filter(|d| needles.iter().any(|n| d.message.contains(n)))
        .map(|d| &d.message)
        .collect();
    let mut problems = Vec::new();
    if !errors.is_empty() {
        problems.push(format!("expected no errors; got: {errors:?}"));
    }
    if !hits.is_empty() {
        problems.push(format!(
            "no diagnostic of any severity may contain {needles:?}; got: {hits:?}"
        ));
    }
    problems
}

fn assert_binds_cleanly(module: &CompiledModule, needles: &[&str]) {
    let problems = binding_problems(module, needles);
    assert!(problems.is_empty(), "{}", problems.join("\n"));
}

/// The leaf signal: `param a : Picked` filled from `<T = Fit>` binds exactly
/// like `param a : Picked<Fit>`, so `take(a)` resolves against `fn take(f: Fit)`.
#[test]
fn alias_default_naming_shadowed_enum_binds_like_the_direct_spelling() {
    const SOURCE: &str = r#"
module test.alias_default_shadowed_enum

enum Fit { Loose, Tight }

type Picked<T = Fit> = T

fn take(f: Fit) -> Length { 1mm }

structure def S {
    param a : Picked = Fit.Loose
    let d = take(a)
}
"#;
    let module = bootstrap_compile_source_with_stdlib(SOURCE);
    assert_binds_cleanly(
        &module,
        &["no matching overload", "requires structure type"],
    );
    let a = member_cell_type(&module, "S", "a");
    assert_eq!(
        a,
        Type::Enum("Fit".to_string()),
        "S.a, filled from `Picked`'s `<T = Fit>` default, must lower to the local enum; got {a:?}"
    );
}

/// The leaf signal for the generic-enum head: `param h : Holder` filled from
/// `<T = Fit>` binds exactly like `param h : Holder<Fit>`, both in the variant
/// payload check and in `unwrap(h)`'s overload resolution.
#[test]
fn generic_enum_default_naming_shadowed_enum_binds_like_the_direct_spelling() {
    const SOURCE: &str = r#"
module test.generic_enum_default_shadowed_enum

enum Fit { Loose, Tight }

enum Holder<T = Fit> { H { v: T }, Empty }

fn unwrap(h: Holder<Fit>) -> Length { 2mm }

structure def S {
    param h : Holder = H { v: Fit.Loose }
    let d = unwrap(h)
}
"#;
    let module = bootstrap_compile_source_with_stdlib(SOURCE);
    assert_binds_cleanly(&module, &["expects type Fit", "no matching overload"]);
    let h = member_cell_type(&module, "S", "h");
    assert_eq!(
        h,
        Type::Applied {
            name: "Holder".into(),
            args: vec![Type::Enum("Fit".into())],
        },
        "S.h, filled from `Holder`'s `<T = Fit>` default, must carry the local enum; got {h:?}"
    );
}

/// A local enum that shadows NOTHING in the prelude takes the same route, through
/// an alias default and through a generic-enum head: the shadow set holds every
/// local enum that is not also a local template.
#[test]
fn type_param_default_naming_unshadowing_local_enum_binds_as_enum() {
    const ALIAS: &str = r#"
module test.alias_default_unshadowing_enum

enum Mode { Loose, Tight }

type Picked<T = Mode> = T

fn take(m: Mode) -> Length { 1mm }

structure def S {
    param a : Picked = Mode.Loose
    let d = take(a)
}
"#;
    const GENERIC_ENUM: &str = r#"
module test.generic_enum_default_unshadowing_enum

enum Mode { Loose, Tight }

enum Holder<T = Mode> { H { v: T }, Empty }

fn unwrap(h: Holder<Mode>) -> Length { 2mm }

structure def S {
    param h : Holder = H { v: Mode.Loose }
    let d = unwrap(h)
}
"#;
    let cases = [
        (
            "type alias `Picked<T = Mode>`",
            ALIAS,
            "a",
            Type::Enum("Mode".into()),
        ),
        (
            "generic enum `Holder<T = Mode>`",
            GENERIC_ENUM,
            "h",
            Type::Applied {
                name: "Holder".into(),
                args: vec![Type::Enum("Mode".into())],
            },
        ),
    ];
    let needles = [
        "no matching overload",
        "requires structure type",
        "expects type Mode",
    ];
    let failures: Vec<String> = cases
        .iter()
        .flat_map(|(label, source, member, expected)| {
            let module = bootstrap_compile_source_with_stdlib(source);
            let mut problems = binding_problems(&module, &needles);
            let got = member_cell_type(&module, "S", member);
            if got != *expected {
                problems.push(format!("S.{member}: expected {expected:?}, got {got:?}"));
            }
            problems.into_iter().map(move |p| format!("{label}: {p}"))
        })
        .collect();
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

/// The rows the conservation guards below run: each names `Fit` in a default
/// where the shadow set does not apply.
fn conservation_fit_default_rows() -> Vec<DefaultRow> {
    vec![
        DefaultRow {
            kind: DeclKind::TypeAlias,
            name: "Picked",
            decl: "type Picked<T = Fit> = T",
        },
        FIT_DEFAULTED_HOLDER,
    ]
}

/// A same-module `structure def Fit` still beats a same-module `enum Fit` in a
/// default, as it does in a param (`local_structure_wins_over_same_named_local_enum`).
#[test]
fn type_param_default_keeps_structure_ref_for_same_module_structure() {
    let failures = default_mismatches(
        "type_param_default_local_structure",
        "enum Fit { A }\n\nstructure def Fit { param x : Length = 1mm }",
        &conservation_fit_default_rows(),
        &Type::StructureRef("Fit".to_string()),
    );
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

/// With no local `enum Fit`, a `<T = Fit>` default keeps naming the prelude
/// structure.
///
/// Asserts on the IR only: under the CLI this module also draws an unrelated
/// "'Fit' is defined in std.tolerancing, which this module does not import" error.
#[test]
fn type_param_default_names_prelude_structure_without_local_enum() {
    let failures = default_mismatches(
        "type_param_default_prelude_structure",
        "",
        &conservation_fit_default_rows(),
        &Type::StructureRef("Fit".to_string()),
    );
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

/// The rows the generic-enum guards below run: each names the GENERIC local
/// `enum Opt` in a default.
fn generic_opt_default_rows() -> Vec<DefaultRow> {
    vec![
        DefaultRow {
            kind: DeclKind::TypeAlias,
            name: "Picked",
            decl: "type Picked<T = Opt> = T",
        },
        DefaultRow {
            kind: DeclKind::Enum,
            name: "Holder",
            decl: "enum Holder<T = Opt> { H { v: T }, Empty }",
        },
    ]
}

/// A default naming a GENERIC local enum keeps the `StructureRef` fallback,
/// whether or not the enum's own parameters have defaults. A bare `Type::Enum`
/// would fill nothing and check no arity, so a declaration the direct spelling
/// rejects would pass silently; filling the default at its use site is #5994's.
#[test]
fn type_param_default_naming_generic_local_enum_keeps_structure_ref() {
    let prologues = [
        (
            "type_param_default_generic_enum",
            "enum Opt<U> { Some1 { v: U }, None1 }",
        ),
        (
            "type_param_default_defaulted_generic_enum",
            "enum Opt<U = Length> { Some1 { v: U }, None1 }",
        ),
    ];
    let failures: Vec<String> = prologues
        .iter()
        .flat_map(|(module_name, prologue)| {
            default_mismatches(
                module_name,
                prologue,
                &generic_opt_default_rows(),
                &Type::StructureRef("Opt".to_string()),
            )
            .into_iter()
            .map(move |failure| format!("`{prologue}`: {failure}"))
        })
        .collect();
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

/// The leaf signal for a generic local enum: `param a : Picked`, filled from
/// `<T = Opt>` where `enum Opt<U>` needs a type argument, is rejected, as the
/// direct spelling `param a : Opt` is.
#[test]
fn alias_default_naming_generic_local_enum_is_rejected_like_the_direct_spelling() {
    const PROLOGUE: &str = "enum Opt<U> { Some1 { v: U }, None1 }\n\ntype Picked<T = Opt> = T";
    let spellings = [("via the alias default", "Picked"), ("directly", "Opt")];
    let silent: Vec<String> = spellings
        .iter()
        .filter_map(|(label, annotation)| {
            let source = format!(
                "module test.generic_enum_default_rejected\n\n{PROLOGUE}\n\n\
                 structure def S {{\n    param a : {annotation} = Some1 {{ v: 1mm }}\n}}\n"
            );
            let module = bootstrap_compile_source_with_stdlib(&source);
            errors_only(&module).is_empty().then(|| {
                format!(
                    "`param a : {annotation}` ({label}) must draw an Error; got diagnostics {:?}",
                    module.diagnostics
                )
            })
        })
        .collect();
    assert!(silent.is_empty(), "{}", silent.join("\n"));
}

/// A sibling type parameter outranks a same-named local enum in a default, as a
/// type parameter outranks the shadow in the resolver: `B = A` names the
/// parameter `A`, so a bare `Pair` fills both from `A = Length`.
#[test]
fn sibling_type_param_outranks_same_named_local_enum_in_a_default() {
    const SOURCE: &str = r#"
module test.sibling_default_vs_local_enum

enum A { X, Y }

enum Pair<A = Length, B = A> { P { a: A, b: B } }

structure def D {
    param p : Pair = P { a: 1mm, b: 2mm }
}
"#;
    let module = bootstrap_compile_source_with_stdlib(SOURCE);
    assert_binds_cleanly(&module, &[]);
    let p = member_cell_type(&module, "D", "p");
    assert_eq!(
        p,
        Type::Applied {
            name: "Pair".into(),
            args: vec![Type::length(), Type::length()],
        },
        "`B = A` must name the sibling parameter `A`, not the local `enum A`; got {p:?}"
    );
}

// ── Imported user-module enums (#5969) ───────────────────────────────────────
//
// A `pub enum` imported from another USER module shadows a same-named std
// template exactly as a local enum does, but never a local or same-tier
// imported template. These compile a real multi-module program through
// `program::compile_program` (the `reify check` path) on a tempdir, because the
// single-source `*_with_stdlib` helpers cannot express an import of a user
// module. The entry imports `std.tolerancing` explicitly wherever the std
// `structure def Fit` must be in its prelude.

/// A user module declaring `pub enum Fit`.
const PARTS_FIT: (&str, &str) = ("parts", "module parts\n\npub enum Fit { Close, Loose }\n");

/// Compiles `main` as `<tempdir>/main.ri` beside each `(module_name, source)`
/// unit, written to `<tempdir>/<module_name>.ri`.
fn compile_entry_importing(units: &[(&str, &str)], main: &str) -> CompiledProgram {
    let dir = tempfile::tempdir().expect("tempdir");
    for (module_name, source) in units {
        std::fs::write(dir.path().join(format!("{module_name}.ri")), source)
            .unwrap_or_else(|e| panic!("write {module_name}.ri: {e}"));
    }
    compile_program(
        &dir.path().join("main.ri"),
        main,
        &ModuleResolver::new(dir.path()),
        &CfgSet::default(),
        &MockConstraintChecker::new().with_default(Satisfaction::Indeterminate),
    )
}

/// RED before #5969: the imported `enum Fit` never entered the shadow set, so
/// `param f: Fit` lowered to std.tolerancing's `structure def Fit` and the
/// `Fit.Close` argument drew "requires structure type 'Fit'".
#[test]
fn imported_enum_shadows_an_imported_std_structure() {
    const MAIN: &str = r#"module main

import std.tolerancing
import parts

fn pick(f: Fit) -> Length {
    match f {
        Close => 1mm,
        Loose => 2mm
    }
}

structure def Consumer {
    param f: Fit = Fit.Close
    let d = pick(f)
}
"#;
    let program = compile_entry_importing(&[PARTS_FIT], MAIN);
    let entry = program.entry();
    let f = member_cell_type(entry, "Consumer", "f");
    assert_eq!(
        f,
        Type::Enum("Fit".to_string()),
        "an imported `pub enum Fit` must win `param f: Fit` over the std \
         `structure def Fit`; got {f:?}"
    );
    assert_binds_cleanly(entry, &["requires structure type", "no matching overload"]);
}

/// RED before #5969: a type-parameter default reads the shadow set, which
/// held only local enums, so `<T = Fit>` naming an imported enum lowered to
/// `Type::StructureRef`.
#[test]
fn type_param_default_naming_an_imported_enum_lowers_to_enum() {
    const MAIN: &str = r#"module main

import parts

structure def Foo<T = Fit> {
    param x : Length = 1mm
}
"#;
    let program = compile_entry_importing(&[PARTS_FIT], MAIN);
    let params = type_params_of(program.entry(), DeclKind::Structure, "Foo");
    assert_eq!(
        params[0].default,
        Some(Type::Enum("Fit".to_string())),
        "`<T = Fit>` must name the imported enum"
    );
}

/// Guard: an imported GENERIC enum enters the generic set beside the shadow
/// set, so `<T = Opt>` keeps the `StructureRef` fallback, as the local mirror
/// `type_param_default_naming_generic_local_enum_keeps_structure_ref` does. It
/// fails against a generic set drawn from the local enums alone, which would
/// lower this default to the arity-free bare `Type::Enum` (#6399).
#[test]
fn type_param_default_naming_an_imported_generic_enum_keeps_structure_ref() {
    const PARTS_OPT: (&str, &str) = (
        "parts",
        "module parts\n\npub enum Opt<U> { S { v: U }, N }\n",
    );
    const MAIN: &str = r#"module main

import parts

structure def Foo<T = Opt> {
    param x : Length = 1mm
}
"#;
    let program = compile_entry_importing(&[PARTS_OPT], MAIN);
    let params = type_params_of(program.entry(), DeclKind::Structure, "Foo");
    assert_eq!(
        params[0].default,
        Some(Type::StructureRef("Opt".to_string())),
        "`<T = Opt>` naming an imported generic enum must keep the structure-ref fallback"
    );
}

/// Guard: fails against a fold that lets an imported enum shadow a LOCAL
/// structure. The entry does not import std.tolerancing, whose `Fit` would
/// draw an unrelated D-2 shadowing error against the local structure.
#[test]
fn local_structure_wins_over_an_imported_enum() {
    const MAIN: &str = r#"module main

import parts

structure def Fit {
    param x: Length = 1mm
}

structure def Consumer {
    param f: Fit
}
"#;
    let program = compile_entry_importing(&[PARTS_FIT], MAIN);
    let f = member_cell_type(program.entry(), "Consumer", "f");
    assert_eq!(
        f,
        Type::StructureRef("Fit".to_string()),
        "a local `structure def Fit` must beat an imported `enum Fit`; got {f:?}"
    );
}

/// Guard: fails against a fold that lets an imported enum shadow a structure
/// imported from a peer USER module (same tier: the structure wins).
#[test]
fn same_tier_imported_structure_wins_over_an_imported_enum() {
    const GEARS_FIT: (&str, &str) = (
        "gears",
        "module gears\n\npub structure def Fit { param x: Length = 1mm }\n",
    );
    const MAIN: &str = r#"module main

import parts
import gears

structure def Consumer {
    param f: Fit
}
"#;
    let program = compile_entry_importing(&[PARTS_FIT, GEARS_FIT], MAIN);
    let f = member_cell_type(program.entry(), "Consumer", "f");
    assert_eq!(
        f,
        Type::StructureRef("Fit".to_string()),
        "a same-tier imported `structure def Fit` must beat an imported \
         `enum Fit`; got {f:?}"
    );
}

/// Guard: fails against a fold that admits an import's NON-pub enum, which a
/// direct import does not expose (D-5).
#[test]
fn non_pub_imported_enum_does_not_shadow_a_std_structure() {
    const HIDDEN_FIT: (&str, &str) = ("parts", "module parts\n\nenum Fit { Close }\n");
    const MAIN: &str = r#"module main

import std.tolerancing
import parts

structure def Consumer {
    param f: Fit
}
"#;
    let program = compile_entry_importing(&[HIDDEN_FIT], MAIN);
    let f = member_cell_type(program.entry(), "Consumer", "f");
    assert_eq!(
        f,
        Type::StructureRef("Fit".to_string()),
        "an import's non-pub `enum Fit` must not shadow the std \
         `structure def Fit`; got {f:?}"
    );
}

/// Guard: an imported `structure def ThreadSystem` outranks
/// std.ports.mechanical's `enum ThreadSystem` (the strict-tier comparison).
#[test]
fn std_enum_does_not_shadow_an_imported_structure() {
    const BOLTS: (&str, &str) = (
        "bolts",
        "module bolts\n\npub structure def ThreadSystem { param x: Length = 1mm }\n",
    );
    const MAIN: &str = r#"module main

import std.ports.mechanical
import bolts

structure def Consumer {
    param t: ThreadSystem
}
"#;
    let program = compile_entry_importing(&[BOLTS], MAIN);
    let t = member_cell_type(program.entry(), "Consumer", "t");
    assert_eq!(
        t,
        Type::StructureRef("ThreadSystem".to_string()),
        "a std `enum ThreadSystem` must not shadow an imported \
         `structure def ThreadSystem`; got {t:?}"
    );
}

/// Guard, conservation (`docs/prds/v0_6/enum-shadow-coherence.md` §5 C3):
/// std.ports.mechanical's `enum ThreadSystem` has no same-named template
/// anywhere. A fold that admits std enums would put it in the shadow set and
/// lower this default to `Type::Enum`.
#[test]
fn type_param_default_naming_a_std_enum_stays_structure_ref() {
    const MAIN: &str = r#"module main

import std.ports.mechanical

structure def Foo<T = ThreadSystem> {
    param x : Length = 1mm
}
"#;
    let program = compile_entry_importing(&[], MAIN);
    let params = type_params_of(program.entry(), DeclKind::Structure, "Foo");
    assert_eq!(
        params[0].default,
        Some(Type::StructureRef("ThreadSystem".to_string())),
        "`<T = ThreadSystem>` naming a std enum must stay a structure ref"
    );
}
