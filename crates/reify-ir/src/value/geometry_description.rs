//! The geometry description value: a pure tree naming what a shape or a
//! selection is (a builtin and its inputs, a placement, a selector leaf or a
//! composition of selectors), built by a geometry builtin's call on the new
//! engine and kept with the content hash of its tree (PRD
//! `docs/prds/geometry-on-the-core.md` 5.4).
//!
//! It lives under `value`, not `geometry`: a description holds input
//! `Value`s and `Value::Geometry` holds a description, and `geometry` already
//! imports `value`, so a home under `geometry` would grow the module cycle
//! {expr, value} (INV-ARCH-1; the PRD's 12.4, leaf β, records the move).

use std::cell::Cell;
use std::fmt;
use std::sync::Arc;

use reify_core::hash::ContentHash;
use reify_core::ty::{SelectorKind, Type};

use super::value_type::Value;

/// A geometry description: what a shape or a selection is, as the tree of
/// the calls that make it. Cheap to clone (one `Arc`), immutable, and equal
/// to another exactly when their trees are (its [`content`](Self::content),
/// computed once at construction).
///
/// Every constructor checks the description's invariants and answers a
/// [`DescriptionError`] when one is broken; no input of a description holds
/// `Undef` or an old-engine reference (`GeometryHandle`, `Selector`,
/// `Feature`), so a description is a leaf of [`Value::any_deep`].
#[derive(Clone)]
pub struct GeometryDescription(Arc<Node>);

struct Node {
    form: DescriptionForm,
    content: ContentHash,
}

/// The form of a description's root.
#[derive(Debug, Clone, PartialEq)]
pub enum DescriptionForm {
    /// A shape made by a geometry builtin from its inputs, in parameter order.
    Operation(DescriptionCall),
    /// A shape placed by a transform.
    Placed {
        /// A `Value::Transform`.
        at: Value,
        /// The shape placed.
        operand: GeometryDescription,
    },
    /// A selection of the sub-shapes of one kind.
    Selector {
        kind: SelectorKind,
        query: SelectorQuery,
    },
}

/// How a selector description selects.
#[derive(Debug, Clone, PartialEq)]
pub enum SelectorQuery {
    /// A selector builtin's call; its first input is the shape it selects from.
    Leaf(DescriptionCall),
    /// A combination of selections of one kind.
    Composition {
        combination: SelectorCombination,
        operands: Vec<GeometryDescription>,
    },
}

/// How a composition combines its selections.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum SelectorCombination {
    Union,
    Intersection,
    Difference,
}

impl SelectorCombination {
    /// The name a composition prints under.
    pub fn name(self) -> &'static str {
        match self {
            SelectorCombination::Union => "union",
            SelectorCombination::Intersection => "intersection",
            SelectorCombination::Difference => "difference",
        }
    }

    /// Frozen content-hash byte, never derived from declaration order.
    fn content_byte(self) -> u8 {
        match self {
            SelectorCombination::Union => 0,
            SelectorCombination::Intersection => 1,
            SelectorCombination::Difference => 2,
        }
    }
}

/// A builtin's call: its name and its inputs in parameter order.
#[derive(Debug, Clone, PartialEq)]
pub struct DescriptionCall {
    builtin: Arc<str>,
    inputs: Vec<Value>,
}

impl DescriptionCall {
    /// The builtin's name.
    // G-allow: read by the realize kind, which lowers a call by its builtin's name (PRD geometry-on-the-core 5.6, D8), built by ε #12298
    pub fn builtin(&self) -> &str {
        &self.builtin
    }

    /// The call's inputs, in parameter order; an operand is a `Value::Geometry`.
    // G-allow: read by the realize kind, which lowers a call from its inputs (PRD geometry-on-the-core 5.6, D8), built by ε #12298
    pub fn inputs(&self) -> &[Value] {
        &self.inputs
    }

    fn content(&self) -> ContentHash {
        let mut h = ContentHash::of_str(&self.builtin)
            .combine(ContentHash::of_u64(self.inputs.len() as u64));
        for input in &self.inputs {
            h = h.combine(input.exact_content_hash());
        }
        h
    }
}

/// A description's invariant a constructor was asked to break.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DescriptionError {
    /// An input holds a value no description may hold: `Undef`, or an
    /// old-engine reference naming a definition or a kernel number.
    ForbiddenInput {
        builtin: String,
        position: usize,
        kind: &'static str,
    },
    /// A placement's `at` is not a transform.
    PlacementNotTransform { kind: &'static str },
    /// A placement's operand is a selection, not a shape.
    PlacedSelector { kind: SelectorKind },
    /// A selector leaf's first input is not a shape description.
    LeafWithoutShape { builtin: String, found: String },
    /// A composition has too few operands, or a difference other than two.
    CompositionArity {
        combination: SelectorCombination,
        found: usize,
    },
    /// A composition's operand is a shape, not a selection.
    CompositionShapeOperand {
        combination: SelectorCombination,
        position: usize,
    },
    /// A composition's operands select two kinds.
    CompositionMixedKinds {
        combination: SelectorCombination,
        first: SelectorKind,
        other: SelectorKind,
    },
}

impl fmt::Display for DescriptionError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            DescriptionError::ForbiddenInput {
                builtin,
                position,
                kind,
            } => write!(
                f,
                "a geometry description holds no Undef and no old-engine reference: \
                 input {position} of `{builtin}` holds a {kind}"
            ),
            DescriptionError::PlacementNotTransform { kind } => write!(
                f,
                "a placed geometry description is placed by a Transform, not a {kind}"
            ),
            DescriptionError::PlacedSelector { kind } => write!(
                f,
                "a placed geometry description places a shape, not a {kind}"
            ),
            DescriptionError::LeafWithoutShape { builtin, found } => write!(
                f,
                "a selector `{builtin}` selects from a shape description as its first input, \
                 found {found}"
            ),
            DescriptionError::CompositionArity { combination, found } => match combination {
                SelectorCombination::Difference => write!(
                    f,
                    "a selector difference takes exactly 2 operands, found {found}"
                ),
                SelectorCombination::Union | SelectorCombination::Intersection => write!(
                    f,
                    "a selector {} takes at least 2 operands, found {found}",
                    combination.name()
                ),
            },
            DescriptionError::CompositionShapeOperand {
                combination,
                position,
            } => write!(
                f,
                "a selector {} combines selections: operand {position} is a shape",
                combination.name()
            ),
            DescriptionError::CompositionMixedKinds {
                combination,
                first,
                other,
            } => write!(
                f,
                "a selector {} combines selections of one kind, found {first} and {other}",
                combination.name()
            ),
        }
    }
}

impl std::error::Error for DescriptionError {}

impl GeometryDescription {
    /// A shape made by the geometry builtin `builtin` from `inputs`, in
    /// parameter order (an operand is a `Value::Geometry`).
    pub fn operation(builtin: &str, inputs: Vec<Value>) -> Result<Self, DescriptionError> {
        check_inputs(builtin, &inputs)?;
        Ok(Self::new(DescriptionForm::Operation(DescriptionCall {
            builtin: Arc::from(builtin),
            inputs,
        })))
    }

    /// `operand` placed by the transform `at`.
    pub fn placed(at: Value, operand: GeometryDescription) -> Result<Self, DescriptionError> {
        check_inputs("placed", std::slice::from_ref(&at))?;
        if !matches!(at, Value::Transform { .. }) {
            return Err(DescriptionError::PlacementNotTransform {
                kind: at.kind_name(),
            });
        }
        if let Some(kind) = operand.selector_kind() {
            return Err(DescriptionError::PlacedSelector { kind });
        }
        Ok(Self::new(DescriptionForm::Placed { at, operand }))
    }

    /// A selection of the sub-shapes of `kind`, by the selector builtin
    /// `builtin` whose first input is the shape it selects from.
    pub fn selector_leaf(
        kind: SelectorKind,
        builtin: &str,
        inputs: Vec<Value>,
    ) -> Result<Self, DescriptionError> {
        check_inputs(builtin, &inputs)?;
        check_leaf_source(builtin, &inputs)?;
        Ok(Self::new(DescriptionForm::Selector {
            kind,
            query: SelectorQuery::Leaf(DescriptionCall {
                builtin: Arc::from(builtin),
                inputs,
            }),
        }))
    }

    /// The `combination` of the selections `operands`, all of one kind.
    pub fn selector_composition(
        combination: SelectorCombination,
        operands: Vec<GeometryDescription>,
    ) -> Result<Self, DescriptionError> {
        let kind = check_composition(combination, &operands)?;
        Ok(Self::new(DescriptionForm::Selector {
            kind,
            query: SelectorQuery::Composition {
                combination,
                operands,
            },
        }))
    }

    fn new(form: DescriptionForm) -> Self {
        let content = content_of(&form);
        GeometryDescription(Arc::new(Node { form, content }))
    }

    /// The hash of the description's tree, computed once at construction.
    pub fn content(&self) -> ContentHash {
        self.0.content
    }

    /// The form of the description's root.
    // G-allow: read by the realize kind, one node per operation of the tree (PRD geometry-on-the-core 5.6, D4), built by ε #12298
    pub fn form(&self) -> &DescriptionForm {
        &self.0.form
    }

    /// The kind a selector description selects; `None` for a shape.
    pub fn selector_kind(&self) -> Option<SelectorKind> {
        match &self.0.form {
            DescriptionForm::Selector { kind, .. } => Some(*kind),
            DescriptionForm::Operation(_) | DescriptionForm::Placed { .. } => None,
        }
    }

    /// Whether the described value has type `ty`: a shape is `Geometry`; a
    /// selection of kind k is `Selector(k)` and `AnySelector`.
    pub fn is_of_type(&self, ty: &Type) -> bool {
        match (self.selector_kind(), ty) {
            (None, Type::Geometry) => true,
            (Some(kind), Type::Selector(wanted)) => kind == *wanted,
            (Some(_), Type::AnySelector) => true,
            _ => false,
        }
    }

    /// The type of the described value: `Geometry` for a shape,
    /// `Selector(k)` for a selection of kind k.
    pub fn value_type(&self) -> Type {
        match self.selector_kind() {
            None => Type::Geometry,
            Some(kind) => Type::Selector(kind),
        }
    }

    /// The name of the root's call: the builtin, `placed`, or the
    /// composition's combination.
    pub fn root_name(&self) -> &str {
        match &self.0.form {
            DescriptionForm::Operation(call)
            | DescriptionForm::Selector {
                query: SelectorQuery::Leaf(call),
                ..
            } => call.builtin(),
            DescriptionForm::Placed { .. } => "placed",
            DescriptionForm::Selector {
                query: SelectorQuery::Composition { combination, .. },
                ..
            } => combination.name(),
        }
    }
}

impl PartialEq for GeometryDescription {
    /// Two descriptions are equal when their trees are, which is when their
    /// contents are (bar a 128-bit collision).
    fn eq(&self, other: &Self) -> bool {
        self.0.content == other.0.content
    }
}

impl Eq for GeometryDescription {}

impl fmt::Debug for GeometryDescription {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("GeometryDescription")
            .field("form", &self.0.form)
            .field("content", &self.0.content)
            .finish()
    }
}

impl fmt::Display for GeometryDescription {
    /// The canonical tree: `box(<v>, <v>, <v>)`, each input by `Value`'s
    /// Display (an operand prints its own tree), `placed(<at>, <tree>)`, a
    /// leaf as its call, a composition as `union(..)` / `intersection(..)` /
    /// `difference(..)`.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match &self.0.form {
            DescriptionForm::Operation(call)
            | DescriptionForm::Selector {
                query: SelectorQuery::Leaf(call),
                ..
            } => write_call(f, call.builtin(), call.inputs()),
            DescriptionForm::Placed { at, operand } => write!(f, "placed({at}, {operand})"),
            DescriptionForm::Selector {
                query:
                    SelectorQuery::Composition {
                        combination,
                        operands,
                    },
                ..
            } => write_call(f, combination.name(), operands),
        }
    }
}

fn write_call<T: fmt::Display>(f: &mut fmt::Formatter<'_>, name: &str, args: &[T]) -> fmt::Result {
    write!(f, "{name}(")?;
    for (i, arg) in args.iter().enumerate() {
        if i > 0 {
            write!(f, ", ")?;
        }
        write!(f, "{arg}")?;
    }
    write!(f, ")")
}

/// The content of a form: a tagged fold over the tree as written, with no
/// algebraic normalisation (`union(a, b)` and `union(b, a)` differ).
fn content_of(form: &DescriptionForm) -> ContentHash {
    match form {
        DescriptionForm::Operation(call) => ContentHash::of(&[0]).combine(call.content()),
        DescriptionForm::Placed { at, operand } => ContentHash::of(&[1])
            .combine(at.exact_content_hash())
            .combine(operand.content()),
        DescriptionForm::Selector { kind, query } => {
            let h = ContentHash::of(&[2, selector_kind_byte(*kind)]);
            match query {
                SelectorQuery::Leaf(call) => {
                    h.combine(ContentHash::of(&[0])).combine(call.content())
                }
                SelectorQuery::Composition {
                    combination,
                    operands,
                } => {
                    let mut h = h
                        .combine(ContentHash::of(&[1, combination.content_byte()]))
                        .combine(ContentHash::of_u64(operands.len() as u64));
                    for operand in operands {
                        h = h.combine(operand.content());
                    }
                    h
                }
            }
        }
    }
}

/// Frozen content-hash byte of a selector kind, never derived from
/// declaration order.
fn selector_kind_byte(kind: SelectorKind) -> u8 {
    match kind {
        SelectorKind::Face => 0,
        SelectorKind::Edge => 1,
        SelectorKind::Body => 2,
        SelectorKind::Vertex => 3,
    }
}

/// Invariant: no input holds `Undef` or an old-engine reference
/// (`GeometryHandle`, `Selector`, `Feature`), at any depth.
fn check_inputs(builtin: &str, inputs: &[Value]) -> Result<(), DescriptionError> {
    for (position, input) in inputs.iter().enumerate() {
        let found = Cell::new(None);
        input.any_deep(&|v| {
            let forbidden = matches!(
                v,
                Value::Undef
                    | Value::GeometryHandle { .. }
                    | Value::Selector(_)
                    | Value::Feature(_)
            );
            if forbidden {
                found.set(Some(v.kind_name()));
            }
            forbidden
        });
        if let Some(kind) = found.get() {
            return Err(DescriptionError::ForbiddenInput {
                builtin: builtin.to_string(),
                position,
                kind,
            });
        }
    }
    Ok(())
}

/// Invariant: a selector leaf's first input is a shape description.
fn check_leaf_source(builtin: &str, inputs: &[Value]) -> Result<(), DescriptionError> {
    let found = match inputs.first() {
        Some(Value::Geometry(source)) => match source.selector_kind() {
            None => return Ok(()),
            Some(kind) => kind.to_string(),
        },
        Some(other) => other.kind_name().to_string(),
        None => "no input".to_string(),
    };
    Err(DescriptionError::LeafWithoutShape {
        builtin: builtin.to_string(),
        found,
    })
}

/// Invariant: a composition has at least two (a difference exactly two)
/// selection operands, all of one kind; answers that kind.
fn check_composition(
    combination: SelectorCombination,
    operands: &[GeometryDescription],
) -> Result<SelectorKind, DescriptionError> {
    let arity_ok = match combination {
        SelectorCombination::Difference => operands.len() == 2,
        SelectorCombination::Union | SelectorCombination::Intersection => operands.len() >= 2,
    };
    if !arity_ok {
        return Err(DescriptionError::CompositionArity {
            combination,
            found: operands.len(),
        });
    }
    let mut first = None;
    for (position, operand) in operands.iter().enumerate() {
        let Some(kind) = operand.selector_kind() else {
            return Err(DescriptionError::CompositionShapeOperand {
                combination,
                position,
            });
        };
        match first {
            None => first = Some(kind),
            Some(first) if first != kind => {
                return Err(DescriptionError::CompositionMixedKinds {
                    combination,
                    first,
                    other: kind,
                });
            }
            Some(_) => {}
        }
    }
    first.ok_or(DescriptionError::CompositionArity {
        combination,
        found: operands.len(),
    })
}

#[cfg(test)]
mod tests;
