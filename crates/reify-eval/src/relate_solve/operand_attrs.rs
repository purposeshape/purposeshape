//! The analytic attributes of relate-solve operands (solver-unification α).
//!
//! An operand's datum `Value` carries geometry only. Its source surface's or
//! curve's attributes (radius, semi-angle, apex, minor radius) are re-derived
//! from the sub-build that realized the datum, while that build's kernel shapes
//! and swept-kind table are live. The parent's `realize_operands` is the only
//! caller: it runs the sub-build and this derivation in one call, so no caller
//! can separate the two or put another build between them.
//!
//! This module takes lowered `(structure, member)` datum cells and reads only
//! the compiled module, the build's value map and the engine's kernel.

use std::collections::HashMap;

use reify_compiler::CompiledModule;
use reify_core::ValueCellId;
use reify_ir::datum_projection::FeatureDatumMember;
use reify_ir::{CompiledExprKind, DatumAttrs, GeometryHandleId, Value, ValueMap};

use crate::Engine;
use crate::feature_datum::{FeatureDatumBundle, datum_to_value, feature_datum_bundle};

/// The analytic attributes of each `(structure, member)` datum cell in
/// `cells`, keyed the same way, re-derived from the realize-only sub-build
/// that `values` came from. A cell with no attributes has no entry.
///
/// A cell gets attributes only when its template cell is a feature-datum
/// projection (`<receiver>.axis` / `.plane` / `.point` / `.dir`) over a
/// realized geometry handle, and the receiver's re-derived bundle projects
/// uniquely to the very datum the sub-build wrote. A selector receiver, an
/// alias or a user-fn result gets none.
///
/// Each cell is derived once, and each receiver's bundle is built once.
pub(super) fn derive<'a>(
    cells: impl IntoIterator<Item = (&'a str, &'a str)>,
    module: &CompiledModule,
    values: &ValueMap,
    engine: &mut Engine,
) -> HashMap<(String, String), DatumAttrs> {
    let mut derived: HashMap<(String, String), Option<DatumAttrs>> = HashMap::new();
    let mut bundles: HashMap<GeometryHandleId, Option<FeatureDatumBundle>> = HashMap::new();
    for (structure, member) in cells {
        let key = (structure.to_string(), member.to_string());
        if derived.contains_key(&key) {
            continue;
        }
        let attrs = cell_attrs(structure, member, module, values, engine, &mut bundles);
        derived.insert(key, attrs);
    }
    derived
        .into_iter()
        .filter_map(|(key, attrs)| Some((key, attrs?)))
        .collect()
}

/// [`derive`] for one cell; `bundles` caches each receiver's bundle.
fn cell_attrs(
    structure: &str,
    member: &str,
    module: &CompiledModule,
    values: &ValueMap,
    engine: &mut Engine,
    bundles: &mut HashMap<GeometryHandleId, Option<FeatureDatumBundle>>,
) -> Option<DatumAttrs> {
    let cell_id = ValueCellId::new(structure, member);
    let template = module.templates.iter().find(|t| t.name == structure)?;
    let cell = template.value_cells.iter().find(|c| c.id == cell_id)?;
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
    let Value::GeometryHandle {
        kernel_handle: Some(handle),
        ..
    } = values.get(receiver)?
    else {
        return None;
    };
    let bundle = bundles
        .entry(*handle)
        .or_insert_with(|| engine.realized_feature_datum_bundle(*handle))
        .as_ref()?;
    let datum = bundle.unique(projection)?;
    // Attributes describe the datum they were derived with: a cell whose value
    // is not that datum gets none.
    if datum_to_value(datum) != *values.get(&cell_id)? {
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
    use reify_ir::{AnalyticDatum, DatumForm, FaceSurfaceKind, UnitVec3};
    use reify_test_support::MockConstraintChecker;
    use reify_test_support::check_faithful::check_source_as;
    use reify_test_support::mocks::MockGeometryKernel;

    use super::*;
    use crate::feature_datum::Datum;

    const SOURCE: &str = "structure Bolt {
    let shank = cylinder(3mm, 20mm)
    let shank_axis : Axis = shank.axis
    let alias_axis : Axis = shank_axis
}
";
    /// The shank's kernel handle in the hand-built value map, and its one face.
    const SHANK: GeometryHandleId = GeometryHandleId(7);
    const SIDE: GeometryHandleId = GeometryHandleId(8);

    fn z() -> UnitVec3 {
        UnitVec3::from_vector([0.0, 0.0, 1.0]).expect("non-degenerate")
    }

    /// An engine whose default kernel answers `SHANK` with one cylindrical
    /// face of radius 3 mm on world Z.
    fn engine() -> Engine {
        let kernel = MockGeometryKernel::new()
            .with_extracted_faces(SHANK, vec![SIDE])
            .with_extracted_edges(SHANK, vec![])
            .with_face_analytic_datum_result(
                SIDE,
                AnalyticDatum::Cylinder {
                    origin: [0.0, 0.0, 0.0],
                    axis: z(),
                    radius: 0.003,
                },
            );
        Engine::new(
            crate::SolverPosture::SolverFree,
            Box::new(MockConstraintChecker::new()),
            Some(Box::new(kernel)),
        )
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
        values.insert(
            ValueCellId::new("Bolt", "shank"),
            Value::GeometryHandle {
                realization_ref: RealizationNodeId::new("Bolt.shank", 0),
                upstream_values_hash: [7u8; 32],
                kernel_handle,
            },
        );
        values.insert(ValueCellId::new("Bolt", "shank_axis"), axis.clone());
        values.insert(ValueCellId::new("Bolt", "alias_axis"), axis);
        values
    }

    fn derive_one(member: &str, values: &ValueMap) -> Option<DatumAttrs> {
        let check = check_source_as("bolt", SOURCE);
        assert!(check.errors().is_empty(), "{:?}", check.errors());
        let mut engine = engine();
        derive([("Bolt", member)], check.entry(), values, &mut engine)
            .remove(&("Bolt".to_string(), member.to_string()))
    }

    #[test]
    fn a_projection_cell_over_a_realized_handle_carries_its_attributes() {
        let attrs = derive_one("shank_axis", &values(Some(SHANK), z_axis_value()));
        assert_eq!(
            attrs,
            Some(DatumAttrs {
                radius: Some(0.003),
                ..DatumAttrs::of(DatumForm::Surface(FaceSurfaceKind::Cylinder))
            })
        );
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
}
