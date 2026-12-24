//! Task 12441: the read-only `cell_declaration` debug tool, through its public
//! seams (ToolDef, params extractor, engine-routed read).
//!
//! A child of `debug_protocol_tests`, so `use super::*` reaches the shared
//! temp-file fixtures (`write_and_canonicalize`, `launch_via_load_file`).

use super::*;

/// One param with a literal default, one let, one geometry-valued let.
fn cell_declaration_source() -> &'static str {
    r#"// task 12441 cell_declaration fixture
structure def Part {
    param width: Length = 80mm
    let half = width / 2
    let body = box(width, width, half)
}"#
}

/// An engine LAUNCHED ON an on-disk `part.ri` (so the real
/// `reify_set_parameter` seam can write it back), plus its canonical path.
fn cell_declaration_engine(dir: &std::path::Path) -> (Arc<Mutex<EngineSession>>, String) {
    let canonical = write_and_canonicalize(dir, "part.ri", cell_declaration_source());
    let engine = crate::tests::make_test_engine();
    launch_via_load_file(&engine, &canonical);
    (engine, canonical)
}

/// One param with a literal default, one whose default is a formula, and one
/// whose literal is in a module-declared unit the write-back cannot re-emit.
fn cell_declaration_refusal_source() -> &'static str {
    r#"// task 12441 cell_declaration refusal fixture
unit mil : Length = 0.0000254
structure def Part {
    param base: Length = 10mm
    param w: Length = base * 2
    param thickness: Length = 200mil
    let body = box(base, w, thickness)
}"#
}

/// [`cell_declaration_engine`] over [`cell_declaration_refusal_source`].
fn cell_declaration_refusal_engine(dir: &std::path::Path) -> (Arc<Mutex<EngineSession>>, String) {
    let canonical = write_and_canonicalize(dir, "part.ri", cell_declaration_refusal_source());
    let engine = crate::tests::make_test_engine();
    launch_via_load_file(&engine, &canonical);
    (engine, canonical)
}

async fn read(engine: &Arc<Mutex<EngineSession>>, cell_id: &str) -> Result<Value, String> {
    cell_declaration_on_engine(engine, cell_id.into()).await
}

#[test]
fn cell_declaration_is_advertised_with_a_required_cell_id() {
    let defs = tool_defs();
    let def = defs
        .iter()
        .find(|d| d.name == "cell_declaration")
        .expect("cell_declaration must be advertised in tool_defs()");
    assert_eq!(def.input_schema["type"], json!("object"));
    assert_eq!(
        def.input_schema["properties"]["cell_id"]["type"],
        json!("string")
    );
    assert_eq!(def.input_schema["required"], json!(["cell_id"]));
}

#[test]
fn cell_declaration_params_read_the_advertised_cell_id() {
    assert_eq!(
        cell_declaration_params(&json!({"cell_id": "Part.width"})),
        Ok("Part.width".to_string())
    );
    assert_eq!(
        cell_declaration_params(&json!({})),
        Err("cell_id is required".to_string())
    );

    // Schema and extractor cannot drift: a params object built from the
    // ToolDef's own `required` list is accepted.
    let defs = tool_defs();
    let def = defs
        .iter()
        .find(|d| d.name == "cell_declaration")
        .expect("cell_declaration must be advertised in tool_defs()");
    let minimal: serde_json::Map<String, Value> = def.input_schema["required"]
        .as_array()
        .expect("cell_declaration declares a required list")
        .iter()
        .filter_map(Value::as_str)
        .map(|k| (k.to_string(), json!("sample")))
        .collect();
    cell_declaration_params(&Value::Object(minimal))
        .expect("a params object built from the advertised required list must be accepted");
}

#[tokio::test]
async fn a_param_reads_its_kind_and_default_literal() {
    let dir = tempfile::tempdir().unwrap();
    let (engine, _canonical) = cell_declaration_engine(dir.path());

    assert_eq!(
        read(&engine, "Part.width").await,
        Ok(json!({"cell_id": "Part.width", "kind": "Param", "default_literal": "80mm"}))
    );
}

#[tokio::test]
async fn a_let_reads_its_kind_and_a_null_literal() {
    let dir = tempfile::tempdir().unwrap();
    let (engine, _canonical) = cell_declaration_engine(dir.path());

    assert_eq!(
        read(&engine, "Part.half").await,
        Ok(json!({"cell_id": "Part.half", "kind": "Let", "default_literal": null}))
    );
}

#[tokio::test]
async fn an_unknown_cell_reads_null_kind_and_literal() {
    let dir = tempfile::tempdir().unwrap();
    let (engine, _canonical) = cell_declaration_engine(dir.path());

    assert_eq!(
        read(&engine, "Part.nosuch").await,
        Ok(json!({"cell_id": "Part.nosuch", "kind": null, "default_literal": null}))
    );
}

#[tokio::test]
async fn a_malformed_id_or_an_unloaded_session_is_an_error() {
    let dir = tempfile::tempdir().unwrap();
    let (engine, _canonical) = cell_declaration_engine(dir.path());
    let err = read(&engine, "width")
        .await
        .expect_err("a cell id with no '.' names no cell");
    assert!(err.contains("Invalid cell ID"), "got: {err}");

    // A session that has never compiled anything has no cells to describe.
    let unloaded = Arc::new(Mutex::new(EngineSession::new(
        reify_eval::SolverPosture::SolverFree,
        Box::new(reify_constraints::SimpleConstraintChecker),
        Some(Box::new(reify_test_support::MockGeometryKernel::new())),
    )));
    let err = read(&unloaded, "Part.width")
        .await
        .expect_err("a session with nothing loaded must refuse");
    assert!(err.contains("No module loaded"), "got: {err}");
}

#[tokio::test]
async fn the_read_follows_the_write() {
    let dir = tempfile::tempdir().unwrap();
    let (engine, canonical) = cell_declaration_engine(dir.path());
    let last_state: std::sync::Mutex<Option<crate::types::GuiState>> = std::sync::Mutex::new(None);

    reify_set_parameter_on_engine_and_refresh_baseline(&engine, &last_state, "Part.width", "0.12m")
        .await
        .expect("reify_set_parameter must write Part.width");

    // The unit-preserving literal the splice wrote, read from the engine buffer.
    assert_eq!(
        read(&engine, "Part.width").await,
        Ok(json!({"cell_id": "Part.width", "kind": "Param", "default_literal": "120mm"}))
    );
    let disk = std::fs::read_to_string(&canonical).expect("part.ri must be readable");
    assert!(
        disk.contains("= 120mm"),
        "disk must hold the spliced literal:\n{disk}"
    );
}

/// Reproduces defect `review:12441:2677c705f530`: a default reify_set_parameter
/// refuses to rewrite reads a null literal, so the read never reports a span
/// the write would not splice.
#[tokio::test]
async fn a_default_the_write_refuses_reads_a_null_literal() {
    let dir = tempfile::tempdir().unwrap();
    let (engine, canonical) = cell_declaration_refusal_engine(dir.path());

    assert_eq!(
        read(&engine, "Part.w").await,
        Ok(json!({"cell_id": "Part.w", "kind": "Param", "default_literal": null}))
    );
    assert_eq!(
        read(&engine, "Part.thickness").await,
        Ok(json!({"cell_id": "Part.thickness", "kind": "Param", "default_literal": null}))
    );
    // Control: an admitted literal still reads its text.
    assert_eq!(
        read(&engine, "Part.base").await,
        Ok(json!({"cell_id": "Part.base", "kind": "Param", "default_literal": "10mm"}))
    );

    // Read and write agree: the write refuses both, and the disk is untouched.
    let before = std::fs::read_to_string(&canonical).expect("part.ri must be readable");
    let last_state: std::sync::Mutex<Option<crate::types::GuiState>> = std::sync::Mutex::new(None);
    for cell_id in ["Part.w", "Part.thickness"] {
        reify_set_parameter_on_engine_and_refresh_baseline(&engine, &last_state, cell_id, "30mm")
            .await
            .expect_err(&format!("reify_set_parameter must refuse {cell_id}"));
    }
    let after = std::fs::read_to_string(&canonical).expect("part.ri must be readable");
    assert_eq!(
        after, before,
        "a refused write must leave the disk byte-identical"
    );
}

/// A compiled session whose entry source is missing (a broken invariant:
/// `commit_state` installs the compiled module, the source map and the parse
/// together) refuses the read, as the write-back refuses the write. It never
/// folds into a null `default_literal`, which would claim "no rewritable
/// default" about a default it never looked at.
#[tokio::test]
async fn a_compiled_session_without_its_entry_source_is_an_error() {
    let dir = tempfile::tempdir().unwrap();
    let (engine, _canonical) = cell_declaration_engine(dir.path());
    engine.lock().unwrap().break_source_map_for_test();

    let err = read(&engine, "Part.width")
        .await
        .expect_err("a session with no entry source must refuse, not read null");
    assert!(err.contains("no parsed entry source"), "got: {err}");

    // The write refuses it too.
    let last_state: std::sync::Mutex<Option<crate::types::GuiState>> = std::sync::Mutex::new(None);
    reify_set_parameter_on_engine_and_refresh_baseline(&engine, &last_state, "Part.width", "30mm")
        .await
        .expect_err("the write-back must refuse a session with no entry source");
}
