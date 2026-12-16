//! The runs an entry has, and which of its rows each run compares and how
//! (docs/prds/solve-on-the-core.md section 5.11 and 12.5, "Two runs of one
//! entry"). This reads an entry's needs and rows alone; when a run is
//! ready is runs.rs's.
//!
//! An entry that lists candidates is run with the reference. An entry that
//! needs a search's word is also run with the searches, its candidates
//! ignored. An entry that does neither has one run. Rows are placed by
//! derivation and row keys: a row about a root that lists no candidates,
//! a row marked `run = "searches"` and a row gated `"unbuilt"` on a word
//! that gates rows (`nested_point`, `rooms_search`) are left out of the
//! reference run, as is a row gated `"built"` on `rooms-search` until that
//! word is built (its leaf builds the reference's side of the rooms
//! answers; expectation.rs `ROW_GATES`); in the run with the searches, a
//! row gated `"built"` is compared only once its word is built and an
//! `"unbuilt"` row only until then.
//! The single run compares every row but one marked for the searches. A
//! row about no path (the compile outcome, the roots) is the entry's, and
//! is compared once: in the reference where the entry has one, else in its
//! one run. The run with the searches waits for every word the reference
//! does, so it is never ready alone where the entry has a reference, and
//! such a row is compared once whichever runs are ready. A row is compared
//! exactly in every run, but
//! for a number in the run with the searches of an entry needing a search
//! that states a tolerance, which is compared within that tolerance, and
//! for a number about a root whose candidate list is marked `by_halving`
//! in the reference run, which is compared within the tolerance of the
//! reference's stretch finder (section 5.6 step 1).

use std::collections::HashSet;
use std::fmt;

use reify_core::DefinitionName;

use crate::expectation::{Expectation, Form, GateState, RowRun};
use crate::needs::Need;

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Run {
    /// With the reference, on the listed candidates.
    Reference,
    /// With the searches, the candidates ignored.
    Searches,
    /// The one run of an entry with neither candidates nor a search's word.
    Single,
}

impl fmt::Display for Run {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Run::Reference => "reference",
            Run::Searches => "searches",
            Run::Single => "single",
        })
    }
}

/// A run that is ready, with what places its rows.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ReadyRun {
    pub run: Run,
    pub built_gates: BuiltGates,
}

const _: () = assert!(
    Need::ALL.len() <= u64::BITS as usize,
    "BuiltGates holds one bit per word"
);

/// The words that gate rows (`Need::gates_rows`) that are built: a set of
/// words, one bit per word.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct BuiltGates(u64);

impl BuiltGates {
    /// The words among `words` that gate rows.
    pub fn of(words: impl IntoIterator<Item = Need>) -> BuiltGates {
        BuiltGates(
            words
                .into_iter()
                .filter(|word| word.gates_rows())
                .fold(0, |bits, word| bits | BuiltGates::bit(word)),
        )
    }

    pub fn contains(self, word: Need) -> bool {
        self.0 & BuiltGates::bit(word) != 0
    }

    fn bit(word: Need) -> u64 {
        1 << word as u32
    }
}

/// The runs of an entry needing `needs` whose candidates are listed for
/// `candidate_roots`.
pub fn runs_for(needs: &[Need], candidate_roots: &HashSet<DefinitionName>) -> Vec<Run> {
    let reference = !candidate_roots.is_empty();
    let searches = needs.iter().any(|need| need.is_search());
    match (reference, searches) {
        (false, false) => vec![Run::Single],
        (reference, searches) => [(reference, Run::Reference), (searches, Run::Searches)]
            .into_iter()
            .filter_map(|(has, run)| has.then_some(run))
            .collect(),
    }
}

/// Whether `ready` compares `row`, for an entry whose candidates are listed
/// for `candidate_roots`.
pub fn compared_in(
    row: &Expectation,
    ready: ReadyRun,
    candidate_roots: &HashSet<DefinitionName>,
) -> bool {
    let Some(path) = &row.path else {
        return ready.run != Run::Searches || candidate_roots.is_empty();
    };
    match ready.run {
        Run::Single => row.run != Some(RowRun::Searches),
        Run::Reference => {
            row.run != Some(RowRun::Searches)
                && row.gate.is_none_or(|gate| {
                    gate.compared_in_reference(ready.built_gates.contains(gate.word))
                })
                && candidate_roots.contains(path.root())
        }
        Run::Searches => match row.gate {
            None => true,
            Some(gate) => ready.built_gates.contains(gate.word) == (gate.state == GateState::Built),
        },
    }
}

/// Whether some run of an entry needing `needs`, with candidates listed for
/// `candidate_roots`, compares `row` under some set of the words that gate
/// rows: the row names one word at most, so with it built or not.
pub fn compared_in_some_run(
    row: &Expectation,
    needs: &[Need],
    candidate_roots: &HashSet<DefinitionName>,
) -> bool {
    let gate_sets = [
        BuiltGates::default(),
        BuiltGates::of(row.gate.map(|gate| gate.word)),
    ];
    runs_for(needs, candidate_roots).into_iter().any(|run| {
        gate_sets.into_iter().any(|built_gates| {
            let ready = ReadyRun { run, built_gates };
            compared_in(row, ready, candidate_roots)
        })
    })
}

/// How a run compares a row's answer.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Comparison {
    Exact,
    /// Within the tolerance a real search states (docs/prds/solve-on-the-core.md
    /// section 5.6), which leaf λ compares.
    WithinSearchTolerance,
    /// Within the tolerance of the reference's stretch finder, which halves
    /// between listed values to find the default's stretch (section 5.6
    /// step 1, decision D15), which leaf ζ (#11842) compares.
    WithinHalvingTolerance,
}

/// How `run` of an entry needing `needs` compares a row of `form` about a
/// root whose candidate list is marked `by_halving` (`halved`) or not:
/// where the form pins a number, within the search's tolerance in the run
/// with the searches of an entry needing a search that states a
/// tolerance, and within the halving tolerance in the reference run about
/// a halved root; exactly otherwise.
pub fn comparison(form: &Form, run: Run, needs: &[Need], halved: bool) -> Comparison {
    if !form.pins_a_number() {
        return Comparison::Exact;
    }
    match run {
        Run::Searches if needs.iter().any(|need| need.states_a_tolerance()) => {
            Comparison::WithinSearchTolerance
        }
        Run::Reference if halved => Comparison::WithinHalvingTolerance,
        _ => Comparison::Exact,
    }
}

#[cfg(test)]
mod tests {
    use std::collections::HashSet;

    use reify_core::{DefinitionName, PathName};
    use serde::Deserialize;

    use super::{BuiltGates, Comparison, ReadyRun, Run, compared_in, comparison};
    use crate::expectation::{Expectation, Form};
    use crate::needs::Need;

    #[derive(Deserialize)]
    struct Rows {
        expect: Vec<Expectation>,
    }

    fn rows(text: &str) -> Vec<Expectation> {
        toml::from_str::<Rows>(text)
            .unwrap_or_else(|error| panic!("the rows load: {error}"))
            .expect
    }

    fn needs(words: &[&str]) -> Vec<Need> {
        words
            .iter()
            .map(|word| Need::try_from(word.to_string()).unwrap_or_else(|error| panic!("{error}")))
            .collect()
    }

    /// `Asm`, the one root these rows list candidates for.
    fn asm_listed() -> HashSet<DefinitionName> {
        let asm = PathName::new("Asm").expect("an identifier");
        HashSet::from([DefinitionName::new(None, asm)])
    }

    const SEARCHED: &[&str] = &["instance", "unknown", "reference", "real-search"];

    /// Rows about `Asm`, whose candidates are listed, and about `Rig`, whose
    /// are not.
    const PLACED_ROWS: &str = r#"
[[expect]]
path = "Asm.x"
value = "1 mm"

[[expect]]
path = "Asm.y"
value = "2 mm"
run = "searches"

[[expect]]
path = "Asm.a.len"
decision = { word = "none-found" }
nested_point = "unbuilt"

[[expect]]
path = "Rig.gap"
value = "3 mm"

[[expect]]
path = "Asm.a.len"
value = "48 mm"
nested_point = "built"
"#;

    fn kept(rows: &[Expectation], run: ReadyRun, listed: &HashSet<DefinitionName>) -> Vec<usize> {
        (0..rows.len())
            .filter(|&at| compared_in(&rows[at], run, listed))
            .collect()
    }

    #[test]
    fn the_reference_leaves_out_rows_for_the_searches_and_rows_of_unlisted_roots() {
        for built in [&[][..], &[Need::NestedPoint]] {
            let run = under(Run::Reference, built);
            assert_eq!(kept(&rows(PLACED_ROWS), run, &asm_listed()), [0, 4]);
        }
    }

    #[test]
    fn the_searches_compare_a_nested_point_row_by_whether_its_word_is_built() {
        let before = under(Run::Searches, &[]);
        assert_eq!(
            kept(&rows(PLACED_ROWS), before, &asm_listed()),
            [0, 1, 2, 3]
        );
        let after = under(Run::Searches, &[Need::NestedPoint]);
        assert_eq!(kept(&rows(PLACED_ROWS), after, &asm_listed()), [0, 1, 3, 4]);
    }

    #[test]
    fn the_single_run_keeps_every_row() {
        let rows = rows(
            "[[expect]]\npath = \"Asm.x\"\nvalue = \"1 mm\"\n\n\
             [[expect]]\npath = \"Rig.gap\"\nverdict = \"satisfied\"\n\n\
             [[expect]]\ncompile = \"ok\"\n",
        );
        let run = under(Run::Single, &[]);
        assert_eq!(kept(&rows, run, &HashSet::new()), [0, 1, 2]);
    }

    #[test]
    fn the_entrys_own_rows_are_compared_in_the_reference_where_it_has_one() {
        let rows = rows("[[expect]]\nroots = [\"Asm\"]\n\n[[expect]]\ncompile = \"ok\"\n");
        for built in [&[][..], &[Need::NestedPoint]] {
            let reference = under(Run::Reference, built);
            let searches = under(Run::Searches, built);
            assert_eq!(kept(&rows, reference, &asm_listed()), [0, 1]);
            assert_eq!(
                kept(&rows, searches, &asm_listed()),
                Vec::<usize>::new(),
                "beside a reference, the searches leave the entry's own rows to it"
            );
            assert_eq!(
                kept(&rows, searches, &HashSet::new()),
                [0, 1],
                "with no candidates listed, the run with the searches is the entry's one run"
            );
        }
    }

    /// Rows about `Asm`, gated on `rooms-search` and on `nested-point`.
    const ROOMS_ROWS: &str = r#"
[[expect]]
path = "Asm.x"
value = "1 mm"

[[expect]]
path = "Asm.a.len"
failure = { code = "not-built-yet", task = 12086 }
rooms_search = "unbuilt"

[[expect]]
path = "Asm.a.len"
decision = { word = "decided", value = "48 mm" }
rooms_search = "built"

[[expect]]
path = "Asm.b.len"
decision = { word = "none-found" }
nested_point = "unbuilt"
"#;

    /// A ready run `run` under the row-gating words `built`.
    fn under(run: Run, built: &[Need]) -> ReadyRun {
        ReadyRun {
            run,
            built_gates: BuiltGates::of(built.iter().copied()),
        }
    }

    #[test]
    fn the_searches_compare_a_rooms_search_row_by_whether_its_word_is_built() {
        let rows = rows(ROOMS_ROWS);
        let listed = asm_listed();
        assert_eq!(
            kept(&rows, under(Run::Searches, &[]), &listed),
            [0, 1, 3],
            "until `rooms-search` is built, its \"unbuilt\" row is compared"
        );
        assert_eq!(
            kept(&rows, under(Run::Searches, &[Need::RoomsSearch]), &listed),
            [0, 2, 3],
            "once `rooms-search` is built, its \"built\" row is compared, and the \
             `nested_point` row is compared as before"
        );
        assert_eq!(
            kept(&rows, under(Run::Searches, &[Need::NestedPoint]), &listed),
            [0, 1],
            "`nested-point` built leaves the `rooms_search` rows as they were"
        );
        assert_eq!(
            kept(
                &rows,
                under(Run::Searches, &[Need::NestedPoint, Need::RoomsSearch]),
                &listed
            ),
            [0, 2]
        );
    }

    /// The reference leaves out a row written `rooms_search = "unbuilt"`,
    /// and compares a `"built"` one only once `rooms-search` is built: the
    /// rooms answers need leaf μ₂'s reference side, which ranks each listed
    /// candidate's rooms. A `nested_point = "built"` row it compares
    /// whatever is built, finding the nested point by listing candidates.
    #[test]
    fn the_reference_compares_a_rooms_search_row_only_once_its_word_is_built() {
        let rows = rows(ROOMS_ROWS);
        for built in [&[][..], &[Need::NestedPoint]] {
            assert_eq!(
                kept(&rows, under(Run::Reference, built), &asm_listed()),
                [0],
                "under {built:?}"
            );
        }
        for built in [
            &[Need::RoomsSearch][..],
            &[Need::NestedPoint, Need::RoomsSearch],
        ] {
            assert_eq!(
                kept(&rows, under(Run::Reference, built), &asm_listed()),
                [0, 2],
                "under {built:?}"
            );
        }
    }

    /// The form of one row about `Asm.x`.
    fn one_form(body: &str) -> Form {
        let mut rows = rows(&format!("[[expect]]\npath = \"Asm.x\"\n{body}\n"));
        rows.remove(0).form
    }

    const A_NUMBER: &str = r#"value = "3 mm""#;

    #[test]
    fn the_reference_compares_a_number_exactly() {
        let form = one_form(A_NUMBER);
        assert_eq!(
            comparison(&form, Run::Reference, &needs(SEARCHED), false),
            Comparison::Exact
        );
    }

    #[test]
    fn with_a_search_that_states_a_tolerance_a_number_is_compared_within_it() {
        for body in [
            A_NUMBER,
            r#"value = "3""#,
            r#"decision = { word = "decided", range = { above = "1 mm", at_most = "2 mm" } }"#,
            r#"decision = { word = "decided", near = { value = "3.06", within = "0.000001" } }"#,
            r#"value = "Plate{t: 3 mm}""#,
        ] {
            assert_eq!(
                comparison(&one_form(body), Run::Searches, &needs(SEARCHED), false),
                Comparison::WithinSearchTolerance,
                "{body}"
            );
        }
    }

    #[test]
    fn with_the_searches_a_value_holding_no_number_is_compared_exactly() {
        for body in [
            r#"value = "true""#,
            r#"value = '"acme"'"#,
            r#"value = "undefined""#,
        ] {
            assert_eq!(
                comparison(&one_form(body), Run::Searches, &needs(SEARCHED), false),
                Comparison::Exact,
                "{body}"
            );
        }
    }

    #[test]
    fn with_the_discrete_search_alone_a_number_is_compared_exactly() {
        let needs = needs(&["instance", "discrete-search"]);
        assert_eq!(
            comparison(&one_form(A_NUMBER), Run::Searches, &needs, false),
            Comparison::Exact
        );
    }

    /// Number-pinning forms of a row about `Asm.x`.
    const NUMBERS: &[&str] = &[
        A_NUMBER,
        r#"decision = { word = "decided", value = "3 mm" }"#,
        r#"decision = { word = "decided", range = { above = "1 mm", at_most = "2 mm" } }"#,
        r#"decision = { word = "decided", near = { value = "3.06", within = "0.000001" } }"#,
    ];

    const HALVED: &[&str] = &["instance", "unknown", "reference", "objective"];

    #[test]
    fn in_the_reference_a_number_about_a_root_the_default_halves_is_compared_within_its_tolerance()
    {
        for body in NUMBERS {
            assert_eq!(
                comparison(&one_form(body), Run::Reference, &needs(HALVED), true),
                Comparison::WithinHalvingTolerance,
                "{body}"
            );
            assert_eq!(
                comparison(&one_form(body), Run::Reference, &needs(HALVED), false),
                Comparison::Exact,
                "a root with no halving list, or an entry with none: {body}"
            );
        }
        assert_eq!(
            comparison(
                &one_form(r#"value = "true""#),
                Run::Reference,
                &needs(HALVED),
                true
            ),
            Comparison::Exact,
            "a row pinning no number is compared exactly"
        );
    }

    #[test]
    fn with_the_searches_a_halving_root_changes_nothing() {
        assert_eq!(
            comparison(&one_form(A_NUMBER), Run::Searches, &needs(SEARCHED), true),
            Comparison::WithinSearchTolerance
        );
        assert_eq!(
            comparison(
                &one_form(A_NUMBER),
                Run::Searches,
                &needs(&["instance", "objective", "discrete-search"]),
                true
            ),
            Comparison::Exact
        );
    }
}
