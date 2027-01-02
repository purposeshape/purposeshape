//! The written objectives, rank by rank (specification 2.2, "Second";
//! docs/prds/solve-on-the-core.md section 5.7, leaf ζ #11842): which of
//! the candidates the `==` comparison left best the objectives a part uses
//! leave, what each rank did, and what settled each unknown so far. Pure,
//! over each candidate's used terms as acceptance read them.
//!
//! - **Rank.** A line's rank is the number of writers of used lines its own
//!   writer is strictly inside (PROPOSED in 2.2), "inside" answered by
//!   [`Writer::is_inside`] alone, so a level that writes no used line adds
//!   no rank. A used line may be one no trial read, in the braces of an
//!   instance none could enter ([`UnreadTerms::writer`]): its writer counts
//!   all the same, though the line itself is in no record. A writer's ancestors among the used writers form a chain, so
//!   the ranks run 0, 1, ... with no gap, and a rank's number is its place
//!   in the record.
//! - **Within a rank,** the terms of one sense and one dimension are one
//!   sum, each candidate's added in the order the walk read them, so the
//!   same candidates give the same bits whichever order they were asked in.
//!   An absent term adds nothing. A term with no number reading under a
//!   candidate, for a cause the part can affect, turns nothing down, and that
//!   candidate is never best for its sum where another has the sum defined
//!   (PROPOSED, Part 5 point 4). So is a term inside an instance a
//!   candidate's trial could not enter, where another's read one there
//!   (introduced by #13325): left out, it would add nothing, as an absent
//!   term does. The rank leaves the candidates best for every sum at once
//!   (point 22).
//! - **Between ranks,** exact: a rank leaves only candidates exactly equal
//!   under each of its sums, and no tolerance enters ("Exact").
//! - **A rank that cannot compare** stops the comparison: a term undefined
//!   under a candidate left for a cause the part cannot affect, or whose
//!   value is no number, makes it undetermined, naming the term; no
//!   candidate best for every sum makes it a conflict, naming each of its
//!   lines. The later ranks are not reached.

use std::sync::Arc;

use reify_core::{DimensionVector, PathStep};
use reify_eval_instances::{
    ObjectiveLine, PlaceName, RankDid, RankRecord, Reason, SettledBy, Writer,
};
use reify_eval_source::Sense;
use reify_ir::Value;

use crate::si_number::si_number;

/// A term a part uses, named as the comparison names it.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct UsedTerm {
    /// Its objective's line.
    pub(crate) objective: ObjectiveLine,
    /// Its objective's position among its instance's objectives, so two
    /// lines written alike stay two.
    pub(crate) objective_at: usize,
    /// Its position among its objective's terms.
    pub(crate) term: usize,
    /// Its text, where it is its objective's whole expression (leaf η
    /// #11843); none otherwise.
    pub(crate) text: Option<Arc<str>>,
}

/// What a used term's cell gave under a candidate's trial, as the ranks
/// need it.
#[derive(Debug, Clone, PartialEq)]
pub(crate) enum TermRead {
    Value(Value),
    Absent,
    /// No value, for a cause an unknown of the part can affect.
    Affectable,
    /// No value, for a cause the part cannot affect: where its gap starts,
    /// none where its read failed or its presence is undetermined.
    Undetermined {
        cause: Vec<PlaceName>,
    },
}

/// A used term's reading under one candidate.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct TermReading<U> {
    pub(crate) used: UsedTerm,
    pub(crate) read: TermRead,
    /// The part's unknowns that read the term's objective directly
    /// (specification 1, "Reads directly"), which the default's judgement
    /// asks; the ranks never do.
    pub(crate) read_directly_by: Vec<U>,
}

/// What a candidate's trial gave of the terms the part uses.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct UsedTerms<U> {
    /// Each it read, in the order the walk read them.
    pub(crate) read: Vec<TermReading<U>>,
    /// Each place it could not enter, so that no term inside was read.
    pub(crate) unread: Vec<UnreadTerms<U>>,
}

/// A place a candidate's trial could not enter, for a cause the part can
/// affect, and what is known of the terms inside it from the source alone
/// (introduced by #13325).
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct UnreadTerms<U> {
    /// The instance, or the collection of them, typed below the solve's
    /// owner.
    pub(crate) at: Vec<PathStep>,
    /// Who wrote its braces, where the part uses a term they hold.
    pub(crate) writer: Option<Writer>,
    /// The part's unknowns an objective inside reads directly, as
    /// [`TermReading::read_directly_by`].
    pub(crate) read_directly_by: Vec<U>,
}

impl<U> Default for UsedTerms<U> {
    fn default() -> Self {
        Vec::new().into()
    }
}

/// What a trial gave that read every term the part uses.
impl<U> From<Vec<TermReading<U>>> for UsedTerms<U> {
    fn from(read: Vec<TermReading<U>>) -> Self {
        Self {
            read,
            unread: Vec::new(),
        }
    }
}

impl<U> UsedTerms<U> {
    /// Whether `line` is of an instance the trial could not enter.
    fn leaves_unread(&self, line: &ObjectiveLine) -> bool {
        self.unread
            .iter()
            .any(|unread| line.instance().starts_with(&unread.at))
    }
}

impl<U: PartialEq> UsedTerms<U> {
    /// Whether an objective the part uses, whether the trial read its terms
    /// or not, reads `unknown` directly.
    pub(crate) fn read_directly(&self, unknown: &U) -> bool {
        let read = self.read.iter().map(|term| &term.read_directly_by);
        let unread = self.unread.iter().map(|place| &place.read_directly_by);
        read.chain(unread).any(|readers| readers.contains(unknown))
    }
}

/// A candidate the ranks compare: its values in the part's order, and what
/// its trial gave of the terms the part uses.
#[derive(Debug, Clone)]
pub(crate) struct Candidate<U> {
    pub(crate) values: Vec<Value>,
    pub(crate) terms: UsedTerms<U>,
}

/// What the ranks made of the candidates.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Ranked {
    /// The candidates left, by their places among those given, in order:
    /// at a stop, those given to the rank that stopped.
    pub(crate) left: Vec<usize>,
    /// Each rank, in order, with its lines and what it did.
    pub(crate) ranks: Vec<RankRecord>,
    /// What settled each unknown, in the part's order: none for one that
    /// still has several values.
    pub(crate) settled: Vec<Option<SettledBy>>,
    /// The reason every unknown still open gets, where a rank could not
    /// compare: objectives conflict, or objective undetermined.
    pub(crate) stop: Option<Reason>,
}

/// What the objectives make of `best`, the candidates the `==` comparison
/// left best, each reading the terms the part uses.
pub(crate) fn rank<U>(best: &[Candidate<U>]) -> Ranked {
    let unknowns = best.first().map_or(0, |candidate| candidate.values.len());
    let mut left: Vec<usize> = (0..best.len()).collect();
    let mut settled: Vec<Option<SettledBy>> = (0..unknowns)
        .map(|at| one_value(best, &left, at).then_some(SettledBy::Pinned))
        .collect();
    let used = used_terms(best);
    let of_ranks = of_ranks(best, &used);

    let mut ranks = Vec::with_capacity(of_ranks.len());
    let mut stop = None;
    for (rank, of_rank) in of_ranks.into_iter().enumerate() {
        let lines = lines(&of_rank);
        let did = if stop.is_some() || left.len() <= 1 {
            RankDid::NotReached
        } else if let Some(reason) = undetermined(best, &left, &of_rank, rank) {
            stop = Some(reason);
            RankDid::Undetermined
        } else {
            let kept = best_for_every_sum(best, &left, &of_rank);
            if kept.is_empty() {
                stop = Some(Reason::ObjectivesConflict {
                    rank,
                    objectives: lines.clone(),
                });
                RankDid::Conflict
            } else if kept.len() < left.len() {
                left = kept;
                for (at, settled) in settled.iter_mut().enumerate() {
                    if settled.is_none() && one_value(best, &left, at) {
                        *settled = Some(SettledBy::Objective {
                            rank,
                            lines: lines.clone(),
                        });
                    }
                }
                RankDid::Narrowed
            } else {
                RankDid::Flat
            }
        };
        ranks.push(RankRecord { terms: lines, did });
    }
    Ranked {
        left,
        ranks,
        settled,
        stop,
    }
}

/// The ranks the terms `best` read show, each with its lines, every one
/// not reached: the record of a part answered before its candidates were
/// compared (C4, a setting's stop), none where no candidate read a term.
pub(crate) fn not_reached<U>(best: &[Candidate<U>]) -> Vec<RankRecord> {
    let used = used_terms(best);
    of_ranks(best, &used)
        .iter()
        .map(|of_rank| RankRecord {
            terms: lines(of_rank),
            did: RankDid::NotReached,
        })
        .collect()
}

/// The terms of each rank of `used`, the terms `best` read, ranks in order,
/// each rank's terms in `used`'s order.
fn of_ranks<'u, U>(best: &[Candidate<U>], used: &'u [UsedTerm]) -> Vec<Vec<&'u UsedTerm>> {
    let levels = levels(best, used);
    let mut rank_levels: Vec<usize> = levels.clone();
    rank_levels.sort_unstable();
    rank_levels.dedup();
    rank_levels
        .into_iter()
        .map(|level| {
            used.iter()
                .zip(&levels)
                .filter(|(_, at)| **at == level)
                .map(|(term, _)| term)
                .collect()
        })
        .collect()
}

/// The lines of the terms `of_rank`, each once, in their order.
fn lines(of_rank: &[&UsedTerm]) -> Vec<ObjectiveLine> {
    let mut lines: Vec<ObjectiveLine> = Vec::new();
    for term in of_rank {
        if !lines.contains(&term.objective) {
            lines.push(term.objective.clone());
        }
    }
    lines
}

/// Whether the unknown at `at` has one value among the candidates `left`.
fn one_value<U>(best: &[Candidate<U>], left: &[usize], at: usize) -> bool {
    let mut values = left.iter().map(|&candidate| &best[candidate].values[at]);
    let Some(first) = values.next() else {
        return true;
    };
    let first = first.content_hash();
    values.all(|value| value.content_hash() == first)
}

/// Every term any of `best` reads, each once, in the order first read.
fn used_terms<U>(best: &[Candidate<U>]) -> Vec<UsedTerm> {
    let mut used: Vec<UsedTerm> = Vec::new();
    for reading in best.iter().flat_map(|candidate| &candidate.terms.read) {
        if !used.contains(&reading.used) {
            used.push(reading.used.clone());
        }
    }
    used
}

/// Each of `used`'s rank before numbering: how many writers of used terms,
/// those `best` read and those in the braces of an instance one of them could
/// not enter, its own writer is strictly inside.
fn levels<U>(best: &[Candidate<U>], used: &[UsedTerm]) -> Vec<usize> {
    let unread = best
        .iter()
        .flat_map(|candidate| &candidate.terms.unread)
        .filter_map(|unread| unread.writer.as_ref());
    let mut writers: Vec<&Writer> = Vec::new();
    for writer in used.iter().map(|term| &term.objective.writer).chain(unread) {
        if !writers.contains(&writer) {
            writers.push(writer);
        }
    }
    used.iter()
        .map(|term| {
            writers
                .iter()
                .filter(|writer| term.objective.writer.is_inside(writer))
                .count()
        })
        .collect()
}

/// The reason the rank `rank`, of the terms `of_rank`, cannot compare the
/// candidates `left`, where one of its terms under one of them is undefined
/// for a cause the part cannot affect, or is no number: the first such
/// term in the rank's order, with its text and its cause under the first
/// candidate left that gives it.
fn undetermined<U>(
    best: &[Candidate<U>],
    left: &[usize],
    of_rank: &[&UsedTerm],
    rank: usize,
) -> Option<Reason> {
    for term in of_rank {
        for &candidate in left {
            for reading in best[candidate]
                .terms
                .read
                .iter()
                .filter(|reading| reading.used == **term)
            {
                let cause = match &reading.read {
                    TermRead::Undetermined { cause } => cause.clone(),
                    TermRead::Value(value) if number(value).is_none() => Vec::new(),
                    _ => continue,
                };
                return Some(Reason::ObjectiveUndetermined {
                    rank,
                    objective: term.objective.clone(),
                    term: term.term,
                    text: term.text.clone(),
                    cause,
                });
            }
        }
    }
    None
}

/// One sum of a rank: its terms' sense and dimension.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct SumOf {
    sense: Sense,
    dimension: DimensionVector,
}

/// The candidates of `left` best for every sum of the terms `of_rank` at
/// once, in order. A term's sum is its sense and its dimension, read from
/// its first number under any candidate of `best`; a term with none joins
/// no sum, being undefined or absent under every candidate alike.
fn best_for_every_sum<U>(
    best: &[Candidate<U>],
    left: &[usize],
    of_rank: &[&UsedTerm],
) -> Vec<usize> {
    let dimension_of = |term: &UsedTerm| -> Option<DimensionVector> {
        best.iter()
            .flat_map(|candidate| &candidate.terms.read)
            .filter(|reading| reading.used == *term)
            .find_map(|reading| match &reading.read {
                TermRead::Value(value) => number(value).map(|(_, dimension)| dimension),
                _ => None,
            })
    };
    let mut sums: Vec<SumOf> = Vec::new();
    let mut sum_of_term: Vec<(&UsedTerm, SumOf)> = Vec::new();
    for term in of_rank {
        let Some(dimension) = dimension_of(term) else {
            continue;
        };
        let sum = SumOf {
            sense: term.objective.sense,
            dimension,
        };
        if !sums.contains(&sum) {
            sums.push(sum);
        }
        sum_of_term.push((term, sum));
    }

    let mut kept: Vec<usize> = left.to_vec();
    for sum in &sums {
        // Each candidate's total for `sum`, added in its read order; none
        // where a term of it has no value for a cause the part can affect, or
        // is of an instance the candidate's trial could not enter.
        let totals: Vec<(usize, Option<f64>)> = left
            .iter()
            .map(|&candidate| (candidate, total(&best[candidate], sum, &sum_of_term)))
            .collect();
        let extreme = totals
            .iter()
            .filter_map(|(_, total)| *total)
            .reduce(|a, b| match sum.sense {
                Sense::Minimize => a.min(b),
                Sense::Maximize => a.max(b),
            });
        let Some(extreme) = extreme else {
            continue;
        };
        kept.retain(|candidate| {
            totals
                .iter()
                .any(|(at, total)| at == candidate && *total == Some(extreme))
        });
    }
    kept
}

/// `candidate`'s total for `sum`: each of its readings of a term of that
/// sum, `sum_of_term` naming each term's, added in the order read; none
/// where one has no value for a cause the part can affect, or is of an
/// instance its trial could not enter.
fn total<U>(
    candidate: &Candidate<U>,
    sum: &SumOf,
    sum_of_term: &[(&UsedTerm, SumOf)],
) -> Option<f64> {
    let unread = sum_of_term
        .iter()
        .any(|(term, of)| of == sum && candidate.terms.leaves_unread(&term.objective));
    if unread {
        return None;
    }
    let mut total = 0.0;
    for reading in &candidate.terms.read {
        let Some((_, of)) = sum_of_term.iter().find(|(term, _)| **term == reading.used) else {
            continue;
        };
        match &reading.read {
            TermRead::Value(value) => {
                if let Some((number, dimension)) = number(value)
                    && of.sense == sum.sense
                    && dimension == sum.dimension
                {
                    total += number;
                }
            }
            TermRead::Affectable if of == sum => return None,
            // An undetermined term stopped the rank before any sum.
            TermRead::Affectable | TermRead::Absent | TermRead::Undetermined { .. } => {}
        }
    }
    Some(total)
}

/// A term value's number and dimension ([`si_number`]); none for a value
/// that is no number, or not a number at all (NaN).
fn number(value: &Value) -> Option<(f64, DimensionVector)> {
    si_number(value).filter(|(number, _)| !number.is_nan())
}

#[cfg(test)]
mod tests {
    use reify_core::{DimensionVector, PathElement, PathKey, PathName, PathStep};
    use reify_eval_instances::{ObjectiveLine, RankDid, Reason, SettledBy, Writer};
    use reify_eval_source::Sense;
    use reify_ir::Value;

    use super::{Candidate, Ranked, TermRead, TermReading, UnreadTerms, UsedTerm, UsedTerms, rank};

    const MIN: Sense = Sense::Minimize;
    const MAX: Sense = Sense::Maximize;

    fn steps(steps: &[&str]) -> Vec<PathStep> {
        steps
            .iter()
            .map(|step| PathStep::Member(PathName::new(*step).expect("an identifier")))
            .collect()
    }

    fn below(at: &[&str]) -> Writer {
        Writer::Below(steps(at))
    }

    /// The line `text` of `writer`'s own definition.
    fn line(writer: Writer, text: &str, sense: Sense) -> ObjectiveLine {
        ObjectiveLine {
            writer,
            line: text.into(),
            sense,
            in_braces_of: None,
        }
    }

    /// The first term of the first objective of the instance holding
    /// `objective`.
    fn used(objective: &ObjectiveLine) -> UsedTerm {
        UsedTerm {
            objective: objective.clone(),
            objective_at: 0,
            term: 0,
            text: None,
        }
    }

    /// `reading`, its term carrying the text `text`: a term that is its
    /// objective's whole expression (leaf η #11843).
    fn with_text(mut reading: TermReading<&'static str>, text: &str) -> TermReading<&'static str> {
        reading.used.text = Some(text.into());
        reading
    }

    /// Settled by the rank `rank`, whose lines are `lines`, in order.
    fn by(rank: usize, lines: &[&ObjectiveLine]) -> Option<SettledBy> {
        Some(SettledBy::Objective {
            rank,
            lines: lines.iter().map(|line| (*line).clone()).collect(),
        })
    }

    fn reading(objective: &ObjectiveLine, read: TermRead) -> TermReading<&'static str> {
        TermReading {
            used: used(objective),
            read,
            read_directly_by: Vec::new(),
        }
    }

    /// `objective`'s term with the value `value`.
    fn reads(objective: &ObjectiveLine, value: Value) -> TermReading<&'static str> {
        reading(objective, TermRead::Value(value))
    }

    fn candidate(
        values: Vec<Value>,
        terms: Vec<TermReading<&'static str>>,
    ) -> Candidate<&'static str> {
        Candidate {
            values,
            terms: terms.into(),
        }
    }

    /// A candidate whose trial read `terms` and could not enter the instance
    /// at `at`, whose braces `writer` wrote where it is given.
    fn leaving_unread(
        value: Value,
        terms: Vec<TermReading<&'static str>>,
        at: Vec<PathStep>,
        writer: Option<Writer>,
    ) -> Candidate<&'static str> {
        Candidate {
            values: vec![value],
            terms: UsedTerms {
                read: terms,
                unread: vec![UnreadTerms {
                    at,
                    writer,
                    read_directly_by: Vec::new(),
                }],
            },
        }
    }

    fn m(meters: f64) -> Value {
        Value::length(meters)
    }

    fn kg(kilograms: f64) -> Value {
        Value::Scalar {
            si_value: kilograms,
            dimension: DimensionVector::MASS,
        }
    }

    /// Each rank's lines, in order.
    fn lines(ranked: &Ranked) -> Vec<Vec<ObjectiveLine>> {
        ranked.ranks.iter().map(|rank| rank.terms.clone()).collect()
    }

    fn did(ranked: &Ranked) -> Vec<RankDid> {
        ranked.ranks.iter().map(|rank| rank.did).collect()
    }

    /// The values of each candidate left.
    fn left(ranked: &Ranked, given: &[Candidate<&'static str>]) -> Vec<Vec<Value>> {
        ranked
            .left
            .iter()
            .map(|&at| given[at].values.clone())
            .collect()
    }

    // ---- (1) the rank of a line ----

    /// AsmBP's shape: the owner's line comes before the lines of the two
    /// parts it uses, which sit at one rank, each inside one writer.
    #[test]
    fn the_owners_line_ranks_before_its_parts_lines_which_share_a_rank() {
        let owner = line(below(&[]), "maximize self.p.h", MAX);
        let len = line(below(&["a"]), "minimize len", MIN);
        let h = line(below(&["p"]), "maximize h", MAX);
        let given = vec![
            candidate(
                vec![m(0.05), m(0.05)],
                vec![
                    reads(&owner, m(0.05)),
                    reads(&len, m(0.05)),
                    reads(&h, m(0.05)),
                ],
            ),
            candidate(
                vec![m(0.04), m(0.04)],
                vec![
                    reads(&owner, m(0.04)),
                    reads(&len, m(0.04)),
                    reads(&h, m(0.04)),
                ],
            ),
        ];
        let ranked = rank(&given);
        assert_eq!(lines(&ranked), vec![vec![owner], vec![len, h]]);
    }

    /// AsmBPBare's shape: with no line of the owner's, both parts' lines
    /// are of rank 0.
    #[test]
    fn with_no_line_of_the_owners_the_parts_lines_are_of_rank_zero() {
        let len = line(below(&["a"]), "minimize len", MIN);
        let h = line(below(&["p"]), "maximize h", MAX);
        let given = vec![candidate(
            vec![m(0.05), m(0.05)],
            vec![reads(&len, m(0.05)), reads(&h, m(0.05))],
        )];
        assert_eq!(lines(&rank(&given)), vec![vec![len, h]]);
    }

    /// AsmR's shape (PROPOSED, Part 5 point 15): a wrapper that writes no
    /// used line adds no rank, so a line under it shares a rank with a
    /// line of the wrapper's sibling.
    #[test]
    fn a_pass_through_wrapper_that_writes_no_used_line_adds_no_rank() {
        let a = line(below(&["a"]), "minimize t * rho", MIN);
        let wrapped = line(below(&["c", "w"]), "minimize t * rho", MIN);
        let given = vec![candidate(
            vec![m(0.003), m(0.003)],
            vec![reads(&a, kg(1.0)), reads(&wrapped, kg(1.0))],
        )];
        assert_eq!(lines(&rank(&given)), vec![vec![a.clone(), wrapped.clone()]]);

        let owner = line(below(&[]), "minimize mass", MIN);
        let given = vec![candidate(
            vec![m(0.003), m(0.003)],
            vec![
                reads(&a, kg(1.0)),
                reads(&wrapped, kg(1.0)),
                reads(&owner, kg(2.0)),
            ],
        )];
        assert_eq!(lines(&rank(&given)), vec![vec![owner], vec![a, wrapped]]);
    }

    /// `sub p : Plate { maximize t }` over Plate's own `minimize t`: the
    /// braces line's writer wrote the owner's braces, so it is before the
    /// owner's own line (ruled answer 9 mm).
    #[test]
    fn a_line_of_the_owners_writer_ranks_before_the_owners_own() {
        let braces = ObjectiveLine {
            writer: Writer::OwnersWriter,
            line: "maximize t".into(),
            sense: MAX,
            in_braces_of: Some(Vec::new()),
        };
        let own = line(below(&[]), "minimize t", MIN);
        let given = vec![candidate(
            vec![m(0.009)],
            vec![reads(&own, m(0.009)), reads(&braces, m(0.009))],
        )];
        assert_eq!(lines(&rank(&given)), vec![vec![braces], vec![own]]);
    }

    // ---- (2) within a rank ----

    /// Two `minimize` lines of one dimension at one rank are one sum: the
    /// candidate whose total is least is best, though it is best for
    /// neither line alone.
    #[test]
    fn lines_of_one_sense_and_one_dimension_at_one_rank_are_added() {
        let a = line(below(&["a"]), "minimize len", MIN);
        let b = line(below(&["b"]), "minimize len", MIN);
        let given = vec![
            candidate(
                vec![m(1.0), m(5.0)],
                vec![reads(&a, m(1.0)), reads(&b, m(5.0))],
            ),
            candidate(
                vec![m(2.0), m(3.0)],
                vec![reads(&a, m(2.0)), reads(&b, m(3.0))],
            ),
            candidate(
                vec![m(4.0), m(4.0)],
                vec![reads(&a, m(4.0)), reads(&b, m(4.0))],
            ),
        ];
        let ranked = rank(&given);
        assert_eq!(left(&ranked, &given), vec![vec![m(2.0), m(3.0)]]);
        assert_eq!(did(&ranked), vec![RankDid::Narrowed]);
        assert_eq!(ranked.stop, None);
    }

    /// An absent term adds nothing to its sum.
    #[test]
    fn an_absent_term_adds_nothing_to_its_sum() {
        let a = line(below(&["a"]), "minimize len", MIN);
        let b = line(below(&["b"]), "minimize len", MIN);
        let given = vec![
            candidate(
                vec![Value::Int(1)],
                vec![reads(&a, m(3.0)), reading(&b, TermRead::Absent)],
            ),
            candidate(
                vec![Value::Int(2)],
                vec![reads(&a, m(1.0)), reads(&b, m(4.0))],
            ),
        ];
        let ranked = rank(&given);
        assert_eq!(left(&ranked, &given), vec![vec![Value::Int(1)]]);
    }

    /// `minimize len` beside `maximize h` are two sums: the rank leaves
    /// the candidates best for both at once.
    #[test]
    fn lines_of_opposite_sense_are_two_sums_and_the_rank_leaves_what_is_best_for_both() {
        let len = line(below(&["a"]), "minimize len", MIN);
        let h = line(below(&["p"]), "maximize h", MAX);
        let row = |len_value: f64, h_value: f64| {
            candidate(
                vec![m(len_value), m(h_value)],
                vec![reads(&len, m(len_value)), reads(&h, m(h_value))],
            )
        };
        let given = vec![row(10.0, 50.0), row(10.0, 40.0), row(20.0, 50.0)];
        let ranked = rank(&given);
        assert_eq!(left(&ranked, &given), vec![vec![m(10.0), m(50.0)]]);
        assert_eq!(did(&ranked), vec![RankDid::Narrowed]);
        assert_eq!(ranked.settled, vec![by(0, &[&len, &h]), by(0, &[&len, &h])]);
    }

    /// Two dimensions are two sums, never added: a candidate best for the
    /// mass and another best for the length conflict.
    #[test]
    fn lines_of_two_dimensions_are_two_sums() {
        let mass = line(below(&["a"]), "minimize mass", MIN);
        let len = line(below(&["b"]), "minimize len", MIN);
        let given = vec![
            candidate(
                vec![Value::Int(1)],
                vec![reads(&mass, kg(1.0)), reads(&len, m(3.0))],
            ),
            candidate(
                vec![Value::Int(2)],
                vec![reads(&mass, kg(3.0)), reads(&len, m(0.5))],
            ),
        ];
        let ranked = rank(&given);
        assert_eq!(did(&ranked), vec![RankDid::Conflict]);
    }

    // ---- (3) between ranks ----

    /// "Exact": a later rank sees only the candidates with exactly the
    /// earlier sums' values; one a single ulp worse is not among them,
    /// however much better the later rank would find it.
    #[test]
    fn a_later_rank_sees_only_candidates_exactly_equal_under_every_earlier_sum() {
        let owner = line(below(&[]), "minimize len", MIN);
        let part = line(below(&["a"]), "minimize k", MIN);
        let worse = f64::from_bits(1.0_f64.to_bits() + 1);
        let given = vec![
            candidate(
                vec![Value::Int(1)],
                vec![reads(&owner, m(1.0)), reads(&part, Value::Real(5.0))],
            ),
            candidate(
                vec![Value::Int(2)],
                vec![reads(&owner, m(worse)), reads(&part, Value::Real(1.0))],
            ),
        ];
        let ranked = rank(&given);
        assert_eq!(left(&ranked, &given), vec![vec![Value::Int(1)]]);
        assert_eq!(did(&ranked), vec![RankDid::Narrowed, RankDid::NotReached]);
        assert_eq!(ranked.settled, vec![by(0, &[&owner])]);
    }

    // ---- (4) a conflict ----

    /// AsmBPBare's shape: no candidate is best for both sums, so the rank
    /// conflicts. An unknown with one value among the candidates left keeps
    /// it, every other has the reason naming the rank and each of its
    /// lines, and the ranks after it are not reached.
    #[test]
    fn no_candidate_best_for_every_sum_is_a_conflict_naming_every_line_of_the_rank() {
        let len = line(below(&["a"]), "minimize len", MIN);
        let h = line(below(&["p"]), "maximize h", MAX);
        let inner = line(below(&["a", "x"]), "minimize q", MIN);
        let row = |len_value: f64, h_value: f64| {
            candidate(
                vec![m(len_value), m(h_value), Value::Int(7)],
                vec![
                    reads(&len, m(len_value)),
                    reads(&h, m(h_value)),
                    reads(&inner, Value::Real(len_value)),
                ],
            )
        };
        let given = vec![row(10.0, 40.0), row(20.0, 50.0)];
        let ranked = rank(&given);
        assert_eq!(
            lines(&ranked),
            vec![vec![len.clone(), h.clone()], vec![inner]]
        );
        assert_eq!(did(&ranked), vec![RankDid::Conflict, RankDid::NotReached]);
        assert_eq!(
            ranked.stop,
            Some(Reason::ObjectivesConflict {
                rank: 0,
                objectives: vec![len, h],
            })
        );
        assert_eq!(ranked.settled, vec![None, None, Some(SettledBy::Pinned)]);
        assert_eq!(ranked.left, vec![0, 1]);
    }

    /// A conflict at a later rank leaves what an earlier rank settled.
    #[test]
    fn a_conflict_keeps_what_an_earlier_rank_settled() {
        let owner = line(below(&[]), "maximize y", MAX);
        let len = line(below(&["a"]), "minimize len", MIN);
        let h = line(below(&["p"]), "maximize h", MAX);
        let row = |y: f64, len_value: f64, h_value: f64| {
            candidate(
                vec![m(y), m(len_value), m(h_value)],
                vec![
                    reads(&owner, m(y)),
                    reads(&len, m(len_value)),
                    reads(&h, m(h_value)),
                ],
            )
        };
        let given = vec![
            row(2.0, 10.0, 40.0),
            row(2.0, 20.0, 50.0),
            row(1.0, 5.0, 60.0),
        ];
        let ranked = rank(&given);
        assert_eq!(did(&ranked), vec![RankDid::Narrowed, RankDid::Conflict]);
        assert_eq!(ranked.settled, vec![by(0, &[&owner]), None, None]);
        assert_eq!(
            ranked.stop,
            Some(Reason::ObjectivesConflict {
                rank: 1,
                objectives: vec![len, h],
            })
        );
        assert_eq!(ranked.left, vec![0, 1]);
    }

    // ---- (5) a rank that cannot evaluate a term ----

    /// `minimize t * load` with `load` missing: the term's cause is one the
    /// part cannot affect, so the rank is undetermined, naming the term and
    /// its text (leaf η #11843).
    #[test]
    fn a_term_undefined_for_a_cause_the_part_cannot_affect_makes_the_rank_undetermined() {
        let objective = line(below(&[]), "minimize t * load", MIN);
        let undetermined = || {
            with_text(
                reading(&objective, TermRead::Undetermined { cause: Vec::new() }),
                "t * load",
            )
        };
        let given = vec![
            candidate(vec![m(0.003)], vec![undetermined()]),
            candidate(vec![m(0.005)], vec![undetermined()]),
        ];
        let ranked = rank(&given);
        assert_eq!(did(&ranked), vec![RankDid::Undetermined]);
        assert_eq!(
            ranked.stop,
            Some(Reason::ObjectiveUndetermined {
                rank: 0,
                objective,
                term: 0,
                text: Some("t * load".into()),
                cause: Vec::new(),
            })
        );
        assert_eq!(ranked.settled, vec![None]);
        assert_eq!(ranked.left, vec![0, 1]);
    }

    /// AsmRate's shape: an earlier rank settles `y`; the later one is
    /// undetermined, and stops only what is still open.
    #[test]
    fn an_undetermined_rank_keeps_what_an_earlier_rank_settled() {
        let owner = line(below(&[]), "maximize y", MAX);
        let rate = line(below(&["a"]), "minimize len * rate", MIN);
        let row = |len: f64, y: f64| {
            candidate(
                vec![m(len), m(y)],
                vec![
                    reads(&owner, m(y)),
                    reading(&rate, TermRead::Undetermined { cause: Vec::new() }),
                ],
            )
        };
        let given = vec![row(1.0, 2.0), row(2.0, 2.0), row(3.0, 1.0)];
        let ranked = rank(&given);
        assert_eq!(did(&ranked), vec![RankDid::Narrowed, RankDid::Undetermined]);
        assert_eq!(ranked.settled, vec![None, by(0, &[&owner])]);
        assert!(matches!(
            ranked.stop,
            Some(Reason::ObjectiveUndetermined { rank: 1, .. })
        ));
    }

    /// A term undefined only under a candidate an earlier rank removed does
    /// not make its rank undetermined: the rank compares the candidates left.
    #[test]
    fn a_term_undefined_only_under_a_removed_candidate_does_not_stop_the_rank() {
        let owner = line(below(&[]), "maximize y", MAX);
        let rate = line(below(&["a"]), "minimize len * rate", MIN);
        let given = vec![
            candidate(
                vec![m(1.0), m(2.0)],
                vec![reads(&owner, m(2.0)), reads(&rate, Value::Real(3.0))],
            ),
            candidate(
                vec![m(2.0), m(2.0)],
                vec![reads(&owner, m(2.0)), reads(&rate, Value::Real(1.0))],
            ),
            candidate(
                vec![m(3.0), m(1.0)],
                vec![
                    reads(&owner, m(1.0)),
                    reading(&rate, TermRead::Undetermined { cause: Vec::new() }),
                ],
            ),
        ];
        let ranked = rank(&given);
        assert_eq!(did(&ranked), vec![RankDid::Narrowed, RankDid::Narrowed]);
        assert_eq!(ranked.stop, None);
        assert_eq!(left(&ranked, &given), vec![vec![m(2.0), m(2.0)]]);
    }

    /// A term whose value is no number cannot be added: its rank is
    /// undetermined, naming it.
    #[test]
    fn a_term_whose_value_is_no_number_makes_the_rank_undetermined() {
        let objective = line(below(&[]), "minimize flag", MIN);
        let given = vec![
            candidate(
                vec![Value::Int(1)],
                vec![reads(&objective, Value::Bool(true))],
            ),
            candidate(
                vec![Value::Int(2)],
                vec![reads(&objective, Value::Bool(false))],
            ),
        ];
        let ranked = rank(&given);
        assert_eq!(did(&ranked), vec![RankDid::Undetermined]);
        assert_eq!(
            ranked.stop,
            Some(Reason::ObjectiveUndetermined {
                rank: 0,
                objective,
                term: 0,
                text: None,
                cause: Vec::new(),
            })
        );
    }

    /// PROPOSED, Part 5 point 4: a term undefined under some candidates
    /// for a cause the part can affect turns none down, and such a candidate
    /// is never better than one under which the term has a value.
    #[test]
    fn a_candidate_with_a_term_the_part_can_affect_undefined_is_never_better_than_one_with_a_value()
    {
        let objective = line(below(&[]), "minimize len", MIN);
        let given = vec![
            candidate(
                vec![Value::Int(1)],
                vec![reading(&objective, TermRead::Affectable)],
            ),
            candidate(vec![Value::Int(2)], vec![reads(&objective, m(5.0))]),
            candidate(vec![Value::Int(3)], vec![reads(&objective, m(3.0))]),
        ];
        let ranked = rank(&given);
        assert_eq!(left(&ranked, &given), vec![vec![Value::Int(3)]]);
        assert_eq!(ranked.stop, None);

        let given = vec![
            candidate(
                vec![Value::Int(1)],
                vec![reading(&objective, TermRead::Affectable)],
            ),
            candidate(
                vec![Value::Int(2)],
                vec![reading(&objective, TermRead::Affectable)],
            ),
        ];
        let ranked = rank(&given);
        assert_eq!(ranked.left, vec![0, 1]);
        assert_eq!(did(&ranked), vec![RankDid::Flat]);
        assert_eq!(ranked.stop, None);
    }

    // ---- (6) what each rank did, and what settled each unknown ----

    /// With one candidate given, no rank is reached, and every unknown was
    /// settled by fit and the `==` comparison.
    #[test]
    fn with_one_candidate_no_rank_is_reached_and_every_unknown_is_pinned() {
        let objective = line(below(&[]), "minimize t", MIN);
        let given = vec![candidate(
            vec![m(0.003), Value::Int(2)],
            vec![reads(&objective, m(0.003))],
        )];
        let ranked = rank(&given);
        assert_eq!(did(&ranked), vec![RankDid::NotReached]);
        assert_eq!(
            ranked.settled,
            vec![Some(SettledBy::Pinned), Some(SettledBy::Pinned)]
        );
        assert_eq!(ranked.left, vec![0]);
    }

    /// A rank given several candidates that removes none is flat, and
    /// leaves an unknown that differs among them open.
    #[test]
    fn a_rank_that_removes_none_is_flat() {
        let objective = line(below(&["a"]), "minimize k", MIN);
        let given = vec![
            candidate(vec![m(0.04)], vec![reads(&objective, Value::Real(2.0))]),
            candidate(vec![m(0.06)], vec![reads(&objective, Value::Real(2.0))]),
        ];
        let ranked = rank(&given);
        assert_eq!(did(&ranked), vec![RankDid::Flat]);
        assert_eq!(ranked.settled, vec![None]);
        assert_eq!(ranked.left, vec![0, 1]);
        assert_eq!(ranked.stop, None);
    }

    /// Each unknown is settled by the first rank after which it has one
    /// value; one the `==` comparison left one value is pinned.
    #[test]
    fn each_unknown_is_settled_by_the_first_rank_after_which_it_has_one_value() {
        let owner = line(below(&[]), "maximize self.p.h", MAX);
        let len = line(below(&["a"]), "minimize len", MIN);
        let h = line(below(&["p"]), "maximize h", MAX);
        let row = |len_value: f64, h_value: f64| {
            candidate(
                vec![m(len_value), m(h_value), Value::Int(1)],
                vec![
                    reads(&owner, m(h_value)),
                    reads(&len, m(len_value)),
                    reads(&h, m(h_value)),
                ],
            )
        };
        let given = vec![
            row(0.05, 0.05),
            row(0.06, 0.05),
            row(0.04, 0.04),
            row(0.05, 0.04),
        ];
        let ranked = rank(&given);
        assert_eq!(did(&ranked), vec![RankDid::Narrowed, RankDid::Narrowed]);
        assert_eq!(
            left(&ranked, &given),
            vec![vec![m(0.05), m(0.05), Value::Int(1)]]
        );
        assert_eq!(
            ranked.settled,
            vec![
                by(1, &[&len, &h]),
                by(0, &[&owner]),
                Some(SettledBy::Pinned)
            ]
        );
    }

    /// Leaf η (#11843): a value an objective settled carries exactly the
    /// lines of the rank that settled it, as that rank's record holds them,
    /// in its order. `user-objective-ranks-before-the-used-parts-own`'s
    /// `Asm6`: rank 0, `maximize y` alone, settles `y` at 50 mm; rank 1,
    /// the beam's `minimize len`, settles `a.len` at 50 mm.
    #[test]
    fn a_settled_value_carries_exactly_the_lines_of_the_rank_that_settled_it() {
        let owner = line(below(&[]), "maximize y", MAX);
        let len = line(below(&["a"]), "minimize len", MIN);
        let row = |len_value: f64, y: f64| {
            candidate(
                vec![m(len_value), m(y)],
                vec![reads(&owner, m(y)), reads(&len, m(len_value))],
            )
        };
        let given = vec![
            row(0.01, 0.0),
            row(0.01, 0.01),
            row(0.05, 0.05),
            row(0.1, 0.05),
        ];
        let ranked = rank(&given);
        assert_eq!(left(&ranked, &given), vec![vec![m(0.05), m(0.05)]]);
        assert_eq!(ranked.settled, vec![by(1, &[&len]), by(0, &[&owner])]);
        for settled in ranked.settled.iter().flatten() {
            let SettledBy::Objective { rank, lines } = settled else {
                panic!("settled by an objective: {settled:?}")
            };
            assert_eq!(lines, &ranked.ranks[*rank].terms, "rank {rank}");
        }
    }

    /// The same candidates give the same record and the same choice in
    /// either order (R1, K2).
    #[test]
    fn the_order_the_candidates_come_in_changes_nothing() {
        let owner = line(below(&[]), "maximize y", MAX);
        let a = line(below(&["a"]), "minimize len", MIN);
        let b = line(below(&["b"]), "minimize len", MIN);
        let row = |y: f64, first: f64, second: f64| {
            candidate(
                vec![m(y), m(first), m(second)],
                vec![
                    reads(&owner, m(y)),
                    reads(&a, m(first)),
                    reads(&b, m(second)),
                ],
            )
        };
        let given = vec![row(2.0, 0.1, 0.2), row(2.0, 0.2, 0.05), row(1.0, 0.0, 0.0)];
        let reversed: Vec<_> = given.iter().rev().cloned().collect();
        let (forward, backward) = (rank(&given), rank(&reversed));
        assert_eq!(forward.ranks, backward.ranks);
        assert_eq!(forward.settled, backward.settled);
        assert_eq!(left(&forward, &given), left(&backward, &reversed));
        assert_eq!(left(&forward, &given), vec![vec![m(2.0), m(0.2), m(0.05)]]);
    }

    // ---- (7) terms no trial could read (#13325) ----

    /// A candidate that could not enter an instance has no total for a sum
    /// another candidate read a term of inside it, so it is never best there,
    /// though what it did read adds up to less: the instance itself, one
    /// further down, one whose braces hold the line, and a keyed entry of a
    /// collection that could not be read. Of an instance beside it, its total
    /// stands. In either order of the candidates.
    #[test]
    fn a_candidate_is_never_best_for_a_sum_with_a_term_inside_what_it_could_not_read() {
        let entry = |key: &str| {
            let mut at = steps(&["m", "o"]);
            at.push(PathStep::Element(PathElement::Key(PathKey::new(key))));
            at
        };
        let owner = line(below(&[]), "minimize u", MIN);
        let in_braces = ObjectiveLine {
            in_braces_of: Some(steps(&["m", "o"])),
            ..line(below(&["m"]), "minimize self.p", MIN)
        };
        for (inside, at, read_it_is_best) in [
            (
                line(below(&["m", "o"]), "minimize t", MIN),
                steps(&["m", "o"]),
                true,
            ),
            (
                line(below(&["m", "o", "g"]), "minimize t", MIN),
                steps(&["m", "o"]),
                true,
            ),
            (in_braces, steps(&["m", "o"]), true),
            (
                line(Writer::Below(entry("k")), "minimize t", MIN),
                steps(&["m", "o"]),
                true,
            ),
            (
                line(Writer::Below(entry("k")), "minimize t", MIN),
                entry("k"),
                true,
            ),
            (
                line(Writer::Below(entry("k")), "minimize t", MIN),
                entry("l"),
                false,
            ),
            (
                line(below(&["m", "other"]), "minimize t", MIN),
                steps(&["m", "o"]),
                false,
            ),
            (
                line(below(&["m"]), "minimize t", MIN),
                steps(&["m", "o"]),
                false,
            ),
        ] {
            let given = vec![
                candidate(
                    vec![m(1.0)],
                    vec![reads(&owner, m(0.0)), reads(&inside, m(5.0))],
                ),
                leaving_unread(m(2.0), vec![reads(&owner, m(0.0))], at.clone(), None),
            ];
            let reversed: Vec<_> = given.iter().rev().cloned().collect();
            let expected = vec![vec![m(if read_it_is_best { 1.0 } else { 2.0 })]];
            for given in [given, reversed] {
                let ranked = rank(&given);
                assert_eq!(left(&ranked, &given), expected, "{inside:?}, {at:?} unread");
                assert_eq!(ranked.stop, None);
            }
        }
    }

    /// Where no candidate could enter the instance, no term of it is known:
    /// the others decide alone, and where there is none, every candidate is
    /// left and no rank stops.
    #[test]
    fn an_instance_no_candidate_could_read_decides_nothing() {
        let at = || steps(&["m", "o"]);
        let given = [1.0, 2.0].map(|at_value| leaving_unread(m(at_value), Vec::new(), at(), None));
        let ranked = rank(&given);
        assert_eq!(left(&ranked, &given), vec![vec![m(1.0)], vec![m(2.0)]]);
        assert_eq!((ranked.ranks, ranked.stop), (Vec::new(), None));

        let owner = line(below(&[]), "maximize u", MAX);
        let given = [1.0, 2.0]
            .map(|u| leaving_unread(m(u), vec![reads(&owner, m(u))], at(), Some(below(&["m"]))));
        let ranked = rank(&given);
        assert_eq!(left(&ranked, &given), vec![vec![m(2.0)]]);
        assert_eq!(did(&ranked), vec![RankDid::Narrowed]);
    }

    /// The instance that wrote the braces of one no candidate could enter is a
    /// writer of used lines all the same: a line of an instance inside it
    /// comes after a line of one beside it, which then decides, and with no
    /// such writer the two are of one rank and conflict.
    #[test]
    fn the_writer_of_the_braces_of_an_unread_instance_counts_for_the_ranks() {
        let inside_m = line(below(&["m", "q"]), "minimize t", MIN);
        let beside_m = line(below(&["c"]), "maximize t", MAX);
        let given = |writer: Option<Writer>| {
            [6.0, 8.0].map(|u| {
                leaving_unread(
                    m(u),
                    vec![reads(&inside_m, m(u)), reads(&beside_m, m(u))],
                    steps(&["m", "o"]),
                    writer.clone(),
                )
            })
        };
        let written = given(Some(below(&["m"])));
        let ranked = rank(&written);
        assert_eq!(left(&ranked, &written), vec![vec![m(8.0)]]);
        assert_eq!(
            lines(&ranked),
            vec![vec![beside_m.clone()], vec![inside_m.clone()]]
        );

        let ranked = rank(&given(None));
        assert_eq!(did(&ranked), vec![RankDid::Conflict]);
        assert_eq!(
            lines(&ranked),
            vec![vec![inside_m.clone(), beside_m.clone()]]
        );
    }
}
