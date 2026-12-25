//! A unit the second output builds from located pieces of other units
//! (PRD solve-on-the-core 5.6, leaf ε₁ #11838): a term of an objective, its
//! subexpression scaled by its constant factors and its sign turned where
//! it is turned; and a constraint's measure, the list of its comparisons'
//! sides. The pieces stand in one frame (`let_frame`), but may sit in
//! different units of it: an objective's, a `let`'s it looks through, the
//! writer's.
//!
//! A built unit is whole, as a written one is: the references of a piece
//! from a later unit are renamed so no two collide, and each carries its
//! entry of its own unit's table; each constructor site inside a piece is
//! placed in the new tree and its chain numbered again; the functions are
//! the pieces' units' functions, each once, the unit marked where two of
//! them cannot be told apart; and its read set is what the new tree reads.
//! Its content is derived from the pieces
//! ([`UnitContent::assembled`]), since the frames the full content walk
//! needs are consumed when units are finished.

use std::collections::{HashMap, HashSet};
use std::sync::Arc;

use reify_compiler::LOCAL_REFERENCE_ENTITY;
use reify_core::{DimensionVector, Type, ValueCellId};
use reify_ir::{BinOp, CompiledExpr, CompiledFunction, UnOp};

use crate::constructor_sites::{ConstructorSite, ConstructorSites, SiteArgument};
use crate::let_frame::LetFrame;
use crate::located_term::{Located, Term, TermUnits};
use crate::reference_table::{Reference, ReferenceTable};
use crate::search_reads::{Comparing, MeasureShape};
use crate::unit::{self, Unit};
use crate::unit_content::UnitContent;
use crate::unit_id::UnitId;

/// What a built unit's content says it is built as.
const TERM: u64 = 1;
const MEASURE: u64 = 2;

/// The unit of `term`, a term of the objective whose unit is `source`,
/// standing in `frame`: `-(f1 * (f2 * (t / f3)))` for a term `t` turned and
/// scaled by `f1`, `f2` and divided by `f3`, outermost factor first.
pub(crate) fn term(frame: LetFrame<'_>, source: &Unit, term: &Term) -> Unit {
    let located: Vec<Located> = std::iter::once(term.at.clone())
        .chain(term.factors.iter().map(|factor| factor.at.clone()))
        .collect();
    let pieces = Pieces::new(frame, &located);
    let mut tree = pieces.subtree(&term.at);
    let mut placed: Vec<Option<Vec<usize>>> = vec![None; located.len()];
    placed[0] = Some(Vec::new());
    for (k, factor) in term.factors.iter().enumerate().rev() {
        let scale = pieces.subtree(&factor.at);
        let result_type = scaled_type(factor.divides, &scale.result_type, &tree.result_type)
            .unwrap_or_else(|| parent_type(frame, &factor.at));
        let (inner, outer) = if factor.divides { (0, 1) } else { (1, 0) };
        for place in placed.iter_mut().flatten() {
            place.insert(0, inner);
        }
        placed[k + 1] = Some(vec![outer]);
        tree = if factor.divides {
            CompiledExpr::binop(BinOp::Div, tree, scale, result_type)
        } else {
            CompiledExpr::binop(BinOp::Mul, scale, tree, result_type)
        };
    }
    if term.negated {
        for place in placed.iter_mut().flatten() {
            place.insert(0, 0);
        }
        let result_type = tree.result_type.clone();
        tree = CompiledExpr::unop(UnOp::Neg, tree, result_type);
    }
    let mut structure = vec![u64::from(term.negated), term.factors.len() as u64];
    structure.extend(term.factors.iter().map(|factor| u64::from(factor.divides)));
    let placed: Vec<Vec<usize>> = placed
        .into_iter()
        .map(|place| place.expect("every piece of a term is placed"))
        .collect();
    pieces.finish(tree, &located, &placed, source, TERM, &structure)
}

/// The unit of the measure `shape`, of the constraint whose unit is
/// `source`, standing in `frame`: the list of its comparisons' sides, left
/// then right of each, in the shape's order. Its type is a list of the
/// first side's type; evaluation reads no element type.
pub(crate) fn measure(frame: LetFrame<'_>, source: &Unit, shape: &MeasureShape) -> Unit {
    let located: Vec<Located> = shape
        .comparisons()
        .into_iter()
        .flat_map(|(_, left, right)| [left.clone(), right.clone()])
        .collect();
    let pieces = Pieces::new(frame, &located);
    let sides: Vec<CompiledExpr> = located.iter().map(|at| pieces.subtree(at)).collect();
    let element = sides
        .first()
        .map(|side| side.result_type.clone())
        .expect("a measure has a comparison");
    let tree = CompiledExpr::list_literal(sides, Type::List(Box::new(element)));
    let placed: Vec<Vec<usize>> = (0..located.len()).map(|index| vec![index]).collect();
    let mut structure = Vec::new();
    shape_words(shape, &mut structure);
    pieces.finish(tree, &located, &placed, source, MEASURE, &structure)
}

/// `shape` as words, in pre-order: each connective, and each comparison
/// with its op.
fn shape_words(shape: &MeasureShape, words: &mut Vec<u64>) {
    match shape {
        MeasureShape::Comparison { op, .. } => words.push(
            10 + match op {
                Comparing::Lt => 0,
                Comparing::Le => 1,
                Comparing::Gt => 2,
                Comparing::Ge => 3,
                Comparing::Eq => 4,
                Comparing::Ne => 5,
            },
        ),
        MeasureShape::Not(operand) => {
            words.push(1);
            shape_words(operand, words);
        }
        MeasureShape::And(left, right)
        | MeasureShape::Or(left, right)
        | MeasureShape::Implies(left, right) => {
            words.push(match shape {
                MeasureShape::And(..) => 2,
                MeasureShape::Or(..) => 3,
                _ => 4,
            });
            shape_words(left, words);
            shape_words(right, words);
        }
    }
}

/// The type of `term` scaled by `factor`, multiplied or divided, where both
/// are numbers.
fn scaled_type(divides: bool, factor: &Type, term: &Type) -> Option<Type> {
    let dimension = |ty: &Type| match ty {
        Type::Int => Some(None),
        Type::Scalar { dimension } => Some(Some(*dimension)),
        _ => None,
    };
    match (dimension(factor)?, dimension(term)?) {
        (None, None) => Some(Type::Int),
        (factor, term) => {
            let factor = factor.unwrap_or(DimensionVector::DIMENSIONLESS);
            let term = term.unwrap_or(DimensionVector::DIMENSIONLESS);
            let dimension = if divides {
                term.div(&factor)
            } else {
                factor.mul(&term)
            };
            Some(Type::Scalar { dimension })
        }
    }
}

/// The type of the node a located factor scales: its parent's.
fn parent_type(frame: LetFrame<'_>, at: &Located) -> Type {
    let parent = Located {
        units: at.units,
        unit: at.unit,
        place: at.place[..at.place.len().saturating_sub(1)].to_vec(),
    };
    parent.expr(frame).result_type.clone()
}

/// The units a built unit's pieces stand in, each once in the order first
/// met, with the renaming of its references.
struct Pieces<'d> {
    frame: LetFrame<'d>,
    units: Vec<Piece<'d>>,
}

struct Piece<'d> {
    key: (TermUnits, UnitId),
    unit: &'d Unit,
    /// Each reference id renamed; empty for the first unit, whose ids stay.
    renamed: HashMap<ValueCellId, ValueCellId>,
}

impl<'d> Pieces<'d> {
    fn new(frame: LetFrame<'d>, located: &[Located]) -> Self {
        let mut units: Vec<Piece<'d>> = Vec::new();
        for at in located {
            let key = (at.units, at.unit);
            if !units.iter().any(|piece| piece.key == key) {
                units.push(Piece {
                    key,
                    unit: at.unit(frame),
                    renamed: HashMap::new(),
                });
            }
        }
        let mut taken: HashSet<ValueCellId> = units
            .iter()
            .flat_map(|piece| piece.unit.references.iter().map(|r| r.id.clone()))
            .collect();
        let mut next = 0u64;
        for piece in units.iter_mut().skip(1) {
            for reference in piece.unit.references.iter() {
                let fresh = loop {
                    let id = ValueCellId::new(LOCAL_REFERENCE_ENTITY, next.to_string());
                    next += 1;
                    if taken.insert(id.clone()) {
                        break id;
                    }
                };
                piece.renamed.insert(reference.id.clone(), fresh);
            }
        }
        Self { frame, units }
    }

    fn piece(&self, at: &Located) -> &Piece<'d> {
        self.units
            .iter()
            .find(|piece| piece.key == (at.units, at.unit))
            .expect("every piece's unit is listed")
    }

    /// The subexpression at `at`, its references renamed.
    fn subtree(&self, at: &Located) -> CompiledExpr {
        let piece = self.piece(at);
        at.expr(self.frame)
            .clone()
            .map_value_refs(&mut |id| piece.rename(id))
    }

    /// The unit of `tree`, built from `located`, the piece at
    /// `located[k]` placed at `placed[k]` in it, for the member whose unit
    /// is `source`; its content derived as `tag` from the pieces and
    /// `structure`.
    fn finish(
        self,
        tree: CompiledExpr,
        located: &[Located],
        placed: &[Vec<usize>],
        source: &Unit,
        tag: u64,
        structure: &[u64],
    ) -> Unit {
        let mut read = HashSet::new();
        let tree = tree.map_value_refs(&mut |id| {
            read.insert(id.clone());
            id
        });
        let mut references: Vec<Reference> = Vec::new();
        for piece in &self.units {
            for reference in piece.unit.references.iter() {
                let id = piece.rename(reference.id.clone());
                if read.contains(&id) && !references.iter().any(|held| held.id == id) {
                    references.push(Reference {
                        id,
                        ..reference.clone()
                    });
                }
            }
        }
        let mut sites = Vec::new();
        for (at, position) in located.iter().zip(placed) {
            let piece = self.piece(at);
            for site in piece.unit.sites.iter() {
                let Some(rest) = site.place.strip_prefix(at.place.as_slice()) else {
                    continue;
                };
                sites.push(ConstructorSite {
                    place: position.iter().chain(rest).copied().collect(),
                    definition: site.definition.clone(),
                    chain: None,
                    arguments: site
                        .arguments
                        .iter()
                        .map(|argument| SiteArgument {
                            parameter: argument.parameter.clone(),
                            unknown: argument.unknown.clone().map(|id| piece.rename(id)),
                            parameter_type: argument.parameter_type.clone(),
                        })
                        .collect(),
                });
            }
        }
        let content = UnitContent::assembled(
            tag,
            located.iter().map(|at| {
                let units = match at.units {
                    TermUnits::Instance => 0,
                    TermUnits::Writer => 1,
                };
                (self.piece(at).unit.content, units, at.place.as_slice())
            }),
            structure,
        );
        let units: Vec<&Unit> = self.units.iter().map(|piece| piece.unit).collect();
        let (functions, clash) = functions(&units);
        Unit {
            content,
            references: ReferenceTable::new(references),
            sites: ConstructorSites::rebased(&tree, sites),
            functions,
            unresolved_call: units.iter().find_map(|unit| unit.unresolved_call.clone()),
            indistinguishable_functions: units
                .iter()
                .find_map(|unit| unit.indistinguishable_functions.clone())
                .or(clash),
            span: source.span,
            read_references: unit::references_read(&tree),
            tree,
        }
    }
}

impl Piece<'_> {
    fn rename(&self, id: ValueCellId) -> ValueCellId {
        self.renamed.get(&id).cloned().unwrap_or(id)
    }
}

/// The functions of `units`, each once, as reify-expr looks a call up: by
/// name and parameter types; and the name of the first function that two
/// units carry in different versions with that one signature, as when two
/// modules each declare it, where there is one. reify-expr would call one
/// of the two for both, so the unit is marked as a written unit reaching
/// both is ([`Unit::indistinguishable_functions`]), never left to call the
/// first.
fn functions(units: &[&Unit]) -> (Arc<[CompiledFunction]>, Option<String>) {
    if let [unit] = units {
        return (Arc::clone(&unit.functions), None);
    }
    let mut found: Vec<CompiledFunction> = Vec::new();
    let mut clash = None;
    for function in units.iter().flat_map(|unit| unit.functions.iter()) {
        match found.iter().find(|held| one_signature(held, function)) {
            None => found.push(function.clone()),
            Some(held) => {
                if clash.is_none() && format!("{held:?}") != format!("{function:?}") {
                    clash = Some(function.name.clone());
                }
            }
        }
    }
    (found.into(), clash)
}

/// Whether reify-expr's lookup, by name and parameter types, finds `a` and
/// `b` alike.
fn one_signature(a: &CompiledFunction, b: &CompiledFunction) -> bool {
    a.name == b.name
        && a.params.len() == b.params.len()
        && a.params
            .iter()
            .zip(&b.params)
            .all(|((_, of_a), (_, of_b))| of_a == of_b)
}

#[cfg(test)]
mod tests;
