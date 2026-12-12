//! Rule E (design 15.1; PRD 5.4): which of a name's declarations its one
//! node is, by what each declaration's guards say.

#[cfg(test)]
mod tests {
    use reify_eval_core::Ref;

    use super::{DeclarationState, Decision, decide};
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
            let undetermined: Vec<(Class, &Ref)> =
                states.iter().filter_map(undetermined).collect();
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
                        Decision::Undetermined {
                            class: reclass,
                            at,
                        },
                    ) => {
                        assert_eq!(class, reclass, "{states:?} reordered {order:?}");
                        assert!(
                            states
                                .iter()
                                .filter_map(undetermined)
                                .any(|(_, u)| u == at),
                            "{states:?} reordered {order:?} undetermined at {at:?}"
                        );
                    }
                    _ => assert_eq!(decided, redecided, "{states:?} reordered {order:?}"),
                }
            }
        }
    }
}
