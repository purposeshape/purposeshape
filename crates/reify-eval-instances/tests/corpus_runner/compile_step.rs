//! Step 1 of how an entry is checked (docs/prds/instances-on-the-core.md
//! section 5.8): its entry file is compiled by the second output, and the
//! outcome is compared with the entry's compile rows. Each text an edit
//! leaves is compiled and compared with the rows after that edit alike.
//!
//! An entry with a `not_parsed` row is met exactly when the second output
//! refuses its entry file as not parsed; the loader makes that row the
//! entry's only row (entry.rs), so no other row goes uncompared.
//!
//! A `compile_warning` row, and a `compile = "no-warning"` row, is compared
//! against the second output's own warnings (`SourceOutput::warnings`) by
//! the codes its `raised_by` word's leaf raises, which `WARNING_CODES`
//! lists for every word marked `warns`: a coded row needs a warning of its
//! code, an uncoded row any of the word's warnings, and `no-warning` none
//! of them. A `compile = "no-warning"` row also needs no error, as
//! `compile = "ok"` does.

use reify_core::{Diagnostic, DiagnosticCode, Severity};
use reify_eval_source::{SourceOutput, SourceRefusal, compile_entry};

use crate::corpus_tree::{self, LoadedEntry, Problem, SourceFile};
use crate::expectation::Form;
use crate::needs::Need;
use crate::ready::ready_entries;
use crate::seeded::seeded;

/// Every way the compile outcome of `entry`'s source as written differs
/// from what its compile rows expect, each naming the entry.
pub fn compile_problems(entry: &LoadedEntry) -> Vec<Problem> {
    let Some(file) = entry_file(entry) else {
        return vec![no_entry_file(entry)];
    };
    if entry
        .record
        .expect
        .iter()
        .any(|row| matches!(row.form, Form::NotParsed(_)))
    {
        return not_parsed_problems(entry, file);
    }
    match compiled(entry, file, &file.text) {
        Ok(output) => compile_problems_at(entry, &output.diagnostics, &output.warnings, None),
        Err(refused) => vec![refused],
    }
}

/// The problem of an entry whose entry `file` must not parse, where the
/// second output does anything but refuse it as not parsed.
fn not_parsed_problems(entry: &LoadedEntry, file: &SourceFile) -> Vec<Problem> {
    let what = match compile_entry(&entry.sources.import_root.join(&file.name), &file.text) {
        Err(SourceRefusal::NotParsed { .. }) => return Vec::new(),
        Err(refusal) => format!("the second output refused it otherwise: {refusal:?}"),
        Ok(_) => "the source was accepted".to_string(),
    };
    vec![Problem::new(
        &entry.id,
        format!("expected {} not to parse, but {what}", file.name),
    )]
}

/// `text`, `entry`'s entry `file` at one step, compiled by the second
/// output; or the problem naming its refusal.
pub fn compiled(
    entry: &LoadedEntry,
    file: &SourceFile,
    text: &str,
) -> Result<SourceOutput, Problem> {
    compile_entry(&entry.sources.import_root.join(&file.name), text).map_err(|refusal| {
        Problem::new(
            &entry.id,
            format!("the second output refused {}: {refusal:?}", file.name),
        )
    })
}

/// Every way `diagnostics` and `warnings`, which `entry`'s entry file
/// reported after `after_edit` (as written, where it is none), differ from
/// what the compile rows of that step expect, each naming the entry: each
/// `compile_error` row needs an error of its code (any error, for a row
/// with no code), and a step with no `compile_error` row needs no error at
/// all. Each warning row is compared against `warnings` by the codes its
/// word raises (`WARNING_CODES`).
pub fn compile_problems_at(
    entry: &LoadedEntry,
    diagnostics: &[Diagnostic],
    warnings: &[Diagnostic],
    after_edit: Option<u32>,
) -> Vec<Problem> {
    let rows: Vec<&Form> = entry
        .record
        .expect
        .iter()
        .filter(|row| row.after_edit == after_edit)
        .map(|row| &row.form)
        .collect();
    let mut problems = error_problems(entry, &rows, diagnostics);
    problems.extend(
        rows.iter()
            .filter_map(|form| warning_problem(entry, form, warnings)),
    );
    problems
}

/// The codes of the second output's warnings that each word's leaf raises,
/// for every word marked `warns` in needs.rs, which
/// `every_word_marked_warns_lists_its_warnings_codes` holds it to.
const WARNING_CODES: &[(Need, &[DiagnosticCode])] = &[
    (
        Need::PathArgument,
        &[DiagnosticCode::RepeatedBracesAssignment],
    ),
    (
        Need::DecidedBelow,
        &[DiagnosticCode::ObjectiveReadsUnknownDecidedBelow],
    ),
];

/// The codes `word`'s leaf raises as the second output's warnings.
fn warning_codes(word: Need) -> &'static [DiagnosticCode] {
    WARNING_CODES
        .iter()
        .find(|(listed, _)| *listed == word)
        .map(|(_, codes)| *codes)
        .unwrap_or_else(|| {
            panic!("`{word}` raises a warning row, and no code of its warnings is listed")
        })
}

/// How `warnings` miss a warning row: a `compile_warning` row needs a
/// warning of its code, or any of its word's warnings where it has no
/// code; a `compile = "no-warning"` row needs none of its word's warnings.
/// None for a met row or another form.
fn warning_problem(entry: &LoadedEntry, form: &Form, warnings: &[Diagnostic]) -> Option<Problem> {
    let raised_by = match form {
        Form::CompileWarning { raised_by, .. } | Form::CompileClean { raised_by } => *raised_by,
        _ => return None,
    };
    let codes = warning_codes(raised_by);
    let of_word: Vec<&Diagnostic> = warnings
        .iter()
        .filter(|warning| warning.code.is_some_and(|code| codes.contains(&code)))
        .collect();
    let what = match form {
        Form::CompileWarning {
            code: Some(code), ..
        } => (!of_word.iter().any(|warning| warning.code == Some(*code))).then(|| {
            format!(
                "expected a compile warning of code `{code:?}` raised by `{raised_by}`, but it \
                 reported {}",
                rendered_warnings(&of_word)
            )
        }),
        Form::CompileWarning { code: None, .. } => of_word.is_empty().then(|| {
            format!(
                "expected a compile warning raised by `{raised_by}` (any of {}), but it reported \
                 none",
                rendered_codes(codes)
            )
        }),
        _ => (!of_word.is_empty()).then(|| {
            format!(
                "expected no compile warning raised by `{raised_by}`, but it reported {}",
                rendered_warnings(&of_word)
            )
        }),
    }?;
    Some(Problem::new(&entry.id, what))
}

/// The error rows' problems: how the errors in `diagnostics` differ from
/// what `rows` expect.
fn error_problems(entry: &LoadedEntry, rows: &[&Form], diagnostics: &[Diagnostic]) -> Vec<Problem> {
    let problem = |what: String| Problem::new(&entry.id, what);
    let expected_codes: Vec<Option<DiagnosticCode>> = rows
        .iter()
        .filter_map(|form| match form {
            Form::CompileError { code, .. } => Some(*code),
            _ => None,
        })
        .collect();
    let expects_acceptance = rows
        .iter()
        .any(|form| matches!(form, Form::Compile | Form::CompileClean { .. }));
    if !expected_codes.is_empty() && expects_acceptance {
        return vec![problem(
            "expects both acceptance and a compile error of one source".to_string(),
        )];
    }

    let errors: Vec<&Diagnostic> = diagnostics
        .iter()
        .filter(|diagnostic| diagnostic.severity == Severity::Error)
        .collect();

    if expected_codes.is_empty() {
        return if errors.is_empty() {
            Vec::new()
        } else {
            vec![problem(format!(
                "expected the source to be accepted, but it reported {}",
                rendered(&errors)
            ))]
        };
    }
    if errors.is_empty() {
        let expected: Vec<String> = expected_codes.iter().map(rendered_code).collect();
        return vec![problem(format!(
            "expected a compile error ({}), but the source was accepted",
            expected.join(", ")
        ))];
    }
    expected_codes
        .iter()
        .flatten()
        .filter(|code| !errors.iter().any(|error| error.code == Some(**code)))
        .map(|code| {
            problem(format!(
                "expected a compile error of code `{code:?}`, but it reported {}",
                rendered(&errors)
            ))
        })
        .collect()
}

/// The problem of an entry with no one file to compile.
pub fn no_entry_file(entry: &LoadedEntry) -> Problem {
    Problem::new(&entry.id, "has no one entry file to compile")
}

/// The file an entry is compiled from: its `entry_file`, or its one file.
pub fn entry_file(entry: &LoadedEntry) -> Option<&SourceFile> {
    let files = &entry.sources.files;
    match &entry.record.entry_file {
        Some(name) => files.iter().find(|file| file.name == *name),
        None => match files.as_slice() {
            [only] => Some(only),
            _ => None,
        },
    }
}

fn rendered_code(code: &Option<DiagnosticCode>) -> String {
    match code {
        Some(code) => format!("`{code:?}`"),
        None => "with no code".to_string(),
    }
}

/// The warnings reported, each as its code and message; "no warning of
/// those codes" where there are none.
fn rendered_warnings(warnings: &[&Diagnostic]) -> String {
    if warnings.is_empty() {
        return "no warning of those codes".to_string();
    }
    let each: Vec<String> = warnings
        .iter()
        .map(|warning| format!("{} {:?}", rendered_code(&warning.code), warning.message))
        .collect();
    format!("warnings {}", each.join("; "))
}

/// `codes`, each spelled as code.
fn rendered_codes(codes: &[DiagnosticCode]) -> String {
    let each: Vec<String> = codes.iter().map(|code| format!("`{code:?}`")).collect();
    each.join(", ")
}

/// The errors reported, each as its code and message.
fn rendered(errors: &[&Diagnostic]) -> String {
    let each: Vec<String> = errors
        .iter()
        .map(|error| format!("{} {:?}", rendered_code(&error.code), error.message))
        .collect();
    format!("errors {}", each.join("; "))
}

const EXPECTS_PRIVATE_LET_ERROR: &str = r#"tests = "seeded"
rule = "seeded"
provenance = "scenario C5"
needs = ["compile-error"]
answer_basis = "seeded"

[[expect]]
compile_error = "a private let read from another definition"
code = "PrivateLetReadFromAnotherDefinition"
"#;

const EXPECTS_UNKNOWN_SUB_ERROR: &str = r#"tests = "seeded"
rule = "seeded"
provenance = "scenario C5"
needs = ["compile-error"]
answer_basis = "seeded"

[[expect]]
compile_error = "a sub naming no definition"
code = "UnknownSubStructure"
"#;

const EXPECTS_ACCEPTANCE: &str = r#"tests = "seeded"
rule = "seeded"
provenance = "scenario C5"
needs = ["instance"]
answer_basis = "seeded"

[[expect]]
compile = "ok"
"#;

/// An uncoded row loads only beside a need owned outside the PRD.
const EXPECTS_UNCODED_ERROR: &str = r#"tests = "seeded"
rule = "seeded"
provenance = "scenario C5"
needs = ["compile-error", "indexed-subs"]
answer_basis = "seeded"

[[expect]]
compile_error = "any error at all"
"#;

const ACCEPTED_SOURCE: &str = "structure def A { param t : Length = 1mm }\n";
const UNKNOWN_SUB_SOURCE: &str = "structure def A { sub p : Nope }\n";
const UNPARSED_SOURCE: &str = "structure def A { param t : Length = }\n";

/// The one problem `entry` gives, as text.
fn sole_problem(entry: &LoadedEntry) -> String {
    let problems = compile_problems(entry);
    let listed: Vec<String> = problems.iter().map(ToString::to_string).collect();
    assert_eq!(
        listed.len(),
        1,
        "`{}` gives exactly one problem, got {listed:#?}",
        entry.id
    );
    listed.into_iter().next().unwrap_or_default()
}

/// Scenario C5 (PRD section 10): the runner's compile step fails an entry
/// whose compile outcome is not the one it expects, and passes one whose
/// outcome is.
#[test]
fn scenario_c5() {
    let accepted = seeded(
        "seeded-error-expected-source-accepted",
        EXPECTS_PRIVATE_LET_ERROR,
        ACCEPTED_SOURCE,
    );
    let problem = sole_problem(&accepted);
    assert!(
        problem.contains(&accepted.id.to_string()) && problem.contains("accepted"),
        "an expected error over an accepted source names the entry and says it was accepted: \
         {problem}"
    );

    let other_code = seeded(
        "seeded-error-expected-other-code-reported",
        EXPECTS_PRIVATE_LET_ERROR,
        UNKNOWN_SUB_SOURCE,
    );
    let problem = sole_problem(&other_code);
    assert!(
        problem.contains(&other_code.id.to_string())
            && problem.contains("PrivateLetReadFromAnotherDefinition")
            && problem.contains("UnknownSubStructure"),
        "an error of another code names the entry, the code expected and the code reported: \
         {problem}"
    );

    let control = seeded(
        "seeded-error-expected-and-reported",
        EXPECTS_UNKNOWN_SUB_ERROR,
        UNKNOWN_SUB_SOURCE,
    );
    let problems: Vec<String> = compile_problems(&control)
        .iter()
        .map(ToString::to_string)
        .collect();
    assert!(
        problems.is_empty(),
        "the error expected, reported, is no problem: {problems:#?}"
    );

    let rejected = seeded(
        "seeded-acceptance-expected-error-reported",
        EXPECTS_ACCEPTANCE,
        UNKNOWN_SUB_SOURCE,
    );
    let problem = sole_problem(&rejected);
    assert!(
        problem.contains(&rejected.id.to_string()) && problem.contains("UnknownSubStructure"),
        "an error over a source expected to be accepted names the entry and the code reported: \
         {problem}"
    );

    let uncoded = seeded(
        "seeded-uncoded-error-expected-error-reported",
        EXPECTS_UNCODED_ERROR,
        UNKNOWN_SUB_SOURCE,
    );
    let problems: Vec<String> = compile_problems(&uncoded)
        .iter()
        .map(ToString::to_string)
        .collect();
    assert!(
        problems.is_empty(),
        "a compile_error row with no code is met by an error of any code: {problems:#?}"
    );

    let refused = seeded(
        "seeded-acceptance-expected-source-refused",
        EXPECTS_ACCEPTANCE,
        UNPARSED_SOURCE,
    );
    let problem = sole_problem(&refused);
    assert!(
        problem.contains(&refused.id.to_string())
            && problem.contains("refused")
            && problem.contains("NotParsed"),
        "a source the second output refuses names the entry and the refusal: {problem}"
    );
}

const EXPECTS_NOT_PARSED: &str = r#"tests = "seeded"
rule = "seeded"
provenance = "scenario C5"
needs = ["instance"]
answer_basis = "seeded"

[[expect]]
not_parsed = "does not parse: the second output refuses it (NotParsed)"
"#;

const EXPECTS_REPEAT_WARNING: &str = r#"tests = "seeded"
rule = "seeded"
provenance = "scenario C5"
needs = ["instance", "path-argument"]
answer_basis = "seeded"

[[expect]]
compile_warning = "naming the second w = 6mm"
code = "RepeatedBracesAssignment"
raised_by = "path-argument"
"#;

const EXPECTS_UNCODED_WARNING: &str = r#"tests = "seeded"
rule = "seeded"
provenance = "scenario C5"
needs = ["instance", "path-argument"]
answer_basis = "seeded"

[[expect]]
compile_warning = "any warning of the path form's leaf"
raised_by = "path-argument"
"#;

const EXPECTS_NO_PATH_WARNING: &str = r#"tests = "seeded"
rule = "seeded"
provenance = "scenario C5"
needs = ["instance", "path-argument"]
answer_basis = "seeded"

[[expect]]
compile = "no-warning"
raised_by = "path-argument"
"#;

const EXPECTS_DECIDED_BELOW_WARNING: &str = r#"tests = "seeded"
rule = "seeded"
provenance = "scenario C5"
needs = ["instance", "decided-below"]
answer_basis = "seeded"

[[expect]]
compile_warning = "naming the line and p.t"
code = "ObjectiveReadsUnknownDecidedBelow"
raised_by = "decided-below"
"#;

const EXPECTS_NO_DECIDED_BELOW_WARNING: &str = r#"tests = "seeded"
rule = "seeded"
provenance = "scenario C5"
needs = ["instance", "decided-below"]
answer_basis = "seeded"

[[expect]]
compile = "no-warning"
raised_by = "decided-below"
"#;

/// One braces body assigning `w` twice, unguarded: the second output warns
/// at the second (`RepeatedBracesAssignment`).
const REPEAT_SOURCE: &str = "structure def L { param w : Length = 3mm }\n\
                             structure def A { sub l : L { w = 5mm   w = 6mm } }\n";
/// The same source assigning `w` once, which warns of nothing.
const ONCE_SOURCE: &str = "structure def L { param w : Length = 3mm }\n\
                           structure def A { sub l : L { w = 5mm } }\n";

/// An objective that reads `p`'s own unknown beside one it chooses, which
/// warns (`ObjectiveReadsUnknownDecidedBelow`).
const READS_BELOW_SOURCE: &str = "structure def P { param t : Length = auto }\n\
     structure def A { param w : Length = auto   sub p : P   minimize w + self.p.t }\n";

/// The problems `entry` gives, as text.
fn problems_of(entry: &LoadedEntry) -> Vec<String> {
    compile_problems(entry)
        .iter()
        .map(ToString::to_string)
        .collect()
}

/// The compile step meets a `not_parsed` row exactly when the second output
/// refuses the source as not parsed.
#[test]
fn scenario_c5_not_parsed_rows() {
    let unparsed = seeded(
        "seeded-not-parsed-expected-and-refused",
        EXPECTS_NOT_PARSED,
        UNPARSED_SOURCE,
    );
    let problems = problems_of(&unparsed);
    assert!(
        problems.is_empty(),
        "a source refused as not parsed meets a `not_parsed` row: {problems:#?}"
    );

    let accepted = seeded(
        "seeded-not-parsed-expected-source-accepted",
        EXPECTS_NOT_PARSED,
        ACCEPTED_SOURCE,
    );
    let problem = sole_problem(&accepted);
    assert!(
        problem.contains(&accepted.id.to_string()) && problem.contains("accepted"),
        "a `not_parsed` row over an accepted source names the entry and says it was accepted: \
         {problem}"
    );
}

/// The compile step compares a warning row raised by `path-argument`
/// against the second output's own warnings (leaf ψ₃ #12085): a coded row
/// needs a warning of its code, an uncoded one any of that leaf's warnings,
/// and `compile = "no-warning"` none of them and no error.
#[test]
fn scenario_c5_warning_rows() {
    let met = seeded(
        "seeded-repeat-warning-expected-and-raised",
        EXPECTS_REPEAT_WARNING,
        REPEAT_SOURCE,
    );
    let problems = problems_of(&met);
    assert!(
        problems.is_empty(),
        "a repeated assignment meets a warning row of its code: {problems:#?}"
    );

    let missed = seeded(
        "seeded-repeat-warning-expected-none-raised",
        EXPECTS_REPEAT_WARNING,
        ONCE_SOURCE,
    );
    let problem = sole_problem(&missed);
    assert!(
        problem.contains(&missed.id.to_string()) && problem.contains("RepeatedBracesAssignment"),
        "a warning row with no warning raised names the entry and the code: {problem}"
    );

    let uncoded = seeded(
        "seeded-uncoded-warning-expected-and-raised",
        EXPECTS_UNCODED_WARNING,
        REPEAT_SOURCE,
    );
    let problems = problems_of(&uncoded);
    assert!(
        problems.is_empty(),
        "an uncoded warning row is met by any of its leaf's warnings: {problems:#?}"
    );
    let uncoded_missed = seeded(
        "seeded-uncoded-warning-expected-none-raised",
        EXPECTS_UNCODED_WARNING,
        ONCE_SOURCE,
    );
    let problem = sole_problem(&uncoded_missed);
    assert!(
        problem.contains(&uncoded_missed.id.to_string()) && problem.contains("path-argument"),
        "an uncoded warning row with no warning raised names the entry and the leaf's word: \
         {problem}"
    );

    let clean = seeded(
        "seeded-no-warning-expected-and-clean",
        EXPECTS_NO_PATH_WARNING,
        ONCE_SOURCE,
    );
    let problems = problems_of(&clean);
    assert!(
        problems.is_empty(),
        "a clean source meets `compile = \"no-warning\"`: {problems:#?}"
    );
    let warned = seeded(
        "seeded-no-warning-expected-repeat-raised",
        EXPECTS_NO_PATH_WARNING,
        REPEAT_SOURCE,
    );
    let problem = sole_problem(&warned);
    assert!(
        problem.contains(&warned.id.to_string()) && problem.contains("RepeatedBracesAssignment"),
        "a warning raised over `no-warning` names the entry and the warning: {problem}"
    );
    let errored = seeded(
        "seeded-no-warning-expected-error-reported",
        EXPECTS_NO_PATH_WARNING,
        UNKNOWN_SUB_SOURCE,
    );
    let problem = sole_problem(&errored);
    assert!(
        problem.contains(&errored.id.to_string()) && problem.contains("UnknownSubStructure"),
        "an error over `no-warning` names the entry and the error: {problem}"
    );
}

/// Each word's rows are compared by its own leaf's codes: a warning of
/// `decided-below` meets its coded row, and another leaf's warning does
/// not; and a source that warns misses its `no-warning` row (leaf ψ₅,
/// #12089).
#[test]
fn a_warning_row_is_compared_by_its_own_words_codes() {
    let met = seeded(
        "seeded-decided-below-warning-expected-and-raised",
        EXPECTS_DECIDED_BELOW_WARNING,
        READS_BELOW_SOURCE,
    );
    let problems = problems_of(&met);
    assert!(
        problems.is_empty(),
        "an objective that reads below meets a warning row of its code: {problems:#?}"
    );

    let other = seeded(
        "seeded-decided-below-warning-expected-other-raised",
        EXPECTS_DECIDED_BELOW_WARNING,
        REPEAT_SOURCE,
    );
    let problem = sole_problem(&other);
    assert!(
        problem.contains("ObjectiveReadsUnknownDecidedBelow")
            && problem.contains("no warning of those codes"),
        "another leaf's warning misses the row, which names its code: {problem}"
    );

    let warned = seeded(
        "seeded-no-decided-below-warning-expected-one-raised",
        EXPECTS_NO_DECIDED_BELOW_WARNING,
        READS_BELOW_SOURCE,
    );
    let problem = sole_problem(&warned);
    assert!(
        problem.contains("ObjectiveReadsUnknownDecidedBelow"),
        "a warning raised over `no-warning` is named: {problem}"
    );
    let clean = seeded(
        "seeded-no-decided-below-warning-expected-other-raised",
        EXPECTS_NO_DECIDED_BELOW_WARNING,
        REPEAT_SOURCE,
    );
    let problems = problems_of(&clean);
    assert!(
        problems.is_empty(),
        "another leaf's warning is not its word's: {problems:#?}"
    );
}

/// The table of the codes each word's warnings carry lists every word whose
/// leaf raises a compile warning of the second output (needs.rs's `warns`
/// mark) and no other, each once and with a code, so that no warning row
/// goes uncompared.
#[test]
fn every_word_marked_warns_lists_its_warnings_codes() {
    let listed: Vec<Need> = WARNING_CODES.iter().map(|(word, _)| *word).collect();
    let warns: Vec<Need> = Need::ALL
        .iter()
        .copied()
        .filter(|word| word.raises_compile_warnings())
        .collect();
    assert_eq!(listed, warns);
    for (word, codes) in WARNING_CODES {
        assert!(!codes.is_empty(), "`{word}` lists no warning code");
    }
}

#[test]
fn every_ready_entry_compiles_as_it_expects() {
    let (ready, mut problems) = ready_entries();
    for ready in &ready {
        problems.extend(compile_problems(&ready.entry));
    }
    println!("compiled {} ready entries of the corpus", ready.len());

    let listed: Vec<String> = problems.iter().map(ToString::to_string).collect();
    assert!(
        problems.is_empty(),
        "{} compile problems in the corpus at {}:\n{}",
        problems.len(),
        corpus_tree::corpus_root().display(),
        listed.join("\n")
    );
}
