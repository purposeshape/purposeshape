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
        fields(value).iter().filter(|(name, _)| !name.starts_with("@@"))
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
        assert!(declared_params("ModalOptions").unwrap().contains(&"damping"));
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
        let value = evaluate_stdlib_ctor("ElasticOptions(max_iter: 7)", &["std.solver.elastic"])
            .unwrap();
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
