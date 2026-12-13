//! INV-PD-1's C1 declaration and its C2/C3 check: each `@optimized` trampoline
//! states, per options structure it reads, which params it honors, which it
//! ignores (and the task owning each), and which have no effect on it, and
//! [`HonoredSetDeclaration::check`] turns a caller's departure from a declared
//! default into a coded diagnostic instead of a silently dropped param. PRD:
//! `docs/prds/v0_6/trampoline-param-drop-closure.md` §4 (C1–C3).

use std::collections::BTreeSet;
use std::fmt;

use reify_core::{Diagnostic, DiagnosticCode};

use crate::value::{StructureInstanceData, Value};

/// What one trampoline does with every param of one options structure.
///
/// Written as a `#[rustfmt::skip]` `const` literal, one entry per line,
/// beside the trampoline's extraction code (PRD §12.1/§12.2). Its sets hold
/// for the trampoline as a whole: there is no overload or path axis.
#[derive(Debug, Clone, Copy)]
pub struct HonoredSetDeclaration {
    /// The `@optimized` target id, e.g. `solver::elastic_static`.
    pub trampoline: &'static str,
    pub structure: &'static str,
    pub honored: &'static [&'static str],
    pub ignored: &'static [IgnoredParam],
    pub not_applicable: &'static [InapplicableParam],
}

/// A declared param the trampoline does not apply yet; `owner` is the task
/// number that will.
#[derive(Debug, Clone, Copy)]
pub struct IgnoredParam {
    pub param: &'static str,
    pub owner: u32,
}

/// A declared param that cannot affect this trampoline's result.
#[derive(Debug, Clone, Copy)]
pub struct InapplicableParam {
    pub param: &'static str,
    pub reason: &'static str,
}

/// C2's Error: an ignored param set off its declared default.
#[derive(Debug, Clone, PartialEq)]
pub struct ParamNotHonored {
    pub trampoline: &'static str,
    pub structure: &'static str,
    pub param: &'static str,
    pub value: Value,
    /// `None` when the structure declares no default for `param`.
    pub default: Option<Value>,
    pub owner: u32,
}

/// C2's Warning: a not-applicable param set off its declared default.
#[derive(Debug, Clone, PartialEq)]
pub struct ParamNotApplicable {
    pub trampoline: &'static str,
    pub structure: &'static str,
    pub param: &'static str,
    pub value: Value,
    pub reason: &'static str,
}

/// C1 invariant 1 broken: the declaration's three sets are not a partition of
/// the structure's params.
#[derive(Debug, Clone, PartialEq)]
pub struct HonoredSetPartitionError {
    pub trampoline: &'static str,
    pub structure: &'static str,
    /// Params listed in more than one of honored / ignored / not_applicable.
    pub overlapping: Vec<String>,
    /// Structure params the declaration does not list.
    pub missing: Vec<String>,
    /// Declared params the structure does not have.
    pub stale: Vec<String>,
}

impl HonoredSetDeclaration {
    /// C2/C3: the first ignored param (in declaration order) departing from
    /// its declared default is `Err`; otherwise every departing
    /// not-applicable param is returned as a warning.
    pub fn check(
        &self,
        actual: &StructureInstanceData,
        defaults: &StructureInstanceData,
    ) -> Result<Vec<ParamNotApplicable>, Box<ParamNotHonored>> {
        let departure = |param: &str| {
            let value = actual.fields.get(param);
            let default = defaults.fields.get(param);
            value
                .filter(|_| departs_from_default(value, default))
                .map(|value| (value.clone(), default.cloned()))
        };
        for ignored in self.ignored {
            if let Some((value, default)) = departure(ignored.param) {
                return Err(Box::new(ParamNotHonored {
                    trampoline: self.trampoline,
                    structure: self.structure,
                    param: ignored.param,
                    value,
                    default,
                    owner: ignored.owner,
                }));
            }
        }
        Ok(self
            .not_applicable
            .iter()
            .filter_map(|na| {
                let (value, _) = departure(na.param)?;
                Some(ParamNotApplicable {
                    trampoline: self.trampoline,
                    structure: self.structure,
                    param: na.param,
                    value,
                    reason: na.reason,
                })
            })
            .collect())
    }

    /// C1 invariant 1: honored, ignored and not_applicable are disjoint and
    /// their union equals `declared_params`.
    // G-allow: consumed by each declaration's partition test via reify-eval's stdlib_inputs::test_support::assert_partitions_its_structure, and by the PDROP gate's redundant check (#7085)
    pub fn check_partition(
        &self,
        declared_params: &[&str],
    ) -> Result<(), HonoredSetPartitionError> {
        let listed: Vec<&str> = self
            .honored
            .iter()
            .copied()
            .chain(self.ignored.iter().map(|p| p.param))
            .chain(self.not_applicable.iter().map(|p| p.param))
            .collect();
        let mut seen = BTreeSet::new();
        let overlapping: BTreeSet<&str> = listed
            .iter()
            .copied()
            .filter(|p| !seen.insert(*p))
            .collect();
        let declared: BTreeSet<&str> = declared_params.iter().copied().collect();
        let names = |set: BTreeSet<&str>| set.into_iter().map(str::to_string).collect::<Vec<_>>();
        let error = HonoredSetPartitionError {
            trampoline: self.trampoline,
            structure: self.structure,
            overlapping: names(overlapping),
            missing: names(declared.difference(&seen).copied().collect()),
            stale: names(seen.difference(&declared).copied().collect()),
        };
        if error.overlapping.is_empty() && error.missing.is_empty() && error.stale.is_empty() {
            Ok(())
        } else {
            Err(error)
        }
    }
}

/// C3: present, resolved, and not the declared value. A numeric pair is the
/// same value when dimension and magnitude agree, whichever of Int / Real /
/// Scalar spells it.
fn departs_from_default(actual: Option<&Value>, default: Option<&Value>) -> bool {
    match (actual, default) {
        (None | Some(Value::Undef), _) => false,
        (Some(_), None) => true,
        (Some(actual), Some(default)) => !same_declared_value(actual, default),
    }
}

fn same_declared_value(a: &Value, b: &Value) -> bool {
    match (a, b) {
        (Value::Option(Some(a)), Value::Option(Some(b))) => same_declared_value(a, b),
        _ => match (a.as_f64(), b.as_f64()) {
            (Some(x), Some(y)) => a.dimension() == b.dimension() && x == y,
            _ => a == b,
        },
    }
}

impl ParamNotHonored {
    pub fn to_error(&self) -> Diagnostic {
        Diagnostic::error(self.to_string()).with_code(DiagnosticCode::ParamNotHonored)
    }
}

impl fmt::Display for ParamNotHonored {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let Self {
            trampoline,
            structure,
            param,
            value,
            default,
            owner,
        } = self;
        write!(
            f,
            "E_PARAM_NOT_HONORED: {structure}.{param} = {value} is declared but not yet \
             honored by {trampoline} ("
        )?;
        match default {
            Some(default) => write!(f, "declared default {default}")?,
            None => f.write_str("it declares no default")?,
        }
        write!(f, "); honoring it is owned by #{owner}")
    }
}

impl ParamNotApplicable {
    pub fn to_warning(&self) -> Diagnostic {
        let Self {
            trampoline,
            structure,
            param,
            value,
            reason,
        } = self;
        Diagnostic::warning(format!(
            "W_PARAM_NOT_APPLICABLE: {structure}.{param} = {value} has no effect on \
             {trampoline}: {reason}"
        ))
        .with_code(DiagnosticCode::ParamNotApplicable)
    }
}

impl fmt::Display for HonoredSetPartitionError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "the {} honored-set declaration for {} is not a partition of its params:",
            self.trampoline, self.structure
        )?;
        for (label, params) in [
            ("listed in more than one set", &self.overlapping),
            ("not declared", &self.missing),
            ("not params of the structure", &self.stale),
        ] {
            if !params.is_empty() {
                write!(f, " {label}: [{}];", params.join(", "))?;
            }
        }
        Ok(())
    }
}

impl std::error::Error for HonoredSetPartitionError {}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::value::{StructureInstanceData, Value};
    use reify_core::{DiagnosticCode, DimensionVector, Severity};

    const DECL: HonoredSetDeclaration = HonoredSetDeclaration {
        trampoline: "solver::opts_target",
        structure: "Opts",
        honored: &["a"],
        ignored: &[
            IgnoredParam {
                param: "b",
                owner: 1234,
            },
            IgnoredParam {
                param: "c",
                owner: 5678,
            },
        ],
        not_applicable: &[InapplicableParam {
            param: "d",
            reason: "meaningless in a lumped model",
        }],
    };

    fn opts(fields: &[(&str, Value)]) -> StructureInstanceData {
        StructureInstanceData::registry_free(
            "Opts",
            fields
                .iter()
                .map(|(k, v)| (k.to_string(), v.clone()))
                .collect(),
        )
    }

    const DEFAULT_FIELDS: [(&str, Value); 4] = [
        ("a", Value::Int(1)),
        ("b", Value::Int(1)),
        ("c", Value::Bool(false)),
        ("d", Value::Real(0.5)),
    ];

    fn defaults() -> StructureInstanceData {
        opts(&DEFAULT_FIELDS)
    }

    /// The defaults instance with `overrides` replacing (or adding) fields.
    fn actual(overrides: &[(&str, Value)]) -> StructureInstanceData {
        let mut data = defaults();
        for (k, v) in overrides {
            data.fields.insert(k.to_string(), v.clone());
        }
        data
    }

    fn without(field: &str) -> StructureInstanceData {
        let mut data = defaults();
        data.fields.remove(&field.to_string());
        data
    }

    fn scalar(si_value: f64, dimension: DimensionVector) -> Value {
        Value::Scalar {
            si_value,
            dimension,
        }
    }

    fn some(v: Value) -> Value {
        Value::Option(Some(Box::new(v)))
    }

    fn b_fires(actual_b: Value, default_b: Value) -> bool {
        let defaults = actual(&[("b", default_b)]);
        DECL.check(&actual_with_b(actual_b), &defaults).is_err()
    }

    fn actual_with_b(b: Value) -> StructureInstanceData {
        actual(&[("b", b)])
    }

    // ── check() ──────────────────────────────────────────────────────────

    #[test]
    fn every_param_at_its_default_is_silent() {
        assert_eq!(DECL.check(&defaults(), &defaults()), Ok(vec![]));
    }

    #[test]
    fn an_ignored_param_off_its_default_is_not_honored() {
        let err = DECL
            .check(&actual(&[("b", Value::Int(7))]), &defaults())
            .unwrap_err();
        assert_eq!(
            *err,
            ParamNotHonored {
                trampoline: DECL.trampoline,
                structure: "Opts",
                param: "b",
                value: Value::Int(7),
                default: Some(Value::Int(1)),
                owner: 1234,
            }
        );
    }

    #[test]
    fn the_first_departing_ignored_param_in_declaration_order_is_reported() {
        let both = actual(&[("c", Value::Bool(true)), ("b", Value::Int(7))]);
        assert_eq!(DECL.check(&both, &defaults()).unwrap_err().param, "b");
    }

    #[test]
    fn an_inapplicable_param_off_its_default_warns() {
        let warnings = DECL
            .check(&actual(&[("d", Value::Real(2.0))]), &defaults())
            .unwrap();
        assert_eq!(warnings.len(), 1);
        assert_eq!(warnings[0].param, "d");
        assert_eq!(warnings[0].value, Value::Real(2.0));
        assert_eq!(warnings[0].reason, "meaningless in a lumped model");
    }

    #[test]
    fn numeric_spellings_of_the_default_are_silent_but_a_dimension_change_fires() {
        assert!(!b_fires(Value::Int(1), Value::Real(1.0)));
        assert!(!b_fires(
            Value::Int(1),
            scalar(1.0, DimensionVector::DIMENSIONLESS)
        ));
        assert!(b_fires(scalar(1.0, DimensionVector::LENGTH), Value::Int(1)));
    }

    #[test]
    fn option_some_compares_its_payload() {
        assert!(!b_fires(some(Value::Int(1)), some(Value::Real(1.0))));
        assert!(b_fires(some(Value::Int(1)), Value::Option(None)));
    }

    #[test]
    fn an_absent_or_undef_field_is_silent() {
        assert_eq!(DECL.check(&without("b"), &defaults()), Ok(vec![]));
        assert_eq!(
            DECL.check(&actual_with_b(Value::Undef), &defaults()),
            Ok(vec![])
        );
    }

    #[test]
    fn a_defaultless_param_fires_on_presence() {
        let err = DECL.check(&defaults(), &without("b")).unwrap_err();
        assert_eq!(err.param, "b");
        assert_eq!(err.default, None);
    }

    #[test]
    fn an_honored_param_off_its_default_never_fires() {
        assert_eq!(
            DECL.check(&actual(&[("a", Value::Int(99))]), &defaults()),
            Ok(vec![])
        );
    }

    // ── diagnostics ──────────────────────────────────────────────────────

    #[test]
    fn not_honored_is_a_coded_error_naming_struct_param_value_trampoline_and_owner() {
        let err = DECL
            .check(&actual(&[("b", Value::Int(7))]), &defaults())
            .unwrap_err();
        let d = err.to_error();
        assert_eq!(d.severity, Severity::Error);
        assert_eq!(d.code, Some(DiagnosticCode::ParamNotHonored));
        for needle in [
            "E_PARAM_NOT_HONORED",
            "Opts.b = 7",
            DECL.trampoline,
            "#1234",
        ] {
            assert!(
                d.message.contains(needle),
                "{needle:?} missing from {:?}",
                d.message
            );
        }
        assert_eq!(err.to_string(), d.message);
    }

    #[test]
    fn not_honored_for_a_defaultless_param_says_it_declares_none() {
        let d = DECL
            .check(&defaults(), &without("b"))
            .unwrap_err()
            .to_error();
        assert!(
            d.message.contains("it declares no default"),
            "{:?}",
            d.message
        );
    }

    #[test]
    fn not_applicable_is_a_coded_warning_naming_struct_param_trampoline_and_reason() {
        let warnings = DECL
            .check(&actual(&[("d", Value::Real(2.0))]), &defaults())
            .unwrap();
        let d = warnings[0].to_warning();
        assert_eq!(d.severity, Severity::Warning);
        assert_eq!(d.code, Some(DiagnosticCode::ParamNotApplicable));
        for needle in [
            "W_PARAM_NOT_APPLICABLE",
            "Opts.d = 2",
            DECL.trampoline,
            "meaningless in a lumped model",
        ] {
            assert!(
                d.message.contains(needle),
                "{needle:?} missing from {:?}",
                d.message
            );
        }
    }

    // ── check_partition() ────────────────────────────────────────────────

    #[test]
    fn a_declaration_covering_exactly_the_params_partitions_them() {
        assert_eq!(DECL.check_partition(&["a", "b", "c", "d"]), Ok(()));
        assert_eq!(DECL.check_partition(&["d", "c", "b", "a"]), Ok(()));
    }

    #[test]
    fn an_undeclared_structure_param_is_missing() {
        let err = DECL
            .check_partition(&["a", "b", "c", "d", "e"])
            .unwrap_err();
        assert_eq!(err.missing, vec!["e".to_string()]);
        assert!(
            err.overlapping.is_empty() && err.stale.is_empty(),
            "{err:?}"
        );
    }

    #[test]
    fn a_declared_param_the_structure_lacks_is_stale() {
        let err = DECL.check_partition(&["a", "b", "d"]).unwrap_err();
        assert_eq!(err.stale, vec!["c".to_string()]);
        assert!(
            err.overlapping.is_empty() && err.missing.is_empty(),
            "{err:?}"
        );
    }

    #[test]
    fn a_param_in_two_sets_is_overlapping() {
        const TWICE: HonoredSetDeclaration = HonoredSetDeclaration {
            honored: &["a"],
            ignored: &[IgnoredParam {
                param: "a",
                owner: 1,
            }],
            not_applicable: &[],
            ..DECL
        };
        let err = TWICE.check_partition(&["a"]).unwrap_err();
        assert_eq!(err.overlapping, vec!["a".to_string()]);
    }

    #[test]
    fn the_partition_error_names_every_offending_param() {
        const BROKEN: HonoredSetDeclaration = HonoredSetDeclaration {
            honored: &["twice_p", "kept_p"],
            ignored: &[
                IgnoredParam {
                    param: "twice_p",
                    owner: 1,
                },
                IgnoredParam {
                    param: "stale_p",
                    owner: 2,
                },
            ],
            not_applicable: &[],
            ..DECL
        };
        let err = BROKEN
            .check_partition(&["twice_p", "kept_p", "missing_p"])
            .unwrap_err();
        let shown = err.to_string();
        for needle in ["twice_p", "missing_p", "stale_p", "Opts"] {
            assert!(shown.contains(needle), "{needle:?} missing from {shown:?}");
        }
    }
}
