//! The parent-handle shape of a geometry op and the [`ParentRole`] it implies.

/// Classification of a geometry op's parent handles: the handles whose
/// sub-shapes propagate into the result.
///
/// Derived by [`GeometryOpParents::role`] from the shape that
/// `GeometryOp::parents()` returns.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ParentRole {
    /// No parent handles (primitives, curves, profiles, Pipe).
    None,
    /// Two parent handles — left + right (boolean ops).
    Pair,
    /// One parent handle — the target shape (modify, transform, pattern ops).
    SingleTarget,
    /// One parent handle — the profile (single-profile sweep ops).
    SingleProfile,
    /// Variadic parent handles — all profiles (loft ops).
    VariadicProfiles,
    /// Variadic parent handles — every boolean operand, base first (batch
    /// difference).
    VariadicOperands,
    /// Topology selector — dispatched via `execute_split`, not `execute`.
    ///
    /// No `Operation` classifier; `OpDescriptor::operation` is `None`.
    TopologySelector,
}

/// The parent handles of one geometry op, shaped by its [`ParentRole`].
///
/// `H` is the handle reference and `S` the handle-slice reference, so one
/// type serves both the shared (`&`) and the mutable (`&mut`) view.
/// Iterating yields every parent handle in field order.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GeometryOpParents<H, S> {
    /// Primitives, curves, profiles and Pipe: no parent handles.
    None,
    /// Boolean ops: the left and right operands.
    Pair { left: H, right: H },
    /// Modify, transform and pattern ops (and Surface's grid): the target.
    SingleTarget(H),
    /// Single-profile sweep ops: the profile.
    SingleProfile(H),
    /// Loft ops: every profile, in order.
    VariadicProfiles(S),
    /// Batch difference: the base, then every tool, in order.
    VariadicOperands(S),
    /// Topology selectors (Split): the shape being selected from.
    TopologySelector(H),
}

impl<H, S> GeometryOpParents<H, S> {
    /// The [`ParentRole`] this shape implies.
    pub fn role(&self) -> ParentRole {
        match self {
            GeometryOpParents::None => ParentRole::None,
            GeometryOpParents::Pair { .. } => ParentRole::Pair,
            GeometryOpParents::SingleTarget(_) => ParentRole::SingleTarget,
            GeometryOpParents::SingleProfile(_) => ParentRole::SingleProfile,
            GeometryOpParents::VariadicProfiles(_) => ParentRole::VariadicProfiles,
            GeometryOpParents::VariadicOperands(_) => ParentRole::VariadicOperands,
            GeometryOpParents::TopologySelector(_) => ParentRole::TopologySelector,
        }
    }
}

impl<H, S> IntoIterator for GeometryOpParents<H, S>
where
    S: IntoIterator<Item = H> + Default,
{
    type Item = H;
    type IntoIter = std::iter::Chain<
        std::iter::Chain<std::option::IntoIter<H>, std::option::IntoIter<H>>,
        S::IntoIter,
    >;

    fn into_iter(self) -> Self::IntoIter {
        let (first, second, rest) = match self {
            GeometryOpParents::None => (None, None, S::default()),
            GeometryOpParents::Pair { left, right } => (Some(left), Some(right), S::default()),
            GeometryOpParents::SingleTarget(h)
            | GeometryOpParents::SingleProfile(h)
            | GeometryOpParents::TopologySelector(h) => (Some(h), None, S::default()),
            GeometryOpParents::VariadicProfiles(handles)
            | GeometryOpParents::VariadicOperands(handles) => (None, None, handles),
        };
        first.into_iter().chain(second).chain(rest)
    }
}

#[cfg(test)]
mod tests;
