//! The scenarios of docs/prds/geometry-on-the-core.md section 10 that leaf
//! γ (#12296) builds, each a `#[test] fn scenario_geo_<id>` over its source
//! on the runner's one host ([`crate::solving::host_and_kinds`]), as the
//! corpus entries for the same scenarios run. G1 is the instance plan's G1
//! unchanged (`host_scenarios.rs::scenario_g1`), run with the geometry
//! member row emptied in its own setup.

use reify_eval_instances::{AnswerFailure, HostAnswer, InstanceFailure, KernelKind, Settings};
use reify_ir::{GeometryDescription, Value};

use crate::debug_mode::assert_quiet;
use crate::scenario_builders::{compiled, failed, in_entry, path};
use crate::solving::host_and_kinds;

/// What a node of the kernel slot names no kind for answers.
fn no_kernel_kind(kernel: KernelKind) -> HostAnswer {
    failed(AnswerFailure::Instance(InstanceFailure::NoKernelKind {
        kernel,
    }))
}

/// Scenario G8: a program with geometry and no kernel kind. On the
/// runner's host, whose kernel slot γ leaves empty, a geometry member
/// answers its description, printed as the call it describes; its `brep`
/// answers `no-kind-supplied` naming `brep`, and a geometry call over it,
/// `volume(body)`, `no-kind-supplied` naming the call.
#[test]
fn scenario_geo_g8() {
    const SOURCE: &str = "structure def Block { param w : Length = 10mm  \
                          let body = box(w, w, w)  let vol = volume(body) }\n";
    let (mut host, kinds) = host_and_kinds();
    let loaded = host.load(
        &compiled(SOURCE),
        &kinds,
        &[in_entry("Block")],
        &Settings::default(),
    );
    let mut answer = |at: &str| {
        host.answer(&loaded, &path(at))
            .unwrap_or_else(|error| panic!("`{at}` can be asked: {error}"))
    };
    let HostAnswer::Value(w) = answer("Block.w") else {
        panic!("`Block.w` answers a value");
    };
    let body = answer("Block.body");
    let HostAnswer::Value(Value::Geometry(description)) = &body else {
        panic!("`Block.body` answers its description: {body:?}");
    };
    assert_eq!(description.to_string(), format!("box({w}, {w}, {w})"));
    assert_eq!(answer("Block.body/brep"), no_kernel_kind(KernelKind::Brep));
    assert_eq!(
        answer("Block.vol"),
        no_kernel_kind(KernelKind::Call("volume".to_string()))
    );
    assert_quiet(&mut host);
}

/// The answers at `paths` of `source` with a root at `root`, on the
/// runner's one host, asked in order.
fn answers(source: &str, root: &str, paths: &[&str]) -> Vec<HostAnswer> {
    let (mut host, kinds) = host_and_kinds();
    let loaded = host.load(
        &compiled(source),
        &kinds,
        &[in_entry(root)],
        &Settings::default(),
    );
    let answered = paths
        .iter()
        .map(|at| {
            host.answer(&loaded, &path(at))
                .unwrap_or_else(|error| panic!("`{at}` can be asked: {error}"))
        })
        .collect();
    assert_quiet(&mut host);
    answered
}

/// The description `answer` holds.
fn description(at: &str, answer: &HostAnswer) -> GeometryDescription {
    match answer {
        HostAnswer::Value(Value::Geometry(description)) => description.clone(),
        other => panic!("`{at}` answers a description, not {other:?}"),
    }
}

/// Scenario G2: a placed read. `self.b.body` reads `b`'s body placed by
/// `b`'s `at`, printed as the placement over the box; `self.a.body`, `a`
/// written with no `at`, reads `a`'s body unchanged (Q5). Asked in either
/// order, the answers are the same.
#[test]
fn scenario_geo_g2() {
    const SOURCE: &str = "structure def Peg { param w : Length = 10mm  pub let body = box(w, w, w) }\n\
                          structure def Pair { sub a : Peg  \
                          sub b : Peg at transform3(orient_identity(), vec3(50mm, 0mm, 0mm))  \
                          let ua = self.a.body  let ub = self.b.body }\n";
    let paths = ["Pair.ub", "Pair/at[b]", "Pair.b.body", "Pair.ua", "Pair.a.body"];
    let reads_first = answers(SOURCE, "Pair", &paths);
    let mut members_first = answers(
        SOURCE,
        "Pair",
        &["Pair.a.body", "Pair.ua", "Pair.b.body", "Pair/at[b]", "Pair.ub"],
    );
    members_first.reverse();
    assert_eq!(reads_first, members_first, "asked in either order");

    let HostAnswer::Value(at_b) = &reads_first[1] else {
        panic!("`Pair/at[b]` answers a value: {:?}", reads_first[1]);
    };
    let b_body = description("Pair.b.body", &reads_first[2]);
    let ub = description("Pair.ub", &reads_first[0]);
    let expected = GeometryDescription::placed(at_b.clone(), b_body.clone())
        .expect("a transform places a shape");
    assert_eq!(ub, expected, "`Pair.ub` is `b`'s body placed by `b`'s `at`");
    assert_eq!(ub.to_string(), format!("placed({at_b}, {b_body})"));
    assert_eq!(reads_first[3], reads_first[4], "`Pair.ua` is `Pair.a.body`");
}

/// Scenario G3: a made value and a structure value carry geometry. `Shop`
/// makes a `Tool` given `r`, so `tool.body` is the made `Tool`'s body in
/// its own frame, `box(3 mm, 3 mm, 3 mm)`, unplaced; `self.s`, the placed
/// sub read as a value, holds the field `body`, `Shop.s.body`'s description
/// in the sub's own frame, unplaced by its `at`. The sub's as-value is
/// built, the value `self.s` reads. Asked in either order, the answers are
/// the same.
#[test]
fn scenario_geo_g3() {
    const SOURCE: &str = "structure def Tool { param r : Length = 2mm  \
                          param body : Solid = box(r, r, r) }\n\
                          structure def Shop { \
                          sub s : Tool at transform3(orient_identity(), vec3(5mm, 0mm, 0mm))  \
                          let tool = Tool(r: 3mm)  let d = tool.body  let e = self.s }\n";
    let paths = [
        "Shop.d",
        "Shop.e",
        "Shop.s/as-value",
        "Shop.s.body",
        "Shop.tool",
    ];
    let values_first = answers(SOURCE, "Shop", &paths);
    let mut members_first = answers(
        SOURCE,
        "Shop",
        &[
            "Shop.tool",
            "Shop.s.body",
            "Shop.s/as-value",
            "Shop.e",
            "Shop.d",
        ],
    );
    members_first.reverse();
    assert_eq!(values_first, members_first, "asked in either order");

    let d = description("Shop.d", &values_first[0]);
    assert_eq!(d.to_string(), "box(0.003 m, 0.003 m, 0.003 m)");
    let s_body = description("Shop.s.body", &values_first[3]);
    assert_eq!(s_body.to_string(), "box(0.002 m, 0.002 m, 0.002 m)");

    let HostAnswer::Value(Value::StructureInstance(e)) = &values_first[1] else {
        panic!("`Shop.e` answers a structure value: {:?}", values_first[1]);
    };
    assert_eq!(
        e.fields.get("body"),
        Some(&Value::Geometry(s_body)),
        "`Shop.e` holds `Shop.s.body`, unplaced"
    );
    assert_eq!(
        values_first[2], values_first[1],
        "`Shop.s/as-value` is built, the value `self.s` reads"
    );
    let HostAnswer::Value(Value::StructureInstance(tool)) = &values_first[4] else {
        panic!(
            "`Shop.tool` answers a structure value: {:?}",
            values_first[4]
        );
    };
    assert_eq!(
        tool.fields.get("body"),
        Some(&Value::Geometry(d)),
        "the made value holds the body `tool.body` reads"
    );
}

/// The answer of a tolerance class of `metres` SI metres.
fn class(metres: f64) -> HostAnswer {
    HostAnswer::Value(Value::length(metres))
}

/// The answers at `paths` of `source` with a root at each of `roots`, on
/// the runner's one host, asked in order.
fn answers_with_roots(source: &str, roots: &[&str], paths: &[&str]) -> Vec<HostAnswer> {
    let (mut host, kinds) = host_and_kinds();
    let roots: Vec<_> = roots.iter().map(|root| in_entry(root)).collect();
    let loaded = host.load(&compiled(source), &kinds, &roots, &Settings::default());
    let answered = paths
        .iter()
        .map(|at| {
            host.answer(&loaded, &path(at))
                .unwrap_or_else(|error| panic!("`{at}` can be asked: {error}"))
        })
        .collect();
    assert_quiet(&mut host);
    answered
}

/// Scenario G4: the class flows down (Q6). A root takes its module's
/// `#precision`, 0.05 mm, and so does a sub with none of its own; `Fine`
/// writes its own 0.5 mm, which its instance and every instance below it
/// take; the instance `Fine`'s cell `made` makes takes its maker's 0.5 mm.
/// A root of a module with no `#precision` takes the default 0.1 mm.
/// Asked in either order, the answers are the same.
#[test]
fn scenario_geo_g4() {
    const SOURCE: &str = "#precision(0.05mm)\n\
                          structure def Fine { #precision(0.5mm)  sub leaf : Leaf  \
                          let made = Leaf() }\n\
                          structure def Leaf { let body = box(1mm, 1mm, 1mm) }\n\
                          structure def Top { sub f : Fine  sub l : Leaf }\n";
    let paths = [
        "Top/tolerance",
        "Top.l/tolerance",
        "Top.f/tolerance",
        "Top.f.leaf/tolerance",
        "Top.f.made/made[0]/tolerance",
        "Leaf/tolerance",
    ];
    let in_order = answers_with_roots(SOURCE, &["Top", "Leaf"], &paths);
    let mut reversed = paths;
    reversed.reverse();
    let mut backwards = answers_with_roots(SOURCE, &["Top", "Leaf"], &reversed);
    backwards.reverse();
    assert_eq!(in_order, backwards, "asked in either order");
    let (module, fine) = (class(5e-5), class(5e-4));
    assert_eq!(
        in_order,
        [
            module.clone(),
            module.clone(),
            fine.clone(),
            fine.clone(),
            fine,
            module
        ]
    );

    let default = answers_with_roots(
        "structure def Leaf { let body = box(1mm, 1mm, 1mm) }\n\
         structure def Top { sub l : Leaf }\n",
        &["Top"],
        &["Top/tolerance", "Top.l/tolerance"],
    );
    assert_eq!(default, [class(1e-4), class(1e-4)]);
}
