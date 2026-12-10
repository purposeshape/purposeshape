//! The nonce (contract 5.2): what makes the content of a result that was
//! not claimed deterministic, and is not hashed by value, unique to the
//! run that produced it, so that a reader filed under one such result is
//! never found for another made at the same key.

use crate::core_id::CoreId;
use crate::hash::Encoder;
use crate::produced::Claim;

/// One run's mark: the core it ran on and that core's serial for it. A
/// core's id is unique within the process, and a store does not outlive
/// the process (Part D), so two cores, one built on the other's store,
/// never mint the same nonce.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Nonce {
    core: CoreId,
    serial: u64,
}

impl Nonce {
    pub fn encode(self, encoder: &mut Encoder) {
        encoder.tag("nonce");
        self.core.encode(encoder);
        encoder.number(self.serial);
    }
}

/// What the content of a result not hashed by value is unique to.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Unique {
    /// Its key: a result claimed deterministic is the same from the same
    /// reads, whichever run produced it.
    ToKey,
    /// Its key and the run that produced it, by the nonce minted for it.
    ToRun(Nonce),
}

/// The nonces of one core, each handed out once.
pub(crate) struct Nonces {
    core: CoreId,
    minted: u64,
}

impl Nonces {
    pub fn of(core: CoreId) -> Self {
        Self { core, minted: 0 }
    }

    /// What a result produced with `claim` is unique to: a fresh nonce for
    /// one not claimed deterministic.
    pub fn unique(&mut self, claim: Claim) -> Unique {
        match claim {
            Claim::Deterministic => Unique::ToKey,
            Claim::NotDeterministic => {
                self.minted += 1;
                Unique::ToRun(Nonce {
                    core: self.core,
                    serial: self.minted,
                })
            }
        }
    }
}
