//! The `#precision` a definition is given (docs/prds/geometry-on-the-core.md
//! D9, D10): its module's, the first well-formed module-level pragma the
//! existing compile stores, and its own, the first well-formed one its body
//! writes, read by the same parse.

#[cfg(test)]
mod tests {
    use std::path::Path;

    use reify_core::{DefinitionName, PathName, Severity};

    use super::PrecisionLength;
    use crate::{Definition, SourceOutput, compile_entry};

    fn accepted(source: &str) -> SourceOutput {
        let output = compile_entry(Path::new("precision.ri"), source)
            .unwrap_or_else(|refusal| panic!("the source was refused: {refusal:?}\n{source}"));
        let errors: Vec<_> = output
            .diagnostics
            .iter()
            .filter(|d| d.severity == Severity::Error)
            .collect();
        assert!(errors.is_empty(), "the source has errors: {errors:#?}");
        output
    }

    fn definition<'o>(output: &'o SourceOutput, name: &str) -> &'o Definition {
        let name = DefinitionName::new(None, PathName::new(name).expect("an identifier"));
        output
            .definitions
            .get(&name)
            .unwrap_or_else(|| panic!("the source defines {name:?}"))
    }

    fn metres(si: f64) -> Option<PrecisionLength> {
        Some(PrecisionLength::from_metres(si))
    }

    /// The first well-formed module-level `#precision` gives every
    /// definition of the module its class, in SI, compared exactly; a block
    /// with none of its own has no own class.
    #[test]
    fn a_module_s_precision_is_its_definitions_module_class() {
        let output = accepted(
            "#precision(0.05mm)\n\
             structure def Leaf { param w : Length = 1mm }\n\
             purpose thin(subject : Structure) { constraint subject.w < 4mm }\n",
        );
        for name in ["Leaf", "thin"] {
            let leaf = definition(&output, name);
            assert_eq!(leaf.module_precision, metres(5e-5), "{name}");
            assert_eq!(leaf.own_precision, None, "{name}");
        }
    }

    /// A module with no `#precision` gives no module class.
    #[test]
    fn a_module_with_no_precision_gives_none() {
        let output = accepted("structure def Leaf { param w : Length = 1mm }\n");
        let leaf = definition(&output, "Leaf");
        assert_eq!(leaf.module_precision, None);
        assert_eq!(leaf.own_precision, None);
    }

    /// A block-level `#precision` gives that definition, a structure's or a
    /// purpose's, its own class, beside its module's; another definition
    /// of the module has none of its own.
    #[test]
    fn a_block_level_precision_is_its_definitions_own_class() {
        let output = accepted(
            "#precision(0.05mm)\n\
             structure def Fine { #precision(0.5mm)  param w : Length = 1mm }\n\
             structure def Leaf { param w : Length = 1mm }\n\
             purpose thin(subject : Structure) { #precision(2mm)  constraint subject.w < 4mm }\n",
        );
        let fine = definition(&output, "Fine");
        assert_eq!(fine.own_precision, metres(5e-4));
        assert_eq!(fine.module_precision, metres(5e-5));
        assert_eq!(definition(&output, "thin").own_precision, metres(2e-3));
        assert_eq!(definition(&output, "Leaf").own_precision, None);
    }

    /// A block-level `#precision` is read by the rule the module level
    /// uses: a malformed one is ignored and does not take the first slot,
    /// and a second well-formed one is ignored.
    #[test]
    fn a_malformed_or_second_block_level_precision_is_ignored_as_at_module_level() {
        let output = accepted(
            "structure def A { #precision(0.5s)  #precision(0.2mm)  param w : Length = 1mm }\n\
             structure def B { #precision(0.5mm)  #precision(0.2mm)  param w : Length = 1mm }\n\
             structure def C { #precision(0m)  #precision(float64)  param w : Length = 1mm }\n",
        );
        assert_eq!(definition(&output, "A").own_precision, metres(2e-4));
        assert_eq!(definition(&output, "B").own_precision, metres(5e-4));
        assert_eq!(definition(&output, "C").own_precision, None);
    }

    /// A class is equal by bits, and keeps the length it is given.
    #[test]
    fn a_class_is_equal_by_bits() {
        let a = PrecisionLength::from_metres(1e-4);
        assert_eq!(a, PrecisionLength::from_metres(1e-4));
        assert_ne!(a, PrecisionLength::from_metres(1e-4 + f64::EPSILON * 1e-4));
        assert_eq!(a.metres().to_bits(), 1e-4_f64.to_bits());
    }
}
