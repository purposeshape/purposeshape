//! Pin: the `reify` workspace binary embeds a RUNPATH entry and maps exactly
//! one OCCT, the deps tree's, which it links and libgmsh loads too (task
//! #8269); `scripts/occt_closure.py` owns that rule and its pin.
//!
//! This test is the binary-side complement to
//! `crates/reify-kernel-gmsh/tests/rpath_smoke.rs`, which only inspects an
//! in-package test binary. Cargo's `rustc-link-arg` directive does NOT
//! propagate across package boundaries, so the kernel adapters' RPATH
//! directives never reach this `reify` binary — `crates/reify-cli/build.rs`
//! calls `reify_build_utils::emit_rpath_for_bins` to fix that, and this
//! test pins the fix.

use std::process::Command;

/// `readelf -d <reify>` must contain an (RPATH) or (RUNPATH) entry.
/// Regression guard for Bug 1 in `~/.claude/plans/ldconfig-removal.md`:
/// kernel adapter `rustc-link-arg` directives don't cross package
/// boundaries; the workspace binary needs its own build.rs emitter.
#[test]
fn reify_binary_embeds_runpath() {
    let exe = &reify_exe();
    let Some(stdout) = readelf_d(exe) else {
        return;
    };
    let has_rpath = stdout.contains("(RPATH)") || stdout.contains("(RUNPATH)");
    assert!(
        has_rpath,
        "readelf -d {exe} produced no (RPATH) or (RUNPATH) entry — \
         crates/reify-cli/build.rs may have regressed and dropped its \
         emit_rpath_for_bins call, or reify_build_utils failed to detect \
         the native lib_dirs on this host.\n\nFull readelf -d output:\n{stdout}"
    );
}

/// One OCCT in process (tasks #7440, #8269): the binary's resolved NEEDED
/// closure maps exactly one OCCT copy, at the exact pin
/// `scripts/occt_closure.py` owns (PROCESS_OCCT), and the SONAME this build
/// links (`reify_kernel_occt::occt_soname()`) is at the pin's major.minor. That
/// walker is the one place the rule and the pin live, so this test restates
/// neither version. It skips only when python3 cannot be spawned.
#[test]
fn reify_binary_maps_exactly_one_occt() {
    let exe = reify_exe();
    let Some((ok, report)) = occt_closure_walk(&repo_root(), &exe) else {
        return;
    };
    assert!(
        ok,
        "scripts/occt_closure.py rejects the OCCT closure of {exe}:\n{report}"
    );
}

/// The kernel stamp (task #8269): `reify_kernel_occt::OCCT_KERNEL_VERSION`,
/// the OCC_VERSION_COMPLETE the C++ wrapper compiled against, is exactly the
/// process OCCT pin `scripts/occt_closure.py pinned` prints. It skips only when
/// python3 cannot be spawned, as `occt_closure_walk` does.
#[test]
fn occt_kernel_version_is_the_process_occt() {
    let walker = repo_root().join("scripts/occt_closure.py");
    let output = match Command::new("python3")
        .arg("-I")
        .arg(&walker)
        .arg("pinned")
        .output()
    {
        Ok(o) => o,
        Err(e) => {
            eprintln!("python3 cannot be spawned ({e}); skipping");
            return;
        }
    };
    let stdout = String::from_utf8_lossy(&output.stdout);
    assert!(
        output.status.success(),
        "{walker:?} pinned exited {:?}:\n--- stdout ---\n{stdout}\n--- stderr ---\n{}",
        output.status.code(),
        String::from_utf8_lossy(&output.stderr)
    );
    let pin = stdout.trim();
    assert_eq!(
        reify_kernel_occt::OCCT_KERNEL_VERSION,
        pin,
        "reify-kernel-occt compiled against OCCT {} (OCCT_KERNEL_VERSION), but the process \
         OCCT pin (scripts/occt_closure.py PROCESS_OCCT) is {pin}: the kernel must build \
         against the one OCCT the process maps",
        reify_kernel_occt::OCCT_KERNEL_VERSION
    );
}

/// Run `python3 -I scripts/occt_closure.py binary <exe> --linked <soname>`.
/// Returns whether it exited 0 and its stdout/stderr, or `None` (skip) when
/// python3 cannot be spawned.
fn occt_closure_walk(root: &std::path::Path, exe: &str) -> Option<(bool, String)> {
    let walker = root.join("scripts/occt_closure.py");
    let output = match Command::new("python3")
        .arg("-I")
        .arg(&walker)
        .args(["binary", exe, "--linked", reify_kernel_occt::occt_soname()])
        .output()
    {
        Ok(o) => o,
        Err(e) => {
            eprintln!("python3 cannot be spawned ({e}); skipping");
            return None;
        }
    };
    let report = format!(
        "exit {:?}\n--- stdout ---\n{}\n--- stderr ---\n{}",
        output.status.code(),
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
    Some((output.status.success(), report))
}

/// Run `readelf -d <path>` and return its stdout. Returns `None` (skip)
/// when readelf is unavailable or fails — matching the existing skip
/// pattern in `crates/reify-kernel-gmsh/tests/rpath_smoke.rs`.
fn readelf_d(path: &str) -> Option<String> {
    let output = match Command::new("readelf").args(["-d", path]).output() {
        Ok(o) => o,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
            eprintln!("readelf unavailable on PATH; skipping");
            return None;
        }
        Err(e) => panic!("readelf invocation failed: {e}"),
    };
    if !output.status.success() {
        eprintln!(
            "readelf -d exited non-zero (status={:?}); skipping",
            output.status
        );
        return None;
    }
    Some(String::from_utf8_lossy(&output.stdout).into_owned())
}

// ---------------------------------------------------------------------
// Mechanism A'' (task #5192): tbb-only RUNPATH pin dir + forced direct
// `NEEDED libtbb.so.12`, proven at RUNTIME (not just readelf token order —
// DT_RUNPATH's non-transitivity makes a token-order-only check phantom
// green: it can look right while the transitive libTKernel->libtbb edge
// still binds the system lib at load time). See CLAUDE.md "Native deps".
// ---------------------------------------------------------------------

const TBB_PIN_DIR: &str = "/opt/reify-deps/tbb-pin";

/// Whether this host has the tbb-pin dir materialized
/// (`scripts/build-manifold-deps.sh`). Every runtime assertion below skips
/// when it is absent, so CI images without the deps host degrade to skip
/// instead of false-failing.
fn tbb_pin_present() -> bool {
    std::path::Path::new(TBB_PIN_DIR).join("libtbb.so.12").exists()
}

/// Dynamic-linker failure messages: a launch whose stderr carries one died in
/// the loader, not in reify.
const LINKER_ERROR_SUBSTRINGS: &[&str] = &[
    "symbol lookup error",
    "undefined symbol",
    "error while loading shared libraries",
];

/// Run `env -u LD_LIBRARY_PATH ldd <path>` and return its stdout. `None`
/// (skip) when `env`/`ldd` is unavailable or the invocation itself fails —
/// mirrors `readelf_d`'s skip posture. Any spawn error (not just
/// `NotFound` — e.g. `EACCES`/`EAGAIN`) degrades to skip rather than
/// panicking, since a sandboxed or resource-constrained CI image can fail
/// to spawn for reasons other than a missing binary.
fn bare_ldd(path: &str) -> Option<String> {
    let output = match Command::new("env").args(["-u", "LD_LIBRARY_PATH", "ldd", path]).output() {
        Ok(o) => o,
        Err(e) => {
            eprintln!("env/ldd invocation failed ({e}); skipping");
            return None;
        }
    };
    if !output.status.success() {
        eprintln!("ldd exited non-zero (status={:?}); skipping", output.status);
        return None;
    }
    Some(String::from_utf8_lossy(&output.stdout).into_owned())
}

/// Extract the resolved path from an `ldd` output line of the form
/// `<soname> => <path> (0x...)`. `None` if `soname` has no such line (e.g.
/// not NEEDED by this binary at all). Panics on `<soname> => not found`: ldd
/// still exits 0 for it, and a soname the loader cannot place is neither
/// resolved nor absent, so no caller can handle it as either.
fn ldd_resolved_path<'a>(ldd_output: &'a str, soname: &str) -> Option<&'a str> {
    let needle = format!("{soname} =>");
    ldd_output.lines().map(str::trim).find_map(|line| {
        let resolution = line.strip_prefix(needle.as_str())?.trim_start();
        assert!(
            !resolution.starts_with("not found"),
            "ldd reports `{line}`: the loader cannot find {soname} via any RUNPATH entry, the \
             ld.so cache or the default dirs (bare ldd runs without LD_LIBRARY_PATH).\n\n\
             Full ldd output:\n{ldd_output}"
        );
        resolution.split_whitespace().next()
    })
}

/// The canonical parent dir of the path `ldd` resolves `soname` to. `None` if
/// `soname` has no `<soname> =>` line; panics on a `not found` one (both per
/// `ldd_resolved_path`). Canonicalizing folds the merged-/usr spellings of one
/// dir (`/lib/x86_64-linux-gnu` and `/usr/lib/x86_64-linux-gnu`) and the deps
/// tree's `/opt/reify-deps/lib/./` form into one comparable path.
fn ldd_resolved_dir(ldd_output: &str, soname: &str) -> Option<std::path::PathBuf> {
    let path = ldd_resolved_path(ldd_output, soname)?;
    let dir = std::path::Path::new(path)
        .parent()
        .unwrap_or_else(|| panic!("ldd path {path} has no parent dir"));
    Some(std::fs::canonicalize(dir).unwrap_or_else(|e| panic!("canonicalize {dir:?}: {e}")))
}

/// The cargo-built `reify` binary's path, as the `&str` the readelf/ldd helpers take.
fn reify_exe() -> String {
    reify_test_support::test_package::bin_exe("reify")
        .into_os_string()
        .into_string()
        .expect("the reify binary path is UTF-8")
}

/// The running checkout's repo root, canonicalized.
fn repo_root() -> std::path::PathBuf {
    reify_test_support::workspace_root::workspace_root()
        .canonicalize()
        .expect("repo root should canonicalize")
}

/// (a) RUNTIME RESOLUTION (primary). `env -u LD_LIBRARY_PATH ldd <reify>`
/// must resolve `libtbb.so.12` to the deps copy — canonicalized, so it
/// tolerates the tbb-pin symlink hop (`tbb-pin/libtbb.so.12` ->
/// `lib/libtbb.so.12` -> `lib/libtbb.so.12.<N>`). The expectation is the
/// canonicalized deps SONAME link (check-manifold-deps.sh's `DEPS_LIBTBB`),
/// so moving tbb in environment.linux-64.lock needs no edit here.
#[test]
fn reify_binary_ldd_resolves_libtbb_to_deps_lib() {
    let exe = &reify_exe();
    if !tbb_pin_present() {
        eprintln!("{TBB_PIN_DIR}/libtbb.so.12 absent on this host; skipping");
        return;
    }
    let Some(ldd_out) = bare_ldd(exe) else {
        return;
    };
    let Some(resolved) = ldd_resolved_path(&ldd_out, "libtbb.so.12") else {
        eprintln!("no libtbb.so.12 line in ldd output for {exe}; OCCT likely stubbed — skipping");
        return;
    };
    let canon = std::fs::canonicalize(resolved)
        .unwrap_or_else(|e| panic!("canonicalize {resolved} (resolved by ldd for {exe}): {e}"));
    let expected = std::fs::canonicalize("/opt/reify-deps/lib/libtbb.so.12")
        .expect("deps libtbb.so.12 must exist alongside a materialized tbb-pin dir");
    assert_eq!(
        canon, expected,
        "bare `env -u LD_LIBRARY_PATH ldd {exe}` resolves libtbb.so.12 to {resolved} \
         (canonicalized: {canon:?}), not the deps copy ({expected:?}) — either the \
         binary lacks a direct NEEDED libtbb.so.12, or {TBB_PIN_DIR} is not first in \
         its RUNPATH (crates/reify-cli/build.rs may be missing the \
         emit_tbb_pin_for_bins() call)."
    );
}

/// (b) BARE-LAUNCH SMOKE (primary). A bare `env -u LD_LIBRARY_PATH <reify>
/// eval examples/bracket.ri` must not die with a dynamic-linker undefined
/// symbol crash (the literal failure mode this task fixes:
/// `get_thread_reference_vertex` missing from the system libtbb.so.12).
///
/// The linker-error check is the ONLY hard assertion — it is the actual
/// signal this narrowly-scoped smoke test targets. A non-zero exit that is
/// NOT accompanied by a linker-error substring is logged, not asserted:
/// this test pins the tbb-pin dynamic-linker fix, not bracket.ri's full
/// eval pipeline succeeding, so a future semantic/kernel/solver change
/// that legitimately makes bracket.ri fail to evaluate must not false-fail
/// this test.
#[test]
fn reify_binary_bare_launch_does_not_crash_on_occt_example() {
    let exe = &reify_exe();
    if !tbb_pin_present() {
        eprintln!("{TBB_PIN_DIR}/libtbb.so.12 absent on this host; skipping bare-launch smoke");
        return;
    }
    let example = repo_root().join("examples/bracket.ri");
    if !example.exists() {
        eprintln!("example {example:?} missing; skipping bare-launch smoke");
        return;
    }
    let output = Command::new("env")
        .arg("-u")
        .arg("LD_LIBRARY_PATH")
        .arg(exe)
        .arg("eval")
        .arg(&example)
        .output()
        .expect("failed to spawn bare `reify eval`");
    let stderr = String::from_utf8_lossy(&output.stderr);
    let linker_error = LINKER_ERROR_SUBSTRINGS.iter().find(|s| stderr.contains(**s));
    assert!(
        linker_error.is_none(),
        "bare launch of {exe} eval {example:?} crashed with a dynamic-linker \
         error ({linker_error:?}):\n{stderr}"
    );
    if !output.status.success() {
        eprintln!(
            "bare launch of {exe} eval {example:?} exited non-zero (status={:?}) with \
             no linker-error substring in stderr — NOT asserting: this smoke test is \
             scoped to the tbb-pin dynamic-linker fix, not to bracket.ri's full eval \
             pipeline succeeding.\nstdout:\n{}\nstderr:\n{stderr}",
            output.status,
            String::from_utf8_lossy(&output.stdout),
        );
    }
}

/// (c) COLLATERAL GUARD. The tbb-pin dir holds EXACTLY one entry
/// (libtbb.so.12), so prepending it to RUNPATH must not redirect any other
/// soname. Rather than checking a fixed allowlist (which vacuously passes
/// on a host where none of the listed libs happen to be NEEDED, and cannot
/// catch a regression that redirects some OTHER soname not on the list),
/// parse EVERY `<soname> => <path>` line in the `ldd` output and assert
/// none except `libtbb.so.12` resolve inside the tbb-pin dir — this
/// directly encodes "tbb-pin flips exactly one soname" and stays robust to
/// future NEEDED-graph changes.
#[test]
fn reify_binary_bare_launch_collateral_libs_do_not_shift_to_tbb_pin() {
    let exe = &reify_exe();
    if !tbb_pin_present() {
        eprintln!("{TBB_PIN_DIR}/libtbb.so.12 absent on this host; skipping collateral guard");
        return;
    }
    let Some(ldd_out) = bare_ldd(exe) else {
        return;
    };
    let mut resolved_count = 0usize;
    for line in ldd_out.lines() {
        let line = line.trim();
        let Some((soname, rest)) = line.split_once("=>") else {
            continue;
        };
        let soname = soname.trim();
        let Some(resolved) = rest.split_whitespace().next() else {
            continue;
        };
        resolved_count += 1;
        if soname == "libtbb.so.12" {
            continue;
        }
        assert!(
            !resolved.starts_with(TBB_PIN_DIR),
            "{soname} resolved to {resolved}, inside {TBB_PIN_DIR} (the tbb-only pin \
             dir must hold EXACTLY libtbb.so.12) — prepending it to RUNPATH must flip \
             no other soname.\n\nFull ldd output:\n{ldd_out}"
        );
    }
    assert!(
        resolved_count > 0,
        "no '<soname> => <path>' lines parsed from ldd output for {exe} — the collateral \
         guard has nothing to check, which is unexpected for a dynamically-linked binary.\n\n\
         Full ldd output:\n{ldd_out}"
    );
}

/// (d) SECONDARY readelf guards (never the sole signal — see module doc).
/// The `reify` binary must carry a direct `NEEDED libtbb.so.12`, and
/// `/opt/reify-deps/tbb-pin` must be the FIRST entry in its RUNPATH.
#[test]
fn reify_binary_has_direct_needed_libtbb_and_pin_first_in_runpath() {
    let exe = &reify_exe();
    if !tbb_pin_present() {
        eprintln!("{TBB_PIN_DIR}/libtbb.so.12 absent on this host; skipping");
        return;
    }
    let Some(stdout) = readelf_d(exe) else {
        return;
    };
    if needed_starting_with(&stdout, "libTK").is_none() {
        eprintln!("no NEEDED libTK* entries in {exe}; OCCT likely stubbed — skipping");
        return;
    }

    let has_direct_tbb_needed = needed_sonames(&stdout).any(|soname| soname == "libtbb.so.12");
    assert!(
        has_direct_tbb_needed,
        "readelf -d {exe} has no direct NEEDED libtbb.so.12 entry — \
         emit_tbb_pin_for_bins()'s forced --no-as-needed -l:libtbb.so.12 link-arg \
         may be missing or not taking effect.\n\nFull readelf -d output:\n{stdout}"
    );

    let dirs: Vec<&str> = runpath_entry(&stdout)
        .unwrap_or_else(|| panic!("no RUNPATH/RPATH entry in readelf -d {exe}:\n{stdout}"))
        .split(':')
        .collect();
    assert_eq!(
        dirs.first().copied(),
        Some(TBB_PIN_DIR),
        "{TBB_PIN_DIR} must be FIRST in {exe}'s RUNPATH so its direct NEEDED \
         libtbb.so.12 resolves there ahead of any transitive edge, got: {dirs:?}"
    );
}

/// (e) EAGER BINDING (task 7439). Lazy binding would defer a missing TBB symbol
/// to its first call. `LD_BIND_NOW=1` makes the loader resolve every libtbb
/// reference against the single pinned libtbb.so.12 before `main` runs. Written
/// for system OCCT 7.8's libTKernel->libtbb edge; since #8269 the deps OCCT
/// toolkits NEED no libtbb (measured: 0 of 51), and in reify's closure only
/// libopenvdb does, so this now guards that edge and the pin's own.
#[test]
fn reify_binary_binds_every_symbol_eagerly_against_pinned_tbb() {
    let exe = &reify_exe();
    if !tbb_pin_present() {
        eprintln!("{TBB_PIN_DIR}/libtbb.so.12 absent on this host; skipping eager-binding guard");
        return;
    }
    let output = match Command::new("env")
        .args([
            "-u",
            "LD_LIBRARY_PATH",
            "LD_BIND_NOW=1",
            exe.as_str(),
            "--version",
        ])
        .output()
    {
        Ok(o) => o,
        Err(e) => {
            eprintln!("env invocation failed ({e}); skipping");
            return;
        }
    };
    let stderr = String::from_utf8_lossy(&output.stderr);
    let linker_error = LINKER_ERROR_SUBSTRINGS
        .iter()
        .find(|s| stderr.contains(**s));
    assert!(
        linker_error.is_none(),
        "eagerly bound bare launch of {exe} --version failed in the dynamic linker \
         ({linker_error:?}):\n{stderr}"
    );
    assert!(
        output.status.success(),
        "eagerly bound bare launch of {exe} --version exited {:?}:\n{stderr}",
        output.status
    );
}

/// The system multiarch dir: where noble's own copies of every system soname
/// live (the canonical build is scoped to x86_64-unknown-linux-gnu).
const SYSTEM_LIB_DIR: &str = "/usr/lib/x86_64-linux-gnu";

/// Bound to the deps copy through the tbb pin by design (task #5192), so it is
/// the one system-provided soname that must NOT bind the system copy.
const TBB_PINNED_SONAME: &str = "libtbb.so.12";

/// (f) SYSTEM SONAME BINDING (tasks 10113, 8269). For every direct `(NEEDED)`
/// soname of `reify` that the system multiarch dir also provides, bare `ldd`
/// must bind it outside the deps prefix (the dir where the NEEDED libgmsh.so*
/// resolves). The deps prefix is a conda prefix that ships its own copies of
/// system sonames (libstdc++, libgcc_s, the glib family); `reify-gui` binds the
/// system copies, and the installer bundles one copy for both binaries, so
/// `reify` must bind the system's too. libtbb.so.12 is exempt: the tbb pin binds
/// it to the deps copy on purpose. The mechanism, also asserted: the RUNPATH
/// entry that is the system multiarch dir precedes the deps prefix
/// (`reify_build_utils::emit_system_lib_dir_for_bins`). Since #8269 OCCT's lib
/// dir IS the deps prefix, so the two resolving in one dir is the normal state,
/// not a reason to skip.
#[test]
fn reify_binary_binds_system_sonames_outside_the_deps_prefix() {
    let exe = &reify_exe();
    let Some(readelf) = readelf_d(exe) else {
        return;
    };
    let Some(gmsh) = needed_starting_with(&readelf, "libgmsh.so") else {
        eprintln!("{exe} lacks a NEEDED libgmsh.so*; stub build — skipping");
        return;
    };
    let Some(ldd_out) = bare_ldd(exe) else {
        return;
    };
    let deps_dir = ldd_resolved_dir(&ldd_out, gmsh)
        .unwrap_or_else(|| panic!("bare ldd of {exe} does not resolve {gmsh}:\n{ldd_out}"));
    // usrmerge: ldd prints /lib/x86_64-linux-gnu, which canonicalizes to this.
    let system_dir = std::fs::canonicalize(SYSTEM_LIB_DIR)
        .unwrap_or_else(|e| panic!("canonicalize {SYSTEM_LIB_DIR}: {e}"));
    let runpath = runpath_entry(&readelf)
        .unwrap_or_else(|| panic!("no RUNPATH/RPATH entry in readelf -d {exe}:\n{readelf}"));

    let mut checked = Vec::new();
    let mut offenders = Vec::new();
    for soname in needed_sonames(&readelf) {
        if soname == TBB_PINNED_SONAME || !system_dir.join(soname).exists() {
            continue;
        }
        let Some(dir) = ldd_resolved_dir(&ldd_out, soname) else {
            // The program interpreter has no `<soname> =>` line in ldd output.
            assert!(
                soname.starts_with("ld-linux"),
                "bare ldd of {exe} does not resolve {soname}, which readelf -d lists as \
                 NEEDED:\n{ldd_out}"
            );
            continue;
        };
        checked.push(soname);
        if dir == deps_dir {
            offenders.push(format!(
                "{soname}: binds {:?}, not the system copy {:?}",
                deps_dir.join(soname),
                system_dir.join(soname)
            ));
        }
    }
    assert!(
        !checked.is_empty(),
        "no direct NEEDED soname of {exe} has a copy in {system_dir:?}; the binding check \
         has nothing to check, which is unexpected for a dynamically-linked binary.\n\n\
         Full readelf -d output:\n{readelf}"
    );
    assert!(
        offenders.is_empty(),
        "bare ldd of {exe} binds system-provided sonames from the deps prefix {deps_dir:?} \
         (where {gmsh} resolves):\n  {}\n\
         The deps prefix is a conda prefix that ships its own copies of system sonames; \
         reify-gui binds the system copies, and the installer bundles one copy for both \
         binaries (#10113), so every system-provided soname must bind outside the deps \
         prefix. {exe}'s RUNPATH is [{runpath}].\n\nFull ldd output:\n{ldd_out}",
        offenders.join("\n  ")
    );

    let dirs: Vec<std::path::PathBuf> = runpath
        .split(':')
        .map(|dir| std::fs::canonicalize(dir).unwrap_or_else(|_| dir.into()))
        .collect();
    let rank = |dir: &std::path::Path| dirs.iter().position(|d| d == dir);
    // A dir missing from RUNPATH is searched after every RUNPATH entry.
    let (system_rank, deps_rank) = (rank(&system_dir), rank(&deps_dir));
    assert!(
        system_rank.unwrap_or(dirs.len()) < deps_rank.unwrap_or(dirs.len()),
        "{exe}'s RUNPATH [{runpath}] must reach the system multiarch dir {system_dir:?} \
         (rank {system_rank:?}) before the deps prefix {deps_dir:?} (rank {deps_rank:?}): \
         RUNPATH is searched per directory, so the first dir holding a soname supplies it. \
         crates/reify-cli/build.rs must call reify_build_utils::emit_system_lib_dir_for_bins \
         after emit_tbb_pin_for_bins and before its emit_rpath_for_bins calls."
    );
}

/// The `(NEEDED)` sonames in `readelf -d` output, in order.
fn needed_sonames(readelf: &str) -> impl Iterator<Item = &str> + '_ {
    readelf
        .lines()
        .filter(|line| line.contains("(NEEDED)"))
        .filter_map(bracketed)
}

/// The first `(NEEDED)` soname in `readelf -d` output starting with `prefix`.
fn needed_starting_with<'a>(readelf: &'a str, prefix: &str) -> Option<&'a str> {
    needed_sonames(readelf).find(|soname| soname.starts_with(prefix))
}

/// The colon-separated dir list of the `(RUNPATH)` or `(RPATH)` entry.
fn runpath_entry(readelf: &str) -> Option<&str> {
    readelf
        .lines()
        .find(|line| line.contains("(RUNPATH)") || line.contains("(RPATH)"))
        .and_then(bracketed)
}

/// The text between the first `[` and the following `]` of a readelf line.
fn bracketed(line: &str) -> Option<&str> {
    line.split_once('[')?
        .1
        .split_once(']')
        .map(|(inner, _)| inner)
}
