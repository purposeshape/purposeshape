// TEMPORARY (task 7383 amendment measurement) — never committed.
use reify_ir::{GeometryOp, Value};
use reify_kernel_occt::OcctKernel;
use std::time::Instant;

#[test]
#[ignore]
fn abutting_fuse_all_bench() {
    let n: usize = std::env::var("BENCH_N").ok().and_then(|s| s.parse().ok()).unwrap_or(1000);
    let reps: usize = std::env::var("BENCH_REPS").ok().and_then(|s| s.parse().ok()).unwrap_or(1);
    let arm = std::env::var("BENCH_ARM").unwrap_or_default();
    for rep in 0..reps {
        let mut kernel = OcctKernel::new();
        let unit = kernel
            .execute(&GeometryOp::Box {
                size_x: Value::Real(1.0),
                size_y: Value::Real(1.0),
                size_z: Value::Real(1.0),
            })
            .unwrap()
            .id;
        let handles: Vec<_> = (0..n)
            .map(|i| {
                kernel
                    .execute(&GeometryOp::Translate { target: unit, dx: i as f64, dy: 0.0, dz: 0.0 })
                    .unwrap()
                    .id
            })
            .collect();
        let t = Instant::now();
        let fused = kernel.fuse_all(&handles).unwrap().id;
        let el = t.elapsed().as_secs_f64();
        let faces = kernel.extract_faces(fused).unwrap().len();
        eprintln!("BENCH arm={arm} abutting N={n} rep={rep} {el:.3}s faces={faces}");
    }
}
