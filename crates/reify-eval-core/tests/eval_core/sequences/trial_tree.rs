//! The trials nested under a view-opener's trials, as chains: a trial of
//! the opener, then a trial of an opener that ran inside it, and so on, to
//! whatever depth the reference reached (no constant caps it, PRD 12.1
//! rule 7). Each link is a view-opener and one of its trials, outermost
//! first, and each opener ran in the trial of the link before it, the
//! outermost in the chain's own reference. A view-opener a trial deferred
//! ran its trials where it was worked out, an enclosing reference, so it
//! heads chains there.

use super::design::ModelPath;
use super::reference::{Reference, Trial};

/// One link of a chain: a view-opener, one of its trials, and which of its
/// trials that is, in the order it ran them.
#[derive(Clone, Copy)]
pub struct Link<'r> {
    pub opener: &'r ModelPath,
    pub trial: &'r Trial,
    pub index: usize,
}

/// Trials nested one in another: the reference the outermost opener ran
/// in, and the links, outermost first.
#[derive(Clone)]
pub struct Chain<'r> {
    root: &'r Reference,
    links: Vec<Link<'r>>,
}

impl<'r> Chain<'r> {
    /// How many trials deep the chain is.
    pub fn depth(&self) -> usize {
        self.links.len()
    }

    /// The links, outermost first.
    pub fn links(&self) -> &[Link<'r>] {
        &self.links
    }

    /// The innermost link.
    pub fn innermost(&self) -> Link<'r> {
        *self.links.last().expect("a chain has a link")
    }

    /// The chain without its innermost link; none for a chain of one.
    pub fn enclosing(&self) -> Option<Chain<'r>> {
        let (_, outer) = self.links.split_last()?;
        (!outer.is_empty()).then(|| Chain {
            root: self.root,
            links: outer.to_vec(),
        })
    }

    /// The reference the opener of link `at` ran in: the chain's own for
    /// the outermost, else the trial of the link before it.
    pub fn ran_in(&self, at: usize) -> &'r Reference {
        match at.checked_sub(1) {
            None => self.root,
            Some(before) => self.links[before].trial.reference(),
        }
    }

    /// The nearest reference outward from the one the innermost link's
    /// opener ran in whose trace worked the view-opener at `deferred` out:
    /// where its work reached a place or it ran trials.
    pub fn worked_out_in(&self, deferred: &ModelPath) -> Option<&'r Reference> {
        (0..self.depth())
            .rev()
            .map(|at| self.ran_in(at))
            .find(|reference| {
                !reference.reached_by(deferred).is_empty() || !reference.trials(deferred).is_empty()
            })
    }
}

/// Every chain under the view-opener at `opener`, which ran in
/// `reference`: each of its trials, and every chain under each opener
/// that ran trials inside one, to whatever depth the reference reached.
pub fn chains<'r>(reference: &'r Reference, opener: &ModelPath) -> Vec<Chain<'r>> {
    let mut found = Vec::new();
    let mut outer = Chain {
        root: reference,
        links: Vec::new(),
    };
    let tried = reference.openers_tried().find(|(path, _)| *path == opener);
    if let Some((opener, _)) = tried {
        extend(&mut outer, reference, opener, &mut found);
    }
    found
}

/// Pushes to `found` each chain `outer` gains by a trial of the opener at
/// `opener`, which ran in `ran_in`, and every chain under it.
fn extend<'r>(
    outer: &mut Chain<'r>,
    ran_in: &'r Reference,
    opener: &'r ModelPath,
    found: &mut Vec<Chain<'r>>,
) {
    for (index, trial) in ran_in.trials(opener).iter().enumerate() {
        outer.links.push(Link {
            opener,
            trial,
            index,
        });
        found.push(outer.clone());
        for (inner, _) in trial.reference().openers_tried() {
            extend(outer, trial.reference(), inner, found);
        }
        outer.links.pop();
    }
}

mod tests {
    use std::collections::BTreeMap;
    use std::ptr;

    use super::super::design::ModelPath;
    use super::super::under_probe::{d_solve, in_pair, p, s2, s3, three_views};
    use super::super::under_r::probed;
    use super::chains;

    #[test]
    fn the_chains_under_the_probe_name_their_openers_outermost_first() {
        let reference = probed(&three_views(false), &p());
        let mut counted: BTreeMap<Vec<ModelPath>, usize> = BTreeMap::new();
        for chain in chains(&reference, &p()) {
            let openers = chain.links().iter().map(|link| link.opener.clone());
            *counted.entry(openers.collect()).or_default() += 1;
            assert_eq!(chain.depth(), chain.links().len());
        }
        let expected = BTreeMap::from([
            (vec![p()], 1),
            (vec![p(), s2()], 3),
            (vec![p(), d_solve()], 1),
            (vec![p(), s3()], 4),
            (vec![p(), s2(), s3()], 2 + 3 + 4),
        ]);
        assert_eq!(
            counted, expected,
            "S2 tries 3, 2, 1; S3 counting 1 tries m = 0 to 3, counting 2 up to 2, counting 3 \
             up to 1; d's solve holds at its first candidate"
        );
    }

    #[test]
    fn a_solve_deferred_from_s2_s_trial_is_worked_out_in_the_probe_trial_s_reference() {
        let reference = probed(&three_views(false), &p());
        let probe_trial = reference.trials(&p())[0].reference();
        let under_s2 = chains(&reference, &p()).into_iter().filter(|chain| {
            let openers: Vec<&ModelPath> = chain.links().iter().map(|link| link.opener).collect();
            openers == [&p(), &s2()]
        });
        let mut seen = 0;
        for chain in under_s2 {
            seen += 1;
            let worked = chain
                .worked_out_in(&d_solve())
                .expect("d's solve is worked out");
            assert!(
                ptr::eq(worked, probe_trial),
                "not in the snapshot's reference"
            );
        }
        assert_eq!(seen, 3);
    }

    #[test]
    fn with_the_pair_b_deferred_from_a_s_trial_is_worked_out_in_the_probe_trial_s_reference() {
        let reference = probed(&three_views(true), &p());
        let probe_trial = reference.trials(&p())[0].reference();
        let under_a = chains(&reference, &p()).into_iter().filter(|chain| {
            let openers: Vec<&ModelPath> = chain.links().iter().map(|link| link.opener).collect();
            openers == [&p(), &in_pair("a")]
        });
        let mut seen = 0;
        for chain in under_a {
            seen += 1;
            let worked = chain.worked_out_in(&in_pair("b")).expect("b is worked out");
            assert!(ptr::eq(worked, probe_trial));
        }
        assert!(seen > 0, "a ran a trial under the probe's");
    }

    #[test]
    fn the_enclosing_chain_of_a_chain_of_three_is_its_first_two_links() {
        let reference = probed(&three_views(false), &p());
        let all = chains(&reference, &p());
        let three = all
            .iter()
            .find(|chain| chain.depth() == 3)
            .expect("a chain of three");
        assert_eq!(three.innermost().opener, &s3());
        let enclosing = three
            .enclosing()
            .expect("a chain of three has an enclosing chain");
        assert_eq!(enclosing.depth(), 2);
        assert_eq!(enclosing.innermost().opener, &s2());
        for (outer, inner) in enclosing.links().iter().zip(three.links()) {
            assert_eq!(outer.opener, inner.opener);
            assert_eq!(outer.index, inner.index);
            assert!(ptr::eq(outer.trial, inner.trial));
        }
        let one = all
            .iter()
            .find(|chain| chain.depth() == 1)
            .expect("the probe's chain");
        assert!(one.enclosing().is_none());
    }
}
