//! The OCCT version this crate is stamped with, compiled against and bound to
//! at runtime agree (task #7440).
//!
//! The reify process loads OCCT twice: system 7.8 directly, and the deps
//! tree's 7.9 through libgmsh. These tests pin both halves of the guard:
//! - the stamp: `OCCT_KERNEL_VERSION` is the version the C++ wrapper was
//!   compiled against, and that version is the linked SONAME's at
//!   major.minor;
//! - the runtime binding: which libTKernel the wrapper's calls bind into,
//!   judged over injected maps and over this process's own, how a bad verdict
//!   is enforced (a panic, or a `StepReadError` on the fallible entry), and
//!   that the first OCCT use in a fresh process runs the check.

#[test]
fn kernel_version_stamp_is_the_version_the_wrapper_compiled_against() {
    assert_eq!(
        crate::OCCT_KERNEL_VERSION,
        crate::runtime_version::compiled_occt_version_from_wrapper(),
        "OCCT_KERNEL_VERSION must be the OCC_VERSION_COMPLETE the C++ wrapper \
         translation units were compiled with, not a literal"
    );
}

#[test]
fn kernel_version_stamp_matches_the_linked_soname_at_major_minor() {
    assert!(
        v(crate::OCCT_KERNEL_VERSION).same_abi(&v(crate::occt_soname())),
        "OCCT_KERNEL_VERSION {} must agree at major.minor with the SONAME \
         build.rs linked ({})",
        crate::OCCT_KERNEL_VERSION,
        crate::occt_soname()
    );
}

// ---------------------------------------------------------------------------
// Runtime binding: which libTKernel copy the wrapper's calls bind into.
//
// Driven through pure functions over an injected provider, a
// /proc/self/maps-format text plus a probe address, so every verdict is
// reachable without loading a second OCCT into the test process.
// ---------------------------------------------------------------------------

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

use crate::runtime_version::{
    BoundTkernel, OcctRuntimeVersionError, OcctVersion, describe_mapped_toolkits, enforce,
    mapped_occt_toolkits, verify_bound_tkernel,
};

const SYSTEM_TKERNEL: &str = "/usr/lib/x86_64-linux-gnu/libTKernel.so.7.8.1";
const SYSTEM_TKBO: &str = "/usr/lib/x86_64-linux-gnu/libTKBO.so.7.8.1";
const DEPS_TKERNEL: &str = "/opt/reify-deps/lib/libTKernel.so.7.9.3";
const DEPS_TKBO: &str = "/opt/reify-deps/lib/libTKBO.so.7.9.3";
const EXECUTABLE: &str = "/home/dev/reify/target/debug/reify";

/// An address inside the system 7.8.1 libTKernel's r-xp segment.
const IN_SYSTEM_TKERNEL: usize = 0x7f10_0009_0000;
/// An address inside the deps 7.9.3 libTKernel's r-xp segment.
const IN_DEPS_TKERNEL: usize = 0x7f20_0009_0000;
/// An address inside the executable's r-xp segment.
const IN_EXECUTABLE: usize = 0x55d4_c0c0_0000;
/// An address no mapping covers.
const UNMAPPED: usize = 0x7f50_0000_0000;

/// The dual-load process as /proc/self/maps shows it: both OCCT copies
/// (several segments per file), non-OCCT libraries, the executable, an
/// anonymous mapping and bracketed pseudo-mappings.
fn dual_load_maps() -> String {
    [
        "55d4c0a00000-55d4c0b00000 r--p 00000000 08:01 100                        /home/dev/reify/target/debug/reify",
        "55d4c0b00000-55d4c0f00000 r-xp 00100000 08:01 100                        /home/dev/reify/target/debug/reify",
        "55d4c1000000-55d4c1200000 rw-p 00000000 00:00 0                          [heap]",
        "7f0000000000-7f0000100000 rw-p 00000000 00:00 0 ",
        "7f1000000000-7f1000080000 r--p 00000000 08:01 200                        /usr/lib/x86_64-linux-gnu/libTKernel.so.7.8.1",
        "7f1000080000-7f1000200000 r-xp 00080000 08:01 200                        /usr/lib/x86_64-linux-gnu/libTKernel.so.7.8.1",
        "7f1000200000-7f1000280000 r--p 00200000 08:01 200                        /usr/lib/x86_64-linux-gnu/libTKernel.so.7.8.1",
        "7f1100000000-7f1100080000 r--p 00000000 08:01 201                        /usr/lib/x86_64-linux-gnu/libTKBO.so.7.8.1",
        "7f1100080000-7f1100400000 r-xp 00080000 08:01 201                        /usr/lib/x86_64-linux-gnu/libTKBO.so.7.8.1",
        "7f2000000000-7f2000080000 r--p 00000000 08:02 300                        /opt/reify-deps/lib/libTKernel.so.7.9.3",
        "7f2000080000-7f2000200000 r-xp 00080000 08:02 300                        /opt/reify-deps/lib/libTKernel.so.7.9.3",
        "7f2100000000-7f2100400000 r-xp 00000000 08:02 301                        /opt/reify-deps/lib/libTKBO.so.7.9.3",
        "7f3000000000-7f3000100000 r-xp 00000000 08:02 400                        /opt/reify-deps/lib/libtbb.so.12.14",
        "7f3100000000-7f3100800000 r-xp 00000000 08:02 401                        /opt/reify-deps/lib/libgmsh.so.4.15.2",
        "7ffc00000000-7ffc00021000 rw-p 00000000 00:00 0                          [stack]",
    ]
    .join("\n")
        + "\n"
}

fn v(text: &str) -> OcctVersion {
    text.parse()
        .unwrap_or_else(|e| panic!("{text:?} must parse as an OCCT version: {e:?}"))
}

#[test]
fn occt_version_parses_major_minor_and_optional_maintenance() {
    let full = v("7.8.1");
    assert_eq!((full.major, full.minor, full.maintenance), (7, 8, Some(1)));
    assert_eq!(full.to_string(), "7.8.1");

    let short = v("7.9");
    assert_eq!((short.major, short.minor, short.maintenance), (7, 9, None));
    assert_eq!(short.to_string(), "7.9");

    for bad in ["", "7", "x.y", "7.x"] {
        assert!(
            bad.parse::<OcctVersion>().is_err(),
            "{bad:?} must not parse as an OCCT version"
        );
    }
}

#[test]
fn binding_into_the_compiled_copy_verifies() {
    let bound = verify_bound_tkernel(&v("7.8.1"), &dual_load_maps(), IN_SYSTEM_TKERNEL)
        .expect("binding into the 7.8.1 libTKernel matches a 7.8.1 build");
    assert_eq!(bound.version, v("7.8.1"));
    assert_eq!(bound.path, PathBuf::from(SYSTEM_TKERNEL));
}

#[test]
fn binding_into_the_other_copy_is_a_mismatch_naming_both_versions() {
    let err = verify_bound_tkernel(&v("7.8.1"), &dual_load_maps(), IN_DEPS_TKERNEL)
        .expect_err("binding into the 7.9.3 libTKernel must not verify a 7.8.1 build");
    assert!(
        matches!(err, OcctRuntimeVersionError::Mismatch { .. }),
        "expected Mismatch, got {err:?}"
    );
    let shown = err.to_string();
    for needle in ["7.8.1", "7.9.3", DEPS_TKERNEL] {
        assert!(shown.contains(needle), "mismatch lacks {needle:?}: {shown}");
    }
}

#[test]
fn patch_drift_verifies_because_the_comparison_is_major_minor() {
    let maps = "7f1000000000-7f1000200000 r-xp 00000000 08:01 200 /usr/lib/x86_64-linux-gnu/libTKernel.so.7.8.2\n";
    let bound = verify_bound_tkernel(&v("7.8.1"), maps, 0x7f10_0001_0000)
        .expect("7.8.2 mapped under a 7.8.1 build shares the 7.8 ABI");
    assert_eq!(bound.version, v("7.8.2"));
}

#[test]
fn a_deleted_mapping_still_yields_its_version() {
    let maps = "7f1000000000-7f1000200000 r-xp 00000000 08:01 200 /usr/lib/x86_64-linux-gnu/libTKernel.so.7.8.1 (deleted)\n";
    let bound = verify_bound_tkernel(&v("7.8.1"), maps, 0x7f10_0001_0000)
        .expect("a library replaced on disk after load still names its version");
    assert_eq!(bound.version, v("7.8.1"));
    assert_eq!(bound.path, PathBuf::from(SYSTEM_TKERNEL));
}

#[test]
fn an_unidentifiable_binding_is_undeterminable() {
    let unversioned =
        "7f4000000000-7f4000200000 r-xp 00000000 08:01 500 /opt/odd/lib/libTKernel.so\n";
    let cases: [(&str, String, usize, Option<&str>); 3] = [
        (
            "inside the executable",
            dual_load_maps(),
            IN_EXECUTABLE,
            Some(EXECUTABLE),
        ),
        ("inside no mapping", dual_load_maps(), UNMAPPED, None),
        (
            "inside an unversioned libTKernel.so",
            unversioned.to_string(),
            0x7f40_0001_0000,
            Some("/opt/odd/lib/libTKernel.so"),
        ),
    ];
    for (label, maps, address, mapping) in cases {
        let err = verify_bound_tkernel(&v("7.8.1"), &maps, address)
            .expect_err("an unidentifiable binding must not verify");
        assert!(
            matches!(err, OcctRuntimeVersionError::Undeterminable { .. }),
            "[{label}] expected Undeterminable, got {err:?}"
        );
        let shown = err.to_string();
        let hex = format!("{address:#x}");
        for needle in ["7.8.1", hex.as_str()] {
            assert!(
                shown.contains(needle),
                "[{label}] lacks {needle:?}: {shown}"
            );
        }
        if let Some(path) = mapping {
            assert!(
                shown.contains(path),
                "[{label}] lacks the mapping {path:?}: {shown}"
            );
        }
    }
}

#[test]
fn mapped_toolkits_group_by_version_and_ignore_everything_else() {
    let groups = mapped_occt_toolkits(&dual_load_maps());
    let expected: BTreeMap<String, BTreeSet<PathBuf>> = [
        ("7.8.1", [SYSTEM_TKBO, SYSTEM_TKERNEL]),
        ("7.9.3", [DEPS_TKBO, DEPS_TKERNEL]),
    ]
    .into_iter()
    .map(|(version, paths)| {
        (
            version.to_string(),
            paths.into_iter().map(PathBuf::from).collect(),
        )
    })
    .collect();
    assert_eq!(groups, expected);
}

#[test]
fn describe_mapped_toolkits_names_each_version_count_and_directory() {
    let shown = describe_mapped_toolkits(&mapped_occt_toolkits(&dual_load_maps()));
    for needle in [
        "2 OCCT versions mapped",
        "7.8.1",
        "7.9.3",
        "2 toolkits",
        "/usr/lib/x86_64-linux-gnu",
        "/opt/reify-deps/lib",
    ] {
        assert!(
            shown.contains(needle),
            "description lacks {needle:?}: {shown}"
        );
    }
}

// ---------------------------------------------------------------------------
// Enforcement: what a verdict does at the two entries. `OcctKernel::new`
// panics through `enforce`; `StepDocument::read`, already fallible, returns
// the same error as `StepReadError::OcctRuntime`.
// ---------------------------------------------------------------------------

/// The text `enforce` panics with on `verdict`.
fn enforce_panic_text(verdict: &Result<BoundTkernel, OcctRuntimeVersionError>) -> String {
    let payload = std::panic::catch_unwind(|| enforce(verdict))
        .expect_err("enforce must panic on a bad verdict");
    if let Some(text) = payload.downcast_ref::<String>() {
        text.clone()
    } else if let Some(text) = payload.downcast_ref::<&str>() {
        text.to_string()
    } else {
        panic!("enforce's panic payload is not text")
    }
}

#[test]
fn enforce_panics_on_a_mismatch_naming_both_versions_and_the_bound_library() {
    let verdict = verify_bound_tkernel(&v("7.8.1"), &dual_load_maps(), IN_DEPS_TKERNEL);
    let err = verdict
        .clone()
        .expect_err("binding into 7.9.3 under a 7.8.1 build");
    let shown = enforce_panic_text(&verdict);
    assert_eq!(
        shown,
        err.to_string(),
        "the panic text is the error's Display"
    );
    assert!(
        shown.starts_with("OCCT runtime version mismatch"),
        "the panic says what went wrong first: {shown}"
    );
    for needle in ["7.8.1", "7.9.3", DEPS_TKERNEL] {
        assert!(
            shown.contains(needle),
            "the panic lacks {needle:?}: {shown}"
        );
    }
}

#[test]
fn enforce_panics_on_an_undeterminable_binding_too() {
    let verdict = verify_bound_tkernel(&v("7.8.1"), &dual_load_maps(), IN_EXECUTABLE);
    let shown = enforce_panic_text(&verdict);
    assert!(
        shown.starts_with("OCCT runtime version undeterminable"),
        "an unidentifiable binding must panic, not pass: {shown}"
    );
    for needle in ["7.8.1", EXECUTABLE] {
        assert!(
            shown.contains(needle),
            "the panic lacks {needle:?}: {shown}"
        );
    }
}

#[test]
fn enforce_returns_on_a_verified_binding() {
    let verdict = verify_bound_tkernel(&v("7.8.1"), &dual_load_maps(), IN_SYSTEM_TKERNEL);
    assert!(
        verdict.is_ok(),
        "binding into 7.8.1 under a 7.8.1 build: {verdict:?}"
    );
    enforce(&verdict);
}

#[test]
fn a_step_read_refused_by_the_runtime_check_names_both_versions() {
    let err = verify_bound_tkernel(&v("7.8.1"), &dual_load_maps(), IN_DEPS_TKERNEL)
        .expect_err("binding into 7.9.3 under a 7.8.1 build");
    let refused = crate::StepReadError::OcctRuntime(err.clone());
    let shown = refused.to_string();
    assert_eq!(
        shown,
        err.to_string(),
        "the read error shows the runtime error"
    );
    for needle in ["7.8.1", "7.9.3", DEPS_TKERNEL] {
        assert!(
            shown.contains(needle),
            "the read error lacks {needle:?}: {shown}"
        );
    }
}

/// LIVE: this test process's own binding, through the real provider.
#[test]
fn this_process_binds_into_the_compiled_occt() {
    let maps = std::fs::read_to_string("/proc/self/maps").expect("read /proc/self/maps");
    let compiled = v(crate::runtime_version::COMPILED_OCCT_VERSION);
    let address = crate::runtime_version::occt_tkernel_probe_address();
    let bound = verify_bound_tkernel(&compiled, &maps, address)
        .unwrap_or_else(|err| panic!("this process must bind into its compiled OCCT: {err}"));
    assert!(
        bound.version.same_abi(&v(crate::occt_soname())),
        "the bound libTKernel {} must be the linked SONAME's major.minor",
        bound.path.display()
    );
    assert!(
        Path::new(&bound.path).exists(),
        "the bound libTKernel {} must exist on disk",
        bound.path.display()
    );
}

// ---------------------------------------------------------------------------
// Wiring: the first OCCT use in a process runs the runtime check.
//
// The check runs once per process, and every other test here that builds an
// `OcctKernel` triggers it, so in a shared `cargo test` process a pin on one
// entry would pass with that entry's own call deleted. The parent therefore
// re-execs this test binary running ONLY the child, once per entry: a fresh
// process in which that entry is the first OCCT use.
// ---------------------------------------------------------------------------

/// Names the entry the re-exec'd child drives: `kernel` or `step`.
const ENTRY_ENV: &str = "REIFY_OCCT_RUNTIME_VERSION_ENTRY";

/// Printed by the child once its assertions pass, so the parent can tell a
/// real pass from libtest's filter matching zero tests.
const ENTRY_CHILD_ASSERTED: &str = "reify-kernel-occt: runtime-version child asserted";

/// Child of `first_occt_use_runs_the_runtime_check_and_logs_mapped_toolkits`.
/// No-op unless re-exec'd by that parent, which names the entry in
/// `ENTRY_ENV` at spawn.
#[test]
fn first_occt_use_child_records_the_runtime_check() {
    let Some(entry) = std::env::var_os(ENTRY_ENV) else {
        return;
    };
    let entry = entry.to_string_lossy().into_owned();
    let dir = reify_test_support::prefixed_tempdir("reify-occt-runtime-version-");

    let (subscriber, capture) =
        reify_test_support::CapturingSubscriberBuilder::new(tracing::Level::DEBUG)
            .target_prefix("reify_kernel_occt::runtime_version")
            .build();
    tracing::subscriber::with_default(subscriber, || match entry.as_str() {
        "kernel" => {
            let _kernel = crate::OcctKernel::new();
        }
        "step" => {
            // The runtime check passes on a healthy host, so the read fails on
            // the missing file, not with `StepReadError::OcctRuntime`.
            let missing = dir.path().join("missing.step");
            let read = crate::StepDocument::read(&missing);
            assert!(
                matches!(&read, Err(crate::StepReadError::Unreadable { path }) if path == &missing),
                "a nonexistent STEP file must fail as Unreadable: {:?}",
                read.as_ref().err()
            );
        }
        other => panic!("unknown {ENTRY_ENV} entry {other:?}"),
    });

    let messages = capture.messages();
    assert!(
        messages.iter().any(|m| {
            m.contains(crate::runtime_version::COMPILED_OCCT_VERSION)
                && m.contains("libTKernel.so.")
        }),
        "[{entry}] the first OCCT use must log the mapped OCCT toolkits and the \
         bound libTKernel at DEBUG (target reify_kernel_occt::runtime_version); \
         captured: {messages:?}"
    );
    println!("{ENTRY_CHILD_ASSERTED}");
}

#[test]
fn first_occt_use_runs_the_runtime_check_and_logs_mapped_toolkits() {
    let exe = std::env::current_exe().expect("path to this test binary");
    for entry in ["kernel", "step"] {
        let out = std::process::Command::new(&exe)
            .args([
                "--exact",
                "runtime_version_tests::first_occt_use_child_records_the_runtime_check",
                "--nocapture",
                "--test-threads=1",
                "--color",
                "never",
            ])
            .env(ENTRY_ENV, entry)
            .output()
            .expect("re-exec this test binary");

        let stdout = String::from_utf8_lossy(&out.stdout);
        let stderr = String::from_utf8_lossy(&out.stderr);
        assert!(
            out.status.success(),
            "[{entry}] child test failed ({}):\n--- stdout ---\n{stdout}\n--- stderr ---\n{stderr}",
            out.status
        );
        assert!(
            stdout.contains(ENTRY_CHILD_ASSERTED),
            "[{entry}] child never reached its assertions (filter matched no test?):\n\
             --- stdout ---\n{stdout}\n--- stderr ---\n{stderr}"
        );
    }
}
