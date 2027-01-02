//! An unknown a line reads directly that an instance below the line's own
//! decides, and how the line's definition would claim it, as the reports
//! name them (docs/prds/solve-on-the-core.md 5.7, 5.8;
//! docs/solve-specification.md 2.8; leaf ψ₅, #12089). The data alone, so
//! that a definition can hold it; [`crate::claim_lines`] makes it.

use std::fmt;

use reify_core::{DefinitionName, PathName, PathStep};

/// An unknown a line reads directly, decided below it.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct DecidedBelow {
    /// Where its value is, by steps below the instance of the definition the
    /// line is written in, as a reader writes them.
    pub at: Vec<PathStep>,
    /// The definition of the instance that decides it.
    pub decided_in: DefinitionName,
    pub claim: Claim,
}

/// How the definition a line is written in would take an unknown decided
/// below it.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum Claim {
    /// By this line in place of the sub's: the sub as written, with the
    /// claim added.
    Line(String),
    /// By no line.
    None(Unclaimable),
}

/// Why no line of a definition claims an unknown decided below it. Its text
/// says so, and what to change.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum Unclaimable {
    /// It is inside a value, not a sub.
    Value {
        value: String,
        /// The parameter the call that makes the value could be given, where
        /// the unknown is one of the value's own and that call is written in
        /// the definition's own text: not one in a function's body, where an
        /// `auto` is refused.
        parameter: Option<PathName>,
    },
    /// It is inside a value a `let` in the braces of `sub` makes. Braces
    /// hold no sub, and an `auto` in one of their `let`s is refused.
    BracesValue { value: PathName, sub: String },
    /// It is inside an element of a collection, where a path does not go.
    Collection { collection: String },
    /// Its sub is written as a call, which takes no path.
    Call { sub: String },
    /// Its sub is declared in a `match` arm, which holds a sub's name and
    /// type alone.
    MatchArm { sub: String },
    /// It is inside a sub that is `priv` to another definition.
    PrivateSub { sub: String, of: DefinitionName },
    /// It is a `let`, which nothing outside sets.
    Let { name: PathName, of: DefinitionName },
}

impl fmt::Display for Unclaimable {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Value {
                value,
                parameter: None,
            } => write!(
                f,
                "{value} is a value and a call takes no path yet; declare it as a sub to decide \
                 it here"
            ),
            Self::Value {
                value,
                parameter: Some(parameter),
            } => write!(
                f,
                "{value} is a value; write `{}: auto` in the call that makes it, or declare it \
                 as a sub, to decide it here",
                parameter.as_str()
            ),
            Self::BracesValue { value, sub } => write!(
                f,
                "{} is a value in the braces of {sub}, which hold no sub; declare it as a sub \
                 outside them to decide it here",
                value.as_str()
            ),
            Self::Collection { collection } => write!(
                f,
                "{collection} is a collection and a path goes through none yet; declare the part \
                 as a sub of its own to decide it here"
            ),
            Self::Call { sub } => write!(
                f,
                "{sub} is written as a call and a call takes no path yet; write it with braces \
                 to decide it here"
            ),
            Self::MatchArm { sub } => write!(
                f,
                "{sub} is declared in a `match` arm, where a sub takes no braces; declare it \
                 under a `where` instead to decide it here"
            ),
            Self::PrivateSub { sub, of } => write!(
                f,
                "{sub} is a `priv` sub of {}; write it there without `priv` to decide it here",
                of.name().as_str()
            ),
            Self::Let { name, of } => write!(
                f,
                "{} is a `let`, which is set where it is written; declare it as a `param` of {} \
                 to decide it here",
                name.as_str(),
                of.name().as_str()
            ),
        }
    }
}

/// A constraint of a definition's text that reads unknowns decided below it.
/// It only checks them (ruled 2026-11-25), so where it is violated or
/// undetermined its report names each, and the line that would claim it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ConstraintReads {
    /// Its typed steps below an instance of the definition: one of its own,
    /// or one of those it writes in the braces of a sub or a keyed entry,
    /// `m/braces/constraint[k]`.
    pub at: Vec<PathStep>,
    /// For one in braces, which declaration of that sub or entry writes it,
    /// of those that write the same instance, in two branches or from two
    /// traits: its position among them in table order. 0 for one of the
    /// definition's own.
    pub declaration: usize,
    /// Each unknown it reads directly that is decided below it, in the order
    /// first read; never none. Each has a line of its own.
    pub unknowns: Vec<DecidedBelow>,
}
