//! Where an undetermined verdict's cause can start, and what can affect
//! each such place (PRD 5.3, leaf γ₂ #11837; specification 1, "Cause"): a
//! named member, by its value and whether it is present; an element of a
//! list collection read by index, whichever index, since a relation from
//! source cannot know which one a trial reads, so it answers through the
//! collection's count and presence; a constraint's own operation (a
//! division by zero), and of a forall block over a keyed collection its
//! verdict's on each entry, beside the block, which is read before them; and
//! an `auto` site. A braces table lists only its
//! constraints' places: its other members are the writer's text, which the
//! settled closures do not name.
//!
//! Each place's sources come from the settled closures, never a value, and
//! are extended for the table's own unknowns by what the definition's own links
//! give each one's solve, so that a reader above composes through inputs alone
//! (specification 2.1, a cause that is another unknown). What the braces of
//! one instance give it, that instance's problem adds
//! (`problem_relations/own_solves.rs` in `reify-eval-instances`, #13214).
//! Where the pass cannot tell, the place is affected: a constraint with no
//! unit gives every source of its table.
//!
//! A layer above [`crate::affect_closures`], which it only reads.

use crate::affect_closures::AffectClosures;
use crate::affect_sources::{SourceOrder, Sources, ordered};
use crate::member_table::{CollectionMember, MemberTable};
use crate::table_affects::{ClaimHops, GapPlace, PlaceAffects, Source, VerdictAt};
use crate::table_frame::Frame;
use crate::table_walk::walk;

/// Each place of `table`, standing in `frame`, where an undetermined
/// verdict's cause can start, with the sources that can affect it, listed
/// in `order`: the named members and list collections' elements in walk
/// order, then the constraints by number, a forall block over a keyed
/// collection followed by its verdict on each entry, then the `auto` sites of
/// `order`. A claim's site, one of `claims`, is affected by the claim and by
/// what can affect each of its hops' guards (leaf ψ₄ #12087), which say
/// whether the instance it claims exists.
pub(crate) fn places<'d>(
    closures: &AffectClosures<'_, 'd>,
    frame: Frame<'d>,
    table: &'d MemberTable,
    order: &SourceOrder,
    claims: &[ClaimHops],
) -> Vec<PlaceAffects> {
    let mut found: Vec<(GapPlace, Sources)> = Vec::new();
    if frame.writer.is_none() {
        found.extend(member_places(closures, frame, table));
    }
    for (number, constraint) in (0u64..).zip(closures.table_constraints(frame, table, None)) {
        if !constraint.at_entries.is_empty() {
            let block = VerdictAt {
                constraint: number,
                entry: None,
            };
            let sources = constraint.at_no_element.clone();
            found.push((GapPlace::Constraint(block), sources));
        }
        let verdicts = constraint.verdicts(number).into_iter();
        found.extend(verdicts.map(|verdict| (GapPlace::Constraint(verdict.at), verdict.sources)));
    }
    if frame.writer.is_none() {
        found.extend(order.iter().filter_map(|source| match source {
            Source::Auto(site) => {
                let mut sources = Sources::from([source.clone()]);
                for claim in claims.iter().filter(|claim| &claim.site == site) {
                    for hop in &claim.hops {
                        for test in hop.declarations.iter().flatten() {
                            sources.extend(test.sources.iter().cloned());
                        }
                    }
                }
                Some((GapPlace::Auto(site.clone()), sources))
            }
            Source::Member(_) | Source::Handed(_) | Source::Writer(_) => None,
        }));
    }
    found
        .into_iter()
        .map(|(place, sources)| PlaceAffects {
            place,
            sources: ordered(&closures.through_solves(frame.instance, &sources), order),
        })
        .collect()
}

/// Each named member of `table`, its guarded declarations included, once,
/// and after a list collection the place of its elements.
fn member_places<'d>(
    closures: &AffectClosures<'_, 'd>,
    frame: Frame<'d>,
    table: &'d MemberTable,
) -> Vec<(GapPlace, Sources)> {
    let mut found: Vec<(GapPlace, Sources)> = Vec::new();
    walk(table, &mut Vec::new(), &mut |member, _| {
        let Some(name) = &member.name else {
            return;
        };
        let place = GapPlace::Member(name.clone());
        if found.iter().any(|(held, _)| held == &place) {
            return;
        }
        found.push((place, closures.member_sources(frame.instance, name)));
        if let Some(CollectionMember::List) = &member.collection {
            found.push((
                GapPlace::Element(name.clone()),
                closures.element_sources(frame.instance, name),
            ));
        }
    });
    found
}

#[cfg(test)]
mod tests;
