//! What this crate's unit tests share: a source compiled by the second
//! output, the sources the tests of more than one module compile, the
//! problem of a root, or of an instance as its declarer writes it, how a
//! member of an instance given what is asked is evaluated, and the
//! kind contract's rule for `steps`, that a result's steps are exactly
//! those `declares` gives a declaration for, each once.

use std::collections::BTreeSet;
use std::ops::Range;
use std::path::Path;

use reify_core::{DefinitionName, DimensionVector, InstancePath, PathName};
use reify_eval_core::{Kind, Step};
use reify_eval_source::{
    Argument, DefinitionList, HandedPath, Member, MemberKind, Unit, compile_entry,
};
use reify_ir::Value;

use crate::affect::ProblemRelation;
use crate::constraint_name::UnknownName;
use crate::given_arguments::GivenArguments;
use crate::made_arguments::{MadeArgument, MadeArguments, ValuesByPath};
use crate::member_evaluation::{Evaluation, Scope, declared_members};
use crate::member_kinds::MemberKinds;
use crate::problem::Problem;
use crate::problem_node::problem_of;
use crate::step_map;
use crate::table_site::TableSite;
use crate::written_arguments::{WrittenArguments, WrittenFor};
use crate::written_braces::WrittenBraces;
use crate::{Host, HostAnswer, Settings};

/// A definition with an unknown of its own, `t`, and subs that write
/// `auto` for `len` in either form, a value for `len`, and a value for `t`.
pub(crate) const UNKNOWNS: &str = "structure def Beam { param len : Length = 1mm  param t : Length \
                                   = auto }\nstructure def Asm { sub a : Beam { len = auto }  sub \
                                   b = Beam(len: auto)  sub c : Beam { len = 4mm }  sub d : Beam \
                                   { t = 3mm } }\n";

/// The definition list of `source`, compiled as an entry file.
pub(crate) fn compiled(source: &str) -> DefinitionList {
    compile_entry(Path::new("/nonexistent/unit-test.ri"), source)
        .unwrap_or_else(|refusal| panic!("the second output lowers {source:?}: {refusal:?}"))
        .definitions
}

/// The definition list of `entry`, compiled as the entry file `main.ri` of a
/// fresh directory that holds each `(file name, source)` of `imported` beside
/// it.
pub(crate) fn compiled_with_imports(entry: &str, imported: &[(&str, &str)]) -> DefinitionList {
    let dir = tempfile::tempdir().expect("a temporary directory");
    for (file, source) in imported {
        std::fs::write(dir.path().join(file), source)
            .unwrap_or_else(|e| panic!("{file} written: {e}"));
    }
    let main = dir.path().join("main.ri");
    std::fs::write(&main, entry).expect("main.ri written");
    compile_entry(&main, entry)
        .unwrap_or_else(|refusal| panic!("the second output lowers {entry:?}: {refusal:?}"))
        .definitions
}

/// The definition `name` of the entry module.
pub(crate) fn in_entry(name: &str) -> DefinitionName {
    DefinitionName::new(None, PathName::new(name).expect("an identifier"))
}

/// The core step of the member `name`.
pub(crate) fn member_step(name: &str) -> Step {
    step_map::member(&PathName::new(name).expect("an identifier"))
}

/// The member `member` of the entry definition `definition`.
pub(crate) fn member_of<'d>(
    definitions: &'d DefinitionList,
    definition: &str,
    member: &str,
) -> &'d Member {
    definitions
        .get(&in_entry(definition))
        .unwrap_or_else(|| panic!("the source defines {definition}"))
        .members
        .iter()
        .find(|written| written.name.as_ref().map(PathName::as_str) == Some(member))
        .unwrap_or_else(|| panic!("{definition} declares {member}"))
}

/// The sub `sub`, as what arguments are written for.
pub(crate) fn written_for(sub: &str) -> WrittenFor {
    WrittenFor::member(PathName::new(sub).expect("an identifier"), None)
}

/// What the sub `sub` of the entry definition `definition` writes for its
/// instance, as the instance is given it: its arguments, and its braces
/// where it is written with them.
pub(crate) fn written_by(
    definitions: &DefinitionList,
    definition: &str,
    sub: &str,
) -> (WrittenArguments, Option<WrittenBraces>) {
    let member = member_of(definitions, definition, sub);
    let writer = in_entry(definition);
    let braces = member.braces.clone().map(|table| WrittenBraces {
        writer: writer.clone(),
        table,
    });
    (
        WrittenArguments::new(
            writer,
            written_for(sub),
            member.arguments.clone(),
            member.path_arguments.clone(),
        ),
        braces,
    )
}

/// How the member `member` of the entry definition `definition` is
/// evaluated in an instance given `given`, none for a root.
pub(crate) fn evaluated(
    definitions: &DefinitionList,
    definition: &str,
    given: Option<GivenArguments<'_>>,
    member: &str,
) -> Evaluation {
    let at = in_entry(definition);
    let table = &definitions
        .get(&at)
        .unwrap_or_else(|| panic!("the source defines {definition}"))
        .members;
    let scope = Scope {
        site: TableSite::Definition(&at),
        arguments: given,
    };
    declared_members(table, &MemberKinds::built(), &scope)
        .iter()
        .find(|declared| declared.name().as_str() == member)
        .unwrap_or_else(|| panic!("{definition} declares {member}"))
        .evaluated_by()
        .clone()
}

/// The arguments the sub `sub` of an instance of `definition` given
/// `given`, none for a root, is declared with: what `definition` writes for
/// it, and what is handed down to it.
pub(crate) fn declared_with(
    definitions: &DefinitionList,
    definition: &str,
    given: Option<GivenArguments<'_>>,
    sub: &str,
) -> WrittenArguments {
    let Evaluation::Kind { subs, .. } = evaluated(definitions, definition, given, sub) else {
        panic!("`{sub}` is a sub");
    };
    let [sub] = subs.as_slice() else {
        panic!("`{sub}` is declared once: {subs:#?}");
    };
    sub.arguments.clone()
}

/// The path of the names of `text`, which `.` joins, the parameter's last.
pub(crate) fn handed_path(text: &str) -> HandedPath {
    let mut names: Vec<PathName> = text
        .split('.')
        .map(|name| PathName::new(name).expect("an identifier"))
        .collect();
    let parameter = names.pop().expect("a text has a name");
    HandedPath::new(names, parameter).expect("a handed path passes through a sub")
}

/// Each `(path, value)` of `given`, as an instance opened from a structure
/// value is given it.
pub(crate) fn values_by_path(given: &[(&str, Value)]) -> ValuesByPath {
    ValuesByPath::of(given.iter().map(|(text, value)| {
        let path = handed_path(text);
        let argument = MadeArgument {
            parameter: path.parameter().clone(),
            value: value.clone(),
            undefined: None,
        };
        (path, argument)
    }))
}

/// The arguments of an instance opened from a structure value that carries
/// each `(path, value)` of `given` and no field.
pub(crate) fn opened_with(given: &[(&str, Value)]) -> MadeArguments {
    MadeArguments::new(Vec::new()).with_by_path(values_by_path(given))
}

/// A length of `millimetres`.
pub(crate) fn length(millimetres: f64) -> Value {
    Value::Scalar {
        si_value: millimetres / 1000.0,
        dimension: DimensionVector::LENGTH,
    }
}

/// The problem of an instance of the entry definition `definition` of
/// `definitions`, given `given` and the braces `braces`, with every member
/// kind built.
pub(crate) fn problem_in(
    definitions: &DefinitionList,
    definition: &str,
    given: Option<GivenArguments<'_>>,
    braces: Option<&WrittenBraces>,
) -> Problem {
    let table = &definitions
        .get(&in_entry(definition))
        .unwrap_or_else(|| panic!("{definition} is defined"))
        .members;
    problem_of(
        &in_entry(definition),
        table,
        given,
        braces,
        &MemberKinds::built(),
    )
    .unwrap_or_else(|failure| panic!("{definition} lists its problem: {failure:?}"))
}

/// The problem of the instance of `definition` the sub `sub` of
/// `declarer` declares, with what `declarer` writes for it.
pub(crate) fn written_problem(
    definitions: &DefinitionList,
    definition: &str,
    declarer: &str,
    sub: &str,
) -> Problem {
    let (arguments, braces) = written_by(definitions, declarer, sub);
    problem_in(
        definitions,
        definition,
        Some(GivenArguments::Written(&arguments)),
        braces.as_ref(),
    )
}

/// The problem of a root of `definition`, written in `source`.
pub(crate) fn root_problem(source: &str, definition: &str) -> Problem {
    problem_in(&compiled(source), definition, None, None)
}

/// The relation the host answers with the problem at `path`, the root
/// `root` of `source` loaded with no solve kind.
pub(crate) fn relation_in(source: &str, root: &str, path: &str) -> ProblemRelation {
    let definitions = compiled(source);
    let mut host = Host::debugging();
    let loaded = host.load(
        &definitions,
        &MemberKinds::built(),
        &[in_entry(root)],
        &Settings::default(),
    );
    let at: InstancePath = path
        .parse()
        .unwrap_or_else(|error| panic!("{path} is a path: {error}"));
    match host.answer(&loaded, &at) {
        Ok(HostAnswer::Problem(answer)) => answer.relation,
        other => panic!("the host answers a problem at {path}: {other:?}"),
    }
}

/// An `Asm` of M whole-number unknowns `n0`, `n1` and on, joined in a
/// chain, in the shapes whose problem's relation is wide: everything the
/// chain reaches lists all M. A root, but for [`Wide::Given`] and
/// [`Wide::Tied`].
#[derive(Debug, Clone, Copy)]
pub(crate) enum Wide {
    /// The chain alone.
    Chain,
    /// A sub for each unknown, given it.
    Subs,
    /// One sub, given the sum of them all.
    OneSub,
    /// Each constraint of the chain written under a guard no unknown can
    /// affect.
    Guarded,
    /// A second chain, `g0`, `g1` and on, each of its constraints written
    /// under a guard its first unknown decides: two groups.
    AnotherGroupGuarded,
    /// A constraint for each unknown that reads them all.
    Dense,
    /// That, and one sub that is there only where a guard they all decide
    /// holds: every unknown reaches it whole.
    DenseGuardedSub,
    /// An objective that adds the sum of them all M times over, each time
    /// scaled. A constant factor is distributed over a sum, so its terms are
    /// M squared, each of one unknown, and it reads them all directly.
    DenseTerms,
    /// A constraint for each unknown that reads them all, in a sub of a root
    /// `Top` that is given M parameters `a0`, `a1` and on: each read by a
    /// constraint of its own and by M terms of an objective no unknown can
    /// affect. So the instance is given M inputs, none of which the chain's
    /// group is given.
    Given,
    /// A constraint for each unknown that reads them all, in a sub of a root
    /// `Top` that is given M parameters `a0`, `a1` and on. Nothing in `Asm`
    /// reads a parameter: a constraint of the braces `Top` writes ties each to
    /// the chain's first unknown, so that every one is given to its group.
    Tied,
}

impl Wide {
    pub(crate) const ALL: [Wide; 10] = [
        Wide::Chain,
        Wide::Subs,
        Wide::OneSub,
        Wide::Guarded,
        Wide::AnotherGroupGuarded,
        Wide::Dense,
        Wide::DenseGuardedSub,
        Wide::DenseTerms,
        Wide::Given,
        Wide::Tied,
    ];

    /// The problem of `Asm` in the shape with `m` unknowns in its chain.
    pub(crate) fn problem(self, m: usize) -> Problem {
        let definitions = compiled(&self.source(m));
        match self {
            Wide::Given | Wide::Tied => written_problem(&definitions, "Asm", "Top", "c"),
            _ => problem_in(&definitions, "Asm", None, None),
        }
    }

    /// The source of the shape with `m` unknowns in its chain.
    fn source(self, m: usize) -> String {
        let each = |line: &dyn Fn(usize) -> String| (0..m).map(line).collect::<String>();
        let chain = |unknown: &str, guard: &str| -> String {
            let unknowns = each(&|i| format!("  let {unknown}{i} : Int = auto\n"));
            let links: String = (1..m)
                .map(|i| format!("  constraint {unknown}{} < {unknown}{i}{guard}\n", i - 1))
                .collect();
            unknowns + &links
        };
        let sum = |name: &str| joined(0..m, &|i| format!("{name}{i}"));
        let terms = |read: &str| joined(1..m + 1, &|k| format!("{read} * {k}"));
        let dense = || {
            format!("  let s = {}\n", sum("n"))
                + &each(&|i| format!("  constraint n{i} < s + 1000\n"))
        };
        let members = match self {
            Wide::Chain => chain("n", ""),
            Wide::Subs => chain("n", "") + &each(&|i| format!("  sub p{i} = Part(w: n{i})\n")),
            Wide::OneSub => chain("n", "") + &format!("  sub p = Part(w: {})\n", sum("n")),
            Wide::Guarded => format!("  param on : Bool = true\n{}", chain("n", " where on")),
            Wide::AnotherGroupGuarded => chain("n", "") + &chain("g", " where g0 < 5"),
            Wide::Dense => chain("n", "") + &dense(),
            Wide::DenseGuardedSub => {
                chain("n", "") + &dense() + "  sub p = Part(w: 1) where s > 0\n"
            }
            Wide::DenseTerms => {
                chain("n", "") + &format!("  let s = {}\n  minimize {}\n", sum("n"), terms("s"))
            }
            Wide::Given => {
                each(&|i| format!("  param a{i} : Int = 0\n"))
                    + &chain("n", "")
                    + &dense()
                    + &each(&|i| format!("  constraint a{i} > 0 - 5\n"))
                    + &format!("  let t = {}\n  minimize {}\n", sum("a"), terms("t"))
            }
            Wide::Tied => {
                each(&|i| format!("  param a{i} : Int = 0\n"))
                    + &chain("n", "").replace("  let n", "  pub let n")
                    + &dense()
            }
        };
        let holder = match self {
            Wide::Tied => format!(
                "structure def Top {{ sub c : Asm {{\n{}}} }}\n",
                each(&|i| format!("  a{i} = 1\n  constraint n0 > a{i}\n"))
            ),
            Wide::Given => {
                let given: Vec<String> = (0..m).map(|i| format!("a{i}: 1")).collect();
                format!(
                    "structure def Top {{ sub c = Asm({}) }}\n",
                    given.join(", ")
                )
            }
            _ => String::new(),
        };
        format!(
            "structure def Part {{ param w : Int = 1  constraint w > 0 - 5 }}\n\
             structure def Asm {{\n{members}}}\n{holder}"
        )
    }
}

/// `each` of `range`, summed.
fn joined(range: Range<usize>, each: &dyn Fn(usize) -> String) -> String {
    range.map(each).collect::<Vec<_>>().join(" + ")
}

/// The group of the chain of a [`Wide`] problem, whose relation is
/// `relation`: the one that holds `n0`.
pub(crate) fn wide_group(relation: &ProblemRelation) -> Vec<UnknownName> {
    let first = UnknownName::below_owner(vec![member_step("n0")]);
    relation
        .group_of(&first)
        .unwrap_or_else(|| panic!("the relation lists the group of `n0`: {relation:#?}"))
        .unknowns
        .clone()
}

/// The arguments the sub `sub` of the entry definition `definition` writes,
/// with `change` applied to the one for `parameter`: a field no source
/// writes, since a test cannot build a `UnitId`.
pub(crate) fn arguments_changed(
    definitions: &DefinitionList,
    definition: &str,
    sub: &str,
    parameter: &str,
    change: impl FnOnce(&mut Argument),
) -> WrittenArguments {
    let mut arguments = member_of(definitions, definition, sub).arguments.clone();
    let argument = arguments
        .iter_mut()
        .find(|argument| argument.parameter.as_str() == parameter)
        .unwrap_or_else(|| panic!("{definition}.{sub} writes {parameter}"));
    change(argument);
    WrittenArguments::new(
        in_entry(definition),
        written_for(sub),
        arguments,
        Vec::new(),
    )
}

/// The unit of the member `member` of the entry definition `definition`.
pub(crate) fn member_unit<'d>(
    definitions: &'d DefinitionList,
    definition: &str,
    member: &str,
) -> &'d Unit {
    let unit = member_of(definitions, definition, member)
        .unit
        .unwrap_or_else(|| panic!("{definition}.{member} has a unit"));
    unit_of(definitions, definition, unit)
}

/// The unit of the argument for `parameter` written on the sub `sub` of
/// the entry definition `definition`.
pub(crate) fn argument_unit<'d>(
    definitions: &'d DefinitionList,
    definition: &str,
    sub: &str,
    parameter: &str,
) -> &'d Unit {
    let unit = member_of(definitions, definition, sub)
        .arguments
        .iter()
        .find(|argument| argument.parameter.as_str() == parameter)
        .and_then(|argument| argument.unit)
        .unwrap_or_else(|| panic!("{definition}.{sub} writes {parameter} with a unit"));
    unit_of(definitions, definition, unit)
}

/// The unit of the first forall block of the entry definition `definition`.
pub(crate) fn forall_unit<'d>(definitions: &'d DefinitionList, definition: &str) -> &'d Unit {
    let unit = definitions
        .get(&in_entry(definition))
        .unwrap_or_else(|| panic!("the source defines {definition}"))
        .members
        .iter()
        .find(|member| member.kind == MemberKind::ForallConstraint)
        .and_then(|block| block.unit)
        .unwrap_or_else(|| panic!("{definition} writes a forall block with a unit"));
    unit_of(definitions, definition, unit)
}

fn unit_of<'d>(
    definitions: &'d DefinitionList,
    definition: &str,
    unit: reify_eval_source::UnitId,
) -> &'d Unit {
    definitions
        .get(&in_entry(definition))
        .expect("the definition was found above")
        .units
        .get(unit)
}

/// The steps of `out`, each asserted to have a declaration and to occur
/// once.
pub(crate) fn declared_steps<K: Kind>(out: &K::Out) -> Vec<Step> {
    let steps: Vec<Step> = K::steps(out).collect();
    for step in &steps {
        assert!(
            K::declares(out, step).is_some(),
            "{step:?} is a step with no declaration"
        );
    }
    let distinct: BTreeSet<&Step> = steps.iter().collect();
    assert_eq!(distinct.len(), steps.len(), "a step repeats: {steps:?}");
    steps
}
