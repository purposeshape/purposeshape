//! With a warm persistent cache, a changed option or geometry is never served a
//! stale entry (task #7052; the 2026-09-14 ruling's acceptance test: "runs both
//! against one --cache-dir and asserts the second is not a cache hit").
//!
//! `examples/fea_shell_flexure.ri` is shell-routed, so one solve persists two
//! entries: a `shell-extract::extract` and a `solver::elastic_static`. Each
//! variant edits the base once and runs against the cache the base warmed. It
//! must miss, and so persist, every entry its edit makes stale; a variant that
//! adds fewer was served one of the base's entries for different inputs.
//!
//! A thicker plate changes both the slab the extraction meshes and the solve,
//! so both entries are stale. An `ElasticOptions` edit makes only the solve's
//! entry stale: the extraction decodes only `ShellExtractOptions`, so a hit
//! there would be correct. Today the extraction's key folds its whole
//! `ElasticOptions` argument too, so those variants persist both entries; that
//! is over-keying the test allows but does not require.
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
    /// The base's entries this edit makes stale: the fewest new entries the
    /// variant may persist.
    stale_entries: usize,
}

const VARIANTS: [Variant; 3] = [
    Variant {
        name: "element_order_p2",
        from: "[mount], ElasticOptions()",
        to: "[mount], ElasticOptions(element_order: ElementOrder.P2)",
        stale_entries: 1,
    },
    Variant {
        name: "shell_force_on",
        from: "[mount], ElasticOptions()",
        to: "[mount], ElasticOptions(shell_force: ShellForce.On)",
        stale_entries: 1,
    },
    // 1.5 mm over the 10 mm min(length, width) is 0.15, still under the 0.2
    // shell threshold.
    Variant {
        name: "thicker_plate",
        from: "param height : Length = 1mm",
        to: "param height : Length = 1.5mm",
        stale_entries: ENTRIES_PER_SOLVE,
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

    for variant in &VARIANTS {
        let before = cache_entries(cache.path());
        let design = write_design(designs.path(), variant.name, &variant.apply(&base_source));
        eval(&design, cache.path(), sandbox.path());
        let added = cache_entries(cache.path()) - before;
        assert!(
            (variant.stale_entries..=ENTRIES_PER_SOLVE).contains(&added),
            "variant {} must miss and persist each of the {} entries its edit makes \
             stale, and at most {ENTRIES_PER_SOLVE}; it persisted {added}. Fewer means \
             it was served an entry persisted for other inputs",
            variant.name,
            variant.stale_entries,
        );
    }
}
