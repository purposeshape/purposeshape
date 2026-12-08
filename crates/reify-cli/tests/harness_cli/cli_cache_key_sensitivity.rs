//! With a warm persistent cache, a changed option or geometry is never served a
//! stale entry (task #7052; the 2026-09-14 ruling's acceptance test: "runs both
//! against one --cache-dir and asserts the second is not a cache hit").
//!
//! Each scenario warms its own cache with a base example, then runs edits of it
//! against that cache. Every entry the base persists is stale under each of its
//! edits, so each edit must persist exactly as many new entries as the base did;
//! fewer means it was served an entry persisted for other inputs.
//!
//! - `fea_cantilever_smoke.ri` is Tet-routed (height / min(length, width) is
//!   1.0, over the 0.2 shell threshold), so its one entry is the solve, and an
//!   `ElasticOptions` edit must miss it.
//! - `fea_shell_flexure.ri` is shell-routed, so it persists an extraction and a
//!   solve entry, and a thicker plate must miss both.
//!
//! Each scenario reruns its unchanged base as a control. That adds nothing, so
//! the keys are stable across processes and each edit's misses come from the
//! edit.

use std::path::{Path, PathBuf};

use reify_eval::persistent_cache::ENGINE_VERSION_HASH;
use tempfile::tempdir;

use crate::common;

/// One edit of a base source: `from` occurs exactly once and becomes `to`.
struct Variant {
    name: &'static str,
    from: &'static str,
    to: &'static str,
}

impl Variant {
    fn apply(&self, example: &str, base: &str) -> String {
        assert_eq!(
            base.matches(self.from).count(),
            1,
            "variant {}: {example} must contain `{}` exactly once",
            self.name,
            self.from,
        );
        base.replacen(self.from, self.to, 1)
    }
}

#[test]
fn an_option_edit_misses_the_warm_solve_entry() {
    assert_each_variant_misses_every_warm_entry(
        "fea_cantilever_smoke.ri",
        &["solver::elastic_static"],
        &[
            Variant {
                name: "element_order_p2",
                from: "[mount], ElasticOptions()",
                to: "[mount], ElasticOptions(element_order: ElementOrder.P2)",
            },
            // Off, not On: On forces the shell route, which hard-errors on
            // this thick body.
            Variant {
                name: "shell_force_off",
                from: "[mount], ElasticOptions()",
                to: "[mount], ElasticOptions(shell_force: ShellForce.Off)",
            },
        ],
    );
}

#[test]
fn a_thicker_plate_misses_both_warm_entries() {
    assert_each_variant_misses_every_warm_entry(
        "fea_shell_flexure.ri",
        &["shell-extract::extract", "solver::elastic_static"],
        // 1.5 mm over the 10 mm min(length, width) is 0.15, still under the
        // 0.2 shell threshold.
        &[Variant {
            name: "thicker_plate",
            from: "param height : Length = 1mm",
            to: "param height : Length = 1.5mm",
        }],
    );
}

/// Warms a fresh cache with `example`, which must persist one entry per
/// `persisted_targets`, then requires each variant to persist that many anew.
fn assert_each_variant_misses_every_warm_entry(
    example: &str,
    persisted_targets: &[&str],
    variants: &[Variant],
) {
    let base_source = std::fs::read_to_string(common::example_path(example))
        .unwrap_or_else(|e| panic!("examples/{example} must be readable: {e}"));
    let designs = tempdir().expect("designs tempdir must be creatable");
    let cache = tempdir().expect("cache tempdir must be creatable");
    // Throwaway $HOME/$XDG_CACHE_HOME; see `common::cache_eval_command`.
    let sandbox = tempdir().expect("sandbox tempdir must be creatable");
    let entries_per_solve = persisted_targets.len();

    let base = write_design(designs.path(), "base", &base_source);
    eval(&base, cache.path(), sandbox.path());
    assert_eq!(
        cache_entries(cache.path()),
        entries_per_solve,
        "{example} must persist one entry for each of {persisted_targets:?}",
    );

    eval(&base, cache.path(), sandbox.path());
    assert_eq!(
        cache_entries(cache.path()),
        entries_per_solve,
        "rerunning the unchanged {example} must hit every entry and persist none",
    );

    for variant in variants {
        let before = cache_entries(cache.path());
        let design = write_design(
            designs.path(),
            variant.name,
            &variant.apply(example, &base_source),
        );
        eval(&design, cache.path(), sandbox.path());
        assert_eq!(
            cache_entries(cache.path()),
            before + entries_per_solve,
            "variant {} of {example} must miss and persist a new entry for each of \
             {persisted_targets:?}; fewer means it was served an entry persisted for \
             other inputs",
            variant.name,
        );
    }
}

fn write_design(dir: &Path, name: &str, source: &str) -> PathBuf {
    let path = dir.join(format!("{name}.ri"));
    std::fs::write(&path, source)
        .unwrap_or_else(|e| panic!("writing {} must succeed: {e}", path.display()));
    path
}

fn eval(design: &Path, cache: &Path, sandbox: &Path) {
    let out = common::cache_eval_command(design, cache, sandbox)
        .output()
        .unwrap_or_else(|e| panic!("reify eval {} must run: {e}", design.display()));
    assert!(
        out.status.success(),
        "reify eval {} must exit 0; stderr:\n{}",
        design.display(),
        String::from_utf8_lossy(&out.stderr),
    );
}

fn cache_entries(cache: &Path) -> usize {
    common::files_under(&cache.join(ENGINE_VERSION_HASH), common::is_cache_entry).len()
}
