pub mod commitment;

use reify_ir::NodeTraits;

/// Derive a scheduling [`Priority`] from node execution traits.
///
/// Implements the trait→priority mapping from PRD §5 B2, with the Q-2
/// resolution that `IMMEDIATE` maps to `P1Fast` (not `P0Interactive`) as the
/// kind-derived default — `P0Interactive` is reserved for external/GUI
/// per-instance assignment. The Q-4 resolution places this function here in
/// `reify-runtime` (beside `Priority`) because `reify-ir` cannot see
/// `Priority` without a circular-dependency lift; PRD §5 B2 explicitly blesses
/// this fallback placement.
///
/// Mapping:
/// - `IMMEDIATE` (checked first) → [`Priority::P1Fast`]
/// - `COMMITTABLE` (when `IMMEDIATE` absent) → [`Priority::P1Slow`]
/// - otherwise → [`Priority::P3Speculative`]
///
/// Combined flags are resolved by this precedence order, so
/// `IMMEDIATE | COMMITTABLE` → `P1Fast`.
pub const fn traits_to_priority(traits: NodeTraits) -> Priority {
    if traits.contains(NodeTraits::IMMEDIATE) {
        Priority::P1Fast
    } else if traits.contains(NodeTraits::COMMITTABLE) {
        Priority::P1Slow
    } else {
        Priority::P3Speculative
    }
}

/// Task scheduling priority.
///
/// Variants are ordered from highest priority (P0Interactive) to lowest
/// (P3Speculative). Derived Ord respects declaration order.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Priority {
    /// User-interactive: must respond within a frame budget.
    P0Interactive,
    /// Fast background: lightweight computations (expression eval).
    P1Fast,
    /// Slow background: heavier computations (constraint solving).
    P1Slow,
    /// Speculative: pre-computation that may be discarded.
    P3Speculative,
}

#[cfg(test)]
mod tests {
    use super::*;

    // ---------------------------------------------------------------------------
    // traits_to_priority unit tests (step-1 RED / step-2 GREEN)
    // ---------------------------------------------------------------------------

    #[test]
    fn traits_to_priority_immediate_maps_to_p1fast() {
        use reify_ir::NodeTraits;
        assert_eq!(traits_to_priority(NodeTraits::IMMEDIATE), Priority::P1Fast);
    }

    #[test]
    fn traits_to_priority_committable_maps_to_p1slow() {
        use reify_ir::NodeTraits;
        assert_eq!(
            traits_to_priority(NodeTraits::COMMITTABLE),
            Priority::P1Slow
        );
    }

    #[test]
    fn traits_to_priority_warm_startable_and_committable_maps_to_p1slow() {
        // NodeKind::Compute / Realization / Resolution default: WARM_STARTABLE | COMMITTABLE
        use reify_ir::NodeTraits;
        let traits = NodeTraits::WARM_STARTABLE.union(NodeTraits::COMMITTABLE);
        assert_eq!(traits_to_priority(traits), Priority::P1Slow);
    }

    #[test]
    fn traits_to_priority_empty_maps_to_p3speculative() {
        // NodeKind::Constraint default: empty
        use reify_ir::NodeTraits;
        assert_eq!(
            traits_to_priority(NodeTraits::empty()),
            Priority::P3Speculative
        );
    }

    #[test]
    fn traits_to_priority_warm_startable_alone_maps_to_p3speculative() {
        use reify_ir::NodeTraits;
        assert_eq!(
            traits_to_priority(NodeTraits::WARM_STARTABLE),
            Priority::P3Speculative
        );
    }

    #[test]
    fn traits_to_priority_progressive_alone_maps_to_p3speculative() {
        use reify_ir::NodeTraits;
        assert_eq!(
            traits_to_priority(NodeTraits::PROGRESSIVE),
            Priority::P3Speculative
        );
    }

    #[test]
    fn traits_to_priority_immediate_takes_precedence_over_committable() {
        // IMMEDIATE | COMMITTABLE → P1Fast (IMMEDIATE checked first, per Q-2)
        use reify_ir::NodeTraits;
        let traits = NodeTraits::IMMEDIATE.union(NodeTraits::COMMITTABLE);
        assert_eq!(traits_to_priority(traits), Priority::P1Fast);
    }

    #[test]
    fn test_priority_ordering() {
        assert!(Priority::P0Interactive < Priority::P1Fast);
        assert!(Priority::P1Fast < Priority::P1Slow);
        assert!(Priority::P1Slow < Priority::P3Speculative);

        // Verify equality
        assert_eq!(Priority::P0Interactive, Priority::P0Interactive);

        // Verify Copy
        let p = Priority::P1Fast;
        let p2 = p;
        assert_eq!(p, p2);
    }
}
