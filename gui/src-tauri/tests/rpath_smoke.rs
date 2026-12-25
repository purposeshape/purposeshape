//! Pin: the `reify-gui` workspace binary embeds a RUNPATH entry and maps
//! exactly one OCCT, the deps tree's (task #8269). Mirrors
//! `crates/reify-cli/tests/harness_cli_surface/rpath_smoke.rs`; see its module doc for full
//! rationale. Only runs when the `gui` feature is enabled (the binary
//! requires it via `required-features`).

#![cfg(all(target_os = "linux", feature = "gui"))]

use std::process::Command;

#[test]
fn reify_gui_binary_embeds_runpath() {
    let exe = &reify_gui_exe();
    let Some(stdout) = readelf_d(exe) else {
        return;
    };
    let has_rpath = stdout.contains("(RPATH)") || stdout.contains("(RUNPATH)");
    assert!(
        has_rpath,
        "readelf -d {exe} produced no (RPATH) or (RUNPATH) entry — \
         gui/src-tauri/build.rs may have regressed and dropped its \
         emit_rpath_for_bins call.\n\nFull readelf -d output:\n{stdout}"
    );
}

/// One OCCT in process (tasks #7440, #8269); mirrors the reify-cli test of
/// the same shape. `scripts/occt_closure.py` owns the rule and the pin, so this
/// test restates neither version. It skips only when python3 cannot be
/// spawned.
#[test]
fn reify_gui_binary_maps_exactly_one_occt() {
    let exe = reify_gui_exe();
    let walker =
        reify_test_support::workspace_root::workspace_root().join("scripts/occt_closure.py");
    let output = match Command::new("python3")
        .arg("-I")
        .arg(&walker)
        .args(["binary", &exe, "--linked", reify_kernel_occt::occt_soname()])
        .output()
    {
        Ok(o) => o,
        Err(e) => {
            eprintln!("python3 cannot be spawned ({e}); skipping");
            return;
        }
    };
    assert!(
        output.status.success(),
        "scripts/occt_closure.py rejects the OCCT closure of {exe} (exit {:?}):\n\
         --- stdout ---\n{}\n--- stderr ---\n{}",
        output.status.code(),
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
}

/// The cargo-built `reify-gui` binary's path, as the `&str` the readelf/ldd helpers take.
fn reify_gui_exe() -> String {
    reify_test_support::test_package::bin_exe("reify-gui")
        .into_os_string()
        .into_string()
        .expect("the reify-gui binary path is UTF-8")
}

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
        eprintln!("readelf -d exited non-zero (status={:?}); skipping", output.status);
        return None;
    }
    Some(String::from_utf8_lossy(&output.stdout).into_owned())
}

// ---------------------------------------------------------------------
// Mechanism A'' (task #5192): tbb-only RUNPATH pin dir + forced direct
// `NEEDED libtbb.so.12`, proven at RUNTIME (not just readelf token order —
// DT_RUNPATH's non-transitivity makes a token-order-only check phantom
// green). Mirrors crates/reify-cli/tests/harness_cli_surface/rpath_smoke.rs; see its module
// doc for full rationale. No GUI bare-launch smoke here — the windowed
// launch + MCP health check is the verify skill's job (acceptance #4).
// ---------------------------------------------------------------------

const TBB_PIN_DIR: &str = "/opt/reify-deps/tbb-pin";

/// Whether this host has the tbb-pin dir materialized
/// (`scripts/build-manifold-deps.sh`).
fn tbb_pin_present() -> bool {
    std::path::Path::new(TBB_PIN_DIR).join("libtbb.so.12").exists()
}

/// Run `env -u LD_LIBRARY_PATH ldd <path>` and return its stdout. `None`
/// (skip) when `env`/`ldd` is unavailable or the invocation itself fails.
/// Any spawn error (not just `NotFound` — e.g. `EACCES`/`EAGAIN`) degrades
/// to skip rather than panicking, since a sandboxed or resource-constrained
/// CI image can fail to spawn for reasons other than a missing binary.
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

/// The canonical parent dir of the path `ldd` resolves `soname` to; mirrors the
/// reify-cli helper of the same name. `None` if `soname` has no `<soname> =>`
/// line; panics on a `not found` one (per `ldd_resolved_path`).
fn ldd_resolved_dir(ldd_output: &str, soname: &str) -> Option<std::path::PathBuf> {
    let path = ldd_resolved_path(ldd_output, soname)?;
    let dir = std::path::Path::new(path)
        .parent()
        .unwrap_or_else(|| panic!("ldd path {path} has no parent dir"));
    Some(std::fs::canonicalize(dir).unwrap_or_else(|e| panic!("canonicalize {dir:?}: {e}")))
}

/// The `(NEEDED)` sonames in `readelf -d` output, in order.
fn needed_sonames(readelf: &str) -> impl Iterator<Item = &str> + '_ {
    readelf
        .lines()
        .filter(|line| line.contains("(NEEDED)"))
        .filter_map(bracketed)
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

/// Bare `ldd` output measured for a cc-built exe whose NEEDED `libfoo.so.1`
/// sits on no search path: ldd still exits 0 and prints `not found` where a
/// path would go. Addresses are placeholders.
const LDD_OUTPUT_WITH_LIBFOO_NOT_FOUND: &str = "\
\tlinux-vdso.so.1 (0x00007ffd00000000)
\tlibfoo.so.1 => not found
\tlibc.so.6 => /lib/x86_64-linux-gnu/libc.so.6 (0x00007f0000000000)
\t/lib64/ld-linux-x86-64.so.2 (0x00007f0000100000)
";

#[test]
#[should_panic(expected = "libfoo.so.1 => not found")]
fn ldd_resolved_path_panics_quoting_a_not_found_line() {
    ldd_resolved_path(LDD_OUTPUT_WITH_LIBFOO_NOT_FOUND, "libfoo.so.1");
}

#[test]
fn ldd_resolved_path_resolves_listed_and_skips_unlisted_sonames() {
    assert_eq!(
        ldd_resolved_path(LDD_OUTPUT_WITH_LIBFOO_NOT_FOUND, "libc.so.6"),
        Some("/lib/x86_64-linux-gnu/libc.so.6")
    );
    assert_eq!(
        ldd_resolved_path(LDD_OUTPUT_WITH_LIBFOO_NOT_FOUND, "libbar.so.2"),
        None
    );
}

/// (a) RUNTIME RESOLUTION (primary). `env -u LD_LIBRARY_PATH ldd
/// <reify-gui>` must resolve `libtbb.so.12` to the deps copy —
/// canonicalized, so it tolerates the tbb-pin symlink hop
/// (`tbb-pin/libtbb.so.12` -> `lib/libtbb.so.12` -> `lib/libtbb.so.12.<N>`).
/// The expectation is the canonicalized deps SONAME link, so a tbb
/// move in environment.linux-64.lock needs no edit here.
#[test]
fn reify_gui_binary_ldd_resolves_libtbb_to_deps_lib() {
    let exe = &reify_gui_exe();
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
         its RUNPATH (gui/src-tauri/build.rs may be missing the emit_tbb_pin_for_bins() \
         call)."
    );
}

/// (b) COLLATERAL GUARD across the full GTK/webkit stack `reify-gui`
/// links: the tbb-pin dir holds EXACTLY one entry, so none of these (when
/// present) may resolve via it.
#[test]
fn reify_gui_binary_collateral_libs_do_not_shift_to_tbb_pin() {
    let exe = &reify_gui_exe();
    if !tbb_pin_present() {
        eprintln!("{TBB_PIN_DIR}/libtbb.so.12 absent on this host; skipping collateral guard");
        return;
    }
    let Some(ldd_out) = bare_ldd(exe) else {
        return;
    };
    const COLLATERAL_LIBS: &[&str] = &[
        "libstdc++.so.6",
        "libgcc_s.so.1",
        "libglib-2.0.so.0",
        "libgobject-2.0.so.0",
        "libgio-2.0.so.0",
        "libcairo.so.2",
        "libgdk_pixbuf-2.0.so.0",
        "libdbus-1.so.3",
    ];
    for lib in COLLATERAL_LIBS {
        match ldd_resolved_path(&ldd_out, lib) {
            // Assert the actual invariant directly — that tbb-pin (which
            // holds EXACTLY one entry) redirected no other soname — rather
            // than an allowlist of pre-existing RUNPATH dirs. A path-prefix
            // allowlist is stricter than necessary and false-fails on
            // merged-/usr hosts where `ldd` reports the `/lib/x86_64-linux-
            // gnu/` symlink form instead of `/usr/lib/x86_64-linux-gnu/`.
            Some(resolved) => assert!(
                !resolved.starts_with(TBB_PIN_DIR),
                "{lib} resolved to {resolved}, inside {TBB_PIN_DIR} (the tbb-only pin \
                 dir) — it must flip no other soname; {lib} should still resolve to \
                 whatever pre-existing RUNPATH entry it resolved to before this task"
            ),
            None => eprintln!("{lib} not in {exe}'s NEEDED graph; skipping collateral check for it"),
        }
    }
}

/// (c) SECONDARY readelf guards (never the sole signal — see module doc).
/// `reify-gui` must carry a direct `NEEDED libtbb.so.12`, and
/// `/opt/reify-deps/tbb-pin` must be FIRST in its RUNPATH.
#[test]
fn reify_gui_binary_has_direct_needed_libtbb_and_pin_first_in_runpath() {
    let exe = &reify_gui_exe();
    if !tbb_pin_present() {
        eprintln!("{TBB_PIN_DIR}/libtbb.so.12 absent on this host; skipping");
        return;
    }
    let Some(stdout) = readelf_d(exe) else {
        return;
    };
    let needed_tk: Vec<&str> =
        stdout.lines().filter(|l| l.contains("(NEEDED)") && l.contains("libTK")).collect();
    if needed_tk.is_empty() {
        eprintln!("no NEEDED libTK* entries in {exe}; OCCT likely stubbed — skipping");
        return;
    }

    let has_direct_tbb_needed =
        stdout.lines().any(|l| l.contains("(NEEDED)") && l.contains("[libtbb.so.12]"));
    assert!(
        has_direct_tbb_needed,
        "readelf -d {exe} has no direct NEEDED libtbb.so.12 entry — \
         emit_tbb_pin_for_bins()'s forced --no-as-needed -l:libtbb.so.12 link-arg \
         may be missing or not taking effect.\n\nFull readelf -d output:\n{stdout}"
    );

    let runpath_line = stdout
        .lines()
        .find(|l| l.contains("(RUNPATH)") || l.contains("(RPATH)"))
        .unwrap_or_else(|| panic!("no RUNPATH/RPATH entry in readelf -d {exe}:\n{stdout}"));
    let dirs: Vec<&str> = runpath_line
        .split('[')
        .nth(1)
        .and_then(|s| s.split(']').next())
        .unwrap_or_else(|| panic!("could not parse RUNPATH/RPATH entry: {runpath_line}"))
        .split(':')
        .collect();
    assert_eq!(
        dirs.first().copied(),
        Some(TBB_PIN_DIR),
        "{TBB_PIN_DIR} must be FIRST in {exe}'s RUNPATH so its direct NEEDED \
         libtbb.so.12 resolves there ahead of any transitive edge, got: {dirs:?}"
    );
}

/// The system multiarch dir (the canonical build is scoped to
/// x86_64-unknown-linux-gnu).
const SYSTEM_LIB_DIR: &str = "/usr/lib/x86_64-linux-gnu";

/// (d) SYSTEM SONAME BINDING (tasks 10113, 8269); mirrors the reify-cli test
/// of the same shape, which carries the full rationale. Every direct
/// `(NEEDED)` soname of `reify-gui` that the system multiarch dir also
/// provides — libstdc++, libgcc_s and the GTK-facing libglib-2.0,
/// libgobject-2.0, libgio-2.0, libcairo, libgdk_pixbuf-2.0 and libdbus-1 —
/// must bind outside the deps prefix, except libtbb.so.12 (the tbb pin). The
/// system multiarch dir must precede the deps prefix in RUNPATH.
#[test]
fn reify_gui_binary_binds_system_sonames_outside_the_deps_prefix() {
    let exe = &reify_gui_exe();
    let Some(readelf) = readelf_d(exe) else {
        return;
    };
    let Some(gmsh) = needed_sonames(&readelf).find(|so| so.starts_with("libgmsh.so")) else {
        eprintln!("{exe} lacks a NEEDED libgmsh.so*; stub build — skipping");
        return;
    };
    let Some(ldd_out) = bare_ldd(exe) else {
        return;
    };
    let deps_dir = ldd_resolved_dir(&ldd_out, gmsh)
        .unwrap_or_else(|| panic!("bare ldd of {exe} does not resolve {gmsh}:\n{ldd_out}"));
    let system_dir = std::fs::canonicalize(SYSTEM_LIB_DIR)
        .unwrap_or_else(|e| panic!("canonicalize {SYSTEM_LIB_DIR}: {e}"));
    let runpath = runpath_entry(&readelf)
        .unwrap_or_else(|| panic!("no RUNPATH/RPATH entry in readelf -d {exe}:\n{readelf}"));

    let mut checked = Vec::new();
    let mut offenders = Vec::new();
    for soname in needed_sonames(&readelf) {
        if soname == "libtbb.so.12" || !system_dir.join(soname).exists() {
            continue;
        }
        let Some(dir) = ldd_resolved_dir(&ldd_out, soname) else {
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
        "no direct NEEDED soname of {exe} has a copy in {system_dir:?}; nothing to check.\n\n\
         Full readelf -d output:\n{readelf}"
    );
    assert!(
        offenders.is_empty(),
        "bare ldd of {exe} binds system-provided sonames from the deps prefix {deps_dir:?} \
         (where {gmsh} resolves):\n  {}\n\
         The deps prefix is a conda prefix that ships its own copies of system sonames; \
         system GTK/WebKit must not run on its glib, and the installer bundles one copy \
         for both binaries (#10113). {exe}'s RUNPATH is [{runpath}].\n\n\
         Full ldd output:\n{ldd_out}",
        offenders.join("\n  ")
    );

    let dirs: Vec<std::path::PathBuf> = runpath
        .split(':')
        .map(|dir| std::fs::canonicalize(dir).unwrap_or_else(|_| dir.into()))
        .collect();
    let rank = |dir: &std::path::Path| dirs.iter().position(|d| d == dir);
    let (system_rank, deps_rank) = (rank(&system_dir), rank(&deps_dir));
    assert!(
        system_rank.unwrap_or(dirs.len()) < deps_rank.unwrap_or(dirs.len()),
        "{exe}'s RUNPATH [{runpath}] must reach the system multiarch dir {system_dir:?} \
         (rank {system_rank:?}) before the deps prefix {deps_dir:?} (rank {deps_rank:?}). \
         gui/src-tauri/build.rs must call reify_build_utils::emit_system_lib_dir_for_bins \
         after emit_tbb_pin_for_bins and before its emit_rpath_for_bins calls."
    );
}
