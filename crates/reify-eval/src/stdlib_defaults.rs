//! The declared default of a stdlib structure, read from its `.ri` (INV-PD-1
//! C3's default source, ruling R5): a ctor expression compiled against the
//! stdlib and evaluated through a real [`Engine`], never a restated table.
//! The probe engine dispatches no compute node, so a trampoline may call it.

use std::collections::HashMap;
use std::fmt;
use std::sync::{Mutex, OnceLock, PoisonError};

use reify_compiler::stdlib_loader::load_stdlib;
use reify_compiler::{CompiledModule, TopologyTemplate, ValueCellKind};
use reify_core::{Diagnostic, ModulePath, Severity, ValueCellId};
use reify_ir::Value;

use crate::{Engine, SolverPosture};

const PROBE_MODULE: &str = "stdlib_defaults_probe";
const PROBE_STRUCTURE: &str = "StdlibDefaultsProbe";
const PROBE_MEMBER: &str = "value";

/// Why a stdlib ctor expression yielded no value.
#[derive(Debug, Clone)]
pub enum StdlibProbeError {
    UnknownStructure {
        type_name: String,
    },
    Parse {
        ctor_expr: String,
        rendered: Vec<String>,
    },
    Compile {
        ctor_expr: String,
        errors: Vec<Diagnostic>,
    },
    Eval {
        ctor_expr: String,
        errors: Vec<Diagnostic>,
    },
    NoValue {
        ctor_expr: String,
    },
}

impl fmt::Display for StdlibProbeError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let messages = |errors: &[Diagnostic]| {
            errors
                .iter()
                .map(|error| error.message.as_str())
                .collect::<Vec<_>>()
                .join("; ")
        };
        match self {
            Self::UnknownStructure { type_name } => {
                write!(f, "no stdlib module declares a structure {type_name}")
            }
            Self::Parse {
                ctor_expr,
                rendered,
            } => write!(f, "`{ctor_expr}` did not parse: {}", rendered.join("; ")),
            Self::Compile { ctor_expr, errors } => write!(
                f,
                "`{ctor_expr}` did not compile against the stdlib: {}",
                messages(errors)
            ),
            Self::Eval { ctor_expr, errors } => {
                write!(f, "`{ctor_expr}` did not evaluate: {}", messages(errors))
            }
            Self::NoValue { ctor_expr } => write!(f, "`{ctor_expr}` evaluated to no value"),
        }
    }
}

impl std::error::Error for StdlibProbeError {}

/// The value of the stdlib ctor expression `ctor_expr`, for example
/// `ElasticOptions(max_iter: 7)`, in a module importing each of `imports`
/// (dotted, as an `import` line spells them).
pub fn evaluate_stdlib_ctor(ctor_expr: &str, imports: &[&str]) -> Result<Value, StdlibProbeError> {
    let ctor = || ctor_expr.to_string();
    let import_lines: String = imports
        .iter()
        .map(|module| format!("import {module}\n"))
        .collect();
    let source = format!(
        "{import_lines}\nstructure {PROBE_STRUCTURE} {{\n    let {PROBE_MEMBER} = {ctor_expr}\n}}\n"
    );
    let parsed = reify_compiler::parse_with_stdlib(&source, ModulePath::single(PROBE_MODULE));
    if !parsed.errors.is_empty() {
        return Err(StdlibProbeError::Parse {
            ctor_expr: ctor(),
            rendered: parsed.render_errors(&source),
        });
    }
    let compiled = reify_compiler::compile_with_stdlib(&parsed);
    let errors = errors_of(&compiled.diagnostics);
    if !errors.is_empty() {
        return Err(StdlibProbeError::Compile {
            ctor_expr: ctor(),
            errors,
        });
    }
    let result = Engine::new(
        SolverPosture::SolverFree,
        Box::new(reify_constraints::SimpleConstraintChecker),
        None,
    )
    .eval(&compiled);
    let errors = errors_of(&result.diagnostics);
    if !errors.is_empty() {
        return Err(StdlibProbeError::Eval {
            ctor_expr: ctor(),
            errors,
        });
    }
    result
        .values
        .get(&ValueCellId::new(PROBE_STRUCTURE, PROBE_MEMBER))
        .cloned()
        .ok_or_else(|| StdlibProbeError::NoValue { ctor_expr: ctor() })
}

/// The zero-arg ctor of the stdlib structure `type_name`: every field holds
/// its `.ri`-declared default, and a param declared without one is absent.
/// Cached per process.
pub fn declared_default_instance(type_name: &str) -> Result<Value, StdlibProbeError> {
    static DEFAULTS: OnceLock<Mutex<HashMap<String, Value>>> = OnceLock::new();
    let cache = DEFAULTS.get_or_init(Default::default);
    let cached = cache
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .get(type_name)
        .cloned();
    if let Some(value) = cached {
        return Ok(value);
    }
    let (module, _) = stdlib_structure(type_name)?;
    let value = evaluate_stdlib_ctor(&format!("{type_name}()"), &[&module.path.to_dotted()])?;
    cache
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .insert(type_name.to_string(), value.clone());
    Ok(value)
}

/// The `param` names the stdlib structure `type_name` declares, with or
/// without a default.
pub fn declared_params(type_name: &str) -> Result<Vec<&'static str>, StdlibProbeError> {
    let (_, template) = stdlib_structure(type_name)?;
    Ok(template
        .value_cells
        .iter()
        .filter(|cell| matches!(cell.kind, ValueCellKind::Param))
        .map(|cell| cell.id.member.as_str())
        .collect())
}

/// The stdlib module declaring the structure `type_name`, and its template.
fn stdlib_structure(
    type_name: &str,
) -> Result<(&'static CompiledModule, &'static TopologyTemplate), StdlibProbeError> {
    load_stdlib()
        .iter()
        .find_map(|module| {
            module
                .templates
                .iter()
                .find(|template| template.name == type_name)
                .map(|template| (module, template))
        })
        .ok_or_else(|| StdlibProbeError::UnknownStructure {
            type_name: type_name.to_string(),
        })
}

fn errors_of(diagnostics: &[Diagnostic]) -> Vec<Diagnostic> {
    diagnostics
        .iter()
        .filter(|diagnostic| diagnostic.severity == Severity::Error)
        .cloned()
        .collect()
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;

    use reify_compiler::ValueCellKind;
    use reify_compiler::stdlib_loader::load_stdlib;
    use reify_ir::{PersistentMap, Value, value_to_ri_literal};

    use super::*;

    const ELASTIC: &str = "ElasticOptions";
    const LITERAL_IMPORTS: &[&str] = &["std.si_units", "std.solver.elastic"];

    /// The `param` members of the stdlib template `type_name`, read straight
    /// from the compiled stdlib.
    fn template_params(type_name: &str) -> BTreeSet<String> {
        load_stdlib()
            .iter()
            .flat_map(|module| &module.templates)
            .filter(|template| template.name == type_name)
            .flat_map(|template| &template.value_cells)
            .filter(|cell| matches!(cell.kind, ValueCellKind::Param))
            .map(|cell| cell.id.member.clone())
            .collect()
    }

    fn fields(value: &Value) -> &PersistentMap<String, Value> {
        match value {
            Value::StructureInstance(data) => &data.fields,
            other => panic!("expected a StructureInstance, got {other:?}"),
        }
    }

    fn user_fields(value: &Value) -> impl Iterator<Item = (&String, &Value)> {
        fields(value)
            .iter()
            .filter(|(name, _)| !name.starts_with("@@"))
    }

    #[test]
    fn the_default_instance_carries_every_declared_param() {
        let defaults = declared_default_instance(ELASTIC).unwrap();
        let Value::StructureInstance(data) = &defaults else {
            panic!("{ELASTIC}() must evaluate to a structure, got {defaults:?}");
        };
        assert_eq!(data.type_name, ELASTIC);
        let params = template_params(ELASTIC);
        assert!(!params.is_empty(), "no {ELASTIC} template in the stdlib");
        let carried: BTreeSet<String> = user_fields(&defaults).map(|(k, _)| k.clone()).collect();
        assert_eq!(carried, params);
    }

    #[test]
    fn declared_params_are_the_template_params() {
        for type_name in [ELASTIC, "ModalOptions"] {
            let declared: BTreeSet<String> = declared_params(type_name)
                .unwrap()
                .into_iter()
                .map(String::from)
                .collect();
            assert_eq!(declared, template_params(type_name), "{type_name}");
        }
    }

    #[test]
    fn each_default_is_what_spelling_it_in_the_ctor_gives() {
        let defaults = declared_default_instance(ELASTIC).unwrap();
        let mut checked = 0;
        for (param, value) in user_fields(&defaults) {
            let Ok(literal) = value_to_ri_literal(value) else {
                continue;
            };
            let ctor = format!("{ELASTIC}({param}: {literal})");
            let spelled = evaluate_stdlib_ctor(&ctor, LITERAL_IMPORTS)
                .unwrap_or_else(|err| panic!("{ctor}: {err}"));
            assert_eq!(fields(&spelled).get(param), Some(value), "{ctor}");
            checked += 1;
        }
        assert!(checked > 0, "no {ELASTIC} default rendered as a literal");
    }

    #[test]
    fn a_defaultless_param_is_absent_from_the_default_instance() {
        let modal = declared_default_instance("ModalOptions").unwrap();
        assert!(
            declared_params("ModalOptions")
                .unwrap()
                .contains(&"damping")
        );
        assert!(fields(&modal).get("damping").is_none(), "{modal:?}");
    }

    #[test]
    fn a_repeated_request_returns_an_equal_instance() {
        assert_eq!(
            declared_default_instance(ELASTIC).unwrap(),
            declared_default_instance(ELASTIC).unwrap()
        );
    }

    #[test]
    fn an_unknown_structure_is_an_error_naming_it() {
        let err = declared_default_instance("NoSuchStructure").unwrap_err();
        assert!(err.to_string().contains("NoSuchStructure"), "{err}");
        let err = declared_params("NoSuchStructure").unwrap_err();
        assert!(err.to_string().contains("NoSuchStructure"), "{err}");
    }

    #[test]
    fn a_ctor_expression_evaluates_with_its_arguments() {
        let value =
            evaluate_stdlib_ctor("ElasticOptions(max_iter: 7)", &["std.solver.elastic"]).unwrap();
        assert_eq!(fields(&value).get("max_iter"), Some(&Value::Int(7)));
    }

    #[test]
    fn a_ctor_expression_that_does_not_compile_carries_its_compile_errors() {
        let ctor = "ElasticOptions(nope: 1)";
        let err = evaluate_stdlib_ctor(ctor, &["std.solver.elastic"]).unwrap_err();
        let StdlibProbeError::Compile { errors, .. } = &err else {
            panic!("expected a compile error, got {err}");
        };
        assert!(!errors.is_empty());
        let shown = err.to_string();
        assert!(shown.contains(ctor), "{shown}");
        for error in errors {
            assert!(shown.contains(&error.message), "{shown}");
        }
    }
}
