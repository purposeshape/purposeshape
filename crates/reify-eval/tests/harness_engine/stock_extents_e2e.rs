//! M-WASTE PRD §5 B17 under eval: `std.stock.sheet`'s `Stocked` extents and offcut fold
//! exactly on a real OCCT box, and a `SheetStock` catalog reads back member by member.
//!
//! Numeric bases (PRD §5): GProp matches the analytic volume to 1.4e-16 relative, so the
//! 1e-10 relative offcut bound leaves about 1e6 ulps of slack while sitting five orders
//! below the 3.2e-5 relative offcut a tolerance-padded bounding box produced.

use reify_constraints::SimpleConstraintChecker;
use reify_core::ValueCellId;
use reify_eval::{BuildResult, Engine, SolverPosture};
use reify_ir::Value;
use reify_test_support::bootstrap_parse_and_compile_with_stdlib;

const BOX_VOLUME_M3: f64 = 0.040 * 0.030 * 0.010;
const OFFCUT_REL_TOL: f64 = 1e-10;
const EXTENT_TOL_M: f64 = 1e-12;

fn realize_fixture() -> BuildResult {
    let path = reify_test_support::workspace_root::workspace_root()
        .join("tests/prd-gate/fixtures/mwaste_stocked_extents.ri");
    let source = std::fs::read_to_string(&path)
        .unwrap_or_else(|e| panic!("failed to read {}: {e}", path.display()));
    let compiled = bootstrap_parse_and_compile_with_stdlib(&source);
    let mut engine = Engine::new(
        SolverPosture::SolverFree,
        Box::new(SimpleConstraintChecker),
        Some(Box::new(reify_kernel_occt::OcctKernelHandle::spawn())),
    );
    engine.realize_for_check(&compiled)
}

#[track_caller]
fn cell<'a>(result: &'a BuildResult, entity: &str, member: &str) -> &'a Value {
    result
        .values
        .get(&ValueCellId::new(entity, member))
        .unwrap_or_else(|| panic!("no cell {entity}.{member} after realization"))
}

#[track_caller]
fn number(result: &BuildResult, entity: &str, member: &str) -> f64 {
    let value = cell(result, entity, member);
    value
        .as_f64()
        .unwrap_or_else(|| panic!("{entity}.{member} must fold to a number, got {value:?}"))
}

#[test]
fn stocked_extents_offcut_and_sheet_stock_catalog_fold_under_occt() {
    let result = realize_fixture();
    assert_box_part_has_exact_extents_and_no_offcut(&result);
    assert_pocket_part_offcut_is_the_cavity_volume(&result);
    assert_catalog_reads_back_count_price_thickness_and_material(&result);
}

fn assert_box_part_has_exact_extents_and_no_offcut(result: &BuildResult) {
    let offcut = number(result, "BoxPart", "offcut_volume");
    assert!(
        offcut.abs() <= OFFCUT_REL_TOL * BOX_VOLUME_M3,
        "BoxPart.offcut_volume = {offcut} m^3; a box is its own blank (B17)"
    );
    for (member, expected) in [
        ("extent_x", 0.040),
        ("extent_y", 0.030),
        ("extent_z", 0.010),
    ] {
        let extent = number(result, "BoxPart", member);
        assert!(
            (extent - expected).abs() <= EXTENT_TOL_M,
            "BoxPart.{member} = {extent} m, expected {expected} m"
        );
    }
    assert_eq!(cell(result, "BoxPart", "quantity"), &Value::Int(1));
}

fn assert_pocket_part_offcut_is_the_cavity_volume(result: &BuildResult) {
    let cavity = std::f64::consts::PI * 5e-3_f64.powi(2) * 4e-3;
    let offcut = number(result, "PocketPart", "offcut_volume");
    assert!(
        (offcut / cavity - 1.0).abs() <= 1e-9,
        "PocketPart.offcut_volume = {offcut} m^3, expected the cavity π r² h = {cavity} m^3"
    );
}

fn assert_catalog_reads_back_count_price_thickness_and_material(result: &BuildResult) {
    assert_eq!(cell(result, "StockCatalog", "n"), &Value::Int(2));
    let price = number(result, "StockCatalog", "p1");
    assert!(
        (price - 90.0).abs() < 1e-9,
        "StockCatalog.p1 = {price}, expected 90 USD"
    );
    let thickness = number(result, "StockCatalog", "t0");
    assert!(
        (thickness - 0.002).abs() < 1e-12,
        "StockCatalog.t0 = {thickness} m, expected 0.002 m"
    );
    assert_eq!(
        cell(result, "StockCatalog", "m0"),
        &Value::String("Steel".to_owned())
    );
}
