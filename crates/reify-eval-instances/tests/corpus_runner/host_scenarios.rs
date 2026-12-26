//! The host's scenarios (docs/prds/instances-on-the-core.md section 10):
//! `Host` driven directly over sources the second output compiles.

use reify_core::{DiagnosticCode, PathName, Type};
use reify_eval_instances::affect::{Affectors, Place, PlaceRelation};
use reify_eval_instances::{
    AnswerFailure, Class, GroupCounts, Host, HostAnswer, InstanceFailure, Loaded, MemberKinds,
    OutsideReadsAnswer, ProblemAnswer, ProblemRelation, Settings, Totals, VerdictAnswer,
};
use reify_eval_source::{DeclaredType, DefinitionList, Member, MemberKind, MemberTable};

use crate::debug_mode::assert_quiet;
use crate::expected_value;
use crate::scenario_builders::{compiled, compiled_with_errors, failed, in_entry, path};
use crate::value_match::value_mismatch;

/// The definition list of `source`, a source a scenario compiles broken
/// on purpose, which gives exactly the errors of `codes`.
fn compiled_with(source: &str, codes: &[DiagnosticCode]) -> DefinitionList {
    let (definitions, errors) = compiled_with_errors(source);
    let given: Vec<Option<DiagnosticCode>> = errors.iter().map(|error| error.code).collect();
    let expected: Vec<Option<DiagnosticCode>> = codes.iter().copied().map(Some).collect();
    assert_eq!(given, expected, "the errors {source:?} gives: {errors:?}");
    definitions
}

/// Scenario H2: only a declared root is evaluated. A definition in the list
/// that is not a root has no instance, and nothing below it is declared.
#[test]
fn scenario_h2() {
    let definitions = compiled(
        "structure def A { param t : Length = 1mm }\nstructure def B { param u : Length = 2mm }\n",
    );
    let mut host = Host::debugging();
    let loaded = host.load(
        &definitions,
        &MemberKinds::built(),
        &[in_entry("A")],
        &Settings::default(),
    );

    assert_eq!(host.answer(&loaded, &path("B")), Ok(HostAnswer::Absent));
    assert_eq!(host.answer(&loaded, &path("B.u")), Ok(HostAnswer::Absent));
    assert_eq!(host.answer(&loaded, &path("A")), Ok(HostAnswer::Present));
    assert_quiet(&mut host);
}

/// Scenario H3: naming a root is an edit. A definition another uses is not
/// a default root; naming it a root anyway makes a new snapshot of the same
/// definitions, and the old one is unchanged.
#[test]
fn scenario_h3() {
    let definitions = compiled(
        "structure def Bolt { param d : Length = 6mm }\n\
         structure def Bracket { sub b : Bolt { d = 8mm } }\n",
    );
    let defaults = reify_eval_source::default_roots(&definitions);
    assert_eq!(defaults, [in_entry("Bracket")]);

    let mut host = Host::debugging();
    let by_default = host.load(
        &definitions,
        &MemberKinds::built(),
        &defaults,
        &Settings::default(),
    );
    assert_eq!(ask(&mut host, &by_default, "Bolt"), HostAnswer::Absent);
    assert_eq!(ask(&mut host, &by_default, "Bolt.d"), HostAnswer::Absent);
    let bracket_bolt = ask(&mut host, &by_default, "Bracket.b.d");
    assert_value("Bracket.b.d", &bracket_bolt, "8 mm");

    let named = host.load(
        &definitions,
        &MemberKinds::built(),
        &[in_entry("Bracket"), in_entry("Bolt")],
        &Settings::default(),
    );
    assert_eq!(ask(&mut host, &named, "Bolt"), HostAnswer::Present);
    assert_value("Bolt.d", &ask(&mut host, &named, "Bolt.d"), "6 mm");
    let bracket_bolt = ask(&mut host, &named, "Bracket.b.d");
    assert_value("Bracket.b.d", &bracket_bolt, "8 mm");
    assert_eq!(
        ask(&mut host, &by_default, "Bolt.d"),
        HostAnswer::Absent,
        "the first snapshot is unchanged"
    );
    assert_quiet(&mut host);
}

/// The answer at `at` in `loaded`.
fn ask(host: &mut Host, loaded: &Loaded, at: &str) -> HostAnswer {
    host.answer(loaded, &path(at))
        .unwrap_or_else(|error| panic!("`{at}` can be asked: {error}"))
}

const PLATE: &str = "structure def C { param x : Length = 1mm }\n\
                     structure def Plate { param t : Length = 2mm  sub c : C }\n";

const BLOCK: &str = "structure def Block { param w : Length = 10mm  let body = box(w, w, w)  \
                     sub p : Plate  constraint w > 5mm }\n";

/// The answer of a member no kind evaluates.
fn no_kind_supplied(member: MemberKind, under_guard: bool) -> HostAnswer {
    HostAnswer::Failed(AnswerFailure::Instance(InstanceFailure::NoKindSupplied {
        member,
        under_guard,
    }))
}

/// Scenario C6, second half: a member whose kind no row of the table of
/// member kinds evaluates answers no-kind-supplied, and the instance's
/// other members are still declared, a sub's sub included, which reads its
/// table through the definition table the root declares. The table is an
/// input, so emptying it changes what a sub answers.
#[test]
fn scenario_c6_no_kind_supplied() {
    let definitions = compiled(&format!("{PLATE}{BLOCK}"));
    let roots = [in_entry("Block")];
    // The geometry member row is emptied in this test's own setup
    // (geometry-on-the-core 5.1, D26): `body` stands for a member no kind
    // evaluates.
    let kinds = MemberKinds::built().without_row(MemberKind::GeometryMember);
    let mut host = Host::debugging();
    let loaded = host.load(&definitions, &kinds, &roots, &Settings::default());
    let mut answer = |at: &str| {
        host.answer(&loaded, &path(at))
            .unwrap_or_else(|error| panic!("`{at}` can be asked: {error}"))
    };

    assert_eq!(
        answer("Block.body"),
        no_kind_supplied(MemberKind::GeometryMember, false)
    );
    assert_eq!(answer("Block.p"), HostAnswer::Present);
    assert_ne!(answer("Block.w"), HostAnswer::Absent);
    assert_ne!(answer("Block.p.t"), HostAnswer::Absent);
    assert_eq!(answer("Block.p.c"), HostAnswer::Present);
    assert_ne!(answer("Block.p.c.x"), HostAnswer::Absent);
    assert_eq!(answer("Block.nothing"), HostAnswer::Absent);

    let emptied = host.load(
        &definitions,
        &MemberKinds::empty(),
        &roots,
        &Settings::default(),
    );
    assert_eq!(
        host.answer(&emptied, &path("Block.p")),
        Ok(no_kind_supplied(MemberKind::Sub, false))
    );
    let refilled = host.load(&definitions, &kinds, &roots, &Settings::default());
    assert_eq!(
        host.answer(&refilled, &path("Block.p")),
        Ok(HostAnswer::Present)
    );
    assert_quiet(&mut host);
}

/// A sub whose definition did not resolve is in the table with no
/// definition, and no instance can be made of it, so it answers
/// no-kind-supplied: it is not dropped as absent (C6).
#[test]
fn a_sub_of_no_definition_answers_no_kind_supplied() {
    let definitions = compiled_with(
        "structure def Block { sub p : Nope }\n",
        &[DiagnosticCode::UnknownSubStructure],
    );
    let mut host = Host::debugging();
    let loaded = host.load(
        &definitions,
        &MemberKinds::built(),
        &[in_entry("Block")],
        &Settings::default(),
    );

    assert_eq!(
        host.answer(&loaded, &path("Block.p")),
        Ok(no_kind_supplied(MemberKind::Sub, false))
    );
    assert_quiet(&mut host);
}

/// The answers at `paths` of `source` loaded with a root at `root`, asked
/// in order on a fresh host.
fn answers(
    source: &str,
    root: &str,
    member_kinds: &MemberKinds,
    paths: &[&str],
) -> Vec<HostAnswer> {
    let definitions = compiled(source);
    let mut host = Host::debugging();
    let loaded = host.load(
        &definitions,
        member_kinds,
        &[in_entry(root)],
        &Settings::default(),
    );
    let answers = paths
        .iter()
        .map(|at| {
            host.answer(&loaded, &path(at))
                .unwrap_or_else(|error| panic!("`{at}` can be asked: {error}"))
        })
        .collect();
    assert_quiet(&mut host);
    answers
}

/// Asserts `answer` is a value meeting `expected`, in the catalogue's
/// notation.
fn assert_value(at: &str, answer: &HostAnswer, expected: &str) {
    let expected = expected_value::parse(expected).expect("a test expectation parses");
    match answer {
        HostAnswer::Value(value) => {
            if let Some(mismatch) = value_mismatch(&expected, value) {
                panic!("`{at}`: {mismatch}");
            }
        }
        other => panic!("`{at}` answers a value, not {other:?}"),
    }
}

/// A cell evaluates its own unit over the cells of its instance.
#[test]
fn cells_evaluate_over_their_own_instance() {
    let paths = ["A.t", "A.u", "A.w"];
    let answered = answers(
        "structure def A { param t : Length = 2mm  let u = t * 3  let w = u + t }\n",
        "A",
        &MemberKinds::built(),
        &paths,
    );
    for ((at, answer), expected) in paths.iter().zip(&answered).zip(["2 mm", "6 mm", "8 mm"]) {
        assert_value(at, answer, expected);
    }
}

/// The first answer at a cell path runs bodies, and the host counts them.
#[test]
fn a_first_answer_counts_body_runs() {
    let definitions = compiled("structure def A { param t : Length = 2mm  let u = t * 3 }\n");
    let mut host = Host::debugging();
    assert_eq!(host.body_runs().total(), 0);
    let loaded = host.load(
        &definitions,
        &MemberKinds::built(),
        &[in_entry("A")],
        &Settings::default(),
    );
    let before = host.body_runs();

    let answer = host.answer(&loaded, &path("A.u"));

    assert!(
        matches!(answer, Ok(HostAnswer::Value(_))),
        "`A.u` answers a value, not {answer:?}"
    );
    let runs = host.body_runs().since(&before);
    assert!(
        runs.total() > 0,
        "answering `A.u` first counts body runs: {runs:?}"
    );
    assert_quiet(&mut host);
}

/// A ring of `let`s fails `cycle` at every node on it, and a reader of the
/// ring is blocked, whichever is asked first.
#[test]
fn a_ring_of_lets_is_a_cycle_and_its_readers_blocked() {
    const RING: &str = "structure def R { let a = b * 2.0  let b = a * 2.0  let c = a + 1.0 }\n";
    let in_order = answers(RING, "R", &MemberKinds::built(), &["R.a", "R.b", "R.c"]);
    let reversed = answers(RING, "R", &MemberKinds::built(), &["R.c", "R.b", "R.a"]);
    let expected = [
        failed(AnswerFailure::Cycle),
        failed(AnswerFailure::Cycle),
        failed(AnswerFailure::Blocked),
    ];
    assert_eq!(in_order, expected);
    assert_eq!(reversed, expected.into_iter().rev().collect::<Vec<_>>());
}

/// Scenario G1: a member of a kind nobody supplied is loud. The geometry
/// member answers no-kind-supplied, its reader is blocked, and the
/// instance's other members are answered.
#[test]
fn scenario_g1() {
    const SOURCE: &str = "structure def Block { param w : Length = 10mm  \
                          let body = box(w, w, w)  let vol = volume(body)  let half = w / 2 }\n";
    let definitions = compiled(SOURCE);
    let block = definitions
        .get(&in_entry("Block"))
        .expect("SOURCE defines Block");
    let kind_of = |name: &str| {
        block
            .members
            .iter()
            .find(|member| member.name.as_ref().map(PathName::as_str) == Some(name))
            .map(|member| member.kind)
    };
    assert_eq!(kind_of("body"), Some(MemberKind::GeometryMember));
    assert_eq!(
        kind_of("vol"),
        Some(MemberKind::Cell),
        "`vol` reads the geometry as a cell"
    );

    // The geometry member row is emptied in this test's own setup
    // (geometry-on-the-core 5.1, D26), so G1 is the instance plan's G1
    // unchanged.
    let answered = answers(
        SOURCE,
        "Block",
        &MemberKinds::built().without_row(MemberKind::GeometryMember),
        &["Block.body", "Block.vol", "Block.w", "Block.half", "Block"],
    );
    assert_eq!(
        answered[0],
        no_kind_supplied(MemberKind::GeometryMember, false)
    );
    assert_eq!(answered[1], failed(AnswerFailure::Blocked));
    assert_value("Block.w", &answered[2], "10 mm");
    assert_value("Block.half", &answered[3], "5 mm");
    assert_eq!(answered[4], HostAnswer::Present);
}

/// A root's parameter with no default has no value given: undefined (a
/// signal PRD 12.2 defers to η, built here at the host).
#[test]
fn a_root_parameter_with_no_default_is_undefined() {
    let answered = answers(
        "structure def Bolt { param d : Length }\n",
        "Bolt",
        &MemberKinds::built(),
        &["Bolt.d"],
    );
    assert_eq!(answered, [HostAnswer::Value(reify_ir::Value::Undef)]);
}

/// A cell whose unit makes an instance answers the made instance's value
/// (built by #10651; this once pinned the cell no-kind-supplied, naming
/// making an instance). The made instance is below the cell at
/// `/made[chain]`, its parameter given no argument evaluating its own
/// default, and it tells a solve its problem as any instance does (this
/// once pinned that refused, until μ₁, #10655, lifted it): its one place
/// where a gap can start is its parameter `t`, which nothing affects (γ₂,
/// #11837).
#[test]
fn a_cell_making_an_instance_answers_the_made_value() {
    let answered = answers(
        "structure def Plate { param t : Length = 1mm }\n\
         structure def A { let c = Plate() }\n",
        "A",
        &MemberKinds::built(),
        &[
            "A.c",
            "A.c/made[0].t",
            "A.c/made[0]/arguments",
            "A.c/made[0]/problem",
        ],
    );
    assert!(
        matches!(
            answered[0],
            HostAnswer::Value(reify_ir::Value::StructureInstance(_))
        ),
        "`A.c` answers a structure value, not {:?}",
        answered[0]
    );
    assert_value("A.c/made[0].t", &answered[1], "1 mm");
    assert_eq!(answered[2], HostAnswer::Verdict(VerdictAnswer::Satisfied));
    assert_eq!(
        answered[3],
        HostAnswer::Problem(ProblemAnswer {
            unknowns: Vec::new(),
            constraints: Vec::new(),
            objectives: Vec::new(),
            outside: OutsideReadsAnswer {
                arguments: Vec::new(),
                writer: Vec::new(),
            },
            children: Vec::new(),
            relation: ProblemRelation {
                places: vec![PlaceRelation {
                    place: Place::Member(PathName::new("t").expect("an identifier")),
                    affected_by: Affectors::default(),
                }],
                ..ProblemRelation::default()
            },
        })
    );
}

/// With no row for cells, a cell answers no-kind-supplied.
#[test]
fn with_no_cell_row_a_cell_is_not_supplied() {
    let answered = answers(
        "structure def A { param t : Length = 2mm }\n",
        "A",
        &MemberKinds::empty(),
        &["A.t"],
    );
    assert_eq!(answered, [no_kind_supplied(MemberKind::Cell, false)]);
}

const PLATE_ASM: &str = "structure def Plate { param t : Length = 3mm }\n\
                         structure def Pair { param a : Length = 1mm  param b : Length = 3mm }\n\
                         structure def Asm { param t : Length = 10mm  \
                         sub p = Plate(t: t / 2)  sub q : Plate  \
                         sub r : Plate { t = self.t / 4 }  sub s : Pair { a = b * 2 } }\n";

/// A call-form argument is the caller's expression, read at the caller;
/// a parameter given no argument takes its default in its own instance.
#[test]
fn a_call_form_argument_is_read_at_its_caller() {
    let answered = answers(
        PLATE_ASM,
        "Asm",
        &MemberKinds::built(),
        &["Asm.p.t", "Asm.q.t"],
    );
    assert_value("Asm.p.t", &answered[0], "5 mm");
    assert_value("Asm.q.t", &answered[1], "3 mm");
}

/// In braces, `self` is the writer and a bare name the instance's own
/// member.
#[test]
fn in_braces_self_is_the_writer_and_a_bare_name_the_instances_own() {
    let answered = answers(
        PLATE_ASM,
        "Asm",
        &MemberKinds::built(),
        &["Asm.r.t", "Asm.s.a"],
    );
    assert_value("Asm.r.t", &answered[0], "2.5 mm");
    assert_value("Asm.s.a", &answered[1], "6 mm");
}

/// What an entry of a keyed collection writes in its braces is declared
/// below that entry's element, as a single sub's braces are below the sub:
/// two entries writing a `let` of one name and a constraint each have
/// their own, at `/braces.name` and `/braces/constraint[0]` of their own
/// element. In them a bare name reads the element and `self` the writer,
/// an assignment under a guard is read under the element's own braces
/// guard, and the collection's summary counts the entries' braces
/// constraints.
#[test]
fn a_keyed_entrys_braces_are_declared_below_its_element() {
    let answered = answers(
        "structure def Vent { param w : Length = 2mm }\n\
         structure def Asm { param t : Length = 10mm  param wide : Bool = false\n\
         sub ducts : Keyed<Vent> {\n\
         \"a\" => { w = 4mm  let reach = w + self.t  constraint reach > 20mm }\n\
         \"b\" => { w = 30mm where wide  let reach = w * 2  constraint reach > 1mm }\n\
         } }\n",
        "Asm",
        &MemberKinds::built(),
        &[
            "Asm.ducts[\"a\"].w",
            "Asm.ducts[\"a\"]/braces.reach",
            "Asm.ducts[\"a\"]/braces/constraint[0]",
            "Asm.ducts[\"b\"].w",
            "Asm.ducts[\"b\"]/braces/guard[0]",
            "Asm.ducts[\"b\"]/braces.reach",
            "Asm.ducts[\"b\"]/braces/constraint[0]",
            "Asm.ducts[\"a\"]/braces/guard[0]",
            "Asm.ducts/braces.reach",
            "Asm/summary",
        ],
    );
    let verdict = HostAnswer::Verdict;
    assert_value("Asm.ducts[\"a\"].w", &answered[0], "4 mm");
    assert_value("Asm.ducts[\"a\"]/braces.reach", &answered[1], "14 mm");
    assert_eq!(answered[2], verdict(VerdictAnswer::Violated));
    assert_value("Asm.ducts[\"b\"].w", &answered[3], "2 mm");
    assert_value("Asm.ducts[\"b\"]/braces/guard[0]", &answered[4], "false");
    assert_value("Asm.ducts[\"b\"]/braces.reach", &answered[5], "4 mm");
    assert_eq!(answered[6], verdict(VerdictAnswer::Satisfied));
    assert_eq!(
        answered[7..9],
        [HostAnswer::Absent, HostAnswer::Absent],
        "an entry with no guard declares no guard cell, and a collection no braces member"
    );
    let HostAnswer::Summary(summary) = &answered[9] else {
        panic!("`Asm/summary` answers a summary, not {:?}", answered[9]);
    };
    assert_eq!(
        summary.totals(),
        Totals {
            violated: 1,
            undetermined: 0,
            failed: 0
        }
    );
}

/// A sub's braces declare no collection's count: a constraint on a count
/// written there is a constraint, so the sub's own count constraint still
/// gives the count once. A `forall` written there is a block over the
/// collection its path names, keeping its `k` among the braces' constraints.
#[test]
fn a_count_written_in_braces_is_a_constraint_and_a_forall_there_is_a_block() {
    let answered = answers(
        "structure def Vent { param w : Length = 2mm }\n\
         structure def Rack { sub vents : List<Vent>  constraint vents.count == 2 }\n\
         structure def Asm { sub r : Rack {\n\
         forall v in vents: constraint v.w > 1mm\n\
         constraint vents.count == 2\n\
         } }\n",
        "Asm",
        &MemberKinds::built(),
        &[
            "Asm.r/braces/constraint[0]",
            "Asm.r/braces/constraint[1]",
            "Asm.r/count[vents]",
            "Asm.r.vents[1].w",
            "Asm.r/braces/constraint[0][0]",
        ],
    );
    assert_eq!(answered[0], HostAnswer::Present);
    assert_eq!(answered[1], HostAnswer::Verdict(VerdictAnswer::Satisfied));
    assert_value("Asm.r/count[vents]", &answered[2], "2");
    assert_value("Asm.r.vents[1].w", &answered[3], "2 mm");
    assert_eq!(
        answered[4],
        HostAnswer::Verdict(VerdictAnswer::Satisfied),
        "`Rack`'s `vents[0].w` is 2 mm, more than 1 mm"
    );
}

/// The braces' table of the sub `sub` of the definition `definition`.
fn braces_table<'d>(
    definitions: &'d DefinitionList,
    definition: &str,
    sub: &str,
) -> &'d MemberTable {
    definitions
        .get(&in_entry(definition))
        .unwrap_or_else(|| panic!("the source defines `{definition}`"))
        .members
        .iter()
        .find(|member| member.name.as_ref().map(PathName::as_str) == Some(sub))
        .and_then(|member| member.braces.as_ref())
        .unwrap_or_else(|| panic!("`{definition}` writes braces on `{sub}`"))
}

/// Each member of `table`, those its branches hold included, in table order,
/// each before those it holds.
fn every_member(table: &MemberTable) -> Vec<&Member> {
    table
        .iter()
        .flat_map(|member| {
            std::iter::once(member).chain(member.branches.iter().flat_map(every_member))
        })
        .collect()
}

/// Each member named `name` written in the braces of the sub `sub` of the
/// definition `definition`, those in their `where` blocks included, in
/// source order.
fn braces_members_named<'d>(
    definitions: &'d DefinitionList,
    definition: &str,
    sub: &str,
    name: &str,
) -> Vec<&'d Member> {
    let named: Vec<&Member> = every_member(braces_table(definitions, definition, sub))
        .into_iter()
        .filter(|member| member.name.as_ref().map(PathName::as_str) == Some(name))
        .collect();
    assert!(!named.is_empty(), "the braces of `{sub}` write `{name}`");
    named
}

/// The type the second output declares for the `let` `name` written in the
/// braces of the sub `sub` of the definition `definition`.
fn braces_let_type(
    definitions: &DefinitionList,
    definition: &str,
    sub: &str,
    name: &str,
) -> DeclaredType {
    braces_members_named(definitions, definition, sub, name)[0]
        .declared_type
        .clone()
}

/// The source of `Asm`, whose sub `p : Plate` is written with the braces
/// `braces`, after the members `before`.
fn braces_source(before: &str, braces: &str) -> String {
    format!(
        "enum Kind {{ A, B }}\n\
         structure def Plate {{ param t : Length = 3mm }}\n\
         structure def Asm {{ {before} sub p : Plate {{ {braces} }} }}\n"
    )
}

/// Each braces `let` is declared with its own type, as each compiles: of
/// two `let`s of one name, the earlier is not given the later's type. Two
/// written with no guard are in one context, which is a compile error (rule
/// E, esc-10648-3); each is still declared with its own type.
#[test]
fn each_braces_let_is_declared_with_its_own_type() {
    let declared = |definitions: &DefinitionList, name: &str| -> Vec<DeclaredType> {
        braces_members_named(definitions, "Asm", "p", name)
            .into_iter()
            .map(|member| member.declared_type.clone())
            .collect()
    };
    let twice = compiled_with(
        &braces_source(
            "",
            "let a : Length = 1mm  let a : Bool = true  constraint a",
        ),
        &[DiagnosticCode::OneNameDeclaredTwiceInOneContext],
    );
    assert_eq!(
        declared(&twice, "a"),
        [
            DeclaredType::Value(Type::length()),
            DeclaredType::Value(Type::Bool)
        ]
    );
    let in_branches = compiled(&braces_source(
        "",
        "where t > 1mm { let x = 1mm } else { let x = true }",
    ));
    assert_eq!(
        declared(&in_branches, "x"),
        [
            DeclaredType::Value(Type::length()),
            DeclaredType::Value(Type::Bool)
        ]
    );
}

/// Braces this output builds no unit for, here a sub's whose definition
/// does not resolve, compile no guard's unit; one block of them is still one
/// written guard, so two declarations of one name in it are in one context,
/// a compile error (rule E, esc-10648-3), and two in its branches are not.
#[test]
fn one_name_twice_in_one_block_of_braces_with_no_units_is_rejected() {
    let braces = |written: &str| {
        format!(
            "structure def Asm {{\n    param g : Bool = true\n    sub p : Missing {{ {written} }}\n}}\n"
        )
    };
    compiled_with(
        &braces("where g { let k : Length = 1mm  let k : Length = 2mm }"),
        &[
            DiagnosticCode::UnknownSubStructure,
            DiagnosticCode::OneNameDeclaredTwiceInOneContext,
        ],
    );
    compiled_with(
        &braces("where g { let k : Length = 1mm } else { let k : Length = 2mm }"),
        &[DiagnosticCode::UnknownSubStructure],
    );
}

/// A port's body is a namespace of rule E's check of its own. It writes no
/// block, and none of its guards has a unit, so two declarations of one
/// name in it with no guard are one context, a compile error (esc-10648-3),
/// while two under guards are not compared: the port answers that name
/// no-kind-supplied under a guard. A name of its body is not the
/// definition's.
#[test]
fn a_ports_body_rejects_one_name_declared_twice_with_no_guard() {
    let vent = |body: &str| {
        format!(
            "trait Flow {{}}\nstructure def Vent {{\n    param g : Bool = true\n    \
             let k : Length = 3mm\n    port inlet : in Flow {{ {body} }}\n}}\n"
        )
    };
    compiled_with(
        &vent("let k : Length = 1mm  let k : Length = 2mm"),
        &[DiagnosticCode::OneNameDeclaredTwiceInOneContext],
    );
    compiled(&vent("let k : Length = 1mm"));
    compiled(&vent(
        "let k : Length = 1mm where g  let k : Length = 2mm where g",
    ));
}

/// What a member the braces reject holds is rejected with it: reported
/// once, by the member, and given no unit.
#[test]
fn what_a_rejected_braces_member_holds_is_rejected_with_it() {
    compiled_with(
        &braces_source(
            "param kind : Kind = Kind.A",
            "match kind { A => sub x : Plate, B => sub y : Plate }",
        ),
        &[DiagnosticCode::MemberFormForbiddenInBraces],
    );
    let definitions = compiled_with(
        &braces_source(
            "",
            "where Plate(t: auto).t > 1mm { let x = 2mm  constraint x > 1mm }",
        ),
        &[DiagnosticCode::AutoInSubBraces],
    );
    let held: Vec<&Member> = every_member(braces_table(&definitions, "Asm", "p"))
        .into_iter()
        .skip(1)
        .collect();
    assert_eq!(
        held.len(),
        2,
        "the `where` block holds `x` and a constraint"
    );
    for member in held {
        assert_eq!(member.unit, None, "{member:?} has no unit");
    }
}

/// A `param` written in braces is rejected, and is no `let` of the braces:
/// a read of it from outside them is of a member the sub does not have.
#[test]
fn a_param_rejected_in_braces_is_no_braces_let() {
    compiled_with(
        "structure def Plate { param t : Length = 3mm }\n\
         structure def Asm { sub p : Plate { param w : Length = 1mm }  constraint p.w > 0mm }\n",
        &[
            DiagnosticCode::SpecializationForbiddenDecl,
            DiagnosticCode::StructureMemberNotFound,
        ],
    );
}

/// An `auto` in a `forall` written in braces has no single owner, as in any
/// other member the braces hold.
#[test]
fn an_auto_in_a_forall_in_braces_is_rejected() {
    compiled_with(
        &braces_source(
            "param xs : List<Length> = [1mm, 2mm]",
            "forall v in xs: constraint Plate(t: auto).t > v",
        ),
        &[DiagnosticCode::AutoInSubBraces],
    );
}

/// A braces `where` block whose guard reads a `let` it guards is a compile
/// error, as one written in a definition is.
#[test]
fn a_braces_guard_reading_a_let_it_guards_is_rejected() {
    compiled_with(
        &braces_source("", "where b > 1mm { let b = 2mm }"),
        &[DiagnosticCode::GuardReadsGuardedMember],
    );
}

/// An untyped braces `let` reading a later one is typed by what it reads:
/// the braces' own `b`, whether or not the writer has a member `b` too.
#[test]
fn an_untyped_braces_let_reading_a_later_one_is_typed_by_what_it_reads() {
    const WITH_WRITER_B: &str = "structure def Plate { param t : Length = 3mm }\n\
         structure def Asm { param b : Bool = true  \
         sub p : Plate { let a = b * 2  let b = 3mm  constraint a > 5mm } }\n";
    const WITHOUT_WRITER_B: &str = "structure def Plate { param t : Length = 3mm }\n\
         structure def Asm { sub p : Plate { let a = b * 2  let b = 3mm  constraint a > 5mm } }\n";
    for source in [WITH_WRITER_B, WITHOUT_WRITER_B] {
        let definitions = compiled(source);
        assert_eq!(
            braces_let_type(&definitions, "Asm", "p", "a"),
            DeclaredType::Value(Type::length()),
            "the type of `a` in {source:?}"
        );
        let answered = answers(
            source,
            "Asm",
            &MemberKinds::built(),
            &["Asm.p/braces.a", "Asm.p/braces/constraint[0]"],
        );
        assert_value("Asm.p/braces.a", &answered[0], "6 mm");
        assert_eq!(
            answered[1],
            HostAnswer::Verdict(VerdictAnswer::Satisfied),
            "`Asm.p/braces/constraint[0]` of {source:?}"
        );
    }
}

/// Untyped braces `let`s reading each other have no type to give: each on
/// the ring is a compile error. A typed `let` breaks the compile-time ring,
/// which is then a run-time cycle, as `t = t / 2` is.
#[test]
fn untyped_braces_lets_reading_each_other_are_a_compile_error() {
    let in_braces = |braces: &str| {
        format!(
            "structure def Plate {{ param t : Length = 3mm }}\n\
             structure def Asm {{ sub p : Plate {{ {braces} }} }}\n"
        )
    };
    let has_no_unit = |definitions: &DefinitionList, name: &str| {
        let member = braces_members_named(definitions, "Asm", "p", name)[0];
        assert_eq!(member.unit, None, "`{name}`, on a ring, has no unit");
    };
    let ring = compiled_with(
        &in_braces("let a = b  let b = a * 1"),
        &[
            DiagnosticCode::UnresolvedType,
            DiagnosticCode::UnresolvedType,
        ],
    );
    has_no_unit(&ring, "a");
    has_no_unit(&ring, "b");
    let reading_itself = compiled_with(
        &in_braces("let a = a * 2"),
        &[DiagnosticCode::UnresolvedType],
    );
    has_no_unit(&reading_itself, "a");
    compiled(&in_braces("let a : Length = b  let b = a * 1"));
}

/// A parameter read through a braces `let` holding a structure value is a
/// field read of that value, as a read through a definition's `let` is.
#[test]
fn a_parameter_read_through_a_braces_let_is_a_field_read_as_through_a_definitions_let() {
    let through_definition_let = answers(
        "structure def Plate { param t : Length = 3mm }\n\
         structure def Asm { param v : Plate = Plate(t: 3mm)  let c = v  \
         constraint c.t > 1mm }\n",
        "Asm",
        &MemberKinds::built(),
        &["Asm/constraint[0]"],
    );
    let through_braces_let = answers(
        "structure def Plate { param t : Length = 3mm }\n\
         structure def Asm { param v : Plate = Plate(t: 3mm)  \
         sub p : Plate { let c = v  constraint c.t > 1mm } }\n",
        "Asm",
        &MemberKinds::built(),
        &["Asm.p/braces/constraint[0]"],
    );
    assert_eq!(
        through_definition_let,
        [HostAnswer::Verdict(VerdictAnswer::Satisfied)]
    );
    assert_eq!(through_braces_let, through_definition_let);
}

/// A quantifier's binder reads a `let` of each element through that
/// element's own value, so `exists` over the list answers as the unrolled
/// reads of each element do, in both orders of request. Were every element
/// given the first element's answer, `via_binder` would be false (the
/// task's NOTE of 2026-11-30, claim B8).
#[test]
fn a_read_through_a_binder_opens_each_element_its_own() {
    let source = "structure def Plate { param t : Length  pub let area = t * 40mm }\n\
         structure def Asm { let ps = [Plate(t: 1mm), Plate(t: 2mm), Plate(t: 3mm)]  \
         let via_binder = exists p in ps: p.area == 80mm^2  \
         let unrolled = ps[0].area == 80mm^2 or ps[1].area == 80mm^2 \
         or ps[2].area == 80mm^2 }\n";
    let truth = HostAnswer::Value(reify_ir::Value::Bool(true));
    for order in [
        ["Asm.via_binder", "Asm.unrolled"],
        ["Asm.unrolled", "Asm.via_binder"],
    ] {
        let answered = answers(source, "Asm", &MemberKinds::built(), &order);
        for (at, answer) in order.iter().zip(&answered) {
            assert_eq!(answer, &truth, "`{at}`, asked in the order {order:?}");
        }
    }
}

/// An argument read at a sub of a sub is read at its own writer.
#[test]
fn an_argument_below_a_sub_is_read_at_its_writer() {
    let answered = answers(
        "structure def Kid { param w : Length = 1mm }\n\
         structure def Mid { param x : Length = 7mm  sub k = Kid(w: x) }\n\
         structure def Parent { sub m = Mid() }\n",
        "Parent",
        &MemberKinds::built(),
        &["Parent.m.k.w"],
    );
    assert_value("Parent.m.k.w", &answered[0], "7 mm");
}

/// A guarded braces assignment is read under its guard, a cell of the sub's
/// instance at `/braces/guard[k]` read by the braces' rule: `big` is no
/// member of `Plate`, so it is the writer's. A true guard gives the
/// argument, a false one the parameter's default, and an undefined one an
/// undefined parameter, which leaves the verdict on arguments undetermined
/// of the guard's class (D13 item 3; `u` is a root's parameter with no
/// value). The corpus entry
/// `braces-let-constraint-and-guarded-assignment-compiled` pins a false
/// guard alone; this pins all three.
#[test]
fn a_guarded_argument_is_read_under_its_guard() {
    let answered = answers(
        "structure def Plate { param t : Length = 3mm }\n\
         structure def G { param big : Bool = true  param small : Bool = false  param u : Bool\n\
             sub r : Plate { t = 6mm where big }\n\
             sub s : Plate { t = 6mm where small }\n\
             sub v : Plate { t = 6mm where u } }\n",
        "G",
        &MemberKinds::built(),
        &[
            "G.r/braces/guard[0]",
            "G.r.t",
            "G.s.t",
            "G.v.t",
            "G.r/arguments",
            "G.s/arguments",
            "G.v/arguments",
        ],
    );
    assert_eq!(
        answered[0],
        HostAnswer::Value(reify_ir::Value::Bool(true)),
        "the guard cell"
    );
    assert_value("G.r.t", &answered[1], "6 mm");
    assert_value("G.s.t", &answered[2], "3 mm");
    assert_eq!(
        answered[3],
        HostAnswer::Value(reify_ir::Value::Undef),
        "`G.v.t`"
    );
    let verdict = |answer| HostAnswer::Verdict(answer);
    assert_eq!(
        answered[4..],
        [
            verdict(VerdictAnswer::Satisfied),
            verdict(VerdictAnswer::Satisfied),
            verdict(VerdictAnswer::Undetermined(Class::Partial)),
        ]
    );
}

/// The verdict on arguments for a parameter that is absent, its guard in
/// the child false: an argument under a false guard of its own is not
/// given, so it is satisfied (`fan_rpm = 1200 where big` where there is no
/// fan); one under an undefined guard may or may not be given, so it is
/// undetermined of the guard's class; and one under no guard is violated
/// (D10(a)).
#[test]
fn an_argument_for_an_absent_parameter_is_judged_by_its_own_guard() {
    let answered = answers(
        "structure def Fan { param on : Bool = false  param rpm : Real = 900.0 where on }\n\
         structure def Case { param big : Bool = false  param u : Bool\n\
             sub skipped : Fan { rpm = 1200.0 where big }\n\
             sub unsure : Fan { rpm = 1200.0 where u }\n\
             sub given : Fan { rpm = 1200.0 } }\n",
        "Case",
        &MemberKinds::built(),
        &[
            "Case.skipped.rpm",
            "Case.unsure.rpm",
            "Case.given.rpm",
            "Case.skipped/arguments",
            "Case.unsure/arguments",
            "Case.given/arguments",
        ],
    );
    assert_eq!(
        answered[..3],
        [HostAnswer::Absent, HostAnswer::Absent, HostAnswer::Absent]
    );
    let verdict = |answer| HostAnswer::Verdict(answer);
    assert_eq!(
        answered[3..],
        [
            verdict(VerdictAnswer::Satisfied),
            verdict(VerdictAnswer::Undetermined(Class::Partial)),
            verdict(VerdictAnswer::Violated),
        ]
    );
}

/// An argument reading a ring of `let`s is blocked; the sub it is written
/// on is present all the same.
#[test]
fn an_argument_reading_a_ring_is_blocked_and_its_sub_present() {
    let answered = answers(
        "structure def Kid { param w : Real = 1.0 }\n\
         structure def Mid { let a = b * 2.0  let b = a * 2.0  sub k = Kid(w: a) }\n",
        "Mid",
        &MemberKinds::built(),
        &["Mid.k.w", "Mid.k"],
    );
    assert_eq!(answered[0], failed(AnswerFailure::Blocked));
    assert_eq!(answered[1], HostAnswer::Present);
}

/// Scenario H4: why a verdict is undetermined. Each case is the class of
/// the one root cause behind the constraint's undefined read. These are
/// η's three cases and θ₁'s two (#10647): a read of an absent member, and
/// a member whose guard is undefined. κ₂ (#10651) adds the case through a
/// made instance to this same test.
#[test]
fn scenario_h4() {
    let undetermined = |class| HostAnswer::Verdict(VerdictAnswer::Undetermined(class));

    let no_value_given = answers(
        "structure def Bolt { param d : Length  constraint d >= 3mm }\n",
        "Bolt",
        &MemberKinds::built(),
        &["Bolt/constraint[0]"],
    );
    assert_eq!(
        no_value_given,
        [undetermined(Class::Partial)],
        "a root's parameter with no value"
    );

    let literal_undef = answers(
        "structure def Plate { param t : Length = 1mm  constraint t > 0mm }\n\
         structure def Asm { sub p : Plate { t = undef } }\n",
        "Asm",
        &MemberKinds::built(),
        &["Asm.p/constraint[0]", "Asm.p/arguments"],
    );
    assert_eq!(
        literal_undef,
        [
            undetermined(Class::Partial),
            HostAnswer::Verdict(VerdictAnswer::Satisfied)
        ],
        "an argument that is the literal `undef`, which the verdict on arguments does not count"
    );

    let division_by_zero = answers(
        "structure def Q { param z : Real = 0.0  let r = 1mm / z  constraint r > 0mm }\n",
        "Q",
        &MemberKinds::built(),
        &["Q/constraint[0]"],
    );
    assert_eq!(
        division_by_zero,
        [undetermined(Class::Other)],
        "a division by zero"
    );

    let absent_member = answers(
        "structure def Fan { param d : Length = 40mm }\n\
         structure def Case { param needs_fan : Bool = false  sub fan : Fan where needs_fan  \
         constraint self.fan.d > 30mm }\n",
        "Case",
        &MemberKinds::built(),
        &["Case/constraint[0]", "Case.fan"],
    );
    assert_eq!(
        absent_member,
        [undetermined(Class::Other), HostAnswer::Absent],
        "a read of an absent member"
    );

    let undefined_guard = answers(
        "structure def Fan { param d : Length = 40mm }\n\
         structure def Case { param cooled : Bool  sub fan : Fan where cooled }\n",
        "Case",
        &MemberKinds::built(),
        &["Case.fan"],
    );
    assert_eq!(
        undefined_guard,
        [failed(AnswerFailure::PresenceUndetermined(Class::Partial))],
        "a member whose guard is a root's parameter with no value"
    );

    // The first again through a made instance (κ₂, #10651): `u` is a root's
    // parameter with no value, made into `Plate`'s `t` inline (`c`) and
    // through a function (`d`, D10(d): the parameter keeps its argument's
    // class; `g`, through a function passing it through a `let`, whose local
    // keeps its binding's origin); and `lit()` makes `Plate(t: undef)` in its body (`e`), whose
    // literal `undef` the verdict on arguments does not count, as inline.
    // A parameter bound to the literal is reify-expr's to pin (its making
    // tests, `mk(undef)` built by hand): the compile refuses `mk(undef)`,
    // and a call `mk()` of a parameter defaulted to `undef` never enters
    // `mk`, its filled-in literal typed `Error`, which no overload takes.
    let through_made_instance = answers(
        "structure def Plate { param t : Length  constraint t >= 3mm }
         fn mk(t : Length) -> Plate { Plate(t: t) }
         fn mk_let(t : Length) -> Plate { let a = t * 2; Plate(t: a) }
         fn lit() -> Plate { Plate(t: undef) }
         structure def Top { param u : Length  let c = Plate(t: u)  let d = mk(u)  let e = lit()  let g = mk_let(u) }
",
        "Top",
        &MemberKinds::built(),
        &[
            "Top.c/made[0]/constraint[0]",
            "Top.c/made[0]/arguments",
            "Top.d/made[0,0]/constraint[0]",
            "Top.d/made[0,0]/arguments",
            "Top.e/made[0,0]/arguments",
            "Top.e/made[0,0]/constraint[0]",
            "Top.g/made[0,0]/constraint[0]",
            "Top.g/made[0,0]/arguments",
        ],
    );
    assert_eq!(
        through_made_instance,
        [
            undetermined(Class::Partial),
            undetermined(Class::Partial),
            undetermined(Class::Partial),
            undetermined(Class::Partial),
            HostAnswer::Verdict(VerdictAnswer::Satisfied),
            undetermined(Class::Partial),
            undetermined(Class::Partial),
            undetermined(Class::Partial),
        ],
        "a root's parameter with no value, made into an instance's argument inline or \
         through a function; and the literal `undef` through a function"
    );
}

/// Reproduces defect `explore:20261201T132751:1`: a definition declared twice
/// was loaded as a mix of its two declarations.
#[test]
fn a_definition_declared_twice_loads_its_first_declaration_only() {
    let definitions = compiled_with(
        "structure def A { param t : Length = 1mm }\nstructure def A { param w : Length = 2mm }\n",
        &[DiagnosticCode::DuplicateDefinition],
    );
    let mut host = Host::debugging();
    let loaded = host.load(
        &definitions,
        &MemberKinds::built(),
        &[in_entry("A")],
        &Settings::default(),
    );
    assert_value("A.t", &ask(&mut host, &loaded, "A.t"), "1 mm");
    assert_quiet(&mut host);
}

/// Reproduces defect `explore:20261201T132751:2`: a constraint whose
/// expression is not a `Bool` panicked in its verdict, and the host
/// answered `Pending`.
#[test]
fn a_constraint_not_typed_bool_answers_a_failure_never_a_panic() {
    let definitions = compiled_with(
        "structure def A { param w : Length = 1mm  constraint w }\n",
        &[DiagnosticCode::ConstraintExpressionNotBool],
    );
    let mut host = Host::debugging();
    let loaded = host.load(
        &definitions,
        &MemberKinds::built(),
        &[in_entry("A")],
        &Settings::default(),
    );
    let answer = ask(&mut host, &loaded, "A/constraint[0]");
    assert!(
        matches!(answer, HostAnswer::Failed(AnswerFailure::Instance(_))),
        "a constraint with no unit answers a failure, not {answer:?}"
    );
    assert_quiet(&mut host);
}

/// A purpose's declaration rejections (PRD 5.7, D13 items 22 and 23), each
/// reported exactly once. The corpus matches a code by containment, so it
/// cannot tell one report from several.
mod purpose_declarations {
    use super::*;

    const ROBUST: &str = "purpose robust(subject : Structure) { constraint subject.t >= 3mm }\n";

    #[test]
    fn an_objective_in_a_purpose_is_reported_once() {
        compiled_with(
            "purpose lean(subject : Structure) { minimize subject.t }\n",
            &[DiagnosticCode::ObjectiveInPurpose],
        );
    }

    #[test]
    fn an_auto_in_a_purposes_where_block_is_reported_once() {
        compiled_with(
            "purpose snug(subject : Structure) {\n\
             \x20   where subject.t > 1mm {\n\
             \x20       let gap : Length = auto\n\
             \x20       constraint gap > 0mm\n\
             \x20   }\n\
             }\n",
            &[DiagnosticCode::AutoInPurpose],
        );
    }

    #[test]
    fn a_parameter_of_kind_constraint_is_reported_once() {
        compiled_with(
            "purpose tight(c : Constraint) { constraint true }\n",
            &[DiagnosticCode::PurposeParameterKindRefused],
        );
    }

    #[test]
    fn a_parameter_of_kind_field_is_reported_once() {
        compiled_with(
            "purpose smooth(f : Field) { constraint true }\n",
            &[DiagnosticCode::PurposeParameterKindRefused],
        );
    }

    /// One report per line, a line nested in a `where` block included, and
    /// never also UnknownPurpose: a misplaced line is not resolved.
    #[test]
    fn a_purpose_line_in_a_purpose_body_is_reported_once_per_line() {
        compiled_with(
            &format!(
                "{ROBUST}purpose strict(subject : Structure) {{\n\
                 \x20   purpose robust(subject)\n\
                 \x20   where subject.t > 1mm {{ purpose nowhere(subject) }}\n\
                 }}\n"
            ),
            &[
                DiagnosticCode::PurposeApplicationMisplaced,
                DiagnosticCode::PurposeApplicationMisplaced,
            ],
        );
    }

    /// Reported once, at the trait, and not again in each conformer's
    /// inherited members.
    #[test]
    fn a_purpose_line_in_a_trait_is_reported_once() {
        compiled_with(
            &format!(
                "{ROBUST}trait Sturdy {{\n\
                 \x20   param t : Length\n\
                 \x20   purpose robust(self)\n\
                 }}\n\
                 structure def A : Sturdy {{ param t : Length = 3mm }}\n\
                 structure def B : Sturdy {{ param t : Length = 4mm }}\n"
            ),
            &[DiagnosticCode::PurposeApplicationMisplaced],
        );
    }
}

mod purpose_applications {
    use super::*;

    /// A subject declared of one definition, bound to an instance of
    /// another, is reported once.
    #[test]
    fn a_subject_of_the_wrong_definition_is_reported_once() {
        compiled_with(
            "structure def Bracket { param t : Length = 5mm }\n\
             structure def Plate { param t : Length = 3mm }\n\
             purpose flat(subject : Plate) { constraint subject.t < 4mm }\n\
             structure def Asm {\n\
             \x20   sub b : Bracket\n\
             \x20   purpose flat(self.b)\n\
             }\n",
            &[DiagnosticCode::ArgTypeMismatch],
        );
    }
}

/// A read of a private `let` through a subject typed `Structure` or a trait
/// is known only where the purpose is applied, so it is reported there (PRD
/// 12.5): once per application, labelled at the application line, with a
/// second label at the purpose's expression that reads it.
mod private_let_at_application {
    use super::*;

    const PLATE: &str = "structure def Plate {\n\
                         \x20   param t : Length = 3mm\n\
                         \x20   let area = t * 40mm\n\
                         }\n";
    const READ: &str = "subject.area > 100mm * 1mm";

    /// The source text each label of `error` spans.
    fn labelled<'s>(source: &'s str, error: &reify_core::Diagnostic) -> Vec<&'s str> {
        error
            .labels
            .iter()
            .map(|label| &source[label.span.start as usize..label.span.end as usize])
            .collect()
    }

    fn private_reads(source: &str) -> Vec<reify_core::Diagnostic> {
        let (_, errors) = compiled_with_errors(source);
        let codes: Vec<_> = errors.iter().map(|error| error.code).collect();
        assert!(
            codes
                .iter()
                .all(|code| *code == Some(DiagnosticCode::PrivateLetReadFromAnotherDefinition)),
            "only private reads are reported for {source:?}: {errors:?}"
        );
        errors
    }

    #[test]
    fn through_a_structure_subject_it_is_reported_once_at_the_application() {
        let source = format!(
            "{PLATE}purpose big_enough(subject : Structure) {{ constraint {READ} }}\n\
             structure def Asm {{\n\
             \x20   sub p : Plate\n\
             \x20   purpose big_enough(self.p)\n\
             }}\n"
        );
        let errors = private_reads(&source);
        let [error] = errors.as_slice() else {
            panic!("one report: {errors:?}");
        };
        assert_eq!(
            labelled(&source, error),
            ["purpose big_enough(self.p)", READ],
            "{error:?}"
        );
        assert!(
            error
                .message
                .contains("the purpose `big_enough`, applied in `Asm` to `self.p`")
                && error.message.contains("reads `area`, a `let` of `Plate`"),
            "{}",
            error.message
        );
    }

    #[test]
    fn a_purpose_never_applied_reports_nothing() {
        let source =
            format!("{PLATE}purpose big_enough(subject : Structure) {{ constraint {READ} }}\n");
        let errors = private_reads(&source);
        assert!(errors.is_empty(), "{errors:?}");
    }

    #[test]
    fn through_a_trait_subject_it_is_reported_once_at_the_application() {
        let source = format!(
            "trait Thick {{ param t : Length }}\n\
             structure def Plate : Thick {{\n\
             \x20   param t : Length = 3mm\n\
             \x20   let area = t * 40mm\n\
             }}\n\
             purpose big_enough(subject : Thick) {{ constraint {READ} }}\n\
             structure def Asm {{\n\
             \x20   sub p : Plate\n\
             \x20   purpose big_enough(self.p)\n\
             }}\n"
        );
        let errors = private_reads(&source);
        let [error] = errors.as_slice() else {
            panic!("one report: {errors:?}");
        };
        assert_eq!(labelled(&source, error)[0], "purpose big_enough(self.p)");
    }

    #[test]
    fn two_applications_report_twice_once_at_each_line() {
        let source = format!(
            "{PLATE}purpose big_enough(subject : Structure) {{ constraint {READ} }}\n\
             structure def Asm {{\n\
             \x20   sub p : Plate\n\
             \x20   sub q : Plate\n\
             \x20   purpose big_enough(self.p)\n\
             \x20   purpose big_enough(q)\n\
             }}\n"
        );
        let errors = private_reads(&source);
        let lines: Vec<&str> = errors
            .iter()
            .map(|error| labelled(&source, error)[0])
            .collect();
        assert_eq!(
            lines,
            ["purpose big_enough(self.p)", "purpose big_enough(q)"],
            "{errors:?}"
        );
    }

    /// A subject typed by a definition is checked where the purpose is
    /// declared, and its applications add no second report.
    #[test]
    fn through_a_definition_subject_it_is_reported_once_at_the_declaration() {
        let source = format!(
            "{PLATE}purpose big_enough(subject : Plate) {{ constraint {READ} }}\n\
             structure def Asm {{\n\
             \x20   sub p : Plate\n\
             \x20   purpose big_enough(self.p)\n\
             }}\n"
        );
        let errors = private_reads(&source);
        let [error] = errors.as_slice() else {
            panic!("one report: {errors:?}");
        };
        assert_eq!(labelled(&source, error), [READ], "{error:?}");
    }
}

/// A summary counts each purpose instance in its purposes group (PRD 5.4;
/// design decision 9): one that is absent counts nothing; one whose guard
/// is undefined counts once, as undetermined of that guard's class, here
/// partial, since the guard reads a root's parameter given no value; and
/// one whose purpose did not resolve, which answers no-kind-supplied,
/// counts once as failed. Nothing of them is counted in another group.
#[test]
fn a_summary_counts_purpose_instances_in_the_purposes_group() {
    let source = "purpose thin(subject : Structure) { constraint subject.t < 4mm }\n\
                  structure def B { param t : Length = 3mm }\n\
                  structure def Asm { param off : Bool = false   param flag : Bool   sub b : B   \
                  purpose thin(self.b) where off   purpose thin(self.b) where flag   purpose \
                  missing(self.b) }\n";
    let definitions = compiled_with(source, &[DiagnosticCode::UnknownPurpose]);
    let mut host = Host::debugging();
    let loaded = host.load(
        &definitions,
        &MemberKinds::built(),
        &[in_entry("Asm")],
        &Settings::default(),
    );

    assert_eq!(
        ask(&mut host, &loaded, "Asm/purpose[0]"),
        HostAnswer::Absent
    );
    assert_eq!(
        ask(&mut host, &loaded, "Asm/purpose[1]"),
        failed(AnswerFailure::PresenceUndetermined(Class::Partial))
    );
    assert_eq!(
        ask(&mut host, &loaded, "Asm/purpose[2]"),
        no_kind_supplied(MemberKind::AppliedPurpose, false)
    );
    let HostAnswer::Summary(summary) = ask(&mut host, &loaded, "Asm/summary") else {
        panic!("Asm's summary is answered");
    };
    assert_eq!(
        summary.purposes,
        GroupCounts {
            violated: 0,
            undetermined_partial: 1,
            undetermined_other: 0,
            failed: 1,
        }
    );
    let nothing = GroupCounts {
        violated: 0,
        undetermined_partial: 0,
        undetermined_other: 0,
        failed: 0,
    };
    assert_eq!(summary.constraints, nothing);
    assert_eq!(summary.arguments, nothing);
    assert_eq!(summary.members, nothing);
    assert_quiet(&mut host);
}

/// A purpose instance passes its subjects on to every node below it that
/// runs a unit (PRD 5.4): a guard cell, a constraint a guard holds, and each
/// constraint a `forall` block over a range or a list of values declares (a
/// purpose's body holds a `forall` line only in a `where` block). The two
/// applications bind plates of different thickness, so a node that read the
/// other application's subject, or none, shows.
#[test]
fn a_purposes_subjects_are_passed_on_to_its_guards_and_forall_blocks() {
    let source = "structure def Plate { param t : Length = 3mm }\n\
                  purpose fits(subject : Structure) {\n\
                  \x20   where subject.t > 2mm { constraint subject.t < 4mm }\n\
                  \x20   where subject.t > 0mm {\n\
                  \x20       forall i in 1..2 : constraint subject.t > i * 2mm\n\
                  \x20       forall w in [1mm, 5mm] : constraint subject.t > w\n\
                  \x20   }\n\
                  }\n\
                  structure def Asm {\n\
                  \x20   sub p : Plate\n\
                  \x20   sub q : Plate { t = 1mm }\n\
                  \x20   purpose fits(self.p)\n\
                  \x20   purpose fits(self.q)\n\
                  }\n";
    let verdict = |verdict| HostAnswer::Verdict(verdict);
    let (satisfied, violated) = (
        verdict(VerdictAnswer::Satisfied),
        verdict(VerdictAnswer::Violated),
    );
    let expected = [
        ("Asm/purpose[0]/constraint[0]", satisfied.clone()),
        ("Asm/purpose[0]/constraint[1][0]", satisfied.clone()),
        ("Asm/purpose[0]/constraint[1][1]", violated.clone()),
        ("Asm/purpose[0]/constraint[2][0]", satisfied.clone()),
        ("Asm/purpose[0]/constraint[2][1]", violated.clone()),
        ("Asm/purpose[1]/constraint[0]", HostAnswer::Absent),
        ("Asm/purpose[1]/constraint[1][0]", violated.clone()),
        ("Asm/purpose[1]/constraint[1][1]", violated.clone()),
        ("Asm/purpose[1]/constraint[2][0]", violated.clone()),
        ("Asm/purpose[1]/constraint[2][1]", violated),
    ];
    let guards = [
        ("Asm/purpose[0]/guard[0]", "true"),
        ("Asm/purpose[0]/guard[1]", "true"),
        ("Asm/purpose[1]/guard[0]", "false"),
        ("Asm/purpose[1]/guard[1]", "true"),
    ];
    let paths: Vec<&str> = guards
        .iter()
        .map(|(at, _)| *at)
        .chain(expected.iter().map(|(at, _)| *at))
        .collect();
    let answered = answers(source, "Asm", &MemberKinds::built(), &paths);

    let (guard_answers, verdict_answers) = answered.split_at(guards.len());
    for ((at, value), answer) in guards.iter().zip(guard_answers) {
        assert_value(at, answer, value);
    }
    for ((at, expected), answer) in expected.iter().zip(verdict_answers) {
        assert_eq!(answer, expected, "`{at}`");
    }
}
