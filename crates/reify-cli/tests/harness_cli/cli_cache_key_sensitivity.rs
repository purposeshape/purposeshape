//! With a warm persistent cache, a changed option or geometry is never served a
//! stale entry (task #7052; the 2026-09-14 ruling's acceptance test: "runs both
//! against one --cache-dir and asserts the second is not a cache hit").
//!
//! `examples/fea_shell_flexure.ri` is shell-routed, so one solve persists two
//! entries: a `shell-extract::extract` and a `solver::elastic_static`. Each
//! variant edits the base once and runs against the cache the base warmed. It
//! must miss, and so persist, BOTH entries; a variant that adds fewer was served
//! one of the base's entries for different inputs.
//!
//! Rerunning the unchanged base is the control. It adds nothing, so the keys are
//! stable across processes and each variant's misses come from its edit.

use std::path::{Path, PathBuf};

use reify_eval::persistent_cache::ENGINE_VERSION_HASH;
use tempfile::tempdir;

use crate::common;

const BASE_EXAMPLE: &str = "fea_shell_flexure.ri";

/// Entries one shell-routed solve persists: `shell-extract::extract` and
/// `solver::elastic_static`.
const ENTRIES_PER_SOLVE: usize = 2;

/// One edit of the base source: `from` occurs exactly once and becomes `to`.
struct Variant {
    name: &'static str,
    from: &'static str,
    to: &'static str,
}

const VARIANTS: [Variant; 3] = [
    Variant {
        name: "element_order_p2",
        from: "[mount], ElasticOptions()",
        to: "[mount], ElasticOptions(element_order: ElementOrder.P2)",
    },
    Variant {
        name: "shell_force_on",
        from: "[mount], ElasticOptions()",
        to: "[mount], ElasticOptions(shell_force: ShellForce.On)",
    },
    // 1.5 mm over a 50 mm extent is 0.03, still under the 0.2 shell threshold.
    Variant {
        name: "thicker_plate",
        from: "param height : Length = 1mm",
        to: "param height : Length = 1.5mm",
    },
];

impl Variant {
    fn apply(&self, base: &str) -> String {
        assert_eq!(
            base.matches(self.from).count(),
            1,
            "variant {}: {BASE_EXAMPLE} must contain `{}` exactly once",
            self.name,
            self.from,
        );
        base.replacen(self.from, self.to, 1)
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

#[test]
fn a_changed_option_or_thickness_misses_every_warm_entry() {
    let base_source = std::fs::read_to_string(common::example_path(BASE_EXAMPLE))
        .unwrap_or_else(|e| panic!("examples/{BASE_EXAMPLE} must be readable: {e}"));
    let designs = tempdir().expect("designs tempdir must be creatable");
    let cache = tempdir().expect("cache tempdir must be creatable");
    // Throwaway $HOME/$XDG_CACHE_HOME; see `common::cache_eval_command`.
    let sandbox = tempdir().expect("sandbox tempdir must be creatable");

    let base = write_design(designs.path(), "base", &base_source);
    eval(&base, cache.path(), sandbox.path());
    assert_eq!(
        cache_entries(cache.path()),
        ENTRIES_PER_SOLVE,
        "the shell-routed base must persist a shell-extract::extract and a \
         solver::elastic_static entry",
    );

    eval(&base, cache.path(), sandbox.path());
    assert_eq!(
        cache_entries(cache.path()),
        ENTRIES_PER_SOLVE,
        "rerunning the unchanged base must hit both entries and persist none",
    );

    let mut expected = ENTRIES_PER_SOLVE;
    for variant in &VARIANTS {
        let design = write_design(designs.path(), variant.name, &variant.apply(&base_source));
        eval(&design, cache.path(), sandbox.path());
        expected += ENTRIES_PER_SOLVE;
        assert_eq!(
            cache_entries(cache.path()),
            expected,
            "variant {} must miss and persist both of its entries; fewer new entries \
             means it was served an entry persisted for other inputs",
            variant.name,
        );
    }
}
