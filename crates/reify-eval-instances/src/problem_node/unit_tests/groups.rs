//! The groups a problem's relation carries, and the presence mark (PRD
//! solve-on-the-core 5.3 item 3; specification 1, "Group", "Link"): the
//! unknowns that share a link, with every guard and count taken as
//! "present if", fall into one group; an unknown whose presence another
//! unknown of its own group can affect is marked.

use reify_core::{AutoAnchor, AutoSite, AutoSiteSegment, PathKey, PathStep};

use super::models::{answered_relation, frames, name, root_problem};
use crate::affect::ProblemRelation;
use crate::constraint_name::UnknownName;
use crate::step_map;
use crate::test_support::{compiled, in_entry};

fn member(text: &str) -> UnknownName {
    UnknownName::below_owner(vec![step_map::member(&name(text))])
}

/// The `auto` written for the parameter `parameter` of the sub `sub`.
fn argument_auto(sub: &str, parameter: &str) -> UnknownName {
    let site = AutoSite::new(
        AutoAnchor::Member {
            name: name(sub),
            key: None,
        },
        vec![AutoSiteSegment::Argument(name(parameter))],
    )
    .expect("one segment");
    UnknownName::below_owner(vec![step_map::auto(&site)])
}

/// The `auto` written in the braces of the keyed entry `ms["a"]` for the
/// parameter `path` ends at: its one name, or the hops before it too, where
/// it is a claim.
fn keyed_auto(path: &[&str]) -> UnknownName {
    let site = AutoSite::new(
        AutoAnchor::Member {
            name: name("ms"),
            key: Some(PathKey::new("a")),
        },
        path.iter()
            .map(|hop| AutoSiteSegment::Argument(name(hop)))
            .collect(),
    )
    .expect("an `auto`'s site has a segment per hop and its parameter");
    UnknownName::below_owner(vec![step_map::auto(&site)])
}

/// The relation's groups, each its unknowns.
fn groups(relation: &ProblemRelation) -> Vec<Vec<UnknownName>> {
    relation
        .groups
        .iter()
        .map(|group| group.unknowns.clone())
        .collect()
}

fn groups_of(source: &str, definition: &str) -> Vec<Vec<UnknownName>> {
    groups(&root_problem(source, definition).relation)
}

/// solve-objectives/objective-term-links-only-what-it-reads: a sum's terms,
/// through a `let` too, two objectives, and a constant factor distributed
/// over a sum each tie one unknown, so `rail` and `post` are apart; a
/// product is one term, which ties them.
#[test]
fn an_objective_groups_only_the_unknowns_one_of_its_terms_ties() {
    let source = frames();
    for definition in ["Frame", "FrameLet", "FrameTwo", "FrameScaled"] {
        assert_eq!(
            groups_of(&source, definition),
            [vec![member("rail")], vec![member("post")]],
            "{definition}"
        );
    }
    assert_eq!(
        groups_of(&source, "FrameProd"),
        [vec![member("rail"), member("post")]]
    );
}

/// solve-left-out/left-out-constraint-still-ties: `load / (a * b) <=
/// 200MPa` counts for both, so `a` and `b` are one group.
#[test]
fn a_constraint_that_counts_for_two_unknowns_groups_them() {
    let source = "structure def Tie {\n    param load : Force\n    let a : Length = auto\n    \
                  let b : Length = auto\n    constraint a >= 5mm\n    constraint a <= 3mm\n    \
                  constraint b == 7mm\n    constraint load / (a * b) <= 200MPa\n}\n";
    assert_eq!(groups_of(source, "Tie"), [vec![member("a"), member("b")]]);
}

/// A forall block over a keyed collection ties nothing of itself: its verdict
/// on an entry counts for what that entry is given, so two unknowns given to
/// two entries are two groups, as where the two constraints are written
/// apart. What the body reads beside the element every verdict reads, and it
/// joins them all.
#[test]
fn a_block_over_keyed_entries_groups_only_what_one_verdict_reads_together() {
    let source = |bound: &str| {
        format!(
            "structure def Leaf {{ param t : Length = 1mm }}\n\
             structure def Top {{ let a : Length = auto   let b : Length = auto   \
             let c : Length = auto   sub xs : Keyed<Leaf> {{ \"a\" => {{ t = a }}   \
             \"b\" => {{ t = b }} }}   forall e in self.xs: constraint e.t <= {bound} }}\n"
        )
    };
    let [a, b, c] = ["a", "b", "c"].map(member);
    assert_eq!(
        groups_of(&source("7mm"), "Top"),
        [vec![a.clone()], vec![b.clone()], vec![c.clone()]]
    );
    assert_eq!(groups_of(&source("c"), "Top"), [vec![a, b, c]]);
}

/// Two owner unknowns written into one child whose inner constraint reads
/// both inputs fall in one group, one level down and two (through the
/// child's tie class of its inputs); written into two inputs no link reads
/// together, they stay apart.
#[test]
fn unknowns_a_childs_link_reads_together_are_one_group() {
    let source = "structure def Pair { param p : Length   param q : Length = 1mm   \
                  param c : Length = 1mm   constraint p + q <= 10mm   constraint c >= 0mm }\n\
                  structure def Mid { param a : Length   param b : Length   \
                  sub x : Pair { p = a   q = b } }\n\
                  structure def OwnerP { let x : Length = auto   let y : Length = auto   \
                  sub pr : Pair { p = x   q = y } }\n\
                  structure def OwnerM { let u : Length = auto   let v : Length = auto   \
                  sub m : Mid { a = u   b = v } }\n\
                  structure def OwnerC { let x : Length = auto   let y : Length = auto   \
                  sub pr : Pair { p = x   c = y } }\n";
    let both = [vec![member("x"), member("y")]];
    assert_eq!(groups_of(source, "OwnerP"), both);
    assert_eq!(
        groups_of(source, "OwnerM"),
        [vec![member("u"), member("v")]],
        "`Mid`'s own sub is called `x`, so its writer's unknowns are not"
    );
    assert_eq!(
        groups_of(source, "OwnerC"),
        [vec![member("x")], vec![member("y")]]
    );
}

/// A term of an objective the owner writes in a sub's braces is a link of its
/// unknowns as a term of its own objective is (#13156): a product of two of
/// its names is one term, which ties them; a sum has a term for each, which
/// ties nothing; and one term over two of the sub's parameters, which the
/// owner gives them for, ties them.
#[test]
fn a_term_in_a_subs_braces_groups_the_unknowns_it_reads() {
    let source = "structure def Leaf { param t : Length = 1mm   param w : Length = 1mm }\n\
                  structure def Product { let a : Length = auto   let b : Length = auto   \
                  sub other : Leaf { minimize self.a * self.b } }\n\
                  structure def Sum { let a : Length = auto   let b : Length = auto   \
                  sub other : Leaf { minimize self.a + self.b } }\n\
                  structure def Given { let a : Length = auto   let b : Length = auto   \
                  sub other : Leaf { t = self.a   w = self.b   minimize abs(t - w) } }\n";
    let one = [vec![member("a"), member("b")]];
    assert_eq!(groups_of(source, "Product"), one);
    assert_eq!(groups_of(source, "Given"), one);
    assert_eq!(
        groups_of(source, "Sum"),
        [vec![member("a")], vec![member("b")]]
    );
}

/// unknowns/guarded-sub-auto-controlled-by-owner-unknown-left-open: `x`
/// controls the guard of the sub `b`, for which the owner writes `len =
/// auto`; `x` reaches `b` whole, so the two are one group, and the `auto`,
/// whose presence `x` can affect, is marked. Where the guard reads no
/// unknown, the `auto` is alone and not marked.
#[test]
fn an_unknown_whose_presence_its_group_can_affect_is_marked() {
    let source = "structure def Beam { param len : Length   constraint len >= 10mm   \
                  constraint len <= 10mm }\n\
                  structure def Asm {\n    let x : Length = auto\n    constraint x == 20mm\n    \
                  sub b : Beam where x > 15mm { len = auto }\n}\n\
                  structure def AsmOn {\n    param on : Bool = true\n    let x : Length = auto\n    \
                  constraint x == 20mm\n    sub b : Beam where on { len = auto }\n}\n";
    let len = argument_auto("b", "len");
    let asm = root_problem(source, "Asm").relation;
    assert_eq!(groups(&asm), [vec![member("x"), len.clone()]]);
    assert_eq!(asm.groups[0].marked, std::slice::from_ref(&len));
    let on = root_problem(source, "AsmOn").relation;
    assert_eq!(groups(&on), [vec![member("x")], vec![len.clone()]]);
    assert!(
        on.groups.iter().all(|group| group.marked.is_empty()),
        "{:#?}",
        on.groups
    );
    let group = on.group_of(&len).expect("`len`'s `auto` is in a group");
    assert_eq!(group.unknowns, [len]);
}

/// The instance layer groups a problem's unknowns by the links the second
/// output's pass groups a definition's inputs by. Each model is written
/// twice: with its members `let`s written `auto`, whose groups the problem
/// of a root lists; and with them parameters, whose tie classes the pass
/// records for an owner writing it. Both name the same groups, on the
/// Frame family, `Tie`, owners whose members meet one level down and two,
/// and one whose members meet in a term it writes in a sub's braces. (A parameter written `auto` would not do for the first form: the
/// relation of a parameter already follows its own solve's group.)
#[test]
fn the_groups_agree_with_the_tie_classes_the_pass_records() {
    let models = [
        ("Frame", "rail post", "minimize rail + post"),
        (
            "FrameLet",
            "rail post",
            "let total = rail + post   minimize total",
        ),
        ("FrameTwo", "rail post", "minimize rail   minimize post"),
        ("FrameProd", "rail post", "minimize rail * post"),
        ("FrameScaled", "rail post", "minimize 2 * (rail + post)"),
        ("Tie", "a b", "constraint load / (a * b) <= 200MPa"),
        ("OwnerP", "x y", "sub pr : Pair { p = x   q = y }"),
        ("OwnerC", "x y", "sub pr : Pair { p = x   c = y }"),
        ("OwnerM", "u v", "sub m : Mid { a = u   b = v }"),
        (
            "OwnerB",
            "x y",
            "sub pr : Pair { p = 1mm   minimize self.x * self.y }",
        ),
    ];
    let mut source = String::from(
        "structure def Pair { param p : Length   param q : Length = 1mm   \
         param c : Length = 1mm   constraint p + q <= 10mm   constraint c >= 0mm }\n\
         structure def Mid { param a : Length   param b : Length   \
         sub x : Pair { p = a   q = b } }\n",
    );
    for (model, members, rest) in models {
        let forms = [
            (model.to_owned(), "let", "auto"),
            (format!("{model}Given"), "param", "1mm"),
        ];
        for (definition, keyword, written) in forms {
            let declared: String = members
                .split(' ')
                .map(|member| {
                    format!(
                        "{keyword} {member} : Length = {written}   constraint {member} >= 1mm   "
                    )
                })
                .collect();
            source.push_str(&format!(
                "structure def {definition} {{ param load : Force = 1N   {declared}{rest} }}\n"
            ));
        }
        source.push_str(&format!(
            "structure def {model}Owner {{ sub d : {model}Given }}\n"
        ));
    }
    let definitions = compiled(&source);
    for (model, members, _) in models {
        let listed: Vec<&str> = members.split(' ').collect();
        let mut grouped: Vec<Vec<String>> = groups_of(&source, model)
            .into_iter()
            .map(|group| {
                group
                    .iter()
                    .map(|unknown| match unknown.typed().as_slice() {
                        [PathStep::Member(member)] => member.as_str().to_owned(),
                        other => panic!("`{model}` lists only its members: {other:?}"),
                    })
                    .collect()
            })
            .collect();
        let owner = &definitions
            .get(&in_entry(&format!("{model}Owner")))
            .unwrap_or_else(|| panic!("the source defines `{model}Owner`"))
            .members;
        let mut classes: Vec<Vec<String>> = owner
            .affects()
            .below_ties
            .iter()
            .filter(|below| below.steps == [PathStep::Member(name("d"))])
            .flat_map(|below| &below.classes)
            .map(|class| {
                class
                    .inputs
                    .iter()
                    .map(|member| member.as_str())
                    .filter(|member| listed.contains(member))
                    .map(str::to_owned)
                    .collect::<Vec<_>>()
            })
            .filter(|class| !class.is_empty())
            .collect();
        for group in grouped.iter_mut().chain(classes.iter_mut()) {
            group.sort();
        }
        grouped.sort();
        classes.sort();
        assert_eq!(grouped, classes, "`{model}`'s groups and its tie classes");
    }
}

/// The claim `auto[sub.hops.parameter]` written on the sub `sub`.
fn claim(sub: &str, hops: &[&str], parameter: &str) -> UnknownName {
    let site = AutoSite::new(
        AutoAnchor::Member {
            name: name(sub),
            key: None,
        },
        hops.iter()
            .chain([&parameter])
            .map(|hop| AutoSiteSegment::Argument(name(hop)))
            .collect(),
    )
    .expect("a claim's site has a segment per hop and its parameter");
    UnknownName::below_owner(vec![step_map::auto(&site)])
}

/// solve-claims/claim-through-a-guarded-sub: `TopG3`'s claim is present
/// under its hop's guard, `MidWide`'s `wide`, which `TopG3` writes from
/// `u`; the constraint on `m.leaf.t` and `u` puts the two in one group, so
/// the claim, whose presence `u` can affect, is marked (leaf ψ₄ #12087).
/// `TopG1`'s hop guard reads nothing of its writer: its claim is alone and
/// not marked.
#[test]
fn a_claim_whose_hop_guard_its_group_can_affect_is_marked() {
    const SOURCE: &str =
        include_str!("../../../tests/corpus/solve-claims/claim-through-a-guarded-sub.ri");
    let claimed = claim("m", &["leaf"], "t");
    let g3 = root_problem(SOURCE, "TopG3").relation;
    assert_eq!(groups(&g3), [vec![member("u"), claimed.clone()]]);
    assert_eq!(g3.groups[0].marked, std::slice::from_ref(&claimed));
    let g1 = root_problem(SOURCE, "TopG1").relation;
    assert_eq!(groups(&g1), [vec![claimed]]);
    assert!(g1.groups[0].marked.is_empty(), "{:#?}", g1.groups);
}

/// A claim's own guard, written on it in the braces, marks it as the guard
/// of an `auto` written there by name does, on a sub and on a keyed entry:
/// `u` can affect the guard and shares a constraint with the claim, whether
/// the guard reads `u` itself, a `let` that reads it, or a member of another
/// sub it is given to. A guard that only what is fixed can affect, another
/// member of that sub included, marks neither (leaf ψ₄ #12087).
#[test]
fn a_claim_whose_own_guard_its_group_can_affect_is_marked() {
    let relation = |sub: &str, read: &str, guard: &str| {
        let source = format!(
            "structure def LeafD {{ param t : Length = 1mm }}\n\
             structure def Mid {{ sub leaf : LeafD }}\n\
             structure def Q {{ param w : Length = 1mm   param z : Length = 8mm }}\n\
             structure def Top {{ param on : Bool = true   let u : Length = auto   \
             constraint u >= 6mm   let big : Bool = u > 5mm   sub q : Q {{ w = self.u }}   {} \
             constraint {read}.t <= self.u }}\n",
            sub.replace("GUARD", guard),
        );
        root_problem(&source, "Top").relation
    };
    for (sub, read, claimed) in [
        (
            "sub m : LeafD { t = auto where GUARD }",
            "self.m",
            argument_auto("m", "t"),
        ),
        (
            "sub m : Mid { leaf.t = auto where GUARD }",
            "self.m.leaf",
            claim("m", &["leaf"], "t"),
        ),
        (
            "sub ms : Keyed<LeafD> { \"a\" => { t = auto where GUARD } }",
            "ms[\"a\"]",
            keyed_auto(&["t"]),
        ),
        (
            "sub ms : Keyed<Mid> { \"a\" => { leaf.t = auto where GUARD } }",
            "ms[\"a\"].leaf",
            keyed_auto(&["leaf", "t"]),
        ),
    ] {
        for (guard, marked) in [
            ("self.u > 5mm", true),
            ("self.big", true),
            ("self.q.w > 5mm", true),
            ("self.on", false),
            ("self.q.z > 5mm", false),
        ] {
            let relation = relation(sub, read, guard);
            assert_eq!(
                groups(&relation),
                [vec![member("u"), claimed.clone()]],
                "`{sub}` where {guard}"
            );
            let expected = if marked {
                std::slice::from_ref(&claimed)
            } else {
                &[]
            };
            assert_eq!(relation.groups[0].marked, expected, "`{sub}` where {guard}");
        }
    }
}

/// An `auto` guarded by a parameter the same braces write `auto` is marked:
/// the two share a constraint inside the sub, so its own group can affect
/// whether it is present. By name and by path, on a sub and on a keyed
/// entry. A guard on a parameter that keeps its default marks nothing, and
/// the group is the same.
///
/// Reproducer for defect `followup:12087:braces-guard-reads-sibling-auto`.
#[test]
fn an_auto_guarded_by_another_auto_of_its_braces_is_marked() {
    for (sub, x, guarded) in [
        (
            "sub m : L2 { x = auto   t = auto where GUARD }",
            argument_auto("m", "x"),
            argument_auto("m", "t"),
        ),
        (
            "sub m : M2 { x = auto   leaf.t = auto where GUARD }",
            argument_auto("m", "x"),
            claim("m", &["leaf"], "t"),
        ),
        (
            "sub ms : Keyed<L2> { \"a\" => { x = auto   t = auto where GUARD } }",
            keyed_auto(&["x"]),
            keyed_auto(&["t"]),
        ),
        (
            "sub ms : Keyed<M2> { \"a\" => { x = auto   leaf.t = auto where GUARD } }",
            keyed_auto(&["x"]),
            keyed_auto(&["leaf", "t"]),
        ),
    ] {
        for (guard, marked) in [("x > 5mm", true), ("k > 5mm", false)] {
            let source = format!(
                "structure def LeafD {{ param t : Length = 1mm }}\n\
                 structure def L2 {{ param t : Length = 1mm   param x : Length = 2mm   \
                 param k : Length = 8mm   constraint t <= x }}\n\
                 structure def M2 {{ sub leaf : LeafD   param x : Length = 2mm   \
                 param k : Length = 8mm   constraint self.leaf.t <= x }}\n\
                 structure def Top {{ {} }}\n",
                sub.replace("GUARD", guard),
            );
            let relation = root_problem(&source, "Top").relation;
            assert_eq!(
                groups(&relation),
                [vec![x.clone(), guarded.clone()]],
                "`{sub}` where {guard}"
            );
            let expected = if marked {
                std::slice::from_ref(&guarded)
            } else {
                &[]
            };
            assert_eq!(relation.groups[0].marked, expected, "`{sub}` where {guard}");
        }
    }
}

/// A value the declarer gives an `auto` parameter under a guard, where the
/// guard reads an `auto` the instance writes for a sub of its own, marks the
/// parameter: `Bar`'s solve decides `leaf.t`, which its constraint ties to
/// `t`, and `leaf.t` decides whether `t` is given the value or is an unknown.
#[test]
fn a_parameter_given_under_a_guard_its_group_decides_below_is_marked() {
    let source = "structure def LeafD { param t : Length = 1mm }\n\
                  structure def Bar { param t : Length = auto   sub leaf : LeafD { t = auto }   \
                  constraint t <= self.leaf.t   constraint self.leaf.t >= 6mm }\n\
                  structure def Top { sub m : Bar { t = 3mm where leaf.t > 5mm } }\n";
    let relation = answered_relation(source, &["Top"], "Top.m/problem");
    assert_eq!(
        groups(&relation),
        [vec![member("t"), argument_auto("leaf", "t")]]
    );
    assert_eq!(relation.groups[0].marked, [member("t")]);
}

/// Unknowns only arguments that paths from further out replace tie are
/// apart (#13149): `Mid`'s `a` and `b`, given to one leaf, and `Top`'s, of
/// which one is given to a parameter only the replaced argument reads.
/// Written nothing further out, `Mid`'s are one group.
#[test]
fn unknowns_a_replaced_argument_alone_ties_are_apart() {
    let own = "param a : Length = auto   param b : Length = auto";
    let leaf = "structure def Leaf { param t : Length = 1mm   param s : Length = 1mm   constraint \
                t + s <= 9mm }\n";
    let source = format!(
        "{leaf}structure def Mid {{ {own}   sub leaf : Leaf {{ t = self.a   s = self.b }} }}\n\
         structure def Top {{ sub m : Mid {{ leaf.t = 1mm }}   sub free : Mid }}\n\
         structure def MidP {{ param p : Length = 1mm   sub leaf : Leaf {{ t = self.p }} }}\n\
         structure def Up {{ {own}   sub m : MidP {{ p = self.a   leaf.t = self.b }} }}\n"
    );
    let grouped = |root: &str, path: &str| {
        groups(&answered_relation(
            &source,
            &[root],
            &format!("{path}/problem"),
        ))
    };
    let apart = [vec![member("a")], vec![member("b")]];
    assert_eq!(grouped("Top", "Top.m"), apart);
    assert_eq!(grouped("Up", "Up"), apart);
    assert_eq!(grouped("Top", "Top.free"), [vec![member("a"), member("b")]]);
}
