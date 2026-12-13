//! Each definition kind crosses a user import for `check` and `eval` (PRD
//! resolution-unification λ, boundaries #11 and #12, task #5525). Boundary
//! #10's pin is `cli_eval_build_multi_file.rs::eval_dispatches_an_imported_pub_function`.
//!
//! Inputs are the committed fixture dir `tests/fixtures/multi_file_crossing/`:
//! each `*_main.ri` imports one defining module. `fits.ri` and `shapes.ri`
//! declare `pub` C-style, data-carrying and generic enums; `hidden.ri` and
//! `hidden_payload.ri` keep a C-style and a data-carrying enum non-pub behind a
//! `pub structure def` that uses it; `timeunits.ri`, `aliases.ri` and
//! `seals.ri` declare a `pub` unit, alias and trait. `grade_fns.ri` and
//! `grade_members.ri` keep an enum non-pub behind a `pub trait` whose default
//! code uses it (esc-5525-9).

use crate::common;

/// One `reify <command> <fixture>` run whose exit code was as expected.
struct Run {
    label: String,
    stdout: String,
    stderr: String,
}

impl Run {
    fn new(command: &str, fixture: &str, expected_code: i32) -> Self {
        let path = common::fixture_path(&format!("multi_file_crossing/{fixture}"));
        let (status, stdout, stderr) = common::run_subcommand(command, &path);
        let label = format!("{command} {fixture}");
        assert_eq!(
            status.code(),
            Some(expected_code),
            "{label}: exited {status}, expected {expected_code}.\nstdout: {stdout}\nstderr: {stderr}"
        );
        Run {
            label,
            stdout,
            stderr,
        }
    }

    fn stdout_has(&self, needle: &str) -> &Self {
        assert!(
            self.stdout.contains(needle),
            "{}: stdout lacks {needle:?}.\nstdout: {}\nstderr: {}",
            self.label,
            self.stdout,
            self.stderr
        );
        self
    }

    fn stderr_has(&self, needle: &str) -> &Self {
        assert!(
            self.stderr.contains(needle),
            "{}: stderr lacks {needle:?}.\nstdout: {}\nstderr: {}",
            self.label,
            self.stdout,
            self.stderr
        );
        self
    }

    fn stderr_lacks(&self, needle: &str) -> &Self {
        assert!(
            !self.stderr.contains(needle),
            "{}: stderr has {needle:?}.\nstdout: {}\nstderr: {}",
            self.label,
            self.stdout,
            self.stderr
        );
        self
    }
}

#[test]
fn a_pub_c_style_enum_constructs_types_and_matches_at_the_importer() {
    Run::new("check", "enum_main.ri", 0);
    Run::new("eval", "enum_main.ri", 0)
        .stdout_has("Entry.fit = FitClass::Transition")
        .stdout_has("Entry.code = 2")
        .stdout_has("Entry.direct = 20");
}

#[test]
fn pub_data_carrying_and_generic_enums_cross_an_import() {
    Run::new("check", "payload_main.ri", 0);
    Run::new("eval", "payload_main.ri", 0)
        .stdout_has("Widget.area = 0.0002 m^2")
        .stdout_has("Widget.outline = Shape::Rect {")
        .stdout_has("Demo.total = 0.003 m");
}

#[test]
fn a_non_pub_enum_variant_is_unresolved_at_the_importer() {
    for command in ["check", "eval"] {
        Run::new(command, "hidden_value_main.ri", 1).stderr_has("unresolved name: Pick");
    }
}

#[test]
fn a_non_pub_enum_does_not_type_the_importers_param() {
    Run::new("check", "hidden_type_main.ri", 1).stderr_has("unresolved type: Pick");
}

#[test]
fn an_imports_pub_structure_still_uses_its_own_non_pub_enum() {
    Run::new("check", "hidden_owner_main.ri", 0);
    Run::new("eval", "hidden_owner_main.ri", 0).stdout_has("Entry.c = 2");
}

#[test]
fn a_non_pub_enum_variant_cannot_be_brace_constructed_at_the_importer() {
    Run::new("check", "hidden_construct_main.ri", 1)
        .stderr_has("unknown variant 'Round': no enum in scope declares it");
}

#[test]
fn a_match_on_a_non_pub_enum_value_is_still_checked_for_exhaustiveness() {
    for command in ["check", "eval"] {
        Run::new(command, "hidden_match_main.ri", 1)
            .stderr_has("non-exhaustive match on 'Pick': missing variant(s) Right");
    }
}

#[test]
fn a_non_pub_enum_binder_keeps_its_payload_type() {
    Run::new("check", "hidden_binder_main.ri", 1)
        .stderr_has("dimension mismatch in addition")
        .stderr_has("Scalar[m] vs Real");
}

#[test]
fn a_pub_unit_crosses_for_check_and_eval() {
    Run::new("check", "unit_main.ri", 0)
        .stdout_has("OK Entry#constraint[0]")
        .stderr_lacks("unknown unit");
    Run::new("eval", "unit_main.ri", 0)
        .stdout_has("Entry.span = 2419200 s")
        .stdout_has("Entry.days = 28");
}

#[test]
fn a_pub_alias_crosses_for_check_and_eval() {
    Run::new("check", "alias_main.ri", 0).stdout_has("OK Entry#constraint[0]");
    Run::new("eval", "alias_main.ri", 0)
        .stdout_has("Entry.gap = 0.003 m")
        .stdout_has("Entry.doubled = 0.006 m");
}

#[test]
fn a_pub_trait_is_conformed_to_typed_with_and_bound_at_the_importer() {
    Run::new("check", "trait_main.ri", 0);
    Run::new("eval", "trait_main.ri", 0)
        .stdout_has("Entry.t = 0.002 m")
        .stdout_has("Entry.b.seal = Gasket {");
}

#[test]
fn an_imported_traits_required_member_is_enforced() {
    Run::new("check", "trait_unmet_main.ri", 1).stderr_has("missing required member 'thickness'");
}

#[test]
fn an_imported_traits_default_fns_name_their_own_modules_non_pub_enum() {
    Run::new("check", "grade_fns_main.ri", 0);
    Run::new("eval", "grade_fns_main.ri", 0)
        .stdout_has("Entry.v = 2")
        .stdout_has("Entry.w = 2");
}

#[test]
fn an_imported_traits_default_members_name_their_own_modules_non_pub_enum() {
    Run::new("check", "grade_members_main.ri", 0).stdout_has("OK Pad#constraint[0]");
    Run::new("eval", "grade_members_main.ri", 0)
        .stdout_has("Entry.c = 2")
        .stdout_has("Entry.r = 10");
}

#[test]
fn a_local_traits_default_cannot_name_an_imports_non_pub_enum() {
    Run::new("check", "local_trait_main.ri", 1).stderr_has("unresolved name: Pick");
}

#[test]
fn an_imported_traits_default_cannot_name_a_third_modules_non_pub_enum() {
    Run::new("check", "chooser_main.ri", 1).stderr_has("unresolved name: Pick");
}

#[test]
fn an_override_cannot_name_an_imports_non_pub_enum() {
    Run::new("check", "grade_override_main.ri", 1)
        .stderr_has("unresolved name: Pick")
        .stderr_lacks("Grade");
}

#[test]
fn an_override_cannot_name_the_trait_modules_non_pub_enum() {
    Run::new("check", "grade_override_own_main.ri", 1).stderr_has("unresolved name: Grade");
}
