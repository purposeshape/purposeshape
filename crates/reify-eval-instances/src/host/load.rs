//! The second output's definition list, as the snapshot inputs the kinds
//! read.

use std::collections::btree_map::Entry;
use std::collections::{BTreeMap, HashMap};
use std::sync::Arc;

use reify_core::DefinitionName;
use reify_eval_core::{Input, InputKey, Limit};
use reify_eval_source::{ConstraintReads, DefinitionList};

use super::Settings;
use crate::content::{content_of, member_table_content};
use crate::declarations::{self, AtRoot};
use crate::definition_table::DefinitionNames;
use crate::member_kinds::MemberKinds;
use crate::tolerance_class::{OwnClass, ToleranceClass};
use crate::{step_map, unit_key};

/// A program's snapshot inputs, by key.
pub(crate) type Inputs = BTreeMap<InputKey, Input>;

/// The table of member kinds, the root marker, the definition names, one
/// member table, the tolerance class its own body writes, if any, and one
/// input per unit of source for each definition, one root declaration for
/// each of `roots` in the list, given its module's tolerance class, and the core's depth
/// and children-per-node settings where `settings` bound them. A root not
/// in the list gets no input, so it answers absent. Panics if two inputs
/// built from the list share a key.
pub(crate) fn inputs(
    definitions: &DefinitionList,
    member_kinds: &MemberKinds,
    roots: &[DefinitionName],
    settings: &Settings,
) -> Inputs {
    let mut inputs = Inputs::from([
        (
            declarations::member_kinds_key(),
            Input::of(member_kinds.clone(), member_kinds.content()),
        ),
        (
            declarations::at_root_key(),
            Input::of(AtRoot, content_of(&AtRoot)),
        ),
        (declarations::definition_names_key(), {
            let names = DefinitionNames::of(definitions);
            let content = content_of(&names);
            Input::of(names, content)
        }),
    ]);
    for definition in definitions {
        let content = member_table_content(&definition.members);
        insert_once(
            &mut inputs,
            declarations::member_table_key(&definition.name),
            Input::of(definition.members.clone(), content),
        );
        let own = OwnClass(ToleranceClass::own(definition));
        insert_once(
            &mut inputs,
            declarations::own_tolerance_key(&definition.name),
            Input::of(own, own.content()),
        );
        for (id, unit) in definition.units.iter() {
            insert_once(
                &mut inputs,
                unit_key::of(&definition.name, id),
                Input::of(unit.clone(), content_of(&unit.content)),
            );
        }
    }
    inputs.extend(
        roots
            .iter()
            .filter_map(|root| Some((root, definitions.get(root)?)))
            .map(|(root, definition)| {
                let declaration =
                    declarations::root_instance(root, ToleranceClass::of_module(definition));
                let content = declaration.content();
                (
                    InputKey::Root(step_map::root(root)),
                    Input::of(declaration, content),
                )
            }),
    );
    let limits = [
        (Limit::Depth, settings.path_depth),
        (Limit::ChildrenPerNode, settings.children_per_node),
    ];
    inputs.extend(limits.into_iter().filter_map(|(limit, setting)| {
        let setting = u64::from(setting?);
        Some((
            InputKey::Limit(limit),
            Input::of(setting, content_of(&setting)),
        ))
    }));
    inputs
}

/// The source text of each argument `definitions` write, by the input key
/// of its unit. It is no input: no node reads it, and the host attaches it
/// when it shows a report (docs/evaluation-core-contract.md 3.1, 5.4).
pub(crate) fn argument_texts(definitions: &DefinitionList) -> BTreeMap<InputKey, Arc<str>> {
    definitions
        .iter()
        .flat_map(|definition| {
            definition
                .argument_texts
                .iter()
                .map(|(unit, text)| (unit_key::of(&definition.name, unit), Arc::clone(text)))
        })
        .collect()
}

/// What the constraints of each of `definitions` read that is decided below
/// them, by the definition. It is no input either: each holds the line that
/// would claim an unknown, which is source text.
pub(crate) fn constraint_reads(
    definitions: &DefinitionList,
) -> HashMap<DefinitionName, Vec<ConstraintReads>> {
    definitions
        .iter()
        .filter(|definition| !definition.constraint_reads.is_empty())
        .map(|definition| {
            let reads = definition.constraint_reads.clone();
            (definition.name.clone(), reads)
        })
        .collect()
}

/// `inputs`, with each input of `extra` set beside them. Panics if a key
/// of `extra` is one `inputs` already sets.
pub(crate) fn with_extra(mut inputs: Inputs, extra: &Inputs) -> Inputs {
    for (key, input) in extra {
        insert_once(&mut inputs, key.clone(), input.clone());
    }
    inputs
}

/// Sets `key` to `input` in `inputs`. Panics if `key` is already set: a
/// program's inputs set each key once, so no input overwrites another.
pub(crate) fn insert_once(inputs: &mut Inputs, key: InputKey, input: Input) {
    match inputs.entry(key) {
        Entry::Occupied(set) => panic!(
            "{:?} is set twice: a program's inputs set each key once, so a definition \
             named twice cannot overwrite another's input",
            set.key()
        ),
        Entry::Vacant(slot) => {
            slot.insert(input);
        }
    }
}

/// The changes that make `previous` into `next`: each input of `next` that
/// `previous` lacks, or holds unequal, is set, and each key of `previous`
/// that `next` lacks is removed. They come in the keys' order.
pub(crate) fn changes(previous: &Inputs, next: &Inputs) -> Vec<(InputKey, Option<Input>)> {
    let set = next
        .iter()
        .filter(|(key, input)| previous.get(*key) != Some(*input))
        .map(|(key, input)| (key.clone(), Some(input.clone())));
    let removed = previous
        .keys()
        .filter(|key| !next.contains_key(*key))
        .map(|key| (key.clone(), None));
    let mut changes: Vec<_> = set.chain(removed).collect();
    changes.sort_by(|(a, _), (b, _)| a.cmp(b));
    changes
}

#[cfg(test)]
mod tests {
    use std::collections::{BTreeMap, HashMap};
    use std::str::FromStr;

    use reify_core::InstancePath;
    use reify_eval_core::{Input, InputKey};
    use reify_eval_source::{Claim, CollectionMember, DefinitionList, MemberTable, UnitId};

    use super::{Inputs, argument_texts, changes, constraint_reads, inputs, insert_once};
    use crate::Settings;
    use crate::content::{content_of, member_table_content};
    use crate::host::{Host, HostAnswer, Loaded};
    use crate::member_kinds::MemberKinds;
    use crate::test_support::{compiled, compiled_with_imports, in_entry, member_of};
    use crate::{declarations, unit_key};

    fn loaded(source: &str) -> (DefinitionList, HashMap<InputKey, Input>) {
        let definitions = compiled(source);
        let inputs = inputs(
            &definitions,
            &MemberKinds::built(),
            &[],
            &Settings::default(),
        )
        .into_iter()
        .collect();
        (definitions, inputs)
    }

    const TWINS: &str = "structure def A { param t : Length = 1mm  let u = t * 3 }\n\
                         structure def B { param t : Length = 1mm  let u = t * 3 }\n";

    #[test]
    fn every_unit_is_an_input_under_its_definition_and_index() {
        let (definitions, inputs) = loaded(TWINS);
        let mut entry_units = 0;
        for definition in &definitions {
            for (id, unit) in definition.units.iter() {
                if [in_entry("A"), in_entry("B")].contains(&definition.name) {
                    entry_units += 1;
                }
                assert_eq!(
                    inputs.get(&unit_key::of(&definition.name, id)),
                    Some(&Input::of(unit.clone(), content_of(&unit.content))),
                    "unit {} of {:?}",
                    id.index(),
                    definition.name
                );
            }
        }
        assert_eq!(
            entry_units, 4,
            "each entry definition has a unit per value written"
        );
    }

    #[test]
    fn identical_definitions_give_equal_contents_under_distinct_keys() {
        let (definitions, inputs) = loaded(TWINS);
        let u = |name: &str| {
            let unit = member_of(&definitions, name, "u")
                .unit
                .expect("`u` has a unit");
            unit_key::of(&in_entry(name), unit)
        };
        let (a, b) = (u("A"), u("B"));
        assert_ne!(a, b);
        assert_eq!(inputs[&a], inputs[&b]);
    }

    #[test]
    fn editing_one_literal_changes_one_unit_input_and_not_the_member_table() {
        let (definitions, before) = loaded(TWINS);
        let (_, after) = loaded(&TWINS.replacen("t * 3", "t * 4", 1));
        let a = in_entry("A");
        let changed: Vec<&InputKey> = before
            .iter()
            .filter(|(key, input)| after.get(*key) != Some(*input))
            .map(|(key, _)| key)
            .collect();
        let edited = member_of(&definitions, "A", "u")
            .unit
            .expect("`u` has a unit");
        assert_eq!(changed, [&unit_key::of(&a, edited)]);
        assert_eq!(
            before[&declarations::member_table_key(&a)],
            after[&declarations::member_table_key(&a)]
        );
    }

    const PEG_PAIR: &str = "structure def Peg { param w : Length = 10mm   let area = w * w }\n\
                            structure def Pair { sub a : Peg { w = 10mm }  sub b : Peg }\n";

    fn program(source: &str) -> (DefinitionList, Inputs) {
        let definitions = compiled(source);
        let inputs = inputs(
            &definitions,
            &MemberKinds::built(),
            &[],
            &Settings::default(),
        );
        (definitions, inputs)
    }

    fn changed(before: &Inputs, after: &Inputs) -> BTreeMap<InputKey, Option<Input>> {
        changes(before, after).into_iter().collect()
    }

    #[test]
    fn an_edit_changes_only_the_inputs_that_differ() {
        let (before_definitions, before) = program(PEG_PAIR);
        let (peg, pair) = (in_entry("Peg"), in_entry("Pair"));
        let unit_of = |definition: &str, member: &str| {
            member_of(&before_definitions, definition, member)
                .unit
                .expect("the member has a unit")
        };

        let (_, default_edited) = program(&PEG_PAIR.replacen("= 10mm", "= 12mm", 1));
        let w = unit_key::of(&peg, unit_of("Peg", "w"));
        assert_eq!(
            changed(&before, &default_edited),
            BTreeMap::from([(w.clone(), Some(default_edited[&w].clone()))])
        );

        let (argued_definitions, argued) =
            program(&PEG_PAIR.replacen("sub b : Peg", "sub b : Peg { w = 22mm }", 1));
        let argument = member_of(&argued_definitions, "Pair", "b").arguments[0]
            .unit
            .expect("the argument has a unit");
        let added = unit_key::of(&pair, argument);
        assert!(!before.contains_key(&added));
        let pair_table = declarations::member_table_key(&pair);
        assert_eq!(
            changed(&before, &argued),
            BTreeMap::from([
                (pair_table.clone(), Some(argued[&pair_table].clone())),
                (added.clone(), Some(argued[&added].clone())),
            ])
        );

        let (_, let_removed) = program(&PEG_PAIR.replacen("   let area = w * w", "", 1));
        let peg_table = declarations::member_table_key(&peg);
        assert_eq!(
            changed(&before, &let_removed),
            BTreeMap::from([
                (peg_table.clone(), Some(let_removed[&peg_table].clone())),
                (unit_key::of(&peg, unit_of("Peg", "area")), None),
            ])
        );
    }

    /// An `Asm` that writes an argument each way: in braces, in a call, by
    /// path, and in a keyed entry's braces.
    const ARGUED: &str = "structure def Peg { param w : Length = 10mm }\n\
                          structure def Box { sub peg : Peg }\n\
                          structure def Asm { sub a : Peg { w = 12mm }   sub b = Peg(w: 13mm)   \
                          sub c : Box { peg.w = 14mm }   \
                          sub ks : Keyed<Peg> { \"k\" => { w = 15mm } } }\n";

    /// The host's table of argument texts names each argument by the key of
    /// its unit's input, and holds every argument a definition writes.
    #[test]
    fn each_argument_s_text_is_kept_under_its_unit_s_input_key() {
        let (definitions, inputs) = program(ARGUED);
        let texts = argument_texts(&definitions);
        for definition in &definitions {
            for (unit, text) in definition.argument_texts.iter() {
                let key = unit_key::of(&definition.name, unit);
                assert_eq!(texts.get(&key), Some(text), "{key:?}");
                assert!(inputs.contains_key(&key), "{key:?} is a unit's input");
            }
        }
        let asm = in_entry("Asm");
        let text = |unit: Option<UnitId>| {
            let unit = unit.expect("the argument has a unit");
            texts.get(&unit_key::of(&asm, unit)).map(|text| &**text)
        };
        let asm_member = |name: &str| member_of(&definitions, "Asm", name);
        assert_eq!(text(asm_member("a").arguments[0].unit), Some("w = 12mm"));
        assert_eq!(text(asm_member("b").arguments[0].unit), Some("w: 13mm"));
        assert_eq!(
            text(asm_member("c").path_arguments[0].argument.unit),
            Some("peg.w = 14mm")
        );
        let Some(CollectionMember::Keyed(entries)) = &asm_member("ks").collection else {
            panic!("`ks` is a keyed collection");
        };
        assert_eq!(text(entries[0].arguments[0].unit), Some("w = 15mm"));
    }

    /// An edit of how a sub is spaced changes no input (contract 3.1), and
    /// changes the line that would claim an unknown inside it, which the host
    /// keeps beside them.
    #[test]
    fn an_edit_of_how_a_sub_is_written_changes_its_claim_line_alone() {
        let written = |sub: &str| {
            program(&format!(
                "structure def Peg {{ param l : Length = 1mm   param w : Length = auto }}\n\
                 structure def Asm {{ {sub}   constraint self.a.w >= 1mm }}\n"
            ))
        };
        let (before_definitions, before) = written("sub a : Peg { l = 2mm }");
        let (respaced_definitions, respaced) = written("sub a : Peg {   l = 2mm   }");
        let (edited_definitions, edited) = written("sub  a : Peg { l = 2mm }");
        assert_eq!(changed(&before, &respaced), BTreeMap::new());
        assert_eq!(changed(&before, &edited), BTreeMap::new());
        let line = |definitions| {
            let reads = &constraint_reads(definitions)[&in_entry("Asm")];
            reads[0].unknowns[0].claim.clone()
        };
        let claimed = |line: &str| Claim::Line(line.to_string());
        let expected = claimed("sub a : Peg { l = 2mm   w = auto }");
        assert_eq!(line(&before_definitions), expected);
        assert_eq!(line(&respaced_definitions), expected);
        let expected = claimed("sub  a : Peg { l = 2mm   w = auto }");
        assert_eq!(line(&edited_definitions), expected);
    }

    /// An edit of an argument's spacing changes no input at all, and one of
    /// its literal exactly its unit's (contract 3.1); either changes the
    /// texts the host keeps beside them.
    #[test]
    fn an_edit_of_how_an_argument_is_written_changes_its_unit_s_input_at_most() {
        let written = |argument: &str| program(&ARGUED.replacen("12mm", argument, 1));
        let (before_definitions, before) = written("6mm*2");
        let texts = argument_texts(&before_definitions);

        let (respaced_definitions, respaced) = written("6mm * 2");
        assert_eq!(changed(&before, &respaced), BTreeMap::new());
        assert_ne!(argument_texts(&respaced_definitions), texts);

        let (edited_definitions, edited) = written("6mm*3");
        let unit = member_of(&before_definitions, "Asm", "a").arguments[0]
            .unit
            .expect("the argument has a unit");
        let unit = unit_key::of(&in_entry("Asm"), unit);
        assert_eq!(
            changed(&before, &edited),
            BTreeMap::from([(unit.clone(), Some(edited[&unit].clone()))])
        );
        assert_ne!(argument_texts(&edited_definitions), texts);
    }

    const LIB: &str = "module lib\npub structure def Plate { param t : Length = 1mm }\n";
    const LIB2: &str = "module lib2\npub structure def Plate { param t : Length = 2mm }\n";

    /// The program of `entry`, compiled beside both libraries, so only what
    /// the entry imports differs between two of them.
    fn beside_both_libraries(entry: &str) -> DefinitionList {
        compiled_with_imports(entry, &[("lib.ri", LIB), ("lib2.ri", LIB2)])
    }

    /// The answer at `Root.p` of the program `loaded`, which `host` loaded.
    fn root_p(host: &mut Host, loaded: &Loaded) -> HostAnswer {
        let path = InstancePath::from_str("Root.p").expect("a test path parses");
        host.answer(loaded, &path)
            .unwrap_or_else(|error| panic!("`Root.p` can be asked: {error}"))
    }

    /// Asserts that editing the program `before` into `after`, two entries
    /// whose `Root` is the same text but whose written names bind other
    /// definitions, resets `Root.p`'s unit input, and that `Root.p` then
    /// answers what a fresh load of `after` answers.
    fn assert_a_rebinding_edit_answers_as_a_fresh_load(before: &str, after: &str) {
        let (before, after) = (beside_both_libraries(before), beside_both_libraries(after));
        let roots = [in_entry("Root")];
        let program = |definitions: &DefinitionList| {
            inputs(
                definitions,
                &MemberKinds::built(),
                &roots,
                &Settings::default(),
            )
        };
        let p = unit_key::of(
            &in_entry("Root"),
            member_of(&before, "Root", "p")
                .unit
                .expect("`p` has a unit"),
        );
        assert!(
            changed(&program(&before), &program(&after)).contains_key(&p),
            "`Root.p`'s text is unchanged, but the definition its constructor makes is \
             another: its unit input is set"
        );

        let fresh = |definitions: &DefinitionList| {
            let mut host = Host::new();
            let loaded = host.load(
                definitions,
                &MemberKinds::built(),
                &roots,
                &Settings::default(),
            );
            root_p(&mut host, &loaded)
        };
        let (fresh_before, fresh_after) = (fresh(&before), fresh(&after));
        assert_ne!(
            fresh_before, fresh_after,
            "the premise: the two programs answer `Root.p` differently"
        );

        let mut host = Host::new();
        let loaded = host.load(&before, &MemberKinds::built(), &roots, &Settings::default());
        assert_eq!(root_p(&mut host, &loaded), fresh_before);
        let edited = loaded.edit(&after, &MemberKinds::built(), &roots, &Settings::default());
        assert_eq!(
            root_p(&mut host, &edited),
            fresh_after,
            "the edited program answers as a fresh load of it"
        );
    }

    /// Reproduces defect `followup:10651:s2-content-omits-resolved-definition`:
    /// an edit that rebinds a constructor's written name, leaving its unit's
    /// text unchanged, kept the unit's old input, so the edited program made
    /// an instance of the old definition.
    #[test]
    fn an_edit_that_rebinds_a_constructor_resets_its_unit_and_answers_as_a_fresh_load() {
        let entry = "module main\nimport lib\nstructure def Root { let p = Plate().t }\n";
        assert_a_rebinding_edit_answers_as_a_fresh_load(
            entry,
            &entry.replacen("import lib", "import lib2", 1),
        );
    }

    #[test]
    fn an_edit_that_rebinds_a_constructor_in_a_reached_function_answers_as_a_fresh_load() {
        let entry = "module main\nimport lib\nfn mk() -> Length { Plate().t }\n\
                     structure def Root { let p = mk() }\n";
        assert_a_rebinding_edit_answers_as_a_fresh_load(
            entry,
            &entry.replacen("import lib", "import lib2", 1),
        );
    }

    fn empty_table() -> Input {
        let table = MemberTable::default();
        let content = member_table_content(&table);
        Input::of(table, content)
    }

    #[test]
    #[should_panic(expected = "instances.member-table[A]")]
    fn an_input_key_set_twice_is_refused_naming_the_key() {
        let mut inputs = Inputs::new();
        let key = declarations::member_table_key(&in_entry("A"));
        insert_once(&mut inputs, key.clone(), empty_table());
        insert_once(&mut inputs, key, empty_table());
    }

    #[test]
    fn inputs_under_distinct_keys_each_land() {
        let mut inputs = Inputs::new();
        for name in ["A", "B"] {
            let key = declarations::member_table_key(&in_entry(name));
            insert_once(&mut inputs, key, empty_table());
        }
        assert_eq!(inputs.len(), 2);
    }
}
