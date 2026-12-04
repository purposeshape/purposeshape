//! The module-text writer: renders a fully resolved plan (identifiers chosen,
//! poses validated) as Reify source. It makes no decisions of its own.
//!
//! Members carry no `pub` (members are public by default, and `pub sub` does
//! not parse); every pose has the one `RigidPose::to_reify` shape.

use reify_core::ModulePath;

use crate::names::{
    ASSEMBLY_STRUCTURE, FLAT_STRUCTURE, PROVENANCE, SOLID, SOURCE_MEMBER, STEP_INPUT,
};
use crate::pose::RigidPose;

const SOURCE_TOOL: &str = "reify step-import";
const TOLERANCE_GUARANTEE: &str = "0.001mm";

pub(crate) struct ModulePlan<'a> {
    pub module_key: &'a ModulePath,
    pub source: &'a str,
    pub source_hash: String,
    pub occt_soname: &'a str,
    pub regenerated_at: &'a str,
    /// `Assembly`'s occurrences: the first root's components, or one member
    /// placing the first root when it is a part.
    pub assembly: Vec<MemberPlan>,
    /// One per emitted product, in tree order.
    pub structures: Vec<StructurePlan>,
}

pub(crate) struct StructurePlan {
    pub identifier: String,
    /// `ProductRef::address()` of the product.
    pub address: String,
    pub body: StructureBody,
}

pub(crate) enum StructureBody {
    /// A part with at least one solid.
    Part {
        solid_count: u32,
    },
    Assembly {
        members: Vec<MemberPlan>,
    },
}

pub(crate) struct MemberPlan {
    pub identifier: String,
    /// Index into [`ModulePlan::structures`].
    pub structure: usize,
    pub pose: RigidPose,
}

/// True when `text` can sit inside a plain Reify string literal unchanged:
/// literals are not unescaped, and `{` starts an interpolation.
pub(crate) fn is_literal_safe(text: &str) -> bool {
    !text
        .chars()
        .any(|c| matches!(c, '"' | '\\' | '{' | '}') || c.is_control())
}

fn literal(text: &str) -> String {
    assert!(
        is_literal_safe(text),
        "{text:?} cannot be written as a Reify string literal"
    );
    format!("\"{text}\"")
}

pub(crate) fn module_body(plan: &ModulePlan<'_>) -> String {
    let mut blocks = vec![assembly_block(plan), flat_block(plan)];
    for structure in &plan.structures {
        blocks.extend(structure_blocks(plan, structure));
    }
    let mut body = format!(
        "module {}\n\nimport std.io.{{{STEP_INPUT}, {PROVENANCE}}}\n",
        plan.module_key.to_dotted()
    );
    for block in blocks {
        body.push('\n');
        body.push_str(&block);
    }
    body
}

fn block(name: &str, lines: &[String]) -> String {
    let mut text = format!("pub structure def {name} {{\n");
    for line in lines {
        text.push_str("    ");
        text.push_str(line);
        text.push('\n');
    }
    text.push_str("}\n");
    text
}

fn placed_sub(identifier: &str, structure: &str, pose: &RigidPose) -> String {
    format!("sub {identifier} = {structure}() at {}", pose.to_reify())
}

fn member_lines(plan: &ModulePlan<'_>, members: &[MemberPlan]) -> Vec<String> {
    members
        .iter()
        .map(|member| {
            let structure = &plan.structures[member.structure].identifier;
            placed_sub(&member.identifier, structure, &member.pose)
        })
        .collect()
}

fn assembly_block(plan: &ModulePlan<'_>) -> String {
    let mut lines = member_lines(plan, &plan.assembly);
    lines.push(format!(
        "sub {SOURCE_MEMBER} = {STEP_INPUT}(source: {}, provenance: {PROVENANCE}(\
         source_tool: {}, source_version: {}, source_hash: {}, timestamp: {}, \
         tolerance_guarantee: {TOLERANCE_GUARANTEE}))",
        literal(plan.source),
        literal(SOURCE_TOOL),
        literal(plan.occt_soname),
        literal(&plan.source_hash),
        literal(plan.regenerated_at),
    ));
    block(ASSEMBLY_STRUCTURE, &lines)
}

fn flat_block(plan: &ModulePlan<'_>) -> String {
    let mut lines = Vec::new();
    flatten(plan, &plan.assembly, None, &RigidPose::IDENTITY, &mut lines);
    block(FLAT_STRUCTURE, &lines)
}

/// Every leaf part occurrence under `members`, identifiers joined with `__`,
/// poses composed root-down.
fn flatten(
    plan: &ModulePlan<'_>,
    members: &[MemberPlan],
    prefix: Option<&str>,
    parent: &RigidPose,
    lines: &mut Vec<String>,
) {
    for member in members {
        let identifier = match prefix {
            None => member.identifier.clone(),
            Some(prefix) => format!("{prefix}__{}", member.identifier),
        };
        let pose = parent.compose(&member.pose);
        let structure = &plan.structures[member.structure];
        match &structure.body {
            StructureBody::Assembly { members } => {
                flatten(plan, members, Some(&identifier), &pose, lines)
            }
            StructureBody::Part { .. } => {
                lines.push(placed_sub(&identifier, &structure.identifier, &pose))
            }
        }
    }
}

/// A product's structure, followed by its per-solid body structures when it
/// is a part with more than one solid.
fn structure_blocks(plan: &ModulePlan<'_>, structure: &StructurePlan) -> Vec<String> {
    let name = &structure.identifier;
    match &structure.body {
        StructureBody::Assembly { members } => vec![block(name, &member_lines(plan, members))],
        StructureBody::Part { solid_count: 1 } => {
            let call = format!(
                "step_solid({}, {}, {})",
                literal(plan.source),
                literal(&structure.address),
                literal(&plan.source_hash)
            );
            vec![block(name, &[geometry_param(&call)])]
        }
        StructureBody::Part { solid_count } => {
            let bodies = 1..=*solid_count;
            let subs: Vec<String> = bodies
                .clone()
                .map(|k| format!("sub body_{k} = {name}__Body{k}()"))
                .collect();
            let mut blocks = vec![block(name, &subs)];
            blocks.extend(bodies.map(|k| {
                let call = format!(
                    "step_body({}, {}, {}, {})",
                    literal(plan.source),
                    literal(&structure.address),
                    literal(&plan.source_hash),
                    k - 1
                );
                block(&format!("{name}__Body{k}"), &[geometry_param(&call)])
            }));
            blocks
        }
    }
}

fn geometry_param(call: &str) -> String {
    format!("param geometry : {SOLID} = {call}")
}
