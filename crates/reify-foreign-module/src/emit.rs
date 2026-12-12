//! The module-text writer: renders a fully resolved plan (identifiers chosen,
//! poses validated) as Reify source. It makes no decisions of its own; a
//! string it cannot write as a plain literal is reported as
//! [`GenerateError::UnrepresentableLiteral`], never written.
//!
//! Members carry no `pub` (members are public by default, and `pub sub` does
//! not parse); every pose has the one `RigidPose::to_reify` shape.

use reify_core::ModulePath;

use crate::diagnostics::GenerateError;
use crate::names::{
    ASSEMBLY_STRUCTURE, FLAT_STRUCTURE, PROVENANCE, SOLID, SOURCE_MEMBER, STEP_BODY, STEP_INPUT,
    STEP_SOLID,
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

fn literal(text: &str) -> Result<String, GenerateError> {
    match reify_ir::first_unrepresentable_char(text) {
        Some(character) => Err(GenerateError::UnrepresentableLiteral {
            text: text.to_string(),
            character,
        }),
        None => Ok(format!("\"{text}\"")),
    }
}

pub(crate) fn module_body(plan: &ModulePlan<'_>) -> Result<String, GenerateError> {
    let mut blocks = vec![assembly_block(plan)?, flat_block(plan)];
    for structure in &plan.structures {
        blocks.extend(structure_blocks(plan, structure)?);
    }
    let mut body = format!(
        "module {}\n\nimport std.io.{{{STEP_INPUT}, {PROVENANCE}}}\n",
        plan.module_key.to_dotted()
    );
    for block in blocks {
        body.push('\n');
        body.push_str(&block);
    }
    Ok(body)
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

fn assembly_block(plan: &ModulePlan<'_>) -> Result<String, GenerateError> {
    let mut lines = member_lines(plan, &plan.assembly);
    lines.push(format!(
        "sub {SOURCE_MEMBER} = {STEP_INPUT}(source: {}, provenance: {PROVENANCE}(\
         source_tool: {}, source_version: {}, source_hash: {}, timestamp: {}, \
         tolerance_guarantee: {TOLERANCE_GUARANTEE}))",
        literal(plan.source)?,
        literal(SOURCE_TOOL)?,
        literal(plan.occt_soname)?,
        literal(&plan.source_hash)?,
        literal(plan.regenerated_at)?,
    ));
    Ok(block(ASSEMBLY_STRUCTURE, &lines))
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
fn structure_blocks(
    plan: &ModulePlan<'_>,
    structure: &StructurePlan,
) -> Result<Vec<String>, GenerateError> {
    let name = &structure.identifier;
    match &structure.body {
        StructureBody::Assembly { members } => Ok(vec![block(name, &member_lines(plan, members))]),
        StructureBody::Part { solid_count: 1 } => {
            let call = format!(
                "{STEP_SOLID}({}, {}, {})",
                literal(plan.source)?,
                literal(&structure.address)?,
                literal(&plan.source_hash)?
            );
            Ok(vec![block(name, &[geometry_param(&call)])])
        }
        StructureBody::Part { solid_count } => {
            let bodies = 1..=*solid_count;
            let subs: Vec<String> = bodies
                .clone()
                .map(|k| format!("sub body_{k} = {name}__Body{k}()"))
                .collect();
            let mut blocks = vec![block(name, &subs)];
            for k in bodies {
                let call = format!(
                    "{STEP_BODY}({}, {}, {}, {})",
                    literal(plan.source)?,
                    literal(&structure.address)?,
                    literal(&plan.source_hash)?,
                    k - 1
                );
                blocks.push(block(&format!("{name}__Body{k}"), &[geometry_param(&call)]));
            }
            Ok(blocks)
        }
    }
}

fn geometry_param(call: &str) -> String {
    format!("param geometry : {SOLID} = {call}")
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;

    use super::*;
    use crate::names::{MEMBER_RESERVED, MODULE_RESERVED};

    fn member(identifier: &str, structure: usize) -> MemberPlan {
        MemberPlan {
            identifier: identifier.to_string(),
            structure,
            pose: RigidPose::IDENTITY,
        }
    }

    fn structure(identifier: &str, body: StructureBody) -> StructurePlan {
        StructurePlan {
            identifier: identifier.to_string(),
            address: format!("{identifier}#1"),
            body,
        }
    }

    /// Every identifier in `text` directly followed by `(`.
    fn called(text: &str) -> BTreeSet<&str> {
        let mut names = BTreeSet::new();
        let mut start = None;
        for (index, character) in text.char_indices() {
            if character.is_ascii_alphanumeric() || character == '_' {
                start.get_or_insert(index);
                continue;
            }
            if let Some(start) = start.take()
                && character == '('
                && !text[start..].starts_with(|c: char| c.is_ascii_digit())
            {
                names.insert(&text[start..index]);
            }
        }
        names
    }

    #[test]
    fn every_builtin_the_text_calls_is_reserved_where_it_is_called() {
        let module_key = ModulePath::from_dotted("site.generated.container").unwrap();
        let plan = ModulePlan {
            module_key: &module_key,
            source: "../vendor/container.step",
            source_hash: "0".repeat(64),
            occt_soname: "7.8",
            regenerated_at: "2026-12-04T00:00:00Z",
            assembly: vec![member("frame_1", 0), member("pin_1", 2)],
            structures: vec![
                structure(
                    "Frame",
                    StructureBody::Assembly {
                        members: vec![member("bracket_1", 1)],
                    },
                ),
                structure("Bracket", StructureBody::Part { solid_count: 1 }),
                structure("Pin", StructureBody::Part { solid_count: 2 }),
            ],
        };
        let text = module_body(&plan).expect("the plan's strings are literals");
        let declared: BTreeSet<&str> = text
            .lines()
            .filter_map(|line| line.strip_prefix("pub structure def "))
            .filter_map(|rest| rest.strip_suffix(" {"))
            .collect();

        let module_calls: Vec<&str> = called(&text).difference(&declared).copied().collect();
        assert!(!module_calls.is_empty(), "{text}");
        for name in &module_calls {
            assert!(MODULE_RESERVED.contains(name), "{name} is called: {text}");
        }
        let pose_calls: BTreeSet<&str> = text
            .lines()
            .filter_map(|line| line.split_once(") at ").map(|(_, pose)| pose))
            .flat_map(called)
            .collect();
        assert!(!pose_calls.is_empty(), "{text}");
        for name in &pose_calls {
            assert!(MEMBER_RESERVED.contains(name), "{name} is called: {text}");
        }
    }
}
