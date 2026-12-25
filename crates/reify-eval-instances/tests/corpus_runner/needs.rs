//! The fixed vocabulary of what an entry needs, and the one task that builds
//! each word: a leaf of docs/prds/instances-on-the-core.md (section 5.8), a
//! leaf of docs/prds/solve-on-the-core.md (section 12.2), a leaf of
//! docs/prds/geometry-on-the-core.md (section 5.14), or a task outside
//! every plan.

use std::fmt;

use serde::Deserialize;

use crate::plan::Plan;

/// A task id: the task that builds a word.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Deserialize)]
#[serde(transparent)]
pub struct Owner(pub u32);

impl fmt::Display for Owner {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "#{}", self.0)
    }
}

/// One row per word: the variant, the word as an entry spells it, its
/// owner, a `leaf` of docs/prds/instances-on-the-core.md, a `solve` leaf of
/// docs/prds/solve-on-the-core.md, a `geometry` leaf of
/// docs/prds/geometry-on-the-core.md, or a `task` outside every plan sharing
/// the corpus, and its marks.
/// A row marked `at_or_after_reference` is built by ε₂, which builds
/// `reference`, or by a leaf that follows it (section 12.3): an entry
/// needing one is ready no earlier than the reference, which compares a
/// decision. A row marked `search` is a search's word: an entry needing one
/// is also run with the searches (section 5.11). A search's row marked
/// `tolerance` is a search that states the tolerance of its decided real
/// values (section 5.6), within which a number is compared in the run with
/// the searches. A search's row marked `gates_rows` gates rows of the run
/// with the searches and not the run: the words that gate rows are
/// `nested-point` and `rooms-search`. A row marked `warns` is built by a
/// leaf that raises a compile warning of the second output, which a
/// compile-warning row names (section 5.11, "As amended (α₂)").
/// The enum, `Need::ALL`, `word`, `owner`, `owning_plan`,
/// `at_or_after_reference`, `is_search`, `states_a_tolerance`, `gates_rows`
/// and `raises_compile_warnings` are all made from it.
macro_rules! vocabulary {
    ($($need:ident = $word:literal, $kind:ident $owner:literal $(, $mark:ident)*;)*) => {
        /// A word of the vocabulary. An entry spelling any other word fails
        /// to load, naming the word.
        #[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Deserialize)]
        #[serde(try_from = "String")]
        pub enum Need {
            $($need,)*
        }

        impl Need {
            pub const ALL: &'static [Need] = &[$(Need::$need,)*];

            pub fn word(self) -> &'static str {
                match self {
                    $(Need::$need => $word,)*
                }
            }

            pub fn owner(self) -> Owner {
                match self {
                    $(Need::$need => Owner($owner),)*
                }
            }

            /// The plan a leaf of which builds the word; `None` for a task
            /// outside every plan sharing the corpus.
            pub fn owning_plan(self) -> Option<Plan> {
                match self {
                    $(Need::$need => owning_plan!($kind),)*
                }
            }

            /// Whether a leaf of docs/prds/instances-on-the-core.md builds
            /// the word.
            pub fn owned_by_instance_plan(self) -> bool {
                self.owning_plan() == Some(Plan::Instance)
            }

            fn marks(self) -> Marks {
                match self {
                    $(Need::$need => Marks::NONE$(.$mark())*,)*
                }
            }
        }
    };
}

/// The ownership column of one `vocabulary!` row.
macro_rules! owning_plan {
    (leaf) => {
        Some(Plan::Instance)
    };
    (solve) => {
        Some(Plan::Solve)
    };
    (geometry) => {
        Some(Plan::Geometry)
    };
    (task) => {
        None
    };
}

/// The marks of one `vocabulary!` row, each set by the method of its name.
#[derive(Clone, Copy)]
struct Marks {
    built_at_or_after_reference: bool,
    searched: bool,
    tolerance_stated: bool,
    row_gate: bool,
    warning_raised: bool,
}

impl Marks {
    const NONE: Marks = Marks {
        built_at_or_after_reference: false,
        searched: false,
        tolerance_stated: false,
        row_gate: false,
        warning_raised: false,
    };

    fn at_or_after_reference(self) -> Marks {
        Marks {
            built_at_or_after_reference: true,
            ..self
        }
    }

    fn search(self) -> Marks {
        Marks {
            searched: true,
            ..self
        }
    }

    fn tolerance(self) -> Marks {
        Marks {
            tolerance_stated: true,
            ..self
        }
    }

    fn gates_rows(self) -> Marks {
        Marks {
            row_gate: true,
            ..self
        }
    }

    fn warns(self) -> Marks {
        Marks {
            warning_raised: true,
            ..self
        }
    }
}

impl Need {
    /// Whether the word is built by ε₂ or a leaf that follows it, so that an
    /// entry needing it is ready no earlier than the reference.
    pub fn at_or_after_reference(self) -> bool {
        self.marks().built_at_or_after_reference
    }

    /// Whether the word is a search's: an entry needing it is run with the
    /// searches as well as with the reference.
    pub fn is_search(self) -> bool {
        self.marks().searched
    }

    /// Whether the word is a search that states the tolerance of its
    /// decided real values.
    pub fn states_a_tolerance(self) -> bool {
        self.marks().tolerance_stated
    }

    /// Whether the word gates rows of the run with the searches rather than
    /// the run: the run waits for every other word, and a row written on
    /// whether this word is built is compared once, respectively until, it
    /// is built.
    pub fn gates_rows(self) -> bool {
        self.marks().row_gate
    }

    /// Whether the word's leaf raises a compile warning of the second
    /// output, so that a compile-warning row may name it.
    pub fn raises_compile_warnings(self) -> bool {
        self.marks().warning_raised
    }
}

vocabulary! {
    TwoFiles = "two-files", leaf 10634;
    Paths = "paths", leaf 10635;
    GrammarPurpose = "grammar-purpose", leaf 10637;
    CompileError = "compile-error", leaf 10643;
    Instance = "instance", leaf 10645;
    EvalReads = "eval-reads", leaf 10645;
    Constraint = "constraint", leaf 10646;
    Summary = "summary", leaf 10646;
    Guard = "guard", leaf 10647;
    OneName = "one-name", leaf 10648;
    Collection = "collection", leaf 10649;
    Value = "value", leaf 10650;
    Made = "made", leaf 10651;
    Open = "open", leaf 10652;
    Braces = "braces", leaf 10653;
    Unknown = "unknown", leaf 10655;
    SolveForced = "solve-forced", leaf 10655;
    SolveInfeasible = "solve-infeasible", leaf 10655;
    NestedSolve = "nested-solve", leaf 10656;
    Purpose = "purpose", leaf 10657;
    Roots = "roots", leaf 10658;
    Connect = "connect", leaf 10659;
    Generic = "generic", leaf 10660;
    StateTests = "state-tests", leaf 10661;
    Edits = "edits", leaf 10662;
    Counts = "counts", solve 11836;
    GapOrigins = "gap-origins", solve 11837;
    Measure = "measure", solve 11838;
    Groups = "groups", solve 11839;
    Reference = "reference", solve 11840, at_or_after_reference;
    Objective = "objective", solve 11842, at_or_after_reference;
    SolveReport = "solve-report", solve 11843, at_or_after_reference;
    Settings = "settings", solve 11845, at_or_after_reference;
    DiscreteSearch = "discrete-search", solve 11847, at_or_after_reference, search;
    RealSearch = "real-search", solve 11848, at_or_after_reference, search, tolerance;
    DefaultSearch = "default-search", solve 11849, at_or_after_reference, search, tolerance;
    RoomsSearch = "rooms-search", solve 12086, at_or_after_reference, search, tolerance, gates_rows;
    MixedSearch = "mixed-search", solve 11851, at_or_after_reference, search, tolerance;
    NestedPoint = "nested-point", solve 11857, at_or_after_reference, search, tolerance, gates_rows;
    ResultInSolve = "result-in-solve", solve 11859, at_or_after_reference;
    RefusedForms = "refused-forms", solve 12084;
    PathArgument = "path-argument", solve 12085, warns;
    Claim = "claim", solve 12087;
    DecidedBelow = "decided-below", solve 12089, at_or_after_reference, warns;
    TrackedSources = "tracked-sources", solve 12088;
    GeometryValue = "geometry-value", geometry 12296;
    Display = "display", geometry 12303;
    Geometry = "geometry", geometry 12299;
    Session = "session", task 10551;
    IndexedSubs = "indexed-subs", task 5482;
    RequiredArguments = "required-arguments", task 7874;
    OpeningDecidedValues = "opening-decided-values", task 11465;
}

impl fmt::Display for Need {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.word())
    }
}

impl TryFrom<String> for Need {
    type Error = String;

    fn try_from(word: String) -> Result<Self, String> {
        Need::ALL
            .iter()
            .copied()
            .find(|need| need.word() == word)
            .ok_or_else(|| {
                let words: Vec<&str> = Need::ALL.iter().map(|need| need.word()).collect();
                format!(
                    "unknown need `{word}`, expected one of `{}`",
                    words.join("`, `")
                )
            })
    }
}

/// The words of docs/prds/solve-on-the-core.md section 12.2, each with the
/// task its leaf's label names, and the two words that wait outside it.
const SOLVE_PLAN_WORDS: &[(&str, u32)] = &[
    ("counts", 11836),
    ("gap-origins", 11837),
    ("groups", 11839),
    ("measure", 11838),
    ("reference", 11840),
    ("objective", 11842),
    ("solve-report", 11843),
    ("settings", 11845),
    ("discrete-search", 11847),
    ("real-search", 11848),
    ("default-search", 11849),
    ("mixed-search", 11851),
    ("nested-point", 11857),
    ("result-in-solve", 11859),
    ("rooms-search", 12086),
    ("refused-forms", 12084),
    ("path-argument", 12085),
    ("claim", 12087),
    ("decided-below", 12089),
    ("tracked-sources", 12088),
    ("opening-decided-values", 11465),
];

#[test]
fn each_word_of_the_solve_plan_is_owned_by_its_leaf() {
    for &(word, owner) in SOLVE_PLAN_WORDS {
        let need = Need::try_from(word.to_string())
            .unwrap_or_else(|error| panic!("`{word}` must be a word: {error}"));
        assert_eq!(need.owner(), Owner(owner), "the owner of `{word}`");
    }
}

#[test]
fn the_retired_word_solve_real_is_refused_by_name() {
    match Need::try_from("solve-real".to_string()) {
        Ok(need) => panic!("`solve-real` is retired, yet it read as {need:?}"),
        Err(error) => assert!(
            error.contains("`solve-real`"),
            "the refusal must name the word: {error}"
        ),
    }
}

#[test]
fn the_retired_word_cost_forms_is_refused_by_name() {
    match Need::try_from("cost-forms".to_string()) {
        Ok(need) => panic!(
            "`cost-forms` is retired by the amendment of 2026-12-15, yet it read as {need:?}"
        ),
        Err(error) => assert!(
            error.contains("`cost-forms`"),
            "the refusal must name the word: {error}"
        ),
    }
}

#[test]
fn the_search_words_are_the_six_searches_the_amendment_leaves() {
    let searches: Vec<&str> = Need::ALL
        .iter()
        .filter(|need| need.is_search())
        .map(|need| need.word())
        .collect();
    assert_eq!(
        searches,
        [
            "discrete-search",
            "real-search",
            "default-search",
            "rooms-search",
            "mixed-search",
            "nested-point",
        ]
    );
}

#[test]
fn the_words_built_at_or_after_the_reference_are_the_reference_and_the_leaves_after_it() {
    let at_or_after: Vec<&str> = Need::ALL
        .iter()
        .filter(|need| need.at_or_after_reference())
        .map(|need| need.word())
        .collect();
    assert_eq!(
        at_or_after,
        [
            "reference",
            "objective",
            "solve-report",
            "settings",
            "discrete-search",
            "real-search",
            "default-search",
            "rooms-search",
            "mixed-search",
            "nested-point",
            "result-in-solve",
            "decided-below",
        ],
        "ε₂ builds `reference`, and every other leaf of these words follows it \
         (docs/prds/solve-on-the-core.md section 12.3): μ₂ follows μ, and ψ₅ follows η; \
         γ₁, γ₂, ε₁ and δ precede it, and ψ₁, ψ₃, ψ₄ and ψ₆ do not follow it"
    );
}

#[test]
fn the_searches_that_state_a_tolerance_are_every_search_but_the_discrete_one() {
    let stating: Vec<&str> = Need::ALL
        .iter()
        .filter(|need| need.states_a_tolerance())
        .map(|need| need.word())
        .collect();
    assert_eq!(
        stating,
        [
            "real-search",
            "default-search",
            "rooms-search",
            "mixed-search",
            "nested-point",
        ]
    );
}

#[test]
fn no_word_of_the_solve_plan_is_owned_by_the_instance_plan() {
    for &(word, _) in SOLVE_PLAN_WORDS {
        let need = Need::try_from(word.to_string()).expect("a word of the solve plan");
        assert!(
            !need.owned_by_instance_plan(),
            "`{word}` is not a word of the instance plan"
        );
    }
    let instance = Need::try_from("instance".to_string()).expect("a word of the instance plan");
    assert!(instance.owned_by_instance_plan());
}

#[test]
fn the_words_of_the_solve_plan_name_it_and_the_task_word_names_no_plan() {
    let solve_words: Vec<&str> = Need::ALL
        .iter()
        .filter(|need| need.owning_plan() == Some(Plan::Solve))
        .map(|need| need.word())
        .collect();
    assert_eq!(
        solve_words,
        [
            "counts",
            "gap-origins",
            "measure",
            "groups",
            "reference",
            "objective",
            "solve-report",
            "settings",
            "discrete-search",
            "real-search",
            "default-search",
            "rooms-search",
            "mixed-search",
            "nested-point",
            "result-in-solve",
            "refused-forms",
            "path-argument",
            "claim",
            "decided-below",
            "tracked-sources",
        ]
    );
    assert_eq!(
        Need::OpeningDecidedValues.owning_plan(),
        None,
        "`opening-decided-values` belongs to task #11465, outside both plans; listing it \
         in built.toml reds φ's `no_word_of_a_task_outside_the_plans_is_built` by #11959's \
         decision"
    );
}

#[test]
fn the_words_that_gate_rows_are_nested_point_and_rooms_search() {
    let gating: Vec<&str> = Need::ALL
        .iter()
        .filter(|need| need.gates_rows())
        .map(|need| need.word())
        .collect();
    assert_eq!(
        gating,
        ["rooms-search", "nested-point"],
        "each gates rows of the run with the searches, not the run \
         (docs/prds/solve-on-the-core.md section 5.11)"
    );
}

#[test]
fn the_words_whose_leaves_raise_compile_warnings_are_path_argument_and_decided_below() {
    let warning: Vec<&str> = Need::ALL
        .iter()
        .filter(|need| need.raises_compile_warnings())
        .map(|need| need.word())
        .collect();
    assert_eq!(
        warning,
        ["path-argument", "decided-below"],
        "ψ₃ adds the second output's warning channel and ψ₅ raises the warning on an \
         objective that reads below (docs/prds/solve-on-the-core.md section 12.2)"
    );
}

#[test]
fn the_words_of_the_geometry_plan_are_each_owned_by_its_leaf() {
    for (word, owner, leaf) in [
        ("geometry-value", 12296, "γ"),
        ("display", 12303, "ι"),
        ("geometry", 12299, "ζ₁"),
    ] {
        let need = Need::try_from(word.to_string())
            .unwrap_or_else(|error| panic!("`{word}` must be a word: {error}"));
        assert_eq!(
            need.owner(),
            Owner(owner),
            "{leaf} #{owner} builds `{word}`"
        );
        assert_eq!(need.owning_plan(), Some(Plan::Geometry), "`{word}`'s plan");
        assert!(
            !need.owned_by_instance_plan(),
            "`{word}` is not a word of the instance plan"
        );
    }
    let geometry_words: Vec<&str> = Need::ALL
        .iter()
        .filter(|need| need.owning_plan() == Some(Plan::Geometry))
        .map(|need| need.word())
        .collect();
    assert_eq!(geometry_words, ["geometry-value", "display", "geometry"]);
}
