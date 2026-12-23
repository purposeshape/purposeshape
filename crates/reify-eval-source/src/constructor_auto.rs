//! An `auto` written as a constructor call's argument, named below the
//! anchor rule F gives it (PRD 5.6 item 5): data alone, so that both the
//! member table and a unit can name one.

use reify_core::{CallChain, PathName, Type};

/// An `auto` written as a constructor call's argument: the chain of the call
/// in the unit that writes it, then the argument it fills. Below its anchor
/// its site is `#chain.argument`.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct ConstructorAuto {
    pub chain: CallChain,
    pub argument: PathName,
    /// The declared type of the parameter it fills, as the compile typed
    /// the `auto` written there: what that `auto` is solved as. None where
    /// the type is an error.
    pub parameter_type: Option<Type>,
}
