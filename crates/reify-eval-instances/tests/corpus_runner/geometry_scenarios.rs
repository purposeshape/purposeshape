//! The scenarios of docs/prds/geometry-on-the-core.md section 10 that leaf
//! γ (#12296) builds, each a `#[test] fn scenario_geo_<id>` over its source
//! on the runner's one host ([`crate::solving::host_and_kinds`]), as the
//! corpus entries for the same scenarios run. G1 is the instance plan's G1
//! unchanged (`host_scenarios.rs::scenario_g1`), run with the geometry
//! member row emptied in its own setup.

use reify_eval_instances::{AnswerFailure, HostAnswer, InstanceFailure, KernelKind, Settings};
use reify_ir::Value;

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
