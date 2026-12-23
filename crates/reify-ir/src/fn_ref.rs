#[cfg(test)]
mod tests {
    use super::*;
    use reify_core::{DefRef, ModulePath, Type};

    fn fn_ref(module: &str, name: &str, params: Vec<Type>) -> FnRef {
        FnRef::new(
            DefRef::new(ModulePath::from_dotted(module).unwrap(), name),
            params,
        )
    }

    #[test]
    fn equality_is_structural() {
        assert_eq!(
            fn_ref("a.b", "f", vec![Type::Int]),
            fn_ref("a.b", "f", vec![Type::Int])
        );
        assert_ne!(
            fn_ref("a.b", "f", vec![Type::Int]),
            fn_ref("a.c", "f", vec![Type::Int])
        );
        assert_ne!(
            fn_ref("a.b", "f", vec![Type::Int]),
            fn_ref("a.b", "f", vec![Type::Bool])
        );
    }

    #[test]
    fn content_hash_moves_with_module_name_and_each_param() {
        let base = fn_ref("a", "f", vec![Type::Int, Type::Bool]);
        assert_eq!(
            base.content_hash(),
            fn_ref("a", "f", vec![Type::Int, Type::Bool]).content_hash()
        );
        for other in [
            fn_ref("b", "f", vec![Type::Int, Type::Bool]),
            fn_ref("a", "g", vec![Type::Int, Type::Bool]),
            fn_ref("a", "f", vec![Type::Bool, Type::Bool]),
            fn_ref("a", "f", vec![Type::Int, Type::Int]),
        ] {
            assert_ne!(base.content_hash(), other.content_hash(), "{other:?}");
        }
    }

    #[test]
    fn name_and_display_are_the_bare_name() {
        let r = fn_ref("a.b", "f", vec![Type::Int]);
        assert_eq!(r.name(), "f");
        assert_eq!(format!("{r}"), "f");
    }
}
