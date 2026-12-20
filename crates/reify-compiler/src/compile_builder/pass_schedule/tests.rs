//! The unified pass's compile order: every local entity a structure reads
//! outside its own read cycle compiles before it, a read cycle keeps source
//! order, and every other declaration keeps its source position.

use reify_ast::{Declaration, ParsedModule};
use reify_core::SourceSpan;

use super::{PassSchedule, PassStep};
use crate::compile_builder::test_support::parse_at;

fn parse(source: &str) -> ParsedModule {
    parse_at("test", source)
}

/// One label per step: `entity <name>`, `fn <name>`, `purpose <name>`, or the
/// bare `decl` for every other passthrough declaration.
fn labels(schedule: &PassSchedule<'_>) -> Vec<String> {
    schedule
        .steps()
        .iter()
        .map(|step| match step {
            PassStep::Entity(e) => format!("entity {}", e.name()),
            PassStep::Declaration(Declaration::Function(f)) => format!("fn {}", f.name),
            PassStep::Declaration(Declaration::Purpose(p)) => format!("purpose {}", p.name),
            PassStep::Declaration(_) => "decl".to_string(),
        })
        .collect()
}

/// The schedule of `source` with every entity treated as a first definition.
fn schedule_labels(source: &str) -> Vec<String> {
    let parsed = parse(source);
    labels(&PassSchedule::build(&parsed.declarations, |_, _| true))
}

// (1)
#[test]
fn no_forward_reference_keeps_source_order() {
    let source = "\
structure def A { param x : Length = 1mm }
fn f() -> Real { 1.0 }
structure def B { sub a = A() }
occurrence def O { param y : Length = 1mm }
fn g() -> Real { 2.0 }
";
    assert_eq!(
        schedule_labels(source),
        ["entity A", "fn f", "entity B", "entity O", "fn g"],
    );
}

// (2)
#[test]
fn forward_sub_target_compiles_first() {
    let source = "\
structure def Fwd { sub k = Later() }
structure def Later { param off : Length = 3mm }
";
    assert_eq!(schedule_labels(source), ["entity Later", "entity Fwd"]);
}

// (3)
#[test]
fn a_fn_between_keeps_its_position_after_the_pulled_entities() {
    let source = "\
structure def Fwd { sub k = Later() }
fn f() -> Real { 1.0 }
structure def Later { param off : Length = 3mm }
";
    assert_eq!(
        schedule_labels(source),
        ["entity Later", "entity Fwd", "fn f"],
    );
}

// (4)
#[test]
fn an_entity_that_reads_nothing_between_a_subber_and_its_later_target_compiles_first() {
    let source = "\
structure def Fwd { sub k = Later() }
structure def Mid { param w : Length = 2mm }
structure def Later { param off : Length = 3mm }
";
    assert_eq!(
        schedule_labels(source),
        ["entity Mid", "entity Later", "entity Fwd"],
    );
}

// (5)
#[test]
fn transitive_forward_chain_compiles_innermost_first() {
    let source = "\
structure def Top { sub f = Fwd() }
structure def Fwd { sub k = Later() }
structure def Later { param off : Length = 3mm }
";
    assert_eq!(
        schedule_labels(source),
        ["entity Later", "entity Fwd", "entity Top"],
    );
}

// (6)
#[test]
fn recursive_scc_terminates_and_schedules_each_entity_once() {
    let source = "\
structure def A { sub b = B() }
structure def B { sub a : List<A> }
";
    // The members of a read cycle keep source order.
    assert_eq!(schedule_labels(source), ["entity A", "entity B"]);

    let source = "structure def Node { sub child : Node }\n";
    assert_eq!(schedule_labels(source), ["entity Node"]);
}

// (7)
#[test]
fn nested_and_wrapped_sub_targets_pull_the_later_target() {
    let match_arm = "\
enum Sel { X, Y }
structure def Fwd {
    param sel : Sel = Sel.X
    match sel {
        X => sub s : Later,
        Y => sub s : Later
    }
}
structure def Later { param off : Length = 3mm }
";
    assert_eq!(
        schedule_labels(match_arm),
        ["decl", "entity Later", "entity Fwd"],
        "a sub inside a match arm",
    );

    let where_else = "\
structure def Fwd {
    param on : Bool = true
    where on {
        let t : Length = 1mm
    } else {
        sub k = Later()
    }
}
structure def Later { param off : Length = 3mm }
";
    assert_eq!(
        schedule_labels(where_else),
        ["entity Later", "entity Fwd"],
        "a sub inside a where/else branch",
    );

    let keyed = "\
structure def Fwd {
    sub vents : Keyed<Vent> { \"intake\" => { size = 5mm } }
}
structure def Vent { param size : Length = 1mm }
";
    assert_eq!(
        schedule_labels(keyed),
        ["entity Vent", "entity Fwd"],
        "a keyed sub's element type",
    );

    let collection = "\
structure def Fwd { sub bolts : List<Bolt> }
structure def Bolt { param d : Length = 3mm }
";
    assert_eq!(
        schedule_labels(collection),
        ["entity Bolt", "entity Fwd"],
        "a collection sub's element type",
    );
}

// (8)
#[test]
fn a_name_that_is_not_a_local_entity_pulls_nothing() {
    let source = "\
structure def Fwd {
    sub tol = DimensionalTolerance(nominal: 10mm, upper_deviation: 2mm, lower_deviation: 1mm)
    sub ghost = NoSuchStructure()
}
structure def Later { param off : Length = 3mm }
";
    assert_eq!(schedule_labels(source), ["entity Fwd", "entity Later"]);
}

// (9)
#[test]
fn a_duplicate_definition_is_not_scheduled() {
    let source = "\
structure def Dup { param a : Length = 1mm }
structure def User { sub d = Dup() }
structure def Dup { param b : Length = 2mm }
";
    let parsed = parse(source);
    let first_dup_span: SourceSpan = parsed
        .declarations
        .iter()
        .find_map(|d| match d {
            Declaration::Structure(s) if s.name == "Dup" => Some(s.span),
            _ => None,
        })
        .expect("fixture declares Dup");
    let schedule = PassSchedule::build(&parsed.declarations, |name, span| {
        name != "Dup" || span == first_dup_span
    });
    assert_eq!(labels(&schedule), ["entity Dup", "entity User"]);
    let dup = schedule
        .steps()
        .iter()
        .find_map(|step| match step {
            PassStep::Entity(e) if e.name() == "Dup" => Some(e),
            _ => None,
        })
        .expect("the first Dup is scheduled");
    assert_eq!(
        dup.entity_ref().span,
        first_dup_span,
        "the FIRST definition is the one scheduled",
    );
}

// (10)
#[test]
fn restore_declaration_order_sorts_templates_back_to_source_order() {
    let source = "\
structure def A { param x : Length = 1mm }
structure def B { param y : Length = 2mm }
structure def C { param z : Length = 3mm }
";
    let parsed = parse(source);
    let compiled = crate::compile(&parsed);
    let schedule = PassSchedule::build(&parsed.declarations, |_, _| true);

    let mut stray = compiled.templates[0].clone();
    stray.name = "Stray".to_string();
    let mut templates: Vec<_> = compiled.templates.iter().rev().cloned().collect();
    templates.insert(1, stray);

    schedule.restore_declaration_order(&mut templates);
    let names: Vec<&str> = templates.iter().map(|t| t.name.as_str()).collect();
    assert_eq!(names, ["A", "B", "C", "Stray"]);
}

// (11)
#[test]
fn a_purpose_nested_sub_target_is_scheduled_first_with_its_purpose() {
    let source = "\
structure def Fwd { sub k = Inner() }
purpose Explore() {
    structure def Inner { param off : Length = 3mm }
}
";
    let parsed = parse(source);
    let schedule = PassSchedule::build(&parsed.declarations, |_, _| true);
    assert_eq!(labels(&schedule), ["entity Inner", "entity Fwd"]);
    let purposes: Vec<(&str, Option<&str>)> = schedule
        .steps()
        .iter()
        .filter_map(|step| match step {
            PassStep::Entity(e) => Some((e.name(), e.purpose())),
            PassStep::Declaration(_) => None,
        })
        .collect();
    assert_eq!(
        purposes,
        [("Inner", Some("Explore")), ("Fwd", None)],
        "a purpose-nested structure carries its purpose; a top-level one none",
    );
}

// (12)
#[test]
fn a_purpose_yields_no_declaration_step() {
    let source = "\
purpose Explore() {
    structure def Inner { param off : Length = 3mm }
}
fn f() -> Real { 1.0 }
";
    assert_eq!(schedule_labels(source), ["entity Inner", "fn f"]);
}

// (13)
#[test]
fn a_sub_target_declared_above_compiles_before_its_subber_while_a_later_target_is_pulled() {
    let source = "\
structure def Gear { sub shaft = Shaft()
 param pitch : Length = 2mm }
structure def Gearbox { sub g = Gear() }
structure def Shaft { param dia : Length = 5mm }
";
    assert_eq!(
        schedule_labels(source),
        ["entity Shaft", "entity Gear", "entity Gearbox"],
    );
}

// (14)
#[test]
fn a_generic_subs_type_argument_is_read_first() {
    let source = "\
structure def A { sub w : Wrapper<C> }
structure def C { param p : Length = 1mm }
";
    assert_eq!(schedule_labels(source), ["entity C", "entity A"]);
}

// (15)
#[test]
fn a_read_cycle_keeps_source_order_and_its_outside_targets_compile_first() {
    let source = "\
structure def A { sub c = C()
 sub d = D() }
structure def C { sub a : List<A> }
structure def D { param q : Length = 1mm }
";
    assert_eq!(
        schedule_labels(source),
        ["entity D", "entity A", "entity C"],
    );
}

// (16)
#[test]
fn a_type_argument_back_reference_is_a_read_cycle() {
    let source = "\
structure def A { sub w : Wrapper<B> }
structure def B { sub a = A() }
";
    assert_eq!(schedule_labels(source), ["entity A", "entity B"]);
}

/// `Gear` waits on the later `Shaft`; `Gearbox`, declared between them, reads
/// `Gear` through `reader` (the body of `structure def Gearbox`), with `extra`
/// declared between `Gear` and `Gearbox`.
fn gear_reader_labels(extra: &str, reader: &str) -> Vec<String> {
    schedule_labels(&format!(
        "\
structure def Gear {{ sub shaft = Shaft()
 param pitch : Length = 2mm }}
{extra}structure def Gearbox {{ {reader} }}
structure def Shaft {{ param dia : Length = 5mm }}
"
    ))
}

// (17)
#[test]
fn an_entity_reading_a_waiting_entity_compiles_after_it() {
    let expected = ["entity Shaft", "entity Gear", "entity Gearbox"];
    assert_eq!(
        gear_reader_labels("", "param g : Gear"),
        expected,
        "a param type",
    );
    assert_eq!(
        gear_reader_labels("", "let g = Gear()"),
        expected,
        "a constructor call",
    );
    assert_eq!(
        gear_reader_labels("", "param gs : List<Gear>"),
        expected,
        "a type argument of a param's type",
    );
}

// (18)
#[test]
fn a_read_through_a_local_declaration_is_a_read() {
    assert_eq!(
        gear_reader_labels("fn make_gear() -> Gear { Gear() }\n", "let g = make_gear()"),
        [
            "entity Shaft",
            "entity Gear",
            "fn make_gear",
            "entity Gearbox"
        ],
        "through a fn's return type",
    );
    assert_eq!(
        gear_reader_labels("type G = Gear\n", "param g : G"),
        ["entity Shaft", "entity Gear", "decl", "entity Gearbox"],
        "through a type alias",
    );
}

// (19)
#[test]
fn a_shadowing_local_structure_is_read_by_its_constructor() {
    let source = "\
structure def Color { sub z = Z()
 param r : Length = 1mm }
structure def Later { let c = Color() }
structure def Z { param q : Length = 1mm }
";
    assert_eq!(
        schedule_labels(source),
        ["entity Z", "entity Color", "entity Later"],
    );
}

// (20)
#[test]
fn an_entity_read_by_a_pulled_target_compiles_before_it() {
    let source = "\
structure def Fwd { sub k = Later() }
structure def Y { sub z = Z()
 param w : Length = 2mm }
structure def Later { let made = Y(w: 3mm) }
structure def Z { param q : Length = 1mm }
";
    assert_eq!(
        schedule_labels(source),
        ["entity Z", "entity Y", "entity Later", "entity Fwd"],
    );
}

// (21)
#[test]
fn a_constructor_back_reference_is_a_read_cycle_kept_in_source_order() {
    let source = "\
structure def A { sub b = B() }
structure def B { let x = A() }
";
    assert_eq!(schedule_labels(source), ["entity A", "entity B"]);
}

// ─────────────────────────────────────────────────────────────────────────────
// Reads through an ambient default
// ─────────────────────────────────────────────────────────────────────────────

// (22)
#[test]
fn a_file_default_constructing_a_later_structure_is_read_by_every_entity() {
    let control = "\
structure def A { param x : Length = 1mm }
structure def Later { param off : Length = 3mm }
";
    assert_eq!(
        schedule_labels(control),
        ["entity A", "entity Later"],
        "control: without the default, A reads nothing and keeps source order",
    );

    let source = "\
structure def A { param x : Length = 1mm }
default Foo = Later()
structure def Later { param off : Length = 3mm }
";
    assert_eq!(
        schedule_labels(source),
        ["entity Later", "entity A", "decl"],
        "an injected file default compiles at A's scope, so A reads `Later`",
    );
}

// (23)
#[test]
fn a_purpose_default_constructing_a_later_structure_is_read_by_its_nested_structure() {
    let purpose = |default: &str| {
        format!(
            "\
purpose Explore() {{
{default}    structure def Inner {{ param off : Length = 3mm }}
}}
structure def Later {{ param q : Length = 1mm }}
"
        )
    };
    assert_eq!(
        schedule_labels(&purpose("")),
        ["entity Inner", "entity Later"],
        "control: without the default, Inner reads nothing and keeps source order",
    );
    assert_eq!(
        schedule_labels(&purpose("    default Foo = Later()\n")),
        ["entity Later", "entity Inner"],
        "the purpose's default compiles at Inner's scope, so Inner reads `Later`",
    );
}

// ─────────────────────────────────────────────────────────────────────────────
// The reads `name_uses` hands the schedule. `crate::name_uses` has no test
// module of its own for these three entry points, so they are pinned here,
// beside their one consumer: each yields a name written in a type position, a
// callee position and, for a default, its right-hand side.
// ─────────────────────────────────────────────────────────────────────────────

/// Whether `names` holds every one of `expected`.
fn assert_names_written(names: &[String], expected: &[&str], what: &str) {
    for name in expected {
        assert!(
            names.iter().any(|n| n == name),
            "{what}: expected `{name}` among the names written; got {names:?}",
        );
    }
}

// (24)
#[test]
fn names_written_by_a_declaration_cover_type_and_callee_positions() {
    let parsed = parse("fn f(x : TyIn) -> TyOut { callee(x) }\n");
    let names = crate::name_uses::names_written_by(&parsed.declarations[0]);
    assert_names_written(&names, &["TyIn", "TyOut", "callee"], "a fn declaration");
}

// (25)
#[test]
fn names_written_by_a_purpose_nested_structure_and_default() {
    let parsed = parse(
        "\
purpose Explore() {
    default TyDef = DefaultCtor()
    structure def Inner {
        param p : TyParam = 1mm
        let v = made()
    }
}
",
    );
    let Declaration::Purpose(purpose) = &parsed.declarations[0] else {
        panic!("fixture declares one purpose");
    };
    assert_names_written(
        &crate::name_uses::names_written_by_structure(&purpose.structures[0]),
        &["TyParam", "made"],
        "a purpose-nested structure",
    );
    assert_names_written(
        &crate::name_uses::names_written_by_default(&purpose.defaults[0]),
        &["TyDef", "DefaultCtor"],
        "a purpose's default",
    );
}

// ─────────────────────────────────────────────────────────────────────────────
// Fixture premises other suites rely on
// ─────────────────────────────────────────────────────────────────────────────

// (26)
/// `harness_auto_binding/auto_sub_override_tests.rs`'s parent-before-child
/// fixtures reach the deferred post-pass `phase_sub_override_autos` only
/// because `Bearing`'s `Option<A>` param reads `A` back, so the pair is a read
/// cycle that keeps source order and `A` compiles with `b` forward-declared.
#[test]
fn a_type_argument_reading_the_subber_back_keeps_a_forward_sub_forward() {
    let source = "\
structure A { sub b : Bearing { bore = auto } }
structure Bearing {
    param bore : Length = 10mm
    param owner : Option<A> = none
}
";
    assert_eq!(schedule_labels(source), ["entity A", "entity Bearing"]);
}

// ─────────────────────────────────────────────────────────────────────────────
// The fn-slot residual, measured (see the module doc's residual bullet)
//
// A slot emits every entry of the compile order up to its own entity, and the
// order takes the lowest-ranked READY entity first. So an entity between a
// forward subber and that subber's later target is emitted at the subber's
// slot even when neither of them reads it, ahead of every fn declared after
// that slot. These pins hold the reach of that residual where it is today, so
// it cannot widen unobserved.
// ─────────────────────────────────────────────────────────────────────────────

// (27)
/// `S` calls `solve`, whose `o` default constructs `Opts`, and reads neither
/// `Fwd` nor `Later`. Compiled at `Fwd`'s slot, ahead of `fn solve`, `S` sees
/// `solve`'s signature stub, so `solve(2.0)` draws `FnDefaultNotYetAvailable`;
/// a source-order compile shows `S` the compiled `solve`.
#[test]
fn an_unrelated_entity_emitted_at_a_forward_subbers_slot_precedes_a_fn_declared_above_it() {
    let source = "\
structure def Fwd { sub k = Later() }
structure def Opts { param t : Real = 1.0 }
fn solve(x : Real, o : Opts = Opts()) -> Real { x * o.t }
structure def S { let v = solve(2.0) }
structure def Later { param off : Length = 3mm }
";
    assert_eq!(
        schedule_labels(source),
        [
            "entity Opts",
            "entity S",
            "entity Later",
            "entity Fwd",
            "fn solve"
        ],
    );
}

// (28)
/// `Mid`, declared below `fn mk`, is emitted at `Fwd`'s slot, so its template
/// exists when `mk`'s body compiles: `Mid()` in `mk` lowers as a constructor
/// instead of drawing `StructureDeclaredAfterFunction`, as it does when no
/// forward sub sits above the fn.
#[test]
fn an_entity_emitted_at_a_forward_subbers_slot_precedes_a_fn_declared_above_it() {
    let without_forward_sub = "\
fn mk() -> Mid { Mid() }
structure def Mid { param t : Real = 1.0 }
structure def Later { param off : Length = 3mm }
";
    assert_eq!(
        schedule_labels(without_forward_sub),
        ["fn mk", "entity Mid", "entity Later"],
    );

    let source = format!("structure def Fwd {{ sub k = Later() }}\n{without_forward_sub}");
    assert_eq!(
        schedule_labels(&source),
        ["entity Mid", "entity Later", "entity Fwd", "fn mk"],
    );
}
