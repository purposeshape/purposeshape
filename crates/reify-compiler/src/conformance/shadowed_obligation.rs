//! The obligation-aware conformance diagnostic (PRD
//! `docs/prds/v0_6/enum-shadow-coherence.md` §5 C2), and the one home of its
//! policy (§5 C4).
//!
//! A trait compiled by another module (a prelude or imported trait) fixed its
//! member types outside this module's enum shadow scope, so a member typed by
//! structure `N` stays `Type::StructureRef(N)`. When this module declares its
//! own `enum N`, every `N` it writes lowers to `Type::Enum(N)`, and no
//! conformer can meet that obligation without renaming the enum. Conformance
//! reports it as one [`DiagnosticCode::ShadowedNameTraitObligation`] Error per
//! (structure, member), in place of the generic mismatch or missing-member
//! diagnostic.
//!
//! #5503 landed same-kind declaration errors only, so this cross-kind case (a
//! local enum over a prelude structure) stays reachable. Folding it into
//! `name_env` waits on #5920 (type vs value kind priority). The shadow set it
//! reads already comes from `name_env::enums_shadowing_templates` (introduced
//! by #5969), which admits imported user enums.

use reify_ast::Declaration;
use reify_core::{Diagnostic, DiagnosticCode, DiagnosticLabel, SourceSpan, Type};

use crate::entity_def_ref::EntityDefRef;
use crate::name_env::Bindings;
use crate::type_resolution::ResolutionCtx;
use crate::types::TopologyTemplate;

/// The structure name `declared` obliges a conformer to write, when this
/// module's enum shadow (`rctx`'s) makes that name unwritable.
///
/// Top-level `StructureRef` only: every type lowered in this module's compile
/// already sees the shadow, so a shadowed name survives as a `StructureRef`
/// only in an obligation another compile fixed.
pub(crate) fn shadowed_structure_name<'t>(
    declared: &'t Type,
    rctx: &ResolutionCtx,
) -> Option<&'t str> {
    match declared {
        Type::StructureRef(name) if rctx.is_shadowing_enum_name(name) => Some(name),
        _ => None,
    }
}

/// Where a shadowed name comes from: the module's own declarations hold the
/// shadowing enum, the prelude the shadowed structure. Read only when an
/// obligation error is reported.
pub(crate) struct ObligationProvenance<'a> {
    declarations: &'a [Declaration],
    /// The templates the module's tier binds, with each winner's origin: the
    /// module env's `tier_templates`.
    prelude_templates: &'a Bindings<'a, TopologyTemplate>,
}

impl<'a> ObligationProvenance<'a> {
    pub(crate) fn new(
        declarations: &'a [Declaration],
        prelude_templates: &'a Bindings<'a, TopologyTemplate>,
    ) -> Self {
        Self {
            declarations,
            prelude_templates,
        }
    }

    /// The error for `structure`'s conformance to `trait_name`, whose member
    /// `member` must have the structure type `shadowed`.
    pub(crate) fn obligation_error(
        &self,
        structure: &EntityDefRef<'_>,
        trait_name: &str,
        member: &str,
        shadowed: &str,
    ) -> Diagnostic {
        let origin = match self.declaring_module(shadowed) {
            Some(module) => format!("from module '{module}'"),
            None => "declared outside this module".to_string(),
        };
        let diagnostic = Diagnostic::error(format!(
            "structure '{structure}' cannot conform to trait '{trait_name}': member \
             '{member}' must have structure type '{shadowed}' {origin}, but enum \
             '{shadowed}' declared in this module shadows that name; rename the local enum",
            structure = structure.name,
        ))
        .with_code(DiagnosticCode::ShadowedNameTraitObligation)
        .with_label(DiagnosticLabel::new(
            structure.span,
            format!("conformance to '{trait_name}' requires structure '{shadowed}'"),
        ));
        match self.enum_span(shadowed) {
            Some(span) => diagnostic.with_label(DiagnosticLabel::new(
                span,
                format!("this enum shadows structure '{shadowed}'"),
            )),
            None => diagnostic,
        }
    }

    /// The span of this module's first `enum name` declaration.
    fn enum_span(&self, name: &str) -> Option<SourceSpan> {
        self.declarations
            .iter()
            .find_map(|declaration| match declaration {
                Declaration::Enum(e) if e.name == name => Some(e.span),
                _ => None,
            })
    }

    /// The dotted path of the prelude module whose template wins `name`.
    ///
    /// This is the winner in THIS module's prelude, not the structure the trait
    /// froze in its own compile: when an imported user module and std both
    /// declare `structure def N`, the Import tier outranks Stdlib, and a std
    /// trait's obligation is reported as coming from the import. Resolving `N`
    /// from the declaring trait's home module fixes that, and belongs to the
    /// `name_env` fold the module doc names.
    fn declaring_module(&self, name: &str) -> Option<String> {
        self.prelude_templates
            .winning_candidates()
            .iter()
            .find(|candidate| candidate.definition.name == name)
            .and_then(|candidate| candidate.origin.module())
            .map(|path| path.to_dotted())
    }
}

#[cfg(test)]
mod tests {
    use std::collections::HashSet;

    use reify_core::{DefRef, ModulePath};

    use super::*;
    use crate::compile_builder::module_env::{ModuleEnv, OwnDefinitions};
    use crate::type_resolution::{EnumShadow, ResolutionCtx};

    fn shadowing(names: &[&str]) -> EnumShadow {
        let test = ModulePath::single("test");
        let enums = names
            .iter()
            .map(|n| ((*n).to_string(), DefRef::new(test.clone(), *n)))
            .collect();
        EnumShadow::new(enums, HashSet::new())
    }

    fn structure_ref(name: &str) -> Type {
        Type::StructureRef(name.to_string())
    }

    fn conformer(span: SourceSpan) -> EntityDefRef<'static> {
        EntityDefRef {
            name: "S",
            doc: None,
            is_pub: false,
            type_params: &[],
            trait_bounds: &[],
            members: &[],
            annotations: &[],
            pragmas: &[],
            span,
        }
    }

    fn parsed(path: &str, source: &str) -> reify_ast::ParsedModule {
        let parsed = reify_syntax::parse(source, ModulePath::single(path));
        assert!(
            parsed.errors.is_empty(),
            "fixture must parse: {:?}",
            parsed.errors
        );
        parsed
    }

    #[test]
    fn only_a_top_level_structure_ref_to_a_shadowed_name_is_an_obligation_collision() {
        let shadow = shadowing(&["N"]);
        let rctx = ResolutionCtx::empty().with_enum_shadow(&shadow);
        assert_eq!(
            shadowed_structure_name(&structure_ref("N"), &rctx),
            Some("N")
        );
        for not_a_collision in [
            structure_ref("M"),
            reify_test_support::test_enum_type("N"),
            Type::Applied {
                name: "N".to_string(),
                args: vec![Type::length()],
            },
        ] {
            assert_eq!(
                shadowed_structure_name(&not_a_collision, &rctx),
                None,
                "{not_a_collision:?} must not be an obligation collision"
            );
        }
    }

    #[test]
    fn no_structure_ref_is_a_collision_without_a_shadow() {
        assert_eq!(
            shadowed_structure_name(&structure_ref("N"), &ResolutionCtx::empty()),
            None
        );
    }

    /// No prelude declares `N` and no local enum is found (an enum the shadow set
    /// holds from outside this module's declarations): the message says where `N`
    /// is not, and the one label marks the conformer.
    #[test]
    fn unknown_provenance_names_no_module_and_labels_only_the_conformer() {
        let conformer_span = SourceSpan::new(3, 9);
        let path = ModulePath::single("consumer");
        let tier_env = ModuleEnv::of(OwnDefinitions::none(&path), &[]);
        let error = ObligationProvenance::new(&[], tier_env.tier_templates()).obligation_error(
            &conformer(conformer_span),
            "Tr",
            "m",
            "N",
        );
        assert_eq!(
            error.code,
            Some(DiagnosticCode::ShadowedNameTraitObligation)
        );
        assert!(
            error
                .message
                .contains("structure type 'N' declared outside this module"),
            "got: {}",
            error.message
        );
        assert_eq!(error.labels.len(), 1, "got: {:?}", error.labels);
        assert_eq!(error.labels[0].span, conformer_span);
    }

    #[test]
    fn known_provenance_names_the_prelude_module_and_labels_the_enum() {
        let lib = crate::compile_with_prelude(
            &parsed(
                "parts",
                "pub structure def N {\n    param d : Real = 1.0\n}\n",
            ),
            &[],
        );
        const CONSUMER: &str = "enum N { A }\n";
        let consumer = parsed("consumer", CONSUMER);
        let tier_env = ModuleEnv::of(OwnDefinitions::none(&consumer.path), &[&lib]);
        let error = ObligationProvenance::new(&consumer.declarations, tier_env.tier_templates())
            .obligation_error(
            &conformer(SourceSpan::new(0, 1)),
            "Tr",
            "m",
            "N",
        );
        assert!(
            error
                .message
                .contains("structure type 'N' from module 'parts'"),
            "got: {}",
            error.message
        );
        assert_eq!(error.labels.len(), 2, "got: {:?}", error.labels);
        let marked = &error.labels[1].span;
        assert!(
            CONSUMER[marked.start as usize..marked.end as usize].starts_with("enum N"),
            "the second label must mark the local enum; got {marked:?}"
        );
    }
}
