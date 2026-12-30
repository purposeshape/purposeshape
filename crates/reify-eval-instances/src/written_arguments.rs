//! The arguments a sub's declarer wrote (PRD 5.4): the writer's definition,
//! each argument's parameter, scope, guard and unit, and, where any is
//! written `auto`, the member they are written for, the sub or a keyed
//! collection's entry. The instance of the sub holds them as a constant, so
//! its cells follow its arguments. An argument written `auto` is an unknown
//! of the writer, named by the site that member and the parameter make
//! ([`WrittenArguments::unknown_site`]), as is an `auto` one writes as a
//! constructor call's argument ([`WrittenArgument::Unit`]). Arguments
//! with no `auto` keep no member, so the instances of equal subs stay equal
//! in content (contract 5.3).
//!
//! They also hold the arguments the declarer wrote in the sub's braces by a
//! path through subs, which the instance hands on to its own subs, and the
//! lines of such arguments handed down to the instance from further out
//! ([`crate::handed_arguments`], leaf ψ₃ #12085). A parameter reads the
//! argument written furthest out: a handed line's, outermost first, before
//! its declarer's own ([`WrittenArguments::for_parameter`]).
//!
//! Below an instance opened from a structure value they also hold the values
//! that instance was given by path ([`ValuesByPath`], introduced by #13178).
//! One differs from a line in that it is a constant: it has no text and no
//! writer, so nothing of where the value was read enters the content of what
//! it opens to. It is written further out than every line, under no guard.
//!
//! For what may be a shape they also say which placements it is re-expressed
//! by ([`crate::handed_placements`], introduced by #13204): one the declarer
//! wrote by the `at` of the sub itself, whose name they keep where it is
//! written with one and given what may be a shape; a line's by those on its
//! way; and a value from an opened instance by none, since it is carried in
//! the frame of the leaf it is for.
//!
//! One rule says which argument holds for a target, a parameter written by
//! name or by path ([`reify_eval_source::holding`]): the cell reads by it,
//! and the enumeration of the unknowns arguments write lists only an `auto`
//! that holds ([`reify_eval_source::own_argument_holds`]; leaf ψ₄,
//! introduced by #12087), so no unknown is listed that no cell reads, but
//! one. The lines handed down hold what was written further out, never what
//! is written further in. So a claim is listed by its outer writer even
//! where an argument further in is written for the same parameter under a
//! guard; the parameter reads neither, and answers
//! [`crate::failure::Unbuilt::SeveralGuardedArguments`].

use std::hash::{Hash, Hasher};

use reify_core::{AutoAnchor, AutoSite, DefinitionName, PathKey, PathName};
use reify_eval_core::Hash128;
use reify_eval_source::{
    Argument, ArgumentScope, Guard, HandedIn, HandedPath, Holding, PathArgument, UnitId, holding,
    own_by_name, own_by_path, written_paths,
};

use crate::auto_sites::AutosAt;
use crate::content::{content_of, hash_arguments, hash_path_arguments};
use crate::handed_arguments::{self, HandedLine, LineFrom};
use crate::handed_placements::{HandedPlacement, WayDown, may_be_a_shape};
use crate::made_arguments::{MadeArgument, ValuesByPath};

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct WrittenArguments {
    writer: DefinitionName,
    /// The member written for, kept only where an argument is `auto`.
    written_for: Option<WrittenFor>,
    arguments: Vec<Argument>,
    /// The arguments the declarer wrote in the sub's braces by path, which
    /// the instance hands on and never takes for its own.
    paths: Vec<PathArgument>,
    /// The lines handed down to the instance from further out, outermost
    /// first.
    handed: Vec<HandedLine>,
    /// The values handed down to the instance from one opened from a
    /// structure value above it.
    values: ValuesByPath,
    /// The sub's own name, kept only where it is written with `at` and the
    /// declarer gives it what may be a shape.
    placed: Option<PathName>,
}

/// What a declarer wrote arguments for, as the anchor of the unknowns they
/// write: a sub, a keyed collection's entry with its key, or a connect's
/// connector.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub(crate) struct WrittenFor {
    anchor: AutoAnchor,
}

impl WrittenFor {
    /// The sub `member`, or with `key` the keyed collection `member`'s
    /// entry.
    pub(crate) fn member(member: PathName, key: Option<PathKey>) -> Self {
        Self {
            anchor: AutoAnchor::Member { name: member, key },
        }
    }

    /// The connector of the declarer's connect `k`.
    pub(crate) fn connector(k: u64) -> Self {
        Self {
            anchor: AutoAnchor::Connect(k),
        }
    }

    /// The site of the unknown an `auto` written here for `parameter` is.
    pub(crate) fn unknown_site(&self, parameter: &PathName) -> AutoSite {
        self.path_site(&[], parameter)
    }

    /// The site of the unknown an `auto` written here by the path
    /// `through` for `parameter` is, a claim: the anchor, one argument per
    /// hop, then the parameter (`auto[m.leaf.t]`).
    pub(crate) fn path_site(&self, through: &[PathName], parameter: &PathName) -> AutoSite {
        AutosAt::of_path(&self.anchor, through, parameter)
            .whole_argument()
            .expect("an argument's own site")
    }

    /// What is written for: the anchor of the unknowns written here.
    pub(crate) fn anchor(&self) -> &AutoAnchor {
        &self.anchor
    }

    /// Where the unknowns the argument for `parameter` written here writes
    /// are named.
    pub(crate) fn autos_at(&self, parameter: &PathName) -> AutosAt {
        AutosAt::of_argument(&self.anchor, parameter)
    }
}

/// What was written for one parameter.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum WrittenArgument {
    /// The unit `unit`, written in `written_in`, the constructor `auto`s it
    /// writes named at `autos_at`, where it writes any.
    Unit {
        written_in: ArgumentScope,
        unit: UnitId,
        autos_at: Option<AutosAt>,
    },
    /// A braces assignment of the unit `unit`, under the braces guard
    /// `guard`, which has a unit.
    Guarded { guard: Guard, unit: UnitId },
    /// Several arguments, any of them guarded, which no rule yet chooses
    /// among ([`crate::failure::Unbuilt::SeveralGuardedArguments`]).
    SeveralGuarded,
    /// An argument written `auto`, under its braces guard where it has one.
    /// While the guard holds, its value is an unknown of the instance whose
    /// text wrote it (design 6.2). While it does not, the parameter keeps
    /// its own default, itself the receiving instance's unknown where that
    /// default is `auto`.
    Unknown { guard: Option<Guard> },
    /// An argument the second output built no unit for, or whose guard it
    /// built none for; `guard` is its braces guard where it has one.
    NoUnit { guard: Option<Guard> },
    /// An argument handed down by path on the line `line` of the instance:
    /// the unit `unit` of `writer`'s text, read where its braces' rule reads
    /// names, at the instance the line's braces are written on and its
    /// writer; under that instance's braces guard `guard`, where it has one,
    /// which has a unit.
    Handed {
        line: usize,
        writer: DefinitionName,
        unit: UnitId,
        guard: Option<Guard>,
    },
    /// An argument written `auto` handed down by path on the line `line` of
    /// the instance, a claim: an unknown of the line's writer at `site`
    /// (leaf ψ₄, introduced by #12087); under the braces guard `guard` of
    /// the instance the line's braces are written on, where it has one,
    /// which has a unit.
    HandedUnknown {
        line: usize,
        site: AutoSite,
        guard: Option<Guard>,
    },
    /// A value handed down by path from an instance opened from a structure
    /// value above, a constant under no guard.
    HandedValue(MadeArgument),
}

/// One writer of a parameter.
enum Writing<'a> {
    /// A value handed down from an opened instance above.
    Value(&'a MadeArgument),
    /// An argument handed down on the line at its index, with its claim's
    /// site where it is written `auto` and its way where it may be a shape.
    Line {
        line: usize,
        argument: &'a Argument,
        site: Option<&'a AutoSite>,
        way: Option<&'a WayDown>,
    },
    /// An argument written by the declarer.
    Own(&'a Argument),
}

impl Writing<'_> {
    /// Whether it is written under a braces guard.
    fn is_guarded(&self) -> bool {
        match self {
            Writing::Value(_) => false,
            Writing::Line { argument, .. } | Writing::Own(argument) => argument.guard.is_some(),
        }
    }
}

impl WrittenArguments {
    /// The `arguments` and `paths` `writer` wrote for the member
    /// `written_for`, handed no line and no value.
    pub(crate) fn new(
        writer: DefinitionName,
        written_for: WrittenFor,
        arguments: Vec<Argument>,
        paths: Vec<PathArgument>,
    ) -> Self {
        let path_auto = paths.iter().any(|path| path.argument.unknown);
        Self {
            writer,
            written_for: (path_auto
                || arguments
                    .iter()
                    .any(|argument| argument.unknown || !argument.constructor_autos.is_empty()))
            .then_some(written_for),
            arguments,
            paths,
            handed: Vec::new(),
            values: ValuesByPath::default(),
            placed: None,
        }
    }

    /// These arguments, of the sub `sub` where it is written with `at`: kept
    /// where any of them, by name or by path, may be a shape, which is then
    /// re-expressed by that placement.
    pub(crate) fn placed(self, sub: Option<&PathName>) -> Self {
        let by_path = self.paths.iter().map(|path| &path.argument);
        let gives_a_shape = self.arguments.iter().chain(by_path).any(may_be_a_shape);
        Self {
            placed: sub.filter(|_| gives_a_shape).cloned(),
            ..self
        }
    }

    /// These arguments, handed `lines` from further out, outermost first.
    pub(crate) fn handed(self, lines: Vec<HandedLine>) -> Self {
        Self {
            handed: lines,
            ..self
        }
    }

    /// These arguments, handed `values` from an opened instance above.
    pub(crate) fn handed_values(self, values: ValuesByPath) -> Self {
        Self { values, ..self }
    }

    /// How many writers above the instance the braces of its handed line
    /// `line` were written.
    pub(crate) fn line_up(&self, line: usize) -> u32 {
        self.handed[line].up()
    }

    /// The lines the sub `sub` of the instance given these arguments
    /// receives, outermost first, each with where its bindings come from
    /// ([`handed_arguments::handed_to`]).
    pub(crate) fn handed_to(&self, sub: &PathName) -> Vec<(HandedLine, LineFrom)> {
        handed_arguments::handed_to(
            sub,
            &self.handed,
            &self.writer,
            self.written_for.as_ref().map(WrittenFor::anchor),
            self.placed.as_ref(),
            &self.paths,
        )
    }

    /// The values the sub `sub` of the instance given these arguments
    /// receives.
    pub(crate) fn values_to(&self, sub: &PathName) -> ValuesByPath {
        self.values.through(sub)
    }

    /// For each writer of `parameter` below the subs `below` (by name where
    /// `below` is empty) of the sub `sub` of the instance given these from
    /// further out than `sub`'s declarer, outermost first, whether it is
    /// guarded: the value `sub` receives for that target, which is not, then
    /// each argument for it on the lines `sub` receives.
    pub(crate) fn handed_guards(
        &self,
        sub: &PathName,
        below: &[PathName],
        parameter: &PathName,
    ) -> Vec<bool> {
        let value = self.values.reaches(sub, below, parameter).then_some(false);
        let lines = self.handed_to(sub);
        let arguments = lines
            .iter()
            .flat_map(|(line, _)| line.arguments())
            .filter(|handed| handed.is_for(below, parameter))
            .map(|handed| handed.argument.guard.is_some());
        value.into_iter().chain(arguments).collect()
    }

    /// The site of the unknown an `auto` written for `parameter` is: of
    /// the writer, at the member these arguments are written for.
    ///
    /// # Panics
    ///
    /// If no argument is written `auto`, so none is an unknown.
    pub(crate) fn unknown_site(&self, parameter: &PathName) -> AutoSite {
        self.written_for
            .as_ref()
            .expect("arguments with one written `auto` keep the member written for")
            .unknown_site(parameter)
    }

    /// The site of the claim an `auto` the declarer wrote by `path` in the
    /// sub's braces is: of the writer, at the member these arguments are
    /// written for.
    ///
    /// # Panics
    ///
    /// If no argument is written `auto`, so none is a claim.
    pub(crate) fn claim_site(&self, path: &HandedPath) -> AutoSite {
        self.written_for
            .as_ref()
            .expect("arguments with one written `auto` keep the member written for")
            .path_site(path.through(), path.parameter())
    }

    /// Where the constructor `auto`s `argument`, one of these, writes are
    /// named, where it writes any.
    fn autos_at(&self, argument: &Argument) -> Option<AutosAt> {
        if argument.constructor_autos.is_empty() {
            return None;
        }
        let written_for = self
            .written_for
            .as_ref()
            .expect("arguments writing a constructor `auto` keep the member written for");
        Some(written_for.autos_at(&argument.parameter))
    }

    pub(crate) fn writer(&self) -> &DefinitionName {
        &self.writer
    }

    /// The arguments as written, in written order.
    pub(crate) fn arguments(&self) -> &[Argument] {
        &self.arguments
    }

    /// Each writer of `parameter`, outermost first: those handed down
    /// ([`WrittenArguments::handed_writings`]), then the declarer's own.
    fn writings(&self, parameter: &PathName) -> Vec<Writing<'_>> {
        let mut writings = self.handed_writings(&[], parameter);
        writings.extend(self.own_writings(parameter));
        writings
    }

    /// Each writer of `path` below the instance, outermost first: those
    /// handed down ([`WrittenArguments::handed_writings`]), then the
    /// declarer's own by path.
    fn writings_by(&self, path: &HandedPath) -> Vec<Writing<'_>> {
        let mut writings = self.handed_writings(path.through(), path.parameter());
        let own = own_by_path(&self.paths, path.through(), path.parameter());
        writings.extend(own.into_iter().map(Writing::Own));
        writings
    }

    /// Each writer handed down for `parameter` below the instance's subs
    /// `below`, its own where that is empty: the value from an opened
    /// instance above, then each line's arguments, in line order and then
    /// written order.
    fn handed_writings(&self, below: &[PathName], parameter: &PathName) -> Vec<Writing<'_>> {
        let value = self.values.for_target(below, parameter);
        let lines = self.handed.iter().enumerate().flat_map(|(line, handed)| {
            handed
                .arguments()
                .iter()
                .filter(|argument| argument.is_for(below, parameter))
                .map(move |argument| Writing::Line {
                    line,
                    argument: &argument.argument,
                    site: argument.site.as_ref(),
                    way: argument.way.as_ref(),
                })
        });
        value.map(Writing::Value).into_iter().chain(lines).collect()
    }

    /// The declarer's own arguments for `parameter`, in written order.
    fn own_writings(&self, parameter: &PathName) -> impl Iterator<Item = Writing<'_>> {
        own_by_name(&self.arguments, parameter)
            .into_iter()
            .map(Writing::Own)
    }

    /// What the declarer itself wrote for `parameter`, by the rule of
    /// [`WrittenArguments::for_parameter`] over its own arguments alone:
    /// what the verdict on the instance's arguments judges, which never
    /// judges a line or a value handed down to it.
    pub(crate) fn own_for_parameter(&self, parameter: &PathName) -> Option<WrittenArgument> {
        self.chosen(self.own_writings(parameter).collect())
    }

    /// What was written for `parameter`: its first writer, outermost first
    /// ([`WrittenArguments::writings`]; "the outermost line holds"), unless
    /// there are several and any is guarded, in one braces body or several;
    /// none where nothing names it. Of two unguarded arguments for one
    /// parameter the first holds (decision D19 of
    /// docs/prds/solve-on-the-core.md, specification 4.9); the second
    /// output warns at the second, where both are in one braces body. An
    /// argument written `auto` is an unknown, with no unit, and a guard with
    /// no unit makes its argument one with no unit, whatever it is.
    pub(crate) fn for_parameter(&self, parameter: &PathName) -> Option<WrittenArgument> {
        self.chosen(self.writings(parameter))
    }

    /// What was written for the parameter `path` ends at below the
    /// instance: among the writers of that path, those handed down, then
    /// the declarer's own by path, what [`WrittenArguments::for_parameter`]
    /// answers among those of a parameter of the instance itself; none where
    /// nothing is handed by `path`.
    pub(crate) fn for_handed(&self, path: &HandedPath) -> Option<WrittenArgument> {
        self.chosen(self.writings_by(path))
    }

    /// The placements what was written for `parameter`
    /// ([`WrittenArguments::for_parameter`]) is re-expressed by, outermost
    /// first; none for what is no shape, or is not given.
    pub(crate) fn placements_for_parameter(&self, parameter: &PathName) -> Vec<HandedPlacement> {
        self.placements_of(self.writings(parameter).first())
    }

    /// The placements what is handed by `path`
    /// ([`WrittenArguments::for_handed`]) is re-expressed by down to the
    /// instance given these, outermost first. The `at` of the sub it is
    /// handed on to is not among them.
    pub(crate) fn placements_for_handed(&self, path: &HandedPath) -> Vec<HandedPlacement> {
        self.placements_of(self.writings_by(path).first())
    }

    /// The placements what `writing`, the outermost writer of its target,
    /// writes is re-expressed by: the one [`WrittenArguments::chosen`]
    /// answers from.
    fn placements_of(&self, writing: Option<&Writing<'_>>) -> Vec<HandedPlacement> {
        let way = match writing {
            Some(Writing::Line { way, .. }) => way.cloned(),
            Some(Writing::Own(argument)) if may_be_a_shape(argument) => {
                Some(WayDown::from_braces_of(self.placed.as_ref()))
            }
            Some(Writing::Own(_) | Writing::Value(_)) | None => None,
        };
        way.map_or_else(Vec::new, |way| way.placements().to_vec())
    }

    /// What `written`, the writers of one target outermost first, give it
    /// ([`WrittenArguments::for_parameter`]).
    fn chosen(&self, written: Vec<Writing<'_>>) -> Option<WrittenArgument> {
        let guarded: Vec<bool> = written.iter().map(Writing::is_guarded).collect();
        if holding(&guarded)? == Holding::SeveralGuarded {
            return Some(WrittenArgument::SeveralGuarded);
        }
        let (handed_on, first) = match *written.first()? {
            Writing::Value(value) => return Some(WrittenArgument::HandedValue(value.clone())),
            Writing::Line {
                line,
                argument,
                site,
                way: _,
            } => (Some((line, site)), argument),
            Writing::Own(argument) => (None, argument),
        };
        let guard = first.guard;
        if guard.is_some_and(|guard| guard.unit.is_none()) {
            return Some(WrittenArgument::NoUnit { guard });
        }
        if let Some((line, site)) = handed_on {
            if first.unknown {
                let site = site
                    .expect("a line keeps the site of an argument written `auto`")
                    .clone();
                return Some(WrittenArgument::HandedUnknown { line, site, guard });
            }
            return Some(match first.unit {
                Some(unit) => WrittenArgument::Handed {
                    line,
                    writer: self.handed[line].writer().clone(),
                    unit,
                    guard,
                },
                None => WrittenArgument::NoUnit { guard },
            });
        }
        if first.unknown {
            return Some(WrittenArgument::Unknown { guard });
        }
        Some(match (first.unit, guard) {
            (Some(unit), None) => WrittenArgument::Unit {
                written_in: first.written,
                unit,
                autos_at: self.autos_at(first),
            },
            (Some(unit), Some(guard)) => WrittenArgument::Guarded { guard, unit },
            (None, guard) => WrittenArgument::NoUnit { guard },
        })
    }

    /// The guard of each argument the declarer wrote under one, by name or
    /// by path, in written order: each a cell of the sub's instance at
    /// `/braces/guard[k]`. A handed line's guards are cells of the instance
    /// its braces are written on.
    pub(crate) fn guards(&self) -> impl Iterator<Item = Guard> + '_ {
        let paths = self.paths.iter().map(|path| &path.argument);
        self.arguments
            .iter()
            .chain(paths)
            .filter_map(|argument| argument.guard)
    }

    /// The arguments the declarer wrote in the sub's braces by path, in
    /// written order.
    pub(crate) fn paths(&self) -> &[PathArgument] {
        &self.paths
    }

    /// Each path handed into the instance given these that continues below
    /// it, once: those its declarer wrote by path in its braces, in written
    /// order, then those of the values handed down to it and each a handed
    /// line holds with a sub still to pass through, outermost first. The instance's problem lists each as
    /// an input (leaf ψ₄ #12087), as [`WrittenArguments::parameters`] lists
    /// the parameters given.
    pub(crate) fn handed_paths(&self) -> Vec<HandedPath> {
        let own = self
            .paths
            .iter()
            .map(|path| (path.through.as_slice(), &path.argument.parameter));
        let handed = self
            .handed
            .iter()
            .flat_map(HandedLine::arguments)
            .map(|argument| (argument.below.as_slice(), &argument.argument.parameter));
        let by_path = |(through, parameter): (&[PathName], &PathName)| {
            HandedPath::new(through.to_vec(), parameter.clone()).ok()
        };
        let mut paths: Vec<HandedPath> = Vec::new();
        for path in own
            .filter_map(by_path)
            .chain(self.values.paths())
            .chain(handed.filter_map(by_path))
        {
            if !paths.contains(&path) {
                paths.push(path);
            }
        }
        paths
    }

    /// The paths the instance given these is handed, each with whether an
    /// argument written for it is under a guard, as a value handed down is
    /// not: those of [`WrittenArguments::handed_paths`]. The second output records what an
    /// instance's sources can affect by it
    /// (`MemberTable::affects_by_handed`), since it says which arguments the
    /// instance's definition writes are replaced.
    pub(crate) fn handed_in(&self) -> HandedIn {
        let handed = self
            .handed
            .iter()
            .flat_map(HandedLine::arguments)
            .filter_map(|handed| {
                let argument = &handed.argument;
                let path = HandedPath::new(handed.below.clone(), argument.parameter.clone());
                Some((path.ok()?, argument.guard.is_some()))
            });
        let values = self.values.paths().into_iter().map(|path| (path, false));
        HandedIn::of(values.chain(handed).chain(written_paths(&self.paths)))
    }

    /// Each parameter the declarer wrote an argument for by name, once, in
    /// written order.
    pub(crate) fn own_parameters(&self) -> Vec<PathName> {
        let mut parameters: Vec<PathName> = Vec::new();
        for argument in &self.arguments {
            if !parameters.contains(&argument.parameter) {
                parameters.push(argument.parameter.clone());
            }
        }
        parameters
    }

    /// Each parameter given an argument, once: those the declarer wrote by
    /// name, in written order, then those a value handed down and a handed
    /// line end at, outermost first.
    pub(crate) fn parameters(&self) -> Vec<PathName> {
        let mut parameters = self.own_parameters();
        let handed = self
            .handed
            .iter()
            .flat_map(HandedLine::arguments)
            .filter(|argument| argument.below.is_empty())
            .map(|argument| &argument.argument.parameter);
        for parameter in self.values.own_parameters().chain(handed) {
            if !parameters.contains(parameter) {
                parameters.push(parameter.clone());
            }
        }
        parameters
    }

    pub(crate) fn content(&self) -> Hash128 {
        content_of(self)
    }
}

impl Hash for WrittenArguments {
    fn hash<H: Hasher>(&self, state: &mut H) {
        self.writer.hash(state);
        self.written_for.hash(state);
        hash_arguments(&self.arguments, state);
        hash_path_arguments(&self.paths, state);
        self.handed.hash(state);
        self.values.hash(state);
        self.placed.hash(state);
    }
}

#[cfg(test)]
mod tests {
    use reify_core::{AutoAnchor, AutoSite, AutoSiteSegment, PathKey, PathName};
    use reify_eval_source::{Argument, DefinitionList};

    use super::{WrittenArgument, WrittenArguments, WrittenFor};
    use crate::given_arguments::GivenArguments;
    use crate::handed_placements::HandedPlacement;
    use crate::test_support::{
        arguments_changed, compiled, declared_with, handed_path, in_entry, length, member_of,
        opened_with, written_by,
    };

    /// Subs writing `len`: `auto` unguarded and guarded, then a length
    /// guarded and unguarded; then twice: two lengths, `auto` then a length,
    /// two guarded lengths, and one guarded length then one not.
    const SOURCE: &str = "structure def Beam { param len : Length = 1mm }\nstructure def Asm { \
                          param thick : Bool = true  sub a : Beam { len = auto }  sub b : Beam { \
                          len = auto where thick }  sub c : Beam { len = 2mm where thick }  sub \
                          d : Beam { len = 2mm }  sub e : Beam { len = 2mm   len = 3mm }  sub f \
                          : Beam { len = auto   len = 3mm }  sub g : Beam { len = 2mm where \
                          thick   len = 3mm where thick }  sub h : Beam { len = 2mm where thick \
                          len = 3mm } }\n";

    fn len() -> PathName {
        PathName::new("len").expect("an identifier")
    }

    fn written_for_len(sub: &str) -> Option<WrittenArgument> {
        let definitions = compiled(SOURCE);
        let arguments = member_of(&definitions, "Asm", sub).arguments.clone();
        let written_for = WrittenFor::member(PathName::new(sub).expect("an identifier"), None);
        WrittenArguments::new(in_entry("Asm"), written_for, arguments, Vec::new())
            .for_parameter(&len())
    }

    /// What `sub` writes for `len` once `change` is applied to it.
    fn changed_for_len(
        definitions: &DefinitionList,
        sub: &str,
        change: impl FnOnce(&mut Argument),
    ) -> Option<WrittenArgument> {
        arguments_changed(definitions, "Asm", sub, "len", change).for_parameter(&len())
    }

    #[test]
    fn an_argument_written_auto_is_an_unknown_that_keeps_its_guard() {
        assert_eq!(
            written_for_len("a"),
            Some(WrittenArgument::Unknown { guard: None })
        );
        let Some(WrittenArgument::Unknown { guard: Some(guard) }) = written_for_len("b") else {
            panic!("`len = auto where thick` is an unknown under its guard");
        };
        assert_eq!(guard.index, 0);
    }

    #[test]
    fn an_auto_argument_s_site_names_its_writer_s_sub_and_key() {
        let definitions = compiled(SOURCE);
        let written_for = |key: Option<&str>| {
            WrittenFor::member(
                PathName::new("a").expect("an identifier"),
                key.map(PathKey::new),
            )
        };
        let arguments = member_of(&definitions, "Asm", "a").arguments.clone();
        for key in [None, Some("k")] {
            let written =
                WrittenArguments::new(in_entry("Asm"), written_for(key), arguments.clone(), Vec::new());
            assert_eq!(
                written.unknown_site(&len()),
                AutoSite::new(
                    AutoAnchor::Member {
                        name: PathName::new("a").expect("an identifier"),
                        key: key.map(PathKey::new),
                    },
                    vec![AutoSiteSegment::Argument(len())],
                )
                .expect("one segment"),
                "{key:?}"
            );
        }
        assert_ne!(
            WrittenArguments::new(
                in_entry("Asm"),
                written_for(None),
                arguments.clone(),
                Vec::new()
            )
            .content(),
            WrittenArguments::new(
                in_entry("Asm"),
                written_for(Some("k")),
                arguments,
                Vec::new()
            )
            .content(),
            "the sub and key written for are part of the content"
        );
        let no_auto = member_of(&definitions, "Asm", "d").arguments.clone();
        let other_sub = WrittenFor::member(PathName::new("d").expect("an identifier"), None);
        assert_eq!(
            WrittenArguments::new(
                in_entry("Asm"),
                written_for(None),
                no_auto.clone(),
                Vec::new()
            )
            .content(),
            WrittenArguments::new(in_entry("Asm"), other_sub, no_auto, Vec::new()).content(),
            "with no `auto` written, the member written for is no part of the content"
        );
    }

    #[test]
    fn of_two_unguarded_arguments_the_first_holds() {
        let definitions = compiled(SOURCE);
        let arguments = &member_of(&definitions, "Asm", "e").arguments;
        let units: Vec<_> = arguments
            .iter()
            .map(|argument| argument.unit.expect("a length has a unit"))
            .collect();
        assert_eq!(units.len(), 2, "{arguments:#?}");
        assert_ne!(units[0], units[1]);
        let Some(WrittenArgument::Unit { unit, .. }) = written_for_len("e") else {
            panic!("`len = 2mm   len = 3mm` answers a unit");
        };
        assert_eq!(unit, units[0], "the first argument holds (D19, spec 4.9)");
        assert_eq!(
            written_for_len("f"),
            Some(WrittenArgument::Unknown { guard: None }),
            "`len = auto   len = 3mm`: the first, the unknown, holds"
        );
    }

    #[test]
    fn of_several_arguments_any_guarded_none_is_chosen() {
        assert_eq!(written_for_len("g"), Some(WrittenArgument::SeveralGuarded));
        assert_eq!(written_for_len("h"), Some(WrittenArgument::SeveralGuarded));
    }

    #[test]
    fn a_guarded_argument_with_no_unit_keeps_its_guard() {
        let definitions = compiled(SOURCE);
        let no_unit = changed_for_len(&definitions, "c", |argument| argument.unit = None);
        assert!(
            matches!(no_unit, Some(WrittenArgument::NoUnit { guard: Some(_) })),
            "{no_unit:?}"
        );
        let no_guard_unit = changed_for_len(&definitions, "c", |argument| {
            argument
                .guard
                .as_mut()
                .expect("`c`'s `len` is guarded")
                .unit = None;
        });
        assert!(
            matches!(
                no_guard_unit,
                Some(WrittenArgument::NoUnit { guard: Some(_) })
            ),
            "{no_guard_unit:?}"
        );
        assert_eq!(
            changed_for_len(&definitions, "d", |argument| argument.unit = None),
            Some(WrittenArgument::NoUnit { guard: None })
        );
    }

    /// Two claims by one writer, through `a` and `b` (leaf ψ₄ #12087).
    const CLAIMS: &str = "structure def Leaf { param t : Length = auto }\n\
                          structure def Mid { sub leaf : Leaf }\n\
                          structure def TopAB { sub a : Mid { leaf.t = auto }  sub b : Mid { \
                          leaf.t = auto } }\n";

    /// The arguments of the leaf of `TopAB`'s sub `sub`: written nothing by
    /// `Mid`, handed `TopAB`'s line.
    fn leaf_of(definitions: &DefinitionList, sub: &str) -> WrittenArguments {
        let (through, _) = written_by(definitions, "TopAB", sub);
        let leaf = PathName::new("leaf").expect("an identifier");
        let lines = through
            .handed_to(&leaf)
            .into_iter()
            .map(|(line, _)| line)
            .collect();
        WrittenArguments::new(
            in_entry("Mid"),
            WrittenFor::member(leaf, None),
            Vec::new(),
            Vec::new(),
        )
        .handed(lines)
    }

    #[test]
    fn a_handed_claim_names_its_line_and_its_writer_s_site() {
        let definitions = compiled(CLAIMS);
        let t = PathName::new("t").expect("an identifier");
        let site = |sub: &str| {
            AutoSite::new(
                AutoAnchor::Member {
                    name: PathName::new(sub).expect("an identifier"),
                    key: None,
                },
                ["leaf", "t"]
                    .into_iter()
                    .map(|hop| AutoSiteSegment::Argument(PathName::new(hop).expect("a name")))
                    .collect(),
            )
            .expect("argument segments are a whole site")
        };
        assert_eq!(
            leaf_of(&definitions, "a").for_parameter(&t),
            Some(WrittenArgument::HandedUnknown {
                line: 0,
                site: site("a"),
                guard: None,
            })
        );
        assert_ne!(
            leaf_of(&definitions, "a").content(),
            leaf_of(&definitions, "b").content(),
            "the claimer's site is part of the line's content"
        );
    }

    /// Subs given a shape and a length by name, written with `at` and with
    /// none; and by path, through `MidB`, which writes its leaf with `at`
    /// and gives it another shape by name.
    const PLACED: &str = "structure def LeafB { param b : Solid = box(1mm, 1mm, 1mm)  param w : \
                          Length = 1mm }\n\
                          structure def MidB { sub leaf : LeafB { b = box(3mm, 3mm, 3mm) } at \
                          transform3(orient_identity(), vec3(10mm, 0mm, 0mm)) }\n\
                          structure def OutB { sub mid : MidB at transform3(orient_identity(), \
                          vec3(10mm, 0mm, 0mm)) }\n\
                          structure def TopB { \
                          sub on : LeafB { b = box(5mm, 5mm, 5mm)  w = 2mm } at \
                          transform3(orient_identity(), vec3(10mm, 0mm, 0mm))  \
                          sub off : LeafB { b = box(5mm, 5mm, 5mm) }  \
                          sub m : MidB { leaf.b = box(5mm, 5mm, 5mm)  leaf.w = 2mm } at \
                          transform3(orient_identity(), vec3(10mm, 0mm, 0mm))  \
                          sub n : MidB { leaf.b = box(5mm, 5mm, 5mm) } }\n";

    fn name(text: &str) -> PathName {
        PathName::new(text).expect("an identifier")
    }

    fn at_writer(sub: &str) -> HandedPlacement {
        HandedPlacement::AtWriter(name(sub))
    }

    fn below_braces(sub: &str) -> HandedPlacement {
        HandedPlacement::BelowBraces {
            through: Vec::new(),
            sub: name(sub),
        }
    }

    #[test]
    fn a_shape_by_name_is_re_expressed_by_its_sub_s_placement() {
        let definitions = compiled(PLACED);
        let on = declared_with(&definitions, "TopB", None, "on");
        assert_eq!(on.placements_for_parameter(&name("b")), [at_writer("on")]);
        assert_eq!(on.placements_for_parameter(&name("w")), [], "a length");
        assert_eq!(on.placements_for_parameter(&name("x")), [], "not given");
        let off = declared_with(&definitions, "TopB", None, "off");
        assert_eq!(off.placements_for_parameter(&name("b")), []);
    }

    /// The value handed on is in the frame of the instance that hands it on,
    /// so the placement of the sub it goes to is not on its way yet; the
    /// parameter's is, though the leaf is given another shape by name too.
    #[test]
    fn a_shape_by_path_is_re_expressed_by_the_placements_on_its_way() {
        let definitions = compiled(PLACED);
        let given = |sub: &str| {
            let handed_on = declared_with(&definitions, "TopB", None, sub);
            let above = Some(GivenArguments::Written(&handed_on));
            let leaf = declared_with(&definitions, "MidB", above, "leaf");
            (
                handed_on.placements_for_handed(&handed_path("leaf.b")),
                leaf.placements_for_parameter(&name("b")),
            )
        };
        assert_eq!(
            given("m"),
            (
                vec![at_writer("m")],
                vec![at_writer("m"), below_braces("leaf")]
            )
        );
        assert_eq!(given("n"), (vec![], vec![below_braces("leaf")]));

        let m = declared_with(&definitions, "TopB", None, "m");
        assert_eq!(m.placements_for_handed(&handed_path("leaf.w")), []);
        let above = Some(GivenArguments::Written(&m));
        let leaf = declared_with(&definitions, "MidB", above, "leaf");
        assert_eq!(leaf.placements_for_parameter(&name("w")), []);
    }

    /// A value an opened instance hands down is carried in the frame of the
    /// leaf it is for already.
    #[test]
    fn a_value_from_an_opened_instance_is_re_expressed_by_no_placement() {
        let definitions = compiled(PLACED);
        let opened = opened_with(&[("mid.leaf.b", length(5.0))]);
        let above = Some(GivenArguments::Made(&opened));
        let mid = declared_with(&definitions, "OutB", above, "mid");
        assert_eq!(mid.placements_for_handed(&handed_path("leaf.b")), []);
        let above = Some(GivenArguments::Written(&mid));
        let leaf = declared_with(&definitions, "MidB", above, "leaf");
        assert_eq!(leaf.placements_for_parameter(&name("b")), []);
    }

    /// A placed sub's name is part of what it is given only where a shape
    /// may be, so placed subs given equal lengths share.
    #[test]
    fn a_placed_sub_s_name_is_in_the_content_of_what_it_is_given_only_with_a_shape() {
        let content = |sub: &str, given: &str| {
            let source = format!(
                "{PLACED}structure def TopL {{ sub {sub} : LeafB {{ {given} }} at \
                 transform3(orient_identity(), vec3(10mm, 0mm, 0mm)) }}\n"
            );
            declared_with(&compiled(&source), "TopL", None, sub).content()
        };
        assert_eq!(content("p", "w = 2mm"), content("q", "w = 2mm"));
        let shape = "b = box(5mm, 5mm, 5mm)";
        assert_ne!(content("p", shape), content("q", shape));
    }
}
