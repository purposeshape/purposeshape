//! Mechanism builder stdlib (task 2528).
//!
//! Implements the v0.1 `mechanism().body(...)` builder per
//! `docs/prds/kinematic-constraints.md` task 3 and `docs/reify-stdlib-reference.md` §13.2.
//!
//! Mechanism state is encoded as a `Value::Map` with the shape:
//! `{ "kind": "mechanism", "bodies": List(body_record...), "joint_parents": Map(joint→parent), "loop_closures": List(loop_closure_record...), "next_id": Int(N) }`.
//!
//! `loop_closures` (v0.2) records closed-chain edges as constraint records
//! rather than rejecting them — see `make_loop_closure_record` for the
//! per-entry shape. Open-chain mechanisms carry an empty list.
//!
//! On a `duplicate_solid` or `world_parented_closure` error the Map
//! additionally carries `error`, `error_path1`, `error_path2`, and
//! `error_message` fields (`error_path1` and `error_path2` are empty Lists
//! for both — they were used by the v0.1 `closed_chain` error which is no
//! longer emitted). See plan §"Mechanism Map shape".
//!
//! `world_parented_closure` (task 7186) rejects a CLOSING edge whose
//! `parent` is the world sentinel: such a closure has no joint on the
//! closing side, so the loop-closure solver has no free variable to satisfy
//! it. A plain OPEN edge parented to `world()` is the common case and is
//! unaffected.
//!
//! Errors are typed by [`MechanismError`]: it stamps the `error`
//! discriminator onto the Map, parses it back ([`MechanismError::from_value`])
//! and names each error's `DiagnosticCode`. `reify-eval`'s
//! `detect_mechanism_errors` routes every errored mechanism Map through it
//! to one coded `Severity::Error` diagnostic.

use std::collections::BTreeMap;

use reify_core::DiagnosticCode;
use reify_ir::Value;

use crate::geometry::transform_identity;
use crate::joints::is_joint_value;

/// Evaluate a mechanism stdlib function by name.
///
/// Returns `Some(Value)` for known function names (including
/// `Some(Value::Undef)` on validation failure), or `None` for unknown names.
pub(crate) fn eval_mechanism(name: &str, args: &[Value]) -> Option<Value> {
    Some(match name {
        "mechanism" => {
            if !args.is_empty() {
                return Some(Value::Undef);
            }
            make_empty_mechanism()
        }
        "world" => {
            if !args.is_empty() {
                return Some(Value::Undef);
            }
            make_world_sentinel()
        }
        "body" => {
            // Dispatch on arity. The 3-arg (default parent = world,
            // identity pose), 4-arg (explicit parent, identity pose),
            // and 5-arg (explicit parent + pose) forms all delegate to
            // the same `append_body` core after substituting defaults
            // for any omitted argument.
            //
            // Validation surface (each guard short-circuits to
            // Value::Undef BEFORE any state mutation; pinned by the
            // step-11 input-validation test block):
            //   args.len() ∈ {3, 4, 5}                  → arity guard
            //   args[0] is a Map with kind="mechanism"  → mechanism guard
            //   args[2] is a joint value                → at-arg guard
            //   args[3] is a joint value or world       → parent guard (4/5-arg)
            //   args[4] is a Value::Transform           → pose guard (5-arg)
            if !matches!(args.len(), 3..=5) {
                return Some(Value::Undef);
            }

            // Validate args[0] is a Mechanism Map. This guard runs
            // BEFORE the errored-mechanism short-circuit so only Maps
            // that are actually Mechanisms get the propagation path —
            // an unrelated error-bearing Map (or a test-constructed
            // Map without `kind="mechanism"`) must surface as Undef
            // rather than propagating verbatim.
            let mech_map = match &args[0] {
                Value::Map(m) => m,
                _ => return Some(Value::Undef),
            };
            if mech_map.get(&Value::String("kind".to_string()))
                != Some(&Value::String("mechanism".to_string()))
            {
                return Some(Value::Undef);
            }

            // Errored-mechanism short-circuit: if the Mechanism Map
            // already carries an "error" key, return it verbatim. This
            // locks in idempotent error propagation so callers can
            // chain `.body(...)` calls without each link re-validating
            // in a way that could mask the original error (test step-21).
            if mech_map.contains_key(&Value::String("error".to_string())) {
                return Some(args[0].clone());
            }

            // Validate args[2] is a joint value.
            if !is_joint_value(&args[2]) {
                return Some(Value::Undef);
            }

            // Resolve the parent argument: 3-arg form defaults to the
            // world sentinel; 4- and 5-arg forms take args[3] which
            // must be a joint value or the world sentinel.
            let parent = if args.len() >= 4 {
                if !is_joint_value(&args[3]) && !is_world(&args[3]) {
                    return Some(Value::Undef);
                }
                args[3].clone()
            } else {
                make_world_sentinel()
            };

            // Resolve the pose argument: 3- and 4-arg forms default to
            // the identity transform; the 5-arg form takes args[4]
            // which must be a Value::Transform.
            let pose = if args.len() == 5 {
                if !matches!(&args[4], Value::Transform { .. }) {
                    return Some(Value::Undef);
                }
                args[4].clone()
            } else {
                transform_identity()
            };

            append_body(mech_map, args[1].clone(), args[2].clone(), parent, pose)
        }
        "body_id_of" => {
            // 2 args: (mechanism, solid).
            if args.len() != 2 {
                return Some(Value::Undef);
            }
            // Validate args[0] is a Mechanism Map.
            let mech_map = match &args[0] {
                Value::Map(m) => m,
                _ => return Some(Value::Undef),
            };
            if mech_map.get(&Value::String("kind".to_string()))
                != Some(&Value::String("mechanism".to_string()))
            {
                return Some(Value::Undef);
            }
            // Errored Mechanism short-circuit: an errored mechanism's
            // bodies list may be incomplete or stale (the bodies
            // recorded before the error are preserved verbatim). A
            // user who chains `body_id_of()` onto an errored
            // mechanism would otherwise get a plausible-looking Int
            // back and never see the underlying closed_chain /
            // duplicate_solid. Return Undef instead so the caller is
            // forced to reckon with the error before relying on a
            // body id. The companion test
            // `body_id_of_on_errored_mechanism_returns_undef` pins
            // this behaviour so future refactors can't silently
            // change it.
            if mech_map.contains_key(&Value::String("error".to_string())) {
                return Some(Value::Undef);
            }
            // Iterate `bodies` and return the id of the first record
            // whose `solid` field equals args[1] by structural Value
            // equality. The PRD calls for "referential identity" but
            // the v0.1 Value model only exposes structural equality —
            // see the design-decision note in plan.json.
            let bodies = match mech_map.get(&Value::String("bodies".to_string())) {
                Some(Value::List(b)) => b,
                _ => return Some(Value::Undef),
            };
            for body in bodies {
                let body_map = match body {
                    Value::Map(b) => b,
                    _ => continue,
                };
                if body_map.get(&Value::String("solid".to_string())) == Some(&args[1]) {
                    return Some(
                        body_map
                            .get(&Value::String("id".to_string()))
                            .cloned()
                            .unwrap_or(Value::Undef),
                    );
                }
            }
            Value::Undef
        }
        _ => return None,
    })
}

/// Build the canonical empty Mechanism `Value::Map`.
///
/// Shape (alphabetical key order, matching `BTreeMap` iteration):
/// - `bodies` → `Value::List(vec![])`
/// - `joint_parents` → `Value::Map(BTreeMap::new())`
/// - `kind` → `Value::String("mechanism")`
/// - `loop_closures` → `Value::List(vec![])` — records loop-closure
///   constraints (one entry per closing body() call; see v0.2 migration).
/// - `next_id` → `Value::Int(0)`
///
/// Parallel to `make_joint`/`make_coupling` in `joints.rs`.
fn make_empty_mechanism() -> Value {
    let mut m = BTreeMap::new();
    m.insert(Value::String("bodies".to_string()), Value::List(vec![]));
    m.insert(
        Value::String("joint_parents".to_string()),
        Value::Map(BTreeMap::new()),
    );
    m.insert(
        Value::String("kind".to_string()),
        Value::String("mechanism".to_string()),
    );
    m.insert(
        Value::String("loop_closures".to_string()),
        Value::List(vec![]),
    );
    m.insert(Value::String("next_id".to_string()), Value::Int(0));
    Value::Map(m)
}

/// Build the world-frame sentinel `Value::Map` with the single key
/// `kind = "world"`. The sentinel is the implicit ground-frame root of
/// every Mechanism DAG and the default `parent` argument for `body()`
/// when omitted (`docs/reify-stdlib-reference.md` §13.2).
fn make_world_sentinel() -> Value {
    let mut m = BTreeMap::new();
    m.insert(
        Value::String("kind".to_string()),
        Value::String("world".to_string()),
    );
    Value::Map(m)
}

/// Returns true when `v` is the world-frame sentinel — a `Value::Map`
/// whose `kind` field equals `"world"`. Used by `body()` parent-arg
/// validation (the world sentinel is an acceptable parent value).
pub(crate) fn is_world(v: &Value) -> bool {
    match v {
        Value::Map(m) => matches!(
            m.get(&Value::String("kind".to_string())),
            Some(Value::String(s)) if s == "world"
        ),
        _ => false,
    }
}

/// Encode a body `pose` as a synthetic 0-DOF rigid link:
/// `Value::Map { "kind": "fixed", "origin": <pose> }`.
///
/// **Why this shape composes correctly through the unmodified chain
/// machinery.** `joints.rs::transform_at` computes the per-kind motion
/// first and then applies `origin ∘ motion` UNIFORMLY, once, outside every
/// per-kind arm (PRD §7.2). The `fixed` arm's motion is the identity, so
/// the link evaluates to exactly `origin ∘ I = pose`. Every existing chain
/// consumer — `chain_transform`, `chain_jacobian_fd`,
/// `loop_residual_jacobian_by_joint` — therefore consumes it with no
/// signature change, and `extract_loop_closure_chains` resolves it to the
/// 0-DOF sentinel without making it a solver free variable: it is not a
/// driving joint (`JointKind::is_driving`).
pub(crate) fn pose_link(pose: &Value) -> Value {
    let mut m = BTreeMap::new();
    m.insert(
        Value::String("kind".to_string()),
        Value::String("fixed".to_string()),
    );
    m.insert(Value::String("origin".to_string()), pose.clone());
    Value::Map(m)
}

/// Structural equality against [`transform_identity`].
///
/// This is a SIZE OPTIMISATION, not a correctness gate: a semantically-
/// identity pose that fails this structural test simply yields an identity
/// rigid link, which composes to a no-op in the residual. Its only job is
/// to keep the closure paths of the 3-/4-arg `body()` forms (whose pose
/// defaults to `transform_identity()`) byte-identical to their pre-task-7186
/// shapes.
fn is_identity_pose(pose: &Value) -> bool {
    pose == &transform_identity()
}

/// Build a body record `Value::Map` with the standard five-key layout:
/// `at`, `id`, `parent`, `pose`, `solid` (alphabetical, matching `BTreeMap`
/// iteration). Parallel to `make_joint`/`make_coupling` in `joints.rs`.
///
/// **Subtle: `parent` vs spanning-tree on closing edges.** The `parent`
/// field stored in the body record reflects the user-supplied `parent`
/// joint from the `body()` call — i.e. user intent. For closing edges
/// (parent-conflict, joint-graph cycle, or self-loop), the spanning-tree
/// edge that forward-kinematics uses is recorded in the mechanism's
/// `joint_parents` map (which retains the first-recorded `at → parent`
/// edge under v0.2's "first-recorded wins" policy), NOT in the body
/// record. So for closing-edge bodies, `body.parent` may disagree with
/// `joint_parents.get(body.at)`. Consumers that compute FK or walk the
/// spanning tree must read `joint_parents`, not `body.parent`. The
/// closing edge itself is captured separately in the mechanism's
/// `loop_closures` list.
fn make_body_record(id: i64, solid: Value, at: Value, parent: Value, pose: Value) -> Value {
    let mut b = BTreeMap::new();
    b.insert(Value::String("at".to_string()), at);
    b.insert(Value::String("id".to_string()), Value::Int(id));
    b.insert(Value::String("parent".to_string()), parent);
    b.insert(Value::String("pose".to_string()), pose);
    b.insert(Value::String("solid".to_string()), solid);
    Value::Map(b)
}

/// Walk the `joint_parents` map ancestor-ward starting from `start`,
/// returning the chain of joints in **top-down** order:
/// `[oldest_recorded_ancestor, ..., parent_of_start, start]`. The world
/// sentinel is NOT included in the returned vector — callers prepend it
/// to form the canonical `[world, ..., at]` error path.
///
/// Cycle-safe: the walk is capped at `joint_parents.len() + 1` so cyclic
/// edges produced before the cycle-detection pass cannot loop here.
fn walk_to_world(joint_parents: &BTreeMap<Value, Value>, start: &Value) -> Vec<Value> {
    let mut walk = Vec::new();
    let mut current = start.clone();
    let cap = joint_parents.len() + 1;
    while walk.len() < cap {
        if is_world(&current) {
            // The world sentinel is prepended by the caller, not stored
            // mid-walk; stop here.
            break;
        }
        walk.push(current.clone());
        match joint_parents.get(&current) {
            Some(parent) => current = parent.clone(),
            None => break, // No further recorded ancestor; implicit world.
        }
    }
    // Walk accumulated child→parent (bottom-up). Reverse for top-down.
    walk.reverse();
    walk
}

/// Returns `true` if adding the edge `(at → parent)` to `joint_parents`
/// would close a cycle. The check walks the pre-edge `joint_parents`
/// from `parent` ancestor-ward; if the walk encounters `at`, the new
/// edge closes a cycle. Returns `false` if the walk reaches the world
/// sentinel or a node with no recorded parent.
///
/// Cycle-safe: bounded at `joint_parents.len() + 1` so any pre-existing
/// cycle (which would only be present in defensive scenarios — the
/// builder eagerly rejects every cycle-creating edge) cannot loop here.
fn cycle_introduced(pre_edge: &BTreeMap<Value, Value>, at: &Value, parent: &Value) -> bool {
    let mut current = parent.clone();
    let cap = pre_edge.len() + 1;
    for _ in 0..cap {
        if is_world(&current) {
            return false;
        }
        if &current == at {
            return true;
        }
        match pre_edge.get(&current) {
            Some(p) => current = p.clone(),
            None => return false,
        }
    }
    // Bound exhausted without reaching world or `at` — defensive: the
    // pre-edge graph is itself cyclic, so adding any edge "closes a
    // cycle" in the loose sense. Conservative truthy answer.
    true
}

/// The typed table of errors the mechanism builder records on a Mechanism
/// Map.
///
/// An errored Mechanism keeps `kind = "mechanism"` and every other field, and
/// additionally carries `error` (this variant's [`discriminator`]),
/// `error_message`, and empty-List `error_path1` / `error_path2` (v0.1
/// error-Map shape uniformity: the paths were used by the retired v0.1
/// `closed_chain` error; see the module doc).
///
/// [`decorate`] is the one producer and [`from_value`] the one parser. Both
/// read the discriminator from [`discriminator`]'s exhaustive match, so the
/// produce→parse round trip holds by construction. [`code`] names the
/// `DiagnosticCode` that `reify-eval`'s `detect_mechanism_errors` emits for an
/// errored Map.
///
/// [`discriminator`]: MechanismError::discriminator
/// [`decorate`]: MechanismError::decorate
/// [`from_value`]: MechanismError::from_value
/// [`code`]: MechanismError::code
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MechanismError {
    /// A `body()` call attached a solid already recorded in the mechanism.
    DuplicateSolid,
    /// A CLOSING edge (its joint already has a different parent) is
    /// parented to `world()`, so the closing side has no joint to solve.
    WorldParentedClosure,
}

impl MechanismError {
    /// Every variant, in declaration order.
    pub const ALL: [MechanismError; 2] = [
        MechanismError::DuplicateSolid,
        MechanismError::WorldParentedClosure,
    ];

    /// The String stamped into an errored Mechanism Map's `error` field.
    pub fn discriminator(self) -> &'static str {
        match self {
            MechanismError::DuplicateSolid => "duplicate_solid",
            MechanismError::WorldParentedClosure => "world_parented_closure",
        }
    }

    /// The diagnostic code an errored Map of this kind is reported under.
    pub fn code(self) -> DiagnosticCode {
        match self {
            MechanismError::DuplicateSolid => DiagnosticCode::MechanismDuplicateSolid,
            MechanismError::WorldParentedClosure => DiagnosticCode::MechanismWorldParentedClosure,
        }
    }

    /// Parse an errored Mechanism Map: `Some` iff `value` is a `Value::Map`
    /// whose `kind` is the String `"mechanism"` and whose `error` is a String
    /// equal to some variant's [`discriminator`](MechanismError::discriminator).
    ///
    /// The `kind` guard keeps an error Map of another kind that reuses a
    /// mechanism discriminator from being claimed by this table.
    pub fn from_value(value: &Value) -> Option<MechanismError> {
        let Value::Map(map) = value else {
            return None;
        };
        match map.get(&Value::String("kind".to_string())) {
            Some(Value::String(kind)) if kind == "mechanism" => {}
            _ => return None,
        }
        let Some(Value::String(error)) = map.get(&Value::String("error".to_string())) else {
            return None;
        };
        MechanismError::ALL
            .into_iter()
            .find(|e| e.discriminator() == error)
    }

    /// Decorate an existing Mechanism Map with this error's fields. Preserves
    /// every input field (`bodies`, `joint_parents`, `loop_closures`,
    /// `next_id`, `kind`, …) verbatim and sets `error` to this variant's
    /// discriminator, `error_message` to `message`, and `error_path1` /
    /// `error_path2` to empty Lists.
    ///
    /// Callers are the duplicate-solid scan and the world-parent guard in
    /// `append_body`; the WHY of each error lives at its call site.
    fn decorate(self, mech_map: &BTreeMap<Value, Value>, message: String) -> Value {
        let mut new_map = mech_map.clone();
        new_map.insert(
            Value::String("error".to_string()),
            Value::String(self.discriminator().to_string()),
        );
        new_map.insert(
            Value::String("error_message".to_string()),
            Value::String(message),
        );
        new_map.insert(
            Value::String("error_path1".to_string()),
            Value::List(Vec::new()),
        );
        new_map.insert(
            Value::String("error_path2".to_string()),
            Value::List(Vec::new()),
        );
        Value::Map(new_map)
    }
}

/// Build a single loop-closure record `Value::Map` with the five-key shape:
/// `{ body_id, closing_joint, kind="loop_closure", path_a, path_b }`.
///
/// Both paths carry the world sentinel at the head, but they do **not**
/// share a terminator — the two shapes differ, and differ again by branch
/// (task 7186 defect A):
///
/// * `path_a` is always `[world, joint_0, ..., closing_joint]`: the
///   spanning-tree walk down to the shared pivot, terminating AT the
///   closing joint.
/// * `path_b`, on the **parent-conflict** branch, is
///   `[world, joint_0, ..., parent]`: the walk that reaches the same pivot
///   through the closing edge's `parent`. It terminates at `parent` and
///   does **not** contain the closing joint at all — composing the closing
///   joint on both sides conjugates the residual instead of cancelling
///   (see the comment at the push site in `append_body`).
/// * `path_b`, on the **cycle / self-loop** branch, retains its
///   `[world, ..., at]` marker shape: `at` is appended so the closing node
///   is visible twice (once mid-walk as an ancestor of `parent`, once at
///   the tail). Its PRESENCE in `path_b` — not the duplication — is the
///   classification signal `mechanism_loop_closure_chains` reads to emit
///   `LoopClosureChain::Cycle`, and those chains are not solver-feedable in
///   the first place. The same signal catches the parent-conflict ANCESTOR
///   case, where `walk_to_world(parent)` passes through `at` and so puts the
///   closing joint mid-walk with no trailing marker.
///
/// On the parent-conflict branch `path_b` — and ONLY `path_b` — may
/// additionally carry ONE trailing synthetic 0-DOF rigid link
/// `{ kind: "fixed", origin: <pose> }`. It encodes the single meaning of `pose` on a closing
/// call: the closing edge is a rigid 0-DOF TIE from `parent` to `at`, so
/// the residual is `T_tree(at) == T(parent) ∘ pose` and the offset belongs
/// to the closing side alone. `path_a` is always joint-only. An identity
/// pose contributes no link, so the 3-/4-arg `body()` forms leave both
/// paths joint-only.
///
/// The closing joint is always available from the record's explicit
/// `closing_joint` field, on every branch.
fn make_loop_closure_record(
    body_id: i64,
    closing_joint: Value,
    path_a: Vec<Value>,
    path_b: Vec<Value>,
) -> Value {
    let mut m = BTreeMap::new();
    m.insert(Value::String("body_id".to_string()), Value::Int(body_id));
    m.insert(Value::String("closing_joint".to_string()), closing_joint);
    m.insert(
        Value::String("kind".to_string()),
        Value::String("loop_closure".to_string()),
    );
    m.insert(Value::String("path_a".to_string()), Value::List(path_a));
    m.insert(Value::String("path_b".to_string()), Value::List(path_b));
    Value::Map(m)
}

/// Append a body record to a Mechanism `Value::Map`, returning the new
/// (immutable) Mechanism Map. The 3-/4-/5-arg `body()` paths all
/// delegate here after substituting defaults for omitted arguments.
///
/// Side effects on the returned Map (vs. the input):
/// - `bodies` list grows by one record (with `id = m.next_id`).
/// - `joint_parents` records `at → parent` for open-chain edges.
///   On a closing edge (parent conflict or cycle), the spanning tree
///   is left untouched and a loop-closure record is appended to
///   `loop_closures` instead.
/// - `loop_closures` grows by one entry when a closing edge is detected.
/// - `next_id` increments by one.
///
/// Duplicate-solid detection still produces an error Map (unchanged
/// from v0.1). Closed-chain edges are now recorded as loop closures
/// (v0.2 behaviour — no error emitted), with ONE exception: a closing
/// edge whose `parent` is the world sentinel produces a
/// `world_parented_closure` error Map (task 7186 — see the guard's own
/// comment in the parent-conflict branch for why rejection beats every
/// softer remedy).
fn append_body(
    mech_map: &BTreeMap<Value, Value>,
    solid: Value,
    at: Value,
    parent: Value,
    pose: Value,
) -> Value {
    // Extract current bodies / joint_parents / next_id / loop_closures
    // with defense-in-depth fallbacks (the caller validated `kind = "mechanism"`).
    let mut bodies = match mech_map.get(&Value::String("bodies".to_string())) {
        Some(Value::List(b)) => b.clone(),
        _ => return Value::Undef,
    };
    let mut joint_parents = match mech_map.get(&Value::String("joint_parents".to_string())) {
        Some(Value::Map(jp)) => jp.clone(),
        _ => return Value::Undef,
    };
    let next_id = match mech_map.get(&Value::String("next_id".to_string())) {
        Some(Value::Int(n)) => *n,
        _ => return Value::Undef,
    };
    let mut loop_closures = match mech_map.get(&Value::String("loop_closures".to_string())) {
        Some(Value::List(lc)) => lc.clone(),
        // Defense-in-depth for hand-built Mechanism Maps (e.g. test
        // fixtures) that omit the field. `make_empty_mechanism` always
        // emits `loop_closures`, so no Mechanism Map produced by the
        // v0.2 builder reaches this branch.
        None => Vec::new(),
        // A present-but-wrong-typed value indicates a corrupt mechanism —
        // reject with Undef, matching the sibling-field guards at lines
        // 435-446 (bodies, joint_parents, next_id).
        Some(_) => return Value::Undef,
    };

    // Duplicate-solid detection: scan `bodies` for any existing record
    // whose `solid` field is structurally equal to the new solid. Runs
    // BEFORE the closed-chain checks so duplicate-solid takes precedence
    // when both errors would fire (per design-decisions in plan.json:
    // duplicate-solid is body-local and surfaces the smaller-scope
    // diagnostic first).
    //
    // v0.1 uses structural `Value` equality — the docs §13.2 spec says
    // "by referential identity" but Reify's Value model only exposes
    // structural equality. Reconciling the spec wording with it is
    // owned by #11080.
    //
    // Performance: this is an O(n) linear scan, making a chain of n
    // body() calls O(n²). Deliberately accepted for v0.1 — mechanisms
    // are documented (`docs/prds/kinematic-constraints.md` task 3) as
    // a handful of bodies, and an immutable Map-shaped state already
    // forces O(n) clones per call. If mechanisms ever grow large, the
    // remediation is a `seen_solids: BTreeSet<Value>` field alongside
    // `bodies` (deferred if a real workload demands it).
    for existing in &bodies {
        if let Value::Map(b) = existing
            && b.get(&Value::String("solid".to_string())) == Some(&solid)
        {
            return MechanismError::DuplicateSolid.decorate(
                mech_map,
                "duplicate solid: solid value already attached to a body in this mechanism"
                    .to_string(),
            );
        }
    }

    // Closed-chain conflict detection (v0.2): if `at` is already mapped to
    // a *different* parent, record a loop-closure constraint and continue
    // (do NOT error). The spanning-tree edge is left untouched — the
    // first-recorded `at → existing_parent` edge wins.
    // (Same-parent re-registration is a no-op overwrite handled below.)
    let skip_jp_insert = if let Some(existing_parent) = joint_parents.get(&at)
        && existing_parent != &parent
    {
        // Reject a CLOSING edge parented to the world sentinel at build
        // time, before any loop-closure record is built.
        //
        // Why this shape and no other: `path_b` below is
        // `[world] ++ walk_to_world(joint_parents, parent)`, and
        // `walk_to_world` returns an EMPTY vec iff `is_world(parent)` — it
        // breaks before pushing only for the world sentinel, whereas a
        // non-world parent with no recorded ancestor still yields `[parent]`.
        // So `path_b == [world]` (len 1) IFF `is_world(&parent)`; the guard is
        // exact and cannot over-reject (pinned by the negative control
        // `non_world_parented_closing_edge_still_records`).
        //
        // Rejection, not repair. With `parent == world` chain_b holds no
        // joints, so `free_b == []` for ANY bindings, and an empty `free_b`
        // validates: `newton_solve` at n = 0 returns `NotConverged { x: [] }`,
        // which snapshot.rs accepts on the same arm as `Converged`. Every
        // softer remedy (admitting `[world]` in `strip_world_sentinel`, or
        // padding `path_b` with an identity anchor) therefore trades a loud
        // whole-mechanism `Undef` for a normal-looking Snapshot carrying an
        // arbitrarily large unsatisfied closure — measured at 1.3 m on the
        // 5-arg form, with no diagnostic. The solver varies only the CLOSING
        // side's joints, so a world-parented closing edge (a GROUNDING
        // constraint, whose candidate free variables all live on chain_a) is
        // solvable only after a solver redesign, not here.
        //
        // Scope: this world-parent subcase alone, because it is decidable from
        // the path shape. The general `free_b.is_empty()` case — every chain_b
        // joint directly bound — is structurally identical but not statically
        // decidable here; it is the verdict-integrity surface owned by #7185,
        // and terminating `path_b` at the closing edge's `parent` makes it
        // easier to reach than it was.
        //
        // The guard is inside the parent-conflict arm on purpose: a plain OPEN
        // edge `body(m, s, j, world)` is the common case and is untouched.
        if is_world(&parent) {
            return MechanismError::WorldParentedClosure.decorate(
                mech_map,
                "closing edge parented to world(): a loop closure whose closing edge attaches \
                 to world() has no joint on the closing side, so the loop-closure solver has \
                 no free variable to satisfy it. Parent the closing edge to a joint on the \
                 other branch of the loop instead."
                    .to_string(),
            );
        }
        // The two paths meet at the closing joint's OUTPUT frame, and every
        // term appears on exactly ONE side:
        //
        //     path_a:  world → … → existing_parent → at     (spanning tree)
        //     path_b:  world → … → parent → [pose]          (closing edge)
        //     residual:  T_tree(at)  ==  T(parent) ∘ pose
        //
        // `at` is NOT appended to path_b. A term on both sides does not
        // cancel: with `T_a = X·A` and `T_b = Y·A` the residual
        // `log(inv(T_a)·T_b)` has zero set `inv(A)·inv(X)·Y·A = I ⟺ X = Y`,
        // so `A` CONJUGATES the residual, relocating the closure from the
        // closing joint's OUTPUT frame to its BASE frame — a whole link away
        // (pivot C to pivot B on the Grashof 4-bar,
        // examples/kinematic/relate_mounted_fourbar.ri), leaving a system
        // with no exact zero for Newton to find. This asymmetric shape is the
        // one the hand-built reference chains already use:
        // reify-eval-fea-tests/tests/closed_chain_idyn_e2e.rs (B4) and
        // reify-eval/tests/relate_mounted_joint_sweep_e2e.rs (B7). Pinned by
        // `parent_conflict_path_b_omits_closing_joint`.
        //
        // `pose` has ONE meaning on a closing call: the closing edge is a
        // rigid 0-DOF TIE `parent --pose--> at`. So it belongs to path_b
        // alone, exactly once, at the tail — never decorating a joint
        // mid-walk, and never on path_a, which is joint-only. A pose on
        // path_a would equate a body-solid frame against a joint frame: the
        // residual constrains JOINT frames, and the first-recorded body at
        // `at` is in general a different body from the closing one, so where
        // its solid sits says nothing about where the two joint frames must
        // coincide. Pinned by `first_recorded_body_pose_stays_out_of_path_a`
        // and `closing_body_pose_enters_path_b`.
        //
        // `snapshot::walk_fk` composes a parent-conflict closing body from
        // `body.parent` so FK applies this same tie exactly once and lands on
        // the frame the solve enforced.
        let world = make_world_sentinel();
        let mut path_a = vec![world.clone()];
        path_a.extend(walk_to_world(&joint_parents, existing_parent));
        path_a.push(at.clone());
        let mut path_b = vec![world];
        path_b.extend(walk_to_world(&joint_parents, &parent));
        if !is_identity_pose(&pose) {
            path_b.push(pose_link(&pose));
        }
        let lc = make_loop_closure_record(next_id, at.clone(), path_a, path_b);
        loop_closures.push(lc);
        true // skip joint_parents.insert below
    } else if cycle_introduced(&joint_parents, &at, &parent) {
        // Closed-chain cycle detection (v0.2): if walking from `parent`
        // upward in the pre-edge `joint_parents` reaches `at`, the new
        // edge would close a cycle. Record a loop-closure constraint;
        // do NOT add the closing edge to the spanning tree.
        //
        // Self-loops (at == parent) are subsumed here because
        // `cycle_introduced` returns true on the first iteration when
        // current == at.
        let world = make_world_sentinel();
        // path_a: `at`'s pre-edge ancestor chain.
        let mut path_a = vec![world.clone()];
        path_a.extend(walk_to_world(&joint_parents, &at));
        // path_b: pre-edge ancestor walk from `parent` top-down, with
        // `at` appended as the closing node (appears twice when at is
        // already an ancestor — the canonical "cycle visible" shape).
        let mut path_b = vec![world];
        path_b.extend(walk_to_world(&joint_parents, &parent));
        path_b.push(at.clone());
        let lc = make_loop_closure_record(next_id, at.clone(), path_a, path_b);
        loop_closures.push(lc);
        true // skip joint_parents.insert below
    } else {
        false
    };

    // Build and append the new body record. Always done even for closing
    // edges — the body's `parent` field preserves user intent; the
    // spanning-tree FK reads from `joint_parents`, not `body.parent`.
    bodies.push(make_body_record(
        next_id,
        solid,
        at.clone(),
        parent.clone(),
        pose,
    ));

    // Record (at → parent) in joint_parents only for open-chain edges.
    // Closing edges are recorded in `loop_closures` above; inserting
    // them into joint_parents would break the spanning-tree acyclicity
    // invariant or silently overwrite the first-recorded edge.
    if !skip_jp_insert {
        joint_parents.insert(at, parent);
    }

    // Build the new Mechanism Map. Preserve the input map's other
    // fields verbatim.
    let mut new_map = mech_map.clone();
    new_map.insert(Value::String("bodies".to_string()), Value::List(bodies));
    new_map.insert(
        Value::String("joint_parents".to_string()),
        Value::Map(joint_parents),
    );
    new_map.insert(
        Value::String("loop_closures".to_string()),
        Value::List(loop_closures),
    );
    new_map.insert(
        Value::String("next_id".to_string()),
        Value::Int(next_id + 1),
    );
    Value::Map(new_map)
}

#[cfg(test)]
mod tests;
