//! The client against a real worker process: spawn, handshake, requests,
//! losses and the pool. Every test but the spawn failure needs the worker
//! binary named by `REIFY_MESH_WORKER`, built with `fault-injection` (the
//! verify gate builds and names it; see `common::worker_program`).

mod common;

use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering::SeqCst};
use std::sync::mpsc;
use std::time::Duration;

use reify_meshing::protocol::ProbeReport;
use reify_meshing::wire::MeshReportWire;
use reify_meshing::{
    CancelPoint, Fault, MeshError, MeshReport, StartError, WorkerLoss, WorkerMeshService,
    WorkerProcess,
};

#[test]
fn a_program_that_does_not_exist_cannot_start() {
    let dir = tempfile::tempdir().expect("a temporary directory");
    let program = dir.path().join("no-such-worker");

    let started =
        WorkerMeshService::start(common::config(program.clone(), 1, Duration::from_secs(60)));
    match started.err() {
        Some(StartError::Spawn { program: named, .. }) => assert_eq!(named, program),
        other => panic!(
            "expected a spawn failure naming {}, got {other:?}",
            program.display()
        ),
    }

    match WorkerProcess::spawn(&program).err() {
        Some(StartError::Spawn { program: named, .. }) => assert_eq!(named, program),
        other => panic!(
            "expected a spawn failure naming {}, got {other:?}",
            program.display()
        ),
    }
}

/// A deadline no coarse box request comes near; the tests that need a loss
/// set their own.
const GENEROUS: Duration = Duration::from_secs(300);

/// A coarse element size for the 0.5 × 0.25 × 0.125 test box.
const COARSE_H: f64 = 0.0625;

fn never() -> bool {
    false
}

/// A worker of the binary `REIFY_MESH_WORKER` names, which must be built
/// with `fault-injection`.
fn fault_injection_worker() -> WorkerProcess {
    let program = common::worker_program();
    let worker = WorkerProcess::spawn(&program).unwrap_or_else(|error| {
        panic!("the worker at {} did not start: {error}", program.display())
    });
    assert!(
        worker.fault_injection(),
        "the worker at REIFY_MESH_WORKER ({}) was built without fault-injection; the gate's \
         prebuild enables it",
        program.display()
    );
    worker
}

/// A report's wire bytes: two reports are bit-equal when these are.
fn encoded(report: MeshReport) -> Vec<u8> {
    bincode::serialize(&MeshReportWire::try_from(report).expect("no boundary attribution"))
        .expect("a report encodes")
}

fn probe(worker: &mut WorkerProcess) -> ProbeReport {
    worker
        .probe(GENEROUS)
        .unwrap_or_else(|error| panic!("the probe failed: {error:?}"))
}

#[test]
fn the_handshake_reports_the_protocol_and_the_gmsh_version() {
    // Spawning succeeds only when the worker answered Ready in this
    // client's PROTOCOL_VERSION.
    let worker = fault_injection_worker();
    assert!(!worker.gmsh_version().is_empty());
    assert!(worker.id() > 0);
}

#[test]
fn a_worker_answers_the_same_request_identically_twice() {
    let mut worker = fault_injection_worker();
    let request = common::box_request(COARSE_H);
    let first = worker
        .mesh(&request, GENEROUS, &never)
        .expect("the box meshes");
    assert!(first.estimated_tets > 0);
    assert!(
        first
            .volume
            .tet_indices()
            .is_some_and(|indices| !indices.is_empty())
    );
    let second = worker
        .mesh(&request, GENEROUS, &never)
        .expect("the box meshes again");
    assert!(
        encoded(first) == encoded(second),
        "one worker answered the same request differently"
    );
}

#[test]
fn a_probe_after_each_request_finds_the_options_and_model_as_before() {
    let mut worker = fault_injection_worker();
    let before = probe(&mut worker);
    assert!(
        !before.options.is_empty(),
        "the probe reads the options a request writes"
    );
    assert_eq!(
        before.entities_by_dim, [0; 4],
        "the model is empty between requests"
    );
    assert_eq!(before.nodes, 0, "the model holds no nodes between requests");

    worker
        .mesh(&common::box_request(COARSE_H), GENEROUS, &never)
        .expect("the box meshes");
    assert_eq!(probe(&mut worker), before, "after a meshed request");

    let mut over_budget = common::box_request(COARSE_H);
    over_budget.budget = 1;
    assert!(matches!(
        worker.mesh(&over_budget, GENEROUS, &never),
        Err(MeshError::BudgetExceeded { .. })
    ));
    assert_eq!(probe(&mut worker), before, "after a refused request");
}

#[test]
fn an_injected_geometry_fault_answers_geometry() {
    let mut worker = fault_injection_worker();
    let before = probe(&mut worker);
    let mut faulty = common::box_request(COARSE_H);
    faulty.fault = Some(Fault::Geometry);
    match worker.mesh(&faulty, GENEROUS, &never) {
        Err(MeshError::Geometry { .. }) => {}
        other => panic!("expected a Geometry refusal, got {other:?}"),
    }
    worker
        .mesh(&common::box_request(COARSE_H), GENEROUS, &never)
        .expect("the same worker meshes the fault-free request");
    assert_eq!(probe(&mut worker), before);
}

#[test]
fn a_body_over_the_budget_answers_budget_exceeded_through_the_worker() {
    let mut worker = fault_injection_worker();
    let mut request = common::box_request(COARSE_H);
    request.budget = 1;
    match worker.mesh(&request, GENEROUS, &never) {
        Err(MeshError::BudgetExceeded {
            budget: 1,
            estimated,
        }) => assert!(estimated > 1),
        other => panic!("expected BudgetExceeded over a budget of 1, got {other:?}"),
    }
}

/// Whether a process `pid` exists (reaped processes do not).
fn exists(pid: u32) -> bool {
    let pid = libc::pid_t::try_from(pid).expect("a pid fits pid_t");
    // SAFETY: signal 0 checks for the process without signalling it.
    if unsafe { libc::kill(pid, 0) } == 0 {
        return true;
    }
    let error = std::io::Error::last_os_error();
    assert_eq!(
        error.raw_os_error(),
        Some(libc::ESRCH),
        "kill({pid}, 0): {error}"
    );
    false
}

#[test]
fn dropping_a_worker_ends_and_reaps_it() {
    let worker = fault_injection_worker();
    let pid = worker.id();
    assert!(exists(pid));
    drop(worker);
    assert!(!exists(pid), "the dropped worker {pid} was not reaped");
}

/// A service of up to `workers` of the binary `REIFY_MESH_WORKER` names,
/// each request bounded by `deadline`.
fn service(workers: usize, deadline: Duration) -> WorkerMeshService {
    let program = common::worker_program();
    let service = WorkerMeshService::start(common::config(program.clone(), workers, deadline))
        .unwrap_or_else(|error| {
            panic!(
                "the service at {} did not start: {error}",
                program.display()
            )
        });
    assert!(
        service.fault_injection(),
        "the worker at REIFY_MESH_WORKER ({}) was built without fault-injection; the gate's \
         prebuild enables it",
        program.display()
    );
    service
}

fn with_fault(fault: Fault) -> reify_meshing::MeshRequest {
    let mut request = common::box_request(COARSE_H);
    request.fault = Some(fault);
    request
}

fn always() -> bool {
    true
}

/// A `cancelled` that answers true from its `n`th ask on.
fn cancelled_from_ask(n: usize) -> impl Fn() -> bool {
    let asks = AtomicUsize::new(0);
    move || asks.fetch_add(1, SeqCst) + 1 >= n
}

/// A service deadline a fault-free coarse box meets with a wide margin,
/// short enough that a hung request does not hold a test for long.
const SERVICE_DEADLINE: Duration = Duration::from_secs(5);

#[test]
fn an_injected_segv_is_a_lost_worker_and_asking_again_meshes_on_a_fresh_worker() {
    let service = service(1, GENEROUS);
    match service.mesh(&with_fault(Fault::Segv), &never) {
        Err(MeshError::WorkerLost {
            why: WorkerLoss::Signalled { signal },
        }) => assert_eq!(signal, libc::SIGSEGV),
        other => panic!("expected a worker lost to SIGSEGV, got {other:?}"),
    }
    service
        .mesh(&common::box_request(COARSE_H), &never)
        .expect("asking again meshes on a fresh worker");
}

#[test]
fn an_injected_hang_past_the_deadline_is_a_lost_worker_and_the_worker_is_ended() {
    let mut worker = fault_injection_worker();
    let pid = worker.id();
    let deadline = Duration::from_millis(250);
    match worker.mesh(&with_fault(Fault::Hang), deadline, &never) {
        Err(MeshError::WorkerLost {
            why: WorkerLoss::Deadline { after },
        }) => assert_eq!(after, deadline),
        other => panic!("expected a deadline loss, got {other:?}"),
    }
    assert!(
        !exists(pid),
        "the hung worker {pid} was not killed and reaped"
    );

    let service = service(1, SERVICE_DEADLINE);
    match service.mesh(&with_fault(Fault::Hang), &never) {
        Err(MeshError::WorkerLost {
            why: WorkerLoss::Deadline { after },
        }) => assert_eq!(after, SERVICE_DEADLINE),
        other => panic!("expected a deadline loss, got {other:?}"),
    }
    service
        .mesh(&common::box_request(COARSE_H), &never)
        .expect("the next request meshes on a fresh worker");
}

#[test]
fn a_request_cancelled_in_flight_ends_its_worker() {
    let mut worker = fault_injection_worker();
    let pid = worker.id();
    // The first ask comes before the request is sent, every later one while
    // its reply is awaited.
    match worker.mesh(&with_fault(Fault::Hang), GENEROUS, &cancelled_from_ask(2)) {
        Err(MeshError::WorkerLost {
            why: WorkerLoss::Cancelled,
        }) => {}
        other => panic!("expected a cancelled loss, got {other:?}"),
    }
    assert!(
        !exists(pid),
        "the cancelled worker {pid} was not killed and reaped"
    );
}

#[test]
fn a_request_cancelled_before_it_is_sent_leaves_its_worker_serving() {
    let mut worker = fault_injection_worker();
    let pid = worker.id();
    match worker.mesh(&with_fault(Fault::Hang), GENEROUS, &always) {
        Err(MeshError::Cancelled {
            at: CancelPoint::BeforeSend,
        }) => {}
        other => panic!("expected a cancel before sending, got {other:?}"),
    }
    assert!(
        exists(pid),
        "the worker {pid} was ended for a request it was never sent"
    );
    worker
        .mesh(&common::box_request(COARSE_H), GENEROUS, &never)
        .expect("the same worker meshes the next request");

    let service = service(1, GENEROUS);
    match service.mesh(&with_fault(Fault::Hang), &always) {
        Err(MeshError::Cancelled {
            at: CancelPoint::BeforeLease,
        }) => {}
        other => panic!("expected a cancel before taking a worker, got {other:?}"),
    }
    service
        .mesh(&common::box_request(COARSE_H), &never)
        .expect("the service answers the next request");
}

#[test]
fn a_request_cancelled_while_it_waits_for_a_worker_answers_without_one() {
    let service = service(1, SERVICE_DEADLINE);
    let b_answered = AtomicBool::new(false);
    let (asked, a_asks) = mpsc::channel::<()>();
    let (a, b) = std::thread::scope(|scope| {
        let a = scope.spawn(|| {
            let cancelled = || {
                let _ = asked.send(());
                b_answered.load(SeqCst)
            };
            service.mesh(&with_fault(Fault::Hang), &cancelled)
        });
        let b = scope.spawn({
            let (service, b_answered) = (&service, &b_answered);
            // B owns the receiver: a Receiver is not Sync.
            move || {
                // A's first ask comes before it takes the only worker, its
                // second once it holds it (before the send), its third while
                // its reply is awaited. The third is made only after the
                // second has read `b_answered` as false, so A cannot answer
                // `Cancelled { at: BeforeSend }` whatever the scheduling.
                for _ in 0..3 {
                    a_asks.recv().expect("A asks whether it was cancelled");
                }
                // B's first ask comes before it looks for a worker; from its
                // second on it waits behind A.
                let answer = service.mesh(&common::box_request(COARSE_H), &cancelled_from_ask(2));
                b_answered.store(true, SeqCst);
                answer
            }
        });
        (
            a.join().expect("A does not panic"),
            b.join().expect("B does not panic"),
        )
    });

    match b {
        Err(MeshError::Cancelled {
            at: CancelPoint::AwaitingWorker,
        }) => {}
        other => panic!("expected B to answer cancelled while it waited, got {other:?}"),
    }
    // A is cancelled once B has answered, so a cancelled A shows that B
    // answered while A still held the only worker.
    match a {
        Err(MeshError::WorkerLost {
            why: WorkerLoss::Cancelled,
        }) => {}
        Err(MeshError::WorkerLost {
            why: WorkerLoss::Deadline { .. },
        }) => panic!(
            "B answered only once A's worker was lost to its deadline: a request cancelled while \
             it waited for a worker went on waiting"
        ),
        other => panic!("expected A to be cancelled once B answered, got {other:?}"),
    }
    service
        .mesh(&common::box_request(COARSE_H), &never)
        .expect("the service answers the next request");
}

#[test]
fn concurrent_requests_on_two_workers_each_answer_as_alone() {
    let service = service(2, GENEROUS);
    let request = common::box_request(COARSE_H);
    let alone = encoded(service.mesh(&request, &never).expect("the box meshes"));
    let answers: Vec<Vec<u8>> = std::thread::scope(|scope| {
        let asks: Vec<_> = (0..2)
            .map(|_| scope.spawn(|| service.mesh(&request, &never)))
            .collect();
        asks.into_iter()
            .map(|ask| encoded(ask.join().expect("no panic").expect("the box meshes")))
            .collect()
    });
    for answer in answers {
        assert!(
            answer == alone,
            "a concurrent answer differs from the lone one"
        );
    }
}

#[test]
fn a_second_request_waits_while_the_only_worker_is_busy() {
    let service = service(1, SERVICE_DEADLINE);
    let request = common::box_request(COARSE_H);
    let alone = encoded(service.mesh(&request, &never).expect("the box meshes"));

    let b_done = AtomicBool::new(false);
    let (asked, a_asks) = mpsc::channel::<()>();
    let (a, b) = std::thread::scope(|scope| {
        let a = scope.spawn(|| {
            let cancelled = || {
                let _ = asked.send(());
                b_done.load(SeqCst)
            };
            service.mesh(&with_fault(Fault::Hang), &cancelled)
        });
        let b = scope.spawn({
            let (service, request, b_done) = (&service, &request, &b_done);
            // B owns the receiver: a Receiver is not Sync.
            move || {
                // A's first ask comes before it takes the worker, its second
                // once it holds it.
                for _ in 0..2 {
                    a_asks.recv().expect("A asks whether it was cancelled");
                }
                let answer = service.mesh(request, &never);
                b_done.store(true, SeqCst);
                answer
            }
        });
        (
            a.join().expect("A does not panic"),
            b.join().expect("B does not panic"),
        )
    });

    match a {
        Err(MeshError::WorkerLost {
            why: WorkerLoss::Deadline { after },
        }) => assert_eq!(after, SERVICE_DEADLINE),
        Err(MeshError::WorkerLost {
            why: WorkerLoss::Cancelled,
        }) => panic!(
            "B finished while A held the only worker, so B meshed on a second worker in a pool \
             of one"
        ),
        other => panic!("expected A to be lost to its deadline, got {other:?}"),
    }
    let b = b.expect("B meshes on a fresh worker once A's worker is lost");
    assert!(encoded(b) == alone, "B's answer differs from the lone one");
}

#[test]
fn three_concurrent_requests_on_one_worker_each_answer_as_alone() {
    use std::sync::Barrier;

    let service = service(1, GENEROUS);
    let request = common::box_request(COARSE_H);
    let alone = encoded(service.mesh(&request, &never).expect("the box meshes"));
    let start = Barrier::new(3);
    let answers: Vec<Vec<u8>> = std::thread::scope(|scope| {
        let asks: Vec<_> = (0..3)
            .map(|_| {
                scope.spawn(|| {
                    start.wait();
                    service.mesh(&request, &never)
                })
            })
            .collect();
        asks.into_iter()
            .map(|ask| encoded(ask.join().expect("no panic").expect("the box meshes")))
            .collect()
    });
    for answer in answers {
        assert!(
            answer == alone,
            "a concurrent answer differs from the lone one"
        );
    }
}

#[test]
fn a_worker_started_without_its_life_pipe_refuses_to_serve() {
    use std::os::unix::process::CommandExt;
    use std::process::{Command, Stdio};

    use reify_meshing::protocol::{LIFE_PIPE_FD, NO_LIFE_PIPE_EXIT_CODE};

    let program = common::worker_program();
    let mut command = Command::new(&program);
    command
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    // SAFETY: close is async-signal-safe. Descriptor 3 may be one this test
    // process inherited (a jobserver pipe); the worker must not see it.
    unsafe {
        command.pre_exec(|| {
            libc::close(LIFE_PIPE_FD);
            Ok(())
        });
    }
    let output = command.output().expect("run the worker");
    assert_eq!(output.status.code(), Some(NO_LIFE_PIPE_EXIT_CODE));
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(
        stderr.contains(&format!("descriptor {LIFE_PIPE_FD}")),
        "the refusal names the life pipe's descriptor: {stderr}"
    );
}
