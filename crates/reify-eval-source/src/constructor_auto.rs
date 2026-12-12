//! An `auto` written as a constructor call's argument, named below the
//! anchor rule F gives it (PRD 5.6 item 5): data alone, so that both the
//! member table and a unit can name one.

use reify_core::{CallChain, PathName};

/// An `auto` written as a constructor call's argument: the chain of the call
/// in the unit that writes it, then the argument it fills. Below its anchor
/// its site is `#chain.argument`.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct ConstructorAuto {
    pub chain: CallChain,
    pub argument: PathName,
}
