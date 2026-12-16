//! The toy kind `slow` (PRD 5.4): a long computation that converges on
//! the i64 bound at "n", reporting its progress at each iteration and
//! publishing its estimate as a partial result, and does its last step in
//! a section on the toy kernel. While the kernel's
//! switch of transient faults is armed, that step fails outside the
//! inputs instead (contract 9: "a section that ran out of memory").

use reify_eval_core::{
    Binding, Builder, Cx, Declaration, Hash128, Kind, KindId, Outcome, OutsideFailure, Produced,
    Section,
};

use crate::toy::{self, Contented, ToyKernel};

/// What slow's last step fails with on a transient fault.
pub const SPENT: OutsideFailure = OutsideFailure::OutOfMemory { resource: "toy" };

/// How many iterations slow works through before its last step.
pub const ITERATIONS: i64 = 5;

/// Reads the i64 at "n": absent is its answer, and a failure makes it
/// blocked by the ref. Then works through `ITERATIONS` iterations, the
/// i-th reporting `(i, residual(n, i))` as its progress; emits its
/// estimate, `estimate(n)`, as a partial result; and does its last step on
/// the toy kernel, which gives n, or fails outside the inputs with `SPENT`
/// on a transient fault.
pub struct Slow;

impl Kind for Slow {
    type Out = i64;
    const ID: KindId = KindId("toy.slow");
    const VERSION: u32 = 1;

    async fn run(cx: &Cx) -> Produced<i64> {
        let n = match toy::read_int(cx, "n").await {
            Ok(Some(n)) => n,
            other => return toy::produced_int(other),
        };
        for iteration in 1..=ITERATIONS {
            cx.progress((iteration, residual(n, iteration)));
        }
        cx.emit(estimate(n));
        let last = cx
            .exclusive(move |kernel: &mut ToyKernel, section| last_step(kernel, section, n))
            .await;
        match last {
            Ok(n) => Produced::Deterministic(Outcome::of(n)),
            Err(failure) => Produced::Outside(failure),
        }
    }

    fn content(out: &i64) -> Option<Hash128> {
        Some(out.content())
    }

    fn size(_out: &Self::Out) -> u64 {
        1
    }
}

/// How far slow's estimate of `n` is from it after `iteration`
/// iterations: n / (iteration + 1).
pub fn residual(n: i64, iteration: i64) -> i64 {
    n / (iteration + 1)
}

/// Slow's estimate of `n` after its iterations, which it publishes as a
/// partial result: n less its last residual.
pub fn estimate(n: i64) -> i64 {
    n - residual(n, ITERATIONS)
}

/// Slow's last step towards `n`, held at the kernel's gate where it has
/// one: n, or `SPENT` on a transient fault.
fn last_step(
    kernel: &mut ToyKernel,
    section: &Section<ToyKernel>,
    n: i64,
) -> Result<i64, OutsideFailure> {
    kernel.pass_gate();
    kernel.cancelled(section);
    if kernel.transient_fault() {
        Err(SPENT)
    } else {
        Ok(n)
    }
}

/// A slow node converging on what `n` names.
pub fn slow(n: Binding) -> Declaration {
    Declaration::new(Slow::ID).bind("n", n)
}

/// `builder` with the slow kind.
pub fn with_slow(builder: Builder) -> Builder {
    builder
        .kind::<Slow>()
        .expect("the slow kind's id is its own")
}
