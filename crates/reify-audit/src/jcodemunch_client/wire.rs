//! Wire → struct adapters: reading the rows of a decoded jcodemunch result
//! into the [`crate::JCodemunchOps`] record types, and reporting the rows an
//! adapter had to drop.
//!
//! Every adapter is a `filter_map` over a decoded table, so a mandatory
//! column the wire stops carrying costs records rather than failing loudly;
//! [`dropped_rows_diagnostic`] is what keeps that loss from being silent.
//! The input is what the codec (`codec::decode_tool_result`) produced; the
//! transport in the parent module chains the two.

use serde_json::Value;

use crate::{ChangedSymbol, DeadSymbol, SymbolReference, UntestedSymbol};

// -----------------------------------------------------------------------
// Wire → struct adapters
// -----------------------------------------------------------------------

/// Read a `u64` field from a MUNCH row. Accepts a JSON number, an integral
/// non-negative float, and the string spelling of either; `None` when the
/// field is absent or is not a whole non-negative number.
///
/// The tolerance keeps a grammar drift costing a FIELD rather than a whole
/// record. A type-less `__tables` spec (see `codec::parse_one_table_spec`)
/// decodes every column as `ColType::Str`, and `coerce_value` gives a
/// `float`-typed column an f64-backed number that `serde_json`'s `as_u64()`
/// rejects however integral — so a strict read evaluates `None` inside a
/// `filter_map` adapter and the corpus silently empties.
///
/// The widening stays BOUNDED (see [`u64_from_integral_f64`]): nothing is
/// rounded or saturated into a plausible-looking line number. Callers
/// collapse `None` to the `0` "not reported" sentinel that
/// `enrich::stale_decl_line_diagnostic` reports as a grammar drift, so misreading
/// a PRESENT column as absent misdirects the operator as well as losing the
/// value.
fn row_u64(row: &Value, key: &str) -> Option<u64> {
    let v = row.get(key)?;
    if let Some(n) = v.as_u64() {
        return Some(n);
    }
    if let Some(f) = v.as_f64() {
        // A JSON number that is not a `u64`: integral and in range, or nothing.
        return u64_from_integral_f64(f);
    }
    let s = v.as_str()?.trim();
    s.parse::<u64>()
        .ok()
        .or_else(|| s.parse::<f64>().ok().and_then(u64_from_integral_f64))
}

/// `Some(f as u64)` when `f` is a non-negative whole number representable as
/// a `u64`, `None` otherwise. Shared by [`row_u64`]'s JSON-number and
/// string-parse paths so the same test governs both spellings.
///
/// The upper bound is STRICT: `u64::MAX as f64` rounds UP to 2^64, which is
/// NOT a `u64`, so a `<=` bound would admit it and `f as u64` would saturate
/// back to `u64::MAX` — inventing exactly the plausible-looking line number
/// [`row_u64`]'s bounded widening refuses to invent. Nothing representable
/// is lost: the largest `f64` below 2^64 is 2^64 - 2048, well inside `u64`.
fn u64_from_integral_f64(f: f64) -> Option<u64> {
    (f.is_finite() && f.fract() == 0.0 && f >= 0.0 && f < u64::MAX as f64).then_some(f as u64)
}

/// Read an `f64` field from a MUNCH row — the float counterpart of
/// [`row_u64`], tolerating the same spellings for the same reason.
/// `confidence` is typed `float` in both captured fixtures, so a type-less
/// spec delivers it as a `Value::String`.
///
/// The pair covers every numeric column the adapters treat as MANDATORY.
fn row_f64(row: &Value, key: &str) -> Option<f64> {
    let v = row.get(key)?;
    v.as_f64().or_else(|| v.as_str()?.trim().parse().ok())
}

/// Parse signals from a Python-list string like `"['a', 'b', 'c']"`.
///
/// Strips surrounding `[`/`]`, splits on `,`, trims whitespace and surrounding
/// `'` or `"` quotes from each element.
fn parse_signals_list(s: &str) -> Vec<String> {
    let trimmed = s.trim();
    let inner = trimmed
        .strip_prefix('[')
        .and_then(|s| s.strip_suffix(']'))
        .unwrap_or(trimmed);
    if inner.trim().is_empty() {
        return Vec::new();
    }
    inner
        .split(',')
        .map(|part| {
            let p = part.trim();
            // Strip surrounding single or double quotes
            let p = if (p.starts_with('\'') && p.ends_with('\''))
                || (p.starts_with('"') && p.ends_with('"'))
            {
                &p[1..p.len() - 1]
            } else {
                p
            };
            p.to_string()
        })
        .filter(|s| !s.is_empty())
        .collect()
}

// -----------------------------------------------------------------------
// dropped_rows_diagnostic helper
// -----------------------------------------------------------------------

/// Compare a decoded table's row count against the records an adapter
/// actually produced and summarise any SHORTFALL into ONE line, for the
/// caller to `eprintln!`.
///
/// Every wire adapter here is a `filter_map`, so a MANDATORY column a future
/// release renames or drops does not fail loudly — it evaluates `None` per
/// row and the corpus quietly becomes an empty `Vec`, which is worse than an
/// error: `get_dead_code_v2` without `confidence`, or `find_references`
/// without `file`, reads byte-for-byte as "this repo is clean" / "this
/// symbol has zero references", and P1/PDEAD/PUNTESTED report accordingly.
/// Dropping such rows stays correct; dropping them SILENTLY does not.
///
/// `None` — deliberately, these are NOT drops — when `table` is absent from
/// `decoded` or is not an array (there were never any rows), when the table
/// is EMPTY (a genuine zero answer, which the P1 producer-orphan case
/// depends on being left alone), or when `kept >= rows.len()`.
///
/// Names the first row's actual column names, so a RENAME is legible
/// without a second round-trip to the server; summarises to ONE line,
/// because a per-row print is a stderr storm.
#[must_use = "a dropped wire row must be surfaced, not discarded"]
pub(super) fn dropped_rows_diagnostic(
    tool: &str,
    decoded: &Value,
    table: &str,
    kept: usize,
) -> Option<String> {
    let rows = decoded.get(table)?.as_array()?;
    let dropped = rows.len().checked_sub(kept)?;
    if dropped == 0 {
        return None;
    }
    let columns: Vec<&str> = rows
        .first()
        .and_then(Value::as_object)
        .map(|o| o.keys().map(String::as_str).collect())
        .unwrap_or_default();
    Some(format!(
        "reify-audit: jcodemunch {tool}: dropped {dropped} of {} `{table}` row(s) — \
         a mandatory column is missing or unreadable, so findings over those rows \
         are silently absent; first row's columns: [{}]",
        rows.len(),
        columns.join(", ")
    ))
}

/// Adapter: MUNCH-decoded value → `Vec<DeadSymbol>`.
///
/// Reads the `dead_symbols` table; maps `id/name/kind/file/line/confidence`
/// by column name; parses `signals` via [`parse_signals_list`].
///
/// `line` is OPTIONAL and defaults to the `0` "not reported" sentinel, as in
/// [`changed_symbols_from_wire`] and [`references_from_rows`]: a release
/// that stops emitting a column must cost this adapter a FIELD, never the
/// whole result set — a mandatory read would drop every PDEAD row inside the
/// `filter_map` and the audit would report a clean corpus.
/// `id`/`name`/`kind`/`file` stay mandatory (they are what make a symbol
/// identifiable at all), and so does `confidence` (it is what
/// `min_confidence` filters on, so a default would silently change which
/// rows survive).
pub(super) fn dead_symbols_from_wire(decoded: &Value) -> Vec<DeadSymbol> {
    let rows = match decoded
        .get("dead_symbols")
        .and_then(|v| v.as_array())
    {
        Some(a) => a,
        None => return Vec::new(),
    };
    rows.iter()
        .filter_map(|row| {
            let id = row.get("id")?.as_str()?.to_string();
            let name = row.get("name")?.as_str()?.to_string();
            let kind = row.get("kind")?.as_str()?.to_string();
            let file = row.get("file")?.as_str()?.to_string();
            let line = row_u64(row, "line").unwrap_or(0) as usize;
            let confidence = row_f64(row, "confidence")?;
            let signals_raw = row
                .get("signals")
                .and_then(|s| s.as_str())
                .unwrap_or("[]");
            let signals = parse_signals_list(signals_raw);
            Some(DeadSymbol {
                id,
                name,
                kind,
                file,
                line,
                confidence,
                signals,
            })
        })
        .collect()
}

/// Adapter: MUNCH-decoded value → `Vec<UntestedSymbol>`.
///
/// Reads the `symbols` table; maps `symbol_id/name/file/line/confidence` by
/// column name; derives `reached = (wire reason != "unreached")`.
///
/// `line` is OPTIONAL and defaults to the `0` "not reported" sentinel, by the
/// same rule and for the same reason as [`dead_symbols_from_wire`].
pub(super) fn untested_symbols_from_wire(decoded: &Value) -> Vec<UntestedSymbol> {
    let rows = match decoded.get("symbols").and_then(|v| v.as_array()) {
        Some(a) => a,
        None => return Vec::new(),
    };
    rows.iter()
        .filter_map(|row| {
            let symbol_id = row.get("symbol_id")?.as_str()?.to_string();
            let name = row.get("name")?.as_str()?.to_string();
            let file = row.get("file")?.as_str()?.to_string();
            let line = row_u64(row, "line").unwrap_or(0) as usize;
            let confidence = row_f64(row, "confidence")?;
            let reason = row.get("reason").and_then(|r| r.as_str()).unwrap_or("");
            let reached = reason != "unreached";
            Some(UntestedSymbol {
                symbol_id,
                name,
                file,
                line,
                reached,
                confidence,
            })
        })
        .collect()
}

/// Adapter: MUNCH-decoded value → `Vec<ChangedSymbol>`.
///
/// Reads ONLY the `added_symbols` table (per PRD §8; removed/changed are
/// decoded but ignored). Maps `name/file/line` by column name; suppression is
/// left UNKNOWN, since the decode step reads no source file and so has no
/// basis for an opt-out judgement — enrichment happens later in
/// `RealJCodemunchOps::get_changed_symbols`.
///
/// `name` and `file` are MANDATORY — a row without them names no locatable
/// symbol, so it is dropped. `line` is NOT: absent or unparseable, it
/// decodes to the `0` "not reported" sentinel instead of costing the whole
/// symbol, so a drifted grammar under-reports the declaration LOCATION
/// rather than shrinking the P1 sweep's input set. The sentinel is carried
/// end-to-end: `enrich::decl_line_out_of_range` treats `0` as unlocatable,
/// `enrich::extract_suppression` declines to answer for it, and
/// `enrich::stale_decl_line_diagnostic` surfaces it on stderr.
pub(super) fn changed_symbols_from_wire(decoded: &Value) -> Vec<ChangedSymbol> {
    let rows = match decoded
        .get("added_symbols")
        .and_then(|v| v.as_array())
    {
        Some(a) => a,
        None => return Vec::new(),
    };
    rows.iter()
        .filter_map(|row| {
            let name = row.get("name")?.as_str()?.to_string();
            let file = row.get("file")?.as_str()?.to_string();
            let line = row_u64(row, "line").unwrap_or(0) as usize;
            Some(ChangedSymbol {
                name,
                file,
                line,
                suppression: None,
            })
        })
        .collect()
}

/// References decoded from a `find_references` response, paired with the
/// table they were read from.
///
/// The table's identity travels OUT with the rows because the caller
/// diagnoses dropped rows against it (see [`dropped_rows_diagnostic`]), and
/// only [`find_references_from_wire`] knows which table it selected — the
/// response names it `__rows__` today, but the fallback scan may read any
/// other. Deciding that twice is how the count comes to be taken over a
/// table the decoder never read, and an all-dropped fallback table then
/// reports zero references in silence.
pub(super) struct DecodedReferences<'a> {
    /// Key in the decoded response the rows came from.
    pub(super) table: &'a str,
    /// One entry per row the decoder could read; see
    /// [`references_from_rows`] for what it refuses.
    pub(super) refs: Vec<SymbolReference>,
}

impl<'a> DecodedReferences<'a> {
    fn read(table: &'a str, rows: &[Value]) -> Self {
        Self {
            table,
            refs: references_from_rows(rows),
        }
    }
}

/// Select the table a `find_references` response carries its rows in and
/// decode them; `None` when no table qualifies.
///
/// A present `__rows__` ARRAY is AUTHORITATIVE, empty included. Only when
/// it is absent entirely does the scan fall back to the first other table
/// whose rows carry a `file` column — `file` being the only column P1
/// consumes.
///
/// Both halves of that rule close the same hazard from opposite sides.
/// `decoded` is a `serde_json::Map`, i.e. a `BTreeMap` (this crate does not
/// enable `serde_json`'s `preserve_order`), so the fallback scan visits
/// tables ALPHABETICALLY rather than in wire order, and `"Aux"` sorts
/// before `"__rows__"`. Without the `__rows__` preference a decoy table
/// wins over the real one; without empty-is-authoritative, ZERO references
/// — the producer-orphan answer P1 exists to detect — falls through to that
/// same decoy. Either way `p1_producer_orphan`'s `has_non_test_caller`
/// reads the wrong reference set and says nothing.
///
/// The live jcodemunch-mcp 1.108.54 shape (measured 2026-08-22,
/// re-confirmed against `local/reify-4ae45bbd`) is `__rows__` with
/// `file|specifier|match_type` — no `line` column at all, so `line == 0`
/// means "not reported", not "line 1". No captured `find_references`
/// fixture exists under `tests/fixtures/jcodemunch/`, so this doc is the
/// record of that shape.
pub(super) fn find_references_from_wire(decoded: &Value) -> Option<DecodedReferences<'_>> {
    let obj = decoded.as_object()?;

    if let Some(rows) = obj.get("__rows__").and_then(Value::as_array) {
        return Some(DecodedReferences::read("__rows__", rows));
    }

    obj.iter()
        .filter(|(table, _)| *table != "__rows__")
        .find_map(|(table, val)| {
            let rows = val.as_array()?;
            rows.iter()
                .any(|r| r.get("file").is_some())
                .then(|| DecodedReferences::read(table, rows))
        })
}

/// Decode a MUNCH row array into `Vec<SymbolReference>`, dropping any row
/// whose `file` is absent or not a string. `line` is optional and defaults
/// to the `0` "not reported" sentinel.
///
/// Makes NO precondition on `file`: [`find_references_from_wire`]'s
/// fallback scan selects a table on it, but its `__rows__` path passes the
/// table through unchecked, so a release that renames `file` — the drift
/// 1.108.54 already shipped for `line` — drops every row here. That is why
/// the caller pairs this with [`dropped_rows_diagnostic`]: an empty vec
/// reads as "this symbol has zero references" and turns every
/// well-referenced symbol into a P1 producer-orphan finding.
fn references_from_rows(rows: &[Value]) -> Vec<SymbolReference> {
    rows.iter()
        .filter_map(|row| {
            let file = row.get("file")?.as_str()?.to_string();
            let line = row_u64(row, "line").unwrap_or(0) as usize;
            Some(SymbolReference { file, line })
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    use serde_json::json;

    use super::super::codec::decode_tool_result;
    use super::super::test_helpers::mentions_count;
    use crate::mcp_session::McpError;

    /// Decode MUNCH/1 `text` as the transport does: wrapped as a `tools/call`
    /// result's `content[0].text` and routed through
    /// `codec::decode_tool_result`, the codec's one entry point. Stands in for
    /// the codec's private `munch_decode`, which these adapter tests used to
    /// call directly; for a `#MUNCH/` text the two return the same value.
    fn munch_decode(text: &str) -> Result<Value, McpError> {
        decode_tool_result(&json!({"content": [{"type": "text", "text": text}]}))
    }

    // ------------------------------------------------------------------
    // step-5 / step-6: dead_symbols_from_wire (live fixture)
    // ------------------------------------------------------------------

    #[test]
    fn dead_symbols_from_wire_live_fixture() {
        let fixture = include_str!(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/tests/fixtures/jcodemunch/get_dead_code_v2.json"
        ));
        let envelope: Value = serde_json::from_str(fixture).expect("fixture is valid JSON");
        let decoded = decode_tool_result(&envelope).expect("decode_tool_result");
        let symbols = dead_symbols_from_wire(&decoded);
        assert_eq!(symbols.len(), 100, "expected 100 dead symbols");
        let row0 = &symbols[0];
        assert_eq!(row0.id, "analysis/phase_a_match.py::blob#function");
        assert_eq!(row0.name, "blob");
        assert_eq!(row0.kind, "function");
        assert_eq!(row0.file, "analysis/phase_a_match.py");
        assert_eq!(row0.line, 7);
        assert!((row0.confidence - 1.0).abs() < 1e-9);
        assert_eq!(
            row0.signals,
            vec!["unreachable_file", "no_callers", "not_barrel_exported"]
        );
    }

    // ------------------------------------------------------------------
    // step-7 / step-8: untested_symbols_from_wire (live fixture)
    // ------------------------------------------------------------------

    #[test]
    fn untested_symbols_from_wire_live_fixture() {
        let fixture = include_str!(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/tests/fixtures/jcodemunch/get_untested_symbols.json"
        ));
        let envelope: Value = serde_json::from_str(fixture).expect("fixture is valid JSON");
        let decoded = decode_tool_result(&envelope).expect("decode_tool_result");
        let symbols = untested_symbols_from_wire(&decoded);
        assert_eq!(symbols.len(), 100, "expected 100 untested symbols");
        let row0 = &symbols[0];
        assert_eq!(row0.symbol_id, "analysis/phase_a_match.py::blob#function");
        assert_eq!(row0.name, "blob");
        assert_eq!(row0.file, "analysis/phase_a_match.py");
        assert_eq!(row0.line, 7, "the `line` column is decoded, not dropped");
        assert!((row0.confidence - 1.0).abs() < 1e-9);
        assert!(!row0.reached, "reached should be false (reason=unreached)");
        assert_eq!(symbols[1].line, 149);
    }

    // ------------------------------------------------------------------
    // step-9 / step-10: changed_symbols_from_wire (live fixture)
    // ------------------------------------------------------------------

    #[test]
    fn changed_symbols_from_wire_live_fixture() {
        let fixture = include_str!(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/tests/fixtures/jcodemunch/get_changed_symbols.json"
        ));
        let envelope: Value = serde_json::from_str(fixture).expect("fixture is valid JSON");
        let decoded = decode_tool_result(&envelope).expect("decode_tool_result");
        let symbols = changed_symbols_from_wire(&decoded);
        assert_eq!(symbols.len(), 1110, "expected 1110 added symbols");
        let row0 = &symbols[0];
        assert_eq!(row0.file, "crates/reify-ast/src/decl.rs");
        assert_eq!(row0.line, 877);
        assert!(!row0.name.is_empty(), "name should be non-empty");
    }

    /// The decode step reads no source file, so it has no basis for ANY
    /// opt-out judgement — every decoded symbol must leave suppression
    /// UNKNOWN rather than claim the author declined every opt-out.
    ///
    /// Asserted over every row of the live fixture, not just the first: a
    /// per-row default that held for row 0 and drifted elsewhere would be
    /// exactly the conflation `DeclSuppression` exists to make impossible.
    #[test]
    fn changed_symbols_from_wire_leaves_suppression_unknown() {
        let fixture = include_str!(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/tests/fixtures/jcodemunch/get_changed_symbols.json"
        ));
        let envelope: Value = serde_json::from_str(fixture).expect("fixture is valid JSON");
        let decoded = decode_tool_result(&envelope).expect("decode_tool_result");
        let symbols = changed_symbols_from_wire(&decoded);
        assert!(!symbols.is_empty(), "fixture must decode some symbols");
        assert!(
            symbols.iter().all(|sym| !sym.decl_located()),
            "decoding reads no source file — suppression must stay UNKNOWN for \
             every row until enrichment runs; got {:?}",
            symbols.iter().find(|sym| sym.decl_located()),
        );
    }

    /// A 3-segment (type-less) `__tables` spec — the grammar
    /// `parse_one_table_spec` widened to accept — decodes EVERY column as
    /// `ColType::Str`, so `line` arrives as a JSON string rather than a
    /// number. A strict `as_u64()` read would drop the row inside
    /// `filter_map`; this pins that a string-encoded `line` still decodes.
    #[test]
    fn changed_symbols_from_wire_tolerates_a_string_encoded_line_under_a_typeless_spec() {
        let munch = concat!(
            "#MUNCH/1 tool=get_changed_symbols enc=gen1\n",
            "\n",
            "x=1 __stypes= __tables=t:added_symbols:name|file|line\n",
            "t,widget,a.rs,99\n",
        );
        let v = munch_decode(munch).expect("decode type-less added_symbols munch");
        let symbols = changed_symbols_from_wire(&v);
        assert_eq!(
            symbols.len(),
            1,
            "a string-encoded line must not cause the row to be dropped; got {symbols:?}"
        );
        assert_eq!(symbols[0].name, "widget");
        assert_eq!(symbols[0].file, "a.rs");
        assert_eq!(symbols[0].line, 99);
    }

    /// A `line` column typed `float` on the wire, or written float-shaped
    /// under a type-less spec, is PRESENT and CORRECT — it must not be
    /// reported as an omitted column.
    ///
    /// `coerce_value` routes `ColType::Float` through
    /// `serde_json::Number::from_f64`, and `serde_json`'s `as_u64()`
    /// returns `None` for an f64-backed number however integral. Read
    /// strictly, the call site's `.unwrap_or(0)` then yields the SAME `0`
    /// that means "the wire emitted no `line` column" — and the operator is
    /// told to expect a grammar drift that never happened, defeating the
    /// remedy split `stale_decl_line_diagnostic` exists to make.
    #[test]
    fn changed_symbols_from_wire_reads_an_integral_float_line_column() {
        // Explicitly `float`-typed: a JSON number `serde_json` stores as f64.
        let typed = concat!(
            "#MUNCH/1 tool=get_changed_symbols enc=gen1\n",
            "\n",
            "x=1 __stypes= __tables=t:added_symbols:name|file|line:str|str|float\n",
            "t,widget,a.rs,99\n",
        );
        let v = munch_decode(typed).expect("decode float-typed added_symbols munch");
        assert!(
            v["added_symbols"][0]["line"].as_u64().is_none(),
            "premise: an f64-backed JSON number has no as_u64(); got {:?}",
            v["added_symbols"][0]["line"]
        );
        let symbols = changed_symbols_from_wire(&v);
        assert_eq!(symbols.len(), 1, "the row must survive; got {symbols:?}");
        assert_eq!(
            symbols[0].line, 99,
            "a float-typed but integral `line` is a REPORTED line, not the \
             `0` no-line sentinel; got {symbols:?}"
        );

        // Float-SHAPED under a type-less spec: arrives as the string "99.0",
        // which `parse::<u64>()` alone rejects.
        let typeless = concat!(
            "#MUNCH/1 tool=get_changed_symbols enc=gen1\n",
            "\n",
            "x=1 __stypes= __tables=t:added_symbols:name|file|line\n",
            "t,widget,a.rs,99.0\n",
        );
        let v2 = munch_decode(typeless).expect("decode type-less added_symbols munch");
        let symbols2 = changed_symbols_from_wire(&v2);
        assert_eq!(symbols2.len(), 1, "the row must survive; got {symbols2:?}");
        assert_eq!(
            symbols2[0].line, 99,
            "a float-shaped string line must decode too; got {symbols2:?}"
        );

        // The widening stays BOUNDED: a value that is genuinely not a
        // non-negative whole number still falls back to the `0` sentinel
        // rather than being rounded into a plausible-looking line number.
        for bad in ["abc", "-5", "99.5"] {
            let row = json!({ "name": "widget", "file": "a.rs", "line": bad });
            assert_eq!(
                row_u64(&row, "line"),
                None,
                "{bad:?} is not a usable 1-based line number"
            );
        }
        assert_eq!(
            row_u64(&json!({ "line": -5 }), "line"),
            None,
            "a negative JSON number is not a usable 1-based line number"
        );
        assert_eq!(
            row_u64(&json!({ "line": 99.5 }), "line"),
            None,
            "a non-integral JSON number is not a usable 1-based line number"
        );
        // The boundary the `<=`-shaped guard admitted: `u64::MAX as f64`
        // rounds UP to 2^64, so `f as u64` saturated back to `u64::MAX` and
        // an unreadable value became a plausible-looking line number.
        for too_big in [json!(18446744073709551616.0_f64), json!("18446744073709551616")] {
            assert_eq!(
                row_u64(&json!({ "line": too_big }), "line"),
                None,
                "2^64 is out of `u64` range and must not saturate to u64::MAX; \
                 got a value from {too_big}"
            );
        }
        // The largest value that IS representable still reads exactly, so
        // the strict bound narrows nothing real.
        assert_eq!(
            row_u64(&json!({ "line": u64::MAX }), "line"),
            Some(u64::MAX),
            "u64::MAX itself is a readable JSON number"
        );
    }

    /// The other half of the same tolerance contract: `line` is OPTIONAL.
    /// `name`/`file` are what make a symbol locatable at all, so a row
    /// missing either is correctly dropped — but a wire that simply stops
    /// emitting a `line` column (the `find_references` grammar already
    /// does exactly that; see
    /// `find_references_from_wire_decodes_line_less_real_wire_rows`) must
    /// under-report the LOCATION, not delete the symbol from the P1 sweep.
    /// `0` is the documented "not reported" sentinel and is already
    /// handled downstream by `decl_line_out_of_range` /
    /// `stale_decl_line_diagnostic`.
    #[test]
    fn changed_symbols_from_wire_keeps_a_symbol_whose_line_column_is_absent() {
        let munch = concat!(
            "#MUNCH/1 tool=get_changed_symbols enc=gen1\n",
            "\n",
            "x=1 __stypes= __tables=t:added_symbols:name|file:str|str\n",
            "t,widget,a.rs\n",
        );
        let v = munch_decode(munch).expect("decode line-less added_symbols munch");
        let symbols = changed_symbols_from_wire(&v);
        assert_eq!(
            symbols.len(),
            1,
            "an absent `line` column must not delete the symbol; got {symbols:?}"
        );
        assert_eq!(symbols[0].name, "widget");
        assert_eq!(symbols[0].file, "a.rs");
        assert_eq!(
            symbols[0].line, 0,
            "an unreported line decodes to the 0 sentinel"
        );
        // That the 0 sentinel is unlocatable downstream is enrich's fact,
        // pinned beside its subject by `decl_line_out_of_range_boundary_cases`.
    }

    /// The `dead_symbols` sibling of
    /// [`changed_symbols_from_wire_keeps_a_symbol_whose_line_column_is_absent`]:
    /// a wire that stops emitting the `line` column must cost PDEAD the
    /// symbol's LOCATION, never the symbol. A mandatory read here would drop
    /// every row inside `filter_map` on that drift and report a clean corpus
    /// — the silently-empty result this module exists to prevent, and the
    /// exact drift `find_references` already shipped in 1.108.54.
    #[test]
    fn dead_symbols_from_wire_keeps_a_symbol_whose_line_column_is_absent() {
        let munch = concat!(
            "#MUNCH/1 tool=get_dead_code_v2 enc=gen1\n",
            "\n",
            "x=1 __stypes= __tables=t:dead_symbols:id|name|kind|file|confidence|signals:\
             str|str|str|str|float|str\n",
            "t,a.rs::widget#function,widget,function,a.rs,0.93,['no_callers']\n",
        );
        let v = munch_decode(munch).expect("decode line-less dead_symbols munch");
        let symbols = dead_symbols_from_wire(&v);
        assert_eq!(
            symbols.len(),
            1,
            "an absent `line` column must not delete the dead symbol; got {symbols:?}"
        );
        assert_eq!(symbols[0].name, "widget");
        assert_eq!(symbols[0].file, "a.rs");
        assert_eq!(symbols[0].confidence, 0.93);
        assert_eq!(
            symbols[0].line, 0,
            "an unreported line decodes to the same 0 sentinel `ChangedSymbol` \
             and `SymbolReference` use"
        );
    }

    /// PUNTESTED's half of
    /// [`dead_symbols_from_wire_keeps_a_symbol_whose_line_column_is_absent`]:
    /// a wire without the `line` column costs the symbol its location, never
    /// the symbol.
    #[test]
    fn untested_symbols_from_wire_keeps_a_symbol_whose_line_column_is_absent() {
        let munch = concat!(
            "#MUNCH/1 tool=get_untested_symbols enc=gen1\n",
            "\n",
            "x=1 __stypes= __tables=t:symbols:symbol_id|name|kind|file|confidence|reason:\
             str|str|str|str|float|str\n",
            "t,a.rs::widget#function,widget,function,a.rs,0.93,unreached\n",
        );
        let v = munch_decode(munch).expect("decode line-less symbols munch");
        let symbols = untested_symbols_from_wire(&v);
        assert_eq!(
            symbols.len(),
            1,
            "an absent `line` column must not delete the untested symbol; got {symbols:?}"
        );
        assert_eq!(symbols[0].name, "widget");
        assert_eq!(symbols[0].file, "a.rs");
        assert_eq!(
            symbols[0].line, 0,
            "an unreported line decodes to the same 0 sentinel `DeadSymbol` uses"
        );
    }

    /// Companion to
    /// [`changed_symbols_from_wire_tolerates_a_string_encoded_line_under_a_typeless_spec`]
    /// for the FLOAT half of the same second-order defect. Both captured
    /// fixtures type `confidence` as `float`
    /// (`t:dead_symbols:id|name|kind|file|line|confidence|signals:str|str|str|str|int|float|str`),
    /// but under the 3-segment (type-less) spec `parse_one_table_spec` now
    /// ACCEPTS, `coerce_value` yields `Value::String("0.93")` — and a bare
    /// `row.get("confidence")?.as_f64()?` inside `filter_map` silently drops
    /// every PDEAD row rather than erroring loudly.
    #[test]
    fn dead_symbols_from_wire_tolerates_a_string_encoded_confidence_under_a_typeless_spec() {
        let munch = concat!(
            "#MUNCH/1 tool=get_dead_code_v2 enc=gen1\n",
            "\n",
            "x=1 __stypes= __tables=t:dead_symbols:id|name|kind|file|line|confidence|signals\n",
            "t,a.rs::widget#function,widget,function,a.rs,99,0.93,['no_callers']\n",
        );
        let v = munch_decode(munch).expect("decode type-less dead_symbols munch");
        let symbols = dead_symbols_from_wire(&v);
        assert_eq!(
            symbols.len(),
            1,
            "a string-encoded confidence must not cause the row to be dropped; got {symbols:?}"
        );
        assert_eq!(symbols[0].id, "a.rs::widget#function");
        assert_eq!(symbols[0].name, "widget");
        assert_eq!(symbols[0].kind, "function");
        assert_eq!(symbols[0].file, "a.rs");
        assert_eq!(symbols[0].line, 99, "the int column must stay intact too");
        assert!(
            (symbols[0].confidence - 0.93).abs() < 1e-9,
            "confidence should round-trip out of the string form; got {}",
            symbols[0].confidence
        );
        assert_eq!(symbols[0].signals, vec!["no_callers"]);
    }

    /// The PUNTESTED half of the same defect: `get_untested_symbols`'s
    /// captured fixture types `confidence` as `float` too
    /// (`t:symbols:symbol_id|name|kind|file|line|confidence|reason:...|float|str`),
    /// so a type-less spec drops every untested row the same way.
    #[test]
    fn untested_symbols_from_wire_tolerates_a_string_encoded_confidence_under_a_typeless_spec() {
        let munch = concat!(
            "#MUNCH/1 tool=get_untested_symbols enc=gen1\n",
            "\n",
            "x=1 __stypes= __tables=t:symbols:symbol_id|name|kind|file|line|confidence|reason\n",
            "t,a.rs::widget#function,widget,function,a.rs,99,0.93,unreached\n",
        );
        let v = munch_decode(munch).expect("decode type-less symbols munch");
        let symbols = untested_symbols_from_wire(&v);
        assert_eq!(
            symbols.len(),
            1,
            "a string-encoded confidence must not cause the row to be dropped; got {symbols:?}"
        );
        assert_eq!(symbols[0].symbol_id, "a.rs::widget#function");
        assert_eq!(symbols[0].name, "widget");
        assert_eq!(symbols[0].file, "a.rs");
        assert_eq!(symbols[0].line, 99, "the int column must stay intact too");
        assert!(
            !symbols[0].reached,
            "reason \"unreached\" must derive reached == false"
        );
        assert!(
            (symbols[0].confidence - 0.93).abs() < 1e-9,
            "confidence should round-trip out of the string form; got {}",
            symbols[0].confidence
        );
    }

    /// `row_u64` and `row_f64` are documented counterparts, so the same
    /// string spelling must read alike through both. Rust's
    /// `f64::from_str` rejects surrounding whitespace outright, so an
    /// untrimmed float reader turns a padded `confidence` into ABSENT and
    /// drops the whole PDEAD/PUNTESTED row, while a padded `line` decodes
    /// fine — an asymmetry that costs a record rather than a field.
    #[test]
    fn the_numeric_readers_treat_a_whitespace_padded_string_alike() {
        let padded = json!({ "line": " 99 ", "confidence": " 0.93 " });
        assert_eq!(row_u64(&padded, "line"), Some(99));
        let confidence = row_f64(&padded, "confidence").expect(
            "a padded confidence must not read as absent — `confidence` is \
             mandatory, so absent drops the whole row",
        );
        assert!((confidence - 0.93).abs() < 1e-9, "got {confidence}");

        // Padding is the ONLY thing forgiven: a genuinely non-numeric
        // value still reads as absent through both.
        let junk = json!({ "line": "9 9", "confidence": "0.9 3" });
        assert_eq!(row_u64(&junk, "line"), None);
        assert_eq!(row_f64(&junk, "confidence"), None);
    }

    // ------------------------------------------------------------------
    // amendment: the MANDATORY half of the mandatory/optional contract
    // ------------------------------------------------------------------

    /// The tolerance tests above all pin ONE direction of the
    /// mandatory/optional contract — "an absent or string-encoded OPTIONAL
    /// column must not drop the row". The complementary claim
    /// (`dead_symbols_from_wire`'s doc: "`confidence` stays mandatory — it
    /// is the value `min_confidence` filters on, so a default would
    /// silently change which rows survive") lived only in prose, so a later
    /// change that followed `line`'s precedent and added
    /// `.unwrap_or_default()` to it would have left the whole suite green
    /// while silently changing which rows PDEAD reports.
    ///
    /// Also pins the drop's LOUDNESS: dropping the row is correct, dropping
    /// it silently is the "clean corpus" failure this module exists to
    /// prevent.
    #[test]
    fn dead_symbols_from_wire_drops_a_row_missing_the_mandatory_confidence_column() {
        let munch = concat!(
            "#MUNCH/1 tool=get_dead_code_v2 enc=gen1\n",
            "\n",
            "x=1 __stypes= __tables=t:dead_symbols:id|name|kind|file|line|signals\n",
            "t,a.rs::widget#function,widget,function,a.rs,99,['no_callers']\n",
        );
        let v = munch_decode(munch).expect("decode confidence-less dead_symbols munch");
        let symbols = dead_symbols_from_wire(&v);
        assert!(
            symbols.is_empty(),
            "`confidence` is MANDATORY — it is what `min_confidence` filters \
             on, so a defaulted value would silently change which rows \
             survive; got {symbols:?}"
        );
        let msg = dropped_rows_diagnostic("get_dead_code_v2", &v, "dead_symbols", symbols.len())
            .expect("a dropped row must not be silent");
        assert!(
            msg.contains("reify-audit: jcodemunch"),
            "diagnostic must carry the reify-audit: jcodemunch prefix; got: {msg}"
        );
        assert!(
            msg.contains("confidence") || msg.contains("signals"),
            "diagnostic must name the columns the row DID carry, so a rename \
             is legible; got: {msg}"
        );
    }

    /// The `added_symbols` sibling of the test above, for the other prose-only
    /// mandatory claim (`changed_symbols_from_wire`'s doc: "`name` and `file`
    /// are MANDATORY — a row without them names no locatable symbol").
    /// Defaulting `name` would inject unnamed symbols into the P1 sweep.
    #[test]
    fn changed_symbols_from_wire_drops_a_row_missing_the_mandatory_name_column() {
        let munch = concat!(
            "#MUNCH/1 tool=get_changed_symbols enc=gen1\n",
            "\n",
            "x=1 __stypes= __tables=t:added_symbols:file|line\n",
            "t,a.rs,99\n",
        );
        let v = munch_decode(munch).expect("decode name-less added_symbols munch");
        let symbols = changed_symbols_from_wire(&v);
        assert!(
            symbols.is_empty(),
            "`name` is MANDATORY — an unnamed symbol is not locatable and must \
             not reach the P1 sweep; got {symbols:?}"
        );
        assert!(
            dropped_rows_diagnostic("get_changed_symbols", &v, "added_symbols", symbols.len())
                .is_some(),
            "a dropped row must not be silent"
        );
    }

    /// `dropped_rows_diagnostic` is the adapters' counterpart to
    /// `stale_decl_line_diagnostic`: collect, summarise into ONE line,
    /// return it for the caller to print.
    #[test]
    fn dropped_rows_diagnostic_fires_only_on_a_shortfall() {
        let decoded = json!({
            "dead_symbols": [
                { "id": "a", "name": "widget", "file": "a.rs" },
                { "id": "b", "name": "gadget", "file": "b.rs" },
            ]
        });
        assert!(
            dropped_rows_diagnostic("t", &decoded, "dead_symbols", 2).is_none(),
            "no shortfall, no diagnostic"
        );
        assert!(
            dropped_rows_diagnostic("t", &decoded, "absent_table", 0).is_none(),
            "an ABSENT table is a different condition (the adapter returns \
             an empty vec by design) and must not be reported as a drop"
        );
        assert!(
            dropped_rows_diagnostic("t", &json!({ "dead_symbols": 7 }), "dead_symbols", 0)
                .is_none(),
            "a non-array table carries no rows to have dropped"
        );
        assert!(
            dropped_rows_diagnostic("t", &json!({ "dead_symbols": [] }), "dead_symbols", 0)
                .is_none(),
            "an EMPTY table is a genuine empty answer, not a drop"
        );

        let msg = dropped_rows_diagnostic("get_dead_code_v2", &decoded, "dead_symbols", 1)
            .expect("1 of 2 kept must diagnose");
        assert!(
            msg.contains("reify-audit: jcodemunch"),
            "diagnostic must carry the reify-audit: jcodemunch prefix; got: {msg}"
        );
        assert!(
            msg.contains("get_dead_code_v2"),
            "diagnostic must name the tool whose rows were dropped; got: {msg}"
        );
        assert!(
            msg.contains("dead_symbols"),
            "diagnostic must name the table; got: {msg}"
        );
        assert!(
            mentions_count(&msg, 1) && mentions_count(&msg, 2),
            "diagnostic must name both the dropped count and the row total; got: {msg}"
        );
        assert!(
            msg.contains("id") && msg.contains("name") && msg.contains("file"),
            "diagnostic must name the columns the first row actually carries, \
             so a renamed column is legible without a second round-trip; got: {msg}"
        );
        assert_eq!(
            msg.lines().count(),
            1,
            "diagnostic must stay one line regardless of the dropped count; got: {msg:?}"
        );
    }

    // ------------------------------------------------------------------
    // step-17 / step-18: find_references_from_wire (inline MUNCH)
    // ------------------------------------------------------------------

    #[test]
    fn find_references_from_wire_inline_munch() {
        // Build a small references-shaped MUNCH with file|line columns
        let munch = concat!(
            "#MUNCH/1 tool=find_references enc=gen1\n",
            "\n",
            "@1=src/\n",
            "\n",
            "x=1 __stypes= __tables=r:refs:file|line:str|int\n",
            "r,@1foo.rs,10\n",
            "r,@1bar.rs,20\n",
        );
        let v = munch_decode(munch).expect("decode inline refs munch");
        let selected =
            find_references_from_wire(&v).expect("the fallback scan must select `refs`");
        assert_eq!(
            selected.table, "refs",
            "the selected table travels out so the caller can diagnose against it"
        );
        let refs = selected.refs;
        assert_eq!(refs.len(), 2);
        assert_eq!(refs[0].file, "src/foo.rs");
        assert_eq!(refs[0].line, 10);
        assert_eq!(refs[1].file, "src/bar.rs");
        assert_eq!(refs[1].line, 20);
    }

    // ------------------------------------------------------------------
    // step-3 / step-4: find_references_from_wire over real-wire (line-less)
    // rows, through the full production decode_tool_result route
    // ------------------------------------------------------------------

    /// The real jcodemunch-mcp 1.108.54 `find_references` wire shape (see
    /// `munch_decode_accepts_a_three_segment_table_spec_as_all_str`) carries
    /// no `line` column at all. Wraps the same MUNCH text in the JSON-RPC
    /// `result` envelope the client actually receives, so the `#MUNCH/`
    /// routing in `decode_tool_result` is exercised too, not just
    /// `munch_decode` directly.
    #[test]
    fn find_references_from_wire_decodes_line_less_real_wire_rows() {
        let munch = concat!(
            "#MUNCH/1 tool=find_references enc=gen1\n",
            "\n",
            "@1=crates/reify-audit/\n",
            "\n",
            "x=1 __stypes= __tables=r:__rows__:file|specifier|match_type\n",
            "r,@1src/jcodemunch_client.rs,crate,named\n",
            "r,@1tests/p1.rs,reify_audit,named\n",
        );
        let result = json!({
            "content": [{"type": "text", "text": munch}]
        });
        let decoded = decode_tool_result(&result).expect("decode_tool_result should succeed");
        let selected =
            find_references_from_wire(&decoded).expect("the real wire names its table `__rows__`");
        assert_eq!(selected.table, "__rows__");
        let refs = selected.refs;

        assert_eq!(refs.len(), 2);
        assert_eq!(refs[0].file, "crates/reify-audit/src/jcodemunch_client.rs");
        assert_eq!(refs[0].line, 0, "the real wire reports no line; sentinel is 0");
        assert_eq!(refs[1].file, "crates/reify-audit/tests/p1.rs");
        assert_eq!(refs[1].line, 0, "the real wire reports no line; sentinel is 0");
    }

    /// Pins that the coming relaxation widens the table selector from
    /// "carries `file` AND `line`" to "carries `file`" only — it must not
    /// start matching arbitrary tables that merely happen to have rows.
    #[test]
    fn find_references_from_wire_ignores_a_table_without_a_file_column() {
        let munch = concat!(
            "#MUNCH/1 tool=t enc=gen1\n",
            "\n",
            "x=1 __stypes= __tables=t:rows:path|line:str|int\n",
            "t,foo.rs,10\n",
        );
        let v = munch_decode(munch).expect("decode should succeed");
        assert!(
            find_references_from_wire(&v).is_none(),
            "a table with no `file` column must not be matched"
        );
    }

    /// The `__rows__` branch's counterpart to the test above, and the
    /// failure direction that branch could not previously express.
    ///
    /// `find_references_from_wire` treats a present `__rows__` array as
    /// AUTHORITATIVE and hands it straight to `references_from_rows`
    /// WITHOUT the `file`-column check the fallback scan applies. So a
    /// future release that renames the `file` column — exactly the drift
    /// 1.108.54 already shipped for `line` — yields a `Vec` that is
    /// byte-for-byte indistinguishable from the genuine "this symbol has
    /// zero references" answer the empty-`__rows__` case deliberately
    /// preserves. `crate::has_non_test_caller` would then answer
    /// `Ok(false)` for EVERY symbol and P1 would emit a producer-orphan
    /// finding for every well-referenced public symbol in a done task — a
    /// false-POSITIVE storm, the opposite direction to the decoy-table
    /// hazard the selector's doc reasons about.
    ///
    /// Dropping the rows stays correct: a reference with no file cannot be
    /// classified test/non-test by `has_non_test_caller`. Dropping
    /// them SILENTLY is not, so this pins the diagnostic rather than the
    /// empty vec alone.
    #[test]
    fn find_references_from_wire_is_loud_when_rows_carry_no_file_column() {
        let decoded = json!({
            "__rows__": [
                { "path": "crates/reify-audit/src/jcodemunch_client.rs", "match_type": "named" },
                { "path": "crates/reify-audit/tests/p1.rs", "match_type": "named" },
            ]
        });
        let selected = find_references_from_wire(&decoded)
            .expect("a present `__rows__` is authoritative however unreadable its rows");
        assert_eq!(selected.table, "__rows__");
        let refs = selected.refs;
        assert!(
            refs.is_empty(),
            "a reference with no `file` cannot be classified test/non-test by \
             P1's has_non_test_caller; got {refs:?}"
        );
        let msg = dropped_rows_diagnostic("find_references", &decoded, selected.table, refs.len())
            .expect(
                "a renamed `file` column must not read as a genuine zero-reference \
                 answer — that is a producer-orphan false positive for every symbol",
            );
        assert!(
            msg.contains("path") && msg.contains("match_type"),
            "diagnostic must name the columns the rows DO carry, so the rename is \
             legible; got: {msg}"
        );
        assert!(
            mentions_count(&msg, 2),
            "diagnostic must name how many rows were dropped; got: {msg}"
        );

        // The genuine zero-reference answer stays silent: an EMPTY
        // `__rows__` is the P1 producer-orphan case and must not be
        // reported as drift.
        assert!(
            dropped_rows_diagnostic("find_references", &json!({ "__rows__": [] }), "__rows__", 0)
                .is_none(),
            "an empty __rows__ is a real answer, not a dropped row"
        );
    }

    /// `serde_json`'s default `Map` (this crate does not enable the
    /// `preserve_order` feature) is a `BTreeMap`, so iterating it visits
    /// keys in ALPHABETICAL order, not wire order. `"Aux"` sorts before
    /// `"__rows__"` (`'A'` = 0x41 < `'_'` = 0x5F), so a selector that just
    /// returns the first table whose rows carry a `file` column would pick
    /// the decoy `"Aux"` table over the real `"__rows__"` table here.
    /// `find_references_from_wire` must prefer `__rows__` regardless of
    /// where it sorts.
    #[test]
    fn find_references_from_wire_prefers_rows_table_when_another_table_sorts_first() {
        let decoded = json!({
            "Aux": [
                { "file": "wrong/decoy.rs", "line": 1 },
            ],
            "__rows__": [
                { "file": "right/actual.rs", "specifier": "crate", "match_type": "named" },
            ],
        });
        let selected = find_references_from_wire(&decoded).expect("a table must be selected");
        assert_eq!(
            selected.table, "__rows__",
            "must select __rows__, not the alphabetically-earlier decoy `Aux`"
        );
        assert_eq!(selected.refs.len(), 1, "got {:?}", selected.refs);
        assert_eq!(selected.refs[0].file, "right/actual.rs");
    }

    /// The empty-array edge of the same preference. A PRESENT but EMPTY
    /// `__rows__` is the answer "this symbol has zero references" — which
    /// is exactly the case P1 exists to detect — so it must be returned as
    /// such, not treated as "no result here, keep looking". Before this
    /// fix the `__rows__` arm was additionally gated on
    /// `rows.iter().any(|r| r.get("file").is_some())`, so an empty
    /// `__rows__` fell through to the scan and any other table carrying a
    /// `file` column was handed back as the symbol's references —
    /// silently suppressing a real producer-orphan finding via
    /// `p1_producer_orphan`'s `has_non_test_caller` check.
    #[test]
    fn find_references_from_wire_empty_rows_table_beats_a_decoy_table() {
        let decoded = json!({
            "Aux": [
                { "file": "wrong/decoy.rs", "line": 1 },
            ],
            "__rows__": [],
        });
        let selected = find_references_from_wire(&decoded)
            .expect("an empty `__rows__` is still the selected table");
        assert_eq!(selected.table, "__rows__");
        assert!(
            selected.refs.is_empty(),
            "an empty __rows__ means zero references and must not fall \
             through to a decoy table; got {:?}",
            selected.refs
        );
    }

    /// The SPOT half of the drop diagnostic. `find_references_from_wire`
    /// may read a table other than `__rows__` — its fallback scan selects
    /// the first whose rows carry a `file` column — so the caller must
    /// count drops against the table the decoder ACTUALLY read. Against a
    /// hardcoded `__rows__` the count is taken over a table that is not
    /// there, `dropped_rows_diagnostic` returns `None`, and the shrunken
    /// result is silent: the producer-orphan false positive the diagnostic
    /// exists to prevent.
    #[test]
    fn find_references_from_wire_reports_drops_against_the_fallback_table() {
        let decoded = json!({
            "refs": [
                { "file": "src/good.rs" },
                { "file": 17 },
            ],
        });
        let selected =
            find_references_from_wire(&decoded).expect("the fallback scan must select `refs`");
        assert_eq!(selected.table, "refs");
        assert_eq!(
            selected.refs.len(),
            1,
            "a non-string `file` is unreadable and drops; got {:?}",
            selected.refs
        );

        assert!(
            dropped_rows_diagnostic("find_references", &decoded, "__rows__", selected.refs.len())
                .is_none(),
            "premise: a hardcoded `__rows__` names no table here, so the drop \
             would go unreported"
        );
        let msg = dropped_rows_diagnostic(
            "find_references",
            &decoded,
            selected.table,
            selected.refs.len(),
        )
        .expect("diagnosing against the selected table must surface the drop");
        assert!(
            mentions_count(&msg, 1) && msg.contains("refs"),
            "diagnostic must name the dropped count and the table read; got: {msg}"
        );
    }

    // ------------------------------------------------------------------
    // parse_signals_list: empty and quoted/unquoted variants
    // ------------------------------------------------------------------

    #[test]
    fn parse_signals_list_empty_brackets() {
        assert!(parse_signals_list("[]").is_empty());
    }

    #[test]
    fn parse_signals_list_empty_string() {
        assert!(parse_signals_list("").is_empty());
    }

    #[test]
    fn parse_signals_list_single_quoted_elements() {
        let v = parse_signals_list("['unreachable_file', 'no_callers']");
        assert_eq!(v, vec!["unreachable_file", "no_callers"]);
    }

    #[test]
    fn parse_signals_list_double_quoted_elements() {
        let v = parse_signals_list(r#"["unreachable_file", "no_callers"]"#);
        assert_eq!(v, vec!["unreachable_file", "no_callers"]);
    }

    #[test]
    fn parse_signals_list_unquoted_elements() {
        let v = parse_signals_list("[a, b, c]");
        assert_eq!(v, vec!["a", "b", "c"]);
    }
}
