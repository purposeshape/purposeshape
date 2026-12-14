//! Member-type lookup shared by this harness's lowering tests: one copy, so every
//! consumer misses the same way and fails with the same message.

use reify_compiler::CompiledModule;
use reify_core::Type;

/// The lowered `cell_type` of `<template>.<member>`, or a panic naming what was
/// actually available (a silently-renamed template/member would otherwise make
/// an assertion vacuous).
pub(crate) fn member_cell_type(module: &CompiledModule, template: &str, member: &str) -> Type {
    let tpl = module
        .templates
        .iter()
        .find(|t| t.name == template)
        .unwrap_or_else(|| {
            panic!(
                "template {template:?} not found; available: {:?}",
                module.templates.iter().map(|t| &t.name).collect::<Vec<_>>()
            )
        });
    tpl.value_cells
        .iter()
        .find(|vc| vc.id.member == member)
        .unwrap_or_else(|| {
            panic!(
                "{template}.{member} not found; available: {:?}",
                tpl.value_cells
                    .iter()
                    .map(|vc| &vc.id.member)
                    .collect::<Vec<_>>()
            )
        })
        .cell_type
        .clone()
}
