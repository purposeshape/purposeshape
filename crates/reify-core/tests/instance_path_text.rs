//! The one text form of an instance path, through `Display` and `FromStr`
//! only: every example text names the path it was written for, both ways
//! (scenario H1 of docs/prds/instances-on-the-core.md), generated paths
//! print to distinct texts that parse back to them, and text that is not
//! canonical is refused at a byte offset.

use std::collections::HashMap;

use reify_core::{
    AutoAnchor, AutoSite, AutoSiteSegment, CallChain, ChainLink, DefinitionName, ElementKey,
    InstancePath, InstancePathError, ModuleName, PathElement, PathKey, PathName, PathStep,
    PathTextError, PathTextProblem,
};

fn n(text: &str) -> PathName {
    PathName::new(text).unwrap_or_else(|e| panic!("`{text}` should be a name: {e}"))
}

fn entry(definition: &str) -> DefinitionName {
    DefinitionName::new(None, n(definition))
}

fn in_module(segments: &[&str], definition: &str) -> DefinitionName {
    let module = ModuleName::new(segments.iter().map(|s| n(s)).collect()).expect("segments");
    DefinitionName::new(Some(module), n(definition))
}

fn specialised(generic: DefinitionName, arguments: Vec<DefinitionName>) -> DefinitionName {
    generic.with_type_arguments(arguments)
}

fn path(root: DefinitionName, steps: Vec<PathStep>) -> InstancePath {
    InstancePath::from_steps(root, steps).expect("a valid path")
}

fn member(name: &str) -> PathStep {
    PathStep::Member(n(name))
}

fn index(i: u64) -> PathStep {
    PathStep::Element(PathElement::Index(i))
}

fn keyed(key: &str) -> PathStep {
    PathStep::Element(PathElement::Key(PathKey::new(key)))
}

fn chain(indices: &[u64]) -> CallChain {
    CallChain::new(indices.to_vec()).expect("a non-empty chain")
}

fn on(name: &str) -> AutoAnchor {
    AutoAnchor::Member {
        name: n(name),
        key: None,
    }
}

fn arg(name: &str) -> AutoSiteSegment {
    AutoSiteSegment::Argument(n(name))
}

fn auto(anchor: AutoAnchor, segments: Vec<AutoSiteSegment>) -> PathStep {
    PathStep::Auto(AutoSite::new(anchor, segments).expect("a valid site"))
}

#[test]
fn scenario_h1() {
    let asm = || entry("Asm");
    let rows: Vec<(&str, InstancePath)> = vec![
        ("Asm", path(asm(), vec![])),
        ("Asm.thin.t", path(asm(), vec![member("thin"), member("t")])),
        ("Asm.vents[2]", path(asm(), vec![member("vents"), index(2)])),
        (
            r#"Asm.vents["intake"]"#,
            path(asm(), vec![member("vents"), keyed("intake")]),
        ),
        ("Asm/summary", path(asm(), vec![PathStep::Summary])),
        (
            "Asm.b/summary",
            path(asm(), vec![member("b"), PathStep::Summary]),
        ),
        (
            "Asm.a/as-value",
            path(asm(), vec![member("a"), PathStep::AsValue]),
        ),
        (
            "Asm/defs[Plate]",
            path(asm(), vec![PathStep::Defs(entry("Plate"))]),
        ),
        (
            "Asm.b/constraint[0]",
            path(asm(), vec![member("b"), PathStep::Constraint(0)]),
        ),
        (
            "Asm/constraint[1][3]",
            path(asm(), vec![PathStep::Constraint(1), index(3)]),
        ),
        (
            r#"Manifold/constraint[0]["intake"]"#,
            path(
                entry("Manifold"),
                vec![PathStep::Constraint(0), keyed("intake")],
            ),
        ),
        (
            "Rig.motor/braces/constraint[0]",
            path(
                entry("Rig"),
                vec![member("motor"), PathStep::Braces, PathStep::Constraint(0)],
            ),
        ),
        (
            "Asm.s/braces.zz",
            path(asm(), vec![member("s"), PathStep::Braces, member("zz")]),
        ),
        (
            "Asm.p/braces/guard[0]",
            path(
                asm(),
                vec![member("p"), PathStep::Braces, PathStep::Guard(0)],
            ),
        ),
        (
            "Asm/purpose[0]/constraint[0]",
            path(asm(), vec![PathStep::Purpose(0), PathStep::Constraint(0)]),
        ),
        ("Asm/connect[0]", path(asm(), vec![PathStep::Connect(0)])),
        (
            "Asm.p/braces/connect[2]",
            path(
                asm(),
                vec![member("p"), PathStep::Braces, PathStep::Connect(2)],
            ),
        ),
        (
            "Asm.b/arguments",
            path(asm(), vec![member("b"), PathStep::Arguments]),
        ),
        (
            "Case/guard[0]",
            path(entry("Case"), vec![PathStep::Guard(0)]),
        ),
        (
            "Asm/count[vents]",
            path(asm(), vec![PathStep::Count(n("vents"))]),
        ),
        ("Asm/at[a]", path(asm(), vec![PathStep::At(n("a"))])),
        (
            "Asm/auto[a.len]",
            path(asm(), vec![auto(on("a"), vec![arg("len")])]),
        ),
        (
            r#"M/auto[vents["a"].w]"#,
            path(
                entry("M"),
                vec![auto(
                    AutoAnchor::Member {
                        name: n("vents"),
                        key: Some(PathKey::new("a")),
                    },
                    vec![arg("w")],
                )],
            ),
        ),
        (
            "Asm/auto[both#1.t]",
            path(
                asm(),
                vec![auto(
                    on("both"),
                    vec![AutoSiteSegment::Chain(chain(&[1])), arg("t")],
                )],
            ),
        ),
        (
            "Asm/auto[d.p#0.t]",
            path(
                asm(),
                vec![auto(
                    on("d"),
                    vec![arg("p"), AutoSiteSegment::Chain(chain(&[0])), arg("t")],
                )],
            ),
        ),
        (
            "Asm.c/made[0]",
            path(asm(), vec![member("c"), PathStep::Made(chain(&[0]))]),
        ),
        (
            "Asm.c/made[0,2]",
            path(asm(), vec![member("c"), PathStep::Made(chain(&[0, 2]))]),
        ),
        (
            "Asm.c/made",
            path(asm(), vec![member("c"), PathStep::MadeList]),
        ),
        (
            "Asm.c/open.area",
            path(
                asm(),
                vec![member("c"), PathStep::Open(None), member("area")],
            ),
        ),
        (
            "Asm.m/open[0].area",
            path(
                asm(),
                vec![
                    member("m"),
                    PathStep::Open(Some(chain(&[0]))),
                    member("area"),
                ],
            ),
        ),
        (
            "Asm.a/problem",
            path(asm(), vec![member("a"), PathStep::Problem]),
        ),
        (
            "Asm.a/solves",
            path(asm(), vec![member("a"), PathStep::Solves]),
        ),
        (
            "Bracket/purpose[0]/constraint[0]/made[0]/constraint[0]",
            path(
                entry("Bracket"),
                vec![
                    PathStep::Purpose(0),
                    PathStep::Constraint(0),
                    PathStep::Made(chain(&[0])),
                    PathStep::Constraint(0),
                ],
            ),
        ),
        (
            "lib::Motor.d",
            path(in_module(&["lib"], "Motor"), vec![member("d")]),
        ),
        (
            "std.units::Plate/summary",
            path(
                in_module(&["std", "units"], "Plate"),
                vec![PathStep::Summary],
            ),
        ),
        (
            "Asm/defs[lib::Motor]",
            path(asm(), vec![PathStep::Defs(in_module(&["lib"], "Motor"))]),
        ),
        (
            "Asm/auto[connect[0].p]",
            path(asm(), vec![auto(AutoAnchor::Connect(0), vec![arg("p")])]),
        ),
        (
            "Asm/auto[a/at]",
            path(asm(), vec![auto(on("a"), vec![AutoSiteSegment::Placement])]),
        ),
        (
            r#"Asm.ducts["a.b/c]"].area"#,
            path(
                asm(),
                vec![member("ducts"), keyed("a.b/c]"), member("area")],
            ),
        ),
        (
            r#"Asm.k["say \"hi\" \\ bye"]"#,
            path(asm(), vec![member("k"), keyed(r#"say "hi" \ bye"#)]),
        ),
        (
            "Asm.summary.area",
            path(asm(), vec![member("summary"), member("area")]),
        ),
        (
            "Asm.braces.x",
            path(asm(), vec![member("braces"), member("x")]),
        ),
        (
            "Asm/braces.x",
            path(asm(), vec![PathStep::Braces, member("x")]),
        ),
        (
            "Asm/defs[Bearing<GraphiteSeal>]",
            path(
                asm(),
                vec![PathStep::Defs(specialised(
                    entry("Bearing"),
                    vec![entry("GraphiteSeal")],
                ))],
            ),
        ),
        (
            "Bearing<GraphiteSeal>.n",
            path(
                specialised(entry("Bearing"), vec![entry("GraphiteSeal")]),
                vec![member("n")],
            ),
        ),
        (
            "std.kinematic::Coupling<std.kinematic::Prismatic>",
            path(
                specialised(
                    in_module(&["std", "kinematic"], "Coupling"),
                    vec![in_module(&["std", "kinematic"], "Prismatic")],
                ),
                vec![],
            ),
        ),
        (
            "Asm/defs[Outer<Holder,std.units::Plate>]",
            path(
                asm(),
                vec![PathStep::Defs(specialised(
                    entry("Outer"),
                    vec![entry("Holder"), in_module(&["std", "units"], "Plate")],
                ))],
            ),
        ),
        (
            "Pair<Pair<A,B>,C>/summary",
            path(
                specialised(
                    entry("Pair"),
                    vec![
                        specialised(entry("Pair"), vec![entry("A"), entry("B")]),
                        entry("C"),
                    ],
                ),
                vec![PathStep::Summary],
            ),
        ),
    ];
    for (text, built) in rows {
        assert_eq!(text.parse::<InstancePath>().as_ref(), Ok(&built), "{text}");
        assert_eq!(built.to_string(), text);
    }
}

/// An element link, a set's member in an iteration over the set, is `@` and
/// its key's 32 lowercase hexadecimal digits, leading zeros kept, wherever a
/// chain is written: `/made[...]`, `/open[...]` and an auto site's `#chain`.
#[test]
fn an_element_link_is_at_and_its_key_s_32_lowercase_hex_digits() {
    let asm = || entry("Asm");
    let one = ChainLink::Element(ElementKey::new(1));
    let wide = ChainLink::Element(ElementKey::new(0x0123_4567_89ab_cdef_fedc_ba98_7654_3210));
    let links = |links: Vec<ChainLink>| CallChain::of_links(links).expect("a non-empty chain");
    let rows: Vec<(&str, InstancePath)> = vec![
        (
            "Asm/made[0,@00000000000000000000000000000001,1]",
            path(
                asm(),
                vec![PathStep::Made(links(vec![
                    ChainLink::Number(0),
                    one,
                    ChainLink::Number(1),
                ]))],
            ),
        ),
        (
            "Asm/open[@0123456789abcdeffedcba9876543210,0]",
            path(
                asm(),
                vec![PathStep::Open(Some(links(vec![
                    wide,
                    ChainLink::Number(0),
                ])))],
            ),
        ),
        (
            "Asm/auto[let#0,@00000000000000000000000000000001,1.t]",
            path(
                asm(),
                vec![auto(
                    on("let"),
                    vec![
                        AutoSiteSegment::Chain(links(vec![
                            ChainLink::Number(0),
                            one,
                            ChainLink::Number(1),
                        ])),
                        arg("t"),
                    ],
                )],
            ),
        ),
    ];
    for (text, built) in rows {
        assert_eq!(text.parse::<InstancePath>().as_ref(), Ok(&built), "{text}");
        assert_eq!(built.to_string(), text);
    }
}

/// A set's member below a forall block over the set is an element written
/// as a chain's element link is: `@` and its key's 32 lowercase hexadecimal
/// digits, leading zeros kept, in the brackets an index or a key takes.
#[test]
fn a_set_member_is_an_element_written_at_and_its_key_s_32_lowercase_hex_digits() {
    let member_of_constraint = |k: u64, bits: u128| {
        path(
            entry("Asm"),
            vec![
                PathStep::Constraint(k),
                PathStep::Element(PathElement::SetMember(ElementKey::new(bits))),
            ],
        )
    };
    let rows: Vec<(&str, InstancePath)> = vec![
        (
            "Asm/constraint[0][@00000000000000000000000000000001]",
            member_of_constraint(0, 1),
        ),
        (
            "Asm/constraint[2][@0123456789abcdeffedcba9876543210]",
            member_of_constraint(2, 0x0123_4567_89ab_cdef_fedc_ba98_7654_3210),
        ),
    ];
    for (text, built) in rows {
        assert_eq!(text.parse::<InstancePath>().as_ref(), Ok(&built), "{text}");
        assert_eq!(built.to_string(), text);
    }
}

/// The fixed children a geometry member, a call and an instance declare
/// (docs/prds/geometry-on-the-core.md open question 6): `/brep` and `/mesh`
/// after a member, `/call[chain]` after a member in the chain spelling
/// `/made` and `/open` use, and `/tolerance` and `/bodies` after an
/// instance. Each prints and parses back, and a member named like one is a
/// member.
#[test]
fn the_geometry_children_print_and_parse_back() {
    let asm = || entry("Asm");
    let one = ChainLink::Element(ElementKey::new(1));
    let rows: Vec<(&str, InstancePath)> = vec![
        (
            "Asm.body/brep",
            path(asm(), vec![member("body"), PathStep::Brep]),
        ),
        (
            "Asm.body/mesh",
            path(asm(), vec![member("body"), PathStep::Mesh]),
        ),
        (
            "Asm.v/call[0]",
            path(asm(), vec![member("v"), PathStep::Call(chain(&[0]))]),
        ),
        (
            "Asm.v/call[1,0]",
            path(asm(), vec![member("v"), PathStep::Call(chain(&[1, 0]))]),
        ),
        (
            "Asm.v/call[0,@00000000000000000000000000000001]",
            path(
                asm(),
                vec![
                    member("v"),
                    PathStep::Call(
                        CallChain::of_links(vec![ChainLink::Number(0), one])
                            .expect("a non-empty chain"),
                    ),
                ],
            ),
        ),
        ("Asm/tolerance", path(asm(), vec![PathStep::Tolerance])),
        (
            "Asm.a/tolerance",
            path(asm(), vec![member("a"), PathStep::Tolerance]),
        ),
        (
            "Asm.a/bodies",
            path(asm(), vec![member("a"), PathStep::Bodies]),
        ),
        ("Asm/display", path(asm(), vec![PathStep::Display])),
        (
            "Asm.a/display",
            path(asm(), vec![member("a"), PathStep::Display]),
        ),
        (
            "Asm.a/export-set",
            path(asm(), vec![member("a"), PathStep::ExportSet]),
        ),
        (
            "Asm.display.export",
            path(asm(), vec![member("display"), member("export")]),
        ),
        (
            "Asm.brep.mesh",
            path(asm(), vec![member("brep"), member("mesh")]),
        ),
        ("Asm.call[0]", path(asm(), vec![member("call"), index(0)])),
    ];
    for (text, built) in rows {
        assert_eq!(text.parse::<InstancePath>().as_ref(), Ok(&built), "{text}");
        assert_eq!(built.to_string(), text);
    }
    assert_ne!(
        "Asm/call[0]".parse::<InstancePath>(),
        "Asm.call[0]".parse::<InstancePath>()
    );
}

/// Steps are a free sequence (rule F): the geometry words add no refusal of
/// their own, so any step may follow them and they may follow any step, and
/// the one rule `then` checks, no element after a bare `/made` or `/open`,
/// still holds below a call child.
#[test]
fn the_geometry_words_add_no_refusal_and_the_one_rule_still_holds() {
    let words = [
        PathStep::Brep,
        PathStep::Mesh,
        PathStep::Call(chain(&[0])),
        PathStep::Tolerance,
        PathStep::Bodies,
        PathStep::Display,
        PathStep::ExportSet,
    ];
    for word in &words {
        for before in [
            PathStep::Member(n("v")),
            PathStep::MadeList,
            PathStep::Open(None),
            PathStep::Made(chain(&[1])),
        ] {
            let after_before = InstancePath::new(entry("Asm"))
                .then(before.clone())
                .and_then(|p| p.then(word.clone()))
                .unwrap_or_else(|e| panic!("{word:?} after {before:?}: {e}"));
            after_before
                .then(index(0))
                .unwrap_or_else(|e| panic!("an element after {word:?}: {e}"));
        }
    }
    let below_call = InstancePath::new(entry("Asm"))
        .then(member("v"))
        .and_then(|p| p.then(PathStep::Call(chain(&[0]))))
        .and_then(|p| p.then(PathStep::MadeList))
        .expect("a made list below a call child");
    assert_eq!(
        below_call.then(index(0)),
        Err(InstancePathError::ElementAfterBareStep {
            previous: PathStep::MadeList,
            element: PathElement::Index(0),
        })
    );
}

/// An element prints on its own as the bracketed text a path prints for it.
#[test]
fn an_element_prints_as_the_bracketed_text_its_path_prints() {
    let block = path(entry("Asm"), vec![PathStep::Constraint(0)]);
    let block_text = block.to_string();
    for element in [
        PathElement::Index(2),
        PathElement::Key(PathKey::new("k")),
        PathElement::SetMember(ElementKey::new(1)),
    ] {
        let whole = block
            .then(PathStep::Element(element.clone()))
            .expect("an element may follow a constraint")
            .to_string();
        let printed_after_block = whole
            .strip_prefix(&block_text)
            .expect("the path prints its block first");
        assert_eq!(element.to_string(), printed_after_block, "{element:?}");
    }
    assert_eq!(PathElement::Index(2).to_string(), "[2]");
    assert_eq!(PathElement::Key(PathKey::new("k")).to_string(), r#"["k"]"#);
}

/// A connector sub, `/connect[k]`, is told apart from the auto anchor
/// `connect[k]` inside `/auto[...]` and from a member named `connect`.
#[test]
fn a_connector_step_is_apart_from_the_connect_anchor_and_a_member_named_connect() {
    let asm = || entry("Asm");
    assert_eq!(
        "Asm/auto[connect[0].gain]".parse::<InstancePath>(),
        Ok(path(
            asm(),
            vec![auto(AutoAnchor::Connect(0), vec![arg("gain")])]
        ))
    );
    assert_eq!(
        "Asm.connect[0]".parse::<InstancePath>(),
        Ok(path(asm(), vec![member("connect"), index(0)]))
    );
    assert_ne!(
        "Asm/connect[0]".parse::<InstancePath>(),
        "Asm.connect[0]".parse::<InstancePath>()
    );
    assert_eq!(
        refusal("Asm/connect").problem(),
        &PathTextProblem::Expected("[")
    );
}

// ── generated round trip ─────────────────────────────────────────────────────

const GENERATED_PATHS: usize = 5000;
const MAX_STEPS: usize = 8;

/// The fixed-child words, so a member named like one is drawn often.
const FIXED_WORDS: &[&str] = &[
    "summary",
    "braces",
    "made",
    "open",
    "auto",
    "at",
    "connect",
    "constraint",
    "defs",
    "solves",
    "problem",
    "arguments",
    "guard",
    "count",
    "purpose",
    "brep",
    "mesh",
    "call",
    "tolerance",
    "bodies",
];

/// Fragments a key is joined from: every character the text gives a meaning
/// to, the module separator, and non-ASCII text.
const KEY_FRAGMENTS: &[&str] = &[
    ".", "/", "[", "]", "\"", "\\", "#", ",", "::", "é", "ключ", " ", "intake",
];

/// xorshift64, fixed seed: the same paths on every run.
struct Rng(u64);

impl Rng {
    fn next(&mut self) -> u64 {
        let mut x = self.0;
        x ^= x << 13;
        x ^= x >> 7;
        x ^= x << 17;
        self.0 = x;
        x
    }

    fn below(&mut self, bound: usize) -> usize {
        (self.next() % bound as u64) as usize
    }

    fn pick<'a>(&mut self, items: &[&'a str]) -> &'a str {
        items[self.below(items.len())]
    }
}

type Draw<T> = fn(&mut Rng) -> Option<T>;

/// Declares one drawer per variant of a type and `kind_of`, the row a built
/// value matches. Its match is exhaustive, so a variant with no row, and so
/// never drawn, does not compile.
macro_rules! choices {
    ($draws:ident, $kind_of:ident, $ty:ty { $($pattern:pat => $draw:expr,)+ }) => {
        const $draws: &[Draw<$ty>] = &[$($draw,)+];

        fn $kind_of(value: &$ty) -> usize {
            match value {
                $($pattern => {})+
            }
            [$(matches!(value, $pattern),)+]
                .iter()
                .position(|&matched| matched)
                .expect("the match above is exhaustive")
        }
    };
}

choices!(STEPS, step_kind, PathStep {
    PathStep::Member(_) => |rng| Some(PathStep::Member(draw_name(rng))),
    PathStep::Element(_) => |rng| Some(PathStep::Element(draw(rng, ELEMENTS)?)),
    PathStep::Summary => |_| Some(PathStep::Summary),
    PathStep::AsValue => |_| Some(PathStep::AsValue),
    PathStep::Defs(_) => |rng| Some(PathStep::Defs(draw_definition(rng))),
    PathStep::Constraint(_) => |rng| Some(PathStep::Constraint(draw_number(rng))),
    PathStep::Braces => |_| Some(PathStep::Braces),
    PathStep::Purpose(_) => |rng| Some(PathStep::Purpose(draw_number(rng))),
    PathStep::Arguments => |_| Some(PathStep::Arguments),
    PathStep::Guard(_) => |rng| Some(PathStep::Guard(draw_number(rng))),
    PathStep::Count(_) => |rng| Some(PathStep::Count(draw_name(rng))),
    PathStep::At(_) => |rng| Some(PathStep::At(draw_name(rng))),
    PathStep::Connect(_) => |rng| Some(PathStep::Connect(draw_number(rng))),
    PathStep::Auto(_) => |rng| Some(PathStep::Auto(draw_site(rng)?)),
    PathStep::MadeList => |_| Some(PathStep::MadeList),
    PathStep::Made(_) => |rng| Some(PathStep::Made(draw_chain(rng))),
    PathStep::Open(None) => |_| Some(PathStep::Open(None)),
    PathStep::Open(Some(_)) => |rng| Some(PathStep::Open(Some(draw_chain(rng)))),
    PathStep::Problem => |_| Some(PathStep::Problem),
    PathStep::Solves => |_| Some(PathStep::Solves),
    PathStep::Brep => |_| Some(PathStep::Brep),
    PathStep::Mesh => |_| Some(PathStep::Mesh),
    PathStep::Call(_) => |rng| Some(PathStep::Call(draw_chain(rng))),
    PathStep::Tolerance => |_| Some(PathStep::Tolerance),
    PathStep::Bodies => |_| Some(PathStep::Bodies),
    PathStep::Display => |_| Some(PathStep::Display),
    PathStep::ExportSet => |_| Some(PathStep::ExportSet),
});

choices!(ELEMENTS, element_kind, PathElement {
    PathElement::Index(_) => |rng| Some(PathElement::Index(draw_number(rng))),
    PathElement::Key(_) => |rng| Some(PathElement::Key(draw_key(rng))),
    PathElement::SetMember(_) => |rng| Some(PathElement::SetMember(draw_element_key(rng))),
});

choices!(ANCHORS, anchor_kind, AutoAnchor {
    AutoAnchor::Member { .. } => |rng| {
        let name = draw_name(rng);
        let key = (rng.below(2) == 0).then(|| draw_key(rng));
        Some(AutoAnchor::Member { name, key })
    },
    AutoAnchor::Connect(_) => |rng| Some(AutoAnchor::Connect(draw_number(rng))),
});

choices!(LINKS, link_kind, ChainLink {
    ChainLink::Number(_) => |rng| Some(ChainLink::Number(draw_number(rng))),
    ChainLink::Element(_) => |rng| Some(ChainLink::Element(draw_element_key(rng))),
});

choices!(SEGMENTS, segment_kind, AutoSiteSegment {
    AutoSiteSegment::Argument(_) => |rng| Some(AutoSiteSegment::Argument(draw_name(rng))),
    AutoSiteSegment::Chain(_) => |rng| Some(AutoSiteSegment::Chain(draw_chain(rng))),
    AutoSiteSegment::Placement => |_| Some(AutoSiteSegment::Placement),
});

fn draw<T>(rng: &mut Rng, draws: &[Draw<T>]) -> Option<T> {
    draws[rng.below(draws.len())](rng)
}

/// How often each choice appears in the kept paths, counted from the paths
/// themselves.
#[derive(Default)]
struct Coverage {
    roots: [u32; 2],
    /// Definitions, at the root, in a `/defs` step and as type arguments,
    /// with no type arguments and with some.
    specialisations: [u32; 2],
    steps: [u32; STEPS.len()],
    elements: [u32; ELEMENTS.len()],
    anchors: [u32; ANCHORS.len()],
    segments: [u32; SEGMENTS.len()],
    links: [u32; LINKS.len()],
}

impl Coverage {
    fn record(&mut self, path: &InstancePath) {
        self.roots[usize::from(path.root().module().is_some())] += 1;
        self.record_definition(path.root());
        for step in path.steps() {
            self.steps[step_kind(step)] += 1;
            match step {
                PathStep::Defs(definition) => self.record_definition(definition),
                PathStep::Element(element) => self.elements[element_kind(element)] += 1,
                PathStep::Made(chain) | PathStep::Open(Some(chain)) | PathStep::Call(chain) => {
                    self.record_chain(chain)
                }
                PathStep::Auto(site) => {
                    self.anchors[anchor_kind(site.anchor())] += 1;
                    for segment in site.segments() {
                        self.segments[segment_kind(segment)] += 1;
                        if let AutoSiteSegment::Chain(chain) = segment {
                            self.record_chain(chain);
                        }
                    }
                }
                _ => {}
            }
        }
    }

    fn record_chain(&mut self, chain: &CallChain) {
        for link in chain.links() {
            self.links[link_kind(link)] += 1;
        }
    }

    fn record_definition(&mut self, definition: &DefinitionName) {
        let arguments = definition.type_arguments();
        self.specialisations[usize::from(!arguments.is_empty())] += 1;
        for argument in arguments {
            self.record_definition(argument);
        }
    }

    fn assert_every_choice_drawn(&self) {
        let groups: [(&str, &[u32]); 7] = [
            ("root kind", &self.roots),
            ("type arguments (none, some)", &self.specialisations),
            ("step kind", &self.steps),
            ("element kind", &self.elements),
            ("anchor kind", &self.anchors),
            ("segment kind", &self.segments),
            ("chain link kind", &self.links),
        ];
        for (group, counts) in groups {
            for (choice, count) in counts.iter().enumerate() {
                assert!(
                    *count > 0,
                    "{group} {choice} was never drawn into a kept path"
                );
            }
        }
    }
}

fn draw_name(rng: &mut Rng) -> PathName {
    if rng.below(2) == 0 {
        return n(rng.pick(FIXED_WORDS));
    }
    const START: &[u8] = b"abcXYZ_";
    const REST: &[u8] = b"az09_Z";
    let mut text = String::new();
    text.push(START[rng.below(START.len())] as char);
    for _ in 0..rng.below(5) {
        text.push(REST[rng.below(REST.len())] as char);
    }
    n(&text)
}

fn draw_number(rng: &mut Rng) -> u64 {
    match rng.below(6) {
        0 => 0,
        1 => 1,
        2 => 10,
        3 => u64::MAX,
        4 => rng.next(),
        _ => rng.below(100) as u64,
    }
}

fn draw_key(rng: &mut Rng) -> PathKey {
    let fragments: Vec<&str> = (0..rng.below(4)).map(|_| rng.pick(KEY_FRAGMENTS)).collect();
    PathKey::new(fragments.concat())
}

/// An element key: the smallest and largest (every digit written), and
/// arbitrary ones.
fn draw_element_key(rng: &mut Rng) -> ElementKey {
    match rng.below(4) {
        0 => ElementKey::new(0),
        1 => ElementKey::new(u128::MAX),
        _ => ElementKey::new(u128::from(rng.next()) << 64 | u128::from(rng.next())),
    }
}

fn draw_chain(rng: &mut Rng) -> CallChain {
    let links = (0..=rng.below(3))
        .map(|_| draw(rng, LINKS).expect("every link draws"))
        .collect();
    CallChain::of_links(links).expect("at least one link")
}

/// How deep a drawn definition's type arguments nest.
const MAX_TYPE_ARGUMENT_DEPTH: usize = 2;

fn draw_definition(rng: &mut Rng) -> DefinitionName {
    draw_definition_nesting(rng, MAX_TYPE_ARGUMENT_DEPTH)
}

/// A definition whose type arguments nest at most `depth` deep.
fn draw_definition_nesting(rng: &mut Rng, depth: usize) -> DefinitionName {
    let generic = if rng.below(2) == 0 {
        DefinitionName::new(None, draw_name(rng))
    } else {
        let segments = (0..=rng.below(3)).map(|_| draw_name(rng)).collect();
        let module = ModuleName::new(segments).expect("at least one segment");
        DefinitionName::new(Some(module), draw_name(rng))
    };
    if depth == 0 {
        return generic;
    }
    let arguments = (0..rng.below(3))
        .map(|_| draw_definition_nesting(rng, depth - 1))
        .collect();
    generic.with_type_arguments(arguments)
}

fn draw_site(rng: &mut Rng) -> Option<AutoSite> {
    let anchor = draw(rng, ANCHORS)?;
    let segments = (0..=rng.below(4))
        .map(|_| draw(rng, SEGMENTS))
        .collect::<Option<Vec<_>>>()?;
    AutoSite::new(anchor, segments).ok()
}

fn draw_path(rng: &mut Rng) -> InstancePath {
    let mut path = InstancePath::new(draw_definition(rng));
    for _ in 0..rng.below(MAX_STEPS + 1) {
        let Some(step) = draw(rng, STEPS) else {
            continue;
        };
        if let Ok(longer) = path.then(step) {
            path = longer;
        }
    }
    path
}

#[test]
fn generated_paths_print_to_distinct_texts_that_parse_back() {
    let mut rng = Rng(0x9E37_79B9_7F4A_7C15);
    let mut coverage = Coverage::default();
    let mut by_text: HashMap<String, InstancePath> = HashMap::new();
    for _ in 0..GENERATED_PATHS {
        let path = draw_path(&mut rng);
        coverage.record(&path);
        let text = path.to_string();
        let parsed = text
            .parse::<InstancePath>()
            .unwrap_or_else(|e| panic!("`{text}` from {path:?} does not parse: {e}"));
        assert_eq!(parsed, path, "{text}");
        if let Some(earlier) = by_text.insert(text.clone(), path.clone()) {
            assert_eq!(earlier, path, "two paths print as `{text}`");
        }
    }
    coverage.assert_every_choice_drawn();
}

// ── refusals ─────────────────────────────────────────────────────────────────

fn refusal(text: &str) -> PathTextError {
    let Err(err) = text.parse::<InstancePath>() else {
        panic!("`{text}` should be refused");
    };
    let message = err.to_string();
    assert!(
        message.starts_with(&format!("at byte {} of the path text: ", err.offset())),
        "{message}"
    );
    err
}

#[test]
fn text_that_is_not_canonical_is_refused_where_it_goes_wrong() {
    let rows: &[(&str, usize)] = &[
        ("", 0),
        (" Asm", 0),
        ("Asm ", 3),
        ("1Asm", 0),
        ("Asm.", 4),
        ("Asm..t", 4),
        ("Asm/", 4),
        ("Asm/sumary", 4),
        ("Asm/summary[", 12),
        ("Asm[01]", 4),
        ("Asm[-1]", 4),
        ("Asm[+1]", 4),
        ("Asm[1", 5),
        ("Asm[18446744073709551616]", 4),
        (r#"Asm["a]"#, 4),
        (r#"Asm["a\n"]"#, 6),
        ("Asm/constraint", 14),
        ("Asm/constraint[]", 15),
        ("Asm/made[]", 9),
        ("Asm/made[0,]", 11),
        ("Asm/made[,0]", 9),
        ("Asm/made[0, 1]", 11),
        ("Asm/made[0,@0000000000000000000000000000001]", 11),
        ("Asm/made[@0000000000000000000000000000000A]", 9),
        ("Asm/open[@0000000000000000000000000000000g]", 9),
        ("Asm/made[@]", 9),
        ("Asm/made[@000000000000000000000000000000001]", 9),
        ("Asm/auto[a#0,@1.t]", 13),
        ("Asm/auto[a]", 3),
        ("Asm/auto[a#0]", 3),
        ("Asm/auto[a#0#1.t]", 3),
        ("Asm/auto[vents[0].w]", 15),
        ("Asm/defs[a.b]", 10),
        ("Asm/connect", 11),
        ("Asm/connect[]", 12),
        ("Asm/call", 8),
        ("Asm/call[]", 9),
        ("Asm.v/brep[", 11),
        ("Asm/constraint[0][x]", 18),
        ("Asm/constraint[0][@1]", 18),
        ("Asm/constraint[0][@]", 18),
        ("Asm/constraint[0][@0000000000000000000000000000000A]", 18),
        ("Asm/constraint[0][@000000000000000000000000000000001]", 18),
        ("::Asm", 0),
        ("lib::", 5),
        ("a::b::C", 4),
        ("lib..x::Asm", 4),
        ("Bearing<>", 8),
        ("Bearing<A,>", 10),
        ("Bearing<A", 9),
        ("Bearing< A>", 8),
        ("Bearing<A >", 9),
        ("Bearing<A>>", 10),
        ("Bearing.n<A>", 9),
        ("std.k<A>::B", 5),
        ("Asm/defs[Bearing<A>.n]", 19),
    ];
    for (text, offset) in rows {
        assert_eq!(refusal(text).offset(), *offset, "`{text}`");
    }
}

#[test]
fn a_refusal_says_what_went_wrong() {
    assert_eq!(refusal("").problem(), &PathTextProblem::Empty);
    assert_eq!(
        refusal("Asm/sumary").problem(),
        &PathTextProblem::UnknownStepWord("sumary".to_string())
    );
    assert_eq!(
        refusal(r#"Asm["a\n"]"#).problem(),
        &PathTextProblem::UnknownEscape('n')
    );
    assert_eq!(
        refusal("Asm[18446744073709551616]").problem(),
        &PathTextProblem::NumberOutOfRange
    );
    assert_eq!(
        refusal("Asm[01]").problem(),
        &PathTextProblem::NonCanonicalNumber
    );
    assert_eq!(
        refusal("Asm/auto[a]").problem(),
        &PathTextProblem::Invalid(InstancePathError::EmptyAutoSite)
    );
    for text in [
        "Asm/made[0,@0000000000000000000000000000001]",
        "Asm/made[@0000000000000000000000000000000A]",
        "Asm/open[@0000000000000000000000000000000g]",
        "Asm/made[@]",
        "Asm/made[@000000000000000000000000000000001]",
        "Asm/auto[a#0,@1.t]",
        "Asm/constraint[0][@1]",
        "Asm/constraint[0][@]",
        "Asm/constraint[0][@0000000000000000000000000000000A]",
        "Asm/constraint[0][@000000000000000000000000000000001]",
    ] {
        assert_eq!(
            refusal(text).problem(),
            &PathTextProblem::ExpectedElementKey,
            "`{text}`"
        );
    }
    assert_eq!(
        refusal("Asm/constraint[0][x]").problem(),
        &PathTextProblem::ExpectedIndexOrKey
    );
    assert_eq!(
        refusal("Asm.v/call").problem(),
        &PathTextProblem::Expected("["),
        "a call child is always named by its chain"
    );
}
