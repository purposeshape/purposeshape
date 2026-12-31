//! Which export-format spellings the GUI export surfaces accept, and what each spelling reaches.

use std::path::Path;

use reify_ir::ExportFormat;

use crate::commands::{export_impl, parse_export_format};

fn assert_written(path: &Path) {
    let written = std::fs::metadata(path)
        .unwrap_or_else(|e| panic!("the export target {} must exist: {e}", path.display()));
    assert!(written.len() > 0, "the exported file must not be empty");
}

#[test]
fn parse_export_format_accepts_every_shared_spelling() {
    for spelling in ExportFormat::all_spellings() {
        assert_eq!(
            parse_export_format(spelling),
            Ok(ExportFormat::from_spelling(spelling).unwrap()),
            "the spelling {spelling:?} must name the format the shared vocabulary gives it"
        );
    }
}

#[test]
fn parse_export_format_refuses_an_unknown_spelling_by_name() {
    let err = parse_export_format("dxf").expect_err("an unknown spelling must be refused");
    assert!(
        err.contains("dxf"),
        "the refusal must name the offending spelling, got: {err}"
    );
}

#[test]
fn export_impl_writes_a_3mf_export() {
    let engine = crate::tests::make_test_engine();
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("bracket.3mf");

    export_impl(&engine, "3mf", path.to_str().unwrap()).expect("export_impl('3mf') must succeed");

    assert_written(&path);
}

#[test]
fn mcp_tool_context_export_writes_a_3mf_export() {
    use reify_mcp::ReifyToolContext;

    let ctx =
        crate::mcp_context::TauriToolContext::builder(crate::tests::make_test_engine()).build();
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("bracket.3mf");

    assert_eq!(
        ReifyToolContext::export(&ctx, "3mf", path.to_str().unwrap()),
        Ok(true)
    );

    assert_written(&path);
}

#[tokio::test]
async fn reify_export_tool_writes_a_3mf_export() {
    const DESIGN_SOURCE: &str = r#"structure def Part {
    param width: Length = 80mm

    let body = box(width, width, width)
}"#;

    // The tool confines its target to the open design's directory, so the
    // engine must be launched from a file in that directory.
    let dir = tempfile::tempdir().unwrap();
    let part = dir.path().join("part.ri");
    std::fs::write(&part, DESIGN_SOURCE).expect("write part.ri");
    let canonical = std::fs::canonicalize(&part).expect("canonical part.ri");
    let engine = crate::tests::make_test_engine();
    crate::engine_lock::with_engine_lock(&engine, |s| s.load_file(&canonical))
        .and_then(std::convert::identity)
        .expect("load_file launch must succeed");
    let s0 = crate::engine_lock::with_engine_lock(&engine, |s| s.build_gui_state())
        .and_then(std::convert::identity)
        .expect("build_gui_state must succeed");
    let last_state = std::sync::Mutex::new(Some(s0));
    let target = canonical.with_extension("3mf");

    crate::debug_protocol::reify_export_on_engine_and_refresh_baseline(
        &engine,
        &last_state,
        "3mf",
        target.to_str().unwrap(),
    )
    .await
    .expect("reify_export('3mf') must succeed");

    assert_written(&target);
}

#[cfg(feature = "gui")]
mod production_kernel {
    //! Only the production kernel tells formats apart: `MockGeometryKernel`
    //! writes the same bytes whichever format reaches it.

    use std::sync::Mutex;

    use reify_constraints::SimpleConstraintChecker;
    use reify_test_support::stl_bytes::{
        binary_stl_aabb, binary_stl_edge_topology, binary_stl_enclosed_volume,
    };

    use crate::commands::export_impl;
    use crate::engine::EngineSession;

    /// The ZIP local-file-header magic that opens every 3MF (OPC) package.
    const ZIP_MAGIC: &[u8] = b"PK\x03\x04";

    const BOX: &str = "structure S { let b = box(10mm, 10mm, 10mm) }";

    fn occt_engine(design: &str) -> Option<Mutex<EngineSession>> {
        if !reify_kernel_occt::OCCT_AVAILABLE {
            eprintln!("Skipping: OCCT not available in this build (stub mode)");
            return None;
        }
        let mut session = EngineSession::with_registered_kernel(Box::new(SimpleConstraintChecker));
        session
            .load_from_source(design, "export_format")
            .expect("load_from_source should succeed with the registered OCCT kernel");
        Some(Mutex::new(session))
    }

    #[test]
    fn production_kernel_writes_3mf_as_a_zip_package() {
        let Some(engine) = occt_engine(BOX) else {
            return;
        };
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("box.3mf");

        export_impl(&engine, "3mf", path.to_str().unwrap())
            .expect("export_impl('3mf') must succeed");

        let data = std::fs::read(&path).expect("the 3MF export must be readable");
        assert!(
            data.starts_with(ZIP_MAGIC),
            "a 3MF export must be a ZIP package, got leading bytes {:?}",
            &data[..data.len().min(8)]
        );
    }

    #[test]
    fn production_kernel_refuses_obj_and_writes_nothing() {
        let Some(engine) = occt_engine(BOX) else {
            return;
        };
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("box.obj");

        let err = export_impl(&engine, "obj", path.to_str().unwrap())
            .expect_err("no production kernel writes OBJ today");

        assert!(
            !err.starts_with("Unknown export format"),
            "'obj' must reach the kernel, not be refused as an unknown spelling, got: {err}"
        );
        assert!(
            err.contains("Obj"),
            "the kernel's refusal must name the format it cannot write, got: {err}"
        );
        assert!(
            !path.exists(),
            "a refused export must not leave a file behind"
        );
    }

    /// Task 6104: the export holds the whole boolean body. It is planar, so
    /// its volume, 50·30·20 − 10·10·20 mm³, is exact up to f32 storage.
    #[test]
    fn production_kernel_writes_a_boolean_body_whole_to_stl() {
        let Some(engine) = occt_engine(
            "structure S { let body = difference(box(50mm, 30mm, 20mm), box(10mm, 10mm, 40mm)) }",
        ) else {
            return;
        };
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("body.stl");

        export_impl(&engine, "stl", path.to_str().unwrap())
            .expect("export_impl('stl') must succeed");

        let stl = std::fs::read(&path).expect("the STL export must be readable");
        let topology = binary_stl_edge_topology(&stl);
        assert!(
            topology.closed_and_consistently_oriented && topology.components == 1,
            "the export must be one closed, consistently oriented body; got {topology:?}"
        );
        let extent = binary_stl_aabb(&stl).extent();
        assert!(
            extent
                .iter()
                .zip([50.0, 30.0, 20.0])
                .all(|(got, want)| (got - want).abs() <= 1e-3),
            "the body must span 50 × 30 × 20 mm; got {extent:?}"
        );
        let volume = binary_stl_enclosed_volume(&stl);
        assert!(
            (volume - 28000.0).abs() <= 28000.0 * 1e-5,
            "the body must enclose 28000 mm³; got {volume} mm³"
        );
    }
}
