//! The tests of state a cell's unit asks of what it reads (PRD 5.5).
//!
//! The evaluator answers a state test from a map of determinacy states,
//! never through its reader, so each is rewritten into a read of a stand-in
//! id ([`rewritten`]), which the adapter's reader answers. The walk reaches
//! the stand-in exactly where it would reach the predicate, so a predicate
//! in an untaken arm is never read (rule A).
//!
//! `determined(x)` is whether `x` is defined once `x` is answered.
//! `constrained(x)` is what the `constrained` node of `x`'s holder answers
//! for `x` (D3, [`crate::constrained`]), read by a node read id, one per
//! subject, which [`constrained`] maps; it never reads `x`.
//! `partially_determined(x)` is constrained and not determined, and
//! `undetermined(x)` neither determined nor constrained (the spec's "undef
//! with no constraints"), each from both reads, asked in one round, in
//! three-valued logic: only the node's answer can be undefined.
//!
//! `present(x)`: compiled as a read of its own, which [`presence`] answers
//! from what the read of `x` gave (D13 item 18).

use reify_core::{Type, ValueCellId};
use reify_ir::{CompiledExpr, CompiledExprKind, DeterminacyPredicateKind, Value};

use crate::cause::Class;
use crate::core_seam::Answered;

/// What `present(x)` reads, from what the read of `x` gave: true for any
/// value, an undefined one included, or a node that is no cell; false where
/// nothing is there; undefined of the guard's class where its presence is
/// undetermined. `None` where the read failed, which blocks the reader as any
/// failed read does.
pub(crate) fn presence(answered: &Answered) -> Option<(Value, Option<Class>)> {
    match answered {
        Answered::Value(..) | Answered::Undefined(_) | Answered::NotACell => {
            Some((Value::Bool(true), None))
        }
        Answered::Absent => Some((Value::Bool(false), None)),
        Answered::PresenceUndetermined(class) => Some((Value::Undef, Some(*class))),
        Answered::Failed => None,
    }
}

/// What a read of a `constrained` node gave: its `Bool` as is; undefined of
/// its class; false where the holder is absent, since no constraint of it is
/// present; undefined of the guard's class where the holder's presence is
/// undetermined. `None` where the node failed, which blocks the reader.
///
/// # Panics
///
/// On any other answer: the node answers a `Bool` cell or fails.
pub(crate) fn constrained(answered: &Answered) -> Option<(Value, Option<Class>)> {
    match answered {
        Answered::Value(Value::Bool(holds), _) => Some((Value::Bool(*holds), None)),
        Answered::Value(Value::Undef, _) => Some((Value::Undef, Some(Class::Other))),
        Answered::Undefined(undefined) => Some((Value::Undef, Some(undefined.class()))),
        Answered::Absent => Some((Value::Bool(false), None)),
        Answered::PresenceUndetermined(class) => Some((Value::Undef, Some(*class))),
        Answered::Failed => None,
        Answered::Value(..) | Answered::NotACell => {
            panic!("a `constrained` node answers a Bool cell or fails, not {answered:?}")
        }
    }
}

/// The state test a stand-in reads: what it asks, the cell it is about,
/// and, for every test but `determined`, the id that reads the `constrained`
/// node of that cell.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct StandIn {
    pub(crate) test: DeterminacyPredicateKind,
    pub(crate) subject: ValueCellId,
    pub(crate) node: Option<ValueCellId>,
}

impl StandIn {
    /// What the stand-in reads, from `subject`, the subject's value, and
    /// `node`, what its node gave; `None` while one it needs is not here.
    pub(crate) fn value(&self, subject: Option<&Value>, node: Option<&Value>) -> Option<Value> {
        let determined = || subject.map(|value| !value.is_undef());
        match self.test {
            DeterminacyPredicateKind::Determined => determined().map(Value::Bool),
            DeterminacyPredicateKind::Constrained => node.cloned(),
            DeterminacyPredicateKind::PartiallyDetermined => {
                let (determined, node) = (determined()?, node?);
                Some(if determined {
                    Value::Bool(false)
                } else {
                    node.clone()
                })
            }
            DeterminacyPredicateKind::Undetermined => {
                let (determined, node) = (determined()?, node?);
                Some(match (determined, node) {
                    (true, _) => Value::Bool(false),
                    (false, Value::Bool(constrained)) => Value::Bool(!constrained),
                    (false, _) => Value::Undef,
                })
            }
        }
    }

    /// Whether the stand-in reads its subject's value.
    pub(crate) fn reads_subject(&self) -> bool {
        self.test != DeterminacyPredicateKind::Constrained
    }
}

/// Each stand-in of a rewritten tree, and each node read, with the subject
/// whose `constrained` node it reads.
#[derive(Debug, Default)]
pub(crate) struct StateTests {
    stand_ins: Vec<(ValueCellId, StandIn)>,
    nodes: Vec<(ValueCellId, ValueCellId)>,
}

impl StateTests {
    /// The state test `id` stands in for; none where `id` is no stand-in.
    pub(crate) fn stand_in(&self, id: &ValueCellId) -> Option<&StandIn> {
        self.stand_ins
            .iter()
            .find(|(stand_in, _)| stand_in == id)
            .map(|(_, test)| test)
    }

    /// The subject whose `constrained` node `id` reads; none where `id` is
    /// no node read.
    pub(crate) fn node_subject(&self, id: &ValueCellId) -> Option<&ValueCellId> {
        self.nodes
            .iter()
            .find(|(node, _)| node == id)
            .map(|(_, subject)| subject)
    }

    /// The stand-in for `test` of `cell`, one per test and cell.
    fn stand_in_for(&mut self, test: DeterminacyPredicateKind, cell: &ValueCellId) -> ValueCellId {
        if let Some((stand_in, _)) = self
            .stand_ins
            .iter()
            .find(|(_, known)| known.test == test && known.subject == *cell)
        {
            return stand_in.clone();
        }
        let node = (test != DeterminacyPredicateKind::Determined).then(|| self.node_for(cell));
        let stand_in = ValueCellId::new(STAND_IN_ENTITY, self.stand_ins.len().to_string());
        let test = StandIn {
            test,
            subject: cell.clone(),
            node,
        };
        self.stand_ins.push((stand_in.clone(), test));
        stand_in
    }

    /// The read of the `constrained` node of `cell`, one per cell.
    fn node_for(&mut self, cell: &ValueCellId) -> ValueCellId {
        if let Some((node, _)) = self.nodes.iter().find(|(_, known)| known == cell) {
            return node.clone();
        }
        let node = ValueCellId::new(NODE_ENTITY, self.nodes.len().to_string());
        self.nodes.push((node.clone(), cell.clone()));
        node
    }
}

/// The entity of every stand-in, and of every node read: no reference of a
/// unit and no binder is minted under either.
const STAND_IN_ENTITY: &str = "$state-test";
const NODE_ENTITY: &str = "$constrained";

/// `tree` with each state test read through a stand-in. The rewritten tree
/// is only evaluated: the content hashes above a stand-in are the unit's
/// own.
pub(crate) fn rewritten(tree: &CompiledExpr) -> (CompiledExpr, StateTests) {
    let mut tree = tree.clone();
    let mut tests = StateTests::default();
    rewrite(&mut tree, &mut tests);
    (tree, tests)
}

fn rewrite(node: &mut CompiledExpr, tests: &mut StateTests) {
    if let CompiledExprKind::DeterminacyPredicate { kind, cell } = &node.kind {
        *node = CompiledExpr::value_ref(tests.stand_in_for(*kind, cell), Type::Bool);
        return;
    }
    node.for_each_child_mut(&mut |child| rewrite(child, tests));
}

#[cfg(test)]
mod tests {
    use reify_core::ValueCellId;
    use reify_ir::{CompiledExpr, CompiledExprKind, DeterminacyPredicateKind};

    use reify_ir::Value;

    use super::{StandIn, constrained, presence, rewritten};
    use crate::cause::{Class, Undefined};
    use crate::core_seam::Answered;
    use crate::test_support::{compiled, member_unit};

    #[test]
    fn presence_tells_a_value_from_nothing_there_from_undetermined() {
        let present = Some((Value::Bool(true), None));
        assert_eq!(presence(&Answered::Value(Value::Int(1), None)), present);
        assert_eq!(
            presence(&Answered::Undefined(Undefined::literal())),
            present,
            "a cell holding undefined is there"
        );
        assert_eq!(
            presence(&Answered::NotACell),
            present,
            "an instance is there"
        );
        assert_eq!(
            presence(&Answered::Absent),
            Some((Value::Bool(false), None))
        );
        assert_eq!(
            presence(&Answered::PresenceUndetermined(Class::Partial)),
            Some((Value::Undef, Some(Class::Partial)))
        );
        assert_eq!(presence(&Answered::Failed), None);
    }

    #[test]
    #[should_panic(expected = "a `constrained` node answers a Bool cell or fails")]
    fn an_undefined_value_with_no_cause_is_no_answer_of_a_constrained_node() {
        constrained(&Answered::Value(Value::Undef, None));
    }

    #[test]
    fn constrained_maps_each_answer_of_the_node() {
        assert_eq!(
            constrained(&Answered::Value(Value::Bool(true), None)),
            Some((Value::Bool(true), None))
        );
        assert_eq!(
            constrained(&Answered::Absent),
            Some((Value::Bool(false), None)),
            "no constraint of an absent instance is present"
        );
        let undefined = Undefined::literal();
        assert_eq!(
            constrained(&Answered::Undefined(undefined.clone())),
            Some((Value::Undef, Some(undefined.class())))
        );
        assert_eq!(
            constrained(&Answered::PresenceUndetermined(Class::Partial)),
            Some((Value::Undef, Some(Class::Partial)))
        );
        assert_eq!(constrained(&Answered::Failed), None);
    }

    const SOURCE: &str = "structure def Node { param inp : Bool = false  pub let out : Bool = inp }\n\
                          structure def S { param t : Length = 1mm  sub a : Node  \
                          let z = if determined(self.a.out) then 1 else 2  \
                          let y = t * 2  \
                          let u = undetermined(t)  \
                          let both = constrained(t) or partially_determined(t) }\n";

    fn predicates(tree: &CompiledExpr) -> Vec<DeterminacyPredicateKind> {
        let mut kinds = Vec::new();
        tree.walk(&mut |node| {
            if let CompiledExprKind::DeterminacyPredicate { kind, .. } = &node.kind {
                kinds.push(*kind);
            }
        });
        kinds
    }

    fn reads(tree: &CompiledExpr) -> Vec<ValueCellId> {
        let mut ids = Vec::new();
        tree.walk(&mut |node| {
            if let CompiledExprKind::ValueRef(id) = &node.kind {
                ids.push(id.clone());
            }
        });
        ids
    }

    #[test]
    fn a_determined_predicate_becomes_a_read_of_a_stand_in_for_its_cell() {
        let definitions = compiled(SOURCE);
        let unit = member_unit(&definitions, "S", "z");
        let cells = predicate_cells(&unit.tree);
        let [cell] = &cells[..] else {
            panic!("`z` holds one predicate: {cells:?}");
        };

        let (tree, tests) = rewritten(&unit.tree);

        assert!(predicates(&tree).is_empty(), "no predicate is left");
        let read = reads(&tree);
        let stand_ins: Vec<&StandIn> = read.iter().filter_map(|id| tests.stand_in(id)).collect();
        assert_eq!(
            stand_ins,
            [&StandIn {
                test: DeterminacyPredicateKind::Determined,
                subject: cell.clone(),
                node: None,
            }],
            "the read stands in for the predicate's cell, and reads no node"
        );
        for id in read {
            assert!(
                unit.references.get(&id).is_none(),
                "a stand-in is no reference of the unit: {id:?}"
            );
        }
        assert!(tests.stand_in(cell).is_none(), "a reference is no stand-in");
    }

    fn predicate_cells(tree: &CompiledExpr) -> Vec<ValueCellId> {
        let mut cells = Vec::new();
        tree.walk(&mut |node| {
            if let CompiledExprKind::DeterminacyPredicate { cell, .. } = &node.kind {
                cells.push(cell.clone());
            }
        });
        cells
    }

    #[test]
    fn a_tree_with_no_predicate_is_unchanged() {
        let definitions = compiled(SOURCE);
        let unit = member_unit(&definitions, "S", "y");
        let (tree, _) = rewritten(&unit.tree);
        assert_eq!(tree.content_hash, unit.tree.content_hash);
        assert_eq!(reads(&tree), reads(&unit.tree));
    }

    /// Every state test is read through a stand-in, and the tests of one
    /// subject that read its `constrained` node share one node read, which
    /// is no reference of the unit and no stand-in.
    #[test]
    fn every_state_test_is_read_through_a_stand_in_and_a_subject_s_node_is_read_once() {
        let definitions = compiled(SOURCE);
        let unit = member_unit(&definitions, "S", "both");
        let cells = predicate_cells(&unit.tree);
        let [cell, again] = &cells[..] else {
            panic!("`both` holds two predicates: {cells:?}");
        };
        assert_eq!(cell, again, "both are of `t`");

        let (tree, tests) = rewritten(&unit.tree);

        assert!(predicates(&tree).is_empty(), "no predicate is left");
        let stand_ins: Vec<&StandIn> = reads(&tree)
            .iter()
            .filter_map(|id| tests.stand_in(id))
            .collect();
        let kinds: Vec<DeterminacyPredicateKind> =
            stand_ins.iter().map(|stand_in| stand_in.test).collect();
        assert_eq!(
            kinds,
            [
                DeterminacyPredicateKind::Constrained,
                DeterminacyPredicateKind::PartiallyDetermined
            ]
        );
        let nodes: Vec<&ValueCellId> = stand_ins
            .iter()
            .map(|stand_in| stand_in.node.as_ref().expect("each reads a node"))
            .collect();
        assert_eq!(nodes[0], nodes[1], "one node read for `t`");
        assert_eq!(tests.node_subject(nodes[0]), Some(cell));
        assert!(unit.references.get(nodes[0]).is_none());
        assert!(tests.stand_in(nodes[0]).is_none());
        assert!(tests.node_subject(cell).is_none());
    }
}
