//! Tests for build.rs pure logic functions.
//!
//! Since build.rs is compiled as a standalone build script by cargo, its
//! functions cannot be `use`d by a test target. The historical workaround was
//! to HAND-COPY them here — and that is precisely how `#6992` shipped: a green
//! 1879-line suite exercising a private replica while the real build script
//! carried the defect.
//!
//! So the staleness primitives now live in ONE file, `../build_support.rs`,
//! and both `build.rs` and this test target `include!` it. A test that passes
//! here is a statement about the code cargo actually runs.
//!
//! Every build.rs function this file exercises comes from that shared file, so
//! redefining one here is a duplicate-definition compile error, not a silent
//! replica.
//!
//! DO NOT ASSERT ON build.rs's OR build_support.rs's SOURCE TEXT HERE. A
//! `contains("write_generation_stamps(")`-style scan is satisfied by a comment or a
//! commented-out line — delete the real call, keep its explanation above it,
//! and the test stays green — and its negative form pins one SPELLING, so
//! `rel.ends_with("parser.c")` reintroduces a defect that
//! `!contains("rel == \"src/parser.c\"")` was watching for.
//!
//! Routing such a scan through a comment-stripper (this file once owned one,
//! `find_bare_build_rs_violations`) was considered and REJECTED: it closes the
//! comment-satisfiability half and leaves the spelling-variance half — the
//! deeper of the two — exactly as open, while making the result look guarded.
//! Contracts about what build.rs DOES belong in
//! `tests/infra/test_tree_sitter_build_rs.sh`, whose subjects are runtime
//! values: the directives cargo actually captured in
//! `target/*/build/tree-sitter-reify-*/output`, the stamp bytes on disk after
//! a real `cargo build` (`#6992` review), and what the compiled build script
//! does when run without OUT_DIR. No test here reads source text, this file's
//! own included.
include!("../build_support.rs");

use std::path::Path;

/// The crate's build.rs path, used as a file every host can hash and to locate grammar.js.
const BUILD_RS: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/build.rs");

/// Creates base/src/ holding placeholders for every file a COMPLETED generate
/// leaves behind — all EXPECTED_OUTPUTS and all GENERATED_HEADERS — and returns
/// the src_dir path. Deduplicates setup across stamp/output tests.
fn make_populated_src_dir(base: &Path) -> std::path::PathBuf {
    let src_dir = base.join(GENERATED_DIR);
    for name in EXPECTED_OUTPUTS.iter().chain(GENERATED_HEADERS) {
        let path = src_dir.join(name);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, b"placeholder").unwrap();
    }
    src_dir
}

#[test]
fn test_all_three_outputs_verified() {
    let dir = tempfile::tempdir().unwrap();
    let src_dir = make_populated_src_dir(dir.path());
    assert_eq!(
        verify_outputs(&src_dir),
        Ok(()),
        "all files present should verify ok"
    );

    // Remove each file in turn: the error names exactly that file.
    for name in EXPECTED_OUTPUTS {
        let path = src_dir.join(name);
        std::fs::remove_file(&path).unwrap();
        let err = verify_outputs(&src_dir).unwrap_err();
        assert!(
            err.contains(name),
            "error should name the missing file '{}', got: {}",
            name,
            err
        );
        for present in EXPECTED_OUTPUTS.iter().filter(|p| *p != name) {
            assert!(
                !err.contains(present),
                "error must not name '{}', which is still present, got: {}",
                present,
                err
            );
        }
        std::fs::write(&path, b"placeholder").unwrap();
    }

    // Remove all of them: the error names every one.
    for name in EXPECTED_OUTPUTS {
        std::fs::remove_file(src_dir.join(name)).unwrap();
    }
    let err = verify_outputs(&src_dir).unwrap_err();
    for name in EXPECTED_OUTPUTS {
        assert!(
            err.contains(name),
            "error should name every missing file, '{}' absent from: {}",
            name,
            err
        );
    }
}

#[test]
fn test_verify_outputs_names_a_missing_generated_header() {
    let dir = tempfile::tempdir().unwrap();
    let src_dir = make_populated_src_dir(dir.path());
    assert_eq!(
        verify_outputs(&src_dir),
        Ok(()),
        "control: a completed generate must verify"
    );

    for header in GENERATED_HEADERS {
        let path = src_dir.join(header);
        std::fs::remove_file(&path).unwrap();
        let err = verify_outputs(&src_dir)
            .expect_err("a generate that left a header missing must not verify");
        assert!(
            err.contains(header),
            "error should name the missing header '{header}', got: {err}"
        );
        for present in EXPECTED_OUTPUTS {
            assert!(
                !err.contains(present),
                "error must not name '{present}', which is still present, got: {err}"
            );
        }
        std::fs::write(&path, b"placeholder").unwrap();
    }
}

#[test]
fn test_subprocess_timeout_kills_hung_process() {
    use std::time::Instant;

    let start = Instant::now();
    // Use 'sleep 30' to simulate a hung process, with 1s timeout.
    let result = run_with_timeout("sleep", &["30"], 1);
    let elapsed = start.elapsed();

    assert!(
        result.is_err(),
        "hung process should return error on timeout"
    );
    let err = result.unwrap_err();
    assert!(
        err.to_lowercase().contains("timeout") || err.to_lowercase().contains("timed out"),
        "error should mention timeout, got: {}",
        err
    );
    // Should complete within ~2s (1s timeout + overhead), not 30s.
    assert!(
        elapsed.as_secs() < 5,
        "should have killed hung process quickly, but took {:?}",
        elapsed
    );
}

/// Whether this test binary's own descriptor `fd` is /dev/null, compared by
/// device and inode exactly as the shell's `-ef` does. On /dev/null a
/// discarded child descriptor and an inherited one are the same file, so the
/// stdio probes below cannot tell them apart.
#[cfg(target_os = "linux")]
fn own_fd_is_dev_null(fd: u32) -> bool {
    use std::os::unix::fs::MetadataExt;
    match (
        std::fs::metadata(format!("/proc/self/fd/{fd}")),
        std::fs::metadata("/dev/null"),
    ) {
        (Ok(own), Ok(null)) => own.dev() == null.dev() && own.ino() == null.ino(),
        _ => false,
    }
}

#[test]
#[cfg(target_os = "linux")]
fn test_run_with_timeout_discards_child_stdout() {
    assert!(
        !own_fd_is_dev_null(1),
        "precondition: this test binary's own stdout is /dev/null, so a \
         discarded and an inherited child stdout are indistinguishable; rerun \
         without redirecting stdout to /dev/null"
    );
    let result = run_with_timeout(
        "sh",
        &[
            "-c",
            r#"[ /dev/fd/1 -ef /dev/null ] && ! [ /dev/fd/1 -ef "/proc/$PPID/fd/1" ]"#,
        ],
        10,
    );
    assert_eq!(
        result,
        Ok(()),
        "child stdout must be discarded (/dev/null, not the build script's own \
         stdout): cargo parses build-script stdout for `cargo:` directives, and a \
         pipe nobody drains can deadlock"
    );
}

#[test]
#[cfg(target_os = "linux")]
fn test_run_with_timeout_inherits_child_stderr() {
    assert!(
        !own_fd_is_dev_null(2),
        "precondition: this test binary's own stderr is /dev/null, so an \
         inherited and a discarded child stderr are indistinguishable; rerun \
         without redirecting stderr to /dev/null"
    );
    let result = run_with_timeout(
        "sh",
        &[
            "-c",
            r#"[ /dev/fd/2 -ef "/proc/$PPID/fd/2" ] && ! [ /dev/fd/2 -ef /dev/null ]"#,
        ],
        10,
    );
    assert_eq!(
        result,
        Ok(()),
        "child stderr must be the build script's own stderr, so `tree-sitter \
         generate` diagnostics stay visible"
    );
}

#[test]
fn test_run_with_timeout_reports_nonzero_exit_code() {
    let err = run_with_timeout("sh", &["-c", "exit 97"], 10).unwrap_err();
    assert!(
        err.contains("exit code 97"),
        "a failing child's error should carry its exit code 97, got: {}",
        err
    );
}

#[test]
fn test_run_with_timeout_reports_spawn_failure() {
    let missing = "reify-no-such-binary-8553";
    let err = run_with_timeout(missing, &[], 10).unwrap_err();
    assert!(
        err.contains(missing),
        "a spawn failure should name the binary '{}', got: {}",
        missing,
        err
    );
}

#[test]
fn test_stamp_path_is_profile_independent() {
    // The verdict depends only on the OUT_DIR it is asked about, so two profiles
    // holding the same generation agree on it, and both see a grammar change.
    if !hasher_available() {
        return;
    }
    let dir = tempfile::tempdir().unwrap();
    let key = fixture_key();
    let debug_out = dir.path().join("target/debug/build/out");
    let release_out = dir.path().join("target/release/build/out");
    let (debug_generated, debug_stamp) = make_current_out_dir(&debug_out, &key);
    let (release_generated, release_stamp) = make_current_out_dir(&release_out, &key);

    assert!(
        !needs_generate(Some(&key), &debug_stamp, &debug_generated),
        "debug profile: must NOT regenerate when its key stamp matches"
    );
    assert!(
        !needs_generate(Some(&key), &release_stamp, &release_generated),
        "release profile: must NOT regenerate when its key stamp matches"
    );

    let changed = generation_key(&"b".repeat(64), FIXTURE_CLI_VERSION);
    assert!(
        needs_generate(Some(&changed), &debug_stamp, &debug_generated),
        "debug profile: must regenerate after a grammar change"
    );
    assert!(
        needs_generate(Some(&changed), &release_stamp, &release_generated),
        "release profile: must regenerate after a grammar change"
    );
}

#[test]
fn test_stamp_shared_across_simulated_profiles() {
    // Stamp presence is per-OUT_DIR: one profile's key stamp vouches for nothing
    // in another's, until that profile writes its own.
    if !hasher_available() {
        return;
    }
    let dir = tempfile::tempdir().unwrap();
    let key = fixture_key();
    let out_dir_1 = dir.path().join("target/debug/build/out");
    let out_dir_2 = dir.path().join("target/release/build/out");
    let (generated_1, stamp_1) = make_current_out_dir(&out_dir_1, &key);
    let generated_2 = make_attested_generated_dir(&out_dir_2);
    let stamp_2 = out_dir_2.join(KEY_STAMP_NAME);

    assert!(
        !needs_generate(Some(&key), &stamp_1, &generated_1),
        "OUT_DIR_1: must NOT regenerate when its key stamp matches"
    );
    assert!(
        needs_generate(Some(&key), &stamp_2, &generated_2),
        "OUT_DIR_2: must regenerate while it has no key stamp"
    );

    write_generation_stamps(&generated_2, &stamp_2, &key);

    assert!(
        !needs_generate(Some(&key), &stamp_1, &generated_1),
        "OUT_DIR_1: still must NOT regenerate"
    );
    assert!(
        !needs_generate(Some(&key), &stamp_2, &generated_2),
        "OUT_DIR_2: must NOT regenerate once its own stamps are written"
    );
}

/// Returns true when running as root (UID 0). Used to skip tests that rely on
/// DAC permission enforcement, which root/CAP_DAC_OVERRIDE bypasses.
#[cfg(unix)]
fn is_root() -> bool {
    // SAFETY: libc::getuid() is a trivial POSIX syscall. libc provides a
    // well-audited, platform-tested binding — uid_t maps to u32 on Linux/macOS/BSD.
    unsafe { libc::getuid() == 0 }
}

/// RAII guard that unconditionally restores write permissions on drop.
/// Prevents temp-directory leaks when assertions panic between
/// set_readonly(true) and the manual permission restore.
struct ReadonlyGuard {
    path: std::path::PathBuf,
}

impl ReadonlyGuard {
    fn new(path: std::path::PathBuf) -> Self {
        Self { path }
    }
}

impl Drop for ReadonlyGuard {
    fn drop(&mut self) {
        if let Ok(meta) = std::fs::metadata(&self.path) {
            let mut perms = meta.permissions();
            #[allow(clippy::permissions_set_readonly_false)]
            perms.set_readonly(false);
            if let Err(e) = std::fs::set_permissions(&self.path, perms) {
                eprintln!(
                    "warning: ReadonlyGuard failed to restore permissions on {}: {}",
                    self.path.display(),
                    e
                );
            }
        }
    }
}

#[test]
#[cfg(unix)] // set_readonly(true) on a directory only prevents file creation on Unix (POSIX);
// on Windows the readonly attribute does NOT block creating files within the directory.
fn test_readonly_guard_restores_on_drop() {
    if is_root() {
        eprintln!("skipping: test requires non-root user (root bypasses DAC permissions)");
        return;
    }
    // Verify that ReadonlyGuard's Drop impl restores write permissions.
    let dir = tempfile::tempdir().unwrap();
    let subdir = dir.path().join("guarded");
    std::fs::create_dir_all(&subdir).unwrap();

    // Make the directory read-only
    let mut perms = std::fs::metadata(&subdir).unwrap().permissions();
    perms.set_readonly(true);
    std::fs::set_permissions(&subdir, perms).unwrap();

    // Guard takes ownership of the path and restores permissions on drop
    {
        let _guard = ReadonlyGuard::new(subdir.clone());
        // While guard is alive, directory is still read-only
        assert!(
            std::fs::File::create(subdir.join("probe_while_guarded.txt")).is_err(),
            "directory should still be read-only while guard is alive"
        );
    }
    // After guard is dropped, directory should be writable again
    std::fs::File::create(subdir.join("probe_after_drop.txt"))
        .expect("directory should be writable after ReadonlyGuard is dropped");
}

// ── Generated-output manifest primitives (`#6992`) ───────────────────────────
//
// The three stamps in this pipeline used to attest only `grammar.js`:
// `src/.grammar_hash.stamp` and `$OUT_DIR/grammar_hash.stamp` both said "the
// grammar hashes to X" and then let a merely-EXISTING `src/parser.c` ride along
// on that claim. A merge that restores an older grammar.js beside a parser.c
// generated from a newer one therefore produces a stamp that actively vouches
// for the wrong parser, and the mtime heuristic that was supposed to catch it
// is erased by warm-lane seeding (every file in this lane is stamped
// `Jan 1 2020`, so `output_mtime > stamp_mtime` is universally false).
//
// The cure is a manifest that names the generated outputs by CONTENT. These
// tests drive the shared primitives from `build_support.rs` — the same code
// `build.rs` runs — never a replica.

/// True when this host can hash at all.
///
/// Mirrors `sha256_of`'s three-outcome contract: `Ok(None)` is the host-wide
/// "no sha256sum and no shasum" fact, and every manifest assertion below is
/// vacuous there. Skipping is the honest response — a panic would report an
/// environment gap as a defect.
fn hasher_available() -> bool {
    matches!(sha256_of(BUILD_RS), Ok(Some(_)))
}

/// Render a manifest naming `rels` inside `src_dir`, hashing each from disk.
///
/// Deliberately hashes the REAL bytes rather than accepting a caller-supplied
/// digest: a fixture that can mint an arbitrary hash proves nothing about the
/// predicate under test.
fn render_manifest_for(src_dir: &Path, rels: &[&str]) -> String {
    let mut entries: Vec<(String, String)> = Vec::new();
    for rel in rels {
        let hash = sha256_of_path(&src_dir.join(rel))
            .expect("fixture file must hash")
            .expect("hasher_available() was checked first");
        entries.push((hash, (*rel).to_string()));
    }
    outputs_manifest_render(&entries)
}

/// `src_dir/.generated_outputs.stamp` path — the sibling stamp under test.
fn outputs_stamp_of(src_dir: &Path) -> std::path::PathBuf {
    src_dir.join(OUTPUTS_STAMP_NAME)
}

#[test]
fn test_outputs_manifest_render_is_sorted_and_byte_shaped() {
    // The format is REUSED from write_inputs_stamp (build_support.rs) verbatim:
    // "<hash>  <relpath>\n" lines, sorted by relpath, two spaces. Both the
    // Rust and the shell halves parse it, so the bytes are the contract.
    let rendered = outputs_manifest_render(&[
        ("cccc".to_string(), "parser.c".to_string()),
        ("aaaa".to_string(), "grammar.json".to_string()),
        ("bbbb".to_string(), "node-types.json".to_string()),
    ]);
    assert_eq!(
        rendered, "aaaa  grammar.json\nbbbb  node-types.json\ncccc  parser.c\n",
        "manifest must be sorted by relpath and use the two-space separator"
    );
}

#[test]
fn test_outputs_manifest_parse_round_trips_render() {
    let entries = vec![
        ("aaaa".to_string(), "grammar.json".to_string()),
        ("bbbb".to_string(), "node-types.json".to_string()),
        ("cccc".to_string(), "parser.c".to_string()),
    ];
    let parsed = outputs_manifest_parse(&outputs_manifest_render(&entries))
        .expect("a rendered manifest must parse");
    assert_eq!(parsed, entries, "render -> parse must be lossless");
}

#[test]
fn test_outputs_manifest_matches_true_for_untouched_outputs() {
    // (a) The legitimate fast path: a manifest minted from the outputs on disk
    // must verify against those same outputs. Without this, the fix would be a
    // permanent regeneration loop rather than a staleness detector.
    if !hasher_available() {
        return;
    }
    let dir = tempfile::tempdir().unwrap();
    let src_dir = make_populated_src_dir(dir.path());
    std::fs::write(
        outputs_stamp_of(&src_dir),
        render_manifest_for(&src_dir, EXPECTED_OUTPUTS),
    )
    .unwrap();

    assert!(
        outputs_manifest_matches(&outputs_stamp_of(&src_dir), &src_dir),
        "a manifest minted from these exact bytes must verify"
    );
}

#[test]
fn test_outputs_manifest_matches_false_after_one_byte_mutation() {
    // (b) THE DEFECT, reduced to one byte: parser.c no longer matches what the
    // manifest recorded. Content is the only signal that survives warm-lane
    // mtime normalization, so this is the assertion the whole task rests on.
    if !hasher_available() {
        return;
    }
    let dir = tempfile::tempdir().unwrap();
    let src_dir = make_populated_src_dir(dir.path());
    std::fs::write(
        outputs_stamp_of(&src_dir),
        render_manifest_for(&src_dir, EXPECTED_OUTPUTS),
    )
    .unwrap();

    let parser = src_dir.join("parser.c");
    let mut bytes = std::fs::read(&parser).unwrap();
    bytes[0] ^= 0x01;
    std::fs::write(&parser, &bytes).unwrap();

    assert!(
        !outputs_manifest_matches(&outputs_stamp_of(&src_dir), &src_dir),
        "a single mutated byte in parser.c must invalidate the manifest"
    );
}

#[test]
fn test_outputs_manifest_matches_false_when_manifest_missing() {
    // (c) No manifest is UNPROVEN, and unproven must read as stale. The old
    // code treated the absence of evidence as evidence of freshness.
    if !hasher_available() {
        return;
    }
    let dir = tempfile::tempdir().unwrap();
    let src_dir = make_populated_src_dir(dir.path());
    assert!(
        !outputs_manifest_matches(&outputs_stamp_of(&src_dir), &src_dir),
        "an absent manifest must never vouch for the outputs beside it"
    );
}

#[test]
fn test_outputs_manifest_matches_false_when_an_expected_output_is_unlisted() {
    // (d) A manifest covering 2 of the 3 outputs attests nothing about the
    // third — so it must not verify. A per-entry loop with no set check would
    // pass here, which is exactly the hole being closed.
    if !hasher_available() {
        return;
    }
    let dir = tempfile::tempdir().unwrap();
    let src_dir = make_populated_src_dir(dir.path());
    std::fs::write(
        outputs_stamp_of(&src_dir),
        render_manifest_for(&src_dir, &["grammar.json", "node-types.json"]),
    )
    .unwrap();

    assert!(
        !outputs_manifest_matches(&outputs_stamp_of(&src_dir), &src_dir),
        "a manifest that omits parser.c must not verify the output set"
    );
}

#[test]
fn test_outputs_manifest_matches_false_on_unexpected_relpath() {
    // (e) The other half of the set check: an entry outside EXPECTED_OUTPUTS
    // means the manifest describes a different output set than the one this
    // build script produces, so it cannot be trusted for this one.
    if !hasher_available() {
        return;
    }
    let dir = tempfile::tempdir().unwrap();
    let src_dir = make_populated_src_dir(dir.path());
    std::fs::write(src_dir.join("stowaway.c"), b"placeholder").unwrap();

    let mut rels: Vec<&str> = EXPECTED_OUTPUTS.to_vec();
    rels.push("stowaway.c");
    std::fs::write(
        outputs_stamp_of(&src_dir),
        render_manifest_for(&src_dir, &rels),
    )
    .unwrap();

    assert!(
        !outputs_manifest_matches(&outputs_stamp_of(&src_dir), &src_dir),
        "a manifest naming a file outside EXPECTED_OUTPUTS must not verify"
    );
}

#[test]
fn test_outputs_manifest_matches_false_on_malformed_line_without_panicking() {
    // (f) A truncated write (killed generate, full disk) must produce a plain
    // FALSE, never a panic: this predicate runs inside a build script, where a
    // panic is a hard build failure rather than a recoverable regeneration.
    if !hasher_available() {
        return;
    }
    for corrupt in [
        "not-a-manifest-line\n",
        "deadbeef\n",
        "deadbeef parser.c\n",
        "  parser.c\n",
        "deadbeef  \n",
    ] {
        let dir = tempfile::tempdir().unwrap();
        let src_dir = make_populated_src_dir(dir.path());
        std::fs::write(outputs_stamp_of(&src_dir), corrupt).unwrap();
        assert!(
            !outputs_manifest_matches(&outputs_stamp_of(&src_dir), &src_dir),
            "malformed manifest {:?} must read as stale, not as current",
            corrupt
        );
        assert!(
            outputs_manifest_parse(corrupt).is_none(),
            "malformed manifest {:?} must fail to parse rather than panic",
            corrupt
        );
    }
}

#[test]
fn test_outputs_manifest_matches_false_on_empty_manifest() {
    // (g) An empty file is the classic crash-mid-write residue: created by the
    // open, never filled. It names no outputs, so it proves nothing.
    if !hasher_available() {
        return;
    }
    let dir = tempfile::tempdir().unwrap();
    let src_dir = make_populated_src_dir(dir.path());
    std::fs::write(outputs_stamp_of(&src_dir), "").unwrap();

    assert!(
        !outputs_manifest_matches(&outputs_stamp_of(&src_dir), &src_dir),
        "an empty manifest must not verify the outputs beside it"
    );
}

// ── Generation into OUT_DIR (`#9896`) ────────────────────────────────────────
//
// build.rs generates into `$OUT_DIR/src` and compiles from there, so every
// generated source lives beside the archive it becomes. `needs_generate` is the
// one predicate deciding whether that directory holds what this build script
// would generate: its outputs, its headers, a parser at the pinned ABI, a
// manifest matching those bytes, and a key stamp naming the grammar and CLI.

/// A CLI version line for fixture keys.
const FIXTURE_CLI_VERSION: &str = "tree-sitter 0.26.8 (fixture)";

/// A key for a grammar whose sha256 is all `a`s, generated by the fixture CLI.
fn fixture_key() -> String {
    generation_key(&"a".repeat(64), FIXTURE_CLI_VERSION)
}

/// A `parser.c` body declaring `abi` the way `tree-sitter generate` does.
fn parser_c_declaring(abi: &str) -> String {
    format!(
        "#include \"tree_sitter/parser.h\"\n\n#define LANGUAGE_VERSION {abi}\n#define STATE_COUNT 1\n"
    )
}

/// An ABI the runtime is not pinned to: the one after it.
fn unpinned_abi() -> String {
    let pinned: u32 = GENERATED_PARSER_ABI.parse().unwrap();
    (pinned + 1).to_string()
}

/// `make_populated_src_dir` with a parser.c at the pinned ABI, and no stamps.
fn make_pinned_generated_dir(out_dir: &Path) -> std::path::PathBuf {
    let generated = make_populated_src_dir(out_dir);
    std::fs::write(
        generated.join("parser.c"),
        parser_c_declaring(GENERATED_PARSER_ABI),
    )
    .unwrap();
    generated
}

/// `make_pinned_generated_dir` plus the `.generated_outputs.stamp` attesting its
/// bytes: what a completed generate leaves, minus the key stamp.
///
/// Callers must gate on `hasher_available()` first, since the manifest needs a
/// hasher.
fn make_attested_generated_dir(out_dir: &Path) -> std::path::PathBuf {
    let generated = make_pinned_generated_dir(out_dir);
    std::fs::write(
        outputs_stamp_of(&generated),
        render_manifest_for(&generated, EXPECTED_OUTPUTS),
    )
    .unwrap();
    generated
}

/// The fully consistent OUT_DIR: an attested generated dir, and a key stamp
/// holding exactly `key`. Returns `(generated_dir, key_stamp)`.
fn make_current_out_dir(out_dir: &Path, key: &str) -> (std::path::PathBuf, std::path::PathBuf) {
    let generated = make_attested_generated_dir(out_dir);
    let key_stamp = out_dir.join(KEY_STAMP_NAME);
    std::fs::write(&key_stamp, key).unwrap();
    (generated, key_stamp)
}

#[test]
fn test_needs_generate_false_in_the_fully_consistent_state() {
    // A fix that always regenerates would be a different bug, not a cure.
    if !hasher_available() {
        return;
    }
    let dir = tempfile::tempdir().unwrap();
    let key = fixture_key();
    let (generated, key_stamp) = make_current_out_dir(dir.path(), &key);
    assert!(
        !needs_generate(Some(&key), &key_stamp, &generated),
        "must NOT regenerate when the outputs, headers, ABI, manifest and key stamp all agree"
    );
}

#[test]
fn test_needs_generate_true_without_a_key() {
    // No hasher or no CLI means the key is unknowable, and an unknowable key
    // can vouch for nothing.
    if !hasher_available() {
        return;
    }
    let dir = tempfile::tempdir().unwrap();
    let key = fixture_key();
    let (generated, key_stamp) = make_current_out_dir(dir.path(), &key);
    assert!(
        needs_generate(None, &key_stamp, &generated),
        "an unknowable key must regenerate, even over a fully consistent dir"
    );
}

#[test]
fn test_needs_generate_true_when_the_key_stamp_disagrees() {
    if !hasher_available() {
        return;
    }
    let sha = "a".repeat(64);
    let key = generation_key(&sha, FIXTURE_CLI_VERSION);
    let cases: [(&str, Option<String>); 3] = [
        ("an absent key stamp", None),
        (
            "a key stamp from another grammar",
            Some(generation_key(&"b".repeat(64), FIXTURE_CLI_VERSION)),
        ),
        (
            "a key stamp from another CLI version",
            Some(generation_key(&sha, "tree-sitter 0.0.0 (other)")),
        ),
    ];
    for (label, recorded) in cases {
        let dir = tempfile::tempdir().unwrap();
        let (generated, key_stamp) = make_current_out_dir(dir.path(), &key);
        match recorded {
            None => std::fs::remove_file(&key_stamp).unwrap(),
            Some(text) => std::fs::write(&key_stamp, text).unwrap(),
        }
        assert!(
            needs_generate(Some(&key), &key_stamp, &generated),
            "must regenerate over {label}"
        );
    }
}

#[test]
fn test_needs_generate_true_when_a_generated_file_is_missing() {
    if !hasher_available() {
        return;
    }
    let key = fixture_key();
    for victim in EXPECTED_OUTPUTS.iter().chain(GENERATED_HEADERS) {
        let dir = tempfile::tempdir().unwrap();
        let (generated, key_stamp) = make_current_out_dir(dir.path(), &key);
        std::fs::remove_file(generated.join(victim)).unwrap();
        assert!(
            needs_generate(Some(&key), &key_stamp, &generated),
            "must regenerate when {victim} is missing"
        );
    }
}

#[test]
fn test_needs_generate_true_when_an_output_contradicts_its_manifest() {
    // The last byte, so parser.c's LANGUAGE_VERSION line stays intact and only
    // the manifest can see the change.
    if !hasher_available() {
        return;
    }
    let key = fixture_key();
    for victim in EXPECTED_OUTPUTS {
        let dir = tempfile::tempdir().unwrap();
        let (generated, key_stamp) = make_current_out_dir(dir.path(), &key);
        let path = generated.join(victim);
        let mut bytes = std::fs::read(&path).unwrap();
        *bytes.last_mut().unwrap() ^= 0x01;
        std::fs::write(&path, &bytes).unwrap();
        assert!(
            needs_generate(Some(&key), &key_stamp, &generated),
            "must regenerate when {victim} differs from its manifest by one byte"
        );
    }
}

#[test]
fn test_needs_generate_true_when_the_outputs_manifest_is_absent() {
    if !hasher_available() {
        return;
    }
    let dir = tempfile::tempdir().unwrap();
    let key = fixture_key();
    let (generated, key_stamp) = make_current_out_dir(dir.path(), &key);
    std::fs::remove_file(outputs_stamp_of(&generated)).unwrap();
    assert!(
        needs_generate(Some(&key), &key_stamp, &generated),
        "an absent outputs manifest must force regeneration"
    );
}

#[test]
fn test_needs_generate_true_for_a_consistent_parser_at_another_abi() {
    // Task 9727's state: a parser generated before the ABI pin, behind a
    // manifest and key stamp that match it. Only the ABI check can see it.
    if !hasher_available() {
        return;
    }
    let dir = tempfile::tempdir().unwrap();
    let key = fixture_key();
    let generated = make_populated_src_dir(dir.path());
    std::fs::write(
        generated.join("parser.c"),
        parser_c_declaring(&unpinned_abi()),
    )
    .unwrap();
    let key_stamp = dir.path().join(KEY_STAMP_NAME);
    write_generation_stamps(&generated, &key_stamp, &key);

    assert!(
        outputs_manifest_matches(&outputs_stamp_of(&generated), &generated),
        "precondition: the manifest must match the unpinned parser"
    );
    assert_eq!(
        std::fs::read_to_string(&key_stamp).unwrap(),
        key,
        "precondition: the key stamp must hold the current key"
    );
    assert!(
        needs_generate(Some(&key), &key_stamp, &generated),
        "a parser at ABI {} must regenerate, the runtime loads only ABI {}",
        unpinned_abi(),
        GENERATED_PARSER_ABI
    );
}

#[test]
fn test_generation_key_names_both_the_grammar_and_the_cli() {
    let a = "a".repeat(64);
    let b = "b".repeat(64);
    assert_ne!(
        generation_key(&a, "tree-sitter 0.26.8"),
        generation_key(&a, "tree-sitter 0.27.0"),
        "a CLI upgrade alone must change the key"
    );
    assert_ne!(
        generation_key(&a, FIXTURE_CLI_VERSION),
        generation_key(&b, FIXTURE_CLI_VERSION),
        "a grammar change alone must change the key"
    );
}

#[test]
fn test_attested_grammar_sha_round_trips_a_written_key() {
    if !hasher_available() {
        return;
    }
    let dir = tempfile::tempdir().unwrap();
    let generated = make_attested_generated_dir(dir.path());
    let key_stamp = dir.path().join(KEY_STAMP_NAME);
    let sha = "0123456789abcdef".repeat(4);
    write_generation_stamps(
        &generated,
        &key_stamp,
        &generation_key(&sha, FIXTURE_CLI_VERSION),
    );
    assert_eq!(
        attested_grammar_sha(&key_stamp),
        Some(sha),
        "the grammar sha must read back from a key stamp write_generation_stamps wrote"
    );
}

#[test]
fn test_attested_grammar_sha_is_none_for_an_absent_or_malformed_stamp() {
    let dir = tempfile::tempdir().unwrap();
    let key_stamp = dir.path().join(KEY_STAMP_NAME);
    assert_eq!(
        attested_grammar_sha(&key_stamp),
        None,
        "an absent key stamp attests no grammar"
    );
    for malformed in [
        String::new(),
        format!("deadbeef\n{FIXTURE_CLI_VERSION}\n"),
        format!("{}\n{FIXTURE_CLI_VERSION}\n", "a".repeat(63)),
        format!("{}\n{FIXTURE_CLI_VERSION}\n", "a".repeat(65)),
        format!("{}g\n{FIXTURE_CLI_VERSION}\n", "a".repeat(63)),
        format!("{}\n{FIXTURE_CLI_VERSION}\n", "A".repeat(64)),
    ] {
        std::fs::write(&key_stamp, &malformed).unwrap();
        assert_eq!(
            attested_grammar_sha(&key_stamp),
            None,
            "a first line that is not 64 lowercase hex attests no grammar: {malformed:?}"
        );
    }
}

#[test]
fn test_parser_has_pinned_abi_reads_the_language_version_define() {
    let dir = tempfile::tempdir().unwrap();
    let parser = dir.path().join("parser.c");

    std::fs::write(&parser, parser_c_declaring(GENERATED_PARSER_ABI)).unwrap();
    assert!(
        parser_has_pinned_abi(&parser),
        "a parser declaring LANGUAGE_VERSION {GENERATED_PARSER_ABI} is pinned"
    );

    std::fs::write(&parser, parser_c_declaring(&unpinned_abi())).unwrap();
    assert!(
        !parser_has_pinned_abi(&parser),
        "a parser declaring LANGUAGE_VERSION {} is not pinned",
        unpinned_abi()
    );

    std::fs::write(&parser, "#include \"tree_sitter/parser.h\"\n").unwrap();
    assert!(
        !parser_has_pinned_abi(&parser),
        "a parser with no LANGUAGE_VERSION define is not pinned"
    );

    std::fs::remove_file(&parser).unwrap();
    assert!(
        !parser_has_pinned_abi(&parser),
        "an absent parser is not pinned"
    );
}

#[test]
fn test_generation_stamps_converge_in_one_write() {
    // Replaces the old "one bounded extra run" pin: build.rs watches nothing it
    // writes, so the stamps one regeneration writes must settle the predicate.
    if !hasher_available() {
        return;
    }
    let dir = tempfile::tempdir().unwrap();
    let key = fixture_key();
    let generated = make_pinned_generated_dir(dir.path());
    let key_stamp = dir.path().join(KEY_STAMP_NAME);

    assert!(
        needs_generate(Some(&key), &key_stamp, &generated),
        "round 1 must want a regeneration, or the rounds after it prove nothing"
    );

    write_generation_stamps(&generated, &key_stamp, &key);

    assert!(
        outputs_manifest_matches(&outputs_stamp_of(&generated), &generated),
        "the written .generated_outputs.stamp must describe the outputs on disk"
    );
    assert_eq!(
        std::fs::read_to_string(&key_stamp).unwrap(),
        key,
        "the key stamp must hold exactly the key"
    );
    for round in 2..=3 {
        assert!(
            !needs_generate(Some(&key), &key_stamp, &generated),
            "round {round}: the stamps one regeneration writes must settle the predicate"
        );
    }
}

#[test]
fn test_generation_stamps_write_neither_stamp_when_an_output_will_not_hash() {
    if !hasher_available() {
        return;
    }
    let dir = tempfile::tempdir().unwrap();
    let generated = make_pinned_generated_dir(dir.path());
    std::fs::remove_file(generated.join("grammar.json")).unwrap();
    let key_stamp = dir.path().join(KEY_STAMP_NAME);

    write_generation_stamps(&generated, &key_stamp, &fixture_key());

    assert!(
        !key_stamp.exists(),
        "no key stamp may vouch for outputs the manifest could not describe"
    );
    assert!(
        !outputs_stamp_of(&generated).exists(),
        "no partial manifest may be written"
    );
}

#[test]
fn test_inputs_stamp_attests_the_grammar_the_key_names() {
    // The inputs stamp must describe the grammar that produced the compiled
    // parser.c, which is the one the key stamp names, not whatever grammar.js
    // holds when the stamp is written.
    if !hasher_available() {
        return;
    }
    let dir = tempfile::tempdir().unwrap();
    let out_dir = dir.path();
    let generating_grammar = out_dir.join("generating-grammar.js");
    std::fs::write(
        &generating_grammar,
        b"module.exports = grammar({name: 'generated_from'});",
    )
    .unwrap();
    let recorded_sha = sha256_of_path(&generating_grammar).unwrap().unwrap();
    let crate_grammar = Path::new(BUILD_RS).with_file_name("grammar.js");
    assert_ne!(
        Some(recorded_sha.clone()),
        sha256_of_path(&crate_grammar).unwrap(),
        "precondition: the recorded sha must differ from the grammar.js on disk"
    );

    let key_stamp = out_dir.join(KEY_STAMP_NAME);
    std::fs::write(
        &key_stamp,
        generation_key(&recorded_sha, FIXTURE_CLI_VERSION),
    )
    .unwrap();
    let scanner_copy = out_dir.join(GENERATED_DIR).join("scanner.c");
    std::fs::create_dir_all(scanner_copy.parent().unwrap()).unwrap();
    std::fs::write(&scanner_copy, b"/* scanner fixture */\n").unwrap();
    let scanner_sha = sha256_of_path(&scanner_copy).unwrap().unwrap();

    write_inputs_stamp(out_dir, &key_stamp, &scanner_copy);

    assert_eq!(
        std::fs::read_to_string(out_dir.join(INPUTS_STAMP_NAME)).unwrap(),
        outputs_manifest_render(&[
            (recorded_sha, "grammar.js".to_string()),
            (scanner_sha, "src/scanner.c".to_string()),
        ]),
        "the inputs stamp must name the key stamp's grammar sha and the compiled scanner copy"
    );
}

#[test]
fn test_inputs_stamp_is_removed_without_a_key_stamp() {
    // Without a key stamp the compiled sources are unproven, and a stamp left
    // in place would attest bytes this build may not have compiled.
    if !hasher_available() {
        return;
    }
    let dir = tempfile::tempdir().unwrap();
    let out_dir = dir.path();
    let stamp = out_dir.join(INPUTS_STAMP_NAME);
    std::fs::write(&stamp, "stale  grammar.js\n").unwrap();
    let scanner_copy = out_dir.join(GENERATED_DIR).join("scanner.c");
    std::fs::create_dir_all(scanner_copy.parent().unwrap()).unwrap();
    std::fs::write(&scanner_copy, b"/* scanner fixture */\n").unwrap();

    write_inputs_stamp(out_dir, &out_dir.join(KEY_STAMP_NAME), &scanner_copy);

    assert!(
        !stamp.exists(),
        "with no key stamp, no inputs stamp may remain"
    );
}

#[test]
#[cfg(unix)] // mode 000 makes the scanner copy unreadable only under Unix DAC
fn test_inputs_stamp_is_removed_not_unavailable_when_the_scanner_will_not_hash() {
    // A hasher on PATH that fails on THIS file is a per-file fact, not the
    // host-wide no-hasher one, so it must remove the stamp and never mint the
    // UNAVAILABLE sentinel (#5629).
    if is_root() {
        eprintln!("skipping: test requires non-root user (root bypasses DAC permissions)");
        return;
    }
    if !hasher_available() {
        return;
    }
    use std::os::unix::fs::PermissionsExt;
    let dir = tempfile::tempdir().unwrap();
    let out_dir = dir.path();
    let key_stamp = out_dir.join(KEY_STAMP_NAME);
    std::fs::write(
        &key_stamp,
        generation_key(&"0".repeat(64), FIXTURE_CLI_VERSION),
    )
    .unwrap();
    let stamp = out_dir.join(INPUTS_STAMP_NAME);
    std::fs::write(&stamp, "stale  grammar.js\n").unwrap();
    let scanner_copy = out_dir.join(GENERATED_DIR).join("scanner.c");
    std::fs::create_dir_all(scanner_copy.parent().unwrap()).unwrap();
    std::fs::write(&scanner_copy, b"/* scanner fixture */\n").unwrap();
    std::fs::set_permissions(&scanner_copy, std::fs::Permissions::from_mode(0o000)).unwrap();

    write_inputs_stamp(out_dir, &key_stamp, &scanner_copy);

    assert!(
        !stamp.exists(),
        "an unhashable scanner copy must remove the inputs stamp, found: {:?}",
        std::fs::read_to_string(&stamp).ok()
    );
}

/// Write `body` to `path` with mode 0755.
#[cfg(unix)]
fn write_executable(path: &Path, body: &str) {
    use std::os::unix::fs::PermissionsExt;
    std::fs::write(path, body).unwrap();
    std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o755)).unwrap();
}

/// Block until `path` can be exec'd.
///
/// A fork by another test thread while this one held the script open for
/// writing makes the first exec fail with ETXTBSY. Once one exec gets past
/// that, no writer descriptor remains anywhere.
#[cfg(unix)]
fn wait_until_executable(path: &Path) {
    for _ in 0..100 {
        match std::process::Command::new(path)
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .status()
        {
            Err(e) if e.raw_os_error() == Some(libc::ETXTBSY) => {
                std::thread::sleep(std::time::Duration::from_millis(10));
            }
            _ => return,
        }
    }
    panic!("{} stayed busy (ETXTBSY)", path.display());
}

#[test]
#[cfg(unix)] // the fixture CLIs are shell scripts made executable by mode bits
fn test_cli_version_returns_the_trimmed_version_line() {
    if is_root() {
        eprintln!("skipping: test requires non-root user (root bypasses DAC permissions)");
        return;
    }
    let dir = tempfile::tempdir().unwrap();
    let cli = dir.path().join("tree-sitter");
    write_executable(&cli, "#!/bin/sh\necho 'tree-sitter 9.9.9-fixture'\n");
    wait_until_executable(&cli);
    assert_eq!(
        cli_version(&cli),
        Some("tree-sitter 9.9.9-fixture".to_string()),
        "cli_version must return the CLI's trimmed --version stdout"
    );

    let failing = dir.path().join("failing");
    write_executable(
        &failing,
        "#!/bin/sh\necho 'tree-sitter 9.9.9-fixture'\nexit 1\n",
    );
    wait_until_executable(&failing);
    assert_eq!(
        cli_version(&failing),
        None,
        "a CLI whose --version fails reports no version"
    );

    assert_eq!(
        cli_version(&dir.path().join("absent")),
        None,
        "a nonexistent CLI reports no version"
    );
}
