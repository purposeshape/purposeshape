//! Warns that a `std.kinematic` joint's constrained-DOF stiffness is written
//! but unread. #7165 deletes this pass when it adds the reader.

use std::collections::HashSet;

use reify_core::{Diagnostic, DiagnosticCode, DiagnosticLabel, SourceSpan, Type};
use reify_ir::{CompiledExpr, CompiledExprKind};

use crate::compile_builder::ctx::CompilationCtx;
use crate::compile_builder::entities_phase::{
    for_each_local_fn_root_expr, for_each_template_root_expr,
};
use crate::compile_builder::module_env::{ModuleEnv, OwnDefinitions};
use crate::trait_bounds::satisfies_trait_bound;
use crate::types::{CompiledModule, SubComponentDecl, TopologyTemplate};

/// The task that will read the params.
const OWNER: u32 = 7165;

/// The module that declares the joints.
const JOINT_MODULE: &str = "std.kinematic";

/// Each joint structure and its constrained-DOF stiffness params.
const JOINT_COMPLIANCE: &[(&str, &[&str])] = &[
    (
        "Prismatic",
        &["radial_stiffness", "tilt_stiffness", "torsional_stiffness"],
    ),
    (
        "Revolute",
        &["axial_stiffness", "radial_stiffness", "tilt_stiffness"],
    ),
    ("Cylindrical", &["radial_stiffness", "tilt_stiffness"]),
    ("Planar", &["normal_stiffness", "tilt_stiffness"]),
    ("Spherical", &["translational_stiffness"]),
    (
        "Fixed",
        &["translational_stiffness", "rotational_stiffness"],
    ),
];

/// Push one [`DiagnosticCode::JointComplianceNotHonored`] warning for each
/// constrained-DOF stiffness this module sets on a joint: in a constructor
/// call, in a sub's args or braces, or in a connector block. Only a literal
/// `none` counts as unset.
///
/// Judges the templates this module declares, not a monomorph of an imported
/// generic, whose own module reports it. A setting in a trait default is
/// reported in the trait's module only, and only when a structure there takes
/// the default: a trait holds its defaults uncompiled, and a conformer
/// elsewhere holds the default under a span into the trait's file. An
/// associated fn's body resolves no constructor, so no setting is found there.
///
/// Runs before `phase_register_instance_assoc_fns` copies the templates'
/// associated functions into `ctx.functions`.
pub(crate) fn phase_joint_compliance_check(ctx: &mut CompilationCtx, prelude: &[&CompiledModule]) {
    let env = ModuleEnv::of(
        OwnDefinitions::none(&ctx.module)
            .with_templates(&ctx.templates)
            .with_traits(&ctx.trait_defs),
        prelude,
    );
    let own_templates = || ctx.templates.iter().filter(|t| t.module == ctx.module);

    let mut settings = UnreadSettings {
        env: &env,
        reported: HashSet::new(),
        warnings: Vec::new(),
    };
    for template in own_templates() {
        let foreign_defaults = foreign_default_spans(&env, template);
        for_each_template_root_expr(template, &mut |root, span| {
            if !foreign_defaults.contains(&span) {
                settings.judge_expr(root, span);
            }
        });
        for sub in &template.sub_components {
            settings.judge_sub(sub);
        }
    }
    for_each_local_fn_root_expr(own_templates(), &ctx.functions, &mut |root| {
        settings.judge_expr(root, SourceSpan::empty(0));
    });

    let warnings = settings.warnings;
    ctx.diagnostics.extend(warnings);
}

/// The span of each default another module's trait offers `template`, which the
/// member or constraint compiled from that default carries.
fn foreign_default_spans(env: &ModuleEnv, template: &TopologyTemplate) -> HashSet<SourceSpan> {
    if template.trait_bounds.is_empty() {
        return HashSet::new();
    }
    let traits = env.trait_registry();
    traits
        .values()
        .filter(|t| t.module != *env.module())
        .filter(|t| satisfies_trait_bound(&template.trait_bounds, &t.name, traits))
        .flat_map(|t| &t.defaults)
        .map(|default| default.span)
        .collect()
}

/// The unread settings found so far.
struct UnreadSettings<'a> {
    env: &'a ModuleEnv<'a>,
    /// One source site can be compiled into several templates (a trait default,
    /// a monomorph clone), so a setting is identified by where it is written.
    reported: HashSet<(SourceSpan, &'static str)>,
    warnings: Vec<Diagnostic>,
}

impl UnreadSettings<'_> {
    fn judge_sub(&mut self, sub: &SubComponentDecl) {
        let kind = sub.element_structure_name();
        self.judge_args(kind, &sub.args, sub.span);
        for (_, overrides) in &sub.keyed_member_overrides {
            self.judge_args(kind, overrides, sub.span);
            for (_, value) in overrides {
                self.judge_expr(value, sub.span);
            }
        }
    }

    /// Judge every constructor call written in `expr`. A call's `defaults` are
    /// its structure's own declaration, not written here, so they are not
    /// entered.
    fn judge_expr(&mut self, expr: &CompiledExpr, root_span: SourceSpan) {
        let CompiledExprKind::StructureInstanceCtor {
            type_name,
            ordered_args,
            span,
            ..
        } = &expr.kind
        else {
            expr.for_each_child(&mut |child| self.judge_expr(child, root_span));
            return;
        };
        self.judge_args(type_name, ordered_args, span.unwrap_or(root_span));
        for (_, arg) in ordered_args {
            self.judge_expr(arg, root_span);
        }
    }

    fn judge_args(&mut self, kind: &str, args: &[(String, CompiledExpr)], span: SourceSpan) {
        for unread in self.unread_params(kind) {
            let is_set = args.iter().any(|(param, value)| {
                param == unread
                    && !matches!(value.kind, CompiledExprKind::OptionNone)
                    && value.result_type != Type::Error
            });
            if is_set && self.reported.insert((span, unread)) {
                self.warnings.push(
                    Diagnostic::warning(format!(
                        "`{kind}.{unread}` is set, but nothing reads joint compliance yet, so \
                         the joint stays ideal-rigid on that DOF group; honoring it is owned \
                         by #{OWNER}"
                    ))
                    .with_code(DiagnosticCode::JointComplianceNotHonored)
                    .with_label(DiagnosticLabel::new(
                        span,
                        "nothing reads this stiffness yet",
                    )),
                );
            }
        }
    }

    /// The stiffness params of the joint `kind` binds, or none when it binds
    /// another structure. The table is asked first, so a module that names no
    /// joint never builds the env's view.
    fn unread_params(&self, kind: &str) -> &'static [&'static str] {
        let Some((_, params)) = JOINT_COMPLIANCE.iter().find(|(joint, _)| *joint == kind) else {
            return &[];
        };
        match self.env.sub_target_view().get(kind) {
            Some(bound) if bound.module.to_dotted() == JOINT_MODULE => params,
            _ => &[],
        }
    }
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeMap;

    use super::*;
    use crate::types::ValueCellKind;

    /// The table lists exactly the `*_stiffness` params `std.kinematic`
    /// declares, and each is an `Option`, whose `none` means ideal-rigid.
    #[test]
    fn the_table_lists_exactly_std_kinematics_stiffness_params() {
        let kinematic = crate::stdlib_loader::load_stdlib()
            .iter()
            .find(|m| m.path.to_dotted() == JOINT_MODULE)
            .expect("the stdlib has the joint module");
        let declared: BTreeMap<(&str, &str), &Type> = kinematic
            .templates
            .iter()
            .flat_map(|t| t.value_cells.iter().map(move |cell| (t, cell)))
            .filter(|(_, cell)| {
                matches!(cell.kind, ValueCellKind::Param) && cell.id.member.ends_with("_stiffness")
            })
            .map(|(t, cell)| ((t.name.as_str(), cell.id.member.as_str()), &cell.cell_type))
            .collect();

        let mut listed: Vec<(&str, &str)> = JOINT_COMPLIANCE
            .iter()
            .flat_map(|(joint, params)| params.iter().map(move |param| (*joint, *param)))
            .collect();
        listed.sort_unstable();
        assert_eq!(listed, declared.keys().copied().collect::<Vec<_>>());

        for (param, ty) in declared {
            assert!(matches!(ty, Type::Option(_)), "{param:?} is {ty}");
        }
    }
}
