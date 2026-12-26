//! The list, produced by one test. In the gate it sweeps a fixture
//! repository and checks the census and the rendering against the sweep;
//! with REIFY_SOURCES_SWEEP_OUT set it sweeps this workspace's tracked files
//! and writes the rendering to the file that variable names.

use std::collections::BTreeMap;
use std::path::Path;

use reify_test_support::examples_corpus::tracked_ri_paths;
use reify_test_support::workspace_root::workspace_root;

use crate::fixture_sources::{Fixture, both_refuse_by_a_ruling, census, part_one, part_two, union};
use crate::fixture_tree::fixture_repo;
use crate::report;
use crate::sweep::{Category, RulingRow, Sweep, sweep};

const OUT_VARIABLE: &str = "REIFY_SOURCES_SWEEP_OUT";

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
    assert_every_tracked_file_counted(root, &sweep);
    std::fs::write(out, report::render(&sweep, &commit))
        .unwrap_or_else(|e| panic!("cannot write {}: {e}", out.display()));
    println!(
        "{} tracked files swept at {commit}; the list is in {}",
        sweep.census.tracked(),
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

/// The census counts as many files as git's index lists under `root`,
/// listed again apart from the sweep.
fn assert_every_tracked_file_counted(root: &Path, sweep: &Sweep) {
    assert_eq!(
        sweep.census.tracked(),
        tracked_ri_paths(root).len(),
        "the census counts every tracked file once"
    );
}

fn the_fixture_list() {
    let files = union([census(), part_one(), both_refuse_by_a_ruling(), part_two()]);
    let repo = fixture_repo(&files.iter().map(Fixture::source).collect::<Vec<_>>());
    let sweep = sweep(repo.path());
    assert_every_tracked_file_counted(repo.path(), &sweep);
    let tagged = |category| {
        files
            .iter()
            .filter(|fixture| fixture.category == category)
            .count()
    };
    let expected: Vec<(Category, usize)> = Category::ALL
        .into_iter()
        .map(|category| (category, tagged(category)))
        .collect();
    let counts: Vec<(Category, usize)> = Category::ALL
        .into_iter()
        .map(|category| (category, sweep.census.count(category)))
        .collect();
    assert_eq!(
        (sweep.census.tracked(), counts),
        (files.len(), expected),
        "each fixture's expected category is stated beside its source in fixture_sources.rs"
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

/// The sections of one part: its own, headed by the `## ` line `heading`,
/// and those after it up to the next `## ` line.
fn part<'r>(
    sections: &'r [(&'r str, Vec<&'r str>)],
    heading: &str,
) -> &'r [(&'r str, Vec<&'r str>)] {
    let start = sections
        .iter()
        .position(|(line, _)| *line == heading)
        .unwrap_or_else(|| panic!("the rendering has the part `{heading}`"));
    let end = sections[start + 1..]
        .iter()
        .position(|(line, _)| line.starts_with("## "))
        .map_or(sections.len(), |offset| start + 1 + offset);
    &sections[start..end]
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

    assert_by_ruling(part(&sections, report::PART_ONE), &sweep.part_one);
    assert_by_ruling(
        part(&sections, report::REFUSED_BY_BOTH),
        &sweep.refused_by_both,
    );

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

/// Each ruling of `rows` heads one section of `part`, counting its files and
/// refusals, and the section lists each refusal with its path, code and line.
fn assert_by_ruling(part: &[(&str, Vec<&str>)], rows: &[RulingRow]) {
    let mut rulings: BTreeMap<_, Vec<_>> = BTreeMap::new();
    for row in rows {
        rulings.entry(row.ruling).or_default().push(row);
    }
    if rulings.is_empty() {
        let (heading, body) = &part[0];
        assert!(
            body.iter().any(|line| line.contains("none")),
            "an empty part says so: {heading}"
        );
    }
    for (ruling, rows) in rulings {
        let (heading, body) = section(part, ruling.text());
        let refusals: usize = rows.iter().map(|row| row.refusals.len()).sum();
        assert!(
            heading.contains(&format!("{} file", rows.len()))
                && heading.contains(&format!("{refusals} refusal")),
            "{ruling:?}'s heading counts its files and refusals: {heading}"
        );
        for row in rows {
            for refusal in &row.refusals {
                let code = format!("{:?}", refusal.code.expect("a ruling's refusal has a code"));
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
}
