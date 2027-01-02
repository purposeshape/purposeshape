//! What one line reads directly, each unknown written
//! `place < owner : definition`, the owner `.` for the line's definition's
//! own instance, with `guard ` before one only its guard reads; then
//! `param name` for each parameter of the definition it reads, and
//! `not followed` where the source does not settle the rest.

use std::path::Path;

use reify_core::{AutoSite, DefinitionName, InstancePath, PathStep, Severity};

use super::{DirectReads, Line, ROOT, Reading, lines};
use crate::affects_test_support::{accepted, affects, name};
use crate::definition_list::Definition;
use crate::member_kind::MemberKind;
use crate::table_affects::Source;
use crate::{SourceOutput, compile_entry};

const LEAF: &str = "structure def Leaf { param t : Length = auto   param w : Length = 1mm\n\
    constraint t >= 3mm   constraint t <= 9mm\n\
    pub let mass = t * 2   pub let wide = w * 2 }\n";
const MID: &str = "structure def Mid { sub leaf : Leaf }\n";
const WALL: &str = "structure def Wall { param rho : Real   param t : Length = auto\n\
    constraint t >= 3mm   constraint t <= 9mm   pub let mass = t * rho }\n";

fn text(steps: &[PathStep]) -> String {
    let root = DefinitionName::new(None, name("D"));
    let path = InstancePath::from_steps(root, steps.to_vec()).expect("a place below an instance");
    match path.to_string().strip_prefix("D.") {
        Some(below) => below.to_string(),
        None => ".".to_string(),
    }
}

/// The place the claim at `site` names.
fn claimed(site: &AutoSite) -> String {
    let root = DefinitionName::new(None, name("D"));
    let path = InstancePath::from_steps(root, vec![PathStep::Auto(site.clone())]);
    let path = path.expect("an unknown of an instance").to_string();
    let inside = path.strip_prefix("D/auto[");
    let inside = inside.and_then(|rest| rest.strip_suffix(']'));
    inside
        .expect("an unknown's path names its site")
        .to_string()
}

/// Every definition of `output`.
fn definitions(output: &SourceOutput) -> Vec<Definition> {
    output.definitions.iter().cloned().collect()
}

/// What each line of kind `kind` of `definition` reads, its own table's
/// first, then its braces'.
fn reads_of(source: &str, definition: &str, kind: MemberKind) -> Vec<Vec<String>> {
    reads_in(&accepted(source), definition, kind)
}

fn reads_in(output: &SourceOutput, definition: &str, kind: MemberKind) -> Vec<Vec<String>> {
    let program = definitions(output);
    let reads = DirectReads::new(&program, &[]);
    let definition = program
        .iter()
        .find(|held| held.name.name().as_str() == definition)
        .expect("the source defines it");
    lines(definition)
        .iter()
        .filter(|line| line.member.kind == kind)
        .map(|line| listed(&reads, line))
        .collect()
}

fn listed(reads: &DirectReads<'_>, line: &Line<'_>) -> Vec<String> {
    let read = reads.of_line(line);
    let unknowns = read.unknowns.iter().map(|unknown| {
        format!(
            "{}{} < {} : {}",
            if unknown.in_guard { "guard " } else { "" },
            text(&unknown.at),
            text(&unknown.owner),
            unknown.decided_in.name().as_str()
        )
    });
    let parameters = read
        .parameters
        .iter()
        .map(|parameter| format!("param {}", parameter.as_str()));
    let lost = (!read.followed).then(|| "not followed".to_string());
    unknowns.chain(parameters).chain(lost).collect()
}

/// The one objective `Top` writes reads `expected`.
fn assert_top(source: &str, expected: &[&str]) {
    let read = reads_of(source, "Top", MemberKind::Objective);
    assert_eq!(read, [expected], "{source}");
}

#[test]
fn a_read_goes_through_every_sub_on_the_way() {
    assert_top(
        &format!("{LEAF}{MID}structure def Top {{ sub m : Mid   minimize self.m.leaf.mass }}"),
        &["m.leaf.t < m.leaf : Leaf"],
    );
}

#[test]
fn unknowns_are_listed_in_the_order_read_and_a_constant_argument_reads_none() {
    assert_top(
        &format!(
            "{WALL}structure def Top {{ sub a : Wall {{ rho = 2 }}   sub b : Wall {{ rho = 3 }}\n\
             minimize self.a.mass + self.b.mass }}"
        ),
        &["a.t < a : Wall", "b.t < b : Wall"],
    );
}

#[test]
fn an_argument_is_read_and_not_the_default_it_replaces() {
    let parts = format!("{LEAF}structure def R {{ param w : Length = 1mm   pub let cost = w }}\n");
    assert_top(
        &format!(
            "{parts}structure def Top {{ sub q : Leaf   sub r : R {{ w = self.q.t }}\n\
             minimize self.r.cost }}"
        ),
        &["q.t < q : Leaf"],
    );
    let other = format!(
        "{LEAF}structure def R {{ param o : Length = auto   param w : Length = o\n\
                         constraint o >= 1mm   pub let cost = w }}\n"
    );
    assert_top(
        &format!(
            "{other}structure def Top {{ sub q : Leaf   sub r = R(w: self.q.t)   minimize self.r.cost }}"
        ),
        &["q.t < q : Leaf"],
    );
}

/// An unknown is its claimer's, the outermost writer's.
#[test]
fn a_claim_makes_the_unknown_its_writers() {
    for sub in [
        "sub m : Mid { leaf.t = auto }",
        "sub m : Mid { leaf.t = auto   leaf.w = 3mm }",
    ] {
        assert_top(
            &format!("{LEAF}{MID}structure def Top {{ {sub}   minimize self.m.leaf.mass }}"),
            &["m.leaf.t < . : Top"],
        );
    }
    assert_top(
        &format!(
            "{LEAF}structure def Top {{ sub leaf = Leaf(t: auto)   minimize self.leaf.mass }}"
        ),
        &["leaf.t < . : Top"],
    );
    let claiming = "structure def Mid { sub leaf : Leaf { t = auto } }\n";
    assert_top(
        &format!("{LEAF}{claiming}structure def Top {{ sub m : Mid   minimize self.m.leaf.mass }}"),
        &["m.leaf.t < m : Mid"],
    );
    for (line, expected) in [
        ("sub m : Mid { leaf.t = auto }", vec!["m.leaf.t < . : Top"]),
        ("sub m : Mid { leaf.t = 4mm }", vec![]),
    ] {
        assert_top(
            &format!("{LEAF}{claiming}structure def Top {{ {line}   minimize self.m.leaf.mass }}"),
            &expected,
        );
    }
}

#[test]
fn what_an_unknowns_solve_reads_is_not_read_directly() {
    assert_top(
        "structure def BeamB { param len : Length   param k : Length = auto\n\
         constraint k >= len / 2   constraint k <= len }\n\
         structure def Top { sub a : BeamB { len = auto }   constraint self.a.len >= 10mm\n\
         constraint self.a.len <= 100mm   minimize self.a.k }",
        &["a.k < a : BeamB"],
    );
}

/// A guard the line is under is read, and told apart; one a member it reads
/// is under is read as the expression is.
#[test]
fn guards_are_read() {
    let own =
        "param w : Length = auto   constraint w >= 1mm   constraint w <= 9mm   sub m : Mid {}";
    for line in [
        "minimize w where self.m.leaf.t > 5mm",
        "where self.m.leaf.t > 5mm { minimize w }",
    ] {
        assert_top(
            &format!("{LEAF}{MID}structure def Top {{ {own}   {line} }}"),
            &["w < . : Top", "guard m.leaf.t < m.leaf : Leaf"],
        );
    }
    assert_top(
        &format!(
            "{LEAF}{MID}structure def Top {{ sub m : Mid\n\
             let x = 1mm where self.m.leaf.t > 5mm   minimize x }}"
        ),
        &["m.leaf.t < m.leaf : Leaf"],
    );
}

#[test]
fn lets_and_a_functions_arguments_are_read_through() {
    assert_top(
        &format!(
            "{LEAF}fn twice(x: Length) -> Length {{ x * 2 }}\n\
             structure def Top {{ sub leaf : Leaf   let a = self.leaf.t   let b = a * 2\n\
             minimize twice(b) }}"
        ),
        &["leaf.t < leaf : Leaf"],
    );
}

#[test]
fn a_collections_entry_and_element_are_places() {
    assert_top(
        &format!(
            "{LEAF}structure def Top {{ sub xs : Keyed<Leaf> {{ \"k\" => {{ w = 2mm }}   \
             \"j\" => {{ t = auto }} }}\n\
             minimize self.xs[\"k\"].mass + self.xs[\"j\"].mass }}"
        ),
        &["xs[\"k\"].t < xs[\"k\"] : Leaf", "xs[\"j\"].t < . : Top"],
    );
    assert_top(
        &format!(
            "{LEAF}structure def Top {{ param n : Int = 2   sub xs : List<Leaf>\n\
             constraint self.xs.count == n   minimize self.xs[0].mass }}"
        ),
        &["xs[0].t < xs[0] : Leaf", "param n"],
    );
}

/// In a sub's braces a bare name reads the instance and `self` its writer.
#[test]
fn a_line_in_braces_reads_the_instance_and_its_writer() {
    assert_top(
        &format!("{LEAF}{MID}structure def Top {{ sub m : Mid {{ minimize leaf.mass }} }}"),
        &["m.leaf.t < m.leaf : Leaf"],
    );
    assert_top(
        &format!(
            "{LEAF}{MID}structure def Top {{ param s : Length = 2mm\n\
             sub m : Mid {{ let y = leaf.t * 2   minimize y + self.s }} }}"
        ),
        &["m.leaf.t < m.leaf : Leaf", "param s"],
    );
}

#[test]
fn the_definitions_own_parameters_are_told_from_its_unknowns() {
    assert_top(
        "structure def Top { param a : Length = 1mm   param b : Length = a\n\
         param t : Length = auto   constraint t >= 1mm   minimize b + t }",
        &["t < . : Top", "param b", "param a"],
    );
}

/// A parameter a guarded argument is written for reads the guard, the
/// argument and the default; over a default written `auto`, whose the
/// unknown is no source says.
#[test]
fn a_guarded_argument_reads_its_guard_and_the_default_too() {
    let source = |line: &str| {
        format!(
            "{LEAF}structure def Top {{ param on : Bool = true   param s : Length = 1mm\n\
             sub a : Leaf {{ {line} }}   minimize self.a.wide + self.a.mass }}"
        )
    };
    assert_top(
        &source("w = self.s where self.on"),
        &["a.t < a : Leaf", "param s", "param on"],
    );
    assert_top(&source("t = 4mm where self.on"), &["not followed"]);
}

/// Every unknown or parameter of a definition's own the walk reads, the
/// affect pass reads directly too.
#[test]
fn the_definitions_own_reads_are_among_the_affect_passes() {
    let sources = [
        format!(
            "{LEAF}{MID}structure def Top {{ param s : Length = 2mm   param u : Length = auto\n\
             constraint u >= 1mm   sub m : Mid {{ leaf.t = auto }}   sub n : Leaf {{ t = auto   w = self.s }}\n\
             let a = self.n.wide\n\
             minimize self.m.leaf.mass + self.n.mass + a   minimize u where self.n.t > 2mm }}"
        ),
        "structure def Top { param a : Length = 1mm   param b : Length = a\n\
         param t : Length = auto   constraint t >= 1mm   minimize b + t }"
            .to_string(),
    ];
    for source in sources {
        let output = accepted(&source);
        let program = definitions(&output);
        let reads = DirectReads::new(&program, &[]);
        let top = program
            .iter()
            .find(|held| held.name.name().as_str() == "Top")
            .expect("the source defines `Top`");
        let objectives: Vec<_> = lines(top)
            .into_iter()
            .filter(|line| line.member.kind == MemberKind::Objective)
            .collect();
        let recorded = &affects(&output, "Top").objectives;
        assert_eq!(objectives.len(), recorded.len());
        for (line, recorded) in objectives.iter().zip(recorded) {
            let direct: Vec<String> = recorded
                .reads_directly
                .iter()
                .map(|source| match source {
                    Source::Member(name) => name.as_str().to_string(),
                    Source::Auto(site) => claimed(site),
                    other => format!("{other:?}"),
                })
                .collect();
            let read = reads.of_line(line);
            assert!(read.followed, "{source}");
            let own = read.unknowns.iter().filter(|read| read.owner.is_empty());
            let own = own
                .map(|read| text(&read.at))
                .chain(read.parameters.iter().map(|read| read.as_str().to_string()));
            for read in own {
                assert!(direct.contains(&read), "`{read}` of {direct:?}\n{source}");
            }
        }
    }
}

/// A value's parameters are given by its constructor call: what it is not
/// given it decides itself, and an `auto` in the call is the caller's.
#[test]
fn a_read_goes_into_the_value_a_constructor_call_makes() {
    assert_top(
        &format!("{LEAF}{MID}structure def Top {{ let v = Mid()   minimize v.leaf.mass }}"),
        &["v.leaf.t < v.leaf : Leaf"],
    );
    assert_top(
        &format!("{LEAF}structure def Top {{ let v = Leaf(t: auto)   minimize v.mass }}"),
        &["v.t < . : Top"],
    );
    let given = |read: &str| {
        format!(
            "{LEAF}structure def Top {{ sub q : Leaf   let v = Leaf(t: 4mm, w: self.q.t)\n\
             minimize {read} }}"
        )
    };
    assert_top(&given("v.wide"), &["q.t < q : Leaf"]);
    assert_top(&given("v.mass"), &[]);
    assert_top(
        &format!(
            "{LEAF}fn made(w: Length) -> Leaf {{ Leaf(w: w) }}\n\
             structure def Top {{ sub q : Leaf   let v = made(self.q.t)   minimize v.mass + v.wide }}"
        ),
        &["v.t < v : Leaf", "q.t < q : Leaf"],
    );
}

#[test]
fn an_alias_reads_what_it_names() {
    assert_top(
        &format!(
            "{LEAF}{MID}structure def Top {{ sub m : Mid   let v = self.m   minimize v.leaf.mass }}"
        ),
        &["m.leaf.t < m.leaf : Leaf"],
    );
}

#[test]
fn a_value_of_an_instance_below_is_a_place() {
    assert_top(
        &format!(
            "{LEAF}structure def Mid2 {{ pub let v = Leaf() }}\n\
             structure def Top {{ sub m : Mid2   minimize self.m.v.mass }}"
        ),
        &["m.v.t < m.v : Leaf"],
    );
}

/// A structure an argument makes: its parameter is the writer's own, and
/// the constraint and the objective read alike.
#[test]
fn a_value_written_as_an_argument_is_gone_into() {
    let source = "structure def Flange { param d : Length }\n\
        structure def Motor { param shaft_d : Length = auto   constraint shaft_d >= 1mm\n\
        param mount : Flange }\n\
        structure def Top { sub m : Motor { mount = Flange(d: shaft_d) }\n\
        constraint self.m.mount.d >= 2mm   minimize self.m.mount.d }";
    let expected = [["m.shaft_d < m : Motor"]];
    assert_eq!(reads_of(source, "Top", MemberKind::Objective), expected);
    assert_eq!(reads_of(source, "Top", MemberKind::Constraint), expected);
}

const COSTED: &str = "structure def Plate : Costed {\n\
    param supplier : String = \"a\"   param part_number : String = \"b\"\n\
    param unit_cost : Money = 2USD   param lead_time : Time = 1h\n\
    param quantity_produced : Real = auto\n\
    param slack : Length = auto   constraint slack >= 1mm\n\
    constraint quantity_produced >= 0.0   constraint quantity_produced <= 40.0 }\n";

/// `cost` over the parts reads what each part's own cost reads, and nothing
/// else of theirs.
#[test]
fn a_cost_over_the_parts_reads_each_parts_cost() {
    assert_top(
        &format!(
            "{COSTED}structure def Rack {{ sub held : Plate }}\n\
             structure def Top {{ sub plate = Plate()   sub rack : Rack\n\
             minimize cost(self.descendants) }}"
        ),
        &[
            "plate.quantity_produced < plate : Plate",
            "rack.held.quantity_produced < rack.held : Plate",
        ],
    );
    assert_top(
        &format!(
            "{COSTED}structure def Top {{ sub plate = Plate(quantity_produced: auto)\n\
             minimize cost(self.descendants) }}"
        ),
        &["plate.quantity_produced < . : Top"],
    );
}

/// What the source does not settle is said, and what it does settle is
/// still listed.
#[test]
fn what_is_not_followed_is_said() {
    let follows = |top: &str, expected: &[&str]| {
        assert_top(&format!("{LEAF}{MID}{top}"), expected);
    };
    follows(
        "structure def Top { param n : Int = 0   sub leaf : Leaf\n\
         sub next : Top where self.n > 0 { n = self.n - 1 }\n\
         minimize self.leaf.mass + self.next.leaf.mass }",
        &["leaf.t < leaf : Leaf", "param n", "not followed"],
    );
    follows(
        "structure def Top { sub leaf : Leaf   minimize self.leaf.t * self.children.count }",
        &["leaf.t < leaf : Leaf", "not followed"],
    );
    follows(
        "structure def Top { sub a : Leaf   sub b : Leaf\n\
         let parts = [self.a, self.b]   minimize self.b.mass + parts[0].mass }",
        &["b.t < b : Leaf", "not followed"],
    );
    follows(
        "structure def Top { param on : Bool = true   sub a : Leaf\n\
         let v = if on then Leaf() else Leaf(t: 4mm)   minimize v.mass + self.a.mass }",
        &["a.t < a : Leaf", "not followed"],
    );
}

/// An objective the compile could not finish has a unit with no reference,
/// which is not one that reads nothing.
#[test]
fn an_objective_with_an_error_is_not_followed() {
    let source = format!(
        "{LEAF}structure def Top {{ param n : Int = 2   sub xs : List<Leaf>\n\
         constraint self.xs.count == n   minimize self.xs.mass.sum }}"
    );
    let output = compile_entry(Path::new("reads.ri"), &source)
        .unwrap_or_else(|refusal| panic!("the source was refused: {refusal:?}"));
    let errors = output
        .diagnostics
        .iter()
        .filter(|d| d.severity == Severity::Error);
    assert!(errors.count() > 0, "the objective has an error");
    let read = reads_in(&output, "Top", MemberKind::Objective);
    assert_eq!(read, [["not followed"]]);
}

/// A line of an assembly may read an unknown of every part, at paths that
/// begin alike. Each is listed once, in the order first read, and by one
/// lookup: comparing each with those listed before it would take some
/// thousand million comparisons here, and the test would not end.
#[test]
fn a_line_that_reads_very_many_unknowns_lists_each_once() {
    const UNKNOWNS: usize = 50_000;
    let program = definitions(&accepted(LEAF));
    let reads = DirectReads::new(&program, &[]);
    let mut reading = Reading::new(&reads, &program[0]);
    let member = |text: String| PathStep::Member(name(&text));
    let above: Vec<PathStep> = (0..12)
        .map(|level| member(format!("part_{level}")))
        .collect();
    let places: Vec<Vec<PathStep>> = (0..UNKNOWNS)
        .map(|k| [&above[..], &[member(format!("t{k}"))]].concat())
        .collect();
    for at in places.iter().chain(&places) {
        reading.unknown(at.clone(), ROOT);
    }
    let listed = reading.reads.unknowns.iter().map(|unknown| &unknown.at);
    assert!(listed.eq(&places), "each place once, in order");
}
