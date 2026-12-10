//! Probes of a generated module's text, shared by the generation and
//! regeneration tests: a structure's member lines, its `sub` names, and one
//! `sub`'s line.

/// The lines between `pub structure def <name> {` and its closing `}`.
pub fn structure_block<'t>(text: &'t str, name: &str) -> Vec<&'t str> {
    let opening = format!("pub structure def {name} {{");
    let mut lines = text.lines().skip_while(|line| *line != opening);
    assert!(
        lines.next().is_some(),
        "no `{opening}` in the generated text:\n{text}"
    );
    lines.take_while(|line| *line != "}").collect()
}

pub fn sub_names(block: &[&str]) -> Vec<String> {
    block
        .iter()
        .filter_map(|line| line.trim_start().strip_prefix("sub "))
        .map(|rest| rest.split(' ').next().unwrap().to_string())
        .collect()
}

pub fn sub_line<'t>(block: &[&'t str], id: &str) -> &'t str {
    let prefix = format!("    sub {id} = ");
    block
        .iter()
        .copied()
        .find(|line| line.starts_with(&prefix))
        .unwrap_or_else(|| panic!("no sub {id} in {block:#?}"))
}
