//! M-WASTE PRD §5 B17 under `reify eval`: a `std.stock.sheet` box part folds a zero
//! offcut, and a `SheetStock` catalog prints its count and a member's price. Drives the
//! binary directly: this harness's seam rule forbids `tests/common` helpers.

use std::process::Command;

/// The fixture's `BoxPart` is a 40×30×10 mm box.
const BOX_VOLUME_M3: f64 = 0.040 * 0.030 * 0.010;

#[test]
fn eval_prints_a_zero_offcut_and_the_sheet_stock_catalog() {
    let fixture = reify_test_support::workspace_root::workspace_root()
        .join("tests/prd-gate/fixtures/mwaste_stocked_extents.ri");
    let out = Command::new(reify_test_support::test_package::bin_exe("reify"))
        .arg("eval")
        .arg(&fixture)
        .output()
        .expect("failed to spawn reify");
    let stdout = String::from_utf8_lossy(&out.stdout);
    let stderr = String::from_utf8_lossy(&out.stderr);
    let context = format!("stdout:\n{stdout}\nstderr:\n{stderr}");

    assert!(
        out.status.success(),
        "reify eval must exit 0: {:?}\n{context}",
        out.status
    );
    let lines: Vec<&str> = stdout.lines().map(str::trim).collect();
    for expected in ["StockCatalog.p1 = 90 USD", "StockCatalog.n = 2"] {
        assert!(
            lines.contains(&expected),
            "expected the line `{expected}`;\n{context}"
        );
    }

    let offcut: f64 = lines
        .iter()
        .find_map(|l| {
            l.strip_prefix("BoxPart.offcut_volume = ")?
                .strip_suffix(" m^3")
        })
        .unwrap_or_else(|| panic!("no `BoxPart.offcut_volume = <f> m^3` line;\n{context}"))
        .parse()
        .unwrap_or_else(|e| panic!("BoxPart.offcut_volume is not a number ({e});\n{context}"));
    assert!(
        offcut.abs() <= 1e-10 * BOX_VOLUME_M3,
        "BoxPart.offcut_volume = {offcut} m^3; a box is its own blank (B17)"
    );
}
