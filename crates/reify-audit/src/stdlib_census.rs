//! The stdlib census PDROP and PVAC share.
//!
//! STUB: step-3 of task 7102 declares the surface its tests drive; the
//! extraction from `pdrop/stdlib.rs` and `pdrop.rs` lands in step-4.

use crate::{AuditContext, TrackedFiles};

/// One stdlib structure: its name, the line of its `structure def`, and its
/// own top-level params in source order.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct StdlibStructure {
    pub(crate) name: String,
    pub(crate) line: usize,
    pub(crate) params: Vec<String>,
}

/// The stdlib's structures.
#[derive(Debug, Default)]
pub(crate) struct Census {
    pub(crate) structures: Vec<(String, StdlibStructure)>,
}

impl Census {
    /// The stdlib structure `name`, with its file.
    pub(crate) fn structure(&self, name: &str) -> Option<(&str, &StdlibStructure)> {
        let _ = name;
        None
    }
}

/// A problem reading the census.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum CensusProblem {
    Unreadable { path: String, reason: String },
    UnreadAnnotation { path: String, line: usize, reason: String },
}

/// The census over `tracked`.
pub(crate) fn read_census(
    ctx: &AuditContext<'_>,
    tracked: &TrackedFiles,
) -> (Census, Vec<CensusProblem>) {
    let _ = (ctx, tracked);
    (Census::default(), Vec::new())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::RepoFixture;

    const RES: &str = "crates/reify-compiler/stdlib/res.ri";
    const BROKEN: &str = "crates/reify-compiler/stdlib/broken.ri";
    const BINARY: &str = "crates/reify-compiler/stdlib/binary.ri";
    const DUP: &str = "crates/reify-compiler/stdlib/zz_dup.ri";

    /// A census over a tree holding a clean file with an unreadable
    /// annotation, a file that does not parse, a file that is not UTF-8, a
    /// later file redefining a structure, and `.ri` files outside the stdlib.
    fn census_over_a_mixed_tree() -> (Census, Vec<CensusProblem>) {
        let tmp = tempfile::tempdir().expect("tempdir");
        let mut fx = RepoFixture::new(tmp.path());
        fx.write(
            RES,
            "structure def Res {\n\
             \x20   param a : Int = 1\n\
             \x20   param b : Int = 2\n\
             }\n\
             \n\
             @optimized(\"solver::on_structure\")\n\
             structure def Odd {\n\
             \x20   param o : Int = 1\n\
             }\n",
        )
        .write(BROKEN, "structure def Broken {\n    param a : = \n")
        .write_bytes(BINARY, &[0xff, 0xfe, 0x00])
        .write(DUP, "structure def Res {\n    param z : Int = 1\n}\n")
        .write(
            "crates/reify-compiler/src/notes.ri",
            "structure def Elsewhere {\n    param e : Int = 1\n}\n",
        )
        .write("README.md", "");
        fx.run(read_census)
    }

    /// A file that cannot be read or parsed and an annotation the reader
    /// cannot take a target from are two distinguishable problem classes,
    /// each naming its path; the annotation's carries its line.
    #[test]
    fn census_problems_are_split_into_unreadable_files_and_unread_annotations() {
        let (_, problems) = census_over_a_mixed_tree();
        let unreadable: Vec<&str> = problems
            .iter()
            .filter_map(|problem| match problem {
                CensusProblem::Unreadable { path, reason } => {
                    assert!(reason.contains(path.as_str()), "{problem:?}");
                    Some(path.as_str())
                }
                CensusProblem::UnreadAnnotation { .. } => None,
            })
            .collect();
        assert_eq!(unreadable, [BROKEN, BINARY], "{problems:#?}");
        let annotations: Vec<(&str, usize)> = problems
            .iter()
            .filter_map(|problem| match problem {
                CensusProblem::UnreadAnnotation { path, line, reason } => {
                    assert!(reason.contains("top-level fn"), "{problem:?}");
                    Some((path.as_str(), *line))
                }
                CensusProblem::Unreadable { .. } => None,
            })
            .collect();
        assert_eq!(annotations, [(RES, 6)], "{problems:#?}");
    }

    /// Structures are listed with their path; a name defined twice keeps its
    /// first definition in tracked order, and a `.ri` outside the stdlib is
    /// not read.
    #[test]
    fn structures_carry_their_path_and_the_first_definition_wins() {
        let (census, _) = census_over_a_mixed_tree();
        assert_eq!(
            census.structure("Res"),
            Some((
                RES,
                &StdlibStructure {
                    name: "Res".to_string(),
                    line: 1,
                    params: vec!["a".to_string(), "b".to_string()],
                }
            ))
        );
        assert_eq!(census.structure("Odd").map(|(path, _)| path), Some(RES));
        assert_eq!(census.structure("Elsewhere"), None);
        let names: Vec<&str> = census
            .structures
            .iter()
            .map(|(_, structure)| structure.name.as_str())
            .collect();
        assert_eq!(names, ["Res", "Odd"]);
    }
}
