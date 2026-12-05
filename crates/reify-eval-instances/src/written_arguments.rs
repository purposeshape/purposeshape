//! The arguments a sub's declarer wrote (PRD 5.4): the writer's definition,
//! and each argument's parameter, scope, guard and unit. The instance of
//! the sub holds them as a constant, so its cells follow its arguments.

use std::hash::{Hash, Hasher};

use reify_core::{DefinitionName, PathName};
use reify_eval_core::Hash128;
use reify_eval_source::{Argument, ArgumentScope, Guard, UnitId};

use crate::content::{content_of, hash_arguments};

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct WrittenArguments {
    writer: DefinitionName,
    arguments: Vec<Argument>,
}

/// What was written for one parameter.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum WrittenArgument {
    /// The unit `unit`, written in `written_in`.
    Unit {
        written_in: ArgumentScope,
        unit: UnitId,
    },
    /// A braces assignment of the unit `unit`, under the braces guard
    /// `guard`, which has a unit.
    Guarded { guard: Guard, unit: UnitId },
    /// Several arguments, any of them guarded: θ₂'s (#10648).
    SeveralGuarded,
    /// An argument written `auto`, guarded or not: an unknown of the
    /// instance whose text wrote it, whose value is the unknown's either way.
    Unknown,
    /// An argument the second output built no unit for, or whose guard it
    /// built none for.
    NoUnit,
}

impl WrittenArguments {
    pub(crate) fn new(writer: DefinitionName, arguments: Vec<Argument>) -> Self {
        Self { writer, arguments }
    }

    pub(crate) fn writer(&self) -> &DefinitionName {
        &self.writer
    }

    /// What was written for `parameter`: its last argument, unless there
    /// are several and any is guarded; none where no argument names it. An
    /// argument written `auto` is an unknown, with no unit.
    pub(crate) fn for_parameter(&self, parameter: &PathName) -> Option<WrittenArgument> {
        let written: Vec<&Argument> = self
            .arguments
            .iter()
            .filter(|argument| argument.parameter == *parameter)
            .collect();
        let last = written.last()?;
        if written.len() > 1 && written.iter().any(|argument| argument.guard.is_some()) {
            return Some(WrittenArgument::SeveralGuarded);
        }
        if last.unknown {
            return Some(WrittenArgument::Unknown);
        }
        Some(match (last.unit, last.guard) {
            (Some(unit), None) => WrittenArgument::Unit {
                written_in: last.written,
                unit,
            },
            (Some(unit), Some(guard)) if guard.unit.is_some() => {
                WrittenArgument::Guarded { guard, unit }
            }
            _ => WrittenArgument::NoUnit,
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
        hash_arguments(&self.arguments, state);
    }
}

#[cfg(test)]
mod tests {
    use reify_core::PathName;

    use super::{WrittenArgument, WrittenArguments};
    use crate::test_support::{compiled, in_entry, member_of};

    /// Subs writing `auto` for `len`, unguarded and guarded.
    const SOURCE: &str = "structure def Beam { param len : Length = 1mm }\nstructure def Asm { \
                          param thick : Bool = true  sub a : Beam { len = auto }  sub b : Beam { \
                          len = auto where thick } }\n";

    fn written_for_len(sub: &str) -> Option<WrittenArgument> {
        let definitions = compiled(SOURCE);
        let arguments = member_of(&definitions, "Asm", sub).arguments.clone();
        WrittenArguments::new(in_entry("Asm"), arguments)
            .for_parameter(&PathName::new("len").expect("an identifier"))
    }

    #[test]
    fn an_argument_written_auto_is_an_unknown_guarded_or_not() {
        assert_eq!(written_for_len("a"), Some(WrittenArgument::Unknown));
        assert_eq!(written_for_len("b"), Some(WrittenArgument::Unknown));
    }
}
