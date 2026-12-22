//! Rule Q7, a box is held exactly while a holder the family names holds
//! it: a pure function of a reading of the record and of the holders a
//! model names for the one box the family follows. Every other box of the
//! core is held by no named holder.

use std::fmt;
use std::thread::ThreadId;

use crate::held_record::{Moment, Reading, Thing};

use super::held_by::{Holder, in_words};

/// A box held otherwise than the model says.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct HeldOtherwise {
    pub thing: Thing,
    pub made: Moment,
    pub let_go: Option<Moment>,
    pub named: Vec<Holder>,
}

impl fmt::Display for HeldOtherwise {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        writeln!(
            f,
            "Q7: a box is held exactly while a holder the model names holds it"
        )?;
        let (thing, made) = (self.thing, self.made);
        match self.let_go {
            None => write!(
                f,
                "  broken: {thing}, made {made}, is held, and the model names no holder of it"
            ),
            Some(let_go) => write!(
                f,
                "  broken: {thing}, made {made}, was let go {let_go}, and the model says {} \
                 still hold it",
                in_words(&self.named)
            ),
        }
    }
}

/// Each box of the core whose resources run on `core` held otherwise than
/// `holders`, the model's holders of `the_box`, and no holder of any other
/// box, say.
pub fn held_as_named(
    reading: &Reading,
    core: &[ThreadId],
    the_box: Thing,
    holders: &[Holder],
) -> Vec<HeldOtherwise> {
    reading
        .lives()
        .into_iter()
        .filter_map(|life| {
            let made = life.made.filter(|made| core.contains(&made.on))?;
            let named = if life.thing == the_box {
                holders.to_vec()
            } else {
                Vec::new()
            };
            (life.held() == named.is_empty()).then_some(HeldOtherwise {
                thing: life.thing,
                made,
                let_go: life.let_go,
                named,
            })
        })
        .collect()
}
