//! What each source of an instance can affect (PRD 5.3, leaf γ₁ #11836;
//! specification 1, "Affect" and "Counts"): for each source a member table
//! holds, the table's own constraints it can affect, verdict by verdict
//! ([`VerdictAt`]), and each instance one level below the table's instance
//! that it reaches, with the inputs it reaches there and that instance's own
//! constraints it can affect, by those inputs or by what the instance's braces
//! give the solves of its own unknowns (#13214), or reached whole. Built by
//! the pass of [`crate::can_affect`] from source alone, never a value. The
//! relation is compositional: a reader goes deeper through each instance's own
//! relation, so a collection or a recursive definition stays finite. What only
//! the inside of an instance tells, at any depth, is recorded of each instance
//! one level below ([`InstanceBelow`]), from a fixpoint of its own
//! (`crate::inside`).
//!
//! A [`TableAffects`] is of one form of the table's instance: what a source
//! can affect depends on which of the definition's arguments the paths the
//! instance is handed replace, since such an argument decides nothing. A
//! table holds one for each such set of paths the program hands an instance
//! ([`crate::by_handed`], introduced by #13149).
//!
//! A value handed into an instance by path (`sub m : Mid { leaf.t = auto
//! }` hands `Mid` the path `leaf.t`) is a source of that instance's own,
//! [`Source::Handed`], and an input of it as a parameter is: the relation
//! follows a claim one level at a time, each instance on the way naming
//! the handed path one hop shorter (leaf ψ₄ #12087).
//!
//! What braces read of the instance that wrote them, through `self`, is a
//! source of their table too, [`Source::Writer`], named by the path it takes
//! to the cell it reads, a member's or an instance's value ([`WriterRead`]),
//! and an input of the instance they are written for: whichever of a
//! constraint and an objective's term reads it (#13156).
//!
//! Where the pass cannot tell, the constraint counts: a constraint with no
//! unit is affected by every source of its table, and an instance whose
//! existence a source can affect (a guard, a count), or which a unit makes
//! through what the pass does not see into (a function value, a lambda, a
//! branch choosing between instances), is reached whole.

use std::cmp::Ordering;

use reify_core::{
    AutoAnchor, AutoSite, AutoSiteSegment, CallChain, PathElement, PathKey, PathName, PathStep,
    Type,
};

use crate::group::BranchCondition;
use crate::located_term::Term;
use crate::names::Names;

/// What the sources of one member table can affect. A definition's table
/// and a sub's or a keyed entry's braces carry their own; a group's branch
/// carries none, since its members are counted in the table holding the
/// group.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Default)]
pub struct TableAffects {
    /// Each source of the table, in the order the table's walk first meets
    /// it, with what it can affect; a source that can affect nothing is
    /// listed too.
    pub sources: Vec<SourceAffects>,
    /// Each instance one level below whose definition the pass knows, with
    /// the tie classes of its inputs, a class of one included: each input
    /// some link inside it, at any depth, can be affected by, with those it
    /// shares a group with. Two sources reaching inputs of one class share a
    /// link (specification 1, "Group"), though no constraint of that
    /// instance's own may count for both. A definition's table only.
    pub below_ties: Vec<BelowTies>,
    /// Each instance one level below whose braces give a solve of its own
    /// something they read of the table's instance, with what (#13156): a
    /// solve that reads that solve's answer rests on it. A definition's table
    /// only.
    pub below_given: Vec<BelowGiven>,
    /// Each objective of the table, in table order.
    pub objectives: Vec<ObjectiveAffects>,
    /// Each guard of the table, by ascending number. A braces table's also
    /// hold those of the arguments written in the braces, in the terms of the
    /// instance the braces are written on, which know the writer only by what
    /// the braces read of it ([`Source::Writer`]); the writer's own table holds
    /// the same guards in its own terms ([`TableAffects::braces_guards`]).
    pub guards: Vec<GuardAffects>,
    /// Each guard of an argument the table writes in the braces of an
    /// instance one level below whose definition the pass knows, by name or
    /// by path, in table order, with what can affect it in the table's own
    /// terms: a read of the instance below is lifted onto what the table
    /// writes for it, and an unknown a solve below decides is followed through
    /// that solve. One entry per such instance a member writes such a guard
    /// for: a sub declared several times has one for each declaration, though
    /// no problem lists an `auto` of such a sub. An instance whose definition
    /// the pass does not know has no entry, so a guard missing here is one not
    /// recorded, and not one nothing affects. A definition's table only.
    pub braces_guards: Vec<BelowGuards>,
    /// What each argument the table writes, and each read of the instance a
    /// constraint or an objective of the braces it writes makes, reads of
    /// unknowns (PRD 5.3, for the report of a loop). A definition's table
    /// only.
    pub arguments: Vec<ArgumentReads>,
    /// Each place where an undetermined verdict's cause can start, with the
    /// sources that can affect it (leaf γ₂ #11837, [`crate::gap_places`]):
    /// a definition's table lists its named members, its list collections'
    /// elements, its constraints and its `auto` sites; a braces table its
    /// constraints alone.
    pub places: Vec<PlaceAffects>,
    /// Each instance one level below the table's instance, in table order,
    /// each once, whether or not a source reaches it, so that a reader can
    /// visit every one below an instance reached whole (leaf γ₂ #11837), with
    /// what the source says of its inside. A definition's table only.
    pub instances_below: Vec<InstanceBelow>,
    /// Each `auto` the table writes by path (a claim, leaf ψ₄ #12087) whose
    /// path resolves, in the order of its sources, with the guard tests of
    /// each hop the path passes through. A definition's table only.
    pub claims: Vec<ClaimHops>,
}

impl TableAffects {
    /// What `source` can affect, where the table holds it.
    pub fn of(&self, source: &Source) -> Option<&Reach> {
        self.sources
            .iter()
            .find(|held| &held.source == source)
            .map(|held| &held.reach)
    }

    /// What `source` reaches directly one level below, nothing where the
    /// table does not hold it.
    pub fn directly_of(&self, source: &Source) -> &[BelowDirectly] {
        self.sources
            .iter()
            .find(|held| &held.source == source)
            .map_or(&[], |held| held.directly.as_slice())
    }

    /// The sources that can affect the guard numbered `index`.
    pub fn guard(&self, index: u64) -> Option<&[Source]> {
        self.guards
            .iter()
            .find(|guard| guard.index == index)
            .map(|guard| guard.sources.as_slice())
    }
}

/// An instance one level below a table's own, and what the source says lies
/// inside it: what a solve must know of an instance a trial could not enter
/// (introduced by #13325).
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct InstanceBelow {
    /// By typed steps, as [`BelowReach::steps`] names it; a list collection,
    /// by its own.
    pub steps: Vec<PathStep>,
    /// Whether it, or for a list any element, may hold a constraint: one of
    /// its definition, of the braces written for it, or of an instance below
    /// it, at any depth; true where the pass does not see into it, or where
    /// an instance it lists nowhere may be inside, as one an argument makes is.
    pub may_hold_constraint: bool,
    /// The sources of the table an objective inside it, at any depth, reads
    /// directly (specification 1, "Reads directly"), its braces' included,
    /// and what decides whether the instance is there, which each objective
    /// inside is under; everything that reaches it where the pass does not
    /// see into it. Complete only where no constraint may be inside: an
    /// instance a line of a definition makes on the way, which is listed
    /// nowhere, is said to hold a constraint alone.
    pub objectives_read_directly_by: Vec<Source>,
    /// Each objective the table writes in its braces, in table order: a term
    /// of one is a link of the table's sources that is inside no definition's
    /// own table, so no class of [`TableAffects::below_ties`] holds it (leaf
    /// ψ₄ #12087). By objective, so that what one line can choose is read
    /// from it (leaf ψ₅ #12089).
    pub braces_objectives: Vec<BracesObjective>,
}

/// An objective a table writes in the braces of an instance one level below
/// it.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct BracesObjective {
    /// Which declaration of the instance writes it, of those that write the
    /// same one, in two branches or from two traits: its position among them
    /// in table order, those with no braces counted.
    pub declaration: usize,
    /// Its number among the objectives of that declaration's braces, in
    /// table order.
    pub number: usize,
    /// What can affect each of its terms, in the table's own terms, what
    /// decides whether the instance is there included (#13156).
    pub terms: Vec<Vec<Source>>,
}

/// An `auto` written by path in a sub's or a keyed entry's braces (`sub m
/// : Mid { leaf.t = auto }`), a claim of its writer (leaf ψ₄ #12087): its
/// site, and each hop the path passes through, so that the instance layer
/// can tell whether the instance it claims exists from source alone.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct ClaimHops {
    /// The claim's site: the sub or keyed entry the braces are written on,
    /// then one argument segment per hop, then the parameter
    /// (`auto[m.leaf.t]`).
    pub site: AutoSite,
    /// Each hop of the path, outermost first.
    pub hops: Vec<HopGuards>,
    /// The type the parameter the path ends at is declared with, in the
    /// member table of the definition its last hop reaches: what the claim
    /// is solved as. Read from the tables, so it is there through a hop in
    /// a branch, a trait's or a generic's too, which the writer's
    /// [`crate::Argument::parameter_type`] is not. None where the parameter
    /// declares no value type.
    pub value_type: Option<Type>,
}

/// One hop of a claim's path: a sub of the instance at `steps`.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct HopGuards {
    /// The hop's name.
    pub name: PathName,
    /// The instance declaring it, by typed steps below the claimer's
    /// instance: the sub or keyed entry the braces are written on, then the
    /// hops before this one.
    pub steps: Vec<PathStep>,
    /// Each declaration of the name in that instance's definition, in table
    /// order into branches, with the guard tests it is under: the enclosing
    /// groups' guards read as each branch's condition, outermost first, then
    /// its own guard holding. A declaration under no guard has none.
    pub declarations: Vec<Vec<HopGuard>>,
}

/// One guard test a hop is declared under, in the hop's instance's terms.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct HopGuard {
    /// The guard's number in the hop's definition's sequence of guards.
    pub index: u64,
    /// What the guard is read as.
    pub condition: BranchCondition,
    /// The sources that can affect the guard, by any route, in the
    /// claimer's terms: the guard's own sources lifted through each instance
    /// on the path, in the claimer's table's order of sources.
    pub sources: Vec<Source>,
}

/// A value handed into an instance by path: the subs it passes through
/// below that instance, outermost first, never none, then the parameter it
/// is for. `sub m : Mid { leaf.t = auto }` hands `Mid` the path `leaf.t`.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct HandedPath {
    through: Vec<PathName>,
    parameter: PathName,
}

/// A handed path built through no sub: a value for an instance's own
/// parameter is an argument, never a handed path.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EmptyHandedPath {
    pub parameter: PathName,
}

impl std::fmt::Display for EmptyHandedPath {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            f,
            "a handed path for `{}` passes through no sub",
            self.parameter.as_str()
        )
    }
}

impl HandedPath {
    pub fn new(through: Vec<PathName>, parameter: PathName) -> Result<Self, EmptyHandedPath> {
        if through.is_empty() {
            return Err(EmptyHandedPath { parameter });
        }
        Ok(Self { through, parameter })
    }

    /// The subs it passes through, outermost first; never empty.
    pub fn through(&self) -> &[PathName] {
        &self.through
    }

    pub fn parameter(&self) -> &PathName {
        &self.parameter
    }

    /// The sub of the instance it is handed to that it passes through
    /// first.
    pub fn first(&self) -> &PathName {
        &self.through[0]
    }

    /// The path it continues as in that sub: one hop shorter, or `None`
    /// where it ends at that sub's parameter.
    pub fn below(&self) -> Option<HandedPath> {
        (self.through.len() > 1).then(|| HandedPath {
            through: self.through[1..].to_vec(),
            parameter: self.parameter.clone(),
        })
    }

    /// The path text: the hops, then the parameter, joined by `.`.
    pub fn text(&self) -> String {
        self.names().collect::<Vec<_>>().join(".")
    }

    /// The names of the hops, then the parameter's.
    fn names(&self) -> impl Iterator<Item = &str> {
        self.through
            .iter()
            .chain([&self.parameter])
            .map(PathName::as_str)
    }
}

/// Handed paths by their names, hop by hop, then the parameter.
impl Ord for HandedPath {
    fn cmp(&self, other: &Self) -> Ordering {
        self.names().cmp(other.names())
    }
}

impl PartialOrd for HandedPath {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

/// What braces read of the instance that wrote them, through `self`, by its
/// path below that instance: the subs the read passes through, outermost
/// first, each with the key of the entry it names where it is a keyed
/// collection, then the member read, or the instance they lead to, read as a
/// value. `self.s` is `s`, `self.leaf.t` is `leaf.t`, `self.xs["a"].t` is
/// `xs["a"].t`, and `self.leaf` as a function's argument is `leaf`, as a value.
/// The first name alone would say that `leaf` is read, not which of its
/// members, so what one of them is given could not be told from what another
/// is (#13156).
///
/// Its steps ([`Self::cell_steps`]) are those of the very cell the line reads:
/// where a solve given it reads it before its first trial, and where a loop's
/// report reads it. A structure value is one cell, so a line that takes a
/// member of it, `self.d.w`, reads the cell `d` and goes on by `w` inside the
/// value; what can affect the read is what can affect that member alone
/// ([`Self::steps`]), as it is where the owner's own body reads it.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct WriterRead {
    through: Vec<(PathName, Option<PathKey>)>,
    end: ReadEnd,
    /// The steps the line goes on by inside the value of the cell; none where
    /// it takes the value whole.
    inside: Vec<PathStep>,
}

/// What a read of the writer ends at.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
enum ReadEnd {
    /// The member of this name: its value; of a sub or a collection, whether
    /// it is there and which elements it has.
    Member(PathName),
    /// The instance the read has come to, as a value: a function's argument.
    AsValue,
}

impl WriterRead {
    /// The writer's own member `member`.
    pub fn own(member: PathName) -> Self {
        Self::below(Vec::new(), member)
    }

    /// The member `member` of the instance the read comes to through the
    /// subs `through` of the writer, each with the entry it names.
    pub(crate) fn below(through: Vec<(PathName, Option<PathKey>)>, member: PathName) -> Self {
        Self {
            through,
            end: ReadEnd::Member(member),
            inside: Vec::new(),
        }
    }

    /// The same read, going on by `inside` in the value of its cell.
    pub(crate) fn going_on(self, inside: &[PathStep]) -> Self {
        Self {
            inside: inside.to_vec(),
            ..self
        }
    }

    /// The instance the read comes to through the subs `through` of the
    /// writer, read as a value; the writer itself through none.
    pub(crate) fn as_value(through: Vec<(PathName, Option<PathKey>)>) -> Self {
        Self {
            through,
            end: ReadEnd::AsValue,
            inside: Vec::new(),
        }
    }

    /// The member it ends at; none where it reads an instance as a value.
    fn member(&self) -> Option<&PathName> {
        match &self.end {
            ReadEnd::Member(member) => Some(member),
            ReadEnd::AsValue => None,
        }
    }

    /// The writer's member it starts at: the one it reads, or the sub it
    /// passes through first; none where it reads the writer itself.
    pub(crate) fn first(&self) -> Option<&PathName> {
        match self.through.first() {
            Some((sub, _)) => Some(sub),
            None => self.member(),
        }
    }

    /// The typed steps, below the writer, of what it reads: those of its cell,
    /// then those it goes on by inside the cell's value.
    pub(crate) fn steps(&self) -> Vec<PathStep> {
        let mut steps = self.cell_steps();
        steps.extend(self.inside.iter().cloned());
        steps
    }

    /// The typed steps, below the writer, of the cell it reads.
    pub fn cell_steps(&self) -> Vec<PathStep> {
        let mut steps = Vec::new();
        for (sub, entry) in &self.through {
            steps.push(PathStep::Member(sub.clone()));
            steps.extend(
                entry
                    .clone()
                    .map(|key| PathStep::Element(PathElement::Key(key))),
            );
        }
        steps.push(match &self.end {
            ReadEnd::Member(member) => PathStep::Member(member.clone()),
            ReadEnd::AsValue => PathStep::AsValue,
        });
        steps
    }

    /// The path text: the subs, each with its entry's key in brackets, then
    /// the member, then what it goes on by inside that member's value, joined by
    /// `.`; `self` for the writer itself.
    pub fn text(&self) -> String {
        if self.through.is_empty() && self.end == ReadEnd::AsValue {
            return "self".to_string();
        }
        let hops = self.through.iter().map(|(sub, entry)| match entry {
            Some(key) => format!("{}{}", sub.as_str(), PathElement::Key(key.clone())),
            None => sub.as_str().to_string(),
        });
        let cell = hops
            .chain(self.member().map(|member| member.as_str().to_string()))
            .collect::<Vec<_>>()
            .join(".");
        cell + &self.inside_text()
    }

    /// What it goes on by inside its cell's value, as text after the cell's.
    fn inside_text(&self) -> String {
        self.inside
            .iter()
            .map(|step| match step {
                PathStep::Member(name) => format!(".{}", name.as_str()),
                PathStep::Element(element) => element.to_string(),
                PathStep::Count(name) => format!(".{}.count", name.as_str()),
                // The value itself, and what no path text names.
                _ => String::new(),
            })
            .collect()
    }

    /// Each name it passes through with its entry's key, then the member's.
    fn names(&self) -> impl Iterator<Item = (&str, Option<&str>)> {
        self.through
            .iter()
            .map(|(sub, entry)| (sub.as_str(), entry.as_ref().map(PathKey::as_str)))
            .chain(self.member().map(|member| (member.as_str(), None)))
    }
}

/// Reads of the writer by their names, sub by sub, each with its entry's
/// key, then the member; of two of the same names, that of the member's cell
/// before that of the instance's value; of two of one cell, by the steps they
/// go on by inside its value, as their debug text, which tells any two apart.
impl Ord for WriterRead {
    fn cmp(&self, other: &Self) -> Ordering {
        let as_value = |read: &Self| read.end == ReadEnd::AsValue;
        let inside = |read: &Self| format!("{:?}", read.inside);
        self.names()
            .cmp(other.names())
            .then_with(|| as_value(self).cmp(&as_value(other)))
            .then_with(|| inside(self).cmp(&inside(other)))
    }
}

impl PartialOrd for WriterRead {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

/// A place where an undetermined verdict's cause can start, and the
/// sources that can affect it, in the table's order of sources.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct PlaceAffects {
    pub place: GapPlace,
    pub sources: Vec<Source>,
}

/// Where an undetermined verdict's cause can start, in a table's terms.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum GapPlace {
    /// A named member: its value, and whether it is present.
    Member(PathName),
    /// An element of the list collection `name` read by index, whichever
    /// index: whether it exists.
    Element(PathName),
    /// The own operation of a verdict of the table's constraints (a braces
    /// table's: of its braces'). Of a forall block over a keyed collection, a
    /// place for its verdict on each entry, and one for the block itself
    /// ([`VerdictAt::entry`] none), which is read before its verdicts.
    Constraint(VerdictAt),
    /// An unknown with no name of its own, at its site.
    Auto(AutoSite),
}

/// A verdict of a table's constraints.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct VerdictAt {
    /// Its constraint, by number among the instance's constraints (a braces
    /// table's: among its braces').
    pub constraint: u64,
    /// Of a forall block over a keyed collection, the entry it is about. None
    /// for the one verdict of a constraint that is no block, and, of a block
    /// whose elements the source does not name (a list collection's, a range's,
    /// a list's or a set's), for every verdict of it together.
    pub entry: Option<PathKey>,
}

/// Verdicts by their constraint's number, then by their entry's key as text,
/// one with no entry first.
impl Ord for VerdictAt {
    fn cmp(&self, other: &Self) -> Ordering {
        fn key(verdict: &VerdictAt) -> (u64, Option<&str>) {
            let entry = verdict.entry.as_ref().map(PathKey::as_str);
            (verdict.constraint, entry)
        }
        key(self).cmp(&key(other))
    }
}

impl PartialOrd for VerdictAt {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

/// The tie classes of the inputs of one instance below.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct BelowTies {
    /// The instance, by typed steps below the table's instance, as
    /// [`BelowReach::steps`] names it.
    pub steps: Vec<PathStep>,
    /// Its classes, ordered by their first parameter, then their first
    /// handed path.
    pub classes: Vec<TieClass>,
}

/// What the solves of one instance below are given of the table's instance by
/// what its braces read of it.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct BelowGiven {
    /// The instance, by typed steps below the table's instance, as
    /// [`BelowReach::steps`] names it.
    pub steps: Vec<PathStep>,
    /// What a constraint of its braces, or a term of an objective there that
    /// reads an unknown of it, reads of the table's instance, ordered.
    pub reads: Vec<WriterRead>,
}

/// One tie class of an instance's inputs: its parameters and the paths it
/// is handed.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Default)]
pub struct TieClass {
    /// Its parameters, ordered by name.
    pub inputs: Names,
    /// Its handed paths, ordered.
    pub handed: Vec<HandedPath>,
}

/// One objective, split into its terms (specification 2.6).
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct ObjectiveAffects {
    /// Its terms, in written order, each with what can affect it.
    pub terms: Vec<TermAffects>,
    /// The sources whose value can reach the objective without passing
    /// through another unknown that some solve decides: through `let`s,
    /// parameters and arguments, an instance below's parameter or `pub
    /// let`, a named function's body, and a guard or a count the objective
    /// is under (specification 1, "Reads directly"); unknowns and inputs
    /// alike, so that an owner reads it directly through what it gives.
    pub reads_directly: Vec<Source>,
}

/// One term of an objective, and the sources that can affect it, by any
/// route.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct TermAffects {
    pub term: Term,
    pub sources: Vec<Source>,
}

/// One guard: a member's or a group's `where`, or a guarded argument's in
/// braces, by its number in the table's sequence of guards.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct GuardAffects {
    pub index: u64,
    pub sources: Vec<Source>,
}

/// The guards of the arguments a table writes in the braces of one instance
/// below.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct BelowGuards {
    /// The instance, by typed steps below the table's instance, as
    /// [`BelowReach::steps`] names it.
    pub steps: Vec<PathStep>,
    /// The guards, by their numbers among the braces' guards, ascending.
    pub guards: Vec<GuardAffects>,
}

/// A value the table writes for an instance below, or what braces it writes
/// read of the table's instance, and the unknowns it reads.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct ArgumentReads {
    pub read: WrittenValue,
    /// The unknowns of the table's own instance it reads directly, in the
    /// table's order of sources.
    pub own: Vec<Source>,
    /// Each instance one level below whose unknowns it reads, or into which
    /// it reads deeper, in the order first met.
    pub below: Vec<UnknownsRead>,
}

/// What a table writes that another instance reads.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum WrittenValue {
    /// The argument for `parameter` of the instance at `steps` below: a
    /// sub's, a keyed entry's, a connector's, or a made instance's.
    Argument {
        steps: Vec<PathStep>,
        parameter: PathName,
    },
    /// What a constraint or an objective of the braces written for the
    /// instance at `steps` below reads of the table's instance.
    Writer {
        steps: Vec<PathStep>,
        read: WriterRead,
    },
}

/// The unknowns of one instance below that a read reaches.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct UnknownsRead {
    /// The instance, by typed steps below the table's instance.
    pub steps: Vec<PathStep>,
    /// Its unknowns it reads directly, in that instance's terms.
    pub unknowns: Vec<Source>,
    /// The members of that instance holding instances further down that the
    /// read goes into: a reader follows them through that instance's own
    /// relation.
    pub through: Vec<PathName>,
}

/// One source of a table and what it can affect.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct SourceAffects {
    pub source: Source,
    /// What it can affect, by any route.
    pub reach: Reach,
    /// Each instance one level below the table's instance that it reaches
    /// directly, each once, in table order: what its value comes into
    /// without passing through another unknown some solve decides
    /// (specification 1, "Reads directly"; [`crate::reached_directly`],
    /// introduced by #13160). A definition's table only.
    pub directly: Vec<BelowDirectly>,
}

/// An instance one level below, and how a source reaches it directly.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct BelowDirectly {
    /// The typed steps below the table's instance, as
    /// [`BelowReach::steps`] names it.
    pub steps: Vec<PathStep>,
    pub reached: ReachedDirectly,
}

/// How a source reaches an instance below directly.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum ReachedDirectly {
    /// It decides whether the instance exists, or what it is given in a way
    /// the pass cannot tell.
    Whole,
    /// Its value comes in by these, never none, each named as a source of
    /// that instance's tables and in the order of [`Source`]: a parameter
    /// it is given ([`Source::Member`]), a path handed into it
    /// ([`Source::Handed`]), or what the braces written for it read of the
    /// table's instance ([`Source::Writer`]).
    Inputs(Vec<Source>),
}

/// Where a value can come into the table's instance that the source does
/// not fix: an unknown of the instance, an input a writer may give, or what
/// the braces read of their writer.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum Source {
    /// A member of the instance: a named unknown (a typed `let` or a `param`
    /// written `auto`), or a parameter, whose argument a writer may give.
    Member(PathName),
    /// An unknown with no name of its own, at its rule-F site below the
    /// instance that wrote it: an `auto` written as an argument of a sub, a
    /// keyed entry or a connector, a sub's placement written `at auto`, or a
    /// constructor call's `auto` that rule F anchors.
    Auto(AutoSite),
    /// A value handed into the instance by path, which a writer above may
    /// give: an input, as a parameter is (leaf ψ₄ #12087).
    Handed(HandedPath),
    /// What the braces the table is written in read of the instance that
    /// wrote them, through `self`; only a braces table holds one.
    Writer(WriterRead),
}

/// Sources are ordered by their structure: a member, then an `auto`, then a
/// handed path, then a read of the writer; names by their text; an `auto` by
/// its anchor, then its segments in turn; a handed path and a read of the
/// writer by their names. The pass lists sources its table's order does not
/// hold in this order, so what it records does not depend on how a source
/// prints, but for one tie: two reads of one member of the writer that go on
/// by different steps inside its value are told apart by those steps' debug
/// text (`Ord for WriterRead`).
impl Ord for Source {
    fn cmp(&self, other: &Self) -> Ordering {
        let rank = |source: &Source| match source {
            Source::Member(_) => 0,
            Source::Auto(_) => 1,
            Source::Handed(_) => 2,
            Source::Writer(_) => 3,
        };
        match (self, other) {
            (Source::Member(a), Source::Member(b)) => a.as_str().cmp(b.as_str()),
            (Source::Auto(a), Source::Auto(b)) => site_order(a, b),
            (Source::Handed(a), Source::Handed(b)) => a.cmp(b),
            (Source::Writer(a), Source::Writer(b)) => a.cmp(b),
            _ => rank(self).cmp(&rank(other)),
        }
    }
}

impl PartialOrd for Source {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

/// Two `auto` sites by their anchor, then their segments in turn.
fn site_order(a: &AutoSite, b: &AutoSite) -> Ordering {
    fn anchor(site: &AutoSite) -> (u8, &str, Option<&str>, u64) {
        match site.anchor() {
            AutoAnchor::Member { name, key } => {
                (0, name.as_str(), key.as_ref().map(|key| key.as_str()), 0)
            }
            AutoAnchor::Connect(index) => (1, "", None, *index),
        }
    }
    fn segment(segment: &AutoSiteSegment) -> (u8, &str, Option<&CallChain>) {
        match segment {
            AutoSiteSegment::Argument(name) => (0, name.as_str(), None),
            AutoSiteSegment::Chain(chain) => (1, "", Some(chain)),
            AutoSiteSegment::Placement => (2, "", None),
        }
    }
    anchor(a).cmp(&anchor(b)).then_with(|| {
        a.segments()
            .iter()
            .map(segment)
            .cmp(b.segments().iter().map(segment))
    })
}

/// What one source can affect.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Default)]
pub struct Reach {
    /// The verdicts of the table's own constraints (a braces table's: of its
    /// braces') it can affect, ascending.
    pub constraints: Vec<VerdictAt>,
    /// Each instance one level below the table's instance that it reaches,
    /// in table order.
    pub below: Vec<BelowReach>,
}

/// An instance one level below, and how a source reaches it.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct BelowReach {
    /// The typed steps below the table's instance: a sub `[d]`, a keyed
    /// entry `[xs, ["k"]]`, a connector `[connect[k]]`, a made instance
    /// `[d, made[c]]`; or a member `[m]`, whole, for every instance at or
    /// below it (a list collection's elements, the instances a unit makes
    /// through what the pass does not see into). A claim is followed one
    /// level at a time, through the handed inputs of the instance below
    /// (leaf ψ₄, introduced by #12087), so no reach names an instance
    /// deeper than these.
    pub steps: Vec<PathStep>,
    pub reached: Reached,
}

/// How a source reaches an instance below.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum Reached {
    /// It can affect whether the instance exists, or what it is given in a
    /// way the pass cannot tell: every constraint inside it counts.
    Whole,
    /// It can affect what the instance's inputs are given, or what its
    /// braces read of the table's instance.
    Inputs(InputsReached),
}

/// The inputs of an instance below that a source reaches, and the verdicts of
/// the instance's constraints it can affect.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Default)]
pub struct InputsReached {
    /// The instance's parameters whose arguments it can affect.
    pub inputs: Names,
    /// The paths handed into the instance whose values it can affect,
    /// ordered (leaf ψ₄ #12087).
    pub handed: Vec<HandedPath>,
    /// What the instance's braces read of the table's instance, through
    /// `self`, that it can affect, ordered (#13156). A reader follows each
    /// into the braces' own table, as it follows an input.
    pub writer: Vec<WriterRead>,
    /// The verdicts of the instance's own constraints it can affect,
    /// ascending: by its parameters and handed paths, and by what the
    /// instance's braces give the solves of its own unknowns (#13214).
    pub constraints: Vec<VerdictAt>,
    /// The verdicts of the constraints written in the instance's braces it can
    /// affect, ascending.
    pub braces_constraints: Vec<VerdictAt>,
}
