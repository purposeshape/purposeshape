//! Rule E (design 15.1; PRD 5.4): which of a name's declarations its one
//! node is, by what each declaration's guards say. A name is one member and
//! one node however many declarations it has; one declaration is the
//! degenerate case, and one under no guard binds nothing to choose by.
//!
//! The node reads its declarations' guard tests ([`GuardTest`]) in rounds,
//! one batched request per depth, outermost first, over every declaration
//! whose tests have held so far, each distinct guard cell once. Each
//! declaration stops at its first test that does not hold, so an inner
//! guard is never read under a false outer one; with one declaration that
//! is one read per request. A declaration is then present (every test
//! holds, or it has none), absent (a test does not hold), undetermined (the
//! first test that does not hold is undefined) or failed (that test
//! failed), and [`decide`] gives the rule's outcome:
//! - any failed declaration blocks the name, by the first failed in
//!   declaration order, even where two others hold: question Q-I5, on which
//!   Leo stated no preference and does not object to this reading
//!   (esc-10648-3);
//! - else two or more present are ambiguous ([`AmbiguousDeclaration`]);
//! - else one present with every other absent is chosen;
//! - else all absent is absent;
//! - else presence is undetermined, of class partial only where every
//!   undetermined declaration is partial, at the first undetermined one.

use reify_eval_core::{Cx, KindId, Produced, Ref, Value};

use crate::ambiguous_declaration::{AmbiguousDeclaration, Collided};
use crate::cause::Class;
use crate::core_seam;
use crate::declarations::{DECLARATIONS, DECLARER, Position};
use crate::guards::{self, GuardCell, GuardReading, GuardTest};
use crate::presence::PresenceUndetermined;

/// What one declaration's guard tests say of it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum DeclarationState {
    /// Every test holds, or it has none.
    Present,
    /// A test does not hold.
    Absent,
    /// The first test that does not hold is undefined, of `class`, at `at`.
    Undetermined { class: Class, at: Ref },
    /// The first test that does not hold failed, at `at`.
    Failed { at: Ref },
}

/// Rule E's outcome for a name's declarations, by position in table order.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Decision {
    Chosen(usize),
    Absent,
    Undetermined {
        class: Class,
        at: Ref,
    },
    /// The positions of every present declaration, in order.
    Ambiguous(Vec<usize>),
    /// Blocked by the first failed declaration's failed guard.
    Blocked(Ref),
}

/// Rule E's outcome for declarations in `states`, in table order.
pub(crate) fn decide(states: &[DeclarationState]) -> Decision {
    let first_failed = states.iter().find_map(|state| match state {
        DeclarationState::Failed { at } => Some(at),
        _ => None,
    });
    if let Some(at) = first_failed {
        return Decision::Blocked(at.clone());
    }
    let present: Vec<usize> = (0..states.len())
        .filter(|&position| states[position] == DeclarationState::Present)
        .collect();
    if present.len() >= 2 {
        return Decision::Ambiguous(present);
    }
    let undetermined: Vec<(Class, &Ref)> = states
        .iter()
        .filter_map(|state| match state {
            DeclarationState::Undetermined { class, at } => Some((*class, at)),
            _ => None,
        })
        .collect();
    match (undetermined.first(), present.first()) {
        (None, Some(&chosen)) => Decision::Chosen(chosen),
        (None, None) => Decision::Absent,
        (Some(&(_, at)), _) => Decision::Undetermined {
            class: Class::of_all(undetermined.iter().map(|(class, _)| *class))
                .expect("one declaration is undetermined"),
            at: at.clone(),
        },
    }
}

/// Which of its name's declarations the node whose kind is `kind` is, by
/// rule E over the guard tests its declaration binds; none bound, its only
/// one. `Err` is what the body answers instead: absent, blocked by a
/// failed guard, its presence undetermined, or ambiguous.
///
/// # Panics
///
/// As [`guards::test_reading`] says.
pub(crate) async fn choose<T: Value>(cx: &Cx, kind: KindId) -> Result<Position, Produced<T>> {
    let Some(declarations) =
        core_seam::optional::<Vec<Vec<GuardTest>>, T>(cx, &Ref::binding(DECLARATIONS)).await?
    else {
        return Ok(Position::Only);
    };
    let declarer = Ref::binding(DECLARER);
    let cells: Vec<Vec<GuardCell>> = declarations
        .iter()
        .map(|tests| guards::below(&declarer, tests))
        .collect();
    match decide(&states_of(cx, &cells).await) {
        Decision::Chosen(_) if cells.len() == 1 => Ok(Position::Only),
        Decision::Chosen(position) => Ok(Position::Of(position)),
        Decision::Absent => Err(core_seam::absent()),
        Decision::Blocked(at) => Err(core_seam::blocked_by(at)),
        Decision::Undetermined { class, at } => {
            let undetermined = PresenceUndetermined {
                undefined_at: at,
                class,
            };
            Err(core_seam::presence_undetermined(kind, &undetermined))
        }
        Decision::Ambiguous(positions) => {
            let colliding = positions
                .into_iter()
                .map(|position| Collided {
                    position: position as u64,
                    guards: cells[position].iter().map(|cell| cell.at.clone()).collect(),
                })
                .collect();
            Err(core_seam::ambiguous_declaration(
                kind,
                &AmbiguousDeclaration { colliding },
            ))
        }
    }
}

/// The state of each declaration whose guard cells are `cells`, read one
/// depth per request over the declarations whose tests have held so far.
///
/// # Panics
///
/// As [`guards::test_reading`] says.
async fn states_of(cx: &Cx, cells: &[Vec<GuardCell>]) -> Vec<DeclarationState> {
    let mut states: Vec<Option<DeclarationState>> = vec![None; cells.len()];
    for depth in 0.. {
        let mut reading = Vec::new();
        for (position, declaration) in cells.iter().enumerate() {
            if states[position].is_some() {
                continue;
            }
            match declaration.get(depth) {
                Some(cell) => reading.push((position, cell)),
                None => states[position] = Some(DeclarationState::Present),
            }
        }
        if reading.is_empty() {
            break;
        }
        let mut read: Vec<Ref> = Vec::new();
        for (_, cell) in &reading {
            if !read.contains(&cell.at) {
                read.push(cell.at.clone());
            }
        }
        let answers = core_seam::read_cells(cx, &read).await;
        for (position, GuardCell { at, test }) in reading {
            let answered = read
                .iter()
                .position(|cell| cell == at)
                .map(|index| answers[index].clone())
                .expect("each cell read is answered");
            states[position] = match guards::test_reading(at, test, answered) {
                GuardReading::Holds => None,
                GuardReading::DoesNotHold => Some(DeclarationState::Absent),
                GuardReading::Undetermined(class) => Some(DeclarationState::Undetermined {
                    class,
                    at: at.clone(),
                }),
                GuardReading::Failed => Some(DeclarationState::Failed { at: at.clone() }),
            };
        }
    }
    states
        .into_iter()
        .map(|state| state.expect("every declaration is decided once its tests run out"))
        .collect()
}

#[cfg(test)]
mod tests {
    use reify_eval_core::Ref;

    use super::{Decision, DeclarationState, decide};
    use crate::cause::Class;
    use crate::declarations::DECLARER;
    use crate::step_map;

    /// The guard cell of the declaration `position`: one per declaration, so
    /// a ref names its declaration whatever order the declarations are in.
    fn guard_of(position: usize) -> Ref {
        Ref::binding(DECLARER).step(step_map::guard(position as u64))
    }

    /// The five states a declaration can be in, the declaration `position`'s.
    fn every_state_of(position: usize) -> [DeclarationState; 5] {
        let at = guard_of(position);
        [
            DeclarationState::Present,
            DeclarationState::Absent,
            DeclarationState::Undetermined {
                class: Class::Partial,
                at: at.clone(),
            },
            DeclarationState::Undetermined {
                class: Class::Other,
                at: at.clone(),
            },
            DeclarationState::Failed { at },
        ]
    }

    /// Every assignment of the five states to one, two, three and four
    /// declarations.
    fn every_assignment() -> Vec<Vec<DeclarationState>> {
        (1..=4)
            .flat_map(|count| {
                (0..count).fold(vec![Vec::new()], |assignments, position| {
                    assignments
                        .into_iter()
                        .flat_map(|assignment: Vec<DeclarationState>| {
                            every_state_of(position).into_iter().map(move |state| {
                                let mut longer = assignment.clone();
                                longer.push(state);
                                longer
                            })
                        })
                        .collect()
                })
            })
            .collect()
    }

    /// Every order of `0..count`.
    fn every_permutation(count: usize) -> Vec<Vec<usize>> {
        if count == 0 {
            return vec![Vec::new()];
        }
        every_permutation(count - 1)
            .into_iter()
            .flat_map(|shorter| {
                (0..count).map(move |slot| {
                    let mut longer = shorter.clone();
                    longer.insert(slot, count - 1);
                    longer
                })
            })
            .collect()
    }

    fn failed_at(state: &DeclarationState) -> Option<&Ref> {
        match state {
            DeclarationState::Failed { at } => Some(at),
            _ => None,
        }
    }

    fn undetermined(state: &DeclarationState) -> Option<(Class, &Ref)> {
        match state {
            DeclarationState::Undetermined { class, at } => Some((*class, at)),
            _ => None,
        }
    }

    fn present_positions(states: &[DeclarationState]) -> Vec<usize> {
        (0..states.len())
            .filter(|&position| states[position] == DeclarationState::Present)
            .collect()
    }

    /// Q-I5: Leo stated no preference (esc-10648-3), and does not object to
    /// this reading. Any failed declaration blocks the name, by the first
    /// failed in declaration order, even where two other declarations hold.
    #[test]
    fn a_failed_declaration_blocks_the_name_even_where_two_others_hold() {
        let mut seen_beside_two_holding = false;
        for states in every_assignment() {
            let Some(first_failed) = states.iter().find_map(failed_at) else {
                continue;
            };
            seen_beside_two_holding |= present_positions(&states).len() >= 2;
            assert_eq!(
                decide(&states),
                Decision::Blocked(first_failed.clone()),
                "{states:?}"
            );
        }
        assert!(seen_beside_two_holding);
    }

    /// With no declaration failed: two or more present are ambiguous, naming
    /// exactly them; one present with every other absent is chosen; all
    /// absent is absent; anything else is undetermined, partial only where
    /// every undetermined declaration is, at the first undetermined one.
    #[test]
    fn with_no_failure_rule_e_decides_every_assignment_of_up_to_four_declarations() {
        for states in every_assignment() {
            if states.iter().any(|state| failed_at(state).is_some()) {
                continue;
            }
            let present = present_positions(&states);
            let undetermined: Vec<(Class, &Ref)> = states.iter().filter_map(undetermined).collect();
            let expected = if present.len() >= 2 {
                Decision::Ambiguous(present)
            } else if undetermined.is_empty() {
                match present.as_slice() {
                    [chosen] => Decision::Chosen(*chosen),
                    _ => Decision::Absent,
                }
            } else {
                let class = if undetermined
                    .iter()
                    .all(|(class, _)| *class == Class::Partial)
                {
                    Class::Partial
                } else {
                    Class::Other
                };
                Decision::Undetermined {
                    class,
                    at: undetermined[0].1.clone(),
                }
            };
            assert_eq!(decide(&states), expected, "{states:?}");
        }
    }

    /// The decision for `states` read in their own order, with each position
    /// it names mapped through `order`, the position in `states` of each
    /// declaration of the order they were decided in.
    fn mapped(decision: Decision, order: &[usize]) -> Decision {
        match decision {
            Decision::Chosen(position) => Decision::Chosen(order[position]),
            Decision::Ambiguous(positions) => {
                let mut mapped: Vec<usize> = positions.iter().map(|&p| order[p]).collect();
                mapped.sort_unstable();
                Decision::Ambiguous(mapped)
            }
            other => other,
        }
    }

    /// Reordering the declarations changes neither the decision's variant nor
    /// its class, nor which declarations are chosen or collide. A ref a
    /// decision names is the first of its kind in the order read, so under
    /// several it is one of them.
    #[test]
    fn rule_e_is_the_same_in_every_order_of_the_declarations() {
        for states in every_assignment() {
            let decided = decide(&states);
            for order in every_permutation(states.len()) {
                let reordered: Vec<DeclarationState> =
                    order.iter().map(|&p| states[p].clone()).collect();
                let redecided = mapped(decide(&reordered), &order);
                match (&decided, &redecided) {
                    (Decision::Blocked(_), Decision::Blocked(at)) => {
                        assert!(
                            states.iter().filter_map(failed_at).any(|f| f == at),
                            "{states:?} reordered {order:?} blocked by {at:?}"
                        );
                    }
                    (
                        Decision::Undetermined { class, .. },
                        Decision::Undetermined { class: reclass, at },
                    ) => {
                        assert_eq!(class, reclass, "{states:?} reordered {order:?}");
                        assert!(
                            states.iter().filter_map(undetermined).any(|(_, u)| u == at),
                            "{states:?} reordered {order:?} undetermined at {at:?}"
                        );
                    }
                    _ => assert_eq!(decided, redecided, "{states:?} reordered {order:?}"),
                }
            }
        }
    }
}
