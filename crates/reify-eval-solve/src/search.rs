//! The proposal interface (docs/prds/solve-on-the-core.md section 5.5 step
//! 3): what a search proposes for a part. Only a trial accepts, so a
//! search's claim is never an answer: the body tries each proposal once,
//! in the order given, and acceptance alone judges it (5.5 step 5). The
//! reference ([`crate::reference::Reference`]) is the one search built;
//! leaf λ (#11848) widens the interface for searches that are told what
//! each trial showed (PRD section 15, point 4).
//!
//! A search declares the rows of the settings table it reads
//! ([`Search::SETTINGS`], section 5.10), and is given their values, so a
//! solve is stored under exactly the settings its search reads. Where one
//! runs out before the search has proposed every candidate it has, the
//! search says so ([`Proposals::stopped`]), and its part answers "none
//! found", naming the setting.

use reify_eval_instances::StoppedBy;
use reify_ir::Value;

use crate::setting_inputs::ReadSettings;
use crate::settings::Setting;

/// A search: the candidates it proposes for a part, each one value per
/// unknown of the part in the part's order, in a fixed order.
pub(crate) trait Search: 'static {
    /// The rows of the settings table the search reads.
    const SETTINGS: &'static [Setting];

    /// The candidates proposed for a part whose unknowns have the listed
    /// values `lists`, one list per unknown in the part's order, under
    /// `settings`, which holds the rows of [`Self::SETTINGS`].
    fn proposals(lists: &[Vec<Value>], settings: &ReadSettings) -> Proposals;
}

/// What a search proposes for a part: its candidates, and what stopped
/// it, where it stopped before it proposed every candidate it has.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Proposals {
    pub(crate) candidates: Vec<Vec<Value>>,
    pub(crate) stopped: Option<StoppedBy>,
}
