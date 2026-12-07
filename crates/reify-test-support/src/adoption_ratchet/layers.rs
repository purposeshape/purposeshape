//! Finds the edges among a module's child files that point up its layer order.

#[cfg(test)]
mod tests {
    use super::super::source::{SourceFile, resolve_test_modules, source_file};
    use super::*;

    const SOLVER: Layers = Layers {
        dir: "src/solver/",
        parent_path: "crate::solver",
        order: &[
            "residual",
            "derive",
            "cost",
            "floor",
            "core",
            "tradeoff",
            "uniqueness",
        ],
    };

    fn hits_of(files: &[(&str, &str)]) -> Vec<String> {
        let tree: Vec<SourceFile> = files
            .iter()
            .map(|&(path, text)| source_file(path, text))
            .collect();
        upward_edges(&SOLVER, &tree)
            .iter()
            .map(|hit| format!("{}:{}: {}", hit.path, hit.line, hit.text))
            .collect()
    }

    fn hit_count(path: &str, text: &str) -> usize {
        hits_of(&[(path, text)]).len()
    }

    fn assert_one_hit_containing(path: &str, text: &str, fragment: &str) {
        let hits = hits_of(&[(path, text)]);
        assert!(
            matches!(hits.as_slice(), [hit] if hit.contains(fragment)),
            "{text:?} in {path}: expected one hit containing {fragment:?}, got {hits:?}"
        );
    }

    #[test]
    fn an_import_of_a_higher_layer_is_one_hit_naming_the_edge_and_a_lower_one_is_none() {
        assert_one_hit_containing(
            "src/solver/floor.rs",
            "fn before() {}\nuse super::core::solve_core;",
            "src/solver/floor.rs:2: floor -> core",
        );
        assert_eq!(hit_count("src/solver/core.rs", "use super::floor::x;"), 0);
        assert_eq!(hit_count("src/solver/floor.rs", "use super::floor::x;"), 0);
        assert_eq!(
            hit_count("src/solver/uniqueness.rs", "fn f() { super::residual::r(); }"),
            0
        );
    }

    #[test]
    fn an_absolute_path_through_the_parent_is_an_edge_like_a_super_path() {
        assert_one_hit_containing(
            "src/solver/floor.rs",
            "use crate::solver::core::x;",
            "floor -> core",
        );
        assert_eq!(
            hit_count("src/solver/core.rs", "use crate::solver::floor::x;"),
            0
        );
        assert_eq!(
            hit_count("src/solver/floor.rs", "use other_crate::solver::core::x;"),
            0
        );
    }

    #[test]
    fn a_grouped_import_counts_each_upward_entry_even_across_lines() {
        assert_one_hit_containing(
            "src/solver/cost.rs",
            "use super::{residual::a, tradeoff::b};",
            "cost -> tradeoff",
        );
        assert_one_hit_containing(
            "src/solver/cost.rs",
            "use super::{\n    residual::a,\n    tradeoff::{b, c},\n};",
            "src/solver/cost.rs:3: cost -> tradeoff",
        );
        let two_upward = "use crate::solver::{core::x, residual::{a, b}, uniqueness::y};";
        assert_eq!(hit_count("src/solver/cost.rs", two_upward), 2);
    }

    #[test]
    fn test_code_comments_strings_outer_chains_and_files_outside_the_layers_are_ignored() {
        let ignored_in_floor = [
            "#[cfg(test)]\nmod tests {\n    use crate::solver::core::x;\n}",
            "#[cfg(test)]\nuse super::core::x;",
            "// use super::core::x;",
            "/// see super::core::solve_core\nfn f() {}",
            "const S: &str = \"super::core::x\";",
            "use super::super::core::x;",
            "use super::super::DimensionalSolver;",
        ];
        for text in ignored_in_floor {
            assert_eq!(hit_count("src/solver/floor.rs", text), 0, "{text:?}");
        }
        let outside_the_layers = [
            "src/registry.rs",
            "src/solver.rs",
            "src/solver/core/helpers.rs",
            "src/solver/uniqueness/tests.rs",
            "tests/solver_integration.rs",
        ];
        for path in outside_the_layers {
            assert_eq!(
                hit_count(path, "use crate::solver::uniqueness::x;\nuse super::DimensionalSolver;"),
                0,
                "{path}"
            );
        }
    }

    #[test]
    fn a_test_gated_child_file_is_ignored() {
        let tree = resolve_test_modules(vec![
            source_file("src/solver.rs", "#[cfg(test)]\nmod tests;"),
            source_file("src/solver/tests.rs", "use crate::solver::DimensionalSolver;"),
        ]);
        assert_eq!(upward_edges(&SOLVER, &tree).len(), 0);
    }

    #[test]
    fn an_unlisted_child_a_reach_into_the_parent_and_a_nested_module_are_each_one_hit() {
        assert_one_hit_containing("src/solver/bounds.rs", "fn b() {}", "src/solver/bounds.rs");
        let parent_reaches = [
            "use super::DimensionalSolver;",
            "use super::*;",
            "use super::{self, residual::a};",
            "use super::{residual::a, *};",
            "fn f() -> crate::solver::DimensionalSolver { todo() }",
            "use crate::solver::*;",
        ];
        for text in parent_reaches {
            assert_one_hit_containing("src/solver/floor.rs", text, "floor -> crate::solver");
        }
        let nested_modules = [
            "mod inner {\n    use super::core::x;\n}",
            "pub(crate) mod inner {}",
            "mod inner;",
        ];
        for text in nested_modules {
            assert_one_hit_containing("src/solver/floor.rs", text, "mod inner");
        }
    }
}
