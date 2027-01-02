//! What an instance's unknowns can affect (PRD solve-on-the-core 5.1 and
//! 5.3, leaf γ₁ #11836; specification 1, "Affect", "Counts", "Reads
//! directly"): the relation a problem carries for the arguments and braces
//! its instance was actually given, built from the second output's relation
//! of its definition for the paths the instance is handed
//! (`reify_eval_source::ByHanded`) without evaluating anything.
//!
//! The relation is compositional. A problem names its own constraints and
//! those of each instance one level below it; it names an instance below by
//! typed steps, and says which of that instance's inputs a source reaches,
//! or that it reaches the instance whole. A reader goes deeper through that
//! instance's own problem, so a collection or a recursive definition stays
//! finite. Places below the owner are named as every answer of a solve
//! names them: a constraint by [`ConstraintName`], and a forall block over a
//! keyed collection by its verdict on each entry (#13237); an unknown by
//! [`UnknownName`]; an instance below, which no such type names, by typed
//! steps. A claim, an `auto` written by path (leaf ψ₄, #12087), is followed
//! the same way, one level at a time: its writer's relation reaches the sub
//! its braces are written on through a handed input ([`Input::Handed`]),
//! and each instance on the path names that input one hop shorter, until
//! the parameter it ends at, an input as any given parameter is.
//!
//! One value, read by the planning node and the solve through
//! [`crate::before_trial::OwnProblem`] and answered by the host by path in
//! [`crate::ProblemAnswer`], unchanged.
//!
//! Its places ([`Place`]) are where an undetermined verdict's cause can
//! start, each with what can affect it (PRD 5.3, leaf γ₂ #11837).

use std::collections::HashSet;

use reify_core::{AutoSite, PathName, PathStep};
use reify_eval_source::{BelowGiven, HandedPath, WriterRead};

use crate::constraint_name::{ConstraintName, UnknownName};
use crate::relation_steps::step;

/// What a problem's unknowns and inputs can affect.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Default)]
pub struct ProblemRelation {
    /// Each unknown the problem lists, in the problem's order.
    pub unknowns: Vec<UnknownAffects>,
    /// Each input the instance is given: each parameter its declarer wrote
    /// an argument for or it was made with, in written order, or a handed
    /// line ends at; then each path handed into it that continues below it;
    /// then what a constraint or an objective of its braces reads of their
    /// writer.
    pub inputs: Vec<InputAffects>,
    /// Each objective, in the problem's order.
    pub objectives: Vec<ObjectiveRelation>,
    /// The groups its unknowns fall into, every guard and count taken as
    /// "present if" (specification 1, "Group"), ordered by their first
    /// unknown.
    pub groups: Vec<UnknownGroup>,
    /// What each argument the instance writes for an instance below, and
    /// each read of it a constraint or an objective of braces it writes
    /// makes, reads of unknowns (for the report of a loop, PRD 5.8).
    pub arguments: Vec<ArgumentRelation>,
    /// Each place where an undetermined verdict's cause can start, with
    /// what can affect it: the definition table's places, then the
    /// constraints its braces write.
    pub places: Vec<PlaceRelation>,
    /// Each instance one level below the problem's instance, in table order,
    /// whether or not anything reaches it: below an instance reached whole,
    /// every one is reached (leaf γ₂ #11837).
    pub instances_below: Vec<InstanceBelow>,
    /// Each instance one level below, by the steps [`BelowReach::steps`]
    /// names it by, whose braces give a solve of its own something they read
    /// of the problem's instance, with what (#13156).
    pub given_to_solves_below: Vec<BelowGiven>,
}

impl ProblemRelation {
    /// What `unknown` can affect, where the problem lists it.
    pub fn of_unknown(&self, unknown: &UnknownName) -> Option<&Reach> {
        self.unknowns
            .iter()
            .inspect(|_| step())
            .find(|listed| &listed.unknown == unknown)
            .map(|listed| &listed.reach)
    }

    /// The group `unknown` is in, where the problem lists it.
    // G-allow: the planning node of reify-eval-solve finds a solve's group by it, and a solve supposes its group's unknowns
    pub fn group_of(&self, unknown: &UnknownName) -> Option<&UnknownGroup> {
        self.groups
            .iter()
            .find(|group| group.unknowns.contains(unknown))
    }

    /// Each term of the problem's objectives, by its objective's position
    /// and its own, ascending.
    pub(crate) fn terms(&self) -> impl Iterator<Item = ((usize, usize), &TermRelation)> {
        self.objectives
            .iter()
            .enumerate()
            .flat_map(|(objective, written)| {
                written
                    .terms
                    .iter()
                    .enumerate()
                    .map(move |(term, listed)| ((objective, term), listed))
            })
    }

    /// What can affect `place`, where the problem lists it.
    pub fn place(&self, place: &Place) -> Option<&Affectors> {
        self.places
            .iter()
            .inspect(|_| step())
            .find(|listed| &listed.place == place)
            .map(|listed| &listed.affected_by)
    }

    /// What `input` can affect, where the instance is given it.
    // G-allow: a reader composing down the tree follows a child's input by name (the corpus runner's relation_check)
    pub fn of_input(&self, input: &Input) -> Option<&Reach> {
        self.inputs
            .iter()
            .find(|given| &given.input == input)
            .map(|given| &given.reach)
    }
}

/// An instance one level below the problem's, and what the source says lies
/// inside it (introduced by #13325), named as the relation names everything:
/// what a walk that cannot enter the instance knows of it ([`crate::unread`]).
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct InstanceBelow {
    /// By typed steps, as [`BelowReach::steps`] names it; a list collection,
    /// by its own.
    pub steps: Vec<PathStep>,
    /// Whether it, or any element of it, may hold a constraint, at any depth.
    pub may_hold_constraint: bool,
    /// What an objective inside it, at any depth, reads directly.
    pub objectives_read_directly_by: Affectors,
    /// What can affect each term of an objective the problem's instance
    /// writes in its braces: that instance's objective, which the problem does
    /// not list, but whose term the inputs and unknowns it names meet in (leaf
    /// ψ₄ #12087), and which so links its unknowns.
    pub braces_terms: Vec<Affectors>,
}

/// A place where an undetermined verdict's cause can start (PRD 5.3, leaf
/// γ₂ #11837), named below the problem's instance as the relation names
/// everything.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum Place {
    /// A named member: its value, and whether it is present.
    Member(PathName),
    /// An element of the list collection named, read by index, whichever
    /// index: the relation answers through the collection's count and
    /// presence.
    Element(PathName),
    /// A constraint's own operation (a division by zero): the instance's
    /// own `/constraint[k]`, or its braces' `/braces/constraint[k]`. Of a
    /// forall block over a keyed collection, the operation of its verdict on
    /// each entry, `/constraint[k]["a"]`, and the block itself, which is read
    /// before its verdicts.
    Constraint(ConstraintName),
    /// An unknown with no name of its own, at its site.
    Auto(AutoSite),
}

/// A place where a gap can start, and the unknowns and inputs of the
/// problem that can affect it.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct PlaceRelation {
    pub place: Place,
    pub affected_by: Affectors,
}

/// Unknowns of the problem that share a link, directly or through others
/// of the group: a constraint that counts for both, own, one level below or
/// inside an instance both reach, a term of one of the problem's
/// objectives or of one its instance writes in the braces of an instance
/// below, or a tie class of an instance below's inputs.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct UnknownGroup {
    /// Its unknowns, in the problem's order.
    pub unknowns: Vec<UnknownName>,
    /// Those of its unknowns whose presence, a guard each is listed under
    /// or given under, another unknown of the group can affect: such a
    /// group answers "not built yet" at first (PRD 5.3, 5.12).
    pub marked: Vec<UnknownName>,
}

/// An unknown of the problem and what it can affect.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct UnknownAffects {
    pub unknown: UnknownName,
    /// What it can affect, by any route.
    pub reach: Reach,
    /// Each instance one level below it reaches directly, in table order:
    /// what its value comes into without passing through another unknown
    /// some solve decides (specification 1, "Reads directly"; introduced by
    /// #13160). A reader composes it down as it composes `reach`.
    pub directly: Vec<BelowReach>,
}

/// An input of the instance and what it can affect.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct InputAffects {
    pub input: Input,
    /// What it can affect, by any route.
    pub reach: Reach,
    /// The verdicts of `reach` the tables themselves list it for, in its
    /// order: for what the braces read of their writer, those of the braces
    /// that read it, and none it reaches only through the answer of an unknown
    /// of the instance that the braces tie to it (#13214).
    pub(crate) listed_for: Vec<ConstraintName>,
    /// Each instance one level below it reaches directly, as
    /// [`UnknownAffects::directly`] says of an unknown.
    pub directly: Vec<BelowReach>,
    /// Each instance below it reaches, by the steps `reach` names it by,
    /// inside which something that can count reads it, at any depth: a
    /// constraint or a term of an objective. Where the source cannot tell,
    /// the instance is listed.
    pub(crate) read_inside: Vec<Vec<PathStep>>,
}

/// What an instance is given from outside it.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum Input {
    /// The parameter its declarer wrote an argument for, or it was made
    /// with. One given under a guard is an unknown of the problem too,
    /// while the guard is false.
    Parameter(PathName),
    /// A value handed into the instance by path that continues below it,
    /// through the subs it names, to the parameter it is for: written by
    /// path in the instance's own braces (`sub m : Mid { leaf.t = auto }`
    /// hands `m` the path `leaf.t`), or on a line handed down from further
    /// out (leaf ψ₄ #12087).
    Handed(HandedPath),
    /// What its braces read, through `self`, of the instance that wrote them,
    /// by its path: a member of that instance or of one below it, or one below
    /// it read as a value (#13156).
    Writer(WriterRead),
}

/// What one unknown or input can affect: the verdicts that count for it,
/// the instance's own and those one level below, and each instance below
/// that it reaches.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Default)]
pub struct Reach {
    /// The verdicts it can affect: those of the instance's own constraints,
    /// then of those written in its braces, each ascending, then, for each
    /// instance below it reaches through inputs, of that instance's own and
    /// its braces'. A forall block over a keyed collection is named by its
    /// verdict on each entry it can affect; any other block by its own name,
    /// for every verdict of it. Those of an instance reached whole are not
    /// named: every one counts.
    pub constraints: Vec<ConstraintName>,
    /// Each instance one level below that it reaches, in table order.
    pub below: Vec<BelowReach>,
}

/// An instance below, by typed steps below the problem's instance, and how
/// it is reached.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct BelowReach {
    /// A sub `[.d]`, a keyed entry `[.xs, ["k"]]`, a connector
    /// `[/connect[k]]`, a made instance `[.d, /made[c]]`; or a member
    /// `[.m]`, for every instance at or below it, reached whole.
    pub steps: Vec<PathStep>,
    pub reached: Reached,
}

/// How an instance below is reached.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum Reached {
    /// Through whether it exists, or in a way the source does not show:
    /// every constraint inside it counts.
    Whole,
    /// Through these of its inputs: each parameter it is given an argument
    /// for ([`Input::Parameter`]), then each path handed into it
    /// ([`Input::Handed`]), then what its braces read of the problem's
    /// instance, which wrote them ([`Input::Writer`]). A reader follows them
    /// through that instance's own problem, which lists each as an input.
    Inputs(Vec<Input>),
}

impl Reached {
    /// Whether the instance is reached through what it is given: whole, a
    /// parameter or a path handed into it. One reached only through what its
    /// braces read of their writer is not. When two sources that reach an
    /// instance have it in common is `before_trial::GroupBelow::shares`'s to
    /// say.
    pub(crate) fn through_what_it_is_given(&self) -> bool {
        match self {
            Reached::Whole => true,
            Reached::Inputs(inputs) => inputs
                .iter()
                .inspect(|_| step())
                .any(|input| !matches!(input, Input::Writer(_))),
        }
    }

    /// Whether the instance is reached through one of the reads `reads` its
    /// braces make of their writer.
    pub(crate) fn through_writer(&self, reads: &HashSet<&WriterRead>) -> bool {
        match self {
            Reached::Whole => false,
            Reached::Inputs(inputs) => inputs
                .iter()
                .inspect(|_| step())
                .any(|input| matches!(input, Input::Writer(read) if reads.contains(read))),
        }
    }
}

/// One objective of the problem.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct ObjectiveRelation {
    /// Its terms, in written order (specification 2.6), each with what can
    /// affect it.
    pub terms: Vec<TermRelation>,
    /// What can reach it otherwise than through the answer of another solve
    /// (specification 1, "Reads directly").
    pub reads_directly: Affectors,
}

/// One term of an objective.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct TermRelation {
    pub affected_by: Affectors,
}

/// The unknowns and inputs of the problem that can affect something, the
/// unknowns in the problem's order.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Default)]
pub struct Affectors {
    pub unknowns: Vec<UnknownName>,
    pub inputs: Vec<Input>,
}

impl Affectors {
    /// These and `others`, one that both name named twice.
    pub(crate) fn joined(mut self, others: &Affectors) -> Self {
        self.unknowns.extend(others.unknowns.iter().cloned());
        self.inputs.extend(others.inputs.iter().cloned());
        self
    }

    /// Whether no unknown it names is among `unknowns`, so that nothing of
    /// that group can affect what it is the affectors of.
    pub(crate) fn names_none_of(&self, unknowns: &HashSet<&UnknownName>) -> bool {
        !self
            .unknowns
            .iter()
            .inspect(|_| step())
            .any(|unknown| unknowns.contains(unknown))
    }
}

/// A value the instance writes that another instance reads, and the
/// unknowns it reads.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct ArgumentRelation {
    pub read: ArgumentRead,
    /// The problem's own unknowns it reads directly, in the problem's
    /// order.
    pub own: Vec<UnknownName>,
    /// Each instance one level below whose unknowns it reads, or into which
    /// it reads deeper.
    pub below: Vec<UnknownsBelow>,
}

/// What an instance writes that another instance reads.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum ArgumentRead {
    /// The argument for `parameter` of the instance at `steps` below: a
    /// sub's, a keyed entry's, a connector's or a made instance's.
    Argument {
        steps: Vec<PathStep>,
        parameter: PathName,
    },
    /// What a constraint or an objective of the braces written for the
    /// instance at `steps` below reads of the instance.
    Writer {
        steps: Vec<PathStep>,
        read: WriterRead,
    },
}

/// The unknowns of one instance below that a read reaches.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct UnknownsBelow {
    /// The instance, by typed steps below the problem's instance.
    pub steps: Vec<PathStep>,
    /// The unknowns it reads there, each named below the problem's
    /// instance.
    pub unknowns: Vec<UnknownName>,
    /// The members of that instance holding instances further down that the
    /// read goes into; a reader follows them through that instance's own
    /// problem.
    pub through: Vec<PathName>,
}

#[cfg(test)]
mod tests {
    use std::collections::HashSet;

    use reify_core::PathName;

    use super::{Affectors, Input};
    use crate::constraint_name::UnknownName;
    use crate::step_map;

    fn name(text: &str) -> PathName {
        PathName::new(text).expect("an identifier")
    }

    fn unknown(member: &str) -> UnknownName {
        UnknownName::below_owner(vec![step_map::member(&name(member))])
    }

    /// Nothing of a group can affect what its affectors are the affectors
    /// of unless they name one of its unknowns: an input never names one,
    /// and an empty group has none to name.
    #[test]
    fn affectors_name_none_of_a_group_unless_they_name_one_of_its_unknowns() {
        let [a, b, c] = ["a", "b", "c"].map(unknown);
        assert!(Affectors::default().names_none_of(&HashSet::from([&a])));
        let naming_b = Affectors {
            unknowns: vec![b.clone()],
            inputs: Vec::new(),
        };
        assert!(!naming_b.names_none_of(&HashSet::from([&a, &b])));
        let naming_c_and_an_input = Affectors {
            unknowns: vec![c],
            inputs: vec![Input::Parameter(name("x"))],
        };
        assert!(naming_c_and_an_input.names_none_of(&HashSet::from([&a, &b])));
        for affectors in [Affectors::default(), naming_b, naming_c_and_an_input] {
            assert!(affectors.names_none_of(&HashSet::new()), "{affectors:?}");
        }
    }
}
