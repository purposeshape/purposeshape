//! The arguments a sub's declarer wrote (PRD 5.4): the writer's definition,
//! each argument's parameter, scope, guard and unit, and, where any is
//! written `auto`, the member they are written for, the sub or a keyed
//! collection's entry. The instance of the sub holds them as a constant, so
//! its cells follow its arguments. An argument written `auto` is an unknown
//! of the writer, named by the site that member and the parameter make
//! ([`WrittenArguments::unknown_site`]), as is an `auto` one writes as a
//! constructor call's argument ([`WrittenArgument::Unit`]). Arguments
//! with no `auto` keep no member, so the instances of equal subs stay equal
//! in content (contract 5.3).

use std::hash::{Hash, Hasher};

use reify_core::{AutoAnchor, AutoSite, DefinitionName, PathKey, PathName};
use reify_eval_core::Hash128;
use reify_eval_source::{Argument, ArgumentScope, Guard, UnitId};

use crate::auto_sites::AutosAt;
use crate::content::{content_of, hash_arguments};

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct WrittenArguments {
    writer: DefinitionName,
    /// The member written for, kept only where an argument is `auto`.
    written_for: Option<WrittenFor>,
    arguments: Vec<Argument>,
}

/// What a declarer wrote arguments for, as the anchor of the unknowns they
/// write: a sub, a keyed collection's entry with its key, or a connect's
/// connector.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub(crate) struct WrittenFor {
    anchor: AutoAnchor,
}

impl WrittenFor {
    /// The sub `member`, or with `key` the keyed collection `member`'s
    /// entry.
    pub(crate) fn member(member: PathName, key: Option<PathKey>) -> Self {
        Self {
            anchor: AutoAnchor::Member { name: member, key },
        }
    }

    /// The connector of the declarer's connect `k`.
    pub(crate) fn connector(k: u64) -> Self {
        Self {
            anchor: AutoAnchor::Connect(k),
        }
    }

    /// The site of the unknown an `auto` written here for `parameter` is.
    pub(crate) fn unknown_site(&self, parameter: &PathName) -> AutoSite {
        self.autos_at(parameter)
            .whole_argument()
            .expect("an argument's own site")
    }

    /// Where the unknowns the argument for `parameter` written here writes
    /// are named.
    pub(crate) fn autos_at(&self, parameter: &PathName) -> AutosAt {
        AutosAt::of_argument(&self.anchor, parameter)
    }
}

/// What was written for one parameter.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum WrittenArgument {
    /// The unit `unit`, written in `written_in`, the constructor `auto`s it
    /// writes named at `autos_at`, where it writes any.
    Unit {
        written_in: ArgumentScope,
        unit: UnitId,
        autos_at: Option<AutosAt>,
    },
    /// A braces assignment of the unit `unit`, under the braces guard
    /// `guard`, which has a unit.
    Guarded { guard: Guard, unit: UnitId },
    /// Several arguments, any of them guarded, which no rule yet chooses
    /// among ([`crate::failure::Unbuilt::SeveralGuardedArguments`]).
    SeveralGuarded,
    /// An argument written `auto`, under its braces guard where it has one.
    /// While the guard holds, its value is an unknown of the instance whose
    /// text wrote it (design 6.2). While it does not, the parameter keeps
    /// its own default, itself the receiving instance's unknown where that
    /// default is `auto`.
    Unknown { guard: Option<Guard> },
    /// An argument the second output built no unit for, or whose guard it
    /// built none for; `guard` is its braces guard where it has one.
    NoUnit { guard: Option<Guard> },
}

impl WrittenArguments {
    pub(crate) fn new(
        writer: DefinitionName,
        written_for: WrittenFor,
        arguments: Vec<Argument>,
    ) -> Self {
        Self {
            writer,
            written_for: arguments
                .iter()
                .any(|argument| argument.unknown || !argument.constructor_autos.is_empty())
                .then_some(written_for),
            arguments,
        }
    }

    /// The site of the unknown an `auto` written for `parameter` is: of
    /// the writer, at the member these arguments are written for.
    ///
    /// # Panics
    ///
    /// If no argument is written `auto`, so none is an unknown.
    pub(crate) fn unknown_site(&self, parameter: &PathName) -> AutoSite {
        self.written_for
            .as_ref()
            .expect("arguments with one written `auto` keep the member written for")
            .unknown_site(parameter)
    }

    /// Where the constructor `auto`s `argument`, one of these, writes are
    /// named, where it writes any.
    fn autos_at(&self, argument: &Argument) -> Option<AutosAt> {
        if argument.constructor_autos.is_empty() {
            return None;
        }
        let written_for = self
            .written_for
            .as_ref()
            .expect("arguments writing a constructor `auto` keep the member written for");
        Some(written_for.autos_at(&argument.parameter))
    }

    pub(crate) fn writer(&self) -> &DefinitionName {
        &self.writer
    }

    /// The arguments as written, in written order.
    pub(crate) fn arguments(&self) -> &[Argument] {
        &self.arguments
    }

    /// What was written for `parameter`: its first argument, unless there
    /// are several and any is guarded; none where no argument names it. Of
    /// two unguarded arguments for one parameter the first holds (decision
    /// D19 of docs/prds/solve-on-the-core.md, specification 4.9); the second
    /// output warns at the second. An argument written `auto` is an unknown,
    /// with no unit, and a guard with no unit makes its argument one with no
    /// unit, whatever it is.
    pub(crate) fn for_parameter(&self, parameter: &PathName) -> Option<WrittenArgument> {
        let written: Vec<&Argument> = self
            .arguments
            .iter()
            .filter(|argument| argument.parameter == *parameter)
            .collect();
        let first = written.first()?;
        if written.len() > 1 && written.iter().any(|argument| argument.guard.is_some()) {
            return Some(WrittenArgument::SeveralGuarded);
        }
        let guard = first.guard;
        if guard.is_some_and(|guard| guard.unit.is_none()) {
            return Some(WrittenArgument::NoUnit { guard });
        }
        if first.unknown {
            return Some(WrittenArgument::Unknown { guard });
        }
        Some(match (first.unit, guard) {
            (Some(unit), None) => WrittenArgument::Unit {
                written_in: first.written,
                unit,
                autos_at: self.autos_at(first),
            },
            (Some(unit), Some(guard)) => WrittenArgument::Guarded { guard, unit },
            (None, guard) => WrittenArgument::NoUnit { guard },
        })
    }

    /// The guard of each argument written under one, in written order: each
    /// a cell of the sub's instance at `/braces/guard[k]`.
    pub(crate) fn guards(&self) -> impl Iterator<Item = Guard> + '_ {
        self.arguments.iter().filter_map(|argument| argument.guard)
    }

    /// Each parameter an argument is written for, once, in written order.
    pub(crate) fn parameters(&self) -> Vec<PathName> {
        let mut parameters: Vec<PathName> = Vec::new();
        for argument in &self.arguments {
            if !parameters.contains(&argument.parameter) {
                parameters.push(argument.parameter.clone());
            }
        }
        parameters
    }

    pub(crate) fn content(&self) -> Hash128 {
        content_of(self)
    }
}

impl Hash for WrittenArguments {
    fn hash<H: Hasher>(&self, state: &mut H) {
        self.writer.hash(state);
        self.written_for.hash(state);
        hash_arguments(&self.arguments, state);
    }
}

#[cfg(test)]
mod tests {
    use reify_core::{AutoAnchor, AutoSite, AutoSiteSegment, PathKey, PathName};
    use reify_eval_source::{Argument, DefinitionList};

    use super::{WrittenArgument, WrittenArguments, WrittenFor};
    use crate::test_support::{arguments_changed, compiled, in_entry, member_of};

    /// Subs writing `len`: `auto` unguarded and guarded, then a length
    /// guarded and unguarded; then twice: two lengths, `auto` then a length,
    /// two guarded lengths, and one guarded length then one not.
    const SOURCE: &str = "structure def Beam { param len : Length = 1mm }\nstructure def Asm { \
                          param thick : Bool = true  sub a : Beam { len = auto }  sub b : Beam { \
                          len = auto where thick }  sub c : Beam { len = 2mm where thick }  sub \
                          d : Beam { len = 2mm }  sub e : Beam { len = 2mm   len = 3mm }  sub f \
                          : Beam { len = auto   len = 3mm }  sub g : Beam { len = 2mm where \
                          thick   len = 3mm where thick }  sub h : Beam { len = 2mm where thick \
                          len = 3mm } }\n";

    fn len() -> PathName {
        PathName::new("len").expect("an identifier")
    }

    fn written_for_len(sub: &str) -> Option<WrittenArgument> {
        let definitions = compiled(SOURCE);
        let arguments = member_of(&definitions, "Asm", sub).arguments.clone();
        let written_for = WrittenFor::member(PathName::new(sub).expect("an identifier"), None);
        WrittenArguments::new(in_entry("Asm"), written_for, arguments).for_parameter(&len())
    }

    /// What `sub` writes for `len` once `change` is applied to it.
    fn changed_for_len(
        definitions: &DefinitionList,
        sub: &str,
        change: impl FnOnce(&mut Argument),
    ) -> Option<WrittenArgument> {
        arguments_changed(definitions, "Asm", sub, "len", change).for_parameter(&len())
    }

    #[test]
    fn an_argument_written_auto_is_an_unknown_that_keeps_its_guard() {
        assert_eq!(
            written_for_len("a"),
            Some(WrittenArgument::Unknown { guard: None })
        );
        let Some(WrittenArgument::Unknown { guard: Some(guard) }) = written_for_len("b") else {
            panic!("`len = auto where thick` is an unknown under its guard");
        };
        assert_eq!(guard.index, 0);
    }

    #[test]
    fn an_auto_argument_s_site_names_its_writer_s_sub_and_key() {
        let definitions = compiled(SOURCE);
        let written_for = |key: Option<&str>| {
            WrittenFor::member(
                PathName::new("a").expect("an identifier"),
                key.map(PathKey::new),
            )
        };
        let arguments = member_of(&definitions, "Asm", "a").arguments.clone();
        for key in [None, Some("k")] {
            let written =
                WrittenArguments::new(in_entry("Asm"), written_for(key), arguments.clone());
            assert_eq!(
                written.unknown_site(&len()),
                AutoSite::new(
                    AutoAnchor::Member {
                        name: PathName::new("a").expect("an identifier"),
                        key: key.map(PathKey::new),
                    },
                    vec![AutoSiteSegment::Argument(len())],
                )
                .expect("one segment"),
                "{key:?}"
            );
        }
        assert_ne!(
            WrittenArguments::new(in_entry("Asm"), written_for(None), arguments.clone()).content(),
            WrittenArguments::new(in_entry("Asm"), written_for(Some("k")), arguments).content(),
            "the sub and key written for are part of the content"
        );
        let no_auto = member_of(&definitions, "Asm", "d").arguments.clone();
        let other_sub = WrittenFor::member(PathName::new("d").expect("an identifier"), None);
        assert_eq!(
            WrittenArguments::new(in_entry("Asm"), written_for(None), no_auto.clone()).content(),
            WrittenArguments::new(in_entry("Asm"), other_sub, no_auto).content(),
            "with no `auto` written, the member written for is no part of the content"
        );
    }

    #[test]
    fn of_two_unguarded_arguments_the_first_holds() {
        let definitions = compiled(SOURCE);
        let arguments = &member_of(&definitions, "Asm", "e").arguments;
        let units: Vec<_> = arguments
            .iter()
            .map(|argument| argument.unit.expect("a length has a unit"))
            .collect();
        assert_eq!(units.len(), 2, "{arguments:#?}");
        assert_ne!(units[0], units[1]);
        let Some(WrittenArgument::Unit { unit, .. }) = written_for_len("e") else {
            panic!("`len = 2mm   len = 3mm` answers a unit");
        };
        assert_eq!(unit, units[0], "the first argument holds (D19, spec 4.9)");
        assert_eq!(
            written_for_len("f"),
            Some(WrittenArgument::Unknown { guard: None }),
            "`len = auto   len = 3mm`: the first, the unknown, holds"
        );
    }

    #[test]
    fn of_several_arguments_any_guarded_none_is_chosen() {
        assert_eq!(written_for_len("g"), Some(WrittenArgument::SeveralGuarded));
        assert_eq!(written_for_len("h"), Some(WrittenArgument::SeveralGuarded));
    }

    #[test]
    fn a_guarded_argument_with_no_unit_keeps_its_guard() {
        let definitions = compiled(SOURCE);
        let no_unit = changed_for_len(&definitions, "c", |argument| argument.unit = None);
        assert!(
            matches!(no_unit, Some(WrittenArgument::NoUnit { guard: Some(_) })),
            "{no_unit:?}"
        );
        let no_guard_unit = changed_for_len(&definitions, "c", |argument| {
            argument
                .guard
                .as_mut()
                .expect("`c`'s `len` is guarded")
                .unit = None;
        });
        assert!(
            matches!(
                no_guard_unit,
                Some(WrittenArgument::NoUnit { guard: Some(_) })
            ),
            "{no_guard_unit:?}"
        );
        assert_eq!(
            changed_for_len(&definitions, "d", |argument| argument.unit = None),
            Some(WrittenArgument::NoUnit { guard: None })
        );
    }
}
