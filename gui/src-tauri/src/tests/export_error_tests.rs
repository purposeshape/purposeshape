//! How the GUI `export` command's rejection reaches the frontend: typed as
//! [`ExportError`], with the engine's message kept verbatim.

use std::path::Path;
use std::sync::Mutex;

use crate::commands::export_for_frontend;
use crate::engine::EngineSession;
use crate::export_error::ExportError;

/// The task's probe.ri: its final body (`clearance`) is aux, so the export set
/// is empty even though the earlier `body` is visible.
const PROBE_SOURCE: &str = r#"module probe

import std.io

structure def Sample {
    let body = box(10mm, 20mm, 5mm)
    aux let clearance = box(12mm, 22mm, 7mm)

    sub view = DisplayOutput(subject: body)
    sub mesh = STLOutput(subject: body, path: "body.stl", resolution: 0.1mm)
}
"#;

/// PROBE_SOURCE with the product body declared last, after the aux body.
const PRODUCT_LAST_SOURCE: &str = r#"module probe

import std.io

structure def Sample {
    aux let clearance = box(12mm, 22mm, 7mm)
    let body = box(10mm, 20mm, 5mm)

    sub view = DisplayOutput(subject: body)
    sub mesh = STLOutput(subject: body, path: "body.stl", resolution: 0.1mm)
}
"#;

fn session(src: &str) -> Mutex<EngineSession> {
    Mutex::new(crate::tests::test_session_from_source(src, "probe"))
}

fn target(dir: &Path, format: &str) -> String {
    dir.join(format!("export.{format}"))
        .to_str()
        .expect("tempdir paths are UTF-8")
        .to_string()
}

#[test]
fn export_error_serialises_as_kind_and_message() {
    let message = "Build error: all realized bodies are aux; no product geometry to export";
    assert_eq!(
        serde_json::to_value(ExportError::NoProductBody {
            message: message.into()
        })
        .unwrap(),
        serde_json::json!({ "kind": "no_product_body", "message": message })
    );
    assert_eq!(
        serde_json::to_value(ExportError::Failed {
            message: "Error writing /out/x.stl: Permission denied".into()
        })
        .unwrap(),
        serde_json::json!({
            "kind": "failed",
            "message": "Error writing /out/x.stl: Permission denied"
        })
    );
}

#[test]
fn a_design_whose_final_body_is_aux_is_refused_as_no_product_body() {
    let engine = session(PROBE_SOURCE);
    let dir = tempfile::tempdir().unwrap();

    for format in ["step", "stl"] {
        let path = target(dir.path(), format);
        match export_for_frontend(&engine, format, &path) {
            Err(ExportError::NoProductBody { message }) => assert!(
                message.contains("all realized bodies are aux"),
                "{format}: the engine's message must be kept verbatim, got: {message}"
            ),
            other => panic!("{format}: expected a NoProductBody refusal, got {other:?}"),
        }
        assert!(
            !Path::new(&path).exists(),
            "{format}: a refused export must write no file at {path}"
        );
    }
}

#[test]
fn the_same_design_exports_once_its_product_is_declared_last() {
    let engine = session(PRODUCT_LAST_SOURCE);
    let dir = tempfile::tempdir().unwrap();

    for format in ["step", "stl"] {
        let path = target(dir.path(), format);
        assert_eq!(
            export_for_frontend(&engine, format, &path),
            Ok(()),
            "{format}: the product declared last must export"
        );
        let written = std::fs::metadata(&path)
            .unwrap_or_else(|e| panic!("{format}: the export target {path} must exist: {e}"));
        assert!(
            written.len() > 0,
            "{format}: the exported file must not be empty"
        );
    }
}

#[test]
fn an_unknown_format_is_refused_as_failed_naming_it() {
    let engine = session(PRODUCT_LAST_SOURCE);
    let dir = tempfile::tempdir().unwrap();
    let path = target(dir.path(), "dxf");

    match export_for_frontend(&engine, "dxf", &path) {
        Err(ExportError::Failed { message }) => assert!(
            message.contains("dxf"),
            "the refusal must name the offending format, got: {message}"
        ),
        other => panic!("expected a Failed refusal, got {other:?}"),
    }
}
