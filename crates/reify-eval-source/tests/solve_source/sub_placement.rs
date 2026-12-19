//! What the member table records of a single sub's placement (PRD 5.2): the
//! unit of its pose, or, written `at auto`, an unknown with no unit, which
//! an instance's `problem` lists and so is no unlisted unknown.

use std::path::Path;

use reify_eval_source::{At, Member, MemberTable, SourceOutput};

use crate::common::{accepted, entry_definition};

const SOURCE: &str = "structure def Beam { param len : Length = 1mm }\n\
                      structure def Asm {\n    param on : Bool = true\n    let p : Length = \
                      2mm\n    sub a : Beam\n    sub b : Beam at p\n    sub c : Beam where on at \
                      auto\n    where on { sub d : Beam at p } else { sub e : Beam at p }\n}\n";

fn asm(output: &SourceOutput) -> &MemberTable {
    &output
        .definitions
        .get(&entry_definition("Asm"))
        .expect("the source defines Asm")
        .members
}

fn member<'t>(table: &'t MemberTable, wanted: &str) -> &'t Member {
    table
        .iter()
        .find(|member| member.name.as_ref().is_some_and(|n| n.as_str() == wanted))
        .unwrap_or_else(|| panic!("no member `{wanted}` in {table:#?}"))
}

#[test]
fn a_placement_is_its_pose_s_unit_or_an_unknown_and_none_without_at() {
    let output = accepted(Path::new("sub_placement.ri"), SOURCE);
    assert!(output.diagnostics.is_empty(), "{:#?}", output.diagnostics);
    let table = asm(&output);
    assert_eq!(member(table, "a").at, None);
    assert!(
        matches!(member(table, "b").at, Some(At::Pose(Some(_)))),
        "{:?}",
        member(table, "b").at
    );
    assert!(
        matches!(member(table, "c").at, Some(At::Auto(_))),
        "{:?}",
        member(table, "c").at
    );
    assert!(member(table, "c").guard.is_some());
    let group = table
        .iter()
        .find(|member| !member.branches.is_empty())
        .expect("the `where` block");
    for (branch, sub) in [(0, "d"), (1, "e")] {
        assert!(
            matches!(
                member(&group.branches[branch], sub).at,
                Some(At::Pose(Some(_)))
            ),
            "a pose has its unit in either branch: `{sub}` is {:?}",
            member(&group.branches[branch], sub).at
        );
    }
    assert_eq!(table.reads().unlisted, []);
}

/// A pose is read as the placement of its sub: a report about what it
/// reads says so.
#[test]
fn a_report_about_a_pose_names_the_placement() {
    let output = accepted(
        Path::new("sub_placement.ri"),
        "structure def Beam { let secret : Length = 1mm }\n\
         structure def Asm { sub o : Beam   sub b : Beam at o.secret }\n",
    );
    let messages: Vec<&str> = output
        .diagnostics
        .iter()
        .map(|diagnostic| diagnostic.message.as_str())
        .collect();
    assert_eq!(
        messages,
        ["the placement of `b` reads `secret`, a `let` of `Beam` that is not `pub`"]
    );
}
