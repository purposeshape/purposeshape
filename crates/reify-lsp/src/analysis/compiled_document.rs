//! A compiled LSP document: the module the engine evaluates it as, the
//! program it was compiled from, and the eval-cache key that decides when a
//! warm re-evaluation of it is sound.

use std::sync::Arc;

use reify_ast::ParsedModule;
use reify_compiler::CompiledModule;
use reify_compiler::program::CompiledProgram;
use reify_core::{ContentHash, SourceSpan};
use reify_eval::LoadedProgram;
use tower_lsp::lsp_types::Range;

/// A compiled document, immutable once built.
pub(crate) struct CompiledDocument {
    /// The module the document is evaluated as: a program's evaluation module.
    module: Arc<CompiledModule>,
    program: Option<LoadedProgram>,
    eval_cache_key: ContentHash,
    /// How many of `module.templates`, from the front, the document itself
    /// declares (its program entry's templates); the rest are imported, and
    /// their spans index another file.
    declared_templates: usize,
}

impl CompiledDocument {
    pub(crate) fn single_file(module: CompiledModule) -> Self {
        Self {
            eval_cache_key: module.content_hash,
            declared_templates: module.templates.len(),
            module: Arc::new(module),
            program: None,
        }
    }

    pub(crate) fn program(parsed: &ParsedModule, program: CompiledProgram) -> Self {
        let loaded = LoadedProgram::new(program);
        Self {
            eval_cache_key: program_eval_cache_key(&parsed.path.0.join("."), loaded.program()),
            declared_templates: loaded.program().entry().templates.len(),
            module: Arc::clone(loaded.evaluated()),
            program: Some(loaded),
        }
    }

    pub(crate) fn module(&self) -> &Arc<CompiledModule> {
        &self.module
    }

    /// The program this document was compiled as, `None` for a single-file
    /// compile.
    #[cfg(test)]
    pub(crate) fn loaded_program(&self) -> Option<&LoadedProgram> {
        self.program.as_ref()
    }

    /// This document as `engine` evaluates it. A program is loaded into
    /// `engine`, which returns the document's module: the only one that
    /// resolves in the program's environment there.
    ///
    /// Takes `&self`: the [`crate::analysis::Analysis`] that holds this
    /// document keeps its copy, and every engine it is loaded into gets its
    /// own (the program is behind an `Arc`, so the copy is cheap).
    pub(crate) fn loaded_into(&self, engine: &mut reify_eval::Engine) -> Self {
        match &self.program {
            Some(program) => Self {
                module: engine.load(program.clone()),
                program: Some(program.clone()),
                eval_cache_key: self.eval_cache_key,
                declared_templates: self.declared_templates,
            },
            None => Self {
                module: Arc::clone(&self.module),
                program: None,
                eval_cache_key: self.eval_cache_key,
                declared_templates: self.declared_templates,
            },
        }
    }

    /// Equal for two compiles only when a warm re-evaluation of the earlier
    /// one is sound for the later one; an edit eval cannot observe, such as a
    /// comment in an import, may still change it.
    pub(crate) fn eval_cache_key(&self) -> ContentHash {
        self.eval_cache_key
    }

    /// The range of `span`, a span of `module().templates[template_index]`, in
    /// `source`; `Range::default()` when that template is imported.
    pub(crate) fn template_span_range(
        &self,
        source: &str,
        template_index: usize,
        span: SourceSpan,
    ) -> Range {
        if template_index < self.declared_templates {
            crate::convert::span_to_range(source, span)
        } else {
            Range::default()
        }
    }
}

/// The entry's content hash covers its own text and its import paths only, so
/// the key also covers the source of every other module of `program`; the
/// entry is the module keyed `entry_key`, wherever `program.sources` lists it.
fn program_eval_cache_key(entry_key: &str, program: &CompiledProgram) -> ContentHash {
    let imported = program
        .sources
        .iter()
        .filter(|module| module.module_key != entry_key);
    ContentHash::combine_all(
        std::iter::once(program.entry().content_hash).chain(imported.map(|module| {
            ContentHash::of_str(&module.module_key).combine(ContentHash::of_str(&module.source))
        })),
    )
}

#[cfg(test)]
mod tests {
    use reify_compiler::cfg::CfgSet;
    use reify_compiler::program;
    use reify_constraints::SimpleConstraintChecker;
    use tower_lsp::lsp_types::Url;

    use super::*;

    /// The evaluation module holds an imported template the entry does not;
    /// only the entry's own templates' spans index the document.
    #[test]
    fn template_span_range_only_trusts_declared_templates() {
        let guard = reify_test_support::prefixed_tempdir("reify-lsp-doc-compile-");
        std::fs::write(
            guard.path().join("parts.ri"),
            "module parts\npub structure def Pulley {\n    param d : Length = 10mm\n}\n",
        )
        .expect("write parts.ri");
        let source = "module main\nimport parts\nstructure def Rig {\n    sub p = Pulley()\n    constraint p.d > 5mm\n}\n";
        let entry_path = guard.path().join("main.ri");
        let uri = Url::from_file_path(&entry_path).expect("uri");
        let parsed = crate::document_parse::parse_document(source, &uri);

        let document = CompiledDocument::program(
            &parsed,
            program::compile_program(
                &entry_path,
                source,
                &program::entry_dir_resolver(&entry_path),
                &CfgSet::host_default(),
                &SimpleConstraintChecker,
            ),
        );

        let program = document
            .loaded_program()
            .expect("an importing document compiles as a program")
            .program();
        assert!(
            !program.entry().templates.iter().any(|t| t.name == "Pulley"),
            "the entry holds only its own templates"
        );
        let templates = &document.module().templates;
        let index_of = |name: &str| {
            templates
                .iter()
                .position(|t| t.name == name)
                .unwrap_or_else(|| panic!("no template {name}"))
        };
        let rig = index_of("Rig");
        let pulley = index_of("Pulley");
        let rig_span = templates[rig].constraints[0].span;
        assert_eq!(
            document.template_span_range(source, rig, rig_span),
            crate::convert::span_to_range(source, rig_span)
        );
        assert_eq!(
            document.template_span_range(source, pulley, templates[pulley].value_cells[0].span),
            Range::default()
        );
    }
}
