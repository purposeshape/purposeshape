//! The unknowns a table writes as arguments (PRD 5.6, design 6.2 and 6.3):
//! each `auto` written as an argument of a sub, in braces or a call, of a
//! keyed collection's entry, or of a typed connect's connector, at
//! `/auto[connect[k].parameter]`; a single sub's placement written
//! `at auto`, at `/auto[sub/at]`; and each `auto` written as a constructor
//! call's argument that rule F anchors, in a `param`'s default or a `let`'s
//! value, or in a sub's call-form argument (reify-eval-source's
//! `auto_anchors`). Each is an unknown of the instance whose text wrote it,
//! a cell at `/auto[site]` below that instance ([`crate::auto_sites`]),
//! present under the guard tests of the member it is written in or for, an
//! else branch's or a match arm's included, and an argument written in
//! braces under its own braces guard too, a cell of the instance it is
//! written for. An `auto` written by path in a sub's or keyed entry's
//! braces, a claim (leaf ψ₄, introduced by #12087), is one too, at
//! `/auto[m.leaf.t]`, present under the guard tests of each hop of its
//! path as well, which the second output records for the writer's table.
//! Of several arguments for one target only the one that holds is an
//! unknown ([`crate::written_arguments::holding`]): the first in one
//! braces body, and none an argument from further out replaces.
//!
//! This is the one enumeration of them: the instance declares a cell for
//! each, and its problem lists each, so the two agree by construction, as
//! [`crate::placement`] makes them agree on guards. The autos of a name
//! whose several declarations are not built
//! ([`crate::name_declarations::unbuilt_names`]) are left out: the instance
//! answers the name not built, and its problem is refused.

use reify_core::{AutoSite, PathElement, PathName, Type};
use reify_eval_core::Step;
use reify_eval_source::{
    Argument, At, ClaimHops, CollectionMember, ConstructorAuto, Member, MemberKind, MemberTable,
    PathArgument,
};

use crate::auto_sites::AutosAt;
use crate::failure::Unbuilt;
use crate::guards::GuardTest;
use crate::name_declarations;
use crate::placement::{Placement, each_member};
use crate::problem::{GuardAt, PlacementAuto};
use crate::step_map;
use crate::table_site::TableSite;
use crate::written_arguments::{WrittenArguments, WrittenFor, own_argument_holds};

/// An `auto` written as an argument, or as a constructor call's argument.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub(crate) struct ArgumentUnknown {
    pub(crate) site: AutoSite,
    /// The guard cells of the member it is written in or for, of the
    /// instance that wrote it, outermost first.
    pub(crate) guards: Vec<GuardTest>,
    /// The steps, below the instance that wrote it, of the braces guard
    /// cell it is written under, a cell of the instance it is written for,
    /// where it has one.
    pub(crate) written_under: Option<Vec<Step>>,
    /// For a claim, an `auto` written by path (leaf ψ₄, introduced by
    /// #12087), the guard tests of each hop of its path, outermost hop
    /// first, each a guard cell of the instance declaring the hop, by its
    /// steps below the instance that wrote the claim: it is present only
    /// where each holds, read after `written_under`. None for every other
    /// unknown. Not built where a hop's name has several declarations
    /// ([`Unbuilt::SeveralDeclarations`]), or where the second output
    /// records no claim, its path resolving to no parameter, a compile
    /// error ([`Unbuilt::Unknown`]).
    pub(crate) hop_guards: Result<Vec<GuardAt>, Unbuilt>,
    /// For a single sub's placement written `at auto`, how that `auto` is
    /// written; `None` for every other site.
    pub(crate) placement: Option<PlacementAuto>,
    /// Its declared value type: the type of the parameter that receives
    /// it, an argument's or a constructor call's argument's, a claim's from
    /// the second output's record of it ([`ClaimHops::value_type`]), however
    /// each hop of its path is declared; none where that
    /// type is not known and for a placement. Its sort is computed from it
    /// ([`crate::problem::UnknownSort::of_value_type`]).
    pub(crate) value_type: Option<Type>,
}

impl ArgumentUnknown {
    /// The guard tests it is present under beyond its member's, outermost
    /// first, each by its steps below the instance that wrote it: its own
    /// braces guard holding, then each hop's guard tests, where it has
    /// them. The one list its cell reads and its writer's problem lists.
    pub(crate) fn written_under_tests(&self) -> Vec<GuardAt> {
        self.written_under
            .iter()
            .cloned()
            .map(GuardAt::holding)
            .chain(self.hop_guards.iter().flatten().cloned())
            .collect()
    }
}

/// What the unknowns the members of one table write are listed against:
/// the claims the second output records for the table (reify-eval-source's
/// `TableAffects::claims`), and the arguments its instance is given, whose
/// lines say which of its own arguments an argument from further out
/// replaces; none for a braces table, whose subs are handed no line.
#[derive(Debug, Clone, Copy)]
pub(crate) struct WrittenIn<'a> {
    claims: &'a [ClaimHops],
    arguments: Option<&'a WrittenArguments>,
}

impl<'a> WrittenIn<'a> {
    /// For `table`, whose instance is given `arguments`.
    pub(crate) fn of(table: &'a MemberTable, arguments: Option<&'a WrittenArguments>) -> Self {
        Self {
            claims: &table.affects().claims,
            arguments,
        }
    }

    /// For each writer of the parameter `parameter` below the subs `below`
    /// of the sub `sub` from further out than the table, outermost first,
    /// whether it is guarded.
    fn outer(&self, sub: &PathName, below: &[PathName], parameter: &PathName) -> Vec<bool> {
        self.arguments
            .map(|arguments| arguments.handed_guards(sub, below, parameter))
            .unwrap_or_default()
    }

    /// The second output's record of the claim at `site`.
    fn claim(&self, site: &AutoSite) -> Option<&'a ClaimHops> {
        self.claims.iter().find(|claim| claim.site == *site)
    }

    /// The guard tests of each hop of `claim`, as
    /// [`ArgumentUnknown::hop_guards`] holds them.
    fn hop_guards(claim: Option<&ClaimHops>) -> Result<Vec<GuardAt>, Unbuilt> {
        let claim = claim.ok_or(Unbuilt::Unknown)?;
        let mut guards = Vec::new();
        for hop in &claim.hops {
            let [tests] = hop.declarations.as_slice() else {
                return Err(Unbuilt::SeveralDeclarations);
            };
            let steps = step_map::core_steps(&hop.steps)
                .expect("a hop's instance is reached by members and keyed elements");
            guards.extend(tests.iter().map(|test| {
                GuardAt {
                    steps: steps
                        .iter()
                        .cloned()
                        .chain([step_map::guard(test.index)])
                        .collect(),
                    condition: test.condition.clone(),
                }
            }));
        }
        Ok(guards)
    }
}

/// Each `auto` the members of `table`, written at `site` for an instance
/// given `arguments`, write as arguments, in table order, but those of a
/// name of [`name_declarations::unbuilt_names`], which the instance answers
/// are not built, and whose problem it refuses.
pub(crate) fn of_table(
    table: &MemberTable,
    site: TableSite<'_>,
    arguments: Option<&WrittenArguments>,
) -> Vec<ArgumentUnknown> {
    let unbuilt = name_declarations::unbuilt_names(table, site);
    let written_in = WrittenIn::of(table, arguments);
    let mut unknowns = Vec::new();
    each_member(
        table,
        site,
        &Placement::default(),
        &mut |member, placement| {
            if member
                .name
                .as_ref()
                .is_none_or(|name| !unbuilt.contains(name))
            {
                unknowns.extend(of_member(member, placement, site, &written_in));
            }
        },
    );
    unknowns
}

/// Each `auto` `member`, written at `site` and `placement` in the table
/// `written_in` describes, writes as an argument, as an anchored
/// constructor call's argument, or as a placement: its own expression's,
/// then a sub's placement and arguments', by name then by path, each of a
/// keyed collection's entries', or a connector's, in written order. What an
/// argument writes, itself `auto` or an `auto` in the constructor call it
/// is, is listed only where the argument holds for its target
/// ([`own_argument_holds`]): the cell of what it is written for reads by
/// that rule, so no unknown is listed that no cell reads, but a claim an
/// argument further in is also written for under a guard
/// ([`crate::written_arguments`]).
pub(crate) fn of_member(
    member: &Member,
    placement: &Placement,
    site: TableSite<'_>,
    written_in: &WrittenIn<'_>,
) -> Vec<ArgumentUnknown> {
    let guards = placement.under(site, member.guard);
    let unknown = |site: AutoSite, written_under: Option<Vec<Step>>| ArgumentUnknown {
        site,
        guards: guards.clone(),
        written_under,
        hop_guards: Ok(Vec::new()),
        placement: None,
        value_type: None,
    };
    let constructor_auto = |site: AutoSite, auto: &ConstructorAuto| ArgumentUnknown {
        value_type: auto.parameter_type.clone(),
        ..unknown(site, None)
    };
    let under = |at: &[Step], argument: &Argument| {
        argument.guard.map(|guard| {
            let braces_guard = step_map::braces_guard(guard.index);
            at.iter().cloned().chain([braces_guard]).collect()
        })
    };
    // The arguments written for one member: `outer` gives, for an
    // argument's path below the member and its parameter, whether each
    // writer of that target from further out is guarded.
    let written = |written_for: WrittenFor,
                   at: Vec<Step>,
                   arguments: &[Argument],
                   paths: &[PathArgument],
                   outer: &dyn Fn(&[PathName], &PathName) -> Vec<bool>| {
        let mut found = Vec::new();
        for argument in arguments {
            let autos_at = written_for.autos_at(&argument.parameter);
            let own: Vec<&Argument> = arguments
                .iter()
                .filter(|written| written.parameter == argument.parameter)
                .collect();
            if !own_argument_holds(&outer(&[], &argument.parameter), &own, argument) {
                continue;
            }
            if argument.unknown {
                found.extend(autos_at.whole_argument().map(|whole| ArgumentUnknown {
                    value_type: argument.parameter_type.clone(),
                    ..unknown(whole, under(&at, argument))
                }));
            }
            found.extend(
                argument
                    .constructor_autos
                    .iter()
                    .map(|auto| constructor_auto(autos_at.site(auto), auto)),
            );
        }
        for path in paths.iter().filter(|path| path.argument.unknown) {
            let argument = &path.argument;
            let own: Vec<&Argument> = paths
                .iter()
                .filter(|written| {
                    written.through == path.through
                        && written.argument.parameter == argument.parameter
                })
                .map(|written| &written.argument)
                .collect();
            if own_argument_holds(&outer(&path.through, &argument.parameter), &own, argument) {
                let site = written_for.path_site(&path.through, &argument.parameter);
                let claim = written_in.claim(&site);
                found.push(ArgumentUnknown {
                    hop_guards: WrittenIn::hop_guards(claim),
                    value_type: claim.and_then(|claim| claim.value_type.clone()),
                    ..unknown(site, under(&at, argument))
                });
            }
        }
        found
    };
    let handed_none = |_: &[PathName], _: &PathName| Vec::new();
    if let Some(connection) = &member.connection {
        return connection
            .connector
            .iter()
            .flat_map(|connector| {
                written(
                    WrittenFor::connector(connection.index),
                    vec![site.connect_step(connection.index)],
                    &connector.arguments,
                    &[],
                    &handed_none,
                )
            })
            .collect();
    }
    let Some(name) = &member.name else {
        return Vec::new();
    };
    let own = AutosAt::of_own_unit(member);
    let mut unknowns: Vec<ArgumentUnknown> = own
        .iter()
        .flat_map(|own| {
            member
                .constructor_autos
                .iter()
                .map(|auto| constructor_auto(own.site(auto), auto))
        })
        .collect();
    if let Some(At::Auto(form)) = &member.at {
        unknowns.push(ArgumentUnknown {
            placement: Some(PlacementAuto::of(form, site)),
            ..unknown(AutosAt::placement_of(name), None)
        });
    }
    let at = step_map::member(name);
    match (member.kind, &member.collection) {
        (MemberKind::Sub, _) => unknowns.extend(written(
            WrittenFor::member(name.clone(), None),
            vec![at],
            &member.arguments,
            &member.path_arguments,
            &|below, parameter| written_in.outer(name, below, parameter),
        )),
        (MemberKind::Collection, Some(CollectionMember::Keyed(entries))) => {
            for entry in entries {
                let element = step_map::element(&PathElement::Key(entry.key.clone()));
                unknowns.extend(written(
                    WrittenFor::member(name.clone(), Some(entry.key.clone())),
                    vec![at.clone(), element],
                    &entry.arguments,
                    &entry.path_arguments,
                    &handed_none,
                ));
            }
        }
        _ => {}
    }
    unknowns
}

#[cfg(test)]
mod tests {
    use reify_core::{AutoAnchor, AutoSite, AutoSiteSegment, CallChain, PathKey, PathName, Type};
    use reify_eval_source::{BranchCondition, DefinitionList};

    use super::{ArgumentUnknown, of_table};
    use crate::failure::{InstanceFailure, Unbuilt};
    use crate::guards::GuardTest;
    use crate::member_kinds::MemberKinds;
    use crate::problem::GuardAt;
    use crate::problem_node::problem_of;
    use crate::step_map;
    use crate::table_site::TableSite;
    use crate::test_support::{compiled, in_entry, written_by};
    use crate::written_arguments::{WrittenArguments, WrittenFor};

    fn site_of(sub: &PathName, key: Option<&PathKey>, parameter: &PathName) -> AutoSite {
        WrittenFor::member(sub.clone(), key.cloned()).unknown_site(parameter)
    }

    /// Subs writing `auto` in braces, guarded, and in a call; a sub under a
    /// guard; a keyed entry; and a sub in an else branch.
    const SOURCE: &str = "structure def Beam { param len : Length = 1mm  param t : Length = \
                          1mm }\nstructure def Asm { param on : Bool = true  sub a : Beam { len \
                          = auto  t = auto where on }  sub b = Beam(len: auto)  where on { sub \
                          c : Beam { len = auto } } else { sub d : Beam { len = auto } }  sub \
                          vents : Keyed<Beam> { \"k\" => { len = auto } } }\n";

    fn name(text: &str) -> PathName {
        PathName::new(text).expect("an identifier")
    }

    /// The test that the guard `k` of the definition is false.
    fn else_of(k: u64) -> GuardTest {
        GuardTest {
            guard: step_map::guard(k),
            condition: BranchCondition::GuardFalse,
        }
    }

    #[test]
    fn each_auto_argument_is_listed_with_its_instance_guards_and_braces_guard() {
        let definitions = compiled(SOURCE);
        let asm = in_entry("Asm");
        let table = &definitions.get(&asm).expect("SOURCE defines Asm").members;
        let unknowns = of_table(table, TableSite::Definition(&asm), None);
        let listed: Vec<_> = unknowns
            .iter()
            .map(|unknown| {
                (
                    unknown.site.clone(),
                    unknown.guards.clone(),
                    unknown.written_under.clone(),
                )
            })
            .collect();
        let member = |text: &str| step_map::member(&name(text));
        let len = name("len");
        assert_eq!(
            listed,
            [
                (site_of(&name("a"), None, &len), vec![], None),
                (
                    site_of(&name("a"), None, &name("t")),
                    vec![],
                    Some(vec![member("a"), step_map::braces_guard(0)])
                ),
                (site_of(&name("b"), None, &len), vec![], None),
                (
                    site_of(&name("c"), None, &len),
                    vec![GuardTest::holding(step_map::guard(0))],
                    None
                ),
                (site_of(&name("d"), None, &len), vec![else_of(0)], None),
                (
                    site_of(&name("vents"), Some(&PathKey::new("k")), &len),
                    vec![],
                    None
                ),
            ],
            "`d`, in an else branch, writes one under its guard false"
        );
    }

    /// `auto`s written as constructor calls' arguments: in a `let`'s value,
    /// in a guarded sub's call-form argument, in a `where` block's
    /// then-branch, and in its else branch.
    const CONSTRUCTOR_AUTOS: &str = "structure def Plate { param t : Length }\n\
                                     structure def Widget { param p : Plate }\n\
                                     structure def Made { param on : Bool = true  let d = \
                                     Plate(t: auto)  sub w = Widget(p: Plate(t: auto)) where on  \
                                     where on { let x = Plate(t: auto) } else { let y = Plate(t: \
                                     auto) } }\n";

    /// The site of the `auto` given `t` by the call at chain `[0]` that
    /// `member`'s own expression, or its argument `argument`, writes.
    fn constructor_site(member: &str, argument: Option<&str>) -> AutoSite {
        let anchor = AutoAnchor::Member {
            name: name(member),
            key: None,
        };
        let segments = argument
            .map(|argument| AutoSiteSegment::Argument(name(argument)))
            .into_iter()
            .chain([
                AutoSiteSegment::Chain(CallChain::new(vec![0]).expect("one index")),
                AutoSiteSegment::Argument(name("t")),
            ])
            .collect();
        AutoSite::new(anchor, segments).expect("each chain followed by its argument")
    }

    #[test]
    fn each_anchored_constructor_auto_is_listed_with_its_members_guards_and_no_braces_guard() {
        let definitions = compiled(CONSTRUCTOR_AUTOS);
        let made = in_entry("Made");
        let table = &definitions.get(&made).expect("defines Made").members;
        let listed: Vec<_> = of_table(table, TableSite::Definition(&made), None)
            .into_iter()
            .map(|unknown| (unknown.site, unknown.guards, unknown.written_under))
            .collect();
        assert_eq!(
            listed,
            [
                (constructor_site("d", None), vec![], None),
                (
                    constructor_site("w", Some("p")),
                    vec![GuardTest::holding(step_map::guard(0))],
                    None
                ),
                (
                    constructor_site("x", None),
                    vec![GuardTest::holding(step_map::guard(1))],
                    None
                ),
                (constructor_site("y", None), vec![else_of(1)], None),
            ],
            "`y`, in an else branch, writes one under its guard false"
        );
    }

    /// Claims, `auto`s written by path (leaf ψ₄ #12087): through a plain
    /// sub, a guarded member, under an own braces guard, through a guarded
    /// hop, through two hops the first guarded, a keyed entry's, and through
    /// a hop declared in both arms of a `where` block.
    const CLAIMS: &str = "structure def Leaf { param t : Length = auto  constraint t >= 3mm }\n\
                          structure def Mid { sub leaf : Leaf }\n\
                          structure def MidG { param has_leaf : Bool = true  sub leaf : Leaf \
                          where has_leaf }\n\
                          structure def Top { sub m : Mid { leaf.t = auto } }\n\
                          structure def TopOwn { param on : Bool = true  where on { sub m : Mid \
                          { leaf.t = auto } } }\n\
                          structure def TopGuarded { sub m : MidG { has_leaf = false  leaf.t = \
                          auto where has_leaf } }\n\
                          structure def TopG1 { sub m : MidG { leaf.t = auto } }\n\
                          structure def TopDG { param on : Bool = true  param w : Bool = true  \
                          sub n : Mid where w  sub m : MidG where on }\n\
                          structure def RootG { sub top : TopDG { m.leaf.t = auto } }\n\
                          structure def TopK { sub xs : Keyed<Mid> { \"k\" => { leaf.t = auto } \
                          } }\n\
                          structure def MidTwice { param on : Bool = true  where on { sub leaf \
                          : Leaf } else { sub leaf : Leaf } }\n\
                          structure def TopTwice { sub m : MidTwice { leaf.t = auto } }\n";

    /// The site `anchor`, then each of `path`'s names as an argument.
    fn claim_site(anchor: &str, key: Option<&str>, path: &[&str]) -> AutoSite {
        AutoSite::new(
            AutoAnchor::Member {
                name: name(anchor),
                key: key.map(PathKey::new),
            },
            path.iter()
                .map(|hop| AutoSiteSegment::Argument(name(hop)))
                .collect(),
        )
        .expect("argument segments are a whole site")
    }

    /// The guard cell `k` of the instance at the members `at` below the
    /// claimer, holding where it is true.
    fn hop_guard(at: &[&str], k: u64) -> GuardAt {
        GuardAt::holding(
            at.iter()
                .map(|member| step_map::member(&name(member)))
                .chain([step_map::guard(k)])
                .collect(),
        )
    }

    /// What the definition `definition` of `definitions` lists, given
    /// `arguments`.
    fn listed_in(
        definitions: &DefinitionList,
        definition: &str,
        arguments: Option<&WrittenArguments>,
    ) -> Vec<ArgumentUnknown> {
        let at = in_entry(definition);
        let table = &definitions
            .get(&at)
            .unwrap_or_else(|| panic!("defines {definition}"))
            .members;
        of_table(table, TableSite::Definition(&at), arguments)
    }

    /// The one unknown `definition` lists, written nothing.
    fn only_claim(definitions: &DefinitionList, definition: &str) -> ArgumentUnknown {
        let listed = listed_in(definitions, definition, None);
        let [claim] = listed.as_slice() else {
            panic!("{definition} lists one unknown: {listed:#?}");
        };
        claim.clone()
    }

    #[test]
    fn a_claim_is_listed_at_its_writer_s_site_of_the_parameter_s_type() {
        let definitions = compiled(CLAIMS);
        let claim = only_claim(&definitions, "Top");
        assert_eq!(claim.site, claim_site("m", None, &["leaf", "t"]));
        assert_eq!(claim.guards, vec![]);
        assert_eq!(claim.written_under, None);
        assert_eq!(claim.hop_guards, Ok(vec![]));
        assert_eq!(claim.value_type, Some(Type::length()), "`Leaf`'s `t`");
        let entry = only_claim(&definitions, "TopK");
        assert_eq!(entry.site, claim_site("xs", Some("k"), &["leaf", "t"]));
        assert_eq!(entry.hop_guards, Ok(vec![]));
    }

    #[test]
    fn a_claim_is_present_under_its_member_s_guards_its_own_braces_guard_then_each_hop_s() {
        let definitions = compiled(CLAIMS);
        let own = only_claim(&definitions, "TopOwn");
        assert_eq!(own.guards, vec![GuardTest::holding(step_map::guard(0))]);
        assert_eq!(own.hop_guards, Ok(vec![]));

        let guarded = only_claim(&definitions, "TopGuarded");
        assert_eq!(
            guarded.written_under,
            Some(vec![
                step_map::member(&name("m")),
                step_map::braces_guard(0)
            ])
        );
        assert_eq!(guarded.hop_guards, Ok(vec![hop_guard(&["m"], 0)]));

        let through = only_claim(&definitions, "TopG1");
        assert_eq!(through.written_under, None);
        assert_eq!(
            through.hop_guards,
            Ok(vec![hop_guard(&["m"], 0)]),
            "`MidG`'s `leaf` is declared under its guard 0"
        );

        let two = only_claim(&definitions, "RootG");
        assert_eq!(two.site, claim_site("top", None, &["m", "leaf", "t"]));
        assert_eq!(
            two.hop_guards,
            Ok(vec![hop_guard(&["top"], 1), hop_guard(&["top", "m"], 0)]),
            "`TopDG`'s `m` under its guard 1, then `MidG`'s `leaf` under its guard 0"
        );
    }

    #[test]
    fn a_claim_through_a_hop_declared_twice_is_not_built() {
        let definitions = compiled(CLAIMS);
        let claim = only_claim(&definitions, "TopTwice");
        assert_eq!(claim.hop_guards, Err(Unbuilt::SeveralDeclarations));
        let at = in_entry("TopTwice");
        let table = &definitions.get(&at).expect("defines TopTwice").members;
        assert_eq!(
            problem_of(&at, table, None, None, &MemberKinds::built()),
            Err(InstanceFailure::NotBuilt(Unbuilt::SeveralDeclarations)),
            "its writer's problem is refused, as for a name declared twice"
        );
    }

    /// A claim in each arm of a `where` block that declares its sub in both.
    const CLAIMED_TWICE: &str = "structure def Leaf { param t : Length = auto }\n\
                                 structure def Mid { sub leaf : Leaf }\n\
                                 structure def TopB { param wide : Bool = true  where wide { \
                                 sub m : Mid { leaf.t = auto } } else { sub m : Mid { leaf.t = \
                                 auto } } }\n";

    #[test]
    fn a_claim_on_a_sub_declared_twice_is_not_built() {
        let definitions = compiled(CLAIMED_TWICE);
        assert_eq!(
            listed_in(&definitions, "TopB", None),
            vec![],
            "a name whose declarations are not built writes no unknown"
        );
        let at = in_entry("TopB");
        let table = &definitions.get(&at).expect("defines TopB").members;
        assert_eq!(
            problem_of(&at, table, None, None, &MemberKinds::built()),
            Err(InstanceFailure::NotBuilt(Unbuilt::SeveralDeclarations)),
            "its writer's problem is refused, as for a one-name `auto` there"
        );
    }

    /// One body writing a target twice, `auto` second and then first, by
    /// path and by name.
    const TWICE: &str = "structure def Leaf { param t : Length = auto }\n\
                         structure def Mid { sub leaf : Leaf }\n\
                         structure def TwoAuto { sub m : Mid { leaf.t = 5mm  leaf.t = auto } }\n\
                         structure def AutoFirst { sub m : Mid { leaf.t = auto  leaf.t = 5mm } \
                         }\n\
                         structure def ByName { sub p : Leaf { t = 5mm  t = auto } }\n";

    #[test]
    fn only_the_argument_that_holds_is_an_unknown() {
        let definitions = compiled(TWICE);
        assert_eq!(
            listed_in(&definitions, "TwoAuto", None),
            vec![],
            "the first, `5mm`, holds (D19)"
        );
        assert_eq!(
            only_claim(&definitions, "AutoFirst").site,
            claim_site("m", None, &["leaf", "t"]),
            "the first, the claim, holds"
        );
        assert_eq!(
            listed_in(&definitions, "ByName", None),
            vec![],
            "by name alike: `t = 5mm` holds"
        );
    }

    /// An outer claim, an outer plain value, and an outer plain value for an
    /// inner one-name `auto`.
    const OUTER: &str = "structure def Leaf { param t : Length = auto }\n\
                         structure def Mid { sub leaf : Leaf }\n\
                         structure def TopD { sub m : Mid { leaf.t = auto } }\n\
                         structure def Root { sub top : TopD { m.leaf.t = auto } }\n\
                         structure def RootPlain { sub top : TopD { m.leaf.t = 4mm } }\n\
                         structure def Mid2 { sub leaf : Leaf { t = auto } }\n\
                         structure def Top2 { sub m : Mid2 { leaf.t = 4mm } }\n";

    #[test]
    fn an_argument_an_outer_line_replaces_is_no_unknown() {
        let definitions = compiled(OUTER);
        assert_eq!(
            only_claim(&definitions, "TopD").site,
            claim_site("m", None, &["leaf", "t"]),
            "written nothing, `TopD`'s claim holds"
        );
        for (writer, sub, inner) in [
            ("Root", "top", "TopD"),
            ("RootPlain", "top", "TopD"),
            ("Top2", "m", "Mid2"),
        ] {
            let (arguments, _) = written_by(&definitions, writer, sub);
            assert_eq!(
                listed_in(&definitions, inner, Some(&arguments)),
                vec![],
                "{writer}'s line for `{sub}` holds over {inner}'s own `auto`"
            );
        }
        assert_eq!(
            only_claim(&definitions, "Mid2").site,
            claim_site("leaf", None, &["t"]),
            "written nothing, `Mid2`'s one-name `auto` holds"
        );
    }

    /// An `auto` in a constructor call that is the whole argument an outer
    /// line, plain or a claim, replaces.
    const OUTER_CONSTRUCTOR: &str = "structure def Dims { param w : Length = 1mm }\n\
                                     structure def Leaf { param d : Dims = Dims(w: 2mm) }\n\
                                     structure def Mid { sub leaf = Leaf(d: Dims(w: auto)) }\n\
                                     structure def Top { sub m : Mid { leaf.d = Dims(w: 4mm) } }\n\
                                     structure def TopC { sub m : Mid { leaf.d = auto } }\n";

    #[test]
    fn a_constructor_s_auto_in_an_argument_an_outer_line_replaces_is_no_unknown() {
        let definitions = compiled(OUTER_CONSTRUCTOR);
        assert_eq!(
            only_claim(&definitions, "Mid").value_type,
            Some(Type::length()),
            "written nothing, the call's `w` is an unknown"
        );
        for writer in ["Top", "TopC"] {
            let (arguments, _) = written_by(&definitions, writer, "m");
            assert_eq!(
                listed_in(&definitions, "Mid", Some(&arguments)),
                vec![],
                "{writer}'s line for `m` holds over the whole call"
            );
        }
    }
}
