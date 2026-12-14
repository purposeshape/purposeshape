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
//! `name_env` waits on #5920 (type vs value kind priority) and #5969 (imported
//! user enums in the shadow set).

use reify_ast::Declaration;
use reify_core::{Diagnostic, DiagnosticCode, DiagnosticLabel, SourceSpan, Type};

use crate::entity_def_ref::EntityDefRef;
use crate::name_env;
use crate::type_resolution::is_shadowing_enum_name;
use crate::types::{CompiledModule, TopologyTemplate};

/// The structure name `declared` obliges a conformer to write, when this
/// module's enum shadow makes that name unwritable.
///
/// Top-level `StructureRef` only: every type lowered in this module's compile
/// already sees the shadow, so a shadowed name survives as a `StructureRef`
/// only in an obligation another compile fixed.
pub(crate) fn shadowed_structure_name(declared: &Type) -> Option<&str> {
    match declared {
        Type::StructureRef(name) if is_shadowing_enum_name(name) => Some(name),
        _ => None,
    }
}

/// Where a shadowed name comes from: the module's own declarations hold the
/// shadowing enum, the prelude the shadowed structure. Read only when an
/// obligation error is reported.
pub(crate) struct ObligationProvenance<'a> {
    declarations: &'a [Declaration],
    prelude: &'a [&'a CompiledModule],
}

impl<'a> ObligationProvenance<'a> {
    pub(crate) fn new(declarations: &'a [Declaration], prelude: &'a [&'a CompiledModule]) -> Self {
        Self {
            declarations,
            prelude,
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
    fn declaring_module(&self, name: &str) -> Option<String> {
        name_env::bind::<TopologyTemplate, _>(&[], self.prelude.iter().copied())
            .winning_candidates()
            .iter()
            .find(|candidate| candidate.definition.name == name)
            .and_then(|candidate| candidate.origin.module())
            .map(|path| path.to_dotted())
    }
}
