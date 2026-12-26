//! The loader refuses what no entry may carry, and says what it was.

use crate::entry::EntryRecord;

const VALID_HEAD: &str = r#"tests = "A definition's constraint is checked on its instance."
rule = "decision 7"
provenance = "design 14.7"
needs = ["instance", "constraint"]
answer_basis = "stated"
"#;

const VALID_ROW: &str = r#"
[[expect]]
path = "Bolt/constraint[0]"
verdict = "satisfied"
"#;

fn refusal(text: &str) -> String {
    match EntryRecord::from_toml(text) {
        Ok(_) => panic!("the loader accepted an entry it must refuse:\n{text}"),
        Err(error) => error.to_string(),
    }
}

#[test]
fn an_unknown_key_is_refused_by_name() {
    let valid = format!("{VALID_HEAD}{VALID_ROW}");
    if let Err(error) = EntryRecord::from_toml(&valid) {
        panic!("the unseeded entry must load, so the refusals below are about the key: {error}");
    }

    let at_top_level = format!("{VALID_HEAD}colour = \"red\"\n{VALID_ROW}");
    let message = refusal(&at_top_level);
    assert!(
        message.contains("unknown field `colour`"),
        "a top-level unknown key must be refused by name, got: {message}"
    );

    let in_a_row = format!("{VALID_HEAD}{VALID_ROW}colour = \"red\"\n");
    let message = refusal(&in_a_row);
    assert!(
        message.contains("unknown field `colour`"),
        "an unknown key in an [[expect]] row must be refused by name, got: {message}"
    );
}

#[test]
fn a_path_the_text_form_cannot_read_is_refused_naming_it() {
    let valid = format!("{VALID_HEAD}{VALID_ROW}");
    if let Err(error) = EntryRecord::from_toml(&valid) {
        panic!("the unseeded entry must load, so the refusals below are about the path: {error}");
    }

    let in_path = format!(
        "{VALID_HEAD}\n[[expect]]\npath = \"Bolt/constraint[x]\"\nverdict = \"satisfied\"\n"
    );
    let in_same_as = format!(
        "{VALID_HEAD}{VALID_ROW}\n[[expect]]\npath = \"Bolt/summary\"\nsame_as = \"Bolt/summary[\"\n"
    );
    let in_candidates = format!(
        "{VALID_HEAD}{VALID_ROW}\n[[candidates.unknown]]\npath = \"Bolt/auto[a]\"\nvalues = [\"12mm\"]\n"
    );
    for (key, text, entry) in [
        ("[[expect]] path", "Bolt/constraint[x]", in_path),
        ("same_as", "Bolt/summary[", in_same_as),
        ("[[candidates.unknown]] path", "Bolt/auto[a]", in_candidates),
    ] {
        let message = refusal(&entry);
        assert!(
            message.contains(text),
            "a {key} the text form cannot read must be refused naming `{text}`, got: {message}"
        );
    }
}

/// An entry whose one row is a compile error, with `code_line` beside it.
fn compile_error_entry(needs: &str, code_line: &str) -> String {
    format!(
        r#"tests = "A `let` written in a sub's braces is read only there."
rule = "decision D10(f)"
provenance = "design Part 4"
needs = [{needs}]
answer_basis = "stated"

[[expect]]
compile_error = "`zz` is a `let` written in the braces of `s` and can be read only there"
{code_line}
"#
    )
}

#[test]
fn a_compile_error_row_carries_a_real_code() {
    let unknown = compile_error_entry(r#""compile-error""#, r#"code = "NoSuchCode""#);
    let message = refusal(&unknown);
    assert!(
        message.contains("NoSuchCode"),
        "an unknown code must be refused by name, got: {message}"
    );

    let uncoded = compile_error_entry(r#""compile-error", "braces""#, "");
    let message = refusal(&uncoded);
    assert!(
        message.contains("a `compile_error` row needs a `code`"),
        "a compile error of the instance plan with no code must be refused, got: {message}"
    );

    let owned_elsewhere =
        compile_error_entry(r#""compile-error", "braces", "required-arguments""#, "");
    if let Err(error) = EntryRecord::from_toml(&owned_elsewhere) {
        panic!(
            "an entry needing a word owned outside the instance plan may leave out the code: {error}"
        );
    }

    let coded = compile_error_entry(
        r#""compile-error""#,
        r#"code = "PrivateLetReadFromAnotherDefinition""#,
    );
    if let Err(error) = EntryRecord::from_toml(&coded) {
        panic!("a row naming a declared code must load: {error}");
    }
}

/// The words an entry of the solve plan needs for every form below to
/// load.
const EVERY_SOLVE_WORD: &str = r#""instance", "constraint", "unknown", "counts", "gap-origins", "groups", "measure", "reference", "objective", "solve-report", "settings", "real-search", "rooms-search", "nested-point", "result-in-solve", "path-argument", "claim", "decided-below""#;

/// An entry of the solve plan needing `needs`, with `head` after its prose
/// keys and `rows` as its rows.
fn solve_entry(needs: &str, head: &str, rows: &str) -> String {
    format!(
        r#"tests = "A solve's answers, in this PRD's forms."
rule = "docs/prds/solve-on-the-core.md section 5.11"
provenance = "seeded"
needs = [{needs}]
answer_basis = "stated"
{head}
{rows}"#
    )
}

/// One row of the single run, about the root `Asm`.
fn single_row(body: &str) -> String {
    format!("\n[[expect]]\npath = \"Asm.x\"\n{body}\n")
}

const ACCEPTED_HEAD: &str = r#"options_not_picked = "the old engine's answer"
candidates_line = { holds = "partly", text = "partly. `Asm`: yes. `Rig`: no: real-valued.", roots_yes = ["Asm"] }

[settings]
path_depth = 8
real_search_steps = 500
discrete_combinations = 100000
integer_domain_values = 1000
mixed_discrete_combinations = 64
real_range = { length = { low = "0.001 mm", high = "10 m" }, angle = { low = "-360 deg", high = "360 deg" }, other = { low = "-1000000", high = "1000000" } }

[[candidates.unknown]]
path = "Asm/auto[a.len]"
values = ["40mm", "48mm"]
by_halving = true
"#;

const ACCEPTED_ROWS: &str = r#"
[[expect]]
path = "Asm.a.len"
decision = { word = "decided", value = "48 mm", settled_by = { by = "objective", rank = 0 }, notes = [{ kind = "strict-bound" }] }
nested_point = "built"
tolerance = { of = "Asm/auto[a.len]", times = 0.25 }
as_written = "48 mm (decided)"

[[expect]]
path = "Asm.a.len"
decision = { word = "none-found", tie = ["Asm.a/constraint[1]"], stopped_by = { setting = "real_search_steps", value = 500 } }
nested_point = "unbuilt"

[[expect]]
path = "Asm.n"
decision = { word = "decided", one_of = ["1", "2", "3", "4"], settled_by = { by = "default" } }

[[expect]]
path = "Asm.p"
failure = { code = "not-built-yet", task = 12086, kind = "several tied real unknowns" }
rooms_search = "unbuilt"

[[expect]]
path = "Asm.p"
decision = { word = "decided", value = "4 mm" }
rooms_search = "built"

[[expect]]
path = "Rig.gap"
decision = { word = "decided", range = { above = "1 mm", at_most = "1.001 mm" }, settled_by = { by = "objective", rank = 1 } }
run = "searches"

[[expect]]
path = "Asm.t"
decision = { word = "decided", near = { value = "3.06", within = "0.000001" }, settled_by = { by = "pinned" } }

[[expect]]
path = "Asm.b"
decision = { word = "decided", range = { at_least = "2 mm", below = "3 mm" } }

[[expect]]
path = "Asm.m"
decision = { word = "decided", value = "3 mm", settled_by = { by = "objective", rank = 0, line = "minimize self.m.leaf.mass" } }

[[expect]]
path = "Asm.m"
decision = { word = "decided", settled_by = { by = "default", stretch = { low = "3 mm", high = "9 mm" } } }

[[expect]]
path = "Asm.c"
decision = { word = "objectives-conflict", conflict = { rank = 0, objectives = [{ writer = "Asm.a", line = "minimize len" }, { writer = "Asm.p", line = "maximize h" }] } }

[[expect]]
path = "Asm.e"
decision = { word = "objective-undetermined", undetermined_term = { rank = 0, term = "self.rate * len", cause = "Asm.rate" } }

[[expect]]
path = "Asm.x"
decision = { word = "no-value-fits", named = ["Asm/constraint[0]"], inner = { path = "Asm.i/solves", word = "no-value-fits" } }

[[expect]]
path = "Asm.y"
decision = { word = "not-unique", shown = ["2", "8"] }

[[expect]]
path = "Asm.z"
decision = { word = "not-unique", shown_from = ["1", "2", "3", "4"] }

[[expect]]
path = "Asm.n"
decision = { word = "none-found", stopped_by = { range_edge = "lower", missing_bound = "below" } }
settings = { integer_domain_values = 10 }

[[expect]]
path = "Asm.s"
decision = { word = "none-found", stopped_by = "no-candidates" }

[[expect]]
path = "Asm.r"
decision = { word = "none-found", stopped_by = { setting = "path_depth", value = 5 } }

[[expect]]
path = "Asm.b.len"
decision = { word = "presence-undetermined", cause = "Asm.use_b" }

[[expect]]
path = "Asm.f"
decision = { word = ["decided", "none-found"] }

[[expect]]
path = "Asm.k"
failure = { code = "not-built-yet", task = 11678, kind = "objectives from two places on one solve", objectives = ["maximize y", "minimize len"] }

[[expect]]
path = "Asm.j"
failure = { code = "blocked", blocked_by = "Asm.blank" }

[[expect]]
path = "Asm.h"
failure = "cycle"

[[expect]]
path = "Asm/auto[a.len]"
counts = { constraints = ["Asm/constraint[0]"], not = ["Asm/constraint[1]"] }

[[expect]]
path = "Asm.b"
ties = { unknowns = ["Asm.a", "Asm.b"], by = ["Asm/constraint[2]"] }

[[expect]]
path = "Asm/constraint[0]"
gap = { starts_at = ["Asm.load"] }

[[expect]]
path = "Asm.stress"
affected_by = ["Asm.load"]

[[expect]]
path = "Asm/solves"
groups = [["Asm.a", "Asm.b"], ["Asm.c"]]

[[expect]]
path = "Asm/constraint[1]"
measure = { differences = ["2 mm", "-1 mm"] }

[[expect]]
path = "Asm/constraint[2]"
measure = "none"

[[expect]]
path = "Asm/summary"
counts_failure = "Asm/solves"

[[expect]]
path = "Asm"
report = { solves = ["Asm.a/solves", "Asm.b/solves"], closing_reads = ["len = self.b.k", "len = self.a.k"], auto_at = ["Asm.a.k", "Asm.b.k"] }

[[expect]]
path = "Asm"
check = "passes-with-partial-flag"

[[expect]]
path = "Asm/solves"
not_failed = {}

[[expect]]
path = "Asm.len"
value = "220/3 mm"

[[expect]]
path = "Text.s"
value = '"acme"'
run = "searches"

[[expect]]
path = "TopUser/solves"
ranks = { part = ["TopUser.m.leaf.t"], ranks = [{ did = "narrowed", terms = [{ writer = "TopUser", line = "maximize self.m.leaf.t", sense = "maximize" }] }, { did = "not-reached", terms = [{ writer = "TopUser.m.leaf", line = "minimize t", sense = "minimize", in_braces_of = "TopUser.m" }] }] }

[[expect]]
path = "AsmUnclaimed/constraint[0]"
hint = [{ unknown = "AsmUnclaimed.a.t", decided_in = "Wall", claim_line = "sub a : Wall { rho = 2   t = auto }" }]

[[expect]]
path = "Chk/constraint[0]"
hint = []

[[expect]]
path = "Top.m.leaf"
problem = { unknowns = [] }

[[expect]]
path = "Root8.c.m"
identical_to = "Root8.d.m"

[[expect]]
path = "Root8.a.m"
not_identical_to = "Root8.c.m"

[[expect]]
path = "Asm.t"
duty = { away_from_edge = "agree-within-declared-tolerance" }

[[expect]]
path = "Asm.t"
duty = { at_edge = ["decided", "none-found"] }
"#;

fn accepted_entry() -> String {
    solve_entry(EVERY_SOLVE_WORD, ACCEPTED_HEAD, ACCEPTED_ROWS)
}

#[test]
fn every_form_of_the_solve_plan_loads() {
    if let Err(error) = EntryRecord::from_toml(&accepted_entry()) {
        panic!("an entry holding every form of the solve plan must load: {error}");
    }
}

/// Asserts that `text` is refused with a message naming each of `named`.
fn refused_naming(case: &str, text: &str, named: &[&str]) {
    let message = refusal(text);
    for name in named {
        assert!(
            message.contains(name),
            "{case}: the refusal must name {name}, got: {message}"
        );
    }
}

#[test]
fn an_unknown_decision_word_is_refused_by_name() {
    let text = solve_entry(
        EVERY_SOLVE_WORD,
        "",
        &single_row(r#"decision = { word = "chosen" }"#),
    );
    refused_naming("an unknown decision word", &text, &["chosen"]);
}

#[test]
fn an_unknown_form_key_in_a_solve_row_is_refused_by_name() {
    let text = solve_entry(
        EVERY_SOLVE_WORD,
        "",
        &single_row(r#"verdict_measure = "2 mm""#),
    );
    refused_naming(
        "an unknown form key",
        &text,
        &["unknown field `verdict_measure`"],
    );
}

#[test]
fn an_unknown_note_kind_or_note_key_is_refused_by_name() {
    for (case, decision, name) in [
        (
            "an unknown note kind",
            r#"decision = { word = "decided", notes = [{ kind = "loose-bound" }] }"#,
            "loose-bound",
        ),
        (
            "an unknown key of a note",
            r#"decision = { word = "decided", notes = [{ kind = "strict-bound", colour = "red" }] }"#,
            "colour",
        ),
    ] {
        let text = solve_entry(EVERY_SOLVE_WORD, "", &single_row(decision));
        refused_naming(case, &text, &[name]);
    }
}

/// The cost margin a `Money` objective once carried, which the amendment of
/// 2026-12-15 retired with the word `cost-forms`.
const RETIRED_COST_MARGIN: &str = "cost_margin = { fraction = 0.02, floor = 1e-9 }";

#[test]
fn each_name_the_amendment_removed_is_refused_by_name() {
    let strict_bound = solve_entry(
        EVERY_SOLVE_WORD,
        "",
        &single_row(r#"decision = { word = "decided", notes = [{ kind = "strict-bound" }] }"#),
    );
    if let Err(error) = EntryRecord::from_toml(&strict_bound) {
        panic!("the note `strict-bound` is kept, so a decision carrying it must load: {error}");
    }

    let every_word = EVERY_SOLVE_WORD;
    let cost_forms = r#""instance", "constraint", "unknown", "reference", "cost-forms""#;
    let in_settings = format!("[settings]\n{RETIRED_COST_MARGIN}\n");
    let in_a_row = format!("verdict = \"satisfied\"\nsettings = {{ {RETIRED_COST_MARGIN} }}");
    let cases: [(&str, &str, &str, &str, &[&str]); 9] = [
        (
            "a decision pinning `terms`",
            every_word,
            "",
            r#"decision = { word = "decided", terms = "own-objective" }"#,
            &["`terms`", "`settled_by`"],
        ),
        (
            "a decision pinning `warnings`",
            every_word,
            "",
            r#"decision = { word = "decided", warnings = ["free-took-one"] }"#,
            &["`warnings`", "free-took-one"],
        ),
        (
            "the note `container-objective-not-applied`",
            every_word,
            "",
            r#"decision = { word = "decided", notes = [{ kind = "container-objective-not-applied", objective = "minimize u", task = 11678 }] }"#,
            &["container-objective-not-applied"],
        ),
        (
            "the note `robustness-floor-applied`",
            every_word,
            "",
            r#"decision = { word = "decided", notes = [{ kind = "robustness-floor-applied" }] }"#,
            &["robustness-floor-applied"],
        ),
        (
            "`cost_margin` in `[settings]`",
            every_word,
            &in_settings,
            r#"verdict = "satisfied""#,
            &["`cost_margin`"],
        ),
        (
            "`cost_margin` in a row's `settings`",
            every_word,
            "",
            &in_a_row,
            &["`cost_margin`"],
        ),
        (
            "`needs` listing `cost-forms`",
            cost_forms,
            "",
            r#"verdict = "satisfied""#,
            &["`cost-forms`"],
        ),
        (
            "a `differs_from` row",
            every_word,
            "",
            r#"differs_from = { path = "Asm.v", by_more_than = "1 mm" }"#,
            &["`differs_from`"],
        ),
        (
            "a `near_path` row",
            every_word,
            "",
            r#"near_path = { path = "Asm.w", within = "0.001 mm" }"#,
            &["`near_path`"],
        ),
    ];

    let mut still_read: Vec<String> = Vec::new();
    for (case, needs, head, row, named) in cases {
        let text = solve_entry(needs, head, &single_row(row));
        match EntryRecord::from_toml(&text) {
            Ok(_) => still_read.push(format!("{case}: the entry loads")),
            Err(error) => {
                let message = error.to_string();
                for name in named {
                    if !message.contains(name) {
                        still_read.push(format!(
                            "{case}: the refusal does not name {name}: {message}"
                        ));
                    }
                }
            }
        }
    }
    assert!(
        still_read.is_empty(),
        "every name the amendment removed (docs/prds/solve-on-the-core.md section 5.11, \
         \"As amended (α₂)\") must be refused by name:\n{}",
        still_read.join("\n")
    );
}

#[test]
fn an_unknown_setting_is_refused_by_name() {
    let in_table = solve_entry(
        EVERY_SOLVE_WORD,
        "[settings]\nreal_steps = 5\n",
        &single_row(r#"verdict = "satisfied""#),
    );
    refused_naming("an unknown `[settings]` key", &in_table, &["real_steps"]);

    let in_row = solve_entry(
        EVERY_SOLVE_WORD,
        "",
        &single_row("verdict = \"satisfied\"\nsettings = { real_steps = 5 }"),
    );
    refused_naming("an unknown row-level setting", &in_row, &["real_steps"]);

    let in_stopped_by = solve_entry(
        EVERY_SOLVE_WORD,
        "",
        &single_row(
            r#"decision = { word = "none-found", stopped_by = { setting = "real_steps", value = 5 } }"#,
        ),
    );
    refused_naming(
        "an unknown setting in `stopped_by`",
        &in_stopped_by,
        &["real_steps"],
    );
}

/// The three rows section 5.10 adds for the default are the table's once
/// leaf μ (#11849) adds them; until then each is refused wherever a setting
/// is named, naming the key and its owner, never as an unknown name.
#[test]
fn each_setting_leaf_mu_adds_is_refused_naming_its_owner() {
    for key in [
        "default_scan_steps",
        "default_scan_steps_per_decade",
        "default_stretch_ends",
    ] {
        let in_table = solve_entry(
            EVERY_SOLVE_WORD,
            &format!("[settings]\n{key} = 5\n"),
            &single_row(r#"verdict = "satisfied""#),
        );
        refused_naming(
            &format!("`{key}` in `[settings]`"),
            &in_table,
            &[key, "#11849"],
        );

        let in_row = solve_entry(
            EVERY_SOLVE_WORD,
            "",
            &single_row(&format!(
                "verdict = \"satisfied\"\nsettings = {{ {key} = 5 }}"
            )),
        );
        refused_naming(
            &format!("`{key}` in a row's `settings`"),
            &in_row,
            &[key, "#11849"],
        );

        let in_stopped_by = solve_entry(
            EVERY_SOLVE_WORD,
            "",
            &single_row(&format!(
                r#"decision = {{ word = "none-found", stopped_by = {{ setting = "{key}", value = 5 }} }}"#
            )),
        );
        refused_naming(
            &format!("`{key}` in `stopped_by`"),
            &in_stopped_by,
            &[key, "#11849"],
        );
    }
}

/// A value the settings table cannot take is refused where the entry is
/// read, whether or not the entry is ready (this one needs words no leaf
/// has built): a `real_range` whose low is not below its high, in
/// `[settings]` and in a row's `settings`, naming the setting, the side and
/// why.
#[test]
fn a_range_the_table_cannot_take_is_refused_where_the_entry_is_read() {
    let range = r#"real_range = { length = { low = "2 m", high = "1 mm" } }"#;
    let named = ["`real_range`", "its `length` low", "is not below its high"];
    let in_table = solve_entry(
        EVERY_SOLVE_WORD,
        &format!("[settings]\n{range}\n"),
        &single_row(r#"verdict = "satisfied""#),
    );
    refused_naming(
        "a `real_range` the table cannot take in `[settings]`",
        &in_table,
        &named,
    );

    let in_row = solve_entry(
        EVERY_SOLVE_WORD,
        "",
        &single_row(&format!(
            "verdict = \"satisfied\"\nsettings = {{ {range} }}"
        )),
    );
    refused_naming(
        "a `real_range` the table cannot take in a row's `settings`",
        &in_row,
        &named,
    );
}

/// An edited session keeps the inputs it was loaded with, so a row asked
/// after an edit cannot be asked under settings of its own.
#[test]
fn a_row_after_an_edit_cannot_set_settings() {
    let text = solve_entry(
        EVERY_SOLVE_WORD,
        "[[edits]]\ndefinition = \"A\"\nreplace = \"1mm\"\nby = \"2mm\"\n",
        &single_row(
            "verdict = \"satisfied\"\nafter_edit = 1\nsettings = { discrete_combinations = 5 }",
        ),
    );
    refused_naming(
        "a row after an edit with settings",
        &text,
        &["after_edit", "settings"],
    );
}

#[test]
fn a_row_asks_solve_settings_only_so_a_row_level_path_depth_is_refused() {
    let text = solve_entry(
        EVERY_SOLVE_WORD,
        "",
        &single_row("verdict = \"satisfied\"\nsettings = { path_depth = 5 }"),
    );
    refused_naming("a row-level `path_depth`", &text, &["path_depth"]);
}

#[test]
fn only_an_unknown_settings_key_is_refused_offering_path_depth() {
    let unknown = solve_entry(
        EVERY_SOLVE_WORD,
        "[settings]\nreal_steps = 5\n",
        &single_row(r#"verdict = "satisfied""#),
    );
    refused_naming(
        "an unknown `[settings]` key",
        &unknown,
        &["real_steps", "`real_range`", "`path_depth`"],
    );

    let malformed = solve_entry(
        EVERY_SOLVE_WORD,
        "[settings]\nreal_range = \"x\"\n",
        &single_row(r#"verdict = "satisfied""#),
    );
    let message = refusal(&malformed);
    assert!(
        message.contains("`real_range`"),
        "a malformed value of a known setting is refused naming the setting, got: {message}"
    );
    assert!(
        !message.contains("path_depth"),
        "a malformed value of a known setting is no unknown key, so its refusal offers no \
         other key, got: {message}"
    );
}

#[test]
fn an_unknown_failure_code_in_the_table_form_is_refused_by_name() {
    let text = solve_entry(
        EVERY_SOLVE_WORD,
        "",
        &single_row(r#"failure = { code = "exploded" }"#),
    );
    refused_naming("an unknown failure code", &text, &["exploded"]);
}

#[test]
fn a_failure_table_key_beside_the_wrong_code_is_refused() {
    for (case, failure, name) in [
        (
            "objectives beside a code that is not not-built-yet",
            r#"failure = { code = "cycle", objectives = ["minimize u"] }"#,
            "objectives",
        ),
        (
            "blocked_by beside a code that is not blocked",
            r#"failure = { code = "cycle", blocked_by = "Asm.blank" }"#,
            "blocked_by",
        ),
    ] {
        let text = solve_entry(EVERY_SOLVE_WORD, "", &single_row(failure));
        refused_naming(case, &text, &[name]);
    }
}

#[test]
fn a_row_for_the_searches_on_an_entry_with_no_search_word_is_refused() {
    let text = solve_entry(
        r#""instance", "constraint""#,
        "",
        &single_row("verdict = \"satisfied\"\nrun = \"searches\""),
    );
    refused_naming(
        "`run = \"searches\"` with no search word",
        &text,
        &["no run"],
    );
}

#[test]
fn a_nested_point_gate_needs_its_word_and_a_none_found_for_unbuilt() {
    let without_word = solve_entry(
        r#""instance", "constraint", "real-search""#,
        "",
        &single_row("verdict = \"satisfied\"\nnested_point = \"built\""),
    );
    refused_naming(
        "`nested_point` with no `nested-point` need",
        &without_word,
        &["`nested-point`"],
    );

    let unbuilt_on_a_value = solve_entry(
        EVERY_SOLVE_WORD,
        "",
        &single_row(
            "decision = { word = \"decided\", value = \"48 mm\" }\nnested_point = \"unbuilt\"",
        ),
    );
    refused_naming(
        "`nested_point = \"unbuilt\"` on a decided row",
        &unbuilt_on_a_value,
        &["`nested_point = \"unbuilt\"`", "none-found"],
    );
}

#[test]
fn a_rooms_search_gate_needs_its_word_and_a_not_built_yet_for_unbuilt() {
    let without_word = solve_entry(
        r#""instance", "constraint", "real-search""#,
        "",
        &single_row("verdict = \"satisfied\"\nrooms_search = \"built\""),
    );
    refused_naming(
        "`rooms_search` with no `rooms-search` need",
        &without_word,
        &["`rooms-search`"],
    );

    let unbuilt_on_a_value = solve_entry(
        EVERY_SOLVE_WORD,
        "",
        &single_row(
            "decision = { word = \"decided\", value = \"48 mm\" }\nrooms_search = \"unbuilt\"",
        ),
    );
    refused_naming(
        "`rooms_search = \"unbuilt\"` on a decided row",
        &unbuilt_on_a_value,
        &["`rooms_search = \"unbuilt\"`", "not-built-yet"],
    );
}

#[test]
fn a_row_gated_on_both_row_gating_words_is_refused_naming_both_keys() {
    let text = solve_entry(
        EVERY_SOLVE_WORD,
        "",
        &single_row(
            "decision = { word = \"none-found\" }\nnested_point = \"unbuilt\"\n\
             rooms_search = \"unbuilt\"",
        ),
    );
    refused_naming(
        "a row writing both `nested_point` and `rooms_search`",
        &text,
        &["`nested_point`", "`rooms_search`", "one word at most"],
    );
}

#[test]
fn what_a_decision_carries_needs_solve_report() {
    let needs = r#""instance", "constraint", "unknown", "reference", "objective", "settings", "real-search""#;
    for (key, decision) in [
        (
            "notes",
            r#"{ word = "decided", notes = [{ kind = "strict-bound" }] }"#,
        ),
        (
            "named",
            r#"{ word = "no-value-fits", named = ["Asm/constraint[0]"] }"#,
        ),
        (
            "inner",
            r#"{ word = "no-value-fits", inner = { path = "Asm.i/solves", word = "no-value-fits" } }"#,
        ),
        ("shown", r#"{ word = "not-unique", shown = ["2", "8"] }"#),
        (
            "shown_from",
            r#"{ word = "not-unique", shown_from = ["1", "2", "3"] }"#,
        ),
        (
            "stopped_by",
            r#"{ word = "none-found", stopped_by = "no-candidates" }"#,
        ),
        (
            "tie",
            r#"{ word = "none-found", tie = ["Asm/constraint[0]"] }"#,
        ),
        (
            "cause",
            r#"{ word = "presence-undetermined", cause = "Asm.use_b" }"#,
        ),
        (
            "settled_by",
            r#"{ word = "decided", settled_by = { by = "pinned" } }"#,
        ),
        (
            "conflict",
            r#"{ word = "objectives-conflict", conflict = { rank = 0, objectives = [{ writer = "Asm.a", line = "minimize len" }, { writer = "Asm.p", line = "maximize h" }] } }"#,
        ),
        (
            "undetermined_term",
            r#"{ word = "objective-undetermined", undetermined_term = { rank = 0, term = "self.rate * len", cause = "Asm.rate" } }"#,
        ),
    ] {
        let text = solve_entry(needs, "", &single_row(&format!("decision = {decision}")));
        refused_naming(
            &format!("a decision carrying `{key}` with no `solve-report`"),
            &text,
            &[key, "`solve-report`"],
        );
    }
}

#[test]
fn a_decision_word_of_a_written_objective_needs_objective() {
    for word in ["objectives-conflict", "objective-undetermined"] {
        let text = solve_entry(
            r#""instance", "constraint", "unknown", "reference""#,
            "",
            &single_row(&format!("decision = {{ word = \"{word}\" }}")),
        );
        refused_naming(
            &format!("a bare `{word}` with no `objective`"),
            &text,
            &[word, "`objective`"],
        );
    }
}

#[test]
fn a_setting_needs_the_word_settings() {
    let needs = r#""instance", "constraint", "unknown", "solve-report", "real-search""#;
    for (case, head, row) in [
        (
            "`stopped_by` naming a setting",
            "",
            r#"decision = { word = "none-found", stopped_by = { setting = "real_search_steps", value = 500 } }"#,
        ),
        (
            "`stopped_by` naming the range edge",
            "",
            r#"decision = { word = "none-found", stopped_by = { range_edge = "upper", missing_bound = "above" } }"#,
        ),
        (
            "a row-level `settings`",
            "",
            "verdict = \"satisfied\"\nsettings = { integer_domain_values = 10 }",
        ),
        (
            "a `[settings]` solve key",
            "[settings]\ninteger_domain_values = 10\n",
            r#"verdict = "satisfied""#,
        ),
    ] {
        let text = solve_entry(needs, head, &single_row(row));
        refused_naming(case, &text, &["`settings`"]);
    }
}

#[test]
fn each_relation_measure_and_groups_form_needs_its_owners_word() {
    for (form, row, word) in [
        (
            "counts",
            r#"counts = { constraints = ["Asm/constraint[0]"], not = [] }"#,
            "`counts`",
        ),
        (
            "ties",
            r#"ties = { unknowns = ["Asm.a"], by = ["Asm/constraint[0]"] }"#,
            "`counts`",
        ),
        (
            "gap",
            r#"gap = { starts_at = ["Asm.load"] }"#,
            "`gap-origins`",
        ),
        (
            "affected_by",
            r#"affected_by = ["Asm.load"]"#,
            "`gap-origins`",
        ),
        ("groups", r#"groups = [["Asm.a"]]"#, "`groups`"),
        ("measure", r#"measure = "none""#, "`measure`"),
        (
            "duty",
            r#"duty = { away_from_edge = "agree-within-declared-tolerance" }"#,
            "`result-in-solve`",
        ),
    ] {
        let text = solve_entry(
            r#""instance", "constraint", "unknown""#,
            "",
            &single_row(row),
        );
        refused_naming(&format!("`{form}` without its word"), &text, &[form, word]);
    }
}

#[test]
fn each_report_failure_and_tolerance_form_needs_its_owners_word() {
    for (key, row, word) in [
        (
            "check",
            r#"check = "passes-with-partial-flag""#,
            "`solve-report`",
        ),
        (
            "counts_failure",
            r#"counts_failure = "Asm/solves""#,
            "`solve-report`",
        ),
        (
            "blocked_by",
            r#"failure = { code = "blocked", blocked_by = "Asm.blank" }"#,
            "`solve-report`",
        ),
        (
            "task",
            r#"failure = { code = "not-built-yet", task = 11678 }"#,
            "`groups`",
        ),
        (
            "kind",
            r#"failure = { code = "not-built-yet", kind = "objectives from two places on one solve" }"#,
            "`groups`",
        ),
        (
            "objectives",
            r#"failure = { code = "not-built-yet", objectives = ["maximize y"] }"#,
            "`objective`",
        ),
        ("not_failed", "not_failed = {}", "`objective`"),
        (
            "tolerance",
            "value = \"3 mm\"\ntolerance = { of = \"Asm.x\", times = 0.25 }",
            "`real-search`",
        ),
    ] {
        let text = solve_entry(
            r#""instance", "constraint", "unknown""#,
            "",
            &single_row(row),
        );
        refused_naming(&format!("`{key}` without its word"), &text, &[key, word]);
    }

    let objectives_and_task = solve_entry(
        r#""instance", "constraint", "unknown", "objective""#,
        "",
        &single_row(
            r#"failure = { code = "not-built-yet", task = 11678, objectives = ["maximize y"] }"#,
        ),
    );
    refused_naming(
        "a failure pinning `objectives` and `task`, needing only `objective`",
        &objectives_and_task,
        &["task", "`groups`"],
    );
}

#[test]
fn each_form_of_the_objectives_rulings_needs_its_owners_word() {
    for (form, row, word) in [
        (
            "ranks",
            r#"ranks = { part = ["Asm.t"], ranks = [{ did = "narrowed", terms = [{ writer = "Asm", line = "minimize self.t", sense = "minimize" }] }] }"#,
            "`objective`",
        ),
        (
            "hint",
            r#"hint = [{ unknown = "Asm.a.t", claim_line = "sub a : Wall { t = auto }" }]"#,
            "`decided-below`",
        ),
        ("problem", "problem = { unknowns = [] }", "`claim`"),
        (
            "identical_to",
            r#"identical_to = "Asm.d""#,
            "`path-argument`",
        ),
        (
            "not_identical_to",
            r#"not_identical_to = "Asm.d""#,
            "`path-argument`",
        ),
    ] {
        let text = solve_entry(
            r#""instance", "constraint", "unknown""#,
            "",
            &single_row(row),
        );
        refused_naming(&format!("`{form}` without its word"), &text, &[form, word]);
    }
}

#[test]
fn a_part_s_ranks_are_refused_naming_what_is_wrong() {
    for (case, ranks, named) in [
        (
            "an unknown outcome of a rank",
            r#"ranks = { part = ["Asm.t"], ranks = [{ did = "stalled", terms = [{ writer = "Asm", line = "minimize self.t", sense = "minimize" }] }] }"#,
            "stalled",
        ),
        (
            "an unknown sense of a term",
            r#"ranks = { part = ["Asm.t"], ranks = [{ did = "narrowed", terms = [{ writer = "Asm", line = "minimize self.t", sense = "reduce" }] }] }"#,
            "reduce",
        ),
        (
            "no rank",
            r#"ranks = { part = ["Asm.t"], ranks = [] }"#,
            "no rank",
        ),
        (
            "a rank with no term",
            r#"ranks = { part = ["Asm.t"], ranks = [{ did = "flat", terms = [] }] }"#,
            "no term",
        ),
    ] {
        let text = solve_entry(EVERY_SOLVE_WORD, "", &single_row(ranks));
        refused_naming(case, &text, &[named]);
    }
}

/// An entry needing `needs` whose one row is `row`, written with no path.
fn entry_row(needs: &str, row: &str) -> String {
    solve_entry(needs, "", &format!("\n[[expect]]\n{row}\n"))
}

#[test]
fn a_compile_warning_row_names_the_leaf_that_raises_it() {
    for (case, needs, row) in [
        (
            "a compile warning raised by `path-argument`",
            r#""instance", "path-argument""#,
            "compile_warning = \"naming the second w = 6mm\"\nraised_by = \"path-argument\"",
        ),
        (
            "a compile warning with a declared code",
            r#""instance", "path-argument""#,
            "compile_warning = \"naming the second w = 6mm\"\nraised_by = \"path-argument\"\n\
             code = \"ObjectiveInert\"",
        ),
        (
            "no error and no warning, about `decided-below`'s warning",
            r#""instance", "decided-below""#,
            "compile = \"no-warning\"\nraised_by = \"decided-below\"",
        ),
    ] {
        if let Err(error) = EntryRecord::from_toml(&entry_row(needs, row)) {
            panic!("{case} must load: {error}");
        }
    }

    for (case, needs, row, named) in [
        (
            "a compile warning with no `raised_by`",
            r#""instance", "path-argument""#,
            "compile_warning = \"naming the second w = 6mm\"",
            &["`raised_by`"][..],
        ),
        (
            "a compile warning raised by a word whose leaf raises none",
            r#""instance", "claim""#,
            "compile_warning = \"naming the second w = 6mm\"\nraised_by = \"claim\"",
            &["`claim`", "`path-argument`", "`decided-below`"],
        ),
        (
            "a compile warning whose entry does not need its `raised_by` word",
            r#""instance", "claim""#,
            "compile_warning = \"naming the second w = 6mm\"\nraised_by = \"path-argument\"",
            &["`path-argument`"],
        ),
        (
            "`code` beside a verdict",
            r#""instance", "constraint""#,
            "path = \"Asm/constraint[0]\"\nverdict = \"satisfied\"\ncode = \"ObjectiveInert\"",
            &["`code`", "`compile_warning`"],
        ),
    ] {
        refused_naming(case, &entry_row(needs, row), named);
    }

    let beside_a_verdict = solve_entry(
        r#""instance", "constraint", "path-argument""#,
        "",
        &single_row("verdict = \"satisfied\"\nraised_by = \"path-argument\""),
    );
    refused_naming(
        "`raised_by` beside a verdict",
        &beside_a_verdict,
        &["`raised_by`", "`compile_warning`"],
    );
}

#[test]
fn a_not_parsed_row_takes_no_path_and_needs_no_word() {
    let row = "not_parsed = \"does not parse: the second output refuses it (NotParsed)\"";
    if let Err(error) = EntryRecord::from_toml(&entry_row(r#""instance""#, row)) {
        panic!("a `not_parsed` row with no path must load: {error}");
    }
    let with_path = entry_row(r#""instance""#, &format!("path = \"Asm\"\n{row}"));
    refused_naming(
        "a `not_parsed` row with a path",
        &with_path,
        &["`not_parsed`", "path"],
    );
}

/// An entry file that must not parse answers nothing else, so the compile
/// step compares a `not_parsed` row alone: any other row beside it would
/// load and never be compared.
#[test]
fn a_not_parsed_row_is_its_entrys_only_row() {
    let not_parsed = "\n[[expect]]\nnot_parsed = \"does not parse: the second output refuses it \
                      (NotParsed)\"\n";
    for (case, other, key) in [
        (
            "beside acceptance",
            "\n[[expect]]\ncompile = \"ok\"\n",
            "`compile`",
        ),
        (
            "beside a compile error",
            "\n[[expect]]\ncompile_error = \"an error\"\ncode = \"UnknownSubStructure\"\n",
            "`compile_error`",
        ),
        (
            "beside a verdict",
            "\n[[expect]]\npath = \"Asm/constraint[0]\"\nverdict = \"satisfied\"\n",
            "`verdict`",
        ),
        (
            "beside a second `not_parsed` row",
            not_parsed,
            "`not_parsed`",
        ),
    ] {
        for rows in [
            format!("{not_parsed}{other}"),
            format!("{other}{not_parsed}"),
        ] {
            let text = solve_entry(r#""instance", "constraint", "compile-error""#, "", &rows);
            refused_naming(
                &format!("a `not_parsed` row {case}"),
                &text,
                &["`not_parsed`", key, "only row"],
            );
        }
    }

    let after_an_edit = solve_entry(
        r#""instance""#,
        "[[edits]]\ndefinition = \"A\"\nreplace = \"1mm\"\nby = \"2mm\"\n",
        &format!("{not_parsed}after_edit = 1\n"),
    );
    refused_naming(
        "a `not_parsed` row after an edit",
        &after_an_edit,
        &["`not_parsed`", "`after_edit`", "as written"],
    );
}

#[test]
fn a_bare_not_built_yet_loads_with_no_word_of_the_solve_plan() {
    let text = solve_entry(
        r#""instance", "constraint", "unknown""#,
        "",
        &single_row(r#"failure = "not-built-yet""#),
    );
    if let Err(error) = EntryRecord::from_toml(&text) {
        panic!(
            "a bare `not-built-yet`, answered by leaf β, which owns no word, must load: {error}"
        );
    }
}

/// The words of the solve plan built before ε₂, which compares a decision:
/// γ₁'s, γ₂'s, ε₁'s and δ's (docs/prds/solve-on-the-core.md section 12.3).
const BUILT_BEFORE_THE_REFERENCE: &str =
    r#""instance", "constraint", "unknown", "counts", "gap-origins", "measure", "groups""#;

#[test]
fn a_decision_needs_a_word_built_at_or_after_the_reference() {
    let bare_decision = single_row(r#"decision = { word = "decided", value = "3 mm" }"#);
    let before = solve_entry(BUILT_BEFORE_THE_REFERENCE, "", &bare_decision);
    refused_naming(
        "a bare decision on an entry needing only words built before ε₂",
        &before,
        &["`decision`", "`reference`", "#11840"],
    );
    for word in ["reference", "objective", "real-search", "result-in-solve"] {
        let needs = format!(r#"{BUILT_BEFORE_THE_REFERENCE}, "{word}""#);
        let text = solve_entry(&needs, "", &bare_decision);
        if let Err(error) = EntryRecord::from_toml(&text) {
            panic!("a bare decision on an entry needing `{word}` must load: {error}");
        }
    }
}

#[test]
fn an_unknown_duty_is_refused_by_name() {
    for (case, row, named) in [
        (
            "an unknown agreement away from the edge",
            r#"duty = { away_from_edge = "agree-roughly" }"#,
            "agree-roughly",
        ),
        (
            "an unknown decision word at the edge",
            r#"duty = { at_edge = ["decided", "chosen"] }"#,
            "chosen",
        ),
        (
            "an unknown side of the edge",
            r#"duty = { at_the_edge = ["decided"] }"#,
            "at_the_edge",
        ),
        (
            "a duty naming both sides in one row",
            r#"duty = { away_from_edge = "agree-within-declared-tolerance", at_edge = ["decided"] }"#,
            "`away_from_edge` or `at_edge`",
        ),
    ] {
        let text = solve_entry(
            r#""instance", "constraint", "unknown", "result-in-solve""#,
            "",
            &single_row(row),
        );
        refused_naming(case, &text, &[named]);
    }
}

#[test]
fn a_halving_list_marks_its_root_and_needs_objective() {
    let accepted = EntryRecord::from_toml(&accepted_entry())
        .unwrap_or_else(|error| panic!("the accepted entry loads: {error}"));
    let asm = reify_core::PathName::new("Asm").expect("an identifier");
    assert_eq!(
        accepted.halving_roots(),
        std::collections::HashSet::from([reify_core::DefinitionName::new(None, asm)])
    );

    let head = "\n[[candidates.unknown]]\npath = \"Asm/auto[a.len]\"\n\
                values = [\"40mm\", \"48mm\"]\nby_halving = true\n";
    let text = solve_entry(
        r#""instance", "constraint", "unknown", "reference""#,
        head,
        &single_row(r#"value = "44 mm""#),
    );
    refused_naming(
        "a halving list with no `objective`",
        &text,
        &["`by_halving`", "`objective`"],
    );
}

#[test]
fn a_candidates_line_may_hold_yes_by_halving() {
    let text = solve_entry(
        EVERY_SOLVE_WORD,
        r#"candidates_line = { holds = "yes-by-halving", text = "yes, by halving [GATE θ₁, point 19]." }"#,
        &single_row(r#"verdict = "satisfied""#),
    );
    if let Err(error) = EntryRecord::from_toml(&text) {
        panic!("a candidates line holding `yes-by-halving` must load: {error}");
    }
}

#[test]
fn a_candidates_line_holds_one_of_four_answers() {
    let text = solve_entry(
        EVERY_SOLVE_WORD,
        r#"candidates_line = { holds = "maybe", text = "maybe." }"#,
        &single_row(r#"verdict = "satisfied""#),
    );
    refused_naming("an unknown `candidates_line.holds`", &text, &["maybe"]);
}

#[test]
fn a_row_compared_in_no_run_is_refused() {
    let head = r#"
[[candidates.unknown]]
path = "Asm/auto[a.len]"
values = ["40mm", "48mm"]
"#;
    let row = "\n[[expect]]\npath = \"Rig.gap\"\nverdict = \"satisfied\"\n";
    let text = solve_entry(
        r#""instance", "constraint", "unknown", "reference""#,
        head,
        row,
    );
    refused_naming(
        "a row about a root with no candidates, with no search word",
        &text,
        &["Rig.gap", "no run"],
    );
}
