//! The list, produced by one test. In the gate it sweeps a fixture
//! repository and checks the census and the rendering against the sweep;
//! with REIFY_SOURCES_SWEEP_OUT set it sweeps this workspace's tracked files
//! and writes the rendering to the file that variable names.

use std::collections::BTreeMap;
use std::path::Path;

use reify_compiler::stdlib_loader::stdlib_sources;
use reify_test_support::workspace_root::workspace_root;

use crate::fixture_tree::fixture_repo;
use crate::report;
use crate::sweep::{Category, Sweep, sweep};
use crate::{part_one_tests, part_two_tests};

const OUT_VARIABLE: &str = "REIFY_SOURCES_SWEEP_OUT";

/// One definition both compiles accept.
const BOTH_ACCEPT: &str = "structure def Plate {\n    \
                               param t : Length = 3mm\n    \
                               constraint t >= 1mm\n\
                           }\n";

const DOES_NOT_PARSE: &str = "structure def {\n";

/// A sub whose type names no definition, which both compiles refuse.
const BOTH_REFUSE: &str = "structure def Rig {\n    \
                               sub p : NoSuchDefinition\n\
                           }\n";

/// An applied purpose, which the existing compile refuses (decision D5) and
/// the second output accepts.
const ONLY_EXISTING_REFUSES: &str = "purpose robust(subject : Structure) {\n    \
                                         constraint subject.t >= 3mm\n\
                                     }\n\
                                     \n\
                                     structure def Bracket {\n    \
                                         param t : Length = 5mm\n    \
                                         purpose robust(self)\n\
                                     }\n";

/// The first registered stdlib module that is not generated, at a path of
/// its own and with its text.
fn stdlib_copy() -> (String, String) {
    let (module, text) = stdlib_sources()
        .into_iter()
        .find(|(module, _)| *module != "std.si_units")
        .expect("the standard library registers a tracked module");
    (format!("stdlib/{}.ri", module.replace('.', "/")), text)
}

/// The census's own fixtures, one per category, with those of the part-1 and
/// part-2 tests.
fn fixtures() -> Vec<(String, String)> {
    let (stdlib_path, stdlib_text) = stdlib_copy();
    let own = [
        ("both_accept.ri", BOTH_ACCEPT),
        ("does_not_parse.ri", DOES_NOT_PARSE),
        ("both_refuse.ri", BOTH_REFUSE),
        ("only_existing_refuses.ri", ONLY_EXISTING_REFUSES),
        (
            "crates/reify-eval-instances/tests/corpus/x/y.ri",
            BOTH_ACCEPT,
        ),
    ]
    .map(|(path, text)| (path.to_owned(), text.to_owned()));
    let others = part_one_tests::fixtures()
        .into_iter()
        .chain(part_two_tests::fixtures())
        .map(|(path, text)| (path.to_owned(), text));
    let by_path: BTreeMap<String, String> = own
        .into_iter()
        .chain([(stdlib_path, stdlib_text)])
        .chain(others)
        .collect();
    by_path.into_iter().collect()
}

#[test]
fn the_list() {
    match std::env::var_os(OUT_VARIABLE) {
        Some(out) => the_workspace_list(Path::new(&out)),
        None => the_fixture_list(),
    }
}

fn the_workspace_list(out: &Path) {
    let root = workspace_root();
    let commit = head_commit(root);
    let sweep = sweep(root);
    assert_census_sums(&sweep);
    std::fs::write(out, report::render(&sweep, &commit))
        .unwrap_or_else(|e| panic!("cannot write {}: {e}", out.display()));
    println!(
        "{} tracked files swept at {commit}; the list is in {}",
        sweep.census.tracked,
        out.display()
    );
}

fn head_commit(root: &Path) -> String {
    let output = reify_git_env::command(root)
        .args(["rev-parse", "HEAD"])
        .output()
        .unwrap_or_else(|e| panic!("cannot run `git rev-parse` in {}: {e}", root.display()));
    assert!(output.status.success(), "`git rev-parse HEAD` failed");
    String::from_utf8(output.stdout)
        .expect("a commit id is UTF-8")
        .trim()
        .to_owned()
}

fn assert_census_sums(sweep: &Sweep) {
    assert_eq!(
        sweep.census.sum(),
        sweep.census.tracked,
        "every tracked file falls in exactly one category"
    );
}

fn the_fixture_list() {
    let files = fixtures();
    let borrowed: Vec<(&str, String)> = files
        .iter()
        .map(|(path, text)| (path.as_str(), text.clone()))
        .collect();
    let repo = fixture_repo(&borrowed);
    let sweep = sweep(repo.path());
    assert_census_sums(&sweep);
    let counts: Vec<(Category, usize)> = Category::ALL
        .into_iter()
        .map(|category| (category, sweep.census.count(category)))
        .collect();
    assert_eq!(
        (sweep.census.tracked, counts),
        (
            18,
            vec![
                (Category::Corpus, 1),
                (Category::StandardLibrary, 1),
                (Category::DoesNotParse, 1),
                (Category::ExistingRefusesSecondRefuses, 1),
                (Category::ExistingRefusesSecondAccepts, 1),
                (Category::BothAccept, 8),
                (Category::PartOne, 5),
                (Category::Unexplained, 0),
            ]
        ),
        "the census's own fixtures fall one in each category; the part-1 test's four \
         refused files and the part-2 test's file with a private-let read are in part 1, \
         and their other files both compiles accept"
    );
    assert_rendering(&sweep, &report::render(&sweep, "zz-commit-0123"));
}

/// The rendering's sections: each heading line with the lines below it.
fn sections(rendering: &str) -> Vec<(&str, Vec<&str>)> {
    let mut sections: Vec<(&str, Vec<&str>)> = Vec::new();
    for line in rendering.lines() {
        if line.starts_with('#') {
            sections.push((line, Vec::new()));
        } else if let Some((_, body)) = sections.last_mut() {
            body.push(line);
        }
    }
    sections
}

/// The one section whose heading holds `text`.
fn section<'r>(sections: &'r [(&'r str, Vec<&'r str>)], text: &str) -> &'r (&'r str, Vec<&'r str>) {
    let found: Vec<_> = sections
        .iter()
        .filter(|(heading, _)| heading.contains(text))
        .collect();
    match found.as_slice() {
        [one] => one,
        _ => panic!("one section is headed `{text}`, not {}", found.len()),
    }
}

fn assert_rendering(sweep: &Sweep, rendering: &str) {
    assert!(rendering.contains("zz-commit-0123"), "the commit is named");
    let sections = sections(rendering);

    let (_, census) = section(&sections, "Census");
    for category in Category::ALL {
        let count = sweep.census.count(category).to_string();
        assert!(
            census
                .iter()
                .any(|line| line.contains(category.text()) && line.contains(&count)),
            "the census states {category:?}: {count}"
        );
    }

    let mut rulings: BTreeMap<_, Vec<_>> = BTreeMap::new();
    for row in &sweep.part_one {
        rulings.entry(row.ruling).or_default().push(row);
    }
    for (ruling, rows) in rulings {
        let (heading, body) = section(&sections, ruling.text());
        let refusals: usize = rows.iter().map(|row| row.refusals.len()).sum();
        assert!(
            heading.contains(&format!("{} file", rows.len()))
                && heading.contains(&format!("{refusals} refusal")),
            "{ruling:?}'s heading counts its files and refusals: {heading}"
        );
        for row in rows {
            for refusal in &row.refusals {
                let code = format!("{:?}", refusal.code.expect("a part-1 refusal has a code"));
                let line = refusal
                    .line
                    .expect("a fixture's refusal has a line")
                    .to_string();
                assert!(
                    body.iter().any(|text| text.contains(&row.path)
                        && text.contains(&code)
                        && text.contains(&line)),
                    "{ruling:?}'s section lists {} {code} at line {line}",
                    row.path
                );
            }
        }
    }

    let mut tests: BTreeMap<_, Vec<_>> = BTreeMap::new();
    for row in &sweep.part_two {
        tests.entry(row.test).or_default().push(row);
    }
    for (test, rows) in tests {
        let (heading, body) = section(&sections, test.text());
        assert!(
            heading.contains(&format!("{} file", rows.len())),
            "{test:?}'s heading counts its files: {heading}"
        );
        for row in rows {
            let lines = row
                .lines
                .iter()
                .map(ToString::to_string)
                .collect::<Vec<_>>()
                .join(", ");
            assert!(
                body.iter()
                    .any(|text| text.contains(&row.path) && text.contains(&lines)),
                "{test:?}'s section lists {} at {lines}",
                row.path
            );
        }
    }

    let (_, unexplained) = section(&sections, "Unexplained");
    assert!(
        unexplained.iter().any(|line| line.contains("none")),
        "an empty Unexplained section says so"
    );
}
