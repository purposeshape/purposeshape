//! The seams through which a compile scope reads its module environment and
//! the module-environment provider (PRD cross-module-lexical-scoping C-E4,
//! C-E5).
//!
//! `compile_builder::module_env::ModuleEnv` implements [`ModuleEnvView`] and
//! `compile_builder::module_env::ModuleEnvs` implements [`ModuleProvider`].
//! Both traits are declared here, on the scope's side, so `scope` depends on
//! no compile-builder module: naming `ModuleEnv` from `scope.rs` merges the
//! two compiler SCCs (INV-ARCH-1, `scripts/module-scc-baseline.json`). This
//! is the pattern of `types::ForeignEnvs`. A later task that reads another
//! table of the env from a scope adds a method here.
//!
//! This file imports nothing from its parent.

use std::collections::HashMap;

use reify_core::ModulePath;

use crate::types::{CompiledModule, TopologyTemplate};

/// What a compile scope reads of its module's environment.
///
/// Implemented by `compile_builder::module_env::ModuleEnv`. A scope holds it
/// as `&'u dyn ModuleEnvView` rather than `&'u ModuleEnv<'u>`: an env builds
/// its tables on first read, so it is invariant over its lifetime, and a
/// trait object keeps `CompilationScope` covariant, which a scope narrowed to
/// a shorter borrow relies on (`source_unit::compile_source_unit`).
pub trait ModuleEnvView {
    /// The module whose text the scope compiles.
    fn path(&self) -> &ModulePath;

    /// The template the env's constructor view binds `name` to, of any kind.
    fn constructor(&self, name: &str) -> Option<&TopologyTemplate>;

    /// The name → template map a scope over this env walks members through
    /// (`CompilationScope::template_registry`), until #11485 replaces it with
    /// the template a type's `DefRef` names; `None` where the env binds no
    /// template. `CompilationScope::new` fills the scope's from here, so a
    /// scope's member walk and constructor role read one env.
    fn template_registry(&self) -> Option<&HashMap<String, &TopologyTemplate>>;
}

/// The module-environment provider seen from a scope (C-E4): the compiled
/// module a `DefRef`'s `module` names (C-I11).
///
/// Implemented by `compile_builder::module_env::ModuleEnvs`.
pub trait ModuleProvider {
    /// The module at `path`, if the provider holds it.
    fn compiled_module(&self, path: &ModulePath) -> Option<&CompiledModule>;
}

/// The env of a scope that resolves no constructor: it names its module and
/// binds no name, so a scope over it has no member-walk registry either.
#[derive(Debug, Clone, Copy)]
pub struct EmptyModuleEnv<'p> {
    path: &'p ModulePath,
}

impl<'p> EmptyModuleEnv<'p> {
    /// The empty env of the module at `path`.
    pub const fn at(path: &'p ModulePath) -> Self {
        Self { path }
    }
}

impl ModuleEnvView for EmptyModuleEnv<'_> {
    fn path(&self) -> &ModulePath {
        self.path
    }

    fn constructor(&self, _name: &str) -> Option<&TopologyTemplate> {
        None
    }

    fn template_registry(&self) -> Option<&HashMap<String, &TopologyTemplate>> {
        None
    }
}

/// The provider of a scope compiled outside a program
/// (`annotations::materialize`, unit tests): it holds no module.
#[derive(Debug, Clone, Copy, Default)]
pub struct NoModules;

impl ModuleProvider for NoModules {
    fn compiled_module(&self, _path: &ModulePath) -> Option<&CompiledModule> {
        None
    }
}
