use reify_eval_core::{Link, Space, Step, StepKey};
use reify_eval_source::{HandedPath, InstanceQuery};

use reify_core::{
    AutoAnchor, AutoSite, AutoSiteSegment, CallChain, ChainLink, DefinitionName, ElementKey,
    InstancePath, ModuleName, PathElement, PathKey, PathName, PathStep,
};

use super::{
    WriterOf, arguments, as_value, at, at_name, auto, auto_site, bodies, braces_connect,
    braces_connect_index, braces_constraint, braces_constraint_index, braces_guard,
    braces_guard_index, braces_member, braces_member_name, brep, call, connect, connect_index,
    constrained, constrained_name, constraint, constraint_index, core_steps, count, count_name,
    definition, definition_name, defs, display, element, element_of, export_set, guard,
    guard_index, handed, handed_path, is_made_or_opened, made, made_by, made_list, member,
    member_name, mesh, open, open_chain, place_of, problem, purpose, purpose_index, root, solves,
    structural_query, structural_query_of, structural_query_steps, summary, tolerance, typed,
    writer_of,
};

fn name(text: &str) -> PathName {
    PathName::new(text).expect("a test name is an identifier")
}

fn in_entry(text: &str) -> DefinitionName {
    DefinitionName::new(None, name(text))
}

fn qualified() -> DefinitionName {
    let module =
        ModuleName::new(vec![name("std"), name("units")]).expect("a module of two segments");
    DefinitionName::new(Some(module), name("Plate"))
}

/// Member names, including those that read like a fixed child's word.
fn member_names() -> Vec<PathName> {
    [
        "t",
        "body",
        "summary",
        "arguments",
        "defs",
        "as_value",
        "_x9",
    ]
    .into_iter()
    .map(name)
    .collect()
}

fn definitions() -> Vec<DefinitionName> {
    let specialised = in_entry("Bearing").with_type_arguments(vec![in_entry("GraphiteSeal")]);
    vec![in_entry("Plate"), qualified(), specialised]
}

const POSITIONS: [u64; 3] = [0, 1, 7];

/// Elements by position and by key, keys that read like path text and
/// the empty key included.
fn elements() -> Vec<PathElement> {
    let keys = ["intake", "a.b/c]", "", "0"]
        .into_iter()
        .map(|key| PathElement::Key(PathKey::new(key)));
    POSITIONS
        .into_iter()
        .map(PathElement::Index)
        .chain(keys)
        .collect()
}

#[test]
fn an_element_step_reads_back_as_its_element() {
    for e in elements() {
        assert_eq!(element_of(&element(&e)), Some(e.clone()), "{e:?}");
    }
    assert_ne!(
        element(&PathElement::Index(0)),
        element(&PathElement::Key(PathKey::new("0")))
    );
}

#[test]
fn a_count_step_reads_back_as_its_collection() {
    for n in member_names() {
        assert_eq!(count_name(&count(&n)), Some(n.clone()), "{n:?}");
    }
}

#[test]
fn a_member_step_reads_back_as_its_name() {
    for n in member_names() {
        assert_eq!(member_name(&member(&n)), Some(n.clone()), "{n:?}");
    }
}

#[test]
fn a_constrained_step_reads_back_as_its_name_in_a_space_of_its_own() {
    for n in member_names() {
        let step = constrained(&n);
        assert_eq!(constrained_name(&step), Some(n.clone()), "{n:?}");
        assert_ne!(step, member(&n), "{n:?}");
        assert_ne!(step, braces_member(&n), "{n:?}");
        assert_eq!(member_name(&step), None, "{n:?}");
        assert_eq!(braces_member_name(&step), None, "{n:?}");
        assert_eq!(count_name(&step), None, "{n:?}");
        assert_eq!(constrained_name(&member(&n)), None, "{n:?}");
        assert_eq!(constrained_name(&count(&n)), None, "{n:?}");
    }
}

#[test]
fn a_structural_query_step_reads_back_as_its_query_in_a_space_of_its_own() {
    use InstanceQuery::{Children, Descendants, Members};
    for step in structural_query_steps() {
        let q = structural_query_of(&step).expect("a declared query step reads back");
        assert_eq!(structural_query(q), step, "{q:?}");
    }
    assert_eq!(
        structural_query_steps().map(|step| structural_query_of(&step)),
        [Some(Children), Some(Members), Some(Descendants)]
    );
    assert_eq!(
        structural_query_steps(),
        [
            structural_query(Children),
            structural_query(Members),
            structural_query(Descendants)
        ]
    );
    for n in ["children", "members", "descendants"].map(name) {
        for step in [member(&n), braces_member(&n), constrained(&n), count(&n)] {
            assert_eq!(structural_query_of(&step), None, "{step:?}");
        }
    }
    for step in [defs(), summary(), as_value(), problem(), solves()] {
        assert_eq!(structural_query_of(&step), None, "{step:?}");
    }
}

/// An instance's problem, a structural query's list and whether a member is
/// constrained are of the instance, a node's made list of the node; any
/// other read is of its own node.
#[test]
fn a_read_is_of_its_instance_or_its_maker_or_its_own_node() {
    let [a, s, d, xs] = ["a", "s", "d", "xs"].map(|text| member(&name(text)));
    let sub = [a.clone(), s];
    let below_sub = |last: Step| [sub.as_slice(), &[last]].concat();
    assert_eq!(place_of(&below_sub(problem())), sub);
    for query in structural_query_steps() {
        assert_eq!(place_of(&below_sub(query.clone())), sub, "{query:?}");
    }
    assert_eq!(place_of(&below_sub(constrained(&name("t")))), sub);
    let maker = [a.clone(), d];
    let made = [maker.as_slice(), &[made_list()]].concat();
    assert_eq!(place_of(&made), maker);
    let elements = [a, xs];
    assert_eq!(place_of(&elements), elements);
    assert_eq!(place_of(&[]), [] as [Step; 0]);
}

#[test]
fn a_definition_step_reads_back_as_its_definition() {
    for d in definitions() {
        assert_eq!(definition_name(&definition(&d)), Some(d.clone()), "{d:?}");
    }
}

#[test]
fn a_braces_member_step_reads_back_as_its_name() {
    for n in member_names() {
        assert_eq!(
            braces_member_name(&braces_member(&n)),
            Some(n.clone()),
            "{n:?}"
        );
    }
}

#[test]
fn a_constraint_step_reads_back_as_its_position() {
    for k in POSITIONS {
        assert_eq!(constraint_index(&constraint(k)), Some(k));
        assert_eq!(braces_constraint_index(&braces_constraint(k)), Some(k));
    }
}

#[test]
fn a_guard_step_reads_back_as_its_k() {
    for k in POSITIONS {
        assert_eq!(guard_index(&guard(k)), Some(k));
        assert_eq!(braces_guard_index(&braces_guard(k)), Some(k));
        assert_eq!(guard_index(&braces_guard(k)), None);
        assert_eq!(braces_guard_index(&guard(k)), None);
    }
}

#[test]
fn the_spaces_are_disjoint() {
    for n in member_names() {
        assert_eq!(definition_name(&member(&n)), None, "{n:?}");
        assert_eq!(constraint_index(&member(&n)), None, "{n:?}");
    }
    for d in definitions() {
        assert_eq!(member_name(&definition(&d)), None, "{d:?}");
        assert_eq!(constraint_index(&definition(&d)), None, "{d:?}");
    }
    for k in POSITIONS {
        assert_eq!(member_name(&constraint(k)), None, "{k}");
        assert_eq!(definition_name(&constraint(k)), None, "{k}");
        assert_eq!(guard_index(&constraint(k)), None, "{k}");
        assert_eq!(constraint_index(&guard(k)), None, "{k}");
        assert_eq!(member_name(&guard(k)), None, "{k}");
    }
    for n in member_names() {
        let step = braces_member(&n);
        assert_eq!(member_name(&step), None, "{n:?}");
        assert_eq!(constraint_index(&step), None, "{n:?}");
        assert_eq!(guard_index(&step), None, "{n:?}");
        assert_eq!(braces_guard_index(&step), None, "{n:?}");
        assert_eq!(braces_constraint_index(&step), None, "{n:?}");
        assert_eq!(braces_member_name(&member(&n)), None, "{n:?}");
        assert_ne!(step, member(&n), "{n:?}");
    }
    for k in POSITIONS {
        let step = braces_constraint(k);
        assert_eq!(member_name(&step), None, "{k}");
        assert_eq!(constraint_index(&step), None, "{k}");
        assert_eq!(guard_index(&step), None, "{k}");
        assert_eq!(braces_guard_index(&step), None, "{k}");
        assert_eq!(braces_member_name(&step), None, "{k}");
        for other in [constraint(k), guard(k), braces_guard(k)] {
            assert_eq!(braces_constraint_index(&other), None, "{other:?}");
            assert_eq!(braces_member_name(&other), None, "{other:?}");
        }
    }
    for fixed in [defs(), summary(), arguments(), as_value()] {
        assert_eq!(member_name(&fixed), None, "{fixed:?}");
        assert_eq!(definition_name(&fixed), None, "{fixed:?}");
        assert_eq!(constraint_index(&fixed), None, "{fixed:?}");
        for n in member_names() {
            assert_ne!(member(&n), fixed, "{n:?}");
        }
    }
    assert_ne!(summary(), arguments());
    assert_ne!(as_value(), summary());
    assert_ne!(as_value(), arguments());
    let mut others = vec![defs(), summary(), arguments(), as_value()];
    others.extend(member_names().iter().map(member));
    others.extend(member_names().iter().map(braces_member));
    others.extend(definitions().iter().map(definition));
    for k in POSITIONS {
        others.extend([
            constraint(k),
            guard(k),
            braces_constraint(k),
            braces_guard(k),
        ]);
    }
    for other in &others {
        assert_eq!(element_of(other), None, "{other:?}");
        assert_eq!(count_name(other), None, "{other:?}");
    }
    for e in elements() {
        assert_eq!(member_name(&element(&e)), None, "{e:?}");
        assert_eq!(count_name(&element(&e)), None, "{e:?}");
        assert_eq!(constraint_index(&element(&e)), None, "{e:?}");
        assert_eq!(guard_index(&element(&e)), None, "{e:?}");
    }
    for n in member_names() {
        assert_ne!(count(&n), member(&n), "{n:?}");
        assert_eq!(member_name(&count(&n)), None, "{n:?}");
        assert_eq!(element_of(&count(&n)), None, "{n:?}");
    }
}

#[test]
fn a_typed_step_maps_to_the_core_steps_its_kinds_declare() {
    for n in member_names() {
        assert_eq!(
            core_steps(&[PathStep::Member(n.clone())]),
            Ok(vec![member(&n)])
        );
    }
    for d in definitions() {
        assert_eq!(
            core_steps(&[PathStep::Defs(d.clone())]),
            Ok(vec![defs(), definition(&d)])
        );
    }
    for k in POSITIONS {
        assert_eq!(
            core_steps(&[PathStep::Constraint(k)]),
            Ok(vec![constraint(k)])
        );
        assert_eq!(core_steps(&[PathStep::Guard(k)]), Ok(vec![guard(k)]));
    }
    assert_eq!(core_steps(&[PathStep::Summary]), Ok(vec![summary()]));
    assert_eq!(core_steps(&[PathStep::Arguments]), Ok(vec![arguments()]));
    assert_eq!(core_steps(&[PathStep::AsValue]), Ok(vec![as_value()]));
    assert_eq!(typed(&as_value()), [PathStep::AsValue]);
    assert_ne!(as_value(), member(&name("as_value")));

    let vents = name("vents");
    assert_eq!(
        core_steps(&[PathStep::Count(vents.clone())]),
        Ok(vec![count(&vents)])
    );
    let second = PathElement::Index(2);
    assert_eq!(
        core_steps(&[
            PathStep::Member(vents.clone()),
            PathStep::Element(second.clone())
        ]),
        Ok(vec![member(&vents), element(&second)])
    );
    let intake = PathElement::Key(PathKey::new("intake"));
    assert_eq!(
        core_steps(&[PathStep::Constraint(0), PathStep::Element(intake.clone())]),
        Ok(vec![constraint(0), element(&intake)])
    );
}

#[test]
fn braces_and_the_step_after_are_one_core_step_and_braces_otherwise_no_node() {
    let t = name("t");
    for n in member_names() {
        assert_eq!(
            core_steps(&[
                PathStep::Member(t.clone()),
                PathStep::Braces,
                PathStep::Member(n.clone())
            ]),
            Ok(vec![member(&t), braces_member(&n)]),
            "{n:?}"
        );
    }
    for k in POSITIONS {
        assert_eq!(
            core_steps(&[PathStep::Braces, PathStep::Constraint(k)]),
            Ok(vec![braces_constraint(k)])
        );
        assert_eq!(
            core_steps(&[PathStep::Braces, PathStep::Guard(k)]),
            Ok(vec![braces_guard(k)])
        );
    }
    assert_eq!(core_steps(&[PathStep::Braces]), Err(&PathStep::Braces));
    for after in [
        PathStep::Summary,
        PathStep::Arguments,
        PathStep::Braces,
        PathStep::Element(PathElement::Index(0)),
    ] {
        assert_eq!(
            core_steps(&[PathStep::Braces, after.clone()]),
            Err(&PathStep::Braces),
            "{after:?}"
        );
    }
    assert_eq!(
        core_steps(&[PathStep::Braces, PathStep::Purpose(0)]),
        Err(&PathStep::Braces)
    );
    assert_eq!(
        core_steps(&[PathStep::Braces, PathStep::At(t.clone())]),
        Err(&PathStep::Braces)
    );
    assert_eq!(
        core_steps(&[PathStep::At(t.clone()), PathStep::Member(t.clone())]),
        Ok(vec![at(&t), member(&t)])
    );
}

/// A sub's placement cell is in a space of its own, keyed by the sub's
/// name, so `/at[b]` is no member, count or constrained step of `b`.
#[test]
fn an_at_step_reads_back_as_its_sub_in_a_space_of_its_own() {
    for n in member_names() {
        let step = at(&n);
        assert_eq!(step.space(), Space::Named("at"), "{n:?}");
        assert_eq!(at_name(&step), Some(n.clone()), "{n:?}");
        assert_eq!(
            core_steps(&[PathStep::At(n.clone())]),
            Ok(vec![step.clone()])
        );
        assert_eq!(typed(&step), [PathStep::At(n.clone())], "{n:?}");
        for other in [member(&n), count(&n), constrained(&n), braces_member(&n)] {
            assert_ne!(other, step, "{other:?}");
            assert_eq!(at_name(&other), None, "{other:?}");
        }
        assert_eq!(member_name(&step), None, "{n:?}");
        assert_eq!(count_name(&step), None, "{n:?}");
    }
}

/// The cell of a value handed on by path is in a space of its own, keyed by
/// the path's text, so `/handed[leaf.t]` reads back as its hops and its
/// parameter, and is no member called by either.
#[test]
fn a_handed_step_reads_back_as_its_path_in_a_space_of_its_own() {
    for (through, text) in [
        (vec![name("leaf")], "leaf.t"),
        (vec![name("mid"), name("leaf")], "mid.leaf.t"),
    ] {
        let path = HandedPath::new(through, name("t")).expect("a path passes through a sub");
        let step = handed(&path);
        assert_eq!(step.space(), Space::Named("handed"), "{text}");
        assert_eq!(*step.key(), StepKey::Name(text.into()));
        assert_eq!(handed_path(&step), Some(path), "{text}");
        assert_eq!(member_name(&step), None, "{text}");
        assert_eq!(at_name(&step), None, "{text}");
        assert_eq!(auto_site(&step), None, "{text}");
    }
    for other in [member(&name("t")), at(&name("leaf")), count(&name("leaf"))] {
        assert_eq!(handed_path(&other), None, "{other:?}");
    }
}

/// A connector sub is in a space of its own, keyed by its connect's
/// `k`; written in braces, `/braces` and `/connect[k]` are one core
/// step, as a braces constraint is.
#[test]
fn a_connect_step_reads_back_as_its_k_in_a_space_of_its_own() {
    for k in POSITIONS {
        let step = connect(k);
        assert_eq!(step.space(), Space::Named("connect"), "{k}");
        assert_eq!(connect_index(&step), Some(k));
        assert_eq!(core_steps(&[PathStep::Connect(k)]), Ok(vec![step.clone()]));
        assert_eq!(typed(&step), [PathStep::Connect(k)], "{k}");
        let in_braces = braces_connect(k);
        assert_eq!(braces_connect_index(&in_braces), Some(k));
        assert_eq!(
            core_steps(&[PathStep::Braces, PathStep::Connect(k)]),
            Ok(vec![in_braces.clone()])
        );
        assert_eq!(
            typed(&in_braces),
            [PathStep::Braces, PathStep::Connect(k)],
            "{k}"
        );
        assert_ne!(in_braces, step, "{k}");
        assert_eq!(connect_index(&in_braces), None, "{k}");
        assert_eq!(braces_connect_index(&step), None, "{k}");
        for other in [
            constraint(k),
            guard(k),
            purpose(k),
            braces_constraint(k),
            braces_guard(k),
            element(&PathElement::Index(k)),
        ] {
            assert_ne!(other, step, "{other:?}");
            assert_ne!(other, in_braces, "{other:?}");
            assert_eq!(connect_index(&other), None, "{other:?}");
            assert_eq!(braces_connect_index(&other), None, "{other:?}");
        }
    }
    assert_eq!(
        core_steps(&[PathStep::Connect(0), PathStep::Member(name("len"))]),
        Ok(vec![connect(0), member(&name("len"))])
    );
}

#[test]
fn at_connect_purpose_and_a_member_are_four_distinct_core_steps() {
    let b = name("b");
    let steps = [at(&b), connect(0), purpose(0), member(&b)];
    for (i, one) in steps.iter().enumerate() {
        for other in &steps[i + 1..] {
            assert_ne!(one, other);
        }
    }
}

/// A purpose instance is in a space of its own, keyed by its `k`, so
/// `/purpose[0]` is no constraint, guard or element of position 0.
#[test]
fn a_purpose_step_reads_back_as_its_k_in_a_space_of_its_own() {
    for k in POSITIONS {
        let step = purpose(k);
        assert_eq!(step.space(), Space::Named("purpose"), "{k}");
        assert_eq!(purpose_index(&step), Some(k));
        assert_eq!(core_steps(&[PathStep::Purpose(k)]), Ok(vec![step.clone()]));
        for other in [
            constraint(k),
            guard(k),
            braces_constraint(k),
            braces_guard(k),
            element(&PathElement::Index(k)),
        ] {
            assert_ne!(other, step, "{other:?}");
            assert_eq!(purpose_index(&other), None, "{other:?}");
        }
        assert_eq!(constraint_index(&step), None, "{k}");
        assert_eq!(guard_index(&step), None, "{k}");
        assert_eq!(element_of(&step), None, "{k}");
    }
    for n in member_names() {
        assert_eq!(purpose_index(&member(&n)), None, "{n:?}");
    }
    assert_eq!(
        core_steps(&[PathStep::Purpose(0), PathStep::Constraint(0)]),
        Ok(vec![purpose(0), constraint(0)])
    );
}

fn call_chain(indices: &[u64]) -> CallChain {
    CallChain::new(indices.to_vec()).expect("a chain of one index or more")
}

/// The key of the element in [`through_an_element`].
const ELEMENT_BITS: u128 = 0x0123_4567_89ab_cdef_fedc_ba98_7654_3210;

/// The chain of a call inside an iteration over a set: the
/// quantifier's site, the element, the call's site.
fn through_an_element() -> CallChain {
    CallChain::of_links(vec![
        ChainLink::Number(0),
        ChainLink::Element(ElementKey::new(ELEMENT_BITS)),
        ChainLink::Number(1),
    ])
    .expect("three links")
}

#[test]
fn a_made_step_is_its_chain_of_sites_and_the_made_list_is_apart() {
    for chain in [vec![0], vec![0, 0], vec![3, 1, 7]] {
        let sites: Vec<Link> = chain.iter().map(|&index| Link::Site(index)).collect();
        let typed = call_chain(&chain);
        assert_eq!(
            made(&typed).key(),
            &StepKey::Chain(sites.into()),
            "{chain:?}"
        );
        assert_eq!(
            core_steps(&[PathStep::Member(name("c")), PathStep::Made(typed.clone())]),
            Ok(vec![member(&name("c")), made(&typed)])
        );
    }
    assert_ne!(made(&call_chain(&[0])), made(&call_chain(&[0, 0])));
    assert_eq!(core_steps(&[PathStep::MadeList]), Ok(vec![made_list()]));
    for other in [
        made_list(),
        as_value(),
        member(&name("made")),
        constraint(0),
    ] {
        assert_ne!(other, made(&call_chain(&[0])), "{other:?}");
    }
    assert_ne!(made_list(), member(&name("made")));
}

/// An element link is the core's element link, in a made step and an
/// open step alike, and never a site of the same number.
#[test]
fn an_element_link_maps_to_a_core_element_link() {
    let chain = through_an_element();
    let links: Vec<Link> = vec![Link::Site(0), Link::Element(ELEMENT_BITS), Link::Site(1)];
    assert_eq!(made(&chain).key(), &StepKey::Chain(links.clone().into()));
    assert_eq!(open_chain(&chain).key(), &StepKey::Chain(links.into()));
    assert_eq!(
        core_steps(&[PathStep::Made(chain.clone())]),
        Ok(vec![made(&chain)])
    );
    assert_eq!(
        core_steps(&[PathStep::Open(Some(chain.clone()))]),
        Ok(vec![open_chain(&chain)])
    );
    assert_ne!(made(&chain), open_chain(&chain));
    let element_seven =
        CallChain::of_links(vec![ChainLink::Element(ElementKey::new(7))]).expect("one link");
    assert_ne!(made(&element_seven), made(&call_chain(&[7])));
}

/// A set's member below a forall block over the set is an element
/// step whose key is a chain of its one element link: the element
/// stands where the index would, apart from an index of the same number
/// and from a made or opened instance at a chain of the same link.
#[test]
fn a_set_member_is_an_element_step_holding_its_key_as_one_element_link() {
    let key = ElementKey::new(ELEMENT_BITS);
    let member = PathElement::SetMember(key);
    let step = element(&member);
    let element_space = element(&PathElement::Index(0)).space();
    assert_eq!(step.space(), element_space);
    assert_eq!(
        step.key(),
        &StepKey::Chain([Link::Element(ELEMENT_BITS)].into())
    );
    assert_eq!(element_of(&step), Some(member.clone()));

    let number = u64::try_from(ELEMENT_BITS & u128::from(u64::MAX)).expect("the low bits");
    assert_ne!(step, element(&PathElement::Index(number)));
    let one_link = CallChain::of_links(vec![ChainLink::Element(key)]).expect("a chain of one link");
    for other in [made(&one_link), open_chain(&one_link)] {
        assert_ne!(step, other, "{other:?}");
        assert_eq!(element_of(&other), None, "{other:?}");
    }
    for links in [
        vec![Link::Element(ELEMENT_BITS), Link::Element(ELEMENT_BITS)],
        vec![Link::Site(0)],
        vec![Link::Element(ELEMENT_BITS), Link::Site(0)],
    ] {
        let other = Step::chain(element_space, links.clone());
        assert_eq!(element_of(&other), None, "{links:?}");
    }

    assert_eq!(
        core_steps(&[PathStep::Constraint(0), PathStep::Element(member.clone())]),
        Ok(vec![constraint(0), element(&member)])
    );
    assert_eq!(typed(&step), vec![PathStep::Element(member)]);
}

#[test]
fn an_open_step_is_a_fixed_child_or_a_chain_of_sites_apart_from_made() {
    assert_eq!(
        core_steps(&[PathStep::Member(name("c")), PathStep::Open(None)]),
        Ok(vec![member(&name("c")), open()])
    );
    for chain in [vec![0], vec![2, 1]] {
        let sites: Vec<Link> = chain.iter().map(|&index| Link::Site(index)).collect();
        let typed = call_chain(&chain);
        assert_eq!(
            open_chain(&typed).key(),
            &StepKey::Chain(sites.into()),
            "{chain:?}"
        );
        assert_eq!(
            core_steps(&[PathStep::Open(Some(typed.clone()))]),
            Ok(vec![open_chain(&typed)])
        );
        assert_ne!(open_chain(&typed), made(&typed));
    }
    for other in [
        made_list(),
        as_value(),
        member(&name("open")),
        open_chain(&call_chain(&[0])),
    ] {
        assert_ne!(other, open(), "{other:?}");
    }
}

/// An instance's writer is its declarer, and an element's is its
/// collection's declarer. The instance the steps are below has its writer
/// outside them. A made or an opened instance has none, though it is the
/// writer of what it declares. An element with no collection's step above it
/// has none, since the steps do not say who declares it.
#[test]
fn an_instance_is_written_by_its_declarer_and_a_made_or_opened_one_by_none() {
    let sub = |text: &str| member(&name(text));
    let position = element(&PathElement::Index(0));
    let key = element(&PathElement::Key(PathKey::new("a")));
    let site = call_chain(&[0]);
    for (instance, writer) in [
        (vec![], WriterOf::Outside),
        (vec![sub("m")], WriterOf::Below(&[])),
        (vec![sub("m"), sub("other")], WriterOf::Below(&[sub("m")])),
        (vec![sub("xs"), position.clone()], WriterOf::Below(&[])),
        (
            vec![sub("m"), sub("xs"), key.clone()],
            WriterOf::Below(&[sub("m")]),
        ),
        (
            vec![sub("xs"), key.clone(), sub("leaf")],
            WriterOf::Below(&[sub("xs"), key.clone()]),
        ),
        (vec![sub("d"), made(&site)], WriterOf::NoOne),
        (vec![sub("d"), open()], WriterOf::NoOne),
        (vec![sub("d"), open_chain(&site)], WriterOf::NoOne),
        (
            vec![sub("d"), made(&site), sub("leaf")],
            WriterOf::Below(&[sub("d"), made(&site)]),
        ),
        (vec![position], WriterOf::NoOne),
        (vec![key], WriterOf::NoOne),
    ] {
        assert_eq!(writer_of(&instance), writer, "{instance:?}");
    }
}

/// Sites anchored at a sub, plain, at a keyed entry, and at a keyed
/// entry whose key holds a quote and a bracket, each filling `len`; and
/// one filling `t` of a call inside an iteration over a set.
fn sites() -> Vec<AutoSite> {
    let anchored = |key: Option<&str>| {
        AutoSite::new(
            AutoAnchor::Member {
                name: name("a"),
                key: key.map(PathKey::new),
            },
            vec![AutoSiteSegment::Argument(name("len"))],
        )
        .expect("one segment")
    };
    let in_a_set_iteration = AutoSite::new(
        AutoAnchor::Member {
            name: name("a"),
            key: None,
        },
        vec![
            AutoSiteSegment::Chain(through_an_element()),
            AutoSiteSegment::Argument(name("t")),
        ],
    )
    .expect("a chain and its argument");
    vec![
        anchored(None),
        anchored(Some("k")),
        anchored(Some("say \"hi\"]")),
        in_a_set_iteration,
    ]
}

#[test]
fn an_auto_step_reads_back_as_its_site_and_maps_both_ways() {
    for site in sites() {
        let step = auto(&site);
        assert_eq!(auto_site(&step), Some(site.clone()), "{site:?}");
        assert_eq!(
            core_steps(&[PathStep::Auto(site.clone())]),
            Ok(vec![step.clone()])
        );
        assert_eq!(typed(&step), [PathStep::Auto(site.clone())]);
        assert_eq!(member_name(&step), None, "{site:?}");
        assert_eq!(element_of(&step), None, "{site:?}");
    }
    let [plain, keyed, quoted, in_a_set_iteration] = &sites()[..] else {
        panic!("four sites");
    };
    assert_ne!(auto(plain), auto(keyed));
    assert_ne!(auto(keyed), auto(quoted));
    assert_ne!(auto(plain), auto(in_a_set_iteration));
    assert_eq!(
        made_by(in_a_set_iteration),
        Some(vec![member(&name("a")), made(&through_an_element())])
    );
    assert_eq!(auto_site(&member(&name("a"))), None);
}

/// The site of an `auto` anchored at the member `member`, with its key
/// where it is a keyed entry, then `segments`.
fn constructor_site(member: &str, key: Option<&str>, segments: Vec<AutoSiteSegment>) -> AutoSite {
    AutoSite::new(
        AutoAnchor::Member {
            name: name(member),
            key: key.map(PathKey::new),
        },
        segments,
    )
    .expect("a whole site")
}

fn chain(indices: &[u64]) -> AutoSiteSegment {
    AutoSiteSegment::Chain(CallChain::new(indices.to_vec()).expect("an index or more"))
}

fn argument(text: &str) -> AutoSiteSegment {
    AutoSiteSegment::Argument(name(text))
}

/// The instance made by the call holding a constructor `auto` is the
/// one the anchor's cell, or the cell of the argument written for it,
/// made at the site's chain; an `auto` written as a whole argument is
/// held by no call.
#[test]
fn the_instance_a_constructor_autos_call_makes_is_below_its_anchor() {
    assert_eq!(
        made_by(&constructor_site(
            "d",
            None,
            vec![chain(&[0]), argument("t")]
        )),
        Some(vec![member(&name("d")), made(&call_chain(&[0]))])
    );
    assert_eq!(
        made_by(&constructor_site(
            "d",
            None,
            vec![argument("p"), chain(&[0]), argument("t")]
        )),
        Some(vec![
            member(&name("d")),
            member(&name("p")),
            made(&call_chain(&[0]))
        ])
    );
    assert_eq!(
        made_by(&constructor_site(
            "both",
            None,
            vec![chain(&[1]), argument("t")]
        )),
        Some(vec![member(&name("both")), made(&call_chain(&[1]))])
    );
    assert_eq!(
        made_by(&constructor_site(
            "vents",
            Some("k"),
            vec![argument("len"), chain(&[0]), argument("t")]
        )),
        Some(vec![
            member(&name("vents")),
            element(&PathElement::Key(PathKey::new("k"))),
            member(&name("len")),
            made(&call_chain(&[0])),
        ])
    );
    assert_eq!(
        made_by(&constructor_site("a", None, vec![argument("len")])),
        None
    );
}

#[test]
fn solves_is_a_fixed_child_apart_from_a_member_of_that_name() {
    assert_eq!(core_steps(&[PathStep::Solves]), Ok(vec![solves()]));
    for other in [
        member(&name("solves")),
        problem(),
        summary(),
        as_value(),
        made_list(),
    ] {
        assert_ne!(other, solves(), "{other:?}");
    }
    assert_eq!(member_name(&solves()), None);
}

#[test]
fn the_geometry_children_are_fixed_children_and_a_call_is_keyed_by_its_chain() {
    let c = call_chain(&[1, 0]);
    assert_eq!(core_steps(&[PathStep::Brep]), Ok(vec![brep()]));
    assert_eq!(core_steps(&[PathStep::Mesh]), Ok(vec![mesh()]));
    assert_eq!(core_steps(&[PathStep::Tolerance]), Ok(vec![tolerance()]));
    assert_eq!(core_steps(&[PathStep::Bodies]), Ok(vec![bodies()]));
    assert_eq!(core_steps(&[PathStep::Display]), Ok(vec![display()]));
    assert_eq!(core_steps(&[PathStep::ExportSet]), Ok(vec![export_set()]));
    assert_eq!(core_steps(&[PathStep::Call(c.clone())]), Ok(vec![call(&c)]));
    assert_eq!(typed(&call(&c)), [PathStep::Call(c.clone())]);
    let fixed = [
        brep(),
        mesh(),
        tolerance(),
        bodies(),
        display(),
        export_set(),
    ];
    for (position, step) in fixed.iter().enumerate() {
        assert_eq!(member_name(step), None, "{step:?}");
        for other in [
            summary(),
            problem(),
            as_value(),
            made_list(),
            open(),
            solves(),
        ] {
            assert_ne!(*step, other, "{step:?}");
        }
        for later in &fixed[position + 1..] {
            assert_ne!(step, later);
        }
    }
    for (word, step) in [
        ("brep", brep()),
        ("mesh", mesh()),
        ("tolerance", tolerance()),
        ("bodies", bodies()),
        ("display", display()),
        ("export_set", export_set()),
        ("call", call(&c)),
    ] {
        assert_ne!(member(&name(word)), step, "{word}");
    }
    assert_ne!(call(&c), made(&c));
    assert_ne!(call(&c), open_chain(&c));
    assert_ne!(call(&c), call(&call_chain(&[0, 1])));
    assert!(!is_made_or_opened(&call(&c)));
}

#[test]
fn a_root_is_named_by_its_definitions_path_text() {
    for d in definitions() {
        assert_eq!(
            root(&d).name(),
            InstancePath::new(d.clone()).to_string(),
            "{d:?}"
        );
    }
}

#[test]
fn a_term_step_reads_back_as_its_two_positions_and_no_other_step_does() {
    for (objective, term) in [(0, 0), (0, 1), (1, 0), (7, 3)] {
        assert_eq!(
            super::term_of(&super::term(objective, term)),
            Some((objective, term))
        );
    }
    assert_ne!(super::term(0, 1), super::term(1, 0));
    assert_eq!(super::term_of(&constraint(0)), None);
    assert_eq!(super::term_of(&super::measure()), None);
    assert_ne!(super::measure(), summary());
}

/// Every step a summary counts below its instance types back to the typed
/// step whose core step it is (leaf η #11843): beside a problem's steps, the
/// planning node, a purpose instance, the verdict on arguments, and an
/// opened instance, with or without its chain.
#[test]
fn a_step_a_summary_counts_types_back_to_its_typed_step() {
    let chain = call_chain(&[3, 1]);
    for step in [
        PathStep::Solves,
        PathStep::Purpose(2),
        PathStep::Arguments,
        PathStep::Open(None),
        PathStep::Open(Some(chain.clone())),
        PathStep::Made(chain),
    ] {
        let core = core_steps(std::slice::from_ref(&step))
            .unwrap_or_else(|at| panic!("{at:?} names a core step"));
        let typed_back: Vec<PathStep> = core.iter().flat_map(typed).collect();
        assert_eq!(typed_back, std::slice::from_ref(&step), "{step:?}");
    }
    assert_eq!(
        typed(&open_chain(&call_chain(&[0]))),
        [PathStep::Open(Some(call_chain(&[0])))]
    );
    assert_eq!(typed(&purpose(0)), [PathStep::Purpose(0)]);
    assert_eq!(typed(&solves()), [PathStep::Solves]);
    assert_eq!(typed(&arguments()), [PathStep::Arguments]);
    assert_eq!(typed(&open()), [PathStep::Open(None)]);
}
