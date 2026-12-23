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
//! written for.
//!
//! This is the one enumeration of them: the instance declares a cell for
//! each, and its problem lists each, so the two agree by construction, as
//! [`crate::placement`] makes them agree on guards. The autos of a name
//! whose several declarations are not built
//! ([`crate::name_declarations::unbuilt_names`]) are left out: the instance
//! answers the name not built, and its problem is refused.

use reify_core::{AutoSite, PathElement};
use reify_eval_core::Step;
use reify_eval_source::{
    Argument, At, CollectionMember, ConstructorAuto, Member, MemberKind, MemberTable,
};

use crate::auto_sites::AutosAt;
use crate::guards::GuardTest;
use crate::name_declarations;
use crate::placement::{Placement, each_member};
use crate::problem::{PlacementAuto, UnknownSort};
use crate::step_map;
use crate::table_site::TableSite;
use crate::written_arguments::WrittenFor;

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
    /// For a single sub's placement written `at auto`, how that `auto` is
    /// written; `None` for every other site.
    pub(crate) placement: Option<PlacementAuto>,
    /// What it is solved as: an argument's or a constructor call's
    /// argument's by the declared type of the parameter that receives it,
    /// other where that type is not known; a placement's other.
    pub(crate) sort: UnknownSort,
}

/// Each `auto` the members of `table`, written at `site`, write as
/// arguments, in table order, but those of a name of
/// [`name_declarations::unbuilt_names`], which the instance answers are not
/// built, and whose problem it refuses.
pub(crate) fn of_table(table: &MemberTable, site: TableSite<'_>) -> Vec<ArgumentUnknown> {
    let unbuilt = name_declarations::unbuilt_names(table, site);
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
                unknowns.extend(of_member(member, placement, site));
            }
        },
    );
    unknowns
}

/// Each `auto` `member`, written at `site` and `placement`, writes as an
/// argument, as an anchored constructor call's argument, or as a placement:
/// its own expression's, then a sub's placement and arguments', each of a
/// keyed collection's entries', or a connector's, in written order.
pub(crate) fn of_member(
    member: &Member,
    placement: &Placement,
    site: TableSite<'_>,
) -> Vec<ArgumentUnknown> {
    let guards = placement.under(site, member.guard);
    let unknown = |site: AutoSite, written_under: Option<Vec<Step>>| ArgumentUnknown {
        site,
        guards: guards.clone(),
        written_under,
        placement: None,
        sort: UnknownSort::Other,
    };
    let constructor_auto = |site: AutoSite, auto: &ConstructorAuto| ArgumentUnknown {
        sort: UnknownSort::received_as(auto.parameter_type.as_ref()),
        ..unknown(site, None)
    };
    let written = |written_for: WrittenFor, at: Vec<Step>, arguments: &[Argument]| {
        let mut found = Vec::new();
        for argument in arguments {
            let autos_at = written_for.autos_at(&argument.parameter);
            if argument.unknown {
                let under = argument.guard.map(|guard| {
                    let braces_guard = step_map::braces_guard(guard.index);
                    at.iter().cloned().chain([braces_guard]).collect()
                });
                let sort = UnknownSort::received_as(argument.parameter_type.as_ref());
                found.extend(autos_at.whole_argument().map(|whole| ArgumentUnknown {
                    sort,
                    ..unknown(whole, under)
                }));
            }
            found.extend(
                argument
                    .constructor_autos
                    .iter()
                    .map(|auto| constructor_auto(autos_at.site(auto), auto)),
            );
        }
        found
    };
    if let Some(connection) = &member.connection {
        return connection
            .connector
            .iter()
            .flat_map(|connector| {
                written(
                    WrittenFor::connector(connection.index),
                    vec![site.connect_step(connection.index)],
                    &connector.arguments,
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
        )),
        (MemberKind::Collection, Some(CollectionMember::Keyed(entries))) => {
            for entry in entries {
                let element = step_map::element(&PathElement::Key(entry.key.clone()));
                unknowns.extend(written(
                    WrittenFor::member(name.clone(), Some(entry.key.clone())),
                    vec![at.clone(), element],
                    &entry.arguments,
                ));
            }
        }
        _ => {}
    }
    unknowns
}

#[cfg(test)]
mod tests {
    use reify_core::{AutoAnchor, AutoSite, AutoSiteSegment, CallChain, PathKey, PathName};
    use reify_eval_source::BranchCondition;

    use super::of_table;
    use crate::guards::GuardTest;
    use crate::step_map;
    use crate::table_site::TableSite;
    use crate::test_support::{compiled, in_entry};
    use crate::written_arguments::WrittenFor;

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
        let unknowns = of_table(table, TableSite::Definition(&asm));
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
        let listed: Vec<_> = of_table(table, TableSite::Definition(&made))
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
}
