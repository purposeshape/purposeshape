//! The analytic attributes of relate-solve operands (solver-unification α).
//!
//! An operand's datum `Value` carries geometry only. Its source surface's or
//! curve's attributes (radius, semi-angle, apex, minor radius) are re-derived
//! from the sub-build that realized the datum, while that build's kernel shapes
//! and swept-kind table are live. The parent's `realize_operands` is the only
//! caller: it runs the sub-build and this derivation in one call, so no caller
//! can separate the two or put another build between them.
//!
//! It also projects a datum-trait operand (`let roll : CylindricalFeature =
//! body`, task #5588) to its feature's conforming datum and attributes, or
//! refuses it with a typed cause.
//!
//! This module takes lowered `(structure, member)` datum cells and reads only
//! the compiled module, the build's value map and the engine's kernel.

use std::collections::HashMap;
use std::fmt;

use reify_compiler::CompiledModule;
use reify_core::ValueCellId;
use reify_ir::datum_projection::FeatureDatumMember;
use reify_ir::{
    CompiledExprKind, DatumAttrs, DatumForm, DatumTrait, GeometryHandleId, Value, ValueMap,
};

use crate::Engine;
use crate::feature_datum::{FeatureDatumBundle, datum_to_value, feature_datum_bundle};

/// What the realization learned about one operand cell.
#[derive(Debug, Clone, PartialEq)]
pub(super) enum CellOutcome {
    /// A feature-datum projection cell's analytic attributes.
    Attrs(DatumAttrs),
    /// A datum-trait cell's conforming datum, which replaces the cell's raw
    /// feature value as the operand, and its attributes.
    Bound { datum: Value, attrs: DatumAttrs },
    /// A datum-trait cell whose feature does not conform.
    Refused(TraitRefusal),
}

/// Why a datum-trait operand's feature does not conform to its trait.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TraitRefusal {
    pub trait_: DatumTrait,
    pub cause: TraitRefusalCause,
}

/// The typed cause of a [`TraitRefusal`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TraitRefusalCause {
    /// The operand holds no realized geometry handle.
    NoRealizedFeature,
    /// The feature does not project exactly one datum of the trait's kind.
    NoUniqueDatum { candidates: usize },
    /// The unique datum comes from a form the trait does not accept, or from
    /// no analytic form at all (`None`).
    WrongForm(Option<DatumForm>),
    /// The datum carries no radius.
    NoRadius,
}

/// The cause, phrased to follow "its feature …", shared by every renderer.
impl fmt::Display for TraitRefusal {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let datum = self.trait_.projection().as_str();
        match self.cause {
            TraitRefusalCause::NoRealizedFeature => f.write_str("is not a realized feature"),
            TraitRefusalCause::NoUniqueDatum { candidates } => {
                write!(f, "carries {candidates} {datum} datums, not exactly one")
            }
            TraitRefusalCause::WrongForm(Some(form)) => {
                write!(f, "has its unique {datum} from a {form} surface")
            }
            TraitRefusalCause::WrongForm(None) => {
                write!(f, "has its unique {datum} from no analytic surface")
            }
            TraitRefusalCause::NoRadius => write!(f, "has its unique {datum} with no radius"),
        }
    }
}

/// What the realization learned about each `(structure, member)` operand cell
/// in `cells`, keyed the same way, re-derived from the realize-only sub-build
/// that `values` came from. A cell it learned nothing about has no entry.
///
/// A projection cell gets attributes only when its template cell is a
/// feature-datum projection (`<receiver>.axis` / `.plane` / `.point` / `.dir`)
/// over a realized geometry handle, and the receiver's re-derived bundle
/// projects uniquely to the very datum the sub-build wrote. A selector
/// receiver, an alias or a user-fn result gets none.
///
/// A datum-trait cell (typed `CylindricalFeature` / `SphericalFeature`) is
/// always bound or refused, never left out: its feature must project a unique
/// datum of the trait's kind, of an accepted form, carrying a radius.
///
/// Each cell is derived once, and each feature's bundle is built once.
pub(super) fn derive<'a>(
    cells: impl IntoIterator<Item = (&'a str, &'a str)>,
    module: &CompiledModule,
    values: &ValueMap,
    engine: &mut Engine,
) -> HashMap<(String, String), CellOutcome> {
    let mut derived: HashMap<(String, String), Option<CellOutcome>> = HashMap::new();
    let mut bundles: HashMap<GeometryHandleId, Option<FeatureDatumBundle>> = HashMap::new();
    for (structure, member) in cells {
        let key = (structure.to_string(), member.to_string());
        if derived.contains_key(&key) {
            continue;
        }
        let outcome = cell_outcome(structure, member, module, values, engine, &mut bundles);
        derived.insert(key, outcome);
    }
    derived
        .into_iter()
        .filter_map(|(key, outcome)| Some((key, outcome?)))
        .collect()
}

/// [`derive`] for one cell; `bundles` caches each feature's bundle.
fn cell_outcome(
    structure: &str,
    member: &str,
    module: &CompiledModule,
    values: &ValueMap,
    engine: &mut Engine,
    bundles: &mut HashMap<GeometryHandleId, Option<FeatureDatumBundle>>,
) -> Option<CellOutcome> {
    let cell_id = ValueCellId::new(structure, member);
    let template = module.templates.iter().find(|t| t.name == structure)?;
    let cell = template.value_cells.iter().find(|c| c.id == cell_id)?;
    if let Some(trait_) = DatumTrait::of_type(&cell.cell_type) {
        let handle = feature_handle(values.get(&cell_id)).or_else(|| {
            match &cell.default_expr.as_ref()?.kind {
                CompiledExprKind::ValueRef(feature) => feature_handle(values.get(feature)),
                _ => None,
            }
        });
        let bundle = handle.and_then(|h| bundle_of(h, engine, bundles));
        return Some(match bind(trait_, bundle) {
            Ok((datum, attrs)) => CellOutcome::Bound { datum, attrs },
            Err(cause) => CellOutcome::Refused(TraitRefusal { trait_, cause }),
        });
    }
    projection_attrs(cell, &cell_id, values, engine, bundles).map(CellOutcome::Attrs)
}

/// The realized kernel handle a feature value holds.
fn feature_handle(value: Option<&Value>) -> Option<GeometryHandleId> {
    match value? {
        Value::GeometryHandle {
            kernel_handle: Some(handle),
            ..
        } => Some(*handle),
        _ => None,
    }
}

/// `handle`'s feature-datum bundle, built once per handle.
fn bundle_of<'b>(
    handle: GeometryHandleId,
    engine: &mut Engine,
    bundles: &'b mut HashMap<GeometryHandleId, Option<FeatureDatumBundle>>,
) -> Option<&'b FeatureDatumBundle> {
    bundles
        .entry(handle)
        .or_insert_with(|| engine.realized_feature_datum_bundle(handle))
        .as_ref()
}

/// A datum trait's conforming datum and attributes in `bundle`, or the cause
/// it does not conform.
fn bind(
    trait_: DatumTrait,
    bundle: Option<&FeatureDatumBundle>,
) -> Result<(Value, DatumAttrs), TraitRefusalCause> {
    let bundle = bundle.ok_or(TraitRefusalCause::NoRealizedFeature)?;
    let projection = trait_.projection();
    let datum = bundle
        .unique(projection)
        .ok_or_else(|| TraitRefusalCause::NoUniqueDatum {
            candidates: group_len(bundle, projection),
        })?;
    let attrs = datum
        .attrs()
        .filter(|a| trait_.accepts(a.form))
        .ok_or(TraitRefusalCause::WrongForm(datum.attrs().map(|a| a.form)))?;
    if attrs.radius.is_none() {
        return Err(TraitRefusalCause::NoRadius);
    }
    Ok((datum_to_value(datum), attrs))
}

/// How many datums `bundle` holds for `member`.
fn group_len(bundle: &FeatureDatumBundle, member: FeatureDatumMember) -> usize {
    match member {
        FeatureDatumMember::Axis => bundle.axes.len(),
        FeatureDatumMember::Plane => bundle.planes.len(),
        FeatureDatumMember::Point => bundle.points.len(),
        FeatureDatumMember::Dir => bundle.directions.len(),
    }
}

/// A feature-datum projection cell's attributes (see [`derive`]).
fn projection_attrs(
    cell: &reify_compiler::ValueCellDecl,
    cell_id: &ValueCellId,
    values: &ValueMap,
    engine: &mut Engine,
    bundles: &mut HashMap<GeometryHandleId, Option<FeatureDatumBundle>>,
) -> Option<DatumAttrs> {
    let CompiledExprKind::MethodCall {
        object,
        method,
        args,
    } = &cell.default_expr.as_ref()?.kind
    else {
        return None;
    };
    if !args.is_empty() {
        return None;
    }
    let projection = FeatureDatumMember::from_name(method)?;
    let CompiledExprKind::ValueRef(receiver) = &object.kind else {
        return None;
    };
    let handle = feature_handle(values.get(receiver))?;
    let datum = bundle_of(handle, engine, bundles)?.unique(projection)?;
    // Attributes describe the datum they were derived with: a cell whose value
    // is not that datum gets none.
    if datum_to_value(datum) != *values.get(cell_id)? {
        return None;
    }
    datum.attrs()
}

impl Engine {
    /// The feature-datum bundle of `handle` on the default kernel, with the
    /// swept-kind history the last realization recorded for it. `None` with no
    /// default kernel. Read right after a sub-build, while its shapes are live.
    fn realized_feature_datum_bundle(
        &mut self,
        handle: GeometryHandleId,
    ) -> Option<FeatureDatumBundle> {
        let name = self.default_kernel_name.as_deref()?;
        let kernel = self.geometry_kernels.get_mut(name)?;
        let history = self.swept_kind_table.lookup(handle);
        Some(feature_datum_bundle(handle, kernel.as_mut(), history))
    }
}

#[cfg(test)]
mod tests {
    //! Unit tests over a hand-built value map, so each `None` exit is reached
    //! on its own; the real-OCCT round trip is in tests/relate_solve_e2e.rs.

    use reify_core::identity::RealizationNodeId;
    use reify_ir::{AnalyticDatum, DatumForm, DatumTrait, FaceSurfaceKind, UnitVec3};
    use reify_test_support::MockConstraintChecker;
    use reify_test_support::check_faithful::check_source_as;
    use reify_test_support::mocks::MockGeometryKernel;

    use super::*;
    use crate::feature_datum::Datum;

    const SOURCE: &str = "import std.geometry.traits

structure Bolt {
    let shank = cylinder(3mm, 20mm)
    let shank_axis : Axis = shank.axis
    let alias_axis : Axis = shank_axis
    let roll : CylindricalFeature = shank
    let ball : SphericalFeature = shank
}
";
    /// The shank's kernel handle in the hand-built value map, and its faces.
    const SHANK: GeometryHandleId = GeometryHandleId(7);
    const SIDE: GeometryHandleId = GeometryHandleId(8);
    const SIDE2: GeometryHandleId = GeometryHandleId(9);

    fn z() -> UnitVec3 {
        UnitVec3::from_vector([0.0, 0.0, 1.0]).expect("non-degenerate")
    }

    /// The 3 mm cylindrical face on world Z the shank answers by default.
    fn z_cylinder() -> AnalyticDatum {
        AnalyticDatum::Cylinder {
            origin: [0.0, 0.0, 0.0],
            axis: z(),
            radius: 0.003,
        }
    }

    /// An engine whose default kernel answers `SHANK` with one face per entry
    /// of `faces`.
    fn engine_with(faces: Vec<(GeometryHandleId, AnalyticDatum)>) -> Engine {
        let mut kernel = MockGeometryKernel::new()
            .with_extracted_faces(SHANK, faces.iter().map(|(f, _)| *f).collect())
            .with_extracted_edges(SHANK, vec![]);
        for (face, datum) in faces {
            kernel = kernel.with_face_analytic_datum_result(face, datum);
        }
        Engine::new(
            crate::SolverPosture::SolverFree,
            Box::new(MockConstraintChecker::new()),
            Some(Box::new(kernel)),
        )
    }

    /// An engine whose default kernel answers `SHANK` with one cylindrical
    /// face of radius 3 mm on world Z.
    fn engine() -> Engine {
        engine_with(vec![(SIDE, z_cylinder())])
    }

    /// The datum the bundle re-derives for `SHANK`, as its cell `Value`.
    fn z_axis_value() -> Value {
        datum_to_value(&Datum::Axis {
            origin: [0.0, 0.0, 0.0],
            direction: z(),
            attrs: None,
        })
    }

    /// The value map a sub-build would write: the shank's handle and both
    /// datum cells holding `axis`.
    fn values(kernel_handle: Option<GeometryHandleId>, axis: Value) -> ValueMap {
        let mut values = ValueMap::new();
        values.insert(ValueCellId::new("Bolt", "shank"), handle(kernel_handle));
        values.insert(ValueCellId::new("Bolt", "shank_axis"), axis.clone());
        values.insert(ValueCellId::new("Bolt", "alias_axis"), axis);
        values
    }

    fn handle(kernel_handle: Option<GeometryHandleId>) -> Value {
        Value::GeometryHandle {
            realization_ref: RealizationNodeId::new("Bolt.shank", 0),
            upstream_values_hash: [7u8; 32],
            kernel_handle,
        }
    }

    fn derive_with(member: &str, values: &ValueMap, mut engine: Engine) -> Option<CellOutcome> {
        let check = check_source_as("bolt", SOURCE);
        assert!(check.errors().is_empty(), "{:?}", check.errors());
        derive([("Bolt", member)], check.entry(), values, &mut engine)
            .remove(&("Bolt".to_string(), member.to_string()))
    }

    fn derive_one(member: &str, values: &ValueMap) -> Option<CellOutcome> {
        derive_with(member, values, engine())
    }

    fn cylinder_attrs(radius: f64) -> DatumAttrs {
        DatumAttrs {
            radius: Some(radius),
            ..DatumAttrs::of(DatumForm::Surface(FaceSurfaceKind::Cylinder))
        }
    }

    #[test]
    fn a_projection_cell_over_a_realized_handle_carries_its_attributes() {
        let outcome = derive_one("shank_axis", &values(Some(SHANK), z_axis_value()));
        assert_eq!(outcome, Some(CellOutcome::Attrs(cylinder_attrs(0.003))));
    }

    /// The equality guard: a cell holding a datum other than the re-derived
    /// one, here a parallel axis 10 mm off, gets no attributes.
    #[test]
    fn a_cell_holding_another_datum_gets_no_attributes() {
        let offset = datum_to_value(&Datum::Axis {
            origin: [0.01, 0.0, 0.0],
            direction: z(),
            attrs: None,
        });
        assert_eq!(derive_one("shank_axis", &values(Some(SHANK), offset)), None);
    }

    /// An alias holds the very datum, but is no projection.
    #[test]
    fn an_alias_cell_gets_no_attributes() {
        assert_eq!(
            derive_one("alias_axis", &values(Some(SHANK), z_axis_value())),
            None
        );
    }

    #[test]
    fn a_receiver_with_no_kernel_handle_gets_no_attributes() {
        assert_eq!(
            derive_one("shank_axis", &values(None, z_axis_value())),
            None
        );
    }

    // ── Datum-trait cells (task #5588) ───────────────────────────────────

    fn refused(t: DatumTrait, cause: TraitRefusalCause) -> Option<CellOutcome> {
        Some(CellOutcome::Refused(TraitRefusal { trait_: t, cause }))
    }

    /// (a) A CylindricalFeature over a feature with one cylinder face binds its
    /// axis and radius; the handle is read off the cell's initializer.
    #[test]
    fn a_cylindrical_feature_binds_its_unique_axis_and_radius() {
        let outcome = derive_one("roll", &values(Some(SHANK), z_axis_value()));
        assert_eq!(
            outcome,
            Some(CellOutcome::Bound {
                datum: z_axis_value(),
                attrs: cylinder_attrs(0.003),
            })
        );
    }

    /// A datum-trait cell holding a realized handle of its own reads it.
    #[test]
    fn a_datum_trait_cell_holding_its_own_handle_reads_it() {
        let mut values = values(None, z_axis_value());
        values.insert(ValueCellId::new("Bolt", "roll"), handle(Some(SHANK)));
        assert!(matches!(
            derive_one("roll", &values),
            Some(CellOutcome::Bound { .. })
        ));
    }

    /// (b) A sphere face projects a point, not an axis.
    #[test]
    fn a_cylindrical_feature_over_a_sphere_has_no_axis() {
        let sphere = AnalyticDatum::Sphere {
            centre: [0.0, 0.0, 0.0],
            radius: 0.004,
        };
        let outcome = derive_with(
            "roll",
            &values(Some(SHANK), z_axis_value()),
            engine_with(vec![(SIDE, sphere)]),
        );
        assert_eq!(
            outcome,
            refused(
                DatumTrait::Cylindrical,
                TraitRefusalCause::NoUniqueDatum { candidates: 0 }
            )
        );
    }

    /// (c) A SphericalFeature needs a sphere centre: a cylinder has none, a
    /// sphere binds its centre and radius.
    #[test]
    fn a_spherical_feature_binds_only_a_sphere_centre() {
        assert_eq!(
            derive_one("ball", &values(Some(SHANK), z_axis_value())),
            refused(
                DatumTrait::Spherical,
                TraitRefusalCause::NoUniqueDatum { candidates: 0 }
            )
        );

        let sphere = AnalyticDatum::Sphere {
            centre: [0.0, 0.0, 0.01],
            radius: 0.004,
        };
        let outcome = derive_with(
            "ball",
            &values(Some(SHANK), z_axis_value()),
            engine_with(vec![(SIDE, sphere)]),
        );
        assert_eq!(
            outcome,
            Some(CellOutcome::Bound {
                datum: datum_to_value(&Datum::Point {
                    position: [0.0, 0.0, 0.01],
                    attrs: None,
                }),
                attrs: DatumAttrs {
                    radius: Some(0.004),
                    ..DatumAttrs::of(DatumForm::Surface(FaceSurfaceKind::Sphere))
                },
            })
        );
    }

    /// (d) Two non-coaxial cylinder faces leave the axis ambiguous.
    #[test]
    fn a_cylindrical_feature_over_two_axes_is_ambiguous() {
        let offset = AnalyticDatum::Cylinder {
            origin: [0.02, 0.0, 0.0],
            axis: z(),
            radius: 0.003,
        };
        let outcome = derive_with(
            "roll",
            &values(Some(SHANK), z_axis_value()),
            engine_with(vec![(SIDE, z_cylinder()), (SIDE2, offset)]),
        );
        assert_eq!(
            outcome,
            refused(
                DatumTrait::Cylindrical,
                TraitRefusalCause::NoUniqueDatum { candidates: 2 }
            )
        );
    }

    /// (e) A cone's unique axis is not a cylinder's.
    #[test]
    fn a_cylindrical_feature_over_a_cone_has_the_wrong_form() {
        let cone = AnalyticDatum::Cone {
            origin: [0.0, 0.0, 0.0],
            axis: z(),
            semi_angle: 0.3,
            apex: [0.0, 0.0, 0.01],
        };
        let outcome = derive_with(
            "roll",
            &values(Some(SHANK), z_axis_value()),
            engine_with(vec![(SIDE, cone)]),
        );
        assert_eq!(
            outcome,
            refused(
                DatumTrait::Cylindrical,
                TraitRefusalCause::WrongForm(Some(DatumForm::Surface(FaceSurfaceKind::Cone)))
            )
        );
    }

    /// (f) No realized handle, no feature to verify.
    #[test]
    fn a_datum_trait_cell_with_no_kernel_handle_is_refused() {
        assert_eq!(
            derive_one("roll", &values(None, z_axis_value())),
            refused(
                DatumTrait::Cylindrical,
                TraitRefusalCause::NoRealizedFeature
            )
        );
    }
}
