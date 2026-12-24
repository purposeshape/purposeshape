//! The MUNCH/1 codec: decoding a jcodemunch `tools/call` result into JSON.
//!
//! ## MUNCH/1 encoding
//!
//! Three jcodemunch tools (`get_changed_symbols`, `get_dead_code_v2`,
//! `get_untested_symbols`) return a custom columnar text encoding instead of
//! JSON inside `content[0].text`. [`munch_decode`] parses this into a
//! `serde_json::Value` object keyed by table name → array of row objects keyed
//! by column name, letting each adapter read fields by name (mirroring
//! `task_metadata_from_wire`'s `.get(field)` style).
//!
//! A tool result whose text is not MUNCH is read as plain JSON, from
//! `structuredContent` or `content[0].text`. [`decode_tool_result`] routes
//! between the two formats by inspecting the `#MUNCH/` prefix. It is this
//! module's one entry point; the transport in the parent module calls it.

use std::collections::HashMap;

use serde_json::Value;

use crate::mcp_session::McpError;

// -----------------------------------------------------------------------
// MUNCH/1 decoder
// -----------------------------------------------------------------------

/// Decode a MUNCH/1 text payload into a `serde_json::Value` object.
///
/// The returned value is a JSON object keyed by table name; each value is a
/// JSON array of row objects keyed by column name. Types are coerced per the
/// `__tables` type list (int/float→Number, T/F→Bool, str→String).
///
/// Returns `Err(McpError::Protocol(...))` if the header is missing, the
/// `__tables` declaration is absent, or a row cannot be parsed.
fn munch_decode(text: &str) -> Result<Value, McpError> {
    // 1. Verify header
    let first_line = text.lines().next().unwrap_or("");
    if !first_line.starts_with("#MUNCH/") {
        return Err(McpError::Protocol(format!(
            "munch_decode: expected #MUNCH/ header, got: {:?}",
            first_line.chars().take(40).collect::<String>()
        )));
    }

    // 2. Split into sections: ref-table lines, meta line, data rows
    let mut refs: HashMap<u32, String> = HashMap::new();
    let mut table_specs: Vec<TableSpec> = Vec::new();
    let mut result_obj: serde_json::Map<String, Value> = serde_json::Map::new();

    for line in text.lines().skip(1) {
        if line.starts_with('@') {
            // Ref table entry: @N=<literal>
            if let Some((n, val)) = parse_ref_entry(line) {
                refs.insert(n, val);
            }
        } else if line.contains("__tables=") {
            // Meta line — parse __tables declaration
            table_specs = parse_tables_decl(line)
                .map_err(|e| McpError::Protocol(format!("munch_decode: __tables parse: {e}")))?;
            // Pre-populate empty arrays for each table
            for spec in &table_specs {
                result_obj.insert(spec.table_name.clone(), Value::Array(Vec::new()));
            }
        } else if line.is_empty() || line.starts_with('#') {
            // Blank or comment lines — skip
            continue;
        } else {
            // Data row: find matching table spec by prefix
            let Some(comma_pos) = line.find(',') else {
                // No comma → no table prefix → silently skip malformed row
                continue;
            };
            let prefix = &line[..comma_pos];
            if let Some(spec) = table_specs.iter().find(|s| s.prefix == prefix) {
                let fields = split_munch_row(&line[comma_pos + 1..]);
                if fields.len() != spec.columns.len() {
                    return Err(McpError::Protocol(format!(
                        "munch_decode: row has {} fields, expected {} for table {}; row={:?}",
                        fields.len(),
                        spec.columns.len(),
                        spec.table_name,
                        line.chars().take(80).collect::<String>()
                    )));
                }
                let mut row_obj = serde_json::Map::new();
                for (i, col) in spec.columns.iter().enumerate() {
                    let raw = &fields[i];
                    let expanded = expand_ref(raw, &refs);
                    let coerced = coerce_value(&expanded, &spec.col_types[i]);
                    row_obj.insert(col.clone(), coerced);
                }
                if let Some(Value::Array(arr)) = result_obj.get_mut(&spec.table_name) {
                    arr.push(Value::Object(row_obj));
                }
            }
            // Rows whose prefix matches no table spec are silently skipped
        }
    }

    // Require at least one table spec — a MUNCH payload with no __tables=
    // line is malformed (the caller cannot know what to do with unlabelled rows).
    if table_specs.is_empty() {
        return Err(McpError::Protocol(
            "munch_decode: no __tables= declaration found in MUNCH payload".to_string(),
        ));
    }

    Ok(Value::Object(result_obj))
}

/// One parsed table spec from the `__tables=` declaration.
#[derive(Debug, Clone)]
struct TableSpec {
    prefix: String,
    table_name: String,
    columns: Vec<String>,
    col_types: Vec<ColType>,
}

#[derive(Debug, Clone, PartialEq)]
enum ColType {
    Str,
    Int,
    Float,
    Bool,
}

/// Parse a single `@N=<literal>` ref-table line. Returns `(N, literal)`.
fn parse_ref_entry(line: &str) -> Option<(u32, String)> {
    let rest = line.strip_prefix('@')?;
    let eq_pos = rest.find('=')?;
    let n: u32 = rest[..eq_pos].parse().ok()?;
    let val = rest[eq_pos + 1..].to_string();
    Some((n, val))
}

/// Extract and parse the `__tables=<spec>` declaration from the meta line.
/// Returns a list of [`TableSpec`] entries.
fn parse_tables_decl(meta_line: &str) -> Result<Vec<TableSpec>, String> {
    // Locate `__tables=` in the meta line
    let idx = meta_line
        .find("__tables=")
        .ok_or("__tables= not found in meta line")?;
    let after = &meta_line[idx + "__tables=".len()..];

    // The value may be `"..."`-wrapped (with `""` escaping inside)
    let raw_value = if let Some(inner) = after.strip_prefix('"') {
        // Extract quoted value: scan for the closing `"` (not `""`)
        let mut chars = inner.char_indices().peekable();
        let mut out = String::new();
        loop {
            match chars.next() {
                None => break,
                Some((_, '"')) => {
                    // Check if next char is also `"` (escaped quote)
                    if chars.peek().map(|(_, c)| *c) == Some('"') {
                        chars.next();
                        out.push('"');
                    } else {
                        break; // End of quoted value
                    }
                }
                Some((_, c)) => out.push(c),
            }
        }
        out
    } else {
        // Unquoted: value runs to end of line (no spaces in unquoted __tables)
        after.split_whitespace().next().unwrap_or(after).to_string()
    };

    // Split into individual table specs on `,` — BUT only at top level
    // (table specs don't contain unescaped commas themselves)
    let specs_str = raw_value;
    let mut specs = Vec::new();
    for spec_str in specs_str.split(',') {
        if spec_str.is_empty() {
            continue;
        }
        let spec = parse_one_table_spec(spec_str)?;
        specs.push(spec);
    }
    Ok(specs)
}

/// Parse a single `<prefix>:<table_name>:<col1>|<col2>|...[:<type1>|<type2>|...]`
/// table spec from the `__tables=` declaration.
///
/// Accepts two grammars:
/// - 4 segments `<prefix>:<table>:<col>|...:<type>|...` — the original
///   shape, captured by every fixture under `tests/fixtures/jcodemunch/`
///   (jcodemunch-mcp 1.108.27).
/// - 3 segments `<prefix>:<table>:<col>|...` — the type list omitted.
///   Measured live against jcodemunch-mcp 1.108.54's `find_references`
///   response on 2026-08-22 (`r:__rows__:file|specifier|match_type`).
///   Every column defaults to `ColType::Str` in this case.
///
/// This is a widening of the original 4-segment-only grammar, not a
/// migration away from it — both shapes must keep decoding.
///
/// `columns.len() == col_types.len()` is an INVARIANT of every `TableSpec`
/// this function returns: it is what keeps the `spec.col_types[i]` /
/// `fields[i]` indexing in [`munch_decode`] in bounds. The 3-segment path
/// therefore materialises a full `col_types` vector (`ColType` derives
/// `Clone`) rather than leaving the field optional.
fn parse_one_table_spec(spec: &str) -> Result<TableSpec, String> {
    // Format: `<prefix>:<table_name>:<col1>|<col2>|...[:<type1>|<type2>|...]`
    let parts: Vec<&str> = spec.splitn(4, ':').collect();
    if parts.len() != 3 && parts.len() != 4 {
        return Err(format!(
            "table spec has {} colon-segments (expected 3 or 4): {:?}",
            parts.len(),
            spec
        ));
    }
    let prefix = parts[0].to_string();
    let table_name = parts[1].to_string();
    let columns: Vec<String> = parts[2].split('|').map(|s| s.to_string()).collect();
    let col_types = if let Some(types_part) = parts.get(3) {
        let type_strs: Vec<&str> = types_part.split('|').collect();
        if columns.len() != type_strs.len() {
            return Err(format!(
                "table {} has {} columns but {} types",
                table_name,
                columns.len(),
                type_strs.len()
            ));
        }
        type_strs
            .iter()
            .map(|t| match *t {
                "int" => ColType::Int,
                "float" => ColType::Float,
                "bool" => ColType::Bool,
                _ => ColType::Str,
            })
            .collect()
    } else {
        // 3-segment spec: type list omitted, every column is ColType::Str.
        vec![ColType::Str; columns.len()]
    };
    Ok(TableSpec {
        prefix,
        table_name,
        columns,
        col_types,
    })
}

/// Split a MUNCH data row (everything after the leading `prefix,`) into
/// fields, respecting `"..."`-quoted values (commas inside quotes are
/// literal). Quote escaping inside: `""` → `"`.
fn split_munch_row(row: &str) -> Vec<String> {
    let mut fields = Vec::new();
    let mut current = String::new();
    let mut chars = row.chars().peekable();

    while let Some(c) = chars.next() {
        match c {
            '"' => {
                // Quoted field — consume until closing `"`
                loop {
                    match chars.next() {
                        None => break,
                        Some('"') => {
                            if chars.peek() == Some(&'"') {
                                chars.next();
                                current.push('"');
                            } else {
                                break;
                            }
                        }
                        Some(inner) => current.push(inner),
                    }
                }
            }
            ',' => {
                fields.push(current.clone());
                current.clear();
            }
            other => current.push(other),
        }
    }
    fields.push(current);
    fields
}

/// Expand `@N` references in an unquoted field value.
///
/// Handles:
/// - Standalone `@N` (entire field is the ref): returns the interned string.
/// - `@N<suffix>` (ref value prepended to a literal suffix): e.g. `@3foo`
///   where `@3=crates/` → `crates/foo`. N is the maximal leading digit run.
fn expand_ref(field: &str, refs: &HashMap<u32, String>) -> String {
    if !field.starts_with('@') {
        return field.to_string();
    }
    // Find the maximal digit run after `@`
    let digits_end = field[1..]
        .char_indices()
        .take_while(|(_, c)| c.is_ascii_digit())
        .last()
        .map(|(i, _)| i + 1)
        .unwrap_or(0);

    if digits_end == 0 {
        return field.to_string(); // Bare `@` with no digits — leave as-is
    }

    let n: u32 = match field[1..1 + digits_end].parse() {
        Ok(n) => n,
        Err(_) => return field.to_string(),
    };

    let expanded_prefix = match refs.get(&n) {
        Some(v) => v.as_str(),
        None => return field.to_string(), // Unknown ref — leave as-is
    };

    let suffix = &field[1 + digits_end..];
    format!("{}{}", expanded_prefix, suffix)
}

/// Coerce a string value to the specified column type.
fn coerce_value(s: &str, col_type: &ColType) -> Value {
    match col_type {
        ColType::Str => Value::String(s.to_string()),
        ColType::Int => s
            .parse::<i64>()
            .map(|n| Value::Number(n.into()))
            .unwrap_or(Value::String(s.to_string())),
        ColType::Float => s
            .parse::<f64>()
            .ok()
            .and_then(serde_json::Number::from_f64)
            .map(Value::Number)
            .unwrap_or(Value::String(s.to_string())),
        ColType::Bool => match s {
            "T" => Value::Bool(true),
            "F" => Value::Bool(false),
            _ => Value::String(s.to_string()),
        },
    }
}

// -----------------------------------------------------------------------
// decode_tool_result: MUNCH vs. JSON routing
// -----------------------------------------------------------------------

/// Decode a JSON-RPC `result` value into the inner payload.
///
/// MUNCH payloads in `content[0].text` are always decoded via [`munch_decode`],
/// even when `structuredContent` is also present — `structuredContent` (if any)
/// would not carry the table shape the adapters expect for MUNCH tools.
///
/// For non-MUNCH tools (plain JSON text or no text content), `structuredContent`
/// is preferred when present; otherwise `content[0].text` is parsed as JSON.
///
/// This resolves the non-uniform wire shape described in the fixtures README:
/// some tools return MUNCH, others return plain JSON.
pub(super) fn decode_tool_result(result: &Value) -> Result<Value, McpError> {
    // Check content[0].text first — MUNCH must always route through munch_decode.
    if let Some(content) = result.get("content").and_then(|c| c.as_array()) {
        for entry in content {
            if entry.get("type").and_then(|t| t.as_str()) == Some("text")
                && let Some(text) = entry.get("text").and_then(|t| t.as_str())
            {
                if text.starts_with("#MUNCH/") {
                    return munch_decode(text);
                }
                // Non-MUNCH text found — fall through to structuredContent check.
                break;
            }
        }
    }

    // For non-MUNCH tools prefer structuredContent when present.
    if let Some(sc) = result.get("structuredContent")
        && !sc.is_null()
    {
        return Ok(sc.clone());
    }

    // Fall back to content[0].text as plain JSON.
    if let Some(content) = result.get("content").and_then(|c| c.as_array()) {
        for entry in content {
            if entry.get("type").and_then(|t| t.as_str()) == Some("text")
                && let Some(text) = entry.get("text").and_then(|t| t.as_str())
            {
                return serde_json::from_str(text).map_err(|e| {
                    McpError::Protocol(format!(
                        "decode_tool_result: content text not JSON: {e}; text={:?}",
                        text.chars().take(80).collect::<String>()
                    ))
                });
            }
        }
    }

    // Fall through: return result as-is
    Ok(result.clone())
}

#[cfg(test)]
mod tests {
    use super::*;

    // ------------------------------------------------------------------
    // step-1 / step-2: munch_decode mechanics
    // ------------------------------------------------------------------
    #[allow(clippy::approx_constant)] // 3.14 is a fixture value, not an approximation of π
    #[test]
    fn munch_decode_mechanics_on_inline_string() {
        // Controlled MUNCH/1 payload: @N ref table, one table spec,
        // 2 data rows exercising:
        //   - standalone @N reference
        //   - @N<suffix> prefix expansion
        //   - "..."-quoted field with commas (stays one literal)
        //   - int and float coercion
        let munch = concat!(
            "#MUNCH/1 tool=test_tool enc=gen1\n",
            "\n",
            "@1=prefix/\n",
            "@2=hello\n",
            "\n",
            "meta=val __stypes=x:int __tables=t:things:name|count|score|tag:str|int|float|str\n",
            "\n",
            // Row 1: standalone @2 ref, count=42 (int), score=3.14 (float), tag="a,b,c" (quoted with commas)
            "t,@2,42,3.14,\"a,b,c\"\n",
            // Row 2: @1suffix expansion (prefix/ + world), count=0, score=0.0, plain tag
            "t,@1world,0,0.0,plain\n",
        );

        let v = munch_decode(munch).expect("munch_decode should succeed");

        let things = v.get("things").and_then(|t| t.as_array()).expect("things table");
        assert_eq!(things.len(), 2);

        let row0 = &things[0];
        assert_eq!(row0.get("name").and_then(|n| n.as_str()), Some("hello"));
        assert_eq!(row0.get("count").and_then(|n| n.as_i64()), Some(42));
        assert!(
            (row0.get("score").and_then(|n| n.as_f64()).unwrap() - 3.14).abs() < 1e-9
        );
        assert_eq!(row0.get("tag").and_then(|t| t.as_str()), Some("a,b,c"));

        let row1 = &things[1];
        assert_eq!(row1.get("name").and_then(|n| n.as_str()), Some("prefix/world"));
        assert_eq!(row1.get("count").and_then(|n| n.as_i64()), Some(0));
        assert_eq!(row1.get("tag").and_then(|t| t.as_str()), Some("plain"));
    }

    // ------------------------------------------------------------------
    // step-1 / step-2: 3-segment __tables spec (jcodemunch-mcp 1.108.54)
    // ------------------------------------------------------------------

    /// The real-wire `__tables` spec measured against jcodemunch-mcp
    /// 1.108.54 on 2026-08-22 for `find_references`:
    /// `r:__rows__:file|specifier|match_type` — 3 colon-segments, the type
    /// list omitted. Every fixture under `tests/fixtures/jcodemunch/` was
    /// captured against 1.108.27 and uses the 4-segment form, so both
    /// grammars must be accepted (widening, not migration). Omitted types
    /// mean every column decodes as `ColType::Str`.
    #[test]
    fn munch_decode_accepts_a_three_segment_table_spec_as_all_str() {
        let munch = concat!(
            "#MUNCH/1 tool=find_references enc=gen1\n",
            "\n",
            "@1=crates/reify-audit/\n",
            "\n",
            "x=1 __stypes= __tables=r:__rows__:file|specifier|match_type\n",
            "r,@1src/jcodemunch_client.rs,crate,named\n",
            "r,@1tests/p1.rs,reify_audit,named\n",
        );

        let v = munch_decode(munch).expect("3-segment __tables spec should decode");

        let rows = v
            .get("__rows__")
            .and_then(|t| t.as_array())
            .expect("__rows__ table");
        assert_eq!(rows.len(), 2);

        for row in rows {
            for key in ["file", "specifier", "match_type"] {
                assert!(
                    matches!(row.get(key), Some(Value::String(_))),
                    "field {key:?} should decode as a String (type list \
                     omitted => every column is ColType::Str); row={row:?}"
                );
            }
        }

        assert_eq!(
            rows[0].get("file").and_then(|f| f.as_str()),
            Some("crates/reify-audit/src/jcodemunch_client.rs"),
            "the @1 ref must expand on the file column"
        );
        assert_eq!(rows[0].get("specifier").and_then(|f| f.as_str()), Some("crate"));
        assert_eq!(rows[0].get("match_type").and_then(|f| f.as_str()), Some("named"));

        assert_eq!(
            rows[1].get("file").and_then(|f| f.as_str()),
            Some("crates/reify-audit/tests/p1.rs")
        );
        assert_eq!(
            rows[1].get("specifier").and_then(|f| f.as_str()),
            Some("reify_audit")
        );
        assert_eq!(rows[1].get("match_type").and_then(|f| f.as_str()), Some("named"));
    }

    /// Pins that the step-2 relaxation stays bounded: a 2-segment spec
    /// (prefix + table name, no columns at all) is still rejected. Passes
    /// today; exists so step-2 cannot over-widen the grammar past 3-or-4.
    #[test]
    fn munch_decode_still_rejects_a_two_segment_table_spec() {
        let munch = concat!(
            "#MUNCH/1 tool=find_references enc=gen1\n",
            "\n",
            "x=1 __stypes= __tables=r:__rows__\n",
        );
        match munch_decode(munch) {
            Err(McpError::Protocol(msg)) => {
                assert!(
                    msg.contains("colon-segments"),
                    "error should mention colon-segments: {msg}"
                );
            }
            Ok(_) => panic!("expected Protocol error for 2-segment table spec, got Ok"),
            Err(other) => panic!("expected Protocol error, got {other}"),
        }
    }

    // ------------------------------------------------------------------
    // step-3 / step-4: decode_tool_result routing
    // ------------------------------------------------------------------

    #[test]
    fn decode_tool_result_routes_munch_payload() {
        let munch_text = concat!(
            "#MUNCH/1 tool=t enc=gen1\n",
            "\n",
            "x=1 __stypes=x:int __tables=t:rows:val:str\n",
            "t,hello\n",
        );
        let result = serde_json::json!({
            "content": [{"type": "text", "text": munch_text}]
        });
        let decoded = decode_tool_result(&result).expect("should succeed");
        assert!(decoded.get("rows").is_some());
    }

    #[test]
    fn decode_tool_result_routes_plain_json() {
        let result = serde_json::json!({
            "content": [{"type": "text", "text": "{\"violations\":[]}"}]
        });
        let decoded = decode_tool_result(&result).expect("should succeed");
        assert!(decoded.get("violations").is_some());
    }

    #[test]
    fn decode_tool_result_munch_garbage_returns_error() {
        // A #MUNCH/1 payload with no __tables= declaration is malformed.
        let result = serde_json::json!({
            "content": [{"type": "text", "text": "#MUNCH/1 tool=t enc=gen1\n\nbad line with no __tables\ndata,row\n"}]
        });
        match decode_tool_result(&result) {
            Err(McpError::Protocol(_)) => {} // expected
            Ok(_) => panic!("expected Protocol error for garbage MUNCH, got Ok"),
            Err(other) => panic!("expected Protocol error, got {other}"),
        }
    }

    // ------------------------------------------------------------------
    // munch_decode: row field-count mismatch returns Protocol error
    // ------------------------------------------------------------------

    #[test]
    fn munch_decode_row_field_count_mismatch_returns_error() {
        // Table expects 3 columns (a|b|c) but the data row only supplies 2.
        let munch = concat!(
            "#MUNCH/1 tool=t enc=gen1\n",
            "\n",
            "x=1 __stypes= __tables=t:rows:a|b|c:str|str|str\n",
            "t,one,two\n", // only 2 fields, expected 3
        );
        match munch_decode(munch) {
            Err(McpError::Protocol(msg)) => {
                assert!(
                    msg.contains("row has") && msg.contains("fields"),
                    "error should mention field count: {msg}"
                );
            }
            Ok(_) => panic!("expected Protocol error for field-count mismatch, got Ok"),
            Err(other) => panic!("expected Protocol error, got {other}"),
        }
    }

    // ------------------------------------------------------------------
    // expand_ref: unknown @N and bare '@' fallbacks
    // ------------------------------------------------------------------

    #[test]
    fn expand_ref_unknown_n_leaves_as_is() {
        let refs: HashMap<u32, String> = HashMap::new();
        // @99 is not in the ref table
        assert_eq!(expand_ref("@99suffix", &refs), "@99suffix");
    }

    #[test]
    fn expand_ref_bare_at_no_digits_leaves_as_is() {
        let refs: HashMap<u32, String> = HashMap::new();
        // '@' with no following digits should be returned verbatim
        assert_eq!(expand_ref("@", &refs), "@");
        assert_eq!(expand_ref("@abc", &refs), "@abc");
    }

    // ------------------------------------------------------------------
    // decode_tool_result: MUNCH takes priority over structuredContent
    // ------------------------------------------------------------------

    #[test]
    fn decode_tool_result_munch_beats_structured_content() {
        // When both structuredContent and a MUNCH text body are present,
        // the MUNCH body should win (structuredContent lacks the table shape).
        let munch_text = concat!(
            "#MUNCH/1 tool=t enc=gen1\n",
            "\n",
            "x=1 __stypes= __tables=t:rows:val:str\n",
            "t,hello\n",
        );
        let result = serde_json::json!({
            "structuredContent": {"wrong": "shape"},
            "content": [{"type": "text", "text": munch_text}]
        });
        let decoded = decode_tool_result(&result).expect("should succeed");
        // Must have 'rows' (from MUNCH), not 'wrong' (from structuredContent)
        assert!(decoded.get("rows").is_some(), "MUNCH table 'rows' should be present");
        assert!(decoded.get("wrong").is_none(), "structuredContent 'wrong' key must not appear");
    }
}
