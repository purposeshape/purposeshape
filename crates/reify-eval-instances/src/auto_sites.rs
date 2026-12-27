//! The one construction of an unknown's site from where it is written
//! (rule F; PRD 5.6 item 5): an anchor, the owner's member or keyed entry;
//! then, for a unit written as an argument, that argument; then, for an
//! `auto` written as a constructor call's argument inside the unit, the
//! call's chain and the argument it fills. So a sub's `auto` argument is at
//! `/auto[sub.parameter]`, a connector's at `/auto[connect[k].parameter]`, a
//! `let`'s constructor `auto` at
//! `/auto[let#chain.argument]`, and one in a sub's call-form argument at
//! `/auto[sub.parameter#chain.argument]`. An `auto` written by path in a
//! sub's braces, a claim (leaf ψ₄, introduced by #12087), is at the sub,
//! then one argument per hop, then the parameter: `/auto[m.leaf.t]`. A
//! sub's placement written `at auto` is no unit's: it is at
//! `/auto[sub/at]`.

use reify_core::{AutoAnchor, AutoSite, AutoSiteSegment, PathName};
use reify_eval_source::{ConstructorAuto, Member};

/// Where the unknowns one unit writes are named.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub(crate) struct AutosAt {
    anchor: AutoAnchor,
    /// The argument the unit is written as, where it is one: its parameter,
    /// after the hops of the path it is written by, where it is written by
    /// one. Empty for a member's own expression.
    argument: Vec<PathName>,
}

impl AutosAt {
    /// Those of `member`'s own unit, where it writes any: reify-eval-source
    /// records a member's constructor `auto`s only where rule F anchors its
    /// own unit, so this derives the prefix and does not decide the anchor.
    pub(crate) fn of_own_unit(member: &Member) -> Option<Self> {
        let name = member.name.as_ref()?;
        (!member.constructor_autos.is_empty()).then(|| Self::of_member(name))
    }

    /// Those of the member `name`'s own expression.
    pub(crate) fn of_member(name: &PathName) -> Self {
        Self {
            anchor: AutoAnchor::Member {
                name: name.clone(),
                key: None,
            },
            argument: Vec::new(),
        }
    }

    /// Those of the argument for `parameter` written for what `anchor`
    /// names: a sub, a keyed collection's entry, or a connect's connector.
    pub(crate) fn of_argument(anchor: &AutoAnchor, parameter: &PathName) -> Self {
        Self::of_path(anchor, &[], parameter)
    }

    /// Those of the argument for `parameter` written by the path `through`
    /// in the braces of what `anchor` names, a sub or a keyed collection's
    /// entry; by name where `through` is empty.
    pub(crate) fn of_path(anchor: &AutoAnchor, through: &[PathName], parameter: &PathName) -> Self {
        Self {
            anchor: anchor.clone(),
            argument: through.iter().chain([parameter]).cloned().collect(),
        }
    }

    /// The site of an `auto` written as the whole argument; `None` for a
    /// member's own expression, which is no argument.
    pub(crate) fn whole_argument(&self) -> Option<AutoSite> {
        (!self.argument.is_empty()).then(|| self.ending_in(Vec::new()))
    }

    /// The site of `auto`, written as a constructor call's argument in the
    /// unit.
    pub(crate) fn site(&self, auto: &ConstructorAuto) -> AutoSite {
        self.ending_in(vec![
            AutoSiteSegment::Chain(auto.chain.clone()),
            AutoSiteSegment::Argument(auto.argument.clone()),
        ])
    }

    /// The site of the sub `name`'s placement written `at auto`.
    pub(crate) fn placement_of(name: &PathName) -> AutoSite {
        AutoSite::new(
            AutoAnchor::Member {
                name: name.clone(),
                key: None,
            },
            vec![AutoSiteSegment::Placement],
        )
        .expect("a placement is a whole site")
    }

    fn ending_in(&self, last: Vec<AutoSiteSegment>) -> AutoSite {
        let segments: Vec<AutoSiteSegment> = self
            .argument
            .iter()
            .cloned()
            .map(AutoSiteSegment::Argument)
            .chain(last)
            .collect();
        AutoSite::new(self.anchor.clone(), segments)
            .expect("an argument, or a chain then the argument it fills, is a whole site")
    }
}
