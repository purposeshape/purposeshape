//! Typed fixtures: the directive vocabulary, value parsing, resolution and the
//! fixture shape rules.
//!
//! `KEYS` is the ONE home of the `//@` vocabulary — a key absent from it is
//! an unknown directive and a hard error (PRD D4, B4). Values resolve here:
//! closed sets to their enums (no catch-all variant), mnemonics through
//! [`DiagnosticCode::from_mnemonic`] (the ι bridge), anchors through
//! [`AnchorIndex::resolve`], tolerance units through
//! [`reify_core::units::unit_symbol_to_si`]. Every error a fixture has is
//! collected, so one bad key never hides another.
//!
//! There is deliberately no message-text key: diagnostic TEXT is not
//! conformance (PRD decision 6), so fixtures match typed codes only.

use std::collections::BTreeSet;

use reify_core::{DiagnosticCode, Severity};

use crate::anchors::{AnchorIndex, AnchorStatus, is_anchor_id};
use crate::error::{AnchorProblem, HarnessError};
use crate::syntax::{self, is_mnemonic};

closed_enum! {
    /// Which runner tier observes the fixture (PRD D12 cost tiers).
    Tier { Fast => "fast", Cli => "cli", Kernel => "kernel", Geometry => "geometry", CrossDriver => "cross-driver" }
}
closed_enum! {
    /// Which driver's behaviour the fixture pins.
    Driver { Check => "check", Eval => "eval", Test => "test", Build => "build", Gui => "gui", Lsp => "lsp" }
}
closed_enum! {
    /// What the fixture asserts.
    Mode { Accept => "accept", Reject => "reject", Value => "value", Test => "test", Artifact => "artifact" }
}
closed_enum! {
    /// The phase a rejection must happen in.
    Phase { Parse => "parse", Check => "check", Eval => "eval" }
}
closed_enum! {
    /// The oracle regime of a value assertion (PRD D14).
    Regime { ClosedForm => "closed-form", Iterative => "iterative" }
}
closed_enum! {
    /// What a value query expects the queried cell to be. The set is closed:
    /// a value that is not a Bool or undef is asserted by reducing it to a
    /// Bool in the fixture's own source (`let r : Bool = (…) == 5mm`), so the
    /// judge compares typed values and never parses a literal.
    ExpectedValue { Undef => "undef", True => "true", False => "false" }
}

/// A unit-carrying tolerance (`1e-6 mm`).
#[derive(Debug, Clone, PartialEq)]
pub struct Tolerance {
    pub value: f64,
    pub unit: String,
}

/// A value query `<ident> == <undef|true|false>`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Query {
    /// The queried cell.
    pub name: String,
    pub expected: ExpectedValue,
}

/// `deferred: #NNNN <reason>` — the fixture is WAIVED until the cited task.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Deferred {
    pub task: u32,
    pub reason: String,
}

/// A resolved `//~` expectation.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Annotation {
    pub severity: Severity,
    pub code: DiagnosticCode,
    /// The 1-based source line the diagnostic must be reported on.
    pub bound_line: usize,
}

/// A fully parsed, resolved and shape-checked fixture.
#[derive(Debug, Clone, PartialEq)]
pub struct Fixture {
    /// Full repo-relative path.
    pub path: String,
    pub anchors: Vec<String>,
    pub tier: Tier,
    pub driver: Driver,
    pub mode: Mode,
    pub phase: Option<Phase>,
    pub codes: Vec<DiagnosticCode>,
    pub query: Option<Query>,
    pub tolerance: Option<Tolerance>,
    pub regime: Option<Regime>,
    pub features: Vec<String>,
    pub deferred: Option<Deferred>,
    pub annex: Vec<String>,
    pub annotations: Vec<Annotation>,
}

/// One entry of the directive vocabulary.
struct KeySpec {
    name: &'static str,
    required: bool,
    /// A repeatable key accumulates; any other key given twice is an error.
    repeatable: bool,
    parse: fn(&mut Draft, &str, &Ctx<'_>) -> Result<(), Vec<HarnessError>>,
}

/// The directive vocabulary — its single home.
const KEYS: &[KeySpec] = &[
    KeySpec {
        name: "anchors",
        required: true,
        repeatable: false,
        parse: parse_anchors,
    },
    KeySpec {
        name: "tier",
        required: true,
        repeatable: false,
        parse: parse_tier,
    },
    KeySpec {
        name: "driver",
        required: true,
        repeatable: false,
        parse: parse_driver,
    },
    KeySpec {
        name: "mode",
        required: true,
        repeatable: false,
        parse: parse_mode,
    },
    KeySpec {
        name: "phase",
        required: false,
        repeatable: false,
        parse: parse_phase,
    },
    KeySpec {
        name: "code",
        required: false,
        repeatable: true,
        parse: parse_code,
    },
    KeySpec {
        name: "query",
        required: false,
        repeatable: false,
        parse: parse_query,
    },
    KeySpec {
        name: "tolerance",
        required: false,
        repeatable: false,
        parse: parse_tolerance,
    },
    KeySpec {
        name: "regime",
        required: false,
        repeatable: false,
        parse: parse_regime,
    },
    KeySpec {
        name: "feature",
        required: false,
        repeatable: true,
        parse: parse_feature,
    },
    KeySpec {
        name: "deferred",
        required: false,
        repeatable: false,
        parse: parse_deferred,
    },
    KeySpec {
        name: "annex",
        required: false,
        repeatable: true,
        parse: parse_annex,
    },
];

/// Fields as they accumulate from directive lines.
#[derive(Default)]
struct Draft {
    anchors: Vec<String>,
    tier: Option<Tier>,
    driver: Option<Driver>,
    mode: Option<Mode>,
    phase: Option<Phase>,
    codes: Vec<DiagnosticCode>,
    query: Option<Query>,
    tolerance: Option<Tolerance>,
    regime: Option<Regime>,
    features: Vec<String>,
    deferred: Option<Deferred>,
    annex: Vec<String>,
}

struct Ctx<'a> {
    file: &'a str,
    line: usize,
    anchors: &'a AnchorIndex,
}

impl Ctx<'_> {
    fn malformed(&self, key: &str, why: impl std::fmt::Display) -> Vec<HarnessError> {
        vec![HarnessError::MalformedDirective {
            file: self.file.to_string(),
            line: self.line,
            why: format!("`{key}`: {why}"),
        }]
    }
}

impl Fixture {
    /// Parse, resolve and shape-check the fixture at repo-relative `path`.
    pub fn from_source(
        path: &str,
        text: &str,
        anchors: &AnchorIndex,
    ) -> Result<Fixture, Vec<HarnessError>> {
        let (lines, mut errors) = syntax::parse_lines(path, text);
        let mut draft = Draft::default();
        let mut seen: BTreeSet<&'static str> = BTreeSet::new();

        for d in &lines.directives {
            let Some(spec) = KEYS.iter().find(|k| k.name == d.key) else {
                errors.push(HarnessError::UnknownDirective {
                    file: path.to_string(),
                    key: d.key.clone(),
                    line: d.line,
                });
                continue;
            };
            if !seen.insert(spec.name) && !spec.repeatable {
                errors.push(HarnessError::DuplicateDirective {
                    file: path.to_string(),
                    key: d.key.clone(),
                    line: d.line,
                });
                continue;
            }
            let ctx = Ctx {
                file: path,
                line: d.line,
                anchors,
            };
            if let Err(mut es) = (spec.parse)(&mut draft, &d.value, &ctx) {
                errors.append(&mut es);
            }
        }
        for spec in KEYS.iter().filter(|k| k.required && !seen.contains(k.name)) {
            errors.push(HarnessError::MissingDirective {
                file: path.to_string(),
                key: spec.name.to_string(),
            });
        }

        let mut annotations = Vec::new();
        for a in &lines.annotations {
            match DiagnosticCode::from_mnemonic(&a.mnemonic) {
                Some(code) => annotations.push(Annotation {
                    severity: a.severity,
                    code,
                    bound_line: a.bound_line,
                }),
                None => errors.push(HarnessError::UnknownMnemonic {
                    file: path.to_string(),
                    mnemonic: a.mnemonic.clone(),
                    line: a.line,
                }),
            }
        }

        let has_annotations = !lines.annotations.is_empty();
        let has_error_annotations = lines
            .annotations
            .iter()
            .any(|a| a.severity == Severity::Error);
        for rule in shape_violations(&draft, &seen, has_annotations, has_error_annotations) {
            errors.push(HarnessError::ShapeViolation {
                file: path.to_string(),
                rule: rule.to_string(),
            });
        }

        match (draft.tier, draft.driver, draft.mode) {
            (Some(tier), Some(driver), Some(mode)) if errors.is_empty() => Ok(Fixture {
                path: path.to_string(),
                anchors: draft.anchors,
                tier,
                driver,
                mode,
                phase: draft.phase,
                codes: draft.codes,
                query: draft.query,
                tolerance: draft.tolerance,
                regime: draft.regime,
                features: draft.features,
                deferred: draft.deferred,
                annex: draft.annex,
                annotations,
            }),
            _ => Err(errors),
        }
    }
}

/// The fixture shape rules, as `<rule-id>: <explanation>` strings.
fn shape_violations(
    d: &Draft,
    seen: &BTreeSet<&'static str>,
    has_annotations: bool,
    has_error_annotations: bool,
) -> Vec<&'static str> {
    let has = |k: &str| seen.contains(k);
    let not_reject = d.mode.is_some_and(|m| m != Mode::Reject);
    let mut out = Vec::new();
    if d.mode == Some(Mode::Reject) {
        if !has("phase") {
            out.push(
                "reject-needs-phase: a reject fixture declares the `phase` it must be rejected in",
            );
        }
        if !has("code") && !has_annotations {
            out.push(
                "reject-needs-expectation: a reject fixture declares a `code` or at least one `//~` annotation",
            );
        }
    }
    if has("code") && not_reject {
        out.push(
            "code-only-on-reject: `code` declares the rejection; only `mode: reject` takes it",
        );
    }
    if has("phase") && not_reject {
        out.push(
            "phase-only-on-reject: `phase` is where the rejection must happen; only `mode: reject` takes it",
        );
    }
    if has_error_annotations && not_reject {
        out.push(
            "error-annotation-only-on-reject: an `//~ ERROR` annotation expects a rejection; only `mode: reject` takes it",
        );
    }
    if d.mode == Some(Mode::Value) {
        if !has("regime") {
            out.push(
                "value-needs-regime: a value assertion declares its oracle `regime` (PRD D14)",
            );
        }
        if !has("query") {
            out.push("value-needs-query: a value fixture declares the `query` it asserts");
        }
        if d.regime == Some(Regime::Iterative) {
            out.push(
                "value-is-exact: a Bool/undef expectation is exact, so a value fixture's `regime` is `closed-form`",
            );
        }
    }
    if d.regime == Some(Regime::Iterative) && !has("tolerance") {
        out.push(
            "iterative-needs-tolerance: `regime: iterative` forbids an exact assertion, so it needs a `tolerance`",
        );
    }
    if has("tolerance") && !has("query") {
        out.push("tolerance-needs-query: a `tolerance` applies to a `query`");
    }
    if has("query") && d.mode.is_some_and(|m| m != Mode::Value) {
        out.push("query-only-on-value: `query` is a value assertion; only `mode: value` takes it");
    }
    out
}

/// The `anchors:` value's ids, in the order written. The one splitter, shared
/// by [`parse_anchors`] (which resolves them) and [`cited_anchors`] (which
/// does not).
fn split_anchor_list(v: &str) -> Vec<&str> {
    v.split(',').map(str::trim).collect()
}

/// `(1-based line, id)` for every id a fixture's `//@ anchors:` directive
/// lists, UNRESOLVED and unvalidated: a dangling, tombstoned or malformed id is
/// still returned, so a static reader (PSPEC's cite lane) can classify a cite
/// that would stop [`Fixture::from_source`]. The line grammar is
/// [`syntax::parse_lines`]'s; its errors are not this function's to report.
pub fn cited_anchors(text: &str) -> Vec<(usize, String)> {
    let (lines, _) = syntax::parse_lines("", text);
    lines
        .directives
        .iter()
        .filter(|d| d.key == "anchors")
        .flat_map(|d| {
            split_anchor_list(&d.value)
                .into_iter()
                .map(move |id| (d.line, id.to_string()))
        })
        .collect()
}

fn parse_anchors(d: &mut Draft, v: &str, cx: &Ctx<'_>) -> Result<(), Vec<HarnessError>> {
    let ids: Vec<&str> = split_anchor_list(v);
    if let Some(bad) = ids.iter().find(|id| !is_anchor_id(id)) {
        return Err(cx.malformed(
            "anchors",
            format!("`{bad}` is not an sc-[0-9a-f]{{6}} anchor id"),
        ));
    }
    let unique: BTreeSet<&str> = ids.iter().copied().collect();
    if unique.len() != ids.len() {
        return Err(cx.malformed("anchors", "an anchor id is listed twice"));
    }
    let mut errors = Vec::new();
    for id in &ids {
        let kind = match cx.anchors.resolve(id) {
            AnchorStatus::Live => continue,
            AnchorStatus::Tombstoned => AnchorProblem::Tombstoned,
            AnchorStatus::Missing => AnchorProblem::Missing,
        };
        errors.push(HarnessError::UnresolvedAnchor {
            file: cx.file.to_string(),
            anchor: id.to_string(),
            kind,
        });
    }
    d.anchors = ids.into_iter().map(str::to_string).collect();
    if errors.is_empty() {
        Ok(())
    } else {
        Err(errors)
    }
}

fn closed<T: Copy>(
    key: &str,
    v: &str,
    cx: &Ctx<'_>,
    parse: fn(&str) -> Option<T>,
    all: &[T],
    show: fn(T) -> &'static str,
) -> Result<T, Vec<HarnessError>> {
    parse(v).ok_or_else(|| {
        let allowed: Vec<&str> = all.iter().map(|t| show(*t)).collect();
        cx.malformed(key, format!("`{v}` is not one of {}", allowed.join(", ")))
    })
}

fn parse_tier(d: &mut Draft, v: &str, cx: &Ctx<'_>) -> Result<(), Vec<HarnessError>> {
    d.tier = Some(closed("tier", v, cx, Tier::parse, Tier::ALL, Tier::as_str)?);
    Ok(())
}

fn parse_driver(d: &mut Draft, v: &str, cx: &Ctx<'_>) -> Result<(), Vec<HarnessError>> {
    d.driver = Some(closed(
        "driver",
        v,
        cx,
        Driver::parse,
        Driver::ALL,
        Driver::as_str,
    )?);
    Ok(())
}

fn parse_mode(d: &mut Draft, v: &str, cx: &Ctx<'_>) -> Result<(), Vec<HarnessError>> {
    d.mode = Some(closed("mode", v, cx, Mode::parse, Mode::ALL, Mode::as_str)?);
    Ok(())
}

fn parse_phase(d: &mut Draft, v: &str, cx: &Ctx<'_>) -> Result<(), Vec<HarnessError>> {
    d.phase = Some(closed(
        "phase",
        v,
        cx,
        Phase::parse,
        Phase::ALL,
        Phase::as_str,
    )?);
    Ok(())
}

fn parse_regime(d: &mut Draft, v: &str, cx: &Ctx<'_>) -> Result<(), Vec<HarnessError>> {
    d.regime = Some(closed(
        "regime",
        v,
        cx,
        Regime::parse,
        Regime::ALL,
        Regime::as_str,
    )?);
    Ok(())
}

fn parse_code(d: &mut Draft, v: &str, cx: &Ctx<'_>) -> Result<(), Vec<HarnessError>> {
    let mut errors = Vec::new();
    for m in v.split(',').map(str::trim) {
        if !is_mnemonic(m) {
            errors
                .extend(cx.malformed("code", format!("`{m}` is not an [EW]_[A-Z0-9_]+ mnemonic")));
            continue;
        }
        match DiagnosticCode::from_mnemonic(m) {
            Some(code) => d.codes.push(code),
            None => errors.push(HarnessError::UnknownMnemonic {
                file: cx.file.to_string(),
                mnemonic: m.to_string(),
                line: cx.line,
            }),
        }
    }
    if errors.is_empty() {
        Ok(())
    } else {
        Err(errors)
    }
}

fn is_ident(s: &str) -> bool {
    let mut chars = s.chars();
    chars
        .next()
        .is_some_and(|c| c.is_ascii_alphabetic() || c == '_')
        && chars.all(|c| c.is_ascii_alphanumeric() || c == '_')
}

fn parse_query(d: &mut Draft, v: &str, cx: &Ctx<'_>) -> Result<(), Vec<HarnessError>> {
    let (name, expected) = v
        .split_once(" == ")
        .map(|(n, e)| (n.trim(), e.trim()))
        .filter(|(n, e)| is_ident(n) && !e.is_empty())
        .ok_or_else(|| cx.malformed("query", format!("`{v}` is not `<ident> == <expected>`")))?;
    let expected = closed(
        "query",
        expected,
        cx,
        ExpectedValue::parse,
        ExpectedValue::ALL,
        ExpectedValue::as_str,
    )?;
    d.query = Some(Query {
        name: name.to_string(),
        expected,
    });
    Ok(())
}

fn parse_tolerance(d: &mut Draft, v: &str, cx: &Ctx<'_>) -> Result<(), Vec<HarnessError>> {
    let parts: Vec<&str> = v.split_whitespace().collect();
    let [number, unit] = parts.as_slice() else {
        return Err(cx.malformed("tolerance", format!("`{v}` is not `<number> <unit>`")));
    };
    let value: f64 = number
        .parse()
        .ok()
        .filter(|x: &f64| x.is_finite() && *x > 0.0)
        .ok_or_else(|| cx.malformed("tolerance", format!("`{number}` is not a positive number")))?;
    if reify_core::units::unit_symbol_to_si(unit).is_none() {
        return Err(cx.malformed("tolerance", format!("`{unit}` is not a known unit symbol")));
    }
    d.tolerance = Some(Tolerance {
        value,
        unit: unit.to_string(),
    });
    Ok(())
}

fn is_kebab_tag(s: &str) -> bool {
    !s.is_empty()
        && !s.starts_with('-')
        && !s.ends_with('-')
        && !s.contains("--")
        && s.bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
}

fn tags(key: &str, v: &str, cx: &Ctx<'_>) -> Result<Vec<String>, Vec<HarnessError>> {
    let tags: Vec<&str> = v.split(',').map(str::trim).collect();
    match tags.iter().find(|t| !is_kebab_tag(t)) {
        Some(bad) => Err(cx.malformed(key, format!("`{bad}` is not a kebab-case tag"))),
        None => Ok(tags.into_iter().map(str::to_string).collect()),
    }
}

fn parse_feature(d: &mut Draft, v: &str, cx: &Ctx<'_>) -> Result<(), Vec<HarnessError>> {
    d.features.extend(tags("feature", v, cx)?);
    Ok(())
}

fn parse_annex(d: &mut Draft, v: &str, cx: &Ctx<'_>) -> Result<(), Vec<HarnessError>> {
    d.annex.extend(tags("annex", v, cx)?);
    Ok(())
}

fn parse_deferred(d: &mut Draft, v: &str, cx: &Ctx<'_>) -> Result<(), Vec<HarnessError>> {
    let bad = || cx.malformed("deferred", format!("`{v}` is not `#NNNN <reason>`"));
    let (cite, reason) = v.split_once(' ').ok_or_else(bad)?;
    let digits = cite.strip_prefix('#').ok_or_else(bad)?;
    if digits.is_empty() || !digits.bytes().all(|b| b.is_ascii_digit()) || reason.trim().is_empty()
    {
        return Err(bad());
    }
    let task: u32 = digits.parse().map_err(|_| bad())?;
    d.deferred = Some(Deferred {
        task,
        reason: reason.trim().to_string(),
    });
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::anchors::AnchorIndex;
    use crate::error::{AnchorProblem, HarnessError};
    use reify_core::{DiagnosticCode, Severity};

    const FILE: &str = "crates/reify-spec-conformance/fixtures/9.2/probe.ri";

    fn index() -> AnchorIndex {
        AnchorIndex::in_memory(
            "<!-- sc-anchor: sc-f3d1cd -->\nA.\n<!-- sc-anchor: sc-000001 -->\nB.\n",
            "sc-0dead0 2026-08-27 retired for the test\n",
        )
        .expect("synthetic anchor texts")
    }

    /// A valid accept-mode header plus `extra` header lines and `body`.
    fn accept_with(extra: &str, body: &str) -> String {
        format!(
            "//@ anchors: sc-f3d1cd\n//@ tier: fast\n//@ driver: check\n//@ mode: accept\n{extra}\nlet x = 1\n{body}"
        )
    }

    fn errors_of(text: &str) -> Vec<HarnessError> {
        let errs = Fixture::from_source(FILE, text, &index()).expect_err("expected errors");
        for e in &errs {
            assert!(
                e.to_string().contains(FILE),
                "Display must name the fixture: {e}"
            );
        }
        errs
    }

    fn only_error(text: &str) -> HarnessError {
        let errs = errors_of(text);
        assert_eq!(
            errs.len(),
            1,
            "expected one error for {text:?}, got {errs:#?}"
        );
        errs.into_iter().next().unwrap()
    }

    fn assert_shape(text: &str, rule_id: &str) {
        match only_error(text) {
            HarnessError::ShapeViolation { rule, .. } => {
                assert!(
                    rule.starts_with(rule_id),
                    "expected rule {rule_id}, got {rule}"
                );
            }
            other => panic!("expected ShapeViolation {rule_id}, got {other:?}"),
        }
    }

    fn assert_malformed(text: &str, key: &str) {
        match only_error(text) {
            HarnessError::MalformedDirective { why, .. } => {
                assert!(why.contains(key), "why must name `{key}`: {why}");
            }
            other => panic!("{text:?}: expected MalformedDirective, got {other:?}"),
        }
    }

    #[test]
    fn cited_anchors_lists_every_id_with_its_line_unresolved() {
        let text = "// a fixture\n\
                    //@ anchors: sc-f3d1cd, sc-0dead0,sc-999999\n\
                    //@ tier: fast\n\
                    //@ driver: check\n\
                    //@ mode: accept\n\
                    let x = 1\n";
        assert_eq!(
            cited_anchors(text),
            vec![
                (2, "sc-f3d1cd".to_string()),
                (2, "sc-0dead0".to_string()),
                (2, "sc-999999".to_string()),
            ],
            "a tombstoned (sc-0dead0) and a dangling (sc-999999) id are still returned"
        );
        // The same splitter as `parse_anchors`: the typed fixture lists the
        // same ids for the ids that resolve.
        let typed = Fixture::from_source(FILE, &accept_with("", ""), &index()).expect("valid");
        let raw: Vec<String> = cited_anchors(&accept_with("", ""))
            .into_iter()
            .map(|(_, id)| id)
            .collect();
        assert_eq!(raw, typed.anchors);
    }

    #[test]
    fn cited_anchors_of_a_file_with_no_anchors_directive_is_empty() {
        assert!(cited_anchors("//@ tier: fast\nlet x = 1\n").is_empty());
        assert!(cited_anchors("let x = 1\n// anchors: sc-f3d1cd\n").is_empty());
    }

    #[test]
    fn unknown_key_is_rejected_by_name() {
        match only_error(&accept_with("//@ colour: blue", "")) {
            HarnessError::UnknownDirective { key, .. } => assert_eq!(key, "colour"),
            other => panic!("expected UnknownDirective, got {other:?}"),
        }
        let e = only_error(&accept_with("//@ colour: blue", ""));
        assert!(e.to_string().contains("unknown directive"), "{e}");
        assert!(e.to_string().contains("colour"), "{e}");
    }

    #[test]
    fn non_repeatable_key_twice_is_a_duplicate() {
        match only_error(&accept_with("//@ tier: cli", "")) {
            HarnessError::DuplicateDirective { key, line, .. } => {
                assert_eq!((key.as_str(), line), ("tier", 5));
            }
            other => panic!("expected DuplicateDirective, got {other:?}"),
        }
    }

    #[test]
    fn each_required_key_missing_is_reported() {
        let full = [
            "//@ anchors: sc-f3d1cd",
            "//@ tier: fast",
            "//@ driver: check",
            "//@ mode: accept",
        ];
        for (skip, key) in ["anchors", "tier", "driver", "mode"].iter().enumerate() {
            let header: Vec<&str> = full
                .iter()
                .enumerate()
                .filter(|(i, _)| *i != skip)
                .map(|(_, l)| *l)
                .collect();
            let text = format!("{}\nlet x = 1\n", header.join("\n"));
            match only_error(&text) {
                HarnessError::MissingDirective { key: k, .. } => assert_eq!(k, *key),
                other => panic!("expected MissingDirective {key}, got {other:?}"),
            }
        }
    }

    #[test]
    fn closed_set_values_outside_the_set_are_malformed() {
        // A valid reject fixture, so `phase` is in shape and only the bad
        // value can be wrong.
        let base = |key: &str, value: &str| {
            let mut lines = vec![
                ("anchors", "sc-f3d1cd".to_string()),
                ("tier", "fast".to_string()),
                ("driver", "check".to_string()),
                ("mode", "reject".to_string()),
                ("phase", "check".to_string()),
                ("code", "E_FALLBACK_TYPE".to_string()),
            ];
            match lines.iter_mut().find(|(k, _)| *k == key) {
                Some(slot) => slot.1 = value.to_string(),
                None => lines.push(("regime", value.to_string())),
            }
            let header: Vec<String> = lines.iter().map(|(k, v)| format!("//@ {k}: {v}")).collect();
            format!("{}\nlet x = 1\n", header.join("\n"))
        };
        for (key, bad) in [
            ("tier", "slow"),
            ("driver", "compile"),
            ("mode", "maybe"),
            ("phase", "link"),
            ("regime", "approximate"),
        ] {
            assert_malformed(&base(key, bad), key);
        }
        assert!(Tier::parse("cross-driver").is_some());
        assert_eq!(Tier::ALL.len(), 5);
        assert_eq!(Driver::ALL.len(), 6);
        assert_eq!(Mode::ALL.len(), 5);
        assert_eq!(Phase::ALL.len(), 3);
        assert_eq!(Regime::ALL.len(), 2);
        assert_eq!(ExpectedValue::ALL.len(), 3);
        for t in Tier::ALL {
            assert_eq!(Tier::parse(t.as_str()), Some(*t));
        }
    }

    /// Every value serializes to exactly `as_str` and deserializes back.
    fn assert_wire_round_trip<T>(all: &[T], as_str: fn(T) -> &'static str)
    where
        T: Copy + PartialEq + std::fmt::Debug + serde::Serialize + serde::de::DeserializeOwned,
    {
        for v in all {
            let json = serde_json::to_string(v).expect("closed enum serializes");
            assert_eq!(json, format!("\"{}\"", as_str(*v)), "{v:?}");
            let back: T = serde_json::from_str(&json).expect("closed enum deserializes");
            assert_eq!(back, *v);
        }
    }

    #[test]
    fn closed_sets_serialize_as_their_one_spelling() {
        assert_wire_round_trip(Tier::ALL, Tier::as_str);
        assert_wire_round_trip(Driver::ALL, Driver::as_str);
        assert_wire_round_trip(Mode::ALL, Mode::as_str);
        assert_wire_round_trip(Phase::ALL, Phase::as_str);
        assert_wire_round_trip(Regime::ALL, Regime::as_str);
        assert_wire_round_trip(ExpectedValue::ALL, ExpectedValue::as_str);
        assert!(serde_json::from_str::<Tier>("\"warp\"").is_err());
        assert!(serde_json::from_str::<Mode>("\"maybe\"").is_err());
    }

    #[test]
    fn malformed_anchor_lists_are_rejected() {
        for anchors in ["9.2.2", "sc-F3D1CD", "sc-f3d1cd, sc-f3d1cd", ","] {
            let text = format!(
                "//@ anchors: {anchors}\n//@ tier: fast\n//@ driver: check\n//@ mode: accept\nlet x = 1\n"
            );
            assert_malformed(&text, "anchors");
        }
    }

    #[test]
    fn missing_and_tombstoned_anchors_are_unresolved() {
        for (id, kind) in [
            ("sc-abcdef", AnchorProblem::Missing),
            ("sc-0dead0", AnchorProblem::Tombstoned),
        ] {
            let text = format!(
                "//@ anchors: sc-f3d1cd, {id}\n//@ tier: fast\n//@ driver: check\n//@ mode: accept\nlet x = 1\n"
            );
            match only_error(&text) {
                HarnessError::UnresolvedAnchor {
                    anchor, kind: k, ..
                } => {
                    assert_eq!((anchor.as_str(), k), (id, kind));
                }
                other => panic!("expected UnresolvedAnchor, got {other:?}"),
            }
        }
    }

    #[test]
    fn unknown_mnemonics_are_rejected_through_the_bridge() {
        let reject = "//@ anchors: sc-f3d1cd\n//@ tier: fast\n//@ driver: check\n//@ mode: reject\n//@ phase: check\n";
        let text = format!("{reject}//@ code: E_NO_SUCH_MNEMONIC\nlet x = 1\n");
        match only_error(&text) {
            HarnessError::UnknownMnemonic { mnemonic, line, .. } => {
                assert_eq!((mnemonic.as_str(), line), ("E_NO_SUCH_MNEMONIC", 6));
            }
            other => panic!("expected UnknownMnemonic, got {other:?}"),
        }
        let text = format!("{reject}let x = 1 //~ ERROR E_NO_SUCH_MNEMONIC\n");
        match only_error(&text) {
            HarnessError::UnknownMnemonic { mnemonic, line, .. } => {
                assert_eq!((mnemonic.as_str(), line), ("E_NO_SUCH_MNEMONIC", 6));
            }
            other => panic!("expected UnknownMnemonic, got {other:?}"),
        }
    }

    const REJECT_HEAD: &str =
        "//@ anchors: sc-f3d1cd\n//@ tier: fast\n//@ driver: check\n//@ mode: reject\n";
    const VALUE_HEAD: &str =
        "//@ anchors: sc-f3d1cd\n//@ tier: fast\n//@ driver: eval\n//@ mode: value\n";

    #[test]
    fn shape_rules_are_enforced_by_name() {
        assert_shape(
            &format!("{REJECT_HEAD}//@ code: E_FALLBACK_TYPE\nlet x = 1\n"),
            "reject-needs-phase",
        );
        assert_shape(
            &format!("{REJECT_HEAD}//@ phase: check\nlet x = 1\n"),
            "reject-needs-expectation",
        );
        assert_shape(
            &accept_with("//@ code: E_FALLBACK_TYPE", ""),
            "code-only-on-reject",
        );
        assert_shape(&accept_with("//@ phase: check", ""), "phase-only-on-reject");
        assert_shape(
            &format!(
                "{VALUE_HEAD}//@ regime: closed-form\n//@ query: x == true\n//@ phase: eval\nlet x = true\n"
            ),
            "phase-only-on-reject",
        );
        // Accept mode FAILs any observed error and the annotation FAILs if it
        // is not observed, so the fixture could never pass.
        assert_shape(
            &accept_with("", "let y = x //~ ERROR E_FALLBACK_TYPE\n"),
            "error-annotation-only-on-reject",
        );
        assert_shape(
            &format!(
                "{VALUE_HEAD}//@ regime: closed-form\n//@ query: x == true\nlet x = true\n//~ ERROR E_FALLBACK_TYPE\n"
            ),
            "error-annotation-only-on-reject",
        );
        // Controls: a WARN annotation is an accept fixture's to make, and the
        // same ERROR annotation and phase are a reject fixture's.
        Fixture::from_source(
            FILE,
            &accept_with("", "let y = x\n//~ WARN W_SHADOW\n"),
            &index(),
        )
        .expect("a WARN annotation is valid on accept");
        Fixture::from_source(
            FILE,
            &format!("{REJECT_HEAD}//@ phase: check\nlet y = x //~ ERROR E_FALLBACK_TYPE\n"),
            &index(),
        )
        .expect("phase and an ERROR annotation are valid on reject");
        assert_shape(
            &format!("{VALUE_HEAD}//@ query: x == true\nlet x = true\n"),
            "value-needs-regime",
        );
        assert_shape(
            &format!("{VALUE_HEAD}//@ regime: closed-form\nlet x = true\n"),
            "value-needs-query",
        );
        // A Bool/undef expectation is exact, so a value fixture is never
        // iterative, even with the tolerance an iterative regime needs.
        assert_shape(
            &format!(
                "{VALUE_HEAD}//@ regime: iterative\n//@ query: x == true\n//@ tolerance: 1e-6 mm\nlet x = true\n"
            ),
            "value-is-exact",
        );
        assert_shape(
            &accept_with("//@ regime: iterative", ""),
            "iterative-needs-tolerance",
        );
        assert_shape(
            &accept_with("//@ tolerance: 1e-6 mm", ""),
            "tolerance-needs-query",
        );
        assert_shape(
            &accept_with("//@ query: x == true", ""),
            "query-only-on-value",
        );
    }

    #[test]
    fn malformed_values_are_rejected() {
        let value = |extra: &str| {
            format!(
                "{VALUE_HEAD}//@ regime: closed-form\n//@ query: x == true\n{extra}\nlet x = true\n"
            )
        };
        assert_malformed(&value("//@ tolerance: 0.001"), "tolerance");
        assert_malformed(
            &value("//@ tolerance: 1e-6 furlongs_per_fortnight"),
            "tolerance",
        );
        assert_malformed(&value("//@ tolerance: -1 mm"), "tolerance");
        assert_malformed(
            &format!("{VALUE_HEAD}//@ regime: closed-form\n//@ query: x is true\nlet x = true\n"),
            "query",
        );
        assert_malformed(
            &accept_with("//@ deferred: task 6908 pending", ""),
            "deferred",
        );
        assert_malformed(&accept_with("//@ deferred: #69a8 pending", ""), "deferred");
        assert_malformed(&accept_with("//@ feature: Units, units", ""), "feature");
        assert_malformed(&accept_with("//@ annex: tessellation,,ulp", ""), "annex");
    }

    #[test]
    fn a_valid_reject_fixture_resolves_codes_and_annotations() {
        let text = format!(
            "{REJECT_HEAD}//@ phase: check\n//@ code: E_FALLBACK_TYPE\n\nlet a = 1\nlet b = g(a) //~ ERROR E_GEOMETRY_UNBOUNDED\n//~ WARN W_SHADOW\n"
        );
        let f = Fixture::from_source(FILE, &text, &index()).expect("valid reject fixture");
        assert_eq!(f.path, FILE);
        assert_eq!(f.anchors, vec!["sc-f3d1cd".to_string()]);
        assert_eq!(
            (f.tier, f.driver, f.mode),
            (Tier::Fast, Driver::Check, Mode::Reject)
        );
        assert_eq!(f.phase, Some(Phase::Check));
        assert_eq!(f.codes, vec![DiagnosticCode::FallbackType]);
        assert_eq!(
            f.annotations,
            vec![
                Annotation {
                    severity: Severity::Error,
                    code: DiagnosticCode::GeometryUnbounded,
                    bound_line: 9,
                },
                Annotation {
                    severity: Severity::Warning,
                    code: DiagnosticCode::Shadowing,
                    bound_line: 9,
                },
            ]
        );
    }

    #[test]
    fn a_valid_value_fixture_parses() {
        let text = format!(
            "{VALUE_HEAD}//@ regime: closed-form\n//@ query: x == undef\n//@ tolerance: 1e-6 mm\n//@ feature: units, solver-fixpoint\n//@ annex: tessellation\n//@ deferred: #6773 engine-backed eval\nlet x = true and u\n"
        );
        let f = Fixture::from_source(FILE, &text, &index()).expect("valid value fixture");
        assert_eq!(f.regime, Some(Regime::ClosedForm));
        assert_eq!(
            f.query,
            Some(Query {
                name: "x".into(),
                expected: ExpectedValue::Undef,
            })
        );
        let tol = f.tolerance.expect("tolerance");
        assert_eq!((tol.value, tol.unit.as_str()), (1e-6, "mm"));
        assert_eq!(
            f.features,
            vec!["units".to_string(), "solver-fixpoint".to_string()]
        );
        assert_eq!(f.annex, vec!["tessellation".to_string()]);
        assert_eq!(
            f.deferred,
            Some(Deferred {
                task: 6773,
                reason: "engine-backed eval".into()
            })
        );
    }

    #[test]
    fn a_value_query_resolves_its_expectation_through_the_closed_set() {
        for (text, expected) in [
            ("undef", ExpectedValue::Undef),
            ("true", ExpectedValue::True),
            ("false", ExpectedValue::False),
        ] {
            let source = format!(
                "{VALUE_HEAD}//@ regime: closed-form\n//@ query: r == {text}\nlet r = true\n"
            );
            let f = Fixture::from_source(FILE, &source, &index()).expect("valid value fixture");
            assert_eq!(
                f.query,
                Some(Query {
                    name: "r".into(),
                    expected,
                }),
                "{text}"
            );
            assert_eq!(ExpectedValue::parse(text), Some(expected));
        }
    }

    #[test]
    fn a_value_query_outside_the_closed_set_is_malformed_naming_the_set() {
        for bad in ["5mm", "True", "1", "undefined"] {
            let source = format!(
                "{VALUE_HEAD}//@ regime: closed-form\n//@ query: r == {bad}\nlet r = true\n"
            );
            match only_error(&source) {
                HarnessError::MalformedDirective { why, line, .. } => {
                    assert!(why.contains("query"), "why must name `query`: {why}");
                    assert!(why.contains(bad), "why must quote `{bad}`: {why}");
                    assert!(
                        why.contains("undef, true, false"),
                        "why must name the closed set: {why}"
                    );
                    assert_eq!(line, 6);
                }
                other => panic!("{bad}: expected MalformedDirective, got {other:?}"),
            }
        }
    }

    #[test]
    fn independent_errors_are_all_reported() {
        let text = "//@ anchors: sc-abcdef\n//@ colour: blue\n//@ tier: fast\n//@ driver: check\n//@ mode: accept\nlet x = 1\n";
        let errs = errors_of(text);
        assert_eq!(errs.len(), 2, "{errs:#?}");
        assert!(
            errs.iter()
                .any(|e| matches!(e, HarnessError::UnknownDirective { .. }))
        );
        assert!(
            errs.iter()
                .any(|e| matches!(e, HarnessError::UnresolvedAnchor { .. }))
        );
    }

    #[test]
    fn line_grammar_errors_surface_through_the_fixture() {
        let errs = errors_of(&accept_with("", "//@ tier: cli\n"));
        assert!(
            errs.iter()
                .any(|e| matches!(e, HarnessError::MisplacedDirective { .. })),
            "{errs:#?}"
        );
    }
}
