//! Which forms each definition has, and what a form writes for the
//! instances below it.

use super::{Form, Forms, WrittenBelow};
use crate::affects_test_support::{accepted, handed_path, name};
use crate::definition_list::Definition;
use crate::handed_in::HandedIn;
use crate::member_table::Member;

/// A leaf, and a definition that gives both its parameters.
const MID: &str = "structure def Leaf { param t : Length = 1mm  param s : Length = 1mm }\n\
                   structure def Mid { param on : Bool = true  param a : Length = 2mm  sub leaf : \
                   Leaf { t = self.a  s = self.a } }\n";

fn definitions(source: &str) -> Vec<Definition> {
    accepted(source).definitions.iter().cloned().collect()
}

fn definition<'d>(definitions: &'d [Definition], text: &str) -> &'d Definition {
    definitions
        .iter()
        .find(|definition| definition.name.name() == &name(text))
        .unwrap_or_else(|| panic!("the source defines `{text}`"))
}

/// Handed `paths`, each as text and whether it is under a guard.
fn handed(paths: &[(&str, bool)]) -> HandedIn {
    HandedIn::of(
        paths
            .iter()
            .map(|(path, guarded)| (handed_path(path), *guarded)),
    )
}

/// What each form of the definition `text` of `source` is handed.
fn sets(source: &str, text: &str) -> Vec<HandedIn> {
    let definitions = definitions(source);
    let forms = Forms::of(&definitions, &[]);
    forms
        .of_definition(definition(&definitions, text))
        .into_iter()
        .map(|form| forms.handed_in(form).clone())
        .collect()
}

/// The form of the definition `text` whose instances are handed `paths`.
fn form<'d>(
    forms: &Forms<'d>,
    definitions: &'d [Definition],
    text: &str,
    paths: &[(&str, bool)],
) -> Form<'d> {
    forms
        .of_definition(definition(definitions, text))
        .into_iter()
        .find(|form| forms.handed_in(*form) == &handed(paths))
        .unwrap_or_else(|| panic!("`{text}` has a form handed {paths:?}"))
}

/// The instances the member `member` of `form` writes.
fn written<'d>(forms: &Forms<'d>, form: Form<'d>, member: &str) -> Vec<WrittenBelow<'d>> {
    let member: &'d Member = form
        .definition
        .members
        .iter()
        .find(|held| held.name.as_ref() == Some(&name(member)))
        .unwrap_or_else(|| panic!("the definition declares `{member}`"));
    forms.written(form, member)
}

/// The parameters `below` is given by name.
fn given<'w>(below: &'w WrittenBelow<'_>) -> Vec<&'w str> {
    below
        .arguments
        .iter()
        .map(|argument| argument.parameter.as_str())
        .collect()
}

/// What the instance `below` is handed.
fn handed_on(forms: &Forms<'_>, below: &WrittenBelow<'_>) -> HandedIn {
    let target = below.target.expect("the program defines what is written");
    forms.sets_of(target.definition)[target.at].clone()
}

#[test]
fn a_program_in_which_no_path_replaces_an_argument_has_the_plain_forms_alone() {
    for source in [
        format!("{MID}structure def Top {{ sub m : Mid {{ a = 3mm }} }}\n"),
        "structure def Leaf { param t : Length = 1mm }\n\
         structure def Mid { sub leaf : Leaf }\n\
         structure def Top { sub m : Mid { leaf.t = 8mm } }\n"
            .to_owned(),
    ] {
        let definitions = definitions(&source);
        let forms = Forms::of(&definitions, &[]);
        assert_eq!(forms.each().len(), definitions.len(), "{source}");
        assert!(
            forms
                .each()
                .into_iter()
                .all(|form| forms.handed_in(form).is_empty()),
            "{source}"
        );
    }
}

#[test]
fn a_definition_has_a_form_for_the_path_that_replaces_its_argument() {
    let source = format!("{MID}structure def Top {{ sub m : Mid {{ leaf.t = 8mm }} }}\n");
    assert_eq!(
        sets(&source, "Mid"),
        [HandedIn::default(), handed(&[("leaf.t", false)])]
    );
    assert_eq!(sets(&source, "Leaf"), [HandedIn::default()]);
    assert_eq!(sets(&source, "Top"), [HandedIn::default()]);
}

/// Each definition on the way has a form for the rest of the path, where an
/// argument further in is replaced or its own by path is.
#[test]
fn a_path_two_hops_long_gives_each_definition_on_the_way_a_form() {
    let root = "structure def Root { sub h : Holder { m.leaf.t = 8mm } }\n";
    for holder in [
        "structure def Holder { sub m : Mid }\n",
        "structure def Holder { sub m : Mid { leaf.t = 2mm } }\n",
    ] {
        let source = format!("{MID}{holder}{root}");
        assert_eq!(
            sets(&source, "Holder"),
            [HandedIn::default(), handed(&[("m.leaf.t", false)])],
            "{holder}"
        );
        assert_eq!(
            sets(&source, "Mid"),
            [HandedIn::default(), handed(&[("leaf.t", false)])],
            "{holder}"
        );
    }
    // Only the argument `Holder` writes by path is replaced.
    let bare = format!(
        "structure def Leaf {{ param t : Length = 1mm }}\n\
         structure def Bare {{ sub leaf : Leaf }}\n\
         structure def Holder {{ sub m : Bare {{ leaf.t = 2mm }} }}\n{root}"
    );
    assert_eq!(
        sets(&bare, "Holder"),
        [HandedIn::default(), handed(&[("m.leaf.t", false)])]
    );
    assert_eq!(sets(&bare, "Bare"), [HandedIn::default()]);
}

/// The argument is dropped from what the form writes, and only it.
#[test]
fn a_form_writes_only_the_arguments_no_path_replaces() {
    let source = format!("{MID}structure def Top {{ sub m : Mid {{ leaf.t = 8mm }} }}\n");
    let definitions = definitions(&source);
    let forms = Forms::of(&definitions, &[]);
    let plain = form(&forms, &definitions, "Mid", &[]);
    assert_eq!(given(&written(&forms, plain, "leaf")[0]), ["t", "s"]);
    let given_t = form(&forms, &definitions, "Mid", &[("leaf.t", false)]);
    let below = written(&forms, given_t, "leaf");
    assert_eq!(given(&below[0]), ["s"]);
    assert!(handed_on(&forms, &below[0]).is_empty());
    let top = form(&forms, &definitions, "Top", &[]);
    assert_eq!(
        written(&forms, top, "m")[0].target,
        Some(given_t),
        "`m` is an instance of the form its braces' path makes"
    );
}

/// No argument holds where a writer is guarded, so the form that hands the
/// path under a guard writes the argument still.
#[test]
fn a_path_under_a_guard_makes_a_form_that_keeps_the_argument() {
    let source =
        format!("{MID}structure def Top {{ sub m : Mid {{ leaf.t = 8mm where on }} }}\n");
    assert_eq!(
        sets(&source, "Mid"),
        [HandedIn::default(), handed(&[("leaf.t", true)])]
    );
    let definitions = definitions(&source);
    let forms = Forms::of(&definitions, &[]);
    let guarded = form(&forms, &definitions, "Mid", &[("leaf.t", true)]);
    assert_eq!(given(&written(&forms, guarded, "leaf")[0]), ["t", "s"]);
}

/// Each keyed entry is given its own braces' paths, so two entries of one
/// collection are of two forms.
#[test]
fn two_keyed_entries_are_of_the_forms_their_own_braces_make() {
    let source = format!(
        "{MID}structure def Top {{ sub xs : Keyed<Mid> {{ \"a\" => {{ leaf.t = 8mm }} \"b\" => {{ \
         }} }} }}\n"
    );
    let definitions = definitions(&source);
    let forms = Forms::of(&definitions, &[]);
    let top = form(&forms, &definitions, "Top", &[]);
    let entries: Vec<HandedIn> = written(&forms, top, "xs")
        .iter()
        .map(|below| handed_on(&forms, below))
        .collect();
    assert_eq!(entries, [handed(&[("leaf.t", false)]), HandedIn::default()]);
}

/// Scenario C1: which forms a definition has is decided by its own body and
/// the paths written, not by who declares it.
#[test]
fn a_copy_nothing_declares_has_the_forms_of_the_original() {
    let copy = MID
        .lines()
        .find(|line| line.contains("def Mid"))
        .expect("the source defines `Mid`")
        .replace("def Mid", "def MidCopy");
    let source = format!("{MID}{copy}\nstructure def Top {{ sub m : Mid {{ leaf.t = 8mm }} }}\n");
    assert_eq!(sets(&source, "MidCopy"), sets(&source, "Mid"));
    assert_eq!(sets(&source, "MidCopy").len(), 2);
}

/// A definition that hands its own next instance a path settles on the one
/// form that path makes: each instance below the first is of it.
#[test]
fn a_recursive_definition_that_hands_on_its_own_path_settles() {
    let source = "structure def Node { param t : Length = 1mm  param deep : Bool = false  sub next \
                  : Node where deep { t = 3mm  next.t = 2mm } }\n";
    assert_eq!(
        sets(source, "Node"),
        [HandedIn::default(), handed(&[("next.t", false)])]
    );
    let definitions = definitions(source);
    let forms = Forms::of(&definitions, &[]);
    let node = form(&forms, &definitions, "Node", &[]);
    let next = form(&forms, &definitions, "Node", &[("next.t", false)]);
    let first = written(&forms, node, "next");
    assert_eq!(given(&first[0]), ["t"]);
    assert_eq!(first[0].target, Some(next));
    let second = written(&forms, next, "next");
    assert_eq!(given(&second[0]), Vec::<&str>::new());
    assert_eq!(second[0].target, Some(next));
}
