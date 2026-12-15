//! How a test file of the second output compiles a program of more than one
//! file. Only the files that compile one include it (by `#[path]`).

use reify_eval_source::SourceOutput;

use crate::common::accepted;

/// The second output of `main`, compiled as the entry file `main.ri` of a
/// fresh directory that holds each `(file name, source)` of `imported`
/// beside it.
pub fn accepted_with_imports(main: &str, imported: &[(&str, &str)]) -> SourceOutput {
    let dir = tempfile::tempdir().expect("a temporary directory");
    for (file, source) in [("main.ri", main)].iter().chain(imported) {
        std::fs::write(dir.path().join(file), source)
            .unwrap_or_else(|e| panic!("{file} written: {e}"));
    }
    accepted(&dir.path().join("main.ri"), main)
}
