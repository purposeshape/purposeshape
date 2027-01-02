//! What each source of a table can affect, at the instance's own level and
//! one level below (PRD 5.3 item 1), on the corpus's models.

use reify_core::{AutoAnchor, AutoSite, AutoSiteSegment, CallChain, PathName, PathStep};

use crate::affects_test_support::{
    accepted, affects, affects_handed, below, braces_affects, braces_affects_handed, constraints,
    inputs_at, member, name, on, reach, step, table, writer, writer_below, writer_value,
};
use crate::table_affects::{
    ArgumentReads, BelowGuards, BracesObjective, GuardAffects, HandedPath, InputsReached, Reach,
    Reached, Source, TableAffects, WriterRead, WrittenValue,
};

fn auto(anchor: AutoAnchor, segments: Vec<AutoSiteSegment>) -> Source {
    Source::Auto(AutoSite::new(anchor, segments).expect("a whole site"))
}

fn anchored_at(text: &str) -> AutoAnchor {
    AutoAnchor::Member {
        name: name(text),
        key: None,
    }
}

/// What `read` reads of unknowns, where `affects` records it.
fn argument_read<'a>(affects: &'a TableAffects, read: &WrittenValue) -> Option<&'a ArgumentReads> {
    affects.arguments.iter().find(|held| &held.read == read)
}

fn made(chain: &[u64]) -> PathStep {
    PathStep::Made(CallChain::new(chain.to_vec()).expect("a chain"))
}

fn input_names(inputs: &InputsReached) -> Vec<&str> {
    inputs.inputs.iter().map(PathName::as_str).collect()
}

const PLATE: &str =
    "structure def Plate { param t : Length   param w : Length = 1mm   constraint w >= 2mm }\n";

const BEAM: &str = "structure def Beam { param len : Length   param k : Length = auto   \
                    constraint k == 100mm - len }\n";

/// owner-constraint-reads-child-member-the-unknown-cannot-affect, the sub
/// form: `u` affects `u == 20mm` and `self.d.t <= 30mm`, not `self.d.w >=
/// 2mm`; it reaches `d` through `t`, which none of `d`'s own constraints
/// reads.
#[test]
fn an_unknown_given_to_a_sub_reaches_its_input_and_the_members_it_gives() {
    let output = accepted(&format!(
        "{PLATE}structure def AsmS {{ let u : Length = auto   constraint u == 20mm   \
         sub d : Plate {{ t = u }}   constraint self.d.t <= 30mm   \
         constraint self.d.w >= 2mm }}\n"
    ));
    let u = reach(affects(&output, "AsmS"), &member("u"));
    assert_eq!(u.constraints, constraints(&[0, 1]));
    let d = inputs_at(u, &[step("d")]);
    assert_eq!(input_names(d), vec!["t"]);
    assert!(d.constraints.is_empty(), "no constraint of Plate reads `t`");
    assert_eq!(u.below.len(), 1, "`u` reaches only `d`: {u:#?}");
    let plate = affects(&output, "Plate");
    assert!(reach(plate, &member("t")).constraints.is_empty());
    assert_eq!(reach(plate, &member("w")).constraints, constraints(&[0]));
}

/// The same model, the value form: `d` is a made instance, `d/made[0]`.
#[test]
fn an_unknown_given_to_a_made_value_reaches_its_member_precisely() {
    let output = accepted(&format!(
        "{PLATE}structure def AsmV {{ let u : Length = auto   constraint u == 20mm   \
         let d = Plate(t: u)   constraint d.t <= 30mm   constraint d.w >= 2mm }}\n"
    ));
    let u = reach(affects(&output, "AsmV"), &member("u"));
    assert_eq!(u.constraints, constraints(&[0, 1]));
    let d = inputs_at(u, &[step("d"), made(&[0])]);
    assert_eq!(input_names(d), vec!["t"]);
    assert!(d.constraints.is_empty());
    assert!(d.braces_constraints.is_empty());
}

/// A line of braces that takes a member of a structure value of the writer
/// reads the one cell the value is, and is affected by what is given for that
/// member alone, as a line of the writer's own body is: the unknown given for
/// another member neither affects the line nor reaches the instance by it. So
/// the braces' terms and the writer's say the same of one line.
#[test]
fn a_braces_read_of_a_structure_values_member_is_precise_and_reads_the_values_cell() {
    let output = accepted(&format!(
        "{PLATE}structure def Leaf {{ param v : Length = 1mm }}\n\
         structure def Top {{ param u : Length = auto  param x : Length = auto  \
         let d = Plate(t: self.x, w: self.u)  sub f : Leaf {{ constraint self.d.w <= 30mm }} }}\n"
    ));
    let top = affects(&output, "Top");
    let read = writer("d").going_on(&[step("w")]);
    assert_eq!(read.text(), "d.w");
    assert_eq!(read.cell_steps(), vec![step("d")]);

    let f = braces_affects(&output, "Top", "f");
    assert_eq!(writer_reads(f), vec![&read]);
    assert_eq!(
        *inputs_at(reach(top, &member("u")), &[step("f")]),
        InputsReached {
            writer: vec![read],
            braces_constraints: constraints(&[0]),
            ..InputsReached::default()
        }
    );
    assert_eq!(below(reach(top, &member("x")), &[step("f")]), None);
}

/// instance-made-behind-named-function and
/// inline-or-wrapped-constructor-same-answer: the pass reads the named
/// function's body, through its `let`s, so `mk(u)` answers as `Plate(t:
/// u)`. The instance is made at the call's site, then the constructor's in
/// the body: `d/made[0,0]`.
#[test]
fn a_value_made_behind_a_named_function_answers_as_the_constructor_form() {
    let output = accepted(&format!(
        "{PLATE}fn mk(v : Length) -> Plate {{ Plate(t: v) }}\n\
         fn twice(v : Length) -> Plate {{ let q = v * 2; Plate(t: q) }}\n\
         structure def AsmN {{ let u : Length = auto   constraint u == 20mm   \
         let d = mk(u)   constraint d.t <= 30mm   constraint d.w >= 2mm }}\n\
         structure def AsmL {{ let u : Length = auto   constraint u == 20mm   \
         let d = twice(u)   constraint d.t <= 30mm   constraint d.w >= 2mm }}\n"
    ));
    for definition in ["AsmN", "AsmL"] {
        let u = reach(affects(&output, definition), &member("u"));
        assert_eq!(u.constraints, constraints(&[0, 1]), "{definition}");
        let d = inputs_at(u, &[step("d"), made(&[0, 0])]);
        assert_eq!(input_names(d), vec!["t"], "{definition}");
        assert!(d.constraints.is_empty(), "{definition}");
    }
}

/// The nearest form of instance-made-through-function-value-taken-whole
/// that compiles: a built-in applying a lambda. Everything the units read
/// counts, and the instances they make are reached whole.
#[test]
fn instances_made_through_a_function_value_are_reached_whole() {
    let output = accepted(&format!(
        "{PLATE}structure def AsmF {{ let u : Length = auto   constraint u == 20mm   \
         let f = |i : Int| Plate(t: u + i * 1mm)   let ps = generate(2, f) }}\n"
    ));
    let u = reach(affects(&output, "AsmF"), &member("u"));
    assert_eq!(u.constraints, constraints(&[0]));
    assert_eq!(below(u, &[step("f")]), Some(&Reached::Whole), "{u:#?}");
    assert_eq!(below(u, &[step("ps")]), Some(&Reached::Whole), "{u:#?}");
}

/// owner-fault-independent-of-unknown-does-not-count.
#[test]
fn a_constraint_the_unknown_cannot_affect_is_not_reached() {
    let output = accepted(
        "structure def Asm { param w : Length = 1mm   constraint w >= 2mm   \
         let x : Length = auto   constraint x == 20mm }\n",
    );
    let asm = affects(&output, "Asm");
    assert_eq!(reach(asm, &member("x")).constraints, constraints(&[1]));
    assert_eq!(reach(asm, &member("w")).constraints, constraints(&[0]));
}

/// guard-the-unknown-controls-removes-a-broken-part: `x` decides whether
/// `fan` exists, so it reaches `fan` whole.
#[test]
fn an_unknown_in_a_subs_guard_reaches_it_whole() {
    let output = accepted(
        "structure def Fan { param w : Length = 1mm   constraint w >= 2mm }\n\
         structure def Asm { let x : Length = auto   constraint x >= 1mm   \
         constraint x <= 20mm   minimize x   sub fan : Fan where x < 10mm }\n",
    );
    let x = reach(affects(&output, "Asm"), &member("x"));
    assert_eq!(x.constraints, constraints(&[0, 1]));
    assert_eq!(below(x, &[step("fan")]), Some(&Reached::Whole));
}

/// A count: every element of `vents` is reached whole by `n`.
#[test]
fn a_count_reaches_every_element_whole() {
    let output = accepted(
        "structure def Vent { param w : Length = 2mm   constraint w >= 1mm }\n\
         structure def Asm { param n : Int = 2   sub vents : List<Vent>   \
         constraint vents.count == n }\n",
    );
    let n = reach(affects(&output, "Asm"), &member("n"));
    assert!(n.constraints.is_empty(), "a count gives no verdict");
    assert_eq!(below(n, &[step("vents")]), Some(&Reached::Whole));
}

/// A constraint in an alternative counts for each source its guard or its
/// body reads, and where it has no unit (memory fcd24aaa) for every source
/// of its table.
#[test]
fn a_constraint_in_an_else_branch_is_affected_by_every_own_unknown() {
    let output = accepted(
        "structure def Asm { let x : Length = auto   let y : Length = auto   \
         where x > 1mm { constraint y >= 1mm } else { constraint y <= 5mm } }\n",
    );
    let asm = affects(&output, "Asm");
    assert_eq!(reach(asm, &member("x")).constraints, constraints(&[0, 1]));
    assert_eq!(reach(asm, &member("y")).constraints, constraints(&[0, 1]));
}

/// A sub's `len = auto` reaches the child's input `len`, which the child's
/// own constraint reads.
#[test]
fn a_subs_auto_argument_reaches_its_input() {
    let output = accepted(&format!(
        "{BEAM}structure def Holder {{ sub a : Beam {{ len = auto }} }}\n"
    ));
    let site = auto(
        anchored_at("a"),
        vec![AutoSiteSegment::Argument(name("len"))],
    );
    let len = reach(affects(&output, "Holder"), &site);
    let a = inputs_at(len, &[step("a")]);
    assert_eq!(input_names(a), vec!["len"]);
    assert_eq!(a.constraints, constraints(&[0]));
    let beam = affects(&output, "Beam");
    assert_eq!(reach(beam, &member("len")).constraints, constraints(&[0]));
    assert_eq!(reach(beam, &member("k")).constraints, constraints(&[0]));
}

/// solve-sources/auto-reach-conn-free-connect-param: a connector's `gain =
/// auto` reaches the connector's input `gain`.
#[test]
fn a_connectors_auto_argument_reaches_its_input() {
    let output = accepted(
        "trait Signal {}\n\
         structure ConnAuto { param gain : Length = auto   constraint self.gain == 10mm }\n\
         structure E { port a : out Signal {}   port b : in Signal {}   \
         connect a -> b : ConnAuto { gain = auto } }\n",
    );
    let site = auto(
        AutoAnchor::Connect(0),
        vec![AutoSiteSegment::Argument(name("gain"))],
    );
    let gain = reach(affects(&output, "E"), &site);
    let connector = inputs_at(gain, &[PathStep::Connect(0)]);
    assert_eq!(input_names(connector), vec!["gain"]);
    assert_eq!(connector.constraints, constraints(&[0]));
}

/// A braces constraint reading a writer name is reached from that name, in
/// the braces table and, one level below, from the writer's own table; and
/// a parameter given by an argument is a source reaching the child's input.
#[test]
fn a_braces_constraint_is_reached_from_the_writer_name_it_reads() {
    let output = accepted(&format!(
        "{BEAM}structure def Top {{ param s : Length = 3mm   param g : Length = 2mm   \
         sub a : Beam {{ len = g   constraint len <= self.s }} }}\n"
    ));
    let braces = braces_affects(&output, "Top", "a");
    assert_eq!(
        reach(braces, &Source::Writer(writer("s"))).constraints,
        constraints(&[0])
    );
    assert_eq!(reach(braces, &member("len")).constraints, constraints(&[0]));
    let top = affects(&output, "Top");
    let s = inputs_at(reach(top, &member("s")), &[step("a")]);
    assert!(s.inputs.is_empty(), "`s` gives `a` no argument");
    assert_eq!(s.writer, vec![writer("s")]);
    assert_eq!(s.braces_constraints, constraints(&[0]));
    let g = inputs_at(reach(top, &member("g")), &[step("a")]);
    assert_eq!(input_names(g), vec!["len"]);
    assert_eq!(g.constraints, constraints(&[0]));
    assert_eq!(
        g.braces_constraints,
        constraints(&[0]),
        "the braces constraint reads `len`"
    );
}

/// The writer's reads the braces table `braces` lists, in its order.
fn writer_reads(braces: &TableAffects) -> Vec<&WriterRead> {
    braces
        .sources
        .iter()
        .filter_map(|held| match &held.source {
            Source::Writer(read) => Some(read),
            _ => None,
        })
        .collect()
}

/// Braces that read a member of another sub of their writer name it by its
/// path, whichever of a constraint and an objective's term reads it: what
/// can affect that member reaches the instance the braces are written for,
/// and what can affect another member of the same sub does not (#13156).
#[test]
fn a_braces_read_of_a_siblings_member_is_named_by_that_member() {
    let output = accepted(
        "structure def Leaf { param t : Length = 1mm   param v : Length = 1mm }\n\
         structure def Top { param u : Length = auto   param x : Length = auto   \
         constraint u >= 1mm   constraint x >= 1mm   sub leaf : Leaf { t = u   v = x }   \
         sub f : Leaf { constraint self.leaf.t <= 20mm }   \
         sub g : Leaf { maximize self.leaf.v * self.u } }\n",
    );
    let top = affects(&output, "Top");
    let (u, x) = (reach(top, &member("u")), reach(top, &member("x")));
    let (leaf_t, leaf_v) = (
        writer_below("leaf", None, "t"),
        writer_below("leaf", None, "v"),
    );

    let f = braces_affects(&output, "Top", "f");
    assert_eq!(writer_reads(f), vec![&leaf_t]);
    assert_eq!(
        reach(f, &Source::Writer(leaf_t.clone())).constraints,
        constraints(&[0])
    );
    assert_eq!(
        *inputs_at(u, &[step("f")]),
        InputsReached {
            writer: vec![leaf_t],
            braces_constraints: constraints(&[0]),
            ..InputsReached::default()
        }
    );
    assert_eq!(below(x, &[step("f")]), None, "`x` gives `leaf.v` alone");

    let g = braces_affects(&output, "Top", "g");
    assert_eq!(writer_reads(g), vec![&writer("u"), &leaf_v]);
    let [objective] = g.objectives.as_slice() else {
        panic!("`g`'s braces write one objective: {g:#?}");
    };
    let [term] = objective.terms.as_slice() else {
        panic!("a product is one term: {objective:#?}");
    };
    assert_eq!(
        term.sources,
        [Source::Writer(writer("u")), Source::Writer(leaf_v.clone())]
    );
    for (unknown, read) in [(x, leaf_v), (u, writer("u"))] {
        assert_eq!(
            *inputs_at(unknown, &[step("g")]),
            InputsReached {
                writer: vec![read],
                ..InputsReached::default()
            }
        );
    }
}

/// A keyed entry's member is named with its key, so what is given to
/// another entry does not reach it. A forall block in the braces reads the
/// collection, for which entries it has, and the member it names of each.
#[test]
fn a_braces_read_of_a_keyed_sibling_is_named_with_its_key() {
    let output = accepted(
        "structure def Leaf { param t : Length = 1mm }\n\
         structure def Top { param u : Length = auto   constraint u >= 1mm   \
         sub xs : Keyed<Leaf> { \"a\" => { t = u } \"b\" => { t = 2mm } }   \
         sub f : Leaf { constraint self.xs[\"a\"].t <= 20mm }   \
         sub g : Leaf { constraint self.xs[\"b\"].t <= 20mm }   \
         sub h : Leaf { forall e in self.xs: constraint e.t <= 20mm } }\n",
    );
    let u = reach(affects(&output, "Top"), &member("u"));
    let reads = |sub: &str| {
        let braces = braces_affects(&output, "Top", sub);
        writer_reads(braces)
            .into_iter()
            .cloned()
            .collect::<Vec<_>>()
    };
    let of_a = writer_below("xs", Some("a"), "t");
    assert_eq!(of_a.text(), "xs[\"a\"].t");
    assert_eq!(reads("f"), vec![of_a.clone()]);
    assert_eq!(inputs_at(u, &[step("f")]).writer, vec![of_a.clone()]);
    assert_eq!(reads("g"), [writer_below("xs", Some("b"), "t")]);
    assert_eq!(
        below(u, &[step("g")]),
        None,
        "`u` gives the entry `a` alone"
    );
    assert_eq!(
        reads("h"),
        [
            writer("xs"),
            of_a.clone(),
            writer_below("xs", Some("b"), "t")
        ]
    );
    let h = inputs_at(u, &[step("h")]);
    assert_eq!(h.writer, [of_a]);
    assert_eq!(
        h.braces_constraints,
        [on(0, "a")],
        "`u` gives the entry `a` alone"
    );
}

/// A sub or a keyed entry that braces read as a value, a function's argument,
/// is named as one, and a collection read so, what `.count` counts, by the
/// value of each entry beside which entries it has. What can affect the value
/// is what can affect a parameter of it, or a value it is handed by path: an
/// unknown that reaches another member alone does not (#13156).
#[test]
fn a_braces_read_of_an_instance_as_a_value_is_affected_by_its_parameters() {
    let output = accepted(
        "structure def Leaf { param t : Length = 1mm   pub let x : Length = auto }\n\
         structure def Mid { sub leaf : Leaf }\n\
         fn t_of(leaf : Leaf) -> Length { leaf.t }\n\
         structure def Top { param u : Length = auto   param v : Length = auto   \
         constraint u >= 1mm   constraint v >= 1mm   \
         sub leaf : Leaf { t = u   constraint x >= self.v }   \
         sub mid : Mid { leaf.t = u }   \
         sub xs : Keyed<Leaf> { \"a\" => { t = u } \"b\" => { t = 2mm } }   \
         sub f : Leaf { constraint t_of(self.leaf) <= 20mm }   \
         sub g : Leaf { constraint t_of(self.xs[\"a\"]) <= 20mm }   \
         sub h : Leaf { constraint self.xs.count >= 1 }   \
         sub i : Leaf { constraint t_of(self.mid.leaf) <= 20mm } }\n",
    );
    let top = affects(&output, "Top");
    let (u, v) = (reach(top, &member("u")), reach(top, &member("v")));
    let (a, b) = (writer_value("xs", Some("a")), writer_value("xs", Some("b")));
    assert_eq!(a.text(), "xs[\"a\"]");
    let of_mid = WriterRead::as_value(vec![(name("mid"), None), (name("leaf"), None)]);
    assert_eq!(of_mid.text(), "mid.leaf");
    for (sub, read, reached) in [
        (
            "f",
            vec![writer_value("leaf", None)],
            vec![writer_value("leaf", None)],
        ),
        ("g", vec![a.clone()], vec![a.clone()]),
        ("h", vec![writer("xs"), a.clone(), b], vec![a]),
        ("i", vec![of_mid.clone()], vec![of_mid]),
    ] {
        let braces = braces_affects(&output, "Top", sub);
        assert_eq!(
            writer_reads(braces),
            read.iter().collect::<Vec<_>>(),
            "`{sub}`'s reads"
        );
        assert_eq!(
            *inputs_at(u, &[step(sub)]),
            InputsReached {
                writer: reached,
                braces_constraints: constraints(&[0]),
                ..InputsReached::default()
            },
            "`u` reaches `{sub}`"
        );
        assert_eq!(below(v, &[step(sub)]), None, "`v` gives no parameter");
    }
}

/// A read of the writer that comes back to the instance the braces are written
/// for is a read of that instance: by its name, by its entry's key, as a value,
/// or among the entries of its collection. It is no read of the writer (#13156).
#[test]
fn a_braces_read_that_comes_back_to_its_own_instance_is_of_that_instance() {
    let output = accepted(
        "structure def Leaf { param t : Length = 1mm   param v : Length = 1mm }\n\
         fn t_of(leaf : Leaf) -> Length { leaf.t }\n\
         structure def Top { sub f : Leaf { constraint self.f.t <= 20mm   \
         constraint t_of(self.f) <= 20mm   minimize self.f.v } }\n",
    );
    let f = braces_affects(&output, "Top", "f");
    assert_eq!(writer_reads(f), Vec::<&WriterRead>::new());
    assert_eq!(reach(f, &member("t")).constraints, constraints(&[0, 1]));
    assert_eq!(reach(f, &member("v")).constraints, constraints(&[1]));
    let [objective] = f.objectives.as_slice() else {
        panic!("`f`'s braces write one objective: {f:#?}");
    };
    assert_eq!(objective.terms[0].sources, sources(&["v"]));
    assert_eq!(objective.reads_directly, sources(&["v"]));
}

/// The value of an instance also carries what it is handed by path, as the
/// parameter at the end of the path answers it. So what is handed can affect
/// the value, and so can what decides whether a sub on the path is there, here
/// an unknown of the instance that `v` bounds. Neither bears on the value of
/// `plain`, another instance of the definition, which is handed nothing
/// (#13156).
#[test]
fn a_value_is_affected_by_what_the_instance_is_handed_by_path() {
    let output = accepted(
        "structure def Leaf { param t : Length = 1mm }\n\
         structure def Mid { param p : Length = 1mm   pub let x : Length = auto   \
         constraint x >= 1mm   sub leaf : Leaf where x > 5mm }\n\
         fn p_of(mid : Mid) -> Length { mid.p }\n\
         structure def Top { param u : Length = auto   param v : Length = auto   \
         constraint u >= 1mm   constraint v >= 1mm   \
         sub mid : Mid { leaf.t = u   constraint x >= self.v }   \
         sub f : Leaf { constraint p_of(self.mid) <= 20mm }   \
         sub plain : Mid { constraint x >= self.v }   \
         sub g : Leaf { constraint p_of(self.plain) <= 20mm } }\n",
    );
    let top = affects(&output, "Top");
    for source in ["u", "v"] {
        assert_eq!(
            below(reach(top, &member(source)), &[step("g")]),
            None,
            "`{source}`"
        );
        let reached = inputs_at(reach(top, &member(source)), &[step("f")]);
        assert_eq!(reached.writer, [writer_value("mid", None)], "`{source}`");
        assert_eq!(reached.braces_constraints, constraints(&[0]), "`{source}`");
    }
}

/// A structural query that braces ask of an instance reads what everything
/// inside it follows from: its parameters and unknowns, the `auto`s it writes
/// for the instances below it, and what it is handed by path (#13156).
#[test]
fn a_braces_query_of_the_writer_reads_what_its_inside_follows_from() {
    let output = accepted(
        "structure def Leaf { param t : Length = 1mm }\n\
         structure def Mid { param p : Length = 1mm   let q = p * 2   \
         sub leaf : Leaf   sub given : Leaf { t = auto }   \
         sub other : Leaf { constraint self.children.count >= 1 } }\n\
         structure def Top { sub m : Mid { leaf.t = 2mm } }\n",
    );
    assert_eq!(
        writer_reads(braces_affects(&output, "Mid", "other")),
        [
            &writer("p"),
            &writer_below("leaf", None, "t"),
            &writer_below("given", None, "t"),
        ]
    );
}

/// A constructor `auto` that rule F anchors is a source of its own, reaching
/// the made instance's input and what reads the member it gives.
#[test]
fn a_constructor_auto_reaches_what_reads_the_member_it_gives() {
    let output = accepted(&format!(
        "{PLATE}structure def AsmC {{ let g = Plate(t: auto)   constraint g.t <= 3mm   \
         constraint g.w >= 1mm }}\n"
    ));
    let site = auto(
        anchored_at("g"),
        vec![
            AutoSiteSegment::Chain(CallChain::new(vec![0]).expect("a chain")),
            AutoSiteSegment::Argument(name("t")),
        ],
    );
    let t = reach(affects(&output, "AsmC"), &site);
    assert_eq!(t.constraints, constraints(&[0]));
    let g = inputs_at(t, &[step("g"), made(&[0])]);
    assert_eq!(input_names(g), vec!["t"]);
}

/// A constructor `auto` inside an expression that is not the call itself
/// (`or-operand-constructor-call-makes-instance`'s `f3`,
/// `two-autos-in-one-expression-two-unknowns`' `both`) is a source of what
/// the member makes: the pass sees no constructor at the member's root, so
/// it reaches every instance at or below the member whole, and the made
/// plate's constraints count for it.
#[test]
fn a_constructor_auto_inside_an_expression_reaches_the_members_instances_whole() {
    let output = accepted(
        "structure def Plate { param t : Length   constraint t >= 3mm   \
         pub let ok = t >= 3mm }\n\
         structure def Lo { param t : Length   constraint t >= 1mm }\n\
         structure def Asm { param quick : Bool = true   \
         let f3 = quick or Plate(t: auto).ok   \
         let both = Lo(t: auto).t + Lo(t: auto).t }\n",
    );
    let asm = affects(&output, "Asm");
    let site = |anchor: &str, call: u64| {
        auto(
            anchored_at(anchor),
            vec![
                AutoSiteSegment::Chain(CallChain::new(vec![call]).expect("a chain")),
                AutoSiteSegment::Argument(name("t")),
            ],
        )
    };
    let f3 = reach(asm, &site("f3", 0));
    assert_eq!(below(f3, &[step("f3")]), Some(&Reached::Whole), "{f3:#?}");
    for call in [0, 1] {
        let both = reach(asm, &site("both", call));
        assert_eq!(
            below(both, &[step("both")]),
            Some(&Reached::Whole),
            "{both:#?}"
        );
    }
}

// The deep summaries a problem cannot read from its children (step-9):
// what an unknown's own solve is given, the ties among a definition's
// inputs at any depth, each objective's terms and what it reads directly,
// each guard's sources, and what each written argument reads of unknowns.

fn sources(list: &[&str]) -> Vec<Source> {
    list.iter().map(|text| member(text)).collect()
}

/// The sources of `list` as a set, for an order-free comparison.
fn set(list: &[Source]) -> std::collections::HashSet<&Source> {
    list.iter().collect()
}

fn names(names: &crate::names::Names) -> Vec<&str> {
    names.iter().map(PathName::as_str).collect()
}

/// owner-constraint-on-child-decision-counts: `Beam`'s `k` is decided by
/// its own solve, which is given `len`; so `Asm`'s `u`, given as `len`,
/// affects `self.a.k <= 40mm` (its constraint 2) through that solve. An
/// objective of the owner that reads `a.k` is affected by `u` the same way,
/// but does not read it directly.
#[test]
fn an_unknown_reads_what_a_childs_solve_decides_through_that_solve() {
    let output = accepted(&format!(
        "{BEAM}structure def Asm {{ let u : Length = auto   constraint u >= 1mm   \
         constraint u <= 99mm   minimize u   sub a : Beam {{ len = u }}   \
         constraint self.a.k <= 40mm }}\n\
         structure def AsmK {{ let u : Length = auto   sub a : Beam {{ len = u }}   \
         minimize self.a.k }}\n"
    ));
    let u = reach(affects(&output, "Asm"), &member("u"));
    assert_eq!(u.constraints, constraints(&[0, 1, 2]));
    let asm_k = affects(&output, "AsmK");
    assert_eq!(asm_k.objectives.len(), 1);
    let objective = &asm_k.objectives[0];
    assert_eq!(objective.terms.len(), 1);
    assert_eq!(objective.terms[0].sources, sources(&["u"]));
    assert!(
        objective.reads_directly.is_empty(),
        "`u` reaches `a.k` only through `a`'s solve: {objective:#?}"
    );
}

/// part-objective-flat-in-a-taken-unknown-leaves-it-to-the-default: the
/// beam's `minimize k` reads `k` directly, and `len` only through the
/// beam's own solve. An input reaches every constraint its solve's unknowns
/// read, so the use site's `auto` given as `len` reaches both of the beam's
/// constraints.
#[test]
fn an_input_reaches_what_the_solve_it_is_given_to_decides() {
    let output = accepted(
        "structure def Beam2 { param len : Length   param k : Length = auto   \
         constraint k >= 0mm   constraint k <= len   minimize k }\n\
         structure def AsmB { sub a : Beam2 { len = auto }   \
         constraint self.a.len >= 10mm   constraint self.a.len <= 100mm }\n",
    );
    let beam = affects(&output, "Beam2");
    assert_eq!(beam.objectives.len(), 1);
    assert_eq!(beam.objectives[0].reads_directly, sources(&["k"]));
    assert_eq!(beam.objectives[0].terms.len(), 1);
    assert_eq!(beam.objectives[0].terms[0].sources, sources(&["k"]));
    assert_eq!(
        reach(beam, &member("len")).constraints,
        constraints(&[0, 1])
    );
    let site = auto(
        anchored_at("a"),
        vec![AutoSiteSegment::Argument(name("len"))],
    );
    let len = reach(affects(&output, "AsmB"), &site);
    assert_eq!(len.constraints, constraints(&[0, 1]));
    let a = inputs_at(len, &[step("a")]);
    assert_eq!(input_names(a), vec!["len"]);
    assert_eq!(a.constraints, constraints(&[0, 1]));
}

/// Ties among a definition's inputs, at any depth, as the owner one level
/// up records them: `Pair`'s constraint reads `p` and `q` together; `Mid`
/// gives them `a` and `b`, so `Mid` ties `a` with `b`; `Top2` gives those
/// `r` and `s`, two levels up, so `Top2` ties `r` with `s`. An input a link
/// reads with no other is a class of its own.
#[test]
fn inputs_a_link_inside_reads_together_are_tied_at_any_depth() {
    let output = accepted(
        "structure def Pair { param p : Length   param q : Length   param c : Length = 1mm   \
         constraint p + q <= 10mm   constraint c >= 0mm }\n\
         structure def Mid { param a : Length   param b : Length   \
         sub x : Pair { p = a   q = b } }\n\
         structure def Top2 { param r : Length   param s : Length   param z : Length = 2mm   \
         sub m : Mid { a = r   b = s }   constraint z >= 1mm }\n\
         structure def Top3 { sub t : Top2 { r = 1mm   s = 2mm } }\n",
    );
    let ties = |definition: &str, sub: &str| -> Vec<Vec<String>> {
        let owner = affects(&output, definition);
        owner
            .below_ties
            .iter()
            .find(|below| below.steps == [step(sub)])
            .unwrap_or_else(|| panic!("`{definition}` records `{sub}`'s classes: {owner:#?}"))
            .classes
            .iter()
            .map(|class| {
                names(&class.inputs)
                    .into_iter()
                    .map(str::to_owned)
                    .collect()
            })
            .collect()
    };
    assert_eq!(ties("Mid", "x"), vec![vec!["c"], vec!["p", "q"]]);
    assert_eq!(ties("Top2", "m"), vec![vec!["a", "b"]]);
    assert_eq!(ties("Top3", "t"), vec![vec!["r", "s"], vec!["z"]]);
}

/// A term of an objective in a sub's braces is under what decides whether the
/// sub is there (#13156), as a term of the table's own is under its guards: so
/// it ties `p`, which it reads, with `r`, which the sub's guard reads, and an
/// owner one level up sees the two in one class.
#[test]
fn a_braces_objective_is_affected_by_what_decides_whether_its_sub_is_there() {
    let output = accepted(
        "structure def Plain { param t : Length = 1mm }\n\
         structure def Mid { param p : Length = 1mm   param r : Length = 1mm   \
         sub other : Plain where self.r > 5mm { maximize self.p } }\n\
         structure def Top { sub m : Mid { p = 6mm   r = 6mm } }\n",
    );
    let below: Vec<_> = affects(&output, "Mid")
        .instances_below
        .iter()
        .map(|below| (below.steps.clone(), below.braces_objectives.clone()))
        .collect();
    assert_eq!(
        below,
        vec![(
            vec![step("other")],
            vec![BracesObjective {
                declaration: 0,
                number: 0,
                terms: vec![sources(&["p", "r"])]
            }]
        )]
    );
    let classes: Vec<Vec<&str>> = affects(&output, "Top")
        .below_ties
        .iter()
        .flat_map(|below| &below.classes)
        .map(|class| names(&class.inputs))
        .collect();
    assert_eq!(classes, vec![vec!["p", "r"]]);
}

/// The objectives a definition writes in braces are listed on the instance
/// they are written for, one entry per objective in table order, each as its
/// terms in the definition's own terms (leaf ψ₅ #12089).
#[test]
fn braces_objectives_are_recorded_line_by_line() {
    let output = accepted(
        "structure def Plain { param t : Length = 1mm }\n\
         structure def Mid { param p : Length = 1mm   param r : Length = 1mm\n\
         sub one : Plain { maximize self.p + self.r   minimize self.r }\n\
         sub two : Plain   sub three : Plain { minimize self.p } }\n",
    );
    let recorded: Vec<_> = affects(&output, "Mid")
        .instances_below
        .iter()
        .map(|below| (below.steps.clone(), below.braces_objectives.clone()))
        .collect();
    assert_eq!(
        recorded,
        vec![
            (
                vec![step("one")],
                vec![
                    BracesObjective {
                        declaration: 0,
                        number: 0,
                        terms: vec![sources(&["p"]), sources(&["r"])]
                    },
                    BracesObjective {
                        declaration: 0,
                        number: 1,
                        terms: vec![sources(&["r"])]
                    },
                ]
            ),
            (vec![step("two")], vec![]),
            (
                vec![step("three")],
                vec![BracesObjective {
                    declaration: 0,
                    number: 0,
                    terms: vec![sources(&["p"])]
                }]
            ),
        ]
    );
}

/// What an instance below's own solves are given of what its braces read of
/// the writer (#13156): each read of a constraint, whether or not it counts
/// for an unknown of the instance, and each read of an objective's term that
/// reads one too. An instance with no unknown has no solve, and is not listed.
#[test]
fn an_instance_below_records_what_its_braces_give_its_own_solves() {
    let output = accepted(
        "structure def Plain { param t : Length = 1mm }\n\
         structure def Solved { param t : Length = 1mm   param w : Length = auto }\n\
         structure def Mid { param a : Length   param b : Length   param c : Length   \
         param d : Length   \
         sub x : Plain { constraint self.a <= 8mm }   \
         sub y : Solved { constraint self.a <= 8mm   constraint w <= self.b   \
         maximize self.c * w   maximize self.d } }\n",
    );
    let given: Vec<(Vec<PathStep>, Vec<String>)> = affects(&output, "Mid")
        .below_given
        .iter()
        .map(|below| {
            let reads = below.reads.iter().map(WriterRead::text).collect();
            (below.steps.clone(), reads)
        })
        .collect();
    let read = ["a", "b", "c"].map(str::to_owned).to_vec();
    assert_eq!(given, vec![(vec![step("y")], read)]);
}

/// Each instance below records its inputs' tie classes, a class of one
/// included, so that an owner's unknowns written into two inputs some link
/// inside reads together are seen to share it: `OwnerM` writes `u` and `v`
/// into `Mid`'s `a` and `b`, which `Pair`'s constraint reads together.
#[test]
fn an_instance_below_records_its_inputs_tie_classes() {
    let output = accepted(
        "structure def Pair { param p : Length   param q : Length = 1mm   \
         param c : Length = 1mm   constraint p + q <= 10mm   constraint c >= 0mm }\n\
         structure def Mid { param a : Length   param b : Length   \
         sub x : Pair { p = a   q = b } }\n\
         structure def OwnerM { let u : Length = auto   let v : Length = auto   \
         sub m : Mid { a = u   b = v } }\n",
    );
    let owner = affects(&output, "OwnerM");
    let classes: Vec<(Vec<PathStep>, Vec<Vec<&str>>)> = owner
        .below_ties
        .iter()
        .map(|below| {
            (
                below.steps.clone(),
                below
                    .classes
                    .iter()
                    .map(|class| names(&class.inputs))
                    .collect(),
            )
        })
        .collect();
    assert_eq!(classes, vec![(vec![step("m")], vec![vec!["a", "b"]])]);
    let at_m = |unknown: &str| input_names(inputs_at(reach(owner, &member(unknown)), &[step("m")]));
    assert_eq!(at_m("u"), vec!["a"]);
    assert_eq!(at_m("v"), vec!["b"]);
}

/// objective-that-ties-claimed-unknowns-leaves-each-not-unique: each rib's
/// thickness reaches `minimize` through the rib's `pub let mass`, a
/// parameter given by the use site's `auto`, so it is read directly; the
/// objective has one term per rib, each affected by that rib's `auto` only.
#[test]
fn an_objective_reads_directly_through_a_childs_pub_let() {
    let output = accepted(
        "structure def Rib { param t : Length = auto   constraint t >= 2mm   \
         constraint t <= 10mm   pub let mass = t * 2 }\n\
         structure def AsmRibs { sub r1 : Rib { t = auto }   sub r2 : Rib { t = auto }   \
         sub r3 : Rib { t = auto }   \
         constraint self.r1.t + self.r2.t + self.r3.t >= 21mm   \
         minimize self.r1.mass + self.r2.mass + self.r3.mass }\n",
    );
    let rib = |sub: &str| auto(anchored_at(sub), vec![AutoSiteSegment::Argument(name("t"))]);
    let asm = affects(&output, "AsmRibs");
    assert_eq!(asm.objectives.len(), 1);
    let objective = &asm.objectives[0];
    assert_eq!(
        set(&objective.reads_directly),
        set(&[rib("r1"), rib("r2"), rib("r3")])
    );
    let terms: Vec<_> = objective
        .terms
        .iter()
        .map(|term| term.sources.clone())
        .collect();
    assert_eq!(
        terms,
        vec![vec![rib("r1")], vec![rib("r2")], vec![rib("r3")]]
    );
}

/// objective-term-links-only-what-it-reads: a constant factor is
/// distributed over a sum, so `2 * (rail + post)` has two terms, each
/// affected by one unknown; a product is one term affected by both.
#[test]
fn an_objectives_terms_are_split_against_the_owners_unknowns() {
    let body = "param rail : Length = auto   param post : Length = auto   \
                constraint rail >= 5mm   constraint rail <= 3mm   \
                constraint post >= 2mm   constraint post <= 10mm";
    let output = accepted(&format!(
        "structure def FrameScaled {{ {body}   minimize 2 * (rail + post) }}\n\
         structure def FrameProd {{ {body}   minimize rail * post }}\n"
    ));
    let scaled = &affects(&output, "FrameScaled").objectives[0];
    let terms: Vec<_> = scaled.terms.iter().map(|term| &term.sources).collect();
    assert_eq!(terms, vec![&sources(&["rail"]), &sources(&["post"])]);
    assert!(scaled.terms.iter().all(|term| term.term.factors.len() == 1));
    let product = &affects(&output, "FrameProd").objectives[0];
    assert_eq!(product.terms.len(), 1);
    assert_eq!(
        set(&product.terms[0].sources),
        set(&sources(&["rail", "post"]))
    );
    assert_eq!(
        set(&product.reads_directly),
        set(&sources(&["rail", "post"]))
    );
}

/// Each guard of a table, with the sources that can affect it: a sub's
/// guard, a group's, and, in a sub's braces, a guarded argument's, which
/// reads a name of the writer.
#[test]
fn each_guard_records_the_sources_that_can_affect_it() {
    let output = accepted(
        "structure def Fan { param w : Length = 1mm   constraint w >= 2mm }\n\
         structure def Asm { let x : Length = auto   param enabled : Bool = true   \
         constraint x >= 1mm   sub fan : Fan where x < 10mm   \
         where enabled { constraint x <= 20mm }   sub b : Fan { w = 3mm where self.enabled } }\n",
    );
    let asm = table(&output, "Asm");
    let guard_of = |found: &dyn Fn(&crate::member_table::Member) -> bool| {
        asm.iter()
            .find(|member| found(member))
            .and_then(|member| member.guard)
            .expect("the member is guarded")
            .index
    };
    let fan = guard_of(&|member| member.name.as_ref() == Some(&name("fan")));
    let group = guard_of(&|member| !member.branches.is_empty());
    let affects = affects(&output, "Asm");
    assert_eq!(
        affects.guard(fan),
        Some(&sources(&["x"])[..]),
        "{affects:#?}"
    );
    assert_eq!(affects.guard(group), Some(&sources(&["enabled"])[..]));
    let b = asm
        .iter()
        .find(|member| member.name.as_ref() == Some(&name("b")))
        .expect("`b` is declared");
    let argument = b
        .arguments
        .iter()
        .find(|argument| argument.parameter == name("w"))
        .and_then(|argument| argument.guard)
        .expect("`w` is given under a guard");
    let braces = braces_affects(&output, "Asm", "b");
    assert_eq!(
        braces.guard(argument.index),
        Some(&[Source::Writer(writer("enabled"))][..]),
        "{braces:#?}"
    );
}

/// The guard of an argument written in a sub's braces, by name or by path,
/// is recorded in the writer's own table, with what can affect it in the
/// writer's terms however it reads it: itself, through a `let` of the writer
/// or of the braces, through a member of another sub, given or decided by
/// that sub's own solve, through a member given to a keyed entry, or through
/// a parameter the same braces give. A member nothing of the writer reaches
/// records nothing. The braces table records no such list: its `guards` hold
/// the same guard in the sub's terms.
#[test]
fn a_braces_argument_s_guard_is_recorded_in_the_writer_s_terms() {
    let u = || vec![member("u")];
    let x = || {
        vec![auto(
            anchored_at("m"),
            vec![AutoSiteSegment::Argument(name("x"))],
        )]
    };
    for (definition, target) in [("Flat", "t"), ("Deep", "leaf.t")] {
        for (guard, expected) in [
            ("self.u > 5mm", u()),
            ("self.big", u()),
            ("self.q.w > 5mm", u()),
            ("self.r.y > 5mm", u()),
            ("self.xs[\"k\"].w > 5mm", u()),
            ("p > 5mm", u()),
            ("x > 5mm", x()),
            ("self.m.x > 5mm", x()),
            ("own", x()),
            ("self.q.z > 5mm", vec![]),
            ("self.xs[\"k\"].z > 5mm", vec![]),
            ("k > 5mm", vec![]),
        ] {
            let output = accepted(&format!(
                "structure def Leaf {{ param t : Length = 1mm }}\n\
                 structure def Q {{ param w : Length = 1mm   param z : Length = 8mm }}\n\
                 structure def R {{ param i : Length = 1mm   param y : Length = auto   \
                 constraint y == i }}\n\
                 structure def Flat {{ param x : Length = 1mm   param p : Length = 1mm   \
                 param k : Length = 8mm   param t : Length = 1mm }}\n\
                 structure def Deep {{ param x : Length = 1mm   param p : Length = 1mm   \
                 param k : Length = 8mm   sub leaf : Leaf }}\n\
                 structure def Top {{ let u : Length = auto   constraint u >= 1mm   \
                 let big : Bool = u > 5mm   sub q : Q {{ w = self.u }}   \
                 sub r : R {{ i = self.u }}   sub xs : Keyed<Q> {{ \"k\" => {{ w = self.u }} }}   \
                 sub m : {definition} {{ let own : Bool = x > 5mm   \
                 x = auto   p = self.u   {target} = auto where {guard} }} }}\n"
            ));
            assert_eq!(
                affects(&output, "Top").braces_guards,
                [BelowGuards {
                    steps: vec![step("m")],
                    guards: vec![GuardAffects {
                        index: 0,
                        sources: expected,
                    }],
                }],
                "`{target} = auto where {guard}`"
            );
            let braces = braces_affects(&output, "Top", "m");
            assert!(braces.braces_guards.is_empty(), "{braces:#?}");
        }
    }
}

/// What each written argument, and each read of the writer a constraint or an
/// objective of the braces makes, reads of unknowns: the table's own, and one level below those of
/// the instance it reads, with the member it reads through where the read
/// goes deeper (PRD 5.3 item 5, for the report of a loop).
#[test]
fn each_written_argument_records_the_unknowns_it_reads() {
    let output = accepted(
        "structure def Beam { param len : Length   param k : Length = auto   \
         constraint k == 100mm - len   pub let twice = k * 2 }\n\
         structure def Inner { param x : Length = auto   constraint x >= 1mm }\n\
         structure def Outer { sub inner : Inner }\n\
         structure def Loop { let u : Length = auto   constraint u >= 1mm   \
         sub a : Beam { len = u }   sub b : Beam { len = self.a.k }   \
         sub c : Beam { len = self.a.twice }   let w = self.a.k + u   \
         sub d : Beam { len = 3mm   constraint k <= self.w }   sub o : Outer   \
         sub e : Beam { len = self.o.inner.x }   \
         sub f : Beam { len = 3mm   minimize self.w * k }   \
         sub g : Beam { len = 3mm   minimize self.a.k * k } }\n",
    );
    let affects = affects(&output, "Loop");
    let argument = |sub: &str| {
        argument_read(
            affects,
            &WrittenValue::Argument {
                steps: vec![step(sub)],
                parameter: name("len"),
            },
        )
        .unwrap_or_else(|| panic!("`{sub}.len` is recorded: {affects:#?}"))
    };
    let below = |reads: &ArgumentReads| -> Vec<(Vec<PathStep>, Vec<Source>, Vec<PathName>)> {
        reads
            .below
            .iter()
            .map(|read| {
                (
                    read.steps.clone(),
                    read.unknowns.clone(),
                    read.through.clone(),
                )
            })
            .collect()
    };
    let a_k = vec![(vec![step("a")], sources(&["k"]), Vec::new())];
    assert_eq!(argument("a").own, sources(&["u"]));
    assert!(argument("a").below.is_empty());
    assert!(argument("b").own.is_empty());
    assert_eq!(below(argument("b")), a_k);
    assert_eq!(below(argument("c")), a_k, "`twice` reads `a`'s `k`");
    assert!(argument("d").own.is_empty() && argument("d").below.is_empty());
    assert_eq!(
        below(argument("e")),
        vec![(vec![step("o")], Vec::new(), vec![name("inner")])],
        "the read goes deeper, through `o`'s `inner`"
    );
    let read = |sub: &str, read: WriterRead| {
        let steps = vec![step(sub)];
        argument_read(affects, &WrittenValue::Writer { steps, read })
            .unwrap_or_else(|| panic!("what `{sub}`'s braces read is recorded: {affects:#?}"))
    };
    for sub in ["d", "f"] {
        let w = read(sub, writer("w"));
        assert_eq!(w.own, sources(&["u"]), "`{sub}`");
        assert_eq!(below(w), a_k, "`{sub}`");
    }
    let sibling = read("g", writer_below("a", None, "k"));
    assert!(
        sibling.own.is_empty(),
        "`u` reaches `a`'s `k` through its solve alone"
    );
    assert_eq!(below(sibling), a_k);
}

/// The unknowns an argument reads of an instance below are listed in that
/// instance's table order, neither as read nor sorted.
#[test]
fn an_argument_lists_what_it_reads_below_in_that_instances_order() {
    let output = accepted(
        "structure def Wide { pub let z : Int = auto   pub let a : Int = auto   \
         pub let m : Int = auto }\n\
         structure def Part { param w : Int = 1 }\n\
         structure def Asm { let b : Int = auto   sub x : Wide   \
         sub p : Part { w = self.x.m + self.x.a + self.x.z } }\n",
    );
    let affects = affects(&output, "Asm");
    let w = argument_read(
        affects,
        &WrittenValue::Argument {
            steps: vec![step("p")],
            parameter: name("w"),
        },
    )
    .unwrap_or_else(|| panic!("`p.w` is recorded: {affects:#?}"));
    let [read] = w.below.as_slice() else {
        panic!("`p.w` reads one instance below: {:#?}", w.below);
    };
    assert_eq!(read.steps, vec![step("x")]);
    assert_eq!(read.unknowns, sources(&["z", "a", "m"]));
}

/// A recursive definition settles: the fixpoint ends and records its
/// summary. `n` decides whether `next` exists, so it reaches it whole.
#[test]
fn a_recursive_definition_settles() {
    let output = accepted(
        "structure def Chain { param n : Int   sub next : Chain where n > 0 { n = self.n - 1 }   \
         constraint n >= 0 }\n",
    );
    let chain = affects(&output, "Chain");
    let n = reach(chain, &member("n"));
    assert_eq!(n.constraints, constraints(&[0]));
    assert_eq!(below(n, &[step("next")]), Some(&Reached::Whole));
    let next: Vec<Vec<&str>> = chain
        .below_ties
        .iter()
        .find(|below| below.steps == [step("next")])
        .map(|below| {
            below
                .classes
                .iter()
                .map(|class| names(&class.inputs))
                .collect()
        })
        .unwrap_or_default();
    assert_eq!(next, vec![vec!["n"]], "one input ties nothing to another");
    let guard = table(&output, "Chain")
        .iter()
        .find(|member| member.name.as_ref() == Some(&name("next")))
        .and_then(|member| member.guard)
        .expect("`next` is guarded");
    assert_eq!(chain.guard(guard.index), Some(&sources(&["n"])[..]));
}

/// A definition's table lists every instance one level below its
/// instance, whether or not a source reaches it (leaf γ₂ #11837), so that
/// a reader visits every one below an instance reached whole. No source
/// reaches `e`, made with a literal argument. A braces table lists none.
#[test]
fn every_instance_one_level_below_is_listed_whether_or_not_a_source_reaches_it() {
    let output = accepted(
        "structure def Plate { param t : Length = 3mm   constraint t >= 3mm }\n\
         structure def Beam { param len : Length   constraint len >= 1mm }\n\
         structure def Holder { param w : Length = 2mm   let d = Plate(t: w)   \
         let e = Plate(t: 4mm)   sub b = Beam(len: 1mm)   sub xs : List<Plate>   \
         constraint xs.count == 2   let k = 5mm }\n",
    );
    let holder = affects(&output, "Holder");
    let listed: Vec<&Vec<PathStep>> = holder
        .instances_below
        .iter()
        .map(|below| &below.steps)
        .collect();
    let made_at = |steps: &[PathStep], at: &str| {
        matches!(
            steps,
            [PathStep::Member(member), PathStep::Made(_)] if member.as_str() == at
        )
    };
    for at in ["b", "xs"] {
        assert!(
            listed.contains(&&vec![step(at)]),
            "Holder lists [{at}]: {listed:#?}"
        );
    }
    for at in ["d", "e"] {
        assert_eq!(
            listed.iter().filter(|steps| made_at(steps, at)).count(),
            1,
            "Holder lists [{at}, made] once: {listed:#?}"
        );
    }
    for at in ["w", "k"] {
        assert!(
            !listed.iter().any(|steps| steps.first() == Some(&step(at))),
            "Holder lists nothing for `{at}`: {listed:#?}"
        );
    }
    for (index, steps) in listed.iter().enumerate() {
        assert!(
            !listed[..index].contains(steps),
            "Holder lists {steps:?} once: {listed:#?}"
        );
    }
    for held in &holder.sources {
        assert!(
            !held
                .reach
                .below
                .iter()
                .any(|below| made_at(&below.steps, "e")),
            "no source reaches `e`: {held:#?}"
        );
    }

    let braced = accepted(&format!(
        "{BEAM}structure def Top {{ param s : Length = 3mm   param g : Length = 2mm   \
         sub a : Beam {{ len = g   constraint len <= self.s }} }}\n"
    ));
    assert!(
        braces_affects(&braced, "Top", "a")
            .instances_below
            .is_empty(),
        "a braces table lists no instance below"
    );
}

/// The path handed into a definition: through `through`, for `parameter`.
fn handed(through: &[&str], parameter: &str) -> HandedPath {
    HandedPath::new(
        through.iter().map(|hop| name(hop)).collect(),
        name(parameter),
    )
    .expect("a handed path passes through a sub")
}

/// The claim `auto[anchor.hops.parameter]` written on the sub `anchor`.
fn claim(anchor: &str, hops: &[&str], parameter: &str) -> Source {
    auto(
        anchored_at(anchor),
        hops.iter()
            .chain([&parameter])
            .map(|hop| AutoSiteSegment::Argument(name(hop)))
            .collect(),
    )
}

/// Definitions that claim, or hand on, a value by path (leaf ψ₄ #12087).
const CLAIMED: &str = "structure def Leaf { param t : Length = auto   constraint t >= 3mm   \
                       constraint t <= 9mm   pub let mass = t * 2 }\n\
                       structure def Mid { sub leaf : Leaf }\n\
                       structure def Top { sub m : Mid { leaf.t = auto }   minimize \
                       self.m.leaf.mass }\n\
                       structure def MidC { sub leaf : Leaf   constraint self.leaf.t <= 8mm }\n\
                       structure def TopC { sub m : MidC { leaf.t = auto } }\n\
                       structure def TopV { let u : Length = auto   sub m : Mid { leaf.t = \
                       self.u } }\n\
                       structure def TopD { sub m : Mid { leaf.t = auto } }\n\
                       structure def Root { sub top : TopD { m.leaf.t = auto }   constraint \
                       self.top.m.leaf.t >= 7mm }\n\
                       structure def MidWide { param wide : Bool   sub leaf : Leaf where wide }\n\
                       structure def TopG3 { let u : Length = auto   constraint u >= 3mm   \
                       constraint u <= 9mm   sub m : MidWide { wide = self.u > 5mm   leaf.t = \
                       auto }   constraint self.m.leaf.t <= self.u }\n\
                       structure def MidT { param p : Length = 1mm   sub leaf : Leaf   \
                       constraint self.leaf.t + p <= 20mm }\n\
                       structure def TopT { sub mt : MidT { leaf.t = auto } }\n";

/// A definition handed a value by path holds it as a source of its own,
/// which reaches the sub the path passes through as the input it is handed
/// for there: `Mid`'s handed `leaf.t` reaches `leaf`'s `t`, and through it
/// `Leaf`'s two constraints; `MidC`'s also counts its own constraint.
#[test]
fn a_value_handed_by_path_reaches_the_sub_it_passes_through() {
    let output = accepted(CLAIMED);
    let mid = reach(
        affects(&output, "Mid"),
        &Source::Handed(handed(&["leaf"], "t")),
    );
    assert!(mid.constraints.is_empty(), "{mid:#?}");
    let at_leaf = inputs_at(mid, &[step("leaf")]);
    assert_eq!(input_names(at_leaf), vec!["t"]);
    assert!(at_leaf.handed.is_empty(), "{at_leaf:#?}");
    assert_eq!(at_leaf.constraints, constraints(&[0, 1]));
    let mid_c = reach(
        affects(&output, "MidC"),
        &Source::Handed(handed(&["leaf"], "t")),
    );
    assert_eq!(mid_c.constraints, constraints(&[0]));
    assert_eq!(input_names(inputs_at(mid_c, &[step("leaf")])), vec!["t"]);
}

/// A definition is handed a path only where one written on an instance of it
/// would be accepted: every declaration of the hop is a single sub, not
/// `priv`, of a definition with the parameter. `Arms` is handed `leaf.t`
/// through both arms of its `where`; `OneArm` is not, one arm's sub having
/// no `t`.
#[test]
fn a_definition_is_handed_a_path_only_where_the_path_may_pass() {
    let output = accepted(
        "structure def Leaf { param t : Length = 1mm }\n\
         structure def Thick { param t : Length = 2mm }\n\
         structure def Plain { param w : Length = 1mm }\n\
         structure def Mid { sub leaf : Leaf }\n\
         structure def Top { sub m : Mid { leaf.t = 4mm } }\n\
         structure def Arms { param on : Bool = true   where on { sub leaf : Leaf } else { sub \
         leaf : Thick } }\n\
         structure def OneArm { param on : Bool = true   where on { sub leaf : Leaf } else { sub \
         leaf : Plain } }\n\
         structure def Hidden { priv sub leaf : Leaf }\n\
         structure def Listed { sub leaf : List<Leaf>   constraint leaf.count == 2 }\n\
         structure def Held { pub let leaf = Leaf() }\n\
         structure def Without { sub other : Leaf }\n",
    );
    let holds = |definition: &str| {
        affects(&output, definition)
            .sources
            .iter()
            .any(|held| matches!(held.source, Source::Handed(_)))
    };
    for (definition, handed) in [
        ("Mid", true),
        ("Arms", true),
        ("OneArm", false),
        ("Hidden", false),
        ("Listed", false),
        ("Held", false),
        ("Without", false),
        ("Top", false),
    ] {
        assert_eq!(holds(definition), handed, "`{definition}`");
    }
}

/// A claim reaches the sub its braces are written on through the handed
/// input its path continues as there, and nothing deeper is named in the
/// claimer's own table; the claimer's objective reads it through that
/// input, by any route and directly.
#[test]
fn a_claim_reaches_its_sub_through_a_handed_input() {
    let output = accepted(CLAIMED);
    let top = affects(&output, "Top");
    let claimed = reach(top, &claim("m", &["leaf"], "t"));
    assert_eq!(claimed.below.len(), 1, "{claimed:#?}");
    let at_m = inputs_at(claimed, &[step("m")]);
    assert!(at_m.inputs.is_empty(), "{at_m:#?}");
    assert_eq!(at_m.handed, vec![handed(&["leaf"], "t")]);
    assert!(
        at_m.constraints.is_empty(),
        "`Mid` has no constraint: {at_m:#?}"
    );
    let objective = &top.objectives[0];
    assert!(
        objective.terms[0]
            .sources
            .contains(&claim("m", &["leaf"], "t")),
        "the term `self.m.leaf.mass` holds the claim: {objective:#?}"
    );
    assert!(
        objective
            .reads_directly
            .contains(&claim("m", &["leaf"], "t")),
        "the objective reads the claim directly: {objective:#?}"
    );
}

/// A plain value written by path reaches the sub as the claim does.
#[test]
fn a_value_written_by_path_reaches_its_sub_as_a_claim_does() {
    let output = accepted(CLAIMED);
    let u = inputs_at(reach(affects(&output, "TopV"), &member("u")), &[step("m")]);
    let claimed = inputs_at(
        reach(affects(&output, "Top"), &claim("m", &["leaf"], "t")),
        &[step("m")],
    );
    assert_eq!(u, claimed);
}

/// A claim two levels deep reaches its sub with the handed path one level
/// shorter, and the claimer's constraint on the leaf counts it; the
/// definition in between holds the value it is handed beside its own
/// claim, both reaching its sub as `leaf.t`.
#[test]
fn a_claim_is_followed_one_level_at_a_time() {
    let output = accepted(CLAIMED);
    let root = reach(affects(&output, "Root"), &claim("top", &["m", "leaf"], "t"));
    assert_eq!(root.constraints, constraints(&[0]));
    assert_eq!(
        inputs_at(root, &[step("top")]).handed,
        vec![handed(&["m", "leaf"], "t")]
    );
    let top_d = affects(&output, "TopD");
    for source in [
        Source::Handed(handed(&["m", "leaf"], "t")),
        claim("m", &["leaf"], "t"),
    ] {
        assert_eq!(
            inputs_at(reach(top_d, &source), &[step("m")]).handed,
            vec![handed(&["leaf"], "t")],
            "{source:?}"
        );
    }
}

/// The claim record carries, for each hop's guard test, what can affect
/// that guard in the claimer's terms: `MidWide`'s `wide`, written
/// `self.u > 5mm` by `TopG3`.
#[test]
fn a_claim_s_hop_guard_is_affected_in_the_claimer_s_terms() {
    let output = accepted(CLAIMED);
    let top = affects(&output, "TopG3");
    let site = match claim("m", &["leaf"], "t") {
        Source::Auto(site) => site,
        _ => unreachable!(),
    };
    let record = top
        .claims
        .iter()
        .find(|held| held.site == site)
        .unwrap_or_else(|| panic!("`TopG3` records its claim: {:#?}", top.claims));
    let tests = &record.hops[0].declarations[0];
    assert_eq!(tests.len(), 1, "{record:#?}");
    assert_eq!(tests[0].index, 0);
    assert_eq!(tests[0].sources, vec![member("u")]);
}

/// A handed input and a parameter that a link inside reads together share
/// a tie class: `MidT`'s constraint reads `self.leaf.t + p`.
#[test]
fn a_handed_input_is_tied_as_a_parameter_is() {
    let output = accepted(CLAIMED);
    let owner = affects(&output, "TopT");
    let ties = owner
        .below_ties
        .iter()
        .find(|below| below.steps == [step("mt")])
        .unwrap_or_else(|| panic!("`TopT` records `mt`'s classes: {owner:#?}"));
    let tied = ties
        .classes
        .iter()
        .find(|class| class.inputs.contains("p"))
        .unwrap_or_else(|| panic!("a class holds `p`: {ties:#?}"));
    assert_eq!(tied.handed, vec![handed(&["leaf"], "t")], "{ties:#?}");
}

/// Leaves: one whose constraint reads both its parameters, and one with a
/// parameter a constructor call makes.
const LEAVES: &str = "structure def Leaf { param t : Length = 1mm   param s : Length = 1mm   \
                      constraint t + s <= 9mm }\n\
                      structure def Dims { param w : Length = 1mm }\n\
                      structure def Boxed { param d : Dims = Dims(w: 2mm)   constraint d.w <= \
                      9mm }\n";

/// `body` defined twice, as `definition` with `inner` where the body says
/// INNER, and as `Unwritten` with `instead` there: the definition that
/// writes an argument, and its twin that does not.
fn twins(definition: &str, body: &str, inner: &str, instead: &str) -> String {
    format!(
        "structure def {definition} {{ {} }}\nstructure def Unwritten {{ {} }}\n",
        body.replace("INNER", inner),
        body.replace("INNER", instead)
    )
}

/// Asserts that `definition`, handed `paths`, records all its twin
/// `Unwritten` does, whose record no path changes, and handed nothing
/// records otherwise.
fn assert_as_unwritten(source: &str, definition: &str, paths: &[(&str, bool)]) {
    let output = accepted(source);
    let unwritten = affects(&output, "Unwritten");
    assert_ne!(
        affects(&output, definition),
        unwritten,
        "the argument counts where nothing replaces it\n{source}"
    );
    assert_eq!(
        affects_handed(&output, definition, paths),
        unwritten,
        "what the replaced argument reads feeds nothing\n{source}"
    );
    assert_eq!(affects_handed(&output, "Unwritten", paths), unwritten);
}

/// What an argument by name reads feeds nothing where a path replaces it
/// (#13149): neither the leaf's constraint, nor what reads the parameter
/// back, a constraint, a guard, an objective, a second sub or the guard of an
/// argument in its braces.
#[test]
fn a_definition_handed_a_path_over_its_argument_records_as_if_it_wrote_none() {
    let own = "param a : Length = auto   constraint a >= 4mm   param b : Length = auto   \
               constraint b >= 4mm";
    let top = "structure def Top { sub m : Mid { leaf.t = 1mm   leaf.s = 1mm } }\n";
    for reader in [
        "",
        "constraint self.leaf.t <= 5mm",
        "sub other : Leaf { t = self.leaf.t }",
        "minimize self.leaf.t",
        "constraint a <= 9mm where self.leaf.t > 2mm",
        "sub other : Leaf { t = 3mm where self.leaf.t > 2mm }",
    ] {
        let mid = twins(
            "Mid",
            &format!("{own}   {reader}   sub leaf : Leaf INNER"),
            "{ t = self.a   s = self.b }",
            "",
        );
        assert_as_unwritten(
            &format!("{LEAVES}{mid}{top}"),
            "Mid",
            &[("leaf.t", false), ("leaf.s", false)],
        );
    }
    let one = twins(
        "Mid",
        &format!("{own}   sub leaf : Leaf INNER"),
        "{ t = self.a   s = self.b }",
        "{ s = self.b }",
    );
    assert_as_unwritten(
        &format!("{LEAVES}{one}structure def Top {{ sub m : Mid {{ leaf.t = 1mm }} }}\n"),
        "Mid",
        &[("leaf.t", false)],
    );
}

/// The same of an argument by path under a longer path from further out.
#[test]
fn a_definition_handed_a_longer_path_over_its_own_records_as_if_it_wrote_none() {
    let holder = twins(
        "Holder",
        "param x : Length = auto   constraint x >= 6mm   sub m : Bare INNER",
        "{ leaf.t = self.x }",
        "",
    );
    assert_as_unwritten(
        &format!(
            "{LEAVES}structure def Bare {{ sub leaf : Leaf }}\n{holder}\
             structure def Top {{ sub h : Holder {{ m.leaf.t = 8mm }} }}\n"
        ),
        "Holder",
        &[("m.leaf.t", false)],
    );
}

/// An `auto` in a replaced argument is no source of the record, by name, by
/// path, where the record holds no claim either, or in a constructor call.
#[test]
fn a_replaced_auto_is_no_source() {
    for (body, inner, given, path) in [
        (
            "sub leaf : Leaf INNER",
            "{ t = auto }",
            "leaf.t = 8mm",
            "leaf.t",
        ),
        (
            "sub m : Bare INNER",
            "{ leaf.t = auto }",
            "m.leaf.t = 8mm",
            "m.leaf.t",
        ),
        (
            "sub leaf = Boxed(INNER)",
            "d: Dims(w: auto)",
            "leaf.d = Dims(w: 4mm)",
            "leaf.d",
        ),
    ] {
        let source = format!(
            "{LEAVES}structure def Bare {{ sub leaf : Leaf }}\n{}structure def Top {{ sub m : Mid \
             {{ {given} }} }}\n",
            twins("Mid", body, inner, "")
        );
        assert_as_unwritten(&source, "Mid", &[(path, false)]);
        let output = accepted(&source);
        let replaced = affects_handed(&output, "Mid", &[(path, false)]);
        assert!(
            replaced
                .sources
                .iter()
                .all(|held| !matches!(held.source, Source::Auto(_))),
            "{replaced:#?}"
        );
        assert_eq!(replaced.claims, vec![]);
    }
}

/// One level up, the relation of a definition that hands a path on is over
/// the form that path makes: `a`, given to a parameter only the replaced
/// argument reads, is tied to nothing below.
#[test]
fn what_is_inside_a_sub_is_recorded_in_the_form_it_is_handed() {
    let body = "param p : Length = 1mm   sub leaf : Leaf INNER";
    let top = |name: &str, mid: &str| {
        format!(
            "structure def {name} {{ param a : Length = auto   param b : Length = auto   sub m : \
             {mid} {{ p = self.a   leaf.t = self.b }} }}\n"
        )
    };
    let output = accepted(&format!(
        "{LEAVES}{}{}{}",
        twins("Mid", body, "{ t = self.p }", ""),
        top("Top", "Mid"),
        top("TopUnwritten", "Unwritten")
    ));
    assert_eq!(affects(&output, "Top"), affects(&output, "TopUnwritten"));
}

/// The tie classes of two entries of one keyed collection differ where the
/// paths written for them do.
#[test]
fn two_keyed_entries_are_tied_by_the_paths_each_is_handed() {
    let output = accepted(&format!(
        "{LEAVES}structure def Mid {{ param p : Length = 1mm   sub leaf : Leaf {{ t = self.p }} \
         }}\n\
         structure def Top {{ sub xs : Keyed<Mid> {{ \"a\" => {{ leaf.t = 8mm }} \"b\" => {{ }} \
         }} }}\n"
    ));
    let ties: Vec<Vec<&str>> = affects(&output, "Top")
        .below_ties
        .iter()
        .map(|ties| {
            ties.classes
                .iter()
                .flat_map(|class| names(&class.inputs))
                .collect()
        })
        .collect();
    assert_eq!(ties, [vec![], vec!["p"]], "entry a, then entry b");
}

/// A constraint of the braces a path is written in reads the leaf in the
/// form that path makes.
#[test]
fn a_constraint_of_the_braces_that_write_a_path_reads_the_replaced_parameter() {
    let output = accepted(&format!(
        "{LEAVES}structure def MidA {{ param x : Length = auto   sub leaf : Leaf {{ t = self.x }} \
         }}\n\
         structure def Top {{ sub m : MidA {{ leaf.t = 8mm   constraint leaf.t <= 5mm }} }}\n"
    ));
    assert_eq!(
        reach(braces_affects(&output, "Top", "m"), &member("x")).constraints,
        constraints(&[0])
    );
    let handed = braces_affects_handed(&output, "Top", "m", &[("leaf.t", false)]);
    assert_eq!(reach(handed, &member("x")).constraints, constraints(&[]));
}

/// Under a guard a path replaces nothing: what the argument reads counts
/// still.
#[test]
fn a_path_under_a_guard_leaves_the_argument_feeding() {
    let output = accepted(&format!(
        "{LEAVES}structure def Mid {{ param on : Bool = true   param x : Length = auto   sub leaf \
         : Leaf {{ t = self.x }} }}\n\
         structure def Top {{ sub m : Mid {{ leaf.t = 8mm where on }} }}\n"
    ));
    let guarded = affects_handed(&output, "Mid", &[("leaf.t", true)]);
    assert_eq!(guarded, affects(&output, "Mid"));
    let leaf = inputs_at(reach(guarded, &member("x")), &[step("leaf")]);
    assert_eq!(leaf.constraints, constraints(&[0]));
}

/// The second of two arguments in one braces body (D19) feeds nothing.
#[test]
fn the_second_of_two_arguments_feeds_nothing() {
    let output = accepted(&format!(
        "{LEAVES}structure def Top {{ param x : Length = auto   sub leaf : Leaf {{ t = 8mm   t = \
         self.x }} }}\n"
    ));
    assert_eq!(
        reach(affects(&output, "Top"), &member("x")),
        &Reach::default()
    );
}

/// Nor does the second of two written by path in one braces body.
#[test]
fn the_second_of_two_arguments_by_path_feeds_nothing() {
    let output = accepted(&format!(
        "{LEAVES}structure def Mid {{ sub leaf : Leaf }}\n\
         structure def Top {{ param x : Length = auto   sub m : Mid {{ leaf.t = 8mm   leaf.t = \
         self.x }} }}\n"
    ));
    assert_eq!(
        reach(affects(&output, "Top"), &member("x")),
        &Reach::default()
    );
}

/// Two paths that end at a parameter of one name through different subs are
/// for two targets, so neither replaces the other: what each reads counts.
#[test]
fn two_paths_through_different_subs_both_feed() {
    let output = accepted(&format!(
        "{LEAVES}structure def Pair {{ sub a : Leaf   sub b : Leaf }}\n\
         structure def Top {{ param x : Length = auto   param y : Length = auto   sub m : Pair {{ \
         a.t = self.x   b.t = self.y }} }}\n"
    ));
    let top = affects(&output, "Top");
    for (source, through) in [("x", "a"), ("y", "b")] {
        let at_m = inputs_at(reach(top, &member(source)), &[step("m")]);
        assert_eq!(at_m.handed, [handed(&[through], "t")], "{source}");
    }
}

/// An objective's terms are split once, on the plain form, so every record
/// of a table lists the same terms, whose units a search builds by their
/// position: `self.leaf.t` is no constant factor of the plain form, so the
/// product stays one term where a path makes it one.
#[test]
fn every_record_of_a_table_lists_the_same_terms() {
    let output = accepted(&format!(
        "{LEAVES}structure def Mid {{ param a : Length = auto   param b : Length = auto   param p \
         : Length = auto   minimize self.leaf.t * (a + b)   sub leaf : Leaf {{ t = self.p }} }}\n\
         structure def Top {{ sub m : Mid {{ leaf.t = 8mm   minimize leaf.t * (a + b) }} }}\n"
    ));
    let paths = [("leaf.t", false)];
    for (plain, replaced) in [
        (
            affects(&output, "Mid"),
            affects_handed(&output, "Mid", &paths),
        ),
        (
            braces_affects(&output, "Top", "m"),
            braces_affects_handed(&output, "Top", "m", &paths),
        ),
    ] {
        let read = |affects: &TableAffects| {
            let [objective] = affects.objectives.as_slice() else {
                panic!("one objective: {affects:#?}");
            };
            let [term] = objective.terms.as_slice() else {
                panic!("one term: {objective:#?}");
            };
            (term.term.clone(), term.sources.contains(&member("p")))
        };
        let (term, reads_p) = read(plain);
        assert!(reads_p, "{plain:#?}");
        assert_eq!(read(replaced), (term, false));
    }
}

/// Only a path that replaces an argument makes another record; and a path
/// no record is held for, or that replaces nothing, answers the record held
/// for the rest.
#[test]
fn a_table_holds_a_record_for_each_set_of_paths_that_replace_an_argument() {
    // `Root`'s `m.leaf.t` replaces the claim `TopD` writes, and would that of
    // each definition of the same shape.
    let output = accepted(CLAIMED);
    for (definition, count) in [
        ("Leaf", 0),
        ("Mid", 0),
        ("MidT", 0),
        ("Root", 0),
        ("Top", 1),
        ("TopD", 1),
    ] {
        let records = table(&output, definition).affects_by_handed();
        assert_eq!(records.others().count(), count, "{definition}");
    }
    let output = accepted(&format!(
        "{LEAVES}structure def Mid {{ param x : Length = auto   sub leaf : Leaf {{ t = self.x }} \
         }}\n\
         structure def Top {{ sub m : Mid {{ leaf.t = 8mm }} }}\n"
    ));
    let plain = affects(&output, "Mid");
    let replaced = affects_handed(&output, "Mid", &[("leaf.t", false)]);
    assert_ne!(plain, replaced);
    assert_eq!(
        affects_handed(&output, "Mid", &[("leaf.t", false), ("leaf.s", true)]),
        replaced
    );
    assert_eq!(affects_handed(&output, "Mid", &[("leaf.s", false)]), plain);
    assert_eq!(affects_handed(&output, "Mid", &[("leaf.t", true)]), plain);
}

/// A line of an instance's braces that reads one of its unknowns gives that
/// unknown's solve what else the line reads. So that can affect the
/// instance's own constraints on the unknown, and none on another unknown.
#[test]
fn a_source_reaches_an_instances_own_constraints_through_what_its_braces_give_its_solves() {
    let output = accepted(
        "structure def Beam { param len : Length = 1mm   param k : Length = auto   \
         constraint k <= 50mm   param v : Length = auto   constraint v <= 9mm }\n\
         structure def Asm { let u : Length = auto   constraint u >= 1mm   \
         sub a : Beam { len = u   constraint k >= len }   \
         sub b : Beam { constraint k >= self.u }   \
         sub c : Beam { maximize k * self.u }   \
         sub d : Beam { len = u   constraint len >= 1mm } }\n",
    );
    let u = reach(affects(&output, "Asm"), &member("u"));
    for (sub, own, braces) in [
        ("a", &[0][..], &[0][..]),
        ("b", &[0], &[0]),
        ("c", &[0], &[]),
        ("d", &[], &[0]),
    ] {
        let reached = inputs_at(u, &[step(sub)]);
        assert_eq!(reached.constraints, constraints(own), "{sub}: {reached:#?}");
        assert_eq!(
            reached.braces_constraints,
            constraints(braces),
            "{sub}: {reached:#?}"
        );
    }
}

#[test]
fn a_braces_table_lists_the_autos_the_instance_writes_for_its_own_parts() {
    let output = accepted(
        "structure def Pad { param h : Length = 1mm }\n\
         structure def Beam { sub pad : Pad { h = auto }   constraint self.pad.h >= 1mm }\n\
         structure def Asm { sub a : Beam { constraint pad.h <= 50mm   minimize pad.h } }\n",
    );
    let braces = braces_affects(&output, "Asm", "a");
    let site = auto(
        anchored_at("pad"),
        vec![AutoSiteSegment::Argument(name("h"))],
    );
    assert_eq!(reach(braces, &site).constraints, constraints(&[0]));
    assert_eq!(braces.objectives[0].terms[0].sources, [site]);
}
