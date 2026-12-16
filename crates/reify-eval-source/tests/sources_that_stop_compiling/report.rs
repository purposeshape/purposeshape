//! The list as markdown: the body of
//! docs/notes/instances-sources-that-stop-compiling.md below its header.
//! Deterministic: rows by path, then line.

use std::collections::BTreeMap;
use std::fmt::Write;

use reify_eval_source::SourceRefusal;

use crate::compiles::Compile;
use crate::meaning::MeaningTest;
use crate::own_diagnostics::Refusal;
use crate::rulings::Ruling;
use crate::sweep::{Category, PartTwoRow, RulingRow, Sweep, Unexplained, UnexplainedKind};

/// The census, the standard library's own errors, part 1 by ruling, the files
/// both compiles refuse by ruling, part 2 by test, and the unexplained
/// refusals, for a sweep made at `commit`.
pub fn render(sweep: &Sweep, commit: &str) -> String {
    let mut out = String::new();
    census(&mut out, sweep, commit);
    standard_library(&mut out, &sweep.standard_library_errors);
    part_one(&mut out, &sweep.part_one);
    refused_by_both(&mut out, &sweep.refused_by_both);
    part_two(&mut out, &sweep.part_two);
    unexplained(&mut out, &sweep.unexplained);
    out
}

fn census(out: &mut String, sweep: &Sweep, commit: &str) {
    let _ = writeln!(out, "## Census\n");
    let _ = writeln!(out, "Swept at commit `{commit}`.\n");
    let _ = writeln!(out, "| Tracked `.ri` files | Count |\n|---|---|");
    let _ = writeln!(out, "| all tracked | {} |", sweep.census.tracked());
    for category in Category::ALL {
        let _ = writeln!(
            out,
            "| {} | {} |",
            category.text(),
            sweep.census.count(category)
        );
    }
    out.push('\n');
}

fn standard_library(out: &mut String, errors: &[Refusal]) {
    let _ = writeln!(
        out,
        "## The standard library's own errors on the second output\n"
    );
    let _ = writeln!(
        out,
        "Every program carries these; a span names no module, so none has a line.\n"
    );
    if errors.is_empty() {
        let _ = writeln!(out, "none\n");
        return;
    }
    for error in errors {
        let _ = writeln!(out, "- {}: {}", code(error), first_line(&error.message));
    }
    out.push('\n');
}

/// The heading of part 1.
pub const PART_ONE: &str = "## Part 1: the existing compile accepts, the second output refuses";

/// The heading of the list beside part 1.
pub const REFUSED_BY_BOTH: &str = "## Beside part 1: the existing compile refuses too, and the \
                                   second output refuses by a ruling";

fn part_one(out: &mut String, rows: &[RulingRow]) {
    let _ = writeln!(out, "{PART_ONE}\n");
    by_ruling(out, rows);
}

fn refused_by_both(out: &mut String, rows: &[RulingRow]) {
    let _ = writeln!(out, "{REFUSED_BY_BOTH}\n");
    let _ = writeln!(
        out,
        "These files do not compile today either; each refusal below is one a ruling names.\n"
    );
    by_ruling(out, rows);
}

/// `rows` grouped by ruling, a heading per ruling counting its files and
/// refusals, or "none".
fn by_ruling(out: &mut String, rows: &[RulingRow]) {
    let mut by_ruling: BTreeMap<Ruling, Vec<&RulingRow>> = BTreeMap::new();
    for row in rows {
        by_ruling.entry(row.ruling).or_default().push(row);
    }
    if by_ruling.is_empty() {
        let _ = writeln!(out, "none\n");
    }
    for (ruling, mut rows) in by_ruling {
        rows.sort_by(|a, b| a.path.cmp(&b.path));
        let refusals: usize = rows.iter().map(|row| row.refusals.len()).sum();
        let _ = writeln!(
            out,
            "### {} ({}, {})\n",
            ruling.text(),
            counted(rows.len(), "file"),
            counted(refusals, "refusal")
        );
        for row in rows {
            for refusal in &row.refusals {
                let _ = writeln!(
                    out,
                    "- `{}`, {}: {} {}",
                    row.path,
                    line(refusal.line),
                    code(refusal),
                    first_line(&refusal.message)
                );
            }
        }
        out.push('\n');
    }
}

fn part_two(out: &mut String, rows: &[PartTwoRow]) {
    let _ = writeln!(out, "## Part 2: files whose meaning may change\n");
    let mut by_test: BTreeMap<MeaningTest, Vec<&PartTwoRow>> = BTreeMap::new();
    for row in rows {
        by_test.entry(row.test).or_default().push(row);
    }
    if by_test.is_empty() {
        let _ = writeln!(out, "none\n");
    }
    for (test, mut rows) in by_test {
        rows.sort_by(|a, b| a.path.cmp(&b.path));
        let _ = writeln!(
            out,
            "### {} ({})\n",
            test.text(),
            counted(rows.len(), "file")
        );
        for row in rows {
            let lines: Vec<String> = row.lines.iter().map(ToString::to_string).collect();
            let word = if lines.len() == 1 { "line" } else { "lines" };
            let also = if row.also_in_part_one {
                " (also in part 1)"
            } else {
                ""
            };
            let _ = writeln!(out, "- `{}`: {word} {}{also}", row.path, lines.join(", "));
        }
        out.push('\n');
    }
}

fn unexplained(out: &mut String, entries: &[Unexplained]) {
    let _ = writeln!(out, "## Unexplained\n");
    if entries.is_empty() {
        let _ = writeln!(out, "none");
        return;
    }
    let mut entries: Vec<&Unexplained> = entries.iter().collect();
    entries.sort_by_key(|entry| (&entry.path, unexplained_line(entry)));
    for entry in entries {
        let what = match &entry.kind {
            UnexplainedKind::Unmapped(refusal) => format!(
                "{}: {} {}",
                line(refusal.line),
                code(refusal),
                first_line(&refusal.message)
            ),
            UnexplainedKind::ProgramRefused(refusal) => {
                format!(
                    "the second output refused the program: {}",
                    refused(refusal)
                )
            }
            UnexplainedKind::Panicked { compile, message } => {
                let which = match compile {
                    Compile::Existing => "the existing compile",
                    Compile::Second => "the second output",
                };
                format!("{which} panicked: {}", first_line(message))
            }
        };
        let _ = writeln!(out, "- `{}`, {what}", entry.path);
    }
}

fn unexplained_line(entry: &Unexplained) -> Option<usize> {
    match &entry.kind {
        UnexplainedKind::Unmapped(refusal) => refusal.line,
        UnexplainedKind::ProgramRefused(_) | UnexplainedKind::Panicked { .. } => None,
    }
}

fn refused(refusal: &SourceRefusal) -> String {
    match refusal {
        SourceRefusal::NotParsed { module, errors } => format!(
            "module `{}` does not parse ({})",
            module.to_dotted(),
            errors
                .first()
                .map_or("no error given", |error| first_line(&error.message))
        ),
        SourceRefusal::ImportNotCompiled { module, import } => format!(
            "module `{}` imports `{}`, which the program did not compile",
            module.to_dotted(),
            import.to_dotted()
        ),
        SourceRefusal::TemplateMissing { definition } => {
            format!("the existing compile made no template for {definition:?}")
        }
    }
}

fn code(refusal: &Refusal) -> String {
    refusal
        .code
        .map_or_else(|| "(no code)".to_owned(), |code| format!("`{code:?}`"))
}

fn line(line: Option<usize>) -> String {
    line.map_or_else(|| "no line".to_owned(), |line| format!("line {line}"))
}

fn first_line(message: &str) -> &str {
    message.lines().next().unwrap_or("")
}

fn counted(count: usize, noun: &str) -> String {
    if count == 1 {
        format!("1 {noun}")
    } else {
        format!("{count} {noun}s")
    }
}
