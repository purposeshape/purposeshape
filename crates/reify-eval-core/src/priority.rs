//! How soon the host needs what it demands (contract 2.5).

use crate::fingerprint::{Canon, Described, Fingerprinted};

/// The priority of a demanded path: of the work ready at the same time,
/// what a path of a higher priority needs starts first. A larger number is
/// a higher priority, and the default is the lowest. It orders the work,
/// and changes no answer except through a result that is not deterministic
/// (contract 11, G0).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Priority(u32);

impl Priority {
    pub(crate) const HIGHEST: Self = Self(u32::MAX);

    pub const fn new(priority: u32) -> Self {
        Self(priority)
    }

    /// Whether it is above the lowest, the default.
    pub(crate) fn is_raised(self) -> bool {
        self > Self::default()
    }
}

impl Fingerprinted for Priority {
    fn describe(&self, canon: &mut Canon) -> Described {
        let Priority(priority) = self;
        canon.number(u64::from(*priority));
        Ok(())
    }
}
