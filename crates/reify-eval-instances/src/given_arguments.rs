//! The arguments an instance's declarer gave it (PRD 5.4): written in its
//! declarer's text, a sub's or a keyed entry's, or, for an instance made by
//! an expression, the values it was made with (design 15.1, rule B). A root
//! is given none. The verdict on the instance's arguments is given each
//! parameter they give an argument, with the braces guard it is written
//! under, which only a written argument has, and, for one written by path,
//! the subs the path passes through below the instance.

use reify_core::PathName;

use crate::declarations::Given;
use crate::made_arguments::MadeArguments;
use crate::written_arguments::{WrittenArgument, WrittenArguments};

#[derive(Debug, Clone, Copy)]
pub(crate) enum GivenArguments<'a> {
    Written(&'a WrittenArguments),
    Made(&'a MadeArguments),
}

impl<'a> GivenArguments<'a> {
    /// The arguments of an instance bound `written` and `made`; none where
    /// it is bound neither.
    ///
    /// # Panics
    ///
    /// Where it is bound both: a declaration gives an instance one or the
    /// other.
    pub(crate) fn of(
        written: Option<&'a WrittenArguments>,
        made: Option<&'a MadeArguments>,
    ) -> Option<Self> {
        match (written, made) {
            (Some(written), None) => Some(GivenArguments::Written(written)),
            (None, Some(made)) => Some(GivenArguments::Made(made)),
            (None, None) => None,
            (Some(written), Some(made)) => panic!(
                "an instance is given written arguments or made with arguments, never both: \
                 {written:?} and {made:?}"
            ),
        }
    }

    /// Each parameter given an argument, in the order given.
    pub(crate) fn parameters(self) -> Vec<PathName> {
        match self {
            GivenArguments::Written(written) => written.parameters(),
            GivenArguments::Made(made) => made.parameters().cloned().collect(),
        }
    }

    /// The arguments its declarer wrote; none for one made with.
    pub(crate) fn written(self) -> Option<&'a WrittenArguments> {
        match self {
            GivenArguments::Written(written) => Some(written),
            GivenArguments::Made(_) => None,
        }
    }

    /// Each parameter its declarer gave an argument, with that argument's
    /// braces guard, and whether the instance's table declares it, as
    /// `declared` says; then each argument its declarer wrote by path, with
    /// the subs it passes through and its own braces guard, declared since
    /// the second output checked the name it ends at (leaf ψ₃ #12085). A
    /// line handed down by path is judged where its braces are written,
    /// never here.
    pub(crate) fn given(self, declared: impl Fn(&PathName) -> bool) -> Vec<Given> {
        match self {
            GivenArguments::Written(arguments) => {
                let by_name = arguments
                    .own_parameters()
                    .into_iter()
                    .map(|parameter| Given {
                        argument_guard: match arguments.own_for_parameter(&parameter) {
                            Some(WrittenArgument::Guarded { guard, .. }) => Some(guard.index),
                            _ => None,
                        },
                        declared: declared(&parameter),
                        through: Vec::new(),
                        parameter,
                    });
                let by_path = arguments.paths().iter().map(|path| Given {
                    parameter: path.argument.parameter.clone(),
                    argument_guard: path
                        .argument
                        .guard
                        .filter(|guard| guard.unit.is_some())
                        .map(|guard| guard.index),
                    declared: true,
                    through: path.through.clone(),
                });
                by_name.chain(by_path).collect()
            }
            GivenArguments::Made(made) => made
                .parameters()
                .map(|parameter| Given {
                    through: Vec::new(),
                    argument_guard: None,
                    declared: declared(parameter),
                    parameter: parameter.clone(),
                })
                .collect(),
        }
    }
}
