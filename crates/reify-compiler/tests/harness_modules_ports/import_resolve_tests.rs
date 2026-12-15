//! Tests for import path → filesystem path resolution.

use std::fs;

use reify_compiler::module_dag::{ModuleResolver, dev_stdlib_root};
use reify_test_support::TempDir;

/// Panic-safe temp dir for this file's tests. Binding rules and the
/// `REIFY_KEEP_TEMP_DIRS` post-mortem knob: see
/// [`reify_test_support::prefixed_tempdir`].
fn test_dir(name: &str) -> TempDir {
    reify_test_support::prefixed_tempdir(&format!("reify_test-{name}-"))
}

// ── Step 13: Basic path resolution ────────────────────────────────

#[test]
fn resolve_refuses_std_imports_even_with_a_std_dir_in_the_project() {
    let guard = test_dir("resolve_std_refused");
    let dir = guard.path().to_path_buf();
    for std_dir in ["std", "stdlib"] {
        fs::create_dir_all(dir.join(std_dir)).unwrap();
        fs::write(dir.join(std_dir).join("math.ri"), "// std math module").unwrap();
    }

    let resolver = ModuleResolver::new(&dir);
    for path in ["std.math", "std"] {
        let err = resolver
            .resolve_import_path(path)
            .expect_err("a std-rooted path never resolves from the filesystem");
        assert!(
            err.message.contains(&format!("'{path}'")) && err.message.contains("embedded"),
            "the refusal names the path and the embedded stdlib, got: {}",
            err.message
        );
    }
}

#[test]
fn resolve_local_import_to_project_file() {
    let guard = test_dir("resolve_local");
    let dir = guard.path().to_path_buf();
    fs::write(dir.join("shapes.ri"), "// shapes module").unwrap();

    let resolver = ModuleResolver::new(&dir);
    let result = resolver.resolve_import_path("shapes");
    assert!(result.is_ok(), "expected Ok, got {:?}", result);
    assert_eq!(result.unwrap(), dir.join("shapes.ri"));
}

#[test]
fn resolve_nested_local_import() {
    let guard = test_dir("resolve_nested");
    let dir = guard.path().to_path_buf();
    let mylib = dir.join("mylib");
    fs::create_dir_all(&mylib).unwrap();
    fs::write(mylib.join("shapes.ri"), "// mylib.shapes").unwrap();

    let resolver = ModuleResolver::new(&dir);
    let result = resolver.resolve_import_path("mylib.shapes");
    assert!(result.is_ok(), "expected Ok, got {:?}", result);
    assert_eq!(result.unwrap(), mylib.join("shapes.ri"));
}

// ── Step 15: Missing module ───────────────────────────────────────

#[test]
fn resolve_missing_module_returns_error() {
    let guard = test_dir("resolve_missing");
    let dir = guard.path().to_path_buf();

    let resolver = ModuleResolver::new(&dir);
    let result = resolver.resolve_import_path("nonexistent.module");
    assert!(result.is_err());
    let err = result.unwrap_err();
    assert!(
        err.message.contains("not found"),
        "error should mention 'not found', got: {}",
        err.message
    );
}

// ── Step 17: Directory module (mod.ri) ────────────────────────────

#[test]
fn resolve_directory_module_via_mod_ri() {
    let guard = test_dir("resolve_dir_mod");
    let dir = guard.path().to_path_buf();
    let fasteners = dir.join("mechanical").join("fasteners");
    fs::create_dir_all(&fasteners).unwrap();
    fs::write(fasteners.join("mod.ri"), "// fasteners module").unwrap();

    let resolver = ModuleResolver::new(&dir);
    let result = resolver.resolve_import_path("mechanical.fasteners");
    assert!(result.is_ok(), "expected Ok, got {:?}", result);
    assert_eq!(result.unwrap(), fasteners.join("mod.ri"));
}

#[test]
fn resolve_prefers_file_over_directory() {
    let guard = test_dir("resolve_prefer_file");
    let dir = guard.path().to_path_buf();
    // Create both math.ri and math/mod.ri
    fs::write(dir.join("math.ri"), "// file module").unwrap();
    let math_dir = dir.join("math");
    fs::create_dir_all(&math_dir).unwrap();
    fs::write(math_dir.join("mod.ri"), "// dir module").unwrap();

    let resolver = ModuleResolver::new(&dir);
    let result = resolver.resolve_import_path("math");
    assert!(result.is_ok());
    // Should prefer file.ri over dir/mod.ri
    assert_eq!(result.unwrap(), dir.join("math.ri"));
}

// ── The dev-checkout stdlib sources ───────────────────────────────

/// A resolver rooted at `dev_stdlib_root` lands on the very source the
/// embedded stdlib was built from, which is what stdlib navigation relies on.
#[test]
fn dev_stdlib_root_of_this_checkout_holds_the_embedded_stdlib_sources() {
    let root = reify_test_support::workspace_root::workspace_root();
    let resolver = ModuleResolver::new(dev_stdlib_root(root));
    let path = resolver
        .resolve_import_path("units")
        .unwrap_or_else(|d| panic!("units did not resolve under the stdlib sources: {d:?}"));
    let on_disk = fs::read_to_string(&path)
        .unwrap_or_else(|e| panic!("units resolved to {path:?}, which is unreadable: {e}"));

    let embedded = reify_compiler::stdlib_loader::stdlib_sources()
        .into_iter()
        .find(|(name, _)| *name == "std.units")
        .map(|(_, source)| source)
        .expect("the embedded stdlib has a std.units source");
    assert!(
        on_disk == embedded,
        "{path:?} is not the source the embedded std.units was built from"
    );
}
