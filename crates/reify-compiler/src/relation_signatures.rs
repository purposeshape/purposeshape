//! Compiler signatures for the geometric-relation vocabulary (geometric-
//! relations γ, task 4383) — the §7.3/§9 relation contract.
//!
//! The vocabulary is reify-builtins' Relation rows, one per
//! [`RelationKind`]. Each row owns its relation's name, arity and result type;
//! [`relation_sig`] adds the relation semantics the row does not carry: how its
//! operands are policed and which slot holds a dimensioned metric. Codimension
//! stays here as the ΔDOF tables ([`relation_delta_dof`],
//! [`relation_delta_dof_kinds`]) until #6669 moves it.
//!
//! ## Two entry points
//!
//! - [`relation_call`] is the strict one: a call whose argument count a
//!   Relation row admits. The ΔDOF tables and the hover contract
//!   ([`relation_contract_for_call`]) resolve through it, and `expr.rs`'s
//!   strict relation arm claims these calls ahead of the geometry-query and
//!   datum-constructor arms, which own the arity-2 `angle`/`distance` and
//!   `offset` forms.
//! - [`relation_named`] is the argument-count-blind one. `expr.rs` consults it
//!   only just before its first-arg fallback, so it sees a relation-name call
//!   that no family claimed at its argc, and types and polices that call as
//!   the relation it names.
//!
//! Both arms go through [`type_relation_call`].
//!
//! ## Relations are directives, not truths
//!
//! A relation type-checks to `Type::Relation` (a DOF-removal directive — no
//! truth value, distinct from `Bool`) but evaluates to `Value::Undef` until ζ
//! supplies the relate-solve (the geometry-query Phase-1 precedent). γ provides
//! the type + vocabulary; the `relate`-block `Relation`-vs-`Bool` enforcement is
//! δ's job, and the relate-solve / `ApplyTransform` placement is ζ's.

use crate::datum_projection::DatumProjectionResolution;
use reify_builtins::{BuiltinId, RelationKind};
use reify_core::{Diagnostic, DiagnosticCode, DiagnosticLabel, DimensionVector, SourceSpan, Type};
use reify_ir::{CompiledExpr, CompiledExprKind, DatumTrait};

/// A relation's semantics beyond its registry row: how its operands are policed
/// and which slot, if any, carries a dimensioned metric.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct RelationSig {
    pub(crate) operands: OperandPolicy,
    pub(crate) metric_slot: Option<MetricSlot>,
}

/// How a relation's two operand slots are policed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum OperandPolicy {
    /// The operands are kind-generic (`coincident`, `fasten`) or mix kinds by
    /// design (`on`'s Point and host), so no single datum polices them.
    Unpoliced,
    /// Both operands must project to `datum`. When `planes_redirect_to_offset`
    /// is set, the relation has no plane-to-plane form, so a `Plane` operand is
    /// refused and its author pointed to `offset`, which bundles the parallelism
    /// precondition plane separation needs (design §3.2(c)).
    Projected {
        datum: ExpectedDatum,
        planes_redirect_to_offset: bool,
    },
    /// Legality belongs to the operand pair, so [`check_tangent_operands`]
    /// classifies both slots at once.
    TangentPair,
}

/// The argument slot holding a relation's metric operand, and the dimension
/// that operand must carry.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct MetricSlot {
    index: usize,
    dimension: DimensionVector,
}

/// The policing semantics of every relation, one arm per [`RelationKind`].
pub(crate) fn relation_sig(kind: RelationKind) -> RelationSig {
    let projected = |datum, planes_redirect_to_offset| OperandPolicy::Projected {
        datum,
        planes_redirect_to_offset,
    };
    let length_metric = Some(MetricSlot {
        index: 2,
        dimension: DimensionVector::LENGTH,
    });
    let (operands, metric_slot) = match kind {
        RelationKind::Coincident | RelationKind::On | RelationKind::Fasten => {
            (OperandPolicy::Unpoliced, None)
        }
        RelationKind::Parallel | RelationKind::Antiparallel | RelationKind::Perpendicular => {
            (projected(ExpectedDatum::Direction, false), None)
        }
        RelationKind::Concentric => (projected(ExpectedDatum::Axis, false), None),
        RelationKind::Flush => (projected(ExpectedDatum::Plane, false), None),
        RelationKind::Offset => (projected(ExpectedDatum::Plane, false), length_metric),
        RelationKind::Angle => (
            projected(ExpectedDatum::Direction, false),
            Some(MetricSlot {
                index: 2,
                dimension: DimensionVector::ANGLE,
            }),
        ),
        RelationKind::Distance => (projected(ExpectedDatum::Point, true), length_metric),
        RelationKind::Tangent => (OperandPolicy::TangentPair, None),
    };
    RelationSig {
        operands,
        metric_slot,
    }
}

/// The relation a call names, when a Relation row admits its argument count.
/// The compiler's one name-to-relation parser; reify-eval's `relation_instance`
/// repeats the same registry lookup.
pub(crate) fn relation_call(name: &str, args: &[CompiledExpr]) -> Option<RelationKind> {
    reify_builtins::lookup(name, args.len()).and_then(BuiltinId::as_relation)
}

/// The relation a name denotes, whatever the argument count, mirroring
/// reify-eval's `RelationMiss::of_unresolved_call`. The argc-blind resolution:
/// `expr.rs`'s mis-arity arm and the name predicates
/// ([`is_relation_typed_fn`], [`is_relation_shared_verb`]) use it.
pub(crate) fn relation_named(name: &str) -> Option<RelationKind> {
    reify_builtins::name_group(name)
        .iter()
        .find_map(|id| id.as_relation())
}

/// Type a call to the relation `kind` from its registry row and police it
/// through the §3.2 layers. Typing cannot fail, so an arm that reaches here
/// always both types and polices the call.
pub(crate) fn type_relation_call(
    kind: RelationKind,
    args: &[CompiledExpr],
    span: SourceSpan,
    diagnostics: &mut Vec<Diagnostic>,
) -> Type {
    let ty = relation_result_type(kind);
    check_relation_arg_types(kind, args, span, diagnostics);
    ty
}

/// A relation's result type: its row's constant type.
fn relation_result_type(kind: RelationKind) -> Type {
    reify_builtins::row_for(kind.into())
        .result
        .const_type()
        .cloned()
        .unwrap_or_else(|| {
            panic!(
                "the {kind:?} row must declare a ResultSpec::Const result, as reify-builtins' \
                 relation_rows_declare_their_arity_and_type_to_relation pins"
            )
        })
}

/// Is `name` a relation name — does some Relation row bear it, at any arity?
/// Case-sensitive: Reify function names are snake_case.
///
/// `pub` so reify-lsp's hover provider can gate its relation-contract branch on
/// the relation vocabulary without re-deriving it.
pub fn is_relation_typed_fn(name: &str) -> bool {
    relation_named(name).is_some()
}

/// Is `name` a relation name that a non-Relation row also bears, at another
/// arity? The set is empty until such rows exist: #6944 registers the arity-2
/// `offset` datum constructor and the arity-2 `angle`/`distance` queries.
///
/// Every shared verb is a relation name by construction, so this predicate
/// implies [`is_relation_typed_fn`] and never widens a gate that already admits
/// relation names. reify-lsp's hover gate still names it, as such a subsumed
/// disjunct.
pub fn is_relation_shared_verb(name: &str) -> bool {
    relation_named(name).is_some()
        && reify_builtins::name_group(name)
            .iter()
            .any(|id| id.as_relation().is_none())
}

/// The ΔDOF (degrees of freedom removed) a relation publishes — the exact
/// codimension of its constraint manifold, NOT a tolerance (design §3.1/§3.4;
/// PRD §12 confirms the G6 numeric-floor branch does not fire). Returns `None`
/// for a call that is no relation at its argument count ([`relation_call`]) and
/// for operand shapes outside the curated vocabulary.
///
/// The integers are first-principles codimension counts:
/// - `coincident(D, D)` removes `codim(D)`: a `Direction` pins 2 angular DOF; a
///   `Point` pins 3 translational DOF; a `Plane` pins 1 translation + 2 tilt =
///   3; an `Axis` pins 2 translation + 2 tilt = 4; a `Frame` pins all 6.
/// - `on(Point, host)` removes `3 − dim(host)` (the point keeps `dim(host)`
///   freedoms sliding within the host): `Plane`(dim 2)→1, `Axis`(dim 1)→2,
///   `Point`(dim 0)→3.
/// - Metric primitives `angle`/`distance` each pin 1 scalar.
/// - Orientation primitives: `parallel`/`antiparallel` pin 2 angular DOF;
///   `perpendicular` pins 1.
/// - Named compounds publish their summed-body nominal codim: `concentric` = a
///   coincident axis (4); `flush` = a coincident plane (3); `offset` = parallel
///   (2) + on (1) = 3.
/// - `tangent` is OPERAND-CONDITIONAL (task 5540): its codimension is a property
///   of the operand type PAIR, dispatched through [`tangent_combo`]:
///
///   | combo             | operand types              | ΔDOF |
///   |-------------------|----------------------------|------|
///   | cylinder/cylinder | `(Axis, Axis)`             | 1    |
///   | cylinder/plane    | `(Axis, Plane)`/`(Plane, Axis)` | 2 |
///   | sphere/plane      | `(Point, Plane)`/`(Plane, Point)` | 1 |
///   | sphere/sphere     | `(Point, Point)`           | 1    |
///
///   A `CylindricalFeature` operand is a cylinder side and a
///   `SphericalFeature` operand a sphere side, like `Axis` and `Point`.
///
///   No blanket value satisfies all four: cylinder/plane pins the axis
///   perpendicular to the plane normal AND offsets it by the radius (2), while
///   the other three pin only a centre distance (1). The pre-5540 blanket `2`
///   was right for cylinder/plane alone.
pub(crate) fn relation_delta_dof(name: &str, args: &[CompiledExpr]) -> Option<u32> {
    let arg_ty = |i: usize| args.get(i).map(|a: &CompiledExpr| &a.result_type);
    match relation_call(name, args)? {
        // coincident(D, D): codim of the datum kind D.
        RelationKind::Coincident => match arg_ty(0)? {
            Type::Direction => Some(2),
            Type::Point { .. } => Some(3),
            Type::Plane => Some(3),
            Type::Axis => Some(4),
            Type::Frame(_) => Some(6),
            _ => None,
        },
        // on(Point, host) = 3 − dim(host).
        RelationKind::On => match arg_ty(1)? {
            Type::Plane => Some(1),
            Type::Axis => Some(2),
            Type::Point { .. } => Some(3),
            _ => None,
        },
        // Metric primitives (the DRIVE forms).
        RelationKind::Angle | RelationKind::Distance => Some(1),
        // Orientation primitives.
        RelationKind::Parallel | RelationKind::Antiparallel => Some(2),
        RelationKind::Perpendicular => Some(1),
        // Named compounds (nominal summed-body codim).
        RelationKind::Concentric => Some(4),
        RelationKind::Flush => Some(3),
        RelationKind::Offset => Some(3),
        // `tangent` dispatches on the operand type PAIR (task 5540). Reads only
        // slots 0 and 1; the trailing radius slots are policed separately in
        // `check_relation_arg_types`.
        RelationKind::Tangent => Some(tangent_combo(arg_ty(0)?, arg_ty(1)?)?.delta_dof()),
        // fasten = coincident over Frame: locks all 6 DOF (η, task 4387).
        RelationKind::Fasten => match arg_ty(0)? {
            Type::Frame(_) => Some(6),
            _ => None,
        },
    }
}

/// The four curated tangency combinations, classified from the operand type PAIR
/// (geometric-relations tangent, task 5540).
///
/// A tangency is a property of the two SURFACES, and each surface reaches the
/// relation as its projected datum: a cylindrical face projects to its central
/// `Axis`, a spherical face to its centre `Point`, a planar face to its `Plane`.
/// So the operand pair — not the name — determines both the codimension and the
/// residual form.
///
/// A `CylindricalFeature` / `SphericalFeature` operand carries its radius from
/// the kernel (#6668's datum attributes), so `tangent(a, b)` takes no scalar
/// (introduced by #5588). Trailing `Scalar` operands (`tangent(a, b, r)` /
/// `tangent(a, b, r1, r2)`) are the explicit override, and the only form a bare
/// `Axis` / `Point` operand can take.
///
/// `reify-constraints` carries the twin of this classifier over `Value` (it
/// drives the residual dispatch). The two cannot be shared: reify-constraints is
/// a kernel-free numeric crate that does not depend on reify-compiler, and
/// [`relation_delta_dof`] is `pub(crate)`. The anti-drift guard is stronger than
/// table equality — the tangent e2e asserts each combo's MEASURED residual rank
/// equals the ΔDOF published here, which also catches a residual that is present
/// but rank-deficient.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum TangentCombo {
    /// `(Axis, Axis)` — two cylinders; the centre distance is pinned.
    CylCyl,
    /// `(Axis, Plane)` / `(Plane, Axis)` — a cylinder on a plane.
    CylPlane,
    /// `(Point, Plane)` / `(Plane, Point)` — a sphere on a plane.
    SpherePlane,
    /// `(Point, Point)` — two spheres; the centre separation is pinned.
    SphereSphere,
}

impl TangentCombo {
    /// The codimension this combo removes — the single home of the count table
    /// that [`relation_delta_dof`] publishes.
    ///
    /// `CylPlane` is 2 and the rest are 1: a cylinder tangent to a plane must be
    /// PARALLEL to it (1 rotational row) as well as offset by its radius (1
    /// translational row). Without the rotational row the cylinder could tilt out
    /// of tangency at exactly zero residual.
    pub(crate) fn delta_dof(self) -> u32 {
        match self {
            TangentCombo::CylPlane => 2,
            TangentCombo::CylCyl | TangentCombo::SpherePlane | TangentCombo::SphereSphere => 1,
        }
    }

    /// How many operands an explicit-radius `tangent` call in this combo takes:
    /// two datums plus one radius per CURVED surface. A plane has no radius, so
    /// the plane combos take 3 and the curved/curved combos take 4. The
    /// radius-carrying call takes 2.
    fn arity(self) -> usize {
        match self {
            TangentCombo::CylPlane | TangentCombo::SpherePlane => 3,
            TangentCombo::CylCyl | TangentCombo::SphereSphere => 4,
        }
    }

    /// The feature trait whose binding carries the radius of this combo's curved
    /// operands. Every curated combo's curved operands are of one surface kind.
    fn feature(self) -> DatumTrait {
        match self {
            TangentCombo::CylCyl | TangentCombo::CylPlane => DatumTrait::Cylindrical,
            TangentCombo::SpherePlane | TangentCombo::SphereSphere => DatumTrait::Spherical,
        }
    }

    /// The explicit-radius call over bare datums, as every diagnostic spells it.
    fn explicit_signature(self) -> &'static str {
        match self {
            TangentCombo::CylCyl => "tangent(Axis, Axis, r1, r2)",
            TangentCombo::CylPlane => "tangent(Axis, Plane, r)",
            TangentCombo::SpherePlane => "tangent(Point, Plane, r)",
            TangentCombo::SphereSphere => "tangent(Point, Point, r1, r2)",
        }
    }

    /// The combo's reader-facing signatures, listed by the unsupported-combo
    /// diagnostic so it teaches the vocabulary rather than only rejecting.
    fn describe(self) -> String {
        let feature = self.feature().name();
        let (surfaces, other) = match self {
            TangentCombo::CylCyl => ("cylinder/cylinder", feature),
            TangentCombo::CylPlane => ("cylinder/plane", "Plane"),
            TangentCombo::SpherePlane => ("sphere/plane", "Plane"),
            TangentCombo::SphereSphere => ("sphere/sphere", feature),
        };
        format!(
            "{surfaces} tangent({feature}, {other}) or {}",
            self.explicit_signature()
        )
    }
}

/// Every supported tangency combo, in the order the diagnostic lists them.
const TANGENT_COMBOS: [TangentCombo; 4] = [
    TangentCombo::CylCyl,
    TangentCombo::CylPlane,
    TangentCombo::SpherePlane,
    TangentCombo::SphereSphere,
];

/// The four supported tangency signatures, comma-separated — appended to the
/// unsupported-combo diagnostic so it names the vocabulary the author can reach
/// for, rather than only saying no.
fn tangent_supported_combos() -> String {
    TANGENT_COMBOS
        .iter()
        .map(|c| c.describe())
        .collect::<Vec<_>>()
        .join(", ")
}

/// The surface one `tangent` operand stands for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum TangentSurface {
    Cylinder,
    Sphere,
    Plane,
}

/// One `tangent` operand's surface, and whether it carries its own radius.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct TangentSide {
    surface: TangentSurface,
    carries_radius: bool,
}

impl TangentSide {
    fn is_curved(self) -> bool {
        self.surface != TangentSurface::Plane
    }
}

/// The side an operand type stands for: a cylinder is an `Axis` or a
/// `CylindricalFeature`, a sphere a `Point` or a `SphericalFeature`, and only
/// the feature traits carry a radius. `None` for a type that is no surface.
fn tangent_side(ty: &Type) -> Option<TangentSide> {
    let side = |surface, carries_radius| TangentSide {
        surface,
        carries_radius,
    };
    match ty {
        Type::Axis => Some(side(TangentSurface::Cylinder, false)),
        Type::Point { .. } => Some(side(TangentSurface::Sphere, false)),
        Type::Plane => Some(side(TangentSurface::Plane, false)),
        _ => match DatumTrait::of_type(ty)? {
            DatumTrait::Cylindrical => Some(side(TangentSurface::Cylinder, true)),
            DatumTrait::Spherical => Some(side(TangentSurface::Sphere, true)),
        },
    }
}

/// Classify a `tangent` call's first two operand types into one of the four
/// curated combos, or `None` for a pair with no well-defined tangency (two
/// planes never touch; a `Direction` carries no position; a `Frame` is not a
/// surface datum; a cylinder and a sphere are not curated).
pub(crate) fn tangent_combo(a: &Type, b: &Type) -> Option<TangentCombo> {
    use TangentSurface::{Cylinder, Plane, Sphere};
    match (tangent_side(a)?.surface, tangent_side(b)?.surface) {
        (Cylinder, Cylinder) => Some(TangentCombo::CylCyl),
        (Cylinder, Plane) | (Plane, Cylinder) => Some(TangentCombo::CylPlane),
        (Sphere, Plane) | (Plane, Sphere) => Some(TangentCombo::SpherePlane),
        (Sphere, Sphere) => Some(TangentCombo::SphereSphere),
        (Cylinder, Sphere) | (Sphere, Cylinder) | (Plane, Plane) => None,
    }
}

/// The rotational/translational split of the ΔDOF a relation removes — the
/// companion to [`relation_delta_dof`] that publishes WHICH KIND of freedom each
/// removed codimension is (design §3.4; PRD §7.1.3). Returns `(rot, trans)`, or
/// `None` where [`relation_delta_dof`] is `None` — and for
/// `tangent`, whose split is surface-conditional and nominally undecidable, so
/// the joint self-check skips it under gradualism rather than guessing.
///
/// The split is a property of each relation's null-space structure:
/// - `coincident(D, D)` splits `codim(D)` by datum kind: a `Direction` pins 2
///   rotational; a `Point` 3 translational; a `Plane` 2 tilt + 1 normal-offset;
///   an `Axis` 2 tilt + 2 translation; a `Frame` all 3 rot + 3 trans.
/// - `on(Point, host)` removes only translational sliding freedoms:
///   `Plane`→(0,1), `Axis`→(0,2), `Point`→(0,3).
/// - Orientation primitives are purely rotational: `parallel`/`antiparallel`
///   →(2,0), `perpendicular`→(1,0). The metric primitives split by
///   dimension: `angle`→(1,0) rotational, `distance`→(0,1) translational.
/// - Named compounds: `concentric` = a coincident axis = (2,2); `flush` = a
///   coincident plane = (2,1); `offset` = parallel (2,0) + on (0,1) = (2,1).
///
/// INVARIANT: for every curated shape except `tangent`,
/// `rot + trans == relation_delta_dof(name, args)` — pinned by the
/// `relation_delta_dof_kinds_sum_equals_delta_dof` unit test so the count table
/// and the kind table cannot drift apart.
pub(crate) fn relation_delta_dof_kinds(name: &str, args: &[CompiledExpr]) -> Option<(u32, u32)> {
    let arg_ty = |i: usize| args.get(i).map(|a: &CompiledExpr| &a.result_type);
    match relation_call(name, args)? {
        // coincident(D, D): (rot, trans) split of codim(D) by datum kind.
        RelationKind::Coincident => match arg_ty(0)? {
            Type::Direction => Some((2, 0)),
            Type::Point { .. } => Some((0, 3)),
            Type::Plane => Some((2, 1)),
            Type::Axis => Some((2, 2)),
            Type::Frame(_) => Some((3, 3)),
            _ => None,
        },
        // on(Point, host): entirely translational (the sliding freedoms removed).
        RelationKind::On => match arg_ty(1)? {
            Type::Plane => Some((0, 1)),
            Type::Axis => Some((0, 2)),
            Type::Point { .. } => Some((0, 3)),
            _ => None,
        },
        // Metric DRIVE primitives: the angle pins a rotational freedom, the
        // distance a translational one.
        RelationKind::Angle => Some((1, 0)),
        RelationKind::Distance => Some((0, 1)),
        // Orientation primitives — purely rotational.
        RelationKind::Parallel | RelationKind::Antiparallel => Some((2, 0)),
        RelationKind::Perpendicular => Some((1, 0)),
        // Named compounds (summed-body kind split).
        RelationKind::Concentric => Some((2, 2)),
        RelationKind::Flush => Some((2, 1)),
        RelationKind::Offset => Some((2, 1)),
        // fasten = coincident over Frame: all 6 DOF, 3 rotational + 3 translational.
        RelationKind::Fasten => match arg_ty(0)? {
            Type::Frame(_) => Some((3, 3)),
            _ => None,
        },
        // tangent's split is surface-conditional, so nominally undecidable
        // (gradualism).
        RelationKind::Tangent => None,
    }
}

/// The ΔDOF contract string surfaced by `reify-lsp` hover:
/// `name(ArgTys) -> Relation removes N`. The metric operand is rendered by its
/// dimension name (`Length`/`Angle`), not `Scalar[m]`, to match the §4 signature
/// vocabulary. If the ΔDOF is unknown (uncurated operand shape) the count is
/// rendered as `?`.
pub(crate) fn relation_contract_string(name: &str, args: &[CompiledExpr]) -> String {
    let arg_tys: Vec<String> = args
        .iter()
        .map(|a| format_relation_arg_ty(&a.result_type))
        .collect();
    let removes = relation_delta_dof(name, args)
        .map(|n| n.to_string())
        .unwrap_or_else(|| "?".to_string());
    format!(
        "{}({}) -> Relation removes {}",
        name,
        arg_tys.join(","),
        removes
    )
}

/// Render an operand type for the contract string: a metric scalar by its
/// dimension name (`Length`/`Angle`), datum kinds by their short name
/// (`Point`/`Frame` collapse the dimensional suffix; `Plane`/`Axis`/`Direction`
/// already Display short).
fn format_relation_arg_ty(ty: &Type) -> String {
    match ty {
        Type::Scalar { dimension } => dimension.canonical_name().unwrap_or("Real").to_string(),
        Type::Point { .. } => "Point".to_string(),
        Type::Frame(_) => "Frame".to_string(),
        other => format!("{}", other),
    }
}

/// Find a relation call named `name` in `module` and return its ΔDOF contract
/// string (`name(ArgTys) -> Relation removes N`), or `None` if no such call is
/// present. This is the compiler-side traversal backing reify-lsp's hover: it
/// keeps `CompiledExprKind` matching inside reify-compiler so the LSP crate need
/// not depend on the IR's expression internals.
///
/// `enclosing_decl` scopes the search to a single template (the structure /
/// occurrence the hover cursor sits in); `None` searches every template. Each
/// candidate cell's compiled `default_expr` is walked in pre-order; the first
/// `FunctionCall` whose `function.name` is `name` AND which [`relation_call`]
/// resolves to a relation (so the arity-2 `angle`/`distance` DERIVE forms are
/// excluded) supplies the operand `result_type`s the contract is rendered from.
///
/// For the single-call hover snippets this name+scope match is unambiguous;
/// span-level disambiguation of multiple same-name calls is a noted refinement,
/// not required for the user-observable signal.
pub fn relation_contract_for_call(
    module: &crate::types::CompiledModule,
    name: &str,
    enclosing_decl: Option<&str>,
) -> Option<String> {
    for template in &module.templates {
        if let Some(decl) = enclosing_decl
            && template.name != decl
        {
            continue;
        }
        for vc in template.all_value_cells() {
            let Some(expr) = &vc.default_expr else {
                continue;
            };
            let mut found: Option<String> = None;
            expr.walk(&mut |node| {
                if found.is_some() {
                    return;
                }
                if let CompiledExprKind::FunctionCall { function, args } = &node.kind
                    && function.name == name
                    && relation_call(name, args).is_some()
                {
                    found = Some(relation_contract_string(name, args));
                }
            });
            if found.is_some() {
                return found;
            }
        }
    }
    None
}

// ── The three policing layers (design §3.2) ─────────────────────────────────
//
// `check_relation_arg_types` is a pure diagnostic side-effect mirroring
// `builtin_signatures::check_builtin_arg_types`: it pushes diagnostics for
// DEFINITE static violations only and never changes inference or the emitted IR
// node. It composes the §3.2 layers:
//   (a) UNIT       — the metric slot's dimension (θ:Angle, δ:Length).
//   (b) KIND/PROJ  — operands must project to the named datum, "implicit
//                    projection iff unique" (reuses β's projection semantics +
//                    `DatumProjectionUnavailable`/`Ambiguous` codes).
//   (c) CURATION   — only unconditionally-well-defined signatures exist; a
//                    `distance` call on a `Plane` is redirected to `offset`.
// PRD decision-6 gradualism: a `Type::Error` (poison), `Type::TypeParam`
// (unresolved), or `Type::ScalarParam` (known-scalar, unresolved dimension)
// slot is skipped silently.

/// The datum kind a relation's operands must project to (the §3.3 lift target).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum ExpectedDatum {
    Direction,
    Axis,
    Plane,
    Point,
}

impl ExpectedDatum {
    /// The short datum name used in projection diagnostics.
    fn datum_name(self) -> &'static str {
        match self {
            ExpectedDatum::Direction => "Direction",
            ExpectedDatum::Axis => "Axis",
            ExpectedDatum::Plane => "Plane",
            ExpectedDatum::Point => "Point",
        }
    }
}

/// Resolve whether an operand `actual` lifts to the `expected` datum under the
/// §3.3 "implicit projection iff unique" rule, reusing β's
/// [`DatumProjectionResolution`]:
/// - same-datum → `Resolved`;
/// - `Axis`→`Direction` (via `.dir`) and `Plane`→`Direction` (via `.normal`) →
///   `Resolved` (the unique direction);
/// - `Frame`→`Direction` → `Ambiguous` (any basis axis — suggest `.x/.y/.z`);
/// - anything else (e.g. `Point`→`Direction`, `Direction`→`Point`) →
///   `Unavailable`.
fn lift_to_datum(actual: &Type, expected: ExpectedDatum) -> DatumProjectionResolution {
    use DatumProjectionResolution::*;
    match (expected, actual) {
        // Same-datum: always the identity projection.
        (ExpectedDatum::Direction, Type::Direction) => Resolved(Type::Direction),
        (ExpectedDatum::Axis, Type::Axis) => Resolved(Type::Axis),
        (ExpectedDatum::Plane, Type::Plane) => Resolved(Type::Plane),
        (ExpectedDatum::Point, Type::Point { .. }) => Resolved(actual.clone()),
        // Implicit projection iff unique → Direction.
        (ExpectedDatum::Direction, Type::Axis) => Resolved(Type::Direction), // .dir
        (ExpectedDatum::Direction, Type::Plane) => Resolved(Type::Direction), // .normal
        (ExpectedDatum::Direction, Type::Frame(_)) => Ambiguous {
            suggestions: vec!["x", "y", "z"],
        },
        // No unique projection to the named datum.
        _ => Unavailable,
    }
}

/// Check a relation call's arguments against the §3.2 policing layers, pushing
/// reused diagnostic codes (`ArgTypeMismatch` for the unit layer; β's
/// `DatumProjectionUnavailable`/`DatumProjectionAmbiguous` for the kind/projection
/// and curation layers). A pure side-effect on `diagnostics`; mirrors
/// [`crate::builtin_signatures::check_builtin_arg_types`].
fn check_relation_arg_types(
    kind: RelationKind,
    compiled_args: &[CompiledExpr],
    call_span: SourceSpan,
    diagnostics: &mut Vec<Diagnostic>,
) {
    let name = reify_builtins::row_for(kind.into()).name;
    let sig = relation_sig(kind);

    // (a) UNIT layer — the metric slot's physical dimension.
    if let Some(slot) = sig.metric_slot
        && let Some(metric) = compiled_args.get(slot.index)
    {
        match &metric.result_type {
            // Gradualism: poison / unresolved pass silently. `ScalarParam` is
            // known-scalar-but-unresolved-dimension (per `Type::ScalarParam`'s
            // own doc) — the same "known kind, unresolved detail" bucket as
            // `TypeParam`. Generic fn bodies compile exactly once from the AST
            // def; a call site only substitutes `Q` into the RETURN type and
            // never re-checks the body, so this arm DROPS the dimension
            // comparison for good rather than deferring it to a later
            // re-check that never happens — accepted gradualism per PRD
            // decision-6.
            Type::Error | Type::TypeParam(_) | Type::ScalarParam(_) => {}
            // Dimensioned scalar: mismatch only when the dimension differs.
            Type::Scalar { dimension } if *dimension == slot.dimension => {}
            other => emit_unit_mismatch(name, slot.dimension, other, call_span, diagnostics),
        }
    }

    match sig.operands {
        OperandPolicy::Unpoliced => {}
        // (a′) TANGENT PAIR layer — legality is a property of the operand PAIR.
        OperandPolicy::TangentPair => {
            check_tangent_operands(name, compiled_args, call_span, diagnostics)
        }
        // (b) KIND/PROJECTION + (c) CURATION layers — operand slots 0 and 1.
        OperandPolicy::Projected {
            datum,
            planes_redirect_to_offset,
        } => check_projected_operands(
            name,
            datum,
            planes_redirect_to_offset,
            compiled_args,
            call_span,
            diagnostics,
        ),
    }
}

/// Police operand slots 0 and 1 against the datum they must project to, and
/// refuse a `Plane` operand in favour of `offset` when
/// `planes_redirect_to_offset` is set. Stops at the first failing operand
/// (anti-cascade).
fn check_projected_operands(
    name: &str,
    expected: ExpectedDatum,
    planes_redirect_to_offset: bool,
    compiled_args: &[CompiledExpr],
    call_span: SourceSpan,
    diagnostics: &mut Vec<Diagnostic>,
) {
    for operand in compiled_args.iter().take(2) {
        let actual = &operand.result_type;

        // Gradualism: skip poison / unresolved operands silently.
        if matches!(actual, Type::Error | Type::TypeParam(_)) {
            continue;
        }

        // (c) CURATION: a relation with no well-defined plane form redirects
        // its author to `offset`.
        if planes_redirect_to_offset && matches!(actual, Type::Plane) {
            emit_offset_redirect(name, call_span, diagnostics);
            break;
        }

        // (b) KIND/PROJECTION: operand must lift to the named datum.
        match lift_to_datum(actual, expected) {
            DatumProjectionResolution::Resolved(_) => {}
            DatumProjectionResolution::Unavailable => {
                emit_projection_unavailable(name, expected, actual, call_span, diagnostics);
                break;
            }
            DatumProjectionResolution::Ambiguous { suggestions } => {
                emit_projection_ambiguous(name, expected, &suggestions, call_span, diagnostics);
                break;
            }
        }
    }
}

/// Police a `tangent` call: classify the operand PAIR into one of the four
/// curated combos, then check that the call carries exactly the radii that combo
/// requires and that each radius slot is a `Length`. A 2-operand call carries
/// every radius on its operands, so each curved operand must be a datum-trait
/// feature; an explicit call carries one trailing radius per curved surface.
///
/// This is the compile-time gate that removes tangent's silent no-solve. An
/// operand shape the residual layer does not handle contributes ZERO Jacobian
/// rows, which `partition_driving_set` files as redundant with a 0 rank
/// contribution and post-solve verification reads as residual `0.0` — the
/// tangency is wholly ignored yet reported satisfied. The residual layer cannot
/// distinguish "unhandled" from "satisfied", so the rejection has to live here;
/// with this arm its unsupported branch is unreachable from `.ri`.
///
/// Gradualism (PRD decision-6): a `Type::Error` (poison) or `Type::TypeParam`
/// (unresolved) OPERAND (slots 0/1) passes silently, matching the other
/// policing layers. The trailing RADIUS slots additionally skip
/// `Type::ScalarParam` (known-scalar, unresolved dimension) — a strictly wider
/// set than the operand-pair guard, because a radius is a unit check (family
/// already known to be scalar) while an operand is a datum-kind check (a
/// scalar is never a legitimate datum); see the comment at the operand-pair
/// guard below.
fn check_tangent_operands(
    name: &str,
    compiled_args: &[CompiledExpr],
    call_span: SourceSpan,
    diagnostics: &mut Vec<Diagnostic>,
) {
    let (Some(a), Some(b)) = (compiled_args.first(), compiled_args.get(1)) else {
        // A call too short to name an operand pair has no classifiable combo.
        // Arity errors for a 0/1-arg call are reported by the arity checker; but
        // a `tangent(a)` that reached here would otherwise be silently accepted,
        // so name the shortfall explicitly.
        emit_tangent_unsupported(
            name,
            compiled_args.first().map(|e| &e.result_type),
            compiled_args.get(1).map(|e| &e.result_type),
            call_span,
            diagnostics,
        );
        return;
    };
    let (ta, tb) = (&a.result_type, &b.result_type);

    // Gradualism: an already-poisoned or unresolved operand is skipped silently
    // (anti-cascade — the resolver has already diagnosed it).
    //
    // Deliberately narrower than the radius-slot skip-set below: this set does
    // NOT include `Type::ScalarParam`. These slots feed `tangent_combo`, which
    // classifies Axis/Plane/Point datum pairs — a scalar is never a legitimate
    // operand here, so adding `ScalarParam` would suppress a REAL
    // `TangentOperandsUnsupported`. Do not "fix" this asymmetry to match the
    // radius loop; the two slots police different questions (datum kind vs.
    // physical dimension).
    if matches!(ta, Type::Error | Type::TypeParam(_))
        || matches!(tb, Type::Error | Type::TypeParam(_))
    {
        return;
    }

    let Some(combo) = tangent_combo(ta, tb) else {
        emit_tangent_unsupported(name, Some(ta), Some(tb), call_span, diagnostics);
        return;
    };

    // The radius-carrying form: every curved operand carries its own radius.
    if compiled_args.len() == 2 {
        let bare: Vec<(&str, &Type)> = [("first", ta), ("second", tb)]
            .into_iter()
            .filter(|(_, ty)| tangent_side(ty).is_some_and(|s| s.is_curved() && !s.carries_radius))
            .collect();
        if !bare.is_empty() {
            emit_tangent_radius_not_carried(name, &bare, combo, call_span, diagnostics);
        }
        return;
    }

    // Arity: two datums + one radius per CURVED surface. A wrong count cannot be
    // repaired by inference — a single radius on a cylinder/cylinder call cannot
    // say which surface it belongs to — so it is an error, not a warning.
    let expected_arity = combo.arity();
    if compiled_args.len() != expected_arity {
        let radii = expected_arity - 2;
        let msg = format!(
            "{name}: {} takes 2 arguments with every radius carried, or \
             {expected_arity} arguments ({radii} radius {}, one per curved surface), got {}",
            combo.describe(),
            if radii == 1 { "operand" } else { "operands" },
            compiled_args.len()
        );
        let label = format!(
            "expected {expected_arity} arguments, got {}",
            compiled_args.len()
        );
        diagnostics.push(
            Diagnostic::error(msg)
                .with_code(DiagnosticCode::TangentOperandsUnsupported)
                .with_label(DiagnosticLabel::new(call_span, label)),
        );
        return;
    }

    // UNIT layer for the radius slots. Reported as `ArgTypeMismatch` (the code
    // every other metric slot uses) rather than the combo code, so a wrong
    // dimension and an unsupported geometry pairing stay distinguishable. Each
    // trailing slot is checked — a checker that looked only at slot 2 would let
    // `tangent(a, b, 5mm, 30deg)` through.
    for radius in compiled_args.iter().skip(2) {
        match &radius.result_type {
            // Gradualism: poison / unresolved pass silently. `ScalarParam` is
            // known-scalar-but-unresolved-dimension — same bucket as the
            // metric-slot arm in `check_relation_arg_types` above, and DROPPED
            // for the same reason: fn bodies compile once, so there is no
            // later re-check to defer to (see that arm's comment for why).
            // Not to be confused with the narrower operand-pair guard earlier
            // in this function.
            Type::Error | Type::TypeParam(_) | Type::ScalarParam(_) => {}
            Type::Scalar { dimension } if *dimension == DimensionVector::LENGTH => {}
            other => {
                emit_unit_mismatch(name, DimensionVector::LENGTH, other, call_span, diagnostics)
            }
        }
    }
}

/// Emit the one `TangentOperandsUnsupported` of a 2-operand `tangent` whose
/// curved operands `bare` (each its slot and type) carry no radius, naming every
/// one and teaching both remedies: bind the feature trait, or pass the radii
/// explicitly.
fn emit_tangent_radius_not_carried(
    name: &str,
    bare: &[(&str, &Type)],
    combo: TangentCombo,
    call_span: SourceSpan,
    diagnostics: &mut Vec<Diagnostic>,
) {
    let operands = bare
        .iter()
        .map(|(slot, ty)| format!("the {slot} operand (`{}`)", format_relation_arg_ty(ty)))
        .collect::<Vec<_>>()
        .join(" or ");
    let feature = combo.feature().name();
    let msg = format!(
        "{name}: no radius on {operands}; bind the feature as a `{feature}` \
         (`let f : {feature} = body`) or pass every radius explicitly: {}",
        combo.explicit_signature(),
    );
    diagnostics.push(
        Diagnostic::error(msg)
            .with_code(DiagnosticCode::TangentOperandsUnsupported)
            .with_label(DiagnosticLabel::new(
                call_span,
                format!("no radius on {operands}"),
            )),
    );
}

/// Emit the `TangentOperandsUnsupported` diagnostic for an operand pair with no
/// well-defined tangency, NAMING BOTH operand kinds (through
/// [`format_relation_arg_ty`], so the vocabulary matches the rest of the relation
/// family) and LISTING the four supported combos.
fn emit_tangent_unsupported(
    name: &str,
    a: Option<&Type>,
    b: Option<&Type>,
    call_span: SourceSpan,
    diagnostics: &mut Vec<Diagnostic>,
) {
    let render = |t: Option<&Type>| {
        t.map(format_relation_arg_ty)
            .unwrap_or_else(|| "<missing>".to_string())
    };
    let (na, nb) = (render(a), render(b));
    let msg = format!(
        "{name}: no tangency between `{na}` and `{nb}`; supported: {}",
        tangent_supported_combos()
    );
    let label = format!("no tangency between `{na}` and `{nb}`");
    diagnostics.push(
        Diagnostic::error(msg)
            .with_code(DiagnosticCode::TangentOperandsUnsupported)
            .with_label(DiagnosticLabel::new(call_span, label)),
    );
}

/// Emit a B10 unit-layer `ArgTypeMismatch` for a metric slot whose dimension is
/// wrong. Wording mirrors `builtin_signatures::emit_mismatch` for consistency.
fn emit_unit_mismatch(
    name: &str,
    expected: DimensionVector,
    actual: &Type,
    call_span: SourceSpan,
    diagnostics: &mut Vec<Diagnostic>,
) {
    let type_name = expected.diagnostic_dimension_label();
    let msg = format!("{name}: metric argument expects {type_name}, got {actual}");
    let label = format!("expected {type_name}, got {actual}");
    diagnostics.push(
        Diagnostic::error(msg)
            .with_code(DiagnosticCode::ArgTypeMismatch)
            .with_label(DiagnosticLabel::new(call_span, label)),
    );
}

/// Emit a B9 kind/projection-layer `DatumProjectionUnavailable` for an operand
/// with no unique projection to the named datum (reuses β's code/wording).
fn emit_projection_unavailable(
    name: &str,
    expected: ExpectedDatum,
    actual: &Type,
    call_span: SourceSpan,
    diagnostics: &mut Vec<Diagnostic>,
) {
    let datum = expected.datum_name();
    let msg = format!("{name}: operand {actual} has no {datum} projection");
    let label = format!("no {datum} projection");
    diagnostics.push(
        Diagnostic::error(msg)
            .with_code(DiagnosticCode::DatumProjectionUnavailable)
            .with_label(DiagnosticLabel::new(call_span, label)),
    );
}

/// Emit a `DatumProjectionAmbiguous` for an operand whose projection to the named
/// datum is non-unique (e.g. `Frame`→`Direction`), naming the disambiguators.
fn emit_projection_ambiguous(
    name: &str,
    expected: ExpectedDatum,
    suggestions: &[&str],
    call_span: SourceSpan,
    diagnostics: &mut Vec<Diagnostic>,
) {
    let datum = expected.datum_name();
    let hints = suggestions
        .iter()
        .map(|s| format!(".{s}"))
        .collect::<Vec<_>>()
        .join(", ");
    let msg = format!("{name}: ambiguous {datum} projection; specify one of {hints}");
    let label = format!("ambiguous {datum} projection");
    diagnostics.push(
        Diagnostic::error(msg)
            .with_code(DiagnosticCode::DatumProjectionAmbiguous)
            .with_label(DiagnosticLabel::new(call_span, label)),
    );
}

/// Emit the curation redirect for a `Plane` operand on a relation with no
/// plane-to-plane form (`distance`): point the author to `offset(a, b, δ)`,
/// which bundles its own parallelism precondition (design §3.2(c)).
fn emit_offset_redirect(name: &str, call_span: SourceSpan, diagnostics: &mut Vec<Diagnostic>) {
    let redirect_name = reify_builtins::row_for(RelationKind::Offset.into()).name;
    let msg = format!(
        "{name}: no plane-to-plane {name}; use {redirect_name}(a, b, δ) for plane separation"
    );
    diagnostics.push(
        Diagnostic::error(msg)
            .with_code(DiagnosticCode::DatumProjectionUnavailable)
            .with_label(DiagnosticLabel::new(
                call_span,
                format!("use {redirect_name}(a, b, δ)"),
            )),
    );
}

#[cfg(test)]
mod tests {
    use super::*;
    use reify_builtins::RelationKind;
    use reify_core::{DiagnosticCode, SourceSpan, Type};
    use reify_ir::{CompiledExpr, Value};
    use strum::IntoEnumIterator;

    /// Build a typed argument placeholder. Only `result_type` matters for the
    /// signature checks; the value is `Value::Undef` (relations stay Undef in γ).
    fn arg(ty: Type) -> CompiledExpr {
        CompiledExpr::literal(Value::Undef, ty)
    }

    // ── RelationSig table and kind resolution (#8741) ────────────────────────

    /// An independent restatement of the relation table, one arm per kind and no
    /// `_` arm, so a new relation row cannot compile here without a policy.
    fn expected_sig(k: RelationKind) -> RelationSig {
        let projected = |datum, planes_redirect_to_offset| OperandPolicy::Projected {
            datum,
            planes_redirect_to_offset,
        };
        let length = || MetricSlot {
            index: 2,
            dimension: DimensionVector::LENGTH,
        };
        let (operands, metric_slot) = match k {
            RelationKind::Coincident | RelationKind::On | RelationKind::Fasten => {
                (OperandPolicy::Unpoliced, None)
            }
            RelationKind::Parallel | RelationKind::Antiparallel | RelationKind::Perpendicular => {
                (projected(ExpectedDatum::Direction, false), None)
            }
            RelationKind::Concentric => (projected(ExpectedDatum::Axis, false), None),
            RelationKind::Flush => (projected(ExpectedDatum::Plane, false), None),
            RelationKind::Offset => (projected(ExpectedDatum::Plane, false), Some(length())),
            RelationKind::Angle => (
                projected(ExpectedDatum::Direction, false),
                Some(MetricSlot {
                    index: 2,
                    dimension: DimensionVector::ANGLE,
                }),
            ),
            RelationKind::Distance => (projected(ExpectedDatum::Point, true), Some(length())),
            RelationKind::Tangent => (OperandPolicy::TangentPair, None),
        };
        RelationSig {
            operands,
            metric_slot,
        }
    }

    #[test]
    fn relation_sig_is_total_and_carries_each_relations_policy() {
        for k in RelationKind::iter() {
            assert_eq!(relation_sig(k), expected_sig(k), "relation_sig({k:?})");
        }
    }

    #[test]
    fn every_metric_slot_is_reachable_at_its_rows_arity() {
        for k in RelationKind::iter() {
            if let Some(slot) = relation_sig(k).metric_slot {
                assert!(
                    reify_builtins::row_for(k.into())
                        .arity
                        .matches(slot.index + 1),
                    "{k:?}: metric slot {} lies beyond the row's arity",
                    slot.index
                );
            }
        }
    }

    #[test]
    fn relation_call_resolves_a_relation_only_at_its_rows_arity() {
        for k in RelationKind::iter() {
            let row = reify_builtins::row_for(k.into());
            for argc in 0..=5 {
                let args: Vec<CompiledExpr> = (0..argc).map(|_| arg(Type::Axis)).collect();
                assert_eq!(
                    relation_call(row.name, &args),
                    row.arity.matches(argc).then_some(k),
                    "relation_call({:?}, argc {argc})",
                    row.name
                );
            }
        }
        let two = [arg(Type::Axis), arg(Type::Axis)];
        for name in ["volume", "", "Concentric"] {
            assert_eq!(relation_call(name, &two), None, "{name:?} is no relation");
        }
    }

    #[test]
    fn relation_named_finds_each_relation_row_at_any_arity() {
        for k in RelationKind::iter() {
            let name = reify_builtins::row_for(k.into()).name;
            assert_eq!(relation_named(name), Some(k), "relation_named({name:?})");
        }
        for name in ["volume", "", "Concentric"] {
            assert_eq!(relation_named(name), None, "{name:?} is no relation");
        }
    }

    // ── Name-family contract ─────────────────────────────────────────────────

    /// Every name a Relation row bears is a relation name, `angle` and
    /// `distance` included.
    #[test]
    fn is_relation_typed_fn_holds_for_every_relation_row_name() {
        for k in RelationKind::iter() {
            let name = reify_builtins::row_for(k.into()).name;
            assert!(is_relation_typed_fn(name), "is_relation_typed_fn({name:?})");
        }
    }

    /// Every shared verb is a relation name, whichever rows bear it.
    #[test]
    fn every_shared_verb_is_a_relation_name() {
        for row in reify_builtins::rows() {
            if is_relation_shared_verb(row.name) {
                assert!(
                    is_relation_typed_fn(row.name),
                    "shared verb {:?} must be a relation name",
                    row.name
                );
            }
        }
    }

    /// The shared verbs, named. No non-Relation row bears a relation name yet,
    /// so the set is empty. #6944's arity-2 `offset`/`angle`/`distance` rows
    /// make it exactly those three, and this guard reds until it names them.
    #[test]
    fn the_shared_verbs_are_the_relation_names_a_non_relation_row_also_bears() {
        let shared: Vec<&str> = RelationKind::iter()
            .map(|k| reify_builtins::row_for(k.into()).name)
            .filter(|name| is_relation_shared_verb(name))
            .collect();
        assert_eq!(shared, Vec::<&str>::new());
    }

    /// `is_relation_typed_fn` rejects sibling-family names, the empty name, and
    /// unknown names.
    #[test]
    fn is_relation_typed_fn_rejects_other_family_and_unknown_names() {
        // Geometry-query family.
        assert!(
            !is_relation_typed_fn("volume"),
            "must reject geometry-query 'volume'"
        );
        // Math-linalg family.
        assert!(
            !is_relation_typed_fn("vec"),
            "must reject math-linalg 'vec'"
        );
        // Joint-constructor family.
        assert!(
            !is_relation_typed_fn("prismatic"),
            "must reject joint 'prismatic'"
        );
        // Empty / unknown.
        assert!(!is_relation_typed_fn(""), "must reject empty name");
        assert!(
            !is_relation_typed_fn("does_not_exist"),
            "must reject unrelated name"
        );
    }

    /// Case-sensitivity invariant: Reify function names are snake_case, so the
    /// PascalCase forms must not match.
    #[test]
    fn is_relation_typed_fn_is_case_sensitive() {
        for name in ["Coincident", "Offset", "Concentric", "Angle", "Distance"] {
            assert!(
                !is_relation_typed_fn(name),
                "PascalCase {name:?} must not match"
            );
        }
    }

    // ── Result-type resolution ───────────────────────────────────────────────

    /// Every well-formed relation call types to its row's `Type::Relation` and
    /// draws no policing diagnostic.
    #[test]
    fn type_relation_call_types_each_well_formed_relation_as_relation() {
        for k in RelationKind::iter() {
            let mut diags = Vec::new();
            assert_eq!(
                type_relation_call(k, &well_formed_args(k), span(), &mut diags),
                Type::Relation,
                "{k:?}"
            );
            assert!(diags.is_empty(), "{k:?} must be clean, got: {diags:?}");
        }
    }

    /// The `offset` row admits arity 3 only (geometric-relations η, task 4387),
    /// so at arity 2 (the construction-datum form) BOTH `relation_delta_dof` and
    /// `relation_delta_dof_kinds` return `None` — offset/2 is not a relation and
    /// removes no DOF — while at arity 3 (the DRIVE relation) they return
    /// `Some(3)` / `Some((2, 1))`.
    #[test]
    fn relation_delta_dof_offset_is_arity_gated() {
        let two = [arg(Type::Plane), arg(Type::length())];
        let three = [arg(Type::Plane), arg(Type::Plane), arg(Type::length())];
        // Arity-2 construction-datum form: removes no DOF (falls through to the
        // η datum constructor).
        assert_eq!(
            relation_delta_dof("offset", &two),
            None,
            "offset/2 is a construction-datum constructor and removes no DOF"
        );
        assert_eq!(
            relation_delta_dof_kinds("offset", &two),
            None,
            "offset/2 has no ΔDOF kind split (not a relation)"
        );
        // Arity-3 DRIVE relation form: codim 3, kinds (2, 1).
        assert_eq!(relation_delta_dof("offset", &three), Some(3));
        assert_eq!(relation_delta_dof_kinds("offset", &three), Some((2, 1)));
    }

    /// `fasten` (geometric-relations η, task 4387): the Frame fastener relation
    /// = coincident over a Frame, codim 6, kinds (3,3). It is a relation name
    /// (`is_relation_typed_fn`) and publishes the full 6-DOF lock as 3
    /// rotational + 3 translational — the exact codimension a coincident Frame
    /// removes (mirrors the `coincident(Frame, Frame)` arm).
    #[test]
    fn relation_fasten_signature() {
        let frames = [arg(Type::Frame(3)), arg(Type::Frame(3))];
        assert!(
            is_relation_typed_fn("fasten"),
            "fasten is a pure relation name"
        );
        assert_eq!(
            relation_delta_dof("fasten", &frames),
            Some(6),
            "fasten locks all 6 DOF (coincident over Frame)"
        );
        assert_eq!(
            relation_delta_dof_kinds("fasten", &frames),
            Some((3, 3)),
            "fasten splits its 6 DOF as 3 rotational + 3 translational"
        );
    }

    // ── ΔDOF (codim-law) inference (step-3 RED / step-4 GREEN) ────────────────

    /// `coincident(D, D)` removes the codimension of the datum kind `D`
    /// (design §3.1/§3.4): Direction=2, Point=3, Plane=3, Axis=4, Frame=6.
    #[test]
    fn relation_delta_dof_coincident() {
        assert_eq!(
            relation_delta_dof("coincident", &[arg(Type::Axis), arg(Type::Axis)]),
            Some(4)
        );
        assert_eq!(
            relation_delta_dof("coincident", &[arg(Type::Plane), arg(Type::Plane)]),
            Some(3)
        );
        assert_eq!(
            relation_delta_dof(
                "coincident",
                &[
                    arg(Type::point3(Type::length())),
                    arg(Type::point3(Type::length()))
                ]
            ),
            Some(3)
        );
        assert_eq!(
            relation_delta_dof("coincident", &[arg(Type::Direction), arg(Type::Direction)]),
            Some(2)
        );
        assert_eq!(
            relation_delta_dof("coincident", &[arg(Type::Frame(3)), arg(Type::Frame(3))]),
            Some(6)
        );
    }

    /// `on(Point, host)` removes `3 − dim(host)`: Plane(dim 2)=1, Axis(dim 1)=2,
    /// Point(dim 0)=3.
    #[test]
    fn relation_delta_dof_on() {
        let pt = || arg(Type::point3(Type::length()));
        assert_eq!(relation_delta_dof("on", &[pt(), arg(Type::Plane)]), Some(1));
        assert_eq!(relation_delta_dof("on", &[pt(), arg(Type::Axis)]), Some(2));
        assert_eq!(relation_delta_dof("on", &[pt(), pt()]), Some(3));
    }

    /// Metric primitives remove 1; orientation primitives remove 2/2/1; named
    /// compounds publish their summed-body nominal codim.
    #[test]
    fn relation_delta_dof_primitives_and_compounds() {
        let aa = [arg(Type::Axis), arg(Type::Axis)];
        let aa_theta = [arg(Type::Axis), arg(Type::Axis), arg(Type::angle())];
        let pp_delta = [
            arg(Type::point3(Type::length())),
            arg(Type::point3(Type::length())),
            arg(Type::length()),
        ];
        // Orientation primitives.
        assert_eq!(relation_delta_dof("parallel", &aa), Some(2));
        assert_eq!(relation_delta_dof("antiparallel", &aa), Some(2));
        assert_eq!(relation_delta_dof("perpendicular", &aa), Some(1));
        // Metric primitives (arity-3 DRIVE form).
        assert_eq!(relation_delta_dof("angle", &aa_theta), Some(1));
        assert_eq!(relation_delta_dof("distance", &pp_delta), Some(1));
        // Named compounds (nominal).
        assert_eq!(relation_delta_dof("concentric", &aa), Some(4));
        assert_eq!(
            relation_delta_dof("flush", &[arg(Type::Plane), arg(Type::Plane)]),
            Some(3)
        );
        assert_eq!(
            relation_delta_dof(
                "offset",
                &[arg(Type::Plane), arg(Type::Plane), arg(Type::length())]
            ),
            Some(3)
        );
        // `tangent` is operand-conditional (task 5540): the (Axis, Axis)
        // cylinder/cylinder combo pins only the centre distance ⇒ codim 1. It is
        // NOT the blanket 2 the pre-5540 table published — see
        // `relation_delta_dof_tangent_is_operand_conditional` for the full table.
        let aa_r1_r2 = [
            arg(Type::Axis),
            arg(Type::Axis),
            arg(Type::length()),
            arg(Type::length()),
        ];
        assert_eq!(relation_delta_dof("tangent", &aa_r1_r2), Some(1));
    }

    /// One curated, well-formed call shape per relation, at its row's arity.
    fn well_formed_args(k: RelationKind) -> Vec<CompiledExpr> {
        let pt = || arg(Type::point3(Type::length()));
        match k {
            RelationKind::Coincident
            | RelationKind::Concentric
            | RelationKind::Parallel
            | RelationKind::Antiparallel
            | RelationKind::Perpendicular => vec![arg(Type::Axis), arg(Type::Axis)],
            RelationKind::On => vec![pt(), arg(Type::Plane)],
            RelationKind::Flush => vec![arg(Type::Plane), arg(Type::Plane)],
            RelationKind::Offset => vec![arg(Type::Plane), arg(Type::Plane), arg(Type::length())],
            RelationKind::Angle => vec![arg(Type::Axis), arg(Type::Axis), arg(Type::angle())],
            RelationKind::Distance => vec![pt(), pt(), arg(Type::length())],
            RelationKind::Fasten => vec![arg(Type::Frame(3)), arg(Type::Frame(3))],
            RelationKind::Tangent => vec![arg(Type::Axis), arg(Type::Plane), arg(Type::length())],
        }
    }

    /// A relation publishes ΔDOF only at an argument count its row admits; a
    /// mis-arity call is no relation instance and removes nothing.
    #[test]
    fn relation_delta_dof_is_published_only_at_the_rows_arity() {
        for k in RelationKind::iter() {
            let row = reify_builtins::row_for(k.into());
            let well_formed = well_formed_args(k);
            for argc in 0..=5 {
                let mut args: Vec<CompiledExpr> = well_formed.iter().take(argc).cloned().collect();
                args.resize_with(argc, || arg(Type::length()));
                if row.arity.matches(argc) {
                    assert!(
                        relation_delta_dof(row.name, &args).is_some(),
                        "{}/{argc} is at the row's arity and must publish a ΔDOF",
                        row.name
                    );
                } else {
                    assert_eq!(
                        relation_delta_dof(row.name, &args),
                        None,
                        "{}/{argc} is not at the row's arity",
                        row.name
                    );
                    assert_eq!(
                        relation_delta_dof_kinds(row.name, &args),
                        None,
                        "{}/{argc} is not at the row's arity",
                        row.name
                    );
                }
            }
        }
    }

    // ── tangent: operand-conditional ΔDOF (task 5540) ─────────────────────────
    //
    // No single blanket count satisfies tangent: cylinder/plane is codim 2 (the
    // axis must be perpendicular to the plane normal AND offset by the radius),
    // while the other three combos pin only a centre distance ⇒ codim 1. The
    // count therefore dispatches on the operand type PAIR.

    /// The full amended ΔDOF table, in both operand orders where the combo is
    /// asymmetric. Cylinder operands arrive as `Axis` (the kernel projects a
    /// cylindrical face to its central axis) and sphere operands as `Point` (a
    /// spherical face projects to its centre).
    #[test]
    fn relation_delta_dof_tangent_is_operand_conditional() {
        let pt = || arg(Type::point3(Type::length()));
        let r = || arg(Type::length());
        // cylinder/cylinder — centre distance only.
        assert_eq!(
            relation_delta_dof("tangent", &[arg(Type::Axis), arg(Type::Axis), r(), r()]),
            Some(1),
            "tangent(Axis, Axis, r1, r2) is cylinder/cylinder: centre distance only ⇒ 1"
        );
        // cylinder/plane — perpendicularity + offset, in both orders.
        assert_eq!(
            relation_delta_dof("tangent", &[arg(Type::Axis), arg(Type::Plane), r()]),
            Some(2),
            "tangent(Axis, Plane, r) is cylinder/plane: axis⊥normal + offset ⇒ 2"
        );
        assert_eq!(
            relation_delta_dof("tangent", &[arg(Type::Plane), arg(Type::Axis), r()]),
            Some(2),
            "tangent(Plane, Axis, r) is the same combo in the reversed order ⇒ 2"
        );
        // sphere/plane — signed centre-to-plane distance, in both orders.
        assert_eq!(
            relation_delta_dof("tangent", &[pt(), arg(Type::Plane), r()]),
            Some(1),
            "tangent(Point, Plane, r) is sphere/plane: centre-to-plane distance ⇒ 1"
        );
        assert_eq!(
            relation_delta_dof("tangent", &[arg(Type::Plane), pt(), r()]),
            Some(1),
            "tangent(Plane, Point, r) is the same combo in the reversed order ⇒ 1"
        );
        // sphere/sphere — centre separation.
        assert_eq!(
            relation_delta_dof("tangent", &[pt(), pt(), r(), r()]),
            Some(1),
            "tangent(Point, Point, r1, r2) is sphere/sphere: centre separation ⇒ 1"
        );
    }

    /// An operand shape outside the four curated tangency combos now returns
    /// `None` rather than the pre-5540 blanket `Some(2)`. Two planes have no
    /// tangency, two directions carry no position, a `Frame` is not a tangency
    /// operand, and a 1-arg call cannot name a pair at all.
    #[test]
    fn relation_delta_dof_tangent_uncurated_is_none() {
        let r = || arg(Type::length());
        assert_eq!(
            relation_delta_dof(
                "tangent",
                &[arg(Type::Direction), arg(Type::Direction), r()]
            ),
            None
        );
        assert_eq!(
            relation_delta_dof("tangent", &[arg(Type::Plane), arg(Type::Plane), r()]),
            None,
            "two planes have no tangency (parallel planes never touch)"
        );
        assert_eq!(
            relation_delta_dof("tangent", &[arg(Type::Frame(3)), arg(Type::Frame(3)), r()]),
            None
        );
        assert_eq!(
            relation_delta_dof("tangent", &[arg(Type::Geometry), arg(Type::Geometry), r()]),
            None
        );
        // A call too short to name an operand PAIR has no classifiable combo.
        assert_eq!(relation_delta_dof("tangent", &[arg(Type::Axis)]), None);
        assert_eq!(relation_delta_dof("tangent", &[]), None);
    }

    /// Reviewer-coupling pin: making the COUNT operand-conditional must not make
    /// the KIND SPLIT decidable. `joint_self_check::body_has_undecidable_kind_split`
    /// fires exactly on `count.is_some() && kinds.is_none()`, so every supported
    /// tangency combo must keep that shape — otherwise the joint self-check's
    /// gradualism carve-out silently stops firing for tangent.
    #[test]
    fn relation_delta_dof_tangent_count_known_kinds_still_undecidable() {
        let pt = || arg(Type::point3(Type::length()));
        let r = || arg(Type::length());
        let combos: Vec<Vec<CompiledExpr>> = vec![
            vec![arg(Type::Axis), arg(Type::Axis), r(), r()],
            vec![arg(Type::Axis), arg(Type::Plane), r()],
            vec![arg(Type::Plane), arg(Type::Axis), r()],
            vec![pt(), arg(Type::Plane), r()],
            vec![arg(Type::Plane), pt(), r()],
            vec![pt(), pt(), r(), r()],
        ];
        for args in &combos {
            assert!(
                relation_delta_dof("tangent", args).is_some(),
                "tangent must publish a COUNT for every supported combo"
            );
            assert_eq!(
                relation_delta_dof_kinds("tangent", args),
                None,
                "tangent's rot/trans split stays nominally undecidable — \
                 body_has_undecidable_kind_split gates on kinds.is_none()"
            );
        }
    }

    /// A datum-trait-typed operand placeholder (`CylindricalFeature` etc.).
    fn trait_arg(name: &str) -> CompiledExpr {
        arg(Type::TraitObject(name.to_string()))
    }

    /// A feature operand carrying its radius (task #5588) classifies as the
    /// same combo as its bare datum, at the carried arity 2 and at the explicit
    /// arity alike, and the kind split stays undecidable.
    #[test]
    fn relation_delta_dof_tangent_classifies_feature_operands() {
        let cf = || trait_arg("CylindricalFeature");
        let sf = || trait_arg("SphericalFeature");
        let pl = || arg(Type::Plane);
        let r = || arg(Type::length());
        let cases: [(Vec<CompiledExpr>, u32, &str); 7] = [
            (vec![cf(), pl()], 2, "(CylindricalFeature, Plane)"),
            (vec![pl(), cf()], 2, "(Plane, CylindricalFeature)"),
            (
                vec![cf(), cf()],
                1,
                "(CylindricalFeature, CylindricalFeature)",
            ),
            (vec![sf(), pl()], 1, "(SphericalFeature, Plane)"),
            (vec![pl(), sf()], 1, "(Plane, SphericalFeature)"),
            (vec![sf(), sf()], 1, "(SphericalFeature, SphericalFeature)"),
            (vec![cf(), pl(), r()], 2, "(CylindricalFeature, Plane, r)"),
        ];
        for (args, dof, what) in &cases {
            assert_eq!(relation_delta_dof("tangent", args), Some(*dof), "{what}");
            assert_eq!(
                relation_delta_dof_kinds("tangent", args),
                None,
                "{what}: the kind split stays undecidable for joint_self_check"
            );
        }
    }

    // ── ΔDOF kind split: relation_delta_dof_kinds (task 4396 β) ───────────────
    //
    // The companion to `relation_delta_dof` that publishes the rotational vs
    // translational split of the codimension each relation removes (design
    // §3.4 / PRD §7.1.3). The joint self-check sums these to derive a residual
    // `(rot, trans)`. A sum-invariant test pins `rot + trans == relation_delta_dof`
    // for every curated shape (except `tangent`, whose split is surface-
    // conditional and intentionally `None`).

    /// `coincident(D, D)` splits its codimension by datum kind: a `Direction`
    /// pins 2 rotational; a `Point` pins 3 translational; a `Plane` pins 2 tilt +
    /// 1 normal-offset; an `Axis` pins 2 tilt + 2 translation; a `Frame` pins all
    /// 3 + 3.
    #[test]
    fn relation_delta_dof_kinds_coincident() {
        let pt = || arg(Type::point3(Type::length()));
        assert_eq!(
            relation_delta_dof_kinds("coincident", &[arg(Type::Direction), arg(Type::Direction)]),
            Some((2, 0))
        );
        assert_eq!(
            relation_delta_dof_kinds("coincident", &[pt(), pt()]),
            Some((0, 3))
        );
        assert_eq!(
            relation_delta_dof_kinds("coincident", &[arg(Type::Plane), arg(Type::Plane)]),
            Some((2, 1))
        );
        assert_eq!(
            relation_delta_dof_kinds("coincident", &[arg(Type::Axis), arg(Type::Axis)]),
            Some((2, 2))
        );
        assert_eq!(
            relation_delta_dof_kinds("coincident", &[arg(Type::Frame(3)), arg(Type::Frame(3))]),
            Some((3, 3))
        );
    }

    /// `on(Point, host)` removes only translational sliding freedoms: a point on
    /// a `Plane` loses 1 translation; on an `Axis` 2; on a `Point` all 3. No
    /// rotational component.
    #[test]
    fn relation_delta_dof_kinds_on_is_all_translational() {
        let pt = || arg(Type::point3(Type::length()));
        assert_eq!(
            relation_delta_dof_kinds("on", &[pt(), arg(Type::Plane)]),
            Some((0, 1))
        );
        assert_eq!(
            relation_delta_dof_kinds("on", &[pt(), arg(Type::Axis)]),
            Some((0, 2))
        );
        assert_eq!(relation_delta_dof_kinds("on", &[pt(), pt()]), Some((0, 3)));
    }

    /// Orientation primitives remove only angular freedoms; the arity-3 metric
    /// DRIVE forms split by their dimension (`angle` rotational, `distance`
    /// translational).
    #[test]
    fn relation_delta_dof_kinds_orientation_and_metric() {
        let dd = [arg(Type::Direction), arg(Type::Direction)];
        let aa_theta = [arg(Type::Axis), arg(Type::Axis), arg(Type::angle())];
        let pp_delta = [
            arg(Type::point3(Type::length())),
            arg(Type::point3(Type::length())),
            arg(Type::length()),
        ];
        assert_eq!(relation_delta_dof_kinds("parallel", &dd), Some((2, 0)));
        assert_eq!(relation_delta_dof_kinds("antiparallel", &dd), Some((2, 0)));
        assert_eq!(relation_delta_dof_kinds("perpendicular", &dd), Some((1, 0)));
        assert_eq!(relation_delta_dof_kinds("angle", &aa_theta), Some((1, 0)));
        assert_eq!(
            relation_delta_dof_kinds("distance", &pp_delta),
            Some((0, 1))
        );
    }

    /// Named compounds publish their summed-body kind split: `concentric` =
    /// coincident axis = (2, 2); `flush` = coincident plane = (2, 1); `offset` =
    /// parallel + on = (2, 1). `tangent` is surface-conditional → `None`.
    #[test]
    fn relation_delta_dof_kinds_compounds_and_tangent() {
        let aa = [arg(Type::Axis), arg(Type::Axis)];
        assert_eq!(relation_delta_dof_kinds("concentric", &aa), Some((2, 2)));
        assert_eq!(
            relation_delta_dof_kinds("flush", &[arg(Type::Plane), arg(Type::Plane)]),
            Some((2, 1))
        );
        assert_eq!(
            relation_delta_dof_kinds(
                "offset",
                &[arg(Type::Plane), arg(Type::Plane), arg(Type::length())]
            ),
            Some((2, 1))
        );
        // tangent's split is undecidable nominally — gradualism returns None.
        let aa_r1_r2 = [
            arg(Type::Axis),
            arg(Type::Axis),
            arg(Type::length()),
            arg(Type::length()),
        ];
        assert_eq!(relation_delta_dof_kinds("tangent", &aa_r1_r2), None);
    }

    /// An uncurated operand shape (e.g. `coincident(Geometry, Geometry)`) and an
    /// unknown name both return `None` — mirroring `relation_delta_dof`.
    #[test]
    fn relation_delta_dof_kinds_uncurated_is_none() {
        assert_eq!(
            relation_delta_dof_kinds("coincident", &[arg(Type::Geometry), arg(Type::Geometry)]),
            None
        );
        assert_eq!(
            relation_delta_dof_kinds("does_not_exist", &[arg(Type::Axis), arg(Type::Axis)]),
            None
        );
    }

    /// Sum invariant (the anti-drift pin): for every curated `(name, args)` shape
    /// EXCEPT `tangent`, `rot + trans == relation_delta_dof(name, args)`. This is
    /// what keeps the count table and the kind table from drifting apart.
    #[test]
    fn relation_delta_dof_kinds_sum_equals_delta_dof() {
        let pt = || arg(Type::point3(Type::length()));
        let curated: Vec<(&str, Vec<CompiledExpr>)> = vec![
            (
                "coincident",
                vec![arg(Type::Direction), arg(Type::Direction)],
            ),
            ("coincident", vec![pt(), pt()]),
            ("coincident", vec![arg(Type::Plane), arg(Type::Plane)]),
            ("coincident", vec![arg(Type::Axis), arg(Type::Axis)]),
            ("coincident", vec![arg(Type::Frame(3)), arg(Type::Frame(3))]),
            ("on", vec![pt(), arg(Type::Plane)]),
            ("on", vec![pt(), arg(Type::Axis)]),
            ("on", vec![pt(), pt()]),
            ("parallel", vec![arg(Type::Direction), arg(Type::Direction)]),
            (
                "antiparallel",
                vec![arg(Type::Direction), arg(Type::Direction)],
            ),
            (
                "perpendicular",
                vec![arg(Type::Direction), arg(Type::Direction)],
            ),
            (
                "angle",
                vec![arg(Type::Axis), arg(Type::Axis), arg(Type::angle())],
            ),
            ("distance", vec![pt(), pt(), arg(Type::length())]),
            ("concentric", vec![arg(Type::Axis), arg(Type::Axis)]),
            ("flush", vec![arg(Type::Plane), arg(Type::Plane)]),
            (
                "offset",
                vec![arg(Type::Plane), arg(Type::Plane), arg(Type::length())],
            ),
            ("fasten", vec![arg(Type::Frame(3)), arg(Type::Frame(3))]),
        ];
        for (name, args) in &curated {
            let (rot, trans) = relation_delta_dof_kinds(name, args)
                .unwrap_or_else(|| panic!("{name} must have a curated kind split"));
            let count = relation_delta_dof(name, args)
                .unwrap_or_else(|| panic!("{name} must have a curated ΔDOF"));
            assert_eq!(
                rot + trans,
                count,
                "{name}: kind split ({rot},{trans}) must sum to ΔDOF {count}"
            );
        }
    }

    // ── Contract string (step-3 RED / step-4 GREEN) ──────────────────────────

    /// The contract string renders `name(ArgTys) -> Relation removes N`, with the
    /// metric operand rendered by its dimension name (`Length`, not `Scalar[m]`).
    #[test]
    fn relation_contract_string_offset() {
        let offset = [arg(Type::Plane), arg(Type::Plane), arg(Type::length())];
        assert_eq!(
            relation_contract_string("offset", &offset),
            "offset(Plane,Plane,Length) -> Relation removes 3"
        );
    }

    /// When the operand shape is uncurated, `relation_delta_dof` returns `None`
    /// and the contract renders the count as `?` (the `'?'` fallback path).
    /// `coincident` over a non-datum operand (`Geometry`) has no codimension in
    /// the table → `... removes ?`.
    #[test]
    fn relation_contract_string_unknown_delta_renders_question_mark() {
        let args = [arg(Type::Geometry), arg(Type::Geometry)];
        // Precondition: this shape genuinely has no curated ΔDOF.
        assert_eq!(
            relation_delta_dof("coincident", &args),
            None,
            "coincident(Geometry, Geometry) must be uncurated for this test to exercise '?'"
        );
        let contract = relation_contract_string("coincident", &args);
        assert!(
            contract.ends_with("removes ?"),
            "uncurated ΔDOF must render the count as '?', got: {contract}"
        );
    }

    /// `format_relation_arg_ty` collapses the dimensional suffix of `Point`/`Frame`
    /// operands to the bare datum name (a `Point3<Length>` renders as `Point`, a
    /// `Frame(3)` as `Frame`) — they do not Display short on their own. The metric
    /// slot still renders by its dimension name.
    #[test]
    fn relation_contract_string_collapses_point_and_frame_suffix() {
        // distance(Point, Point, Length): Point operands collapse to bare "Point".
        let dist = [
            arg(Type::point3(Type::length())),
            arg(Type::point3(Type::length())),
            arg(Type::length()),
        ];
        assert_eq!(
            relation_contract_string("distance", &dist),
            "distance(Point,Point,Length) -> Relation removes 1"
        );
        // coincident(Frame, Frame): Frame operands collapse to bare "Frame".
        let frames = [arg(Type::Frame(3)), arg(Type::Frame(3))];
        assert_eq!(
            relation_contract_string("coincident", &frames),
            "coincident(Frame,Frame) -> Relation removes 6"
        );
    }

    // ── Policing layers: check_relation_arg_types (step-5 RED / step-6 GREEN) ─
    //
    // A pure side-effect on `diagnostics` mirroring
    // `builtin_signatures::check_builtin_arg_types`: the three §3.2 policing
    // layers (unit / kind-projection / curation) plus PRD decision-6 gradualism.
    // RED here: `check_relation_arg_types` does not exist yet, so this module
    // fails to compile — the joint_signatures.rs RED convention.

    /// A span for the call site under test (offsets are irrelevant to the checks).
    fn span() -> SourceSpan {
        SourceSpan::new(0, 10)
    }

    // (a) UNIT layer — the metric slot's dimension (θ:Angle, δ:Length, §3.2(a)).

    /// `angle(Axis, Axis, Length)` — the metric must be an `Angle`; a `Length`
    /// metric is a B10 unit error (`ArgTypeMismatch` naming "Angle"). The `Axis`
    /// operands lift to `Direction`, so the metric mismatch is the ONLY diagnostic.
    ///
    /// Also doubles as the metric-slot anti-over-broadening guard for the
    /// `ScalarParam` gradualism skip-set below (see the GRADUALISM section):
    /// this concrete wrong-dimension case must keep failing, or that widened
    /// arm has collapsed into "skip all scalars".
    #[test]
    fn check_unit_angle_with_length_metric_is_mismatch() {
        let args = [arg(Type::Axis), arg(Type::Axis), arg(Type::length())];
        let mut diags = Vec::new();
        check_relation_arg_types(RelationKind::Angle, &args, span(), &mut diags);
        assert_eq!(
            diags.len(),
            1,
            "expected exactly 1 diagnostic, got: {diags:?}"
        );
        assert_eq!(diags[0].code, Some(DiagnosticCode::ArgTypeMismatch));
        assert!(
            diags[0].message.contains("Angle"),
            "B10 message must name the expected dimension 'Angle': {}",
            diags[0].message
        );
    }

    /// `distance(Point, Point, Angle)` — the metric must be a `Length`; an `Angle`
    /// metric is a B10 unit error naming "Length". `Point` operands are valid for
    /// distance, so the metric mismatch is the only diagnostic.
    #[test]
    fn check_unit_distance_with_angle_metric_is_mismatch() {
        let pt = || arg(Type::point3(Type::length()));
        let args = [pt(), pt(), arg(Type::angle())];
        let mut diags = Vec::new();
        check_relation_arg_types(RelationKind::Distance, &args, span(), &mut diags);
        assert_eq!(
            diags.len(),
            1,
            "expected exactly 1 diagnostic, got: {diags:?}"
        );
        assert_eq!(diags[0].code, Some(DiagnosticCode::ArgTypeMismatch));
        assert!(
            diags[0].message.contains("Length"),
            "B10 message must name the expected dimension 'Length': {}",
            diags[0].message
        );
    }

    /// `angle(Axis, Axis, Angle)` — correct metric dimension, operands lift to
    /// `Direction` → no diagnostics.
    #[test]
    fn check_unit_angle_with_correct_metric_is_clean() {
        let args = [arg(Type::Axis), arg(Type::Axis), arg(Type::angle())];
        let mut diags = Vec::new();
        check_relation_arg_types(RelationKind::Angle, &args, span(), &mut diags);
        assert!(
            diags.is_empty(),
            "correct angle call must be clean, got: {diags:?}"
        );
    }

    // (b) KIND/PROJECTION layer — operands must project to the named datum,
    //     "implicit projection iff unique" (§3.2(b)/§3.3, reuses β codes).

    /// `angle(Point, Point, Angle)` — a `Point` has no `Direction` projection, so
    /// the operand fails to lift: B9 `DatumProjectionUnavailable`. Exactly one
    /// projection diagnostic (anti-cascade: stop at the first failing operand).
    #[test]
    fn check_projection_angle_on_points_is_unavailable() {
        let pt = || arg(Type::point3(Type::length()));
        let args = [pt(), pt(), arg(Type::angle())];
        let mut diags = Vec::new();
        check_relation_arg_types(RelationKind::Angle, &args, span(), &mut diags);
        assert_eq!(
            diags.len(),
            1,
            "expected exactly 1 diagnostic, got: {diags:?}"
        );
        assert_eq!(
            diags[0].code,
            Some(DiagnosticCode::DatumProjectionUnavailable)
        );
    }

    /// `parallel(Frame, Frame)` — a bare directional projection on a `Frame` is
    /// ambiguous (could be any basis axis): `DatumProjectionAmbiguous`. The code is
    /// the stable contract; the message suggests the disambiguating `.x/.y/.z`.
    #[test]
    fn check_projection_parallel_on_frames_is_ambiguous() {
        let args = [arg(Type::Frame(3)), arg(Type::Frame(3))];
        let mut diags = Vec::new();
        check_relation_arg_types(RelationKind::Parallel, &args, span(), &mut diags);
        assert_eq!(
            diags.len(),
            1,
            "expected exactly 1 diagnostic, got: {diags:?}"
        );
        assert_eq!(
            diags[0].code,
            Some(DiagnosticCode::DatumProjectionAmbiguous)
        );
    }

    /// Operands that already are (or lift uniquely to) the named datum are clean:
    /// `angle`(Axis→Direction), `flush`(Plane same-kind), `concentric`(Axis same-kind).
    #[test]
    fn check_projection_clean_when_operands_lift() {
        // angle: Axis → Direction via .dir
        let mut d1 = Vec::new();
        check_relation_arg_types(
            RelationKind::Angle,
            &[arg(Type::Axis), arg(Type::Axis), arg(Type::angle())],
            span(),
            &mut d1,
        );
        assert!(
            d1.is_empty(),
            "angle(Axis,Axis,Angle) must be clean, got: {d1:?}"
        );

        // flush: Plane same-kind
        let mut d2 = Vec::new();
        check_relation_arg_types(
            RelationKind::Flush,
            &[arg(Type::Plane), arg(Type::Plane)],
            span(),
            &mut d2,
        );
        assert!(
            d2.is_empty(),
            "flush(Plane,Plane) must be clean, got: {d2:?}"
        );

        // concentric: Axis same-kind
        let mut d3 = Vec::new();
        check_relation_arg_types(
            RelationKind::Concentric,
            &[arg(Type::Axis), arg(Type::Axis)],
            span(),
            &mut d3,
        );
        assert!(
            d3.is_empty(),
            "concentric(Axis,Axis) must be clean, got: {d3:?}"
        );
    }

    // (c) CURATION layer — only unconditionally-well-defined signatures ship
    //     (§3.2(c)): there is no bare plane-to-plane `distance`; use `offset`.

    /// `distance(Plane, Plane, Length)` — there is no bare plane-to-plane distance;
    /// the well-defined relation is `offset`. A `Plane` operand on `distance` emits
    /// a single kind diagnostic hinting "use offset". (`offset` itself bundles its
    /// own parallelism precondition.)
    #[test]
    fn check_curation_distance_on_planes_hints_use_offset() {
        let args = [arg(Type::Plane), arg(Type::Plane), arg(Type::length())];
        let mut diags = Vec::new();
        check_relation_arg_types(RelationKind::Distance, &args, span(), &mut diags);
        assert_eq!(
            diags.len(),
            1,
            "expected exactly 1 diagnostic, got: {diags:?}"
        );
        assert_eq!(
            diags[0].message,
            "distance: no plane-to-plane distance; use offset(a, b, δ) for plane separation"
        );
    }

    /// `offset(Plane, Plane, Length)` — the curated plane-separation relation: clean.
    #[test]
    fn check_curation_offset_on_planes_is_clean() {
        let args = [arg(Type::Plane), arg(Type::Plane), arg(Type::length())];
        let mut diags = Vec::new();
        check_relation_arg_types(RelationKind::Offset, &args, span(), &mut diags);
        assert!(
            diags.is_empty(),
            "offset(Plane,Plane,Length) must be clean, got: {diags:?}"
        );
    }

    // GRADUALISM (PRD decision-6) — poison/unresolved args pass silently.

    /// A `Type::Error` (poison) or `Type::TypeParam` (unresolved) operand or metric
    /// suppresses the relevant relation arg diagnostic (anti-cascade gradualism),
    /// mirroring `check_builtin_arg_types`.
    #[test]
    fn check_gradualism_error_and_type_param_pass_silently() {
        // metric poison: angle metric = Error → unit check skipped (operands lift OK).
        let mut d1 = Vec::new();
        check_relation_arg_types(
            RelationKind::Angle,
            &[arg(Type::Axis), arg(Type::Axis), arg(Type::Error)],
            span(),
            &mut d1,
        );
        assert!(d1.is_empty(), "Error metric must be skipped, got: {d1:?}");

        // operand poison: angle operands = Error → projection check skipped.
        let mut d2 = Vec::new();
        check_relation_arg_types(
            RelationKind::Angle,
            &[arg(Type::Error), arg(Type::Error), arg(Type::angle())],
            span(),
            &mut d2,
        );
        assert!(d2.is_empty(), "Error operands must be skipped, got: {d2:?}");

        // unresolved type params everywhere → all checks skipped.
        let mut d3 = Vec::new();
        let tp = || arg(Type::TypeParam("T".to_string()));
        check_relation_arg_types(RelationKind::Distance, &[tp(), tp(), tp()], span(), &mut d3);
        assert!(d3.is_empty(), "TypeParam args must be skipped, got: {d3:?}");
    }

    /// `Type::ScalarParam` — a `Scalar<Q>` metric inside a generic fn signature
    /// (`fn f<Q: Dimension>(..., theta: Scalar<Q>) ...`) has a KNOWN family (it is
    /// a scalar) but an UNRESOLVED dimension. Fn bodies compile once and are
    /// never re-checked once `Q` is bound, so the unit layer's dimension
    /// comparison is dropped rather than deferred — the same "known kind,
    /// unresolved detail" bucket `TypeParam` gradualism already covers.
    /// Exercises the metric slot for all three metric-DRIVE relation names.
    #[test]
    fn check_gradualism_scalar_param_metric_slot_passes_silently() {
        // angle: Axis/Axis operands + Scalar<Q> metric.
        let mut d1 = Vec::new();
        check_relation_arg_types(
            RelationKind::Angle,
            &[
                arg(Type::Axis),
                arg(Type::Axis),
                arg(Type::ScalarParam("Q".to_string())),
            ],
            span(),
            &mut d1,
        );
        assert!(
            d1.is_empty(),
            "angle metric ScalarParam(Q) must be skipped, got: {d1:?}"
        );

        // distance: Point3<Length>/Point3<Length> operands + Scalar<Q> metric.
        let pt = || arg(Type::point3(Type::length()));
        let mut d2 = Vec::new();
        check_relation_arg_types(
            RelationKind::Distance,
            &[pt(), pt(), arg(Type::ScalarParam("Q".to_string()))],
            span(),
            &mut d2,
        );
        assert!(
            d2.is_empty(),
            "distance metric ScalarParam(Q) must be skipped, got: {d2:?}"
        );

        // offset: Plane/Plane operands + Scalar<Q> metric.
        let mut d3 = Vec::new();
        check_relation_arg_types(
            RelationKind::Offset,
            &[
                arg(Type::Plane),
                arg(Type::Plane),
                arg(Type::ScalarParam("Q".to_string())),
            ],
            span(),
            &mut d3,
        );
        assert!(
            d3.is_empty(),
            "offset metric ScalarParam(Q) must be skipped, got: {d3:?}"
        );
    }

    /// `Type::ScalarParam` in `tangent`'s radius slots — driven through the
    /// `check_relation_arg_types(RelationKind::Tangent, ...)` entry point so the
    /// test exercises the real call path into `check_tangent_operands`. Covers every
    /// radius arity `tangent_combo` allows, including a MIXED concrete/ScalarParam
    /// pair (the case the radius loop's `.skip(2)` iteration exists to catch — a
    /// checker that looked only at slot 2 would miss a ScalarParam at slot 3).
    #[test]
    fn check_gradualism_scalar_param_tangent_radius_passes_silently() {
        let sp = || arg(Type::ScalarParam("Q".to_string()));

        // cylinder/plane: one radius.
        let mut d1 = Vec::new();
        check_relation_arg_types(
            RelationKind::Tangent,
            &[arg(Type::Axis), arg(Type::Plane), sp()],
            span(),
            &mut d1,
        );
        assert!(
            d1.is_empty(),
            "tangent(Axis, Plane, ScalarParam) must be skipped, got: {d1:?}"
        );

        // cylinder/cylinder: two radii, both ScalarParam.
        let mut d2 = Vec::new();
        check_relation_arg_types(
            RelationKind::Tangent,
            &[arg(Type::Axis), arg(Type::Axis), sp(), sp()],
            span(),
            &mut d2,
        );
        assert!(
            d2.is_empty(),
            "tangent(Axis, Axis, ScalarParam, ScalarParam) must be skipped, got: {d2:?}"
        );

        // cylinder/cylinder: MIXED radii — one concrete Length, one ScalarParam.
        let mut d3 = Vec::new();
        check_relation_arg_types(
            RelationKind::Tangent,
            &[arg(Type::Axis), arg(Type::Axis), arg(Type::length()), sp()],
            span(),
            &mut d3,
        );
        assert!(
            d3.is_empty(),
            "tangent(Axis, Axis, Length, ScalarParam) must be skipped, got: {d3:?}"
        );

        // sphere/plane: one radius.
        let pt = || arg(Type::point3(Type::length()));
        let mut d4 = Vec::new();
        check_relation_arg_types(
            RelationKind::Tangent,
            &[pt(), arg(Type::Plane), sp()],
            span(),
            &mut d4,
        );
        assert!(
            d4.is_empty(),
            "tangent(Point, Plane, ScalarParam) must be skipped, got: {d4:?}"
        );
    }

    /// Anti-over-broadening negative guard: a CONCRETE wrong-dimension radius must
    /// STILL emit `ArgTypeMismatch` even after `ScalarParam` joins the tangent
    /// radius-slot skip-set.
    #[test]
    fn check_gradualism_scalar_param_tangent_radius_still_rejects_concrete_wrong_dimension() {
        let args = [arg(Type::Axis), arg(Type::Plane), arg(Type::angle())];
        let mut diags = Vec::new();
        check_relation_arg_types(RelationKind::Tangent, &args, span(), &mut diags);
        assert_eq!(
            diags.len(),
            1,
            "expected exactly 1 diagnostic, got: {diags:?}"
        );
        assert_eq!(diags[0].code, Some(DiagnosticCode::ArgTypeMismatch));
    }

    /// Anti-over-broadening negative guard, operand layer: pins the deliberate
    /// asymmetry documented at `check_tangent_operands`'s operand-pair
    /// gradualism guard — that guard's skip-set is narrower than the radius
    /// loop's and does NOT include `ScalarParam`, because a scalar is never a
    /// legitimate `tangent` datum. A `ScalarParam` fed into operand slot 0
    /// must still draw `TangentOperandsUnsupported`. Without this test, a
    /// future "harmonise the two skip-sets" edit that adds `ScalarParam` to
    /// that guard would suppress a real diagnostic and the suite would stay
    /// green.
    #[test]
    fn check_gradualism_scalar_param_tangent_operand_still_rejects() {
        let args = [
            arg(Type::ScalarParam("Q".to_string())),
            arg(Type::Plane),
            arg(Type::length()),
        ];
        let mut diags = Vec::new();
        check_relation_arg_types(RelationKind::Tangent, &args, span(), &mut diags);
        assert_eq!(
            diags.len(),
            1,
            "expected exactly 1 diagnostic, got: {diags:?}"
        );
        assert_eq!(
            diags[0].code,
            Some(DiagnosticCode::TangentOperandsUnsupported)
        );
    }

    /// Anti-over-broadening negative guard, operand layer (KIND/PROJECTION):
    /// the sibling of the guard above for `check_relation_arg_types`'s own
    /// operand-datum loop (§3.2 layer (b)), which is likewise deliberately
    /// narrower than the metric-slot skip-set and does not include
    /// `ScalarParam`. A `ScalarParam` operand can never lift to a
    /// `Direction`/`Axis`/`Plane`/`Point` datum, so it must still draw
    /// `DatumProjectionUnavailable`.
    #[test]
    fn check_gradualism_scalar_param_angle_operand_still_rejects() {
        let args = [
            arg(Type::ScalarParam("Q".to_string())),
            arg(Type::Axis),
            arg(Type::angle()),
        ];
        let mut diags = Vec::new();
        check_relation_arg_types(RelationKind::Angle, &args, span(), &mut diags);
        assert_eq!(
            diags.len(),
            1,
            "expected exactly 1 diagnostic, got: {diags:?}"
        );
        assert_eq!(
            diags[0].code,
            Some(DiagnosticCode::DatumProjectionUnavailable)
        );
    }

    // ── relation_contract_for_call: the LSP-facing traversal ─────────────────
    //
    // `relation_contract_for_call` is the compiler-side walk backing reify-lsp's
    // hover signal: it scopes to the enclosing decl, traverses each value cell's
    // (and guarded-group member's) compiled expr tree pre-order, and renders the
    // contract for the first relation `FunctionCall` — with the arity-2
    // `angle`/`distance` DERIVE forms excluded via `relation_call`.
    // The pure-function tests above never reach this control flow, so these cases
    // exercise it directly over a real `CompiledModule`.

    /// Compile `source` through the crate's OWN stdlib entry points. NOTE: this
    /// must NOT go through `reify_test_support::bootstrap_compile_source_with_stdlib` — the
    /// crate's `[dev-dependencies]` self-pull (`reify-compiler { features =
    /// ["test-support"] }`) puts two `reify_compiler` instances in the unit-test
    /// graph, and that helper returns the *external* instance's `CompiledModule`,
    /// which would not unify with `crate::CompiledModule` here (E0308). Building
    /// via `crate::parse_with_stdlib` + `crate::compile_with_stdlib` keeps the
    /// module in the internal instance so `relation_contract_for_call` accepts it.
    fn compile_module(source: &str) -> crate::types::CompiledModule {
        let parsed = crate::parse_with_stdlib(source, reify_core::ModulePath::single("test"));
        crate::compile_with_stdlib(&parsed)
    }

    /// A relation call in a value cell is found and its contract rendered, both
    /// when scoped to the enclosing decl and when searching every template.
    #[test]
    fn relation_contract_for_call_finds_relation_in_value_cell() {
        let module = compile_module(
            "structure S {\n    param a : Axis\n    param b : Axis\n    let r = concentric(a, b)\n}",
        );
        let expected = Some("concentric(Axis,Axis) -> Relation removes 4".to_string());
        assert_eq!(
            relation_contract_for_call(&module, "concentric", Some("S")),
            expected,
            "must find the concentric call in S's value cell and render its contract"
        );
        // `None` enclosing_decl searches every template and finds the same call.
        assert_eq!(
            relation_contract_for_call(&module, "concentric", None),
            expected,
            "unscoped search must also find the concentric call"
        );
    }

    /// The arity-2 `distance(p1, p2)` DERIVE form is a geometry query, not a
    /// relation: `relation_call` returns `None` for it, so the
    /// traversal's relation filter excludes it and the contract is `None`.
    #[test]
    fn relation_contract_for_call_excludes_arity2_distance() {
        let module = compile_module(
            "structure S {\n    param p1 : Point3<Length>\n    param p2 : Point3<Length>\n    \
             let d = distance(p1, p2)\n}",
        );
        assert_eq!(
            relation_contract_for_call(&module, "distance", Some("S")),
            None,
            "arity-2 distance(p1, p2) is a geometry query — must be excluded from hover"
        );
    }

    /// `enclosing_decl` scopes the search: a call living in `S` is invisible when
    /// the search is scoped to a sibling template `T` that does not contain it.
    #[test]
    fn relation_contract_for_call_scopes_to_enclosing_decl() {
        let module = compile_module(
            "structure S {\n    param a : Axis\n    param b : Axis\n    let r = concentric(a, b)\n}\n\
             structure T {\n    param x : Axis\n}",
        );
        assert_eq!(
            relation_contract_for_call(&module, "concentric", Some("T")),
            None,
            "concentric lives in S — scoping the search to T must find nothing"
        );
        assert!(
            relation_contract_for_call(&module, "concentric", Some("S")).is_some(),
            "scoping the search to S must still find the concentric call"
        );
    }
}
