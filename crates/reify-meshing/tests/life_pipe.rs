//! W1: no worker outlives reify, by any exit route (PRD §6 invariant 3).
//!
//! Its own test binary, holding only this test and its helper, because the
//! test makes this process a child subreaper and reaps with `waitpid(-1)`,
//! which would steal any other test's children. Needs the worker binary
//! `REIFY_MESH_WORKER` names (see `common::worker_program`).

mod common;

use std::io::{Read, Write};
use std::process::{Command, Stdio};
use std::sync::mpsc;
use std::time::Duration;

use reify_meshing::client::WORKER_ENV;
use reify_meshing::protocol::LIFE_PIPE_EXIT_CODE;
use reify_meshing::{Fault, WorkerProcess};

/// Set in the helper's environment only.
const HELPER_ENV: &str = "REIFY_LIFE_PIPE_HELPER";
/// The helper's own exit code: it reached `std::process::exit`.
const HELPER_EXIT_CODE: i32 = 23;
/// The helper prints this, then the workers' pids, just before it exits.
const HELPER_MARKER: &str = "life-pipe helper: exiting with workers";

/// No-op unless re-exec'd by the test below. Starts two workers, sends one a
/// request that hangs it, and exits the process without dropping either.
#[test]
fn life_pipe_helper() {
    if std::env::var_os(HELPER_ENV).is_none() {
        return;
    }
    let program = common::worker_program();
    let mut hung = WorkerProcess::spawn(&program).expect("the hung worker starts");
    let idle = WorkerProcess::spawn(&program).expect("the idle worker starts");
    let pids = format!("{} {}", hung.id(), idle.id());

    let (asked, sent) = mpsc::channel();
    std::thread::spawn(move || {
        let mut request = common::box_request(0.0625);
        request.fault = Some(Fault::Hang);
        // Asked first before the request is sent, then again at every wake
        // while its reply is awaited: the second ask comes only once the
        // request is written.
        let cancelled = || {
            let _ = asked.send(());
            false
        };
        let _ = hung.mesh(&request, Duration::from_secs(24 * 3600), &cancelled);
    });
    sent.recv().expect("the hang request was about to be sent");
    sent.recv().expect("the hang request was written");

    println!("{HELPER_MARKER} {pids}");
    std::io::stdout().flush().expect("flush the marker");
    // Ends the process with `idle` and the thread's `hung` never dropped:
    // no destructor closes either life pipe.
    std::process::exit(HELPER_EXIT_CODE);
}

/// The status `waitpid` reported, as an exit code, or a description.
fn exit_code(status: libc::c_int) -> Result<i32, String> {
    if libc::WIFEXITED(status) {
        Ok(libc::WEXITSTATUS(status))
    } else if libc::WIFSIGNALED(status) {
        Err(format!("killed by signal {}", libc::WTERMSIG(status)))
    } else {
        Err(format!("wait status {status:#x}"))
    }
}

#[test]
fn a_mesh_worker_ends_when_reify_exits_without_running_destructors() {
    let program = common::worker_program();
    // SAFETY: prctl with PR_SET_CHILD_SUBREAPER changes only this process's
    // reaping role: orphaned descendants are reparented to it.
    let subreaper = unsafe { libc::prctl(libc::PR_SET_CHILD_SUBREAPER, 1, 0, 0, 0) };
    assert_eq!(
        subreaper,
        0,
        "become a subreaper: {}",
        std::io::Error::last_os_error()
    );

    let mut helper = Command::new(std::env::current_exe().expect("this test binary"))
        .args(["--exact", "life_pipe_helper", "--nocapture"])
        .env(HELPER_ENV, "1")
        .env(WORKER_ENV, &program)
        .stdout(Stdio::piped())
        // The workers inherit the helper's stderr, so it must not be a pipe
        // this test reads to its end.
        .stderr(Stdio::inherit())
        .spawn()
        .expect("re-exec this test binary as the helper");
    let mut output = String::new();
    helper
        .stdout
        .take()
        .expect("stdout was piped")
        .read_to_string(&mut output)
        .expect("read the helper's output");

    let workers: Vec<libc::pid_t> = output
        .lines()
        .find_map(|line| line.strip_prefix(HELPER_MARKER))
        .unwrap_or_else(|| panic!("the helper never reached its exit:\n{output}"))
        .split_whitespace()
        .map(|pid| pid.parse().expect("a worker pid"))
        .collect();
    assert_eq!(workers.len(), 2, "the helper started two workers: {output}");

    // The helper first, then each worker once it is orphaned to this
    // subreaper; a worker's status is asserted as it is reaped.
    let helper_status = helper.wait().expect("reap the helper");
    assert_eq!(
        helper_status.code(),
        Some(HELPER_EXIT_CODE),
        "the helper did not end through std::process::exit ({helper_status}):\n{output}"
    );
    let mut reaped = Vec::new();
    loop {
        let mut status = 0;
        // SAFETY: `status` is a valid out-parameter for waitpid.
        let pid = unsafe { libc::waitpid(-1, &mut status, 0) };
        if pid == -1 {
            let error = std::io::Error::last_os_error();
            match error.raw_os_error() {
                Some(libc::ECHILD) => break,
                Some(libc::EINTR) => continue,
                _ => panic!("waitpid failed: {error}"),
            }
        }
        assert!(
            workers.contains(&pid),
            "reaped {pid}, which is not one of the helper's workers {workers:?}"
        );
        assert_eq!(
            exit_code(status),
            Ok(LIFE_PIPE_EXIT_CODE),
            "worker {pid} did not end on its life pipe"
        );
        reaped.push(pid);
    }

    reaped.sort_unstable();
    let mut expected = workers;
    expected.sort_unstable();
    assert_eq!(reaped, expected, "every worker was reaped");
}
