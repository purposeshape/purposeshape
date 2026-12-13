//! Which reads of a chain of nested trials (`trial_tree`) its edited
//! snapshot (`EditedSnapshot::of_chain`) speaks for.

mod tests {
    use std::collections::BTreeSet;

    use super::super::design::*;
    use super::super::edited_snapshot::EditedSnapshot;
    use super::super::reference::Reference;
    use super::super::single_view_reads;
    use super::super::trial_tree::{Chain, chains};
    use super::super::under_probe::{
        defer, follow, in_pair, k, m, n2, p, q, s2, s3, three_views,
    };
    use super::super::under_r::{at, probed, r, read};
    use super::{Compared, Nesting, compared};
    use crate::constant::constant_of;
    use crate::toy;

    /// The chains under the probe r/p whose openers are `openers`,
    /// outermost first.
    fn chains_of<'r>(reference: &'r Reference, openers: &[ModelPath]) -> Vec<Chain<'r>> {
        chains(reference, &p())
            .into_iter()
            .filter(|chain| chain.links().iter().map(|link| link.opener).eq(openers))
            .collect()
    }

    /// What `chain`'s edited snapshot speaks for, with S2 held at the
    /// solution n2 = 3 where `hold_s2`.
    fn compared_on(design: &Inputs, chain: &Chain, hold_s2: bool) -> Compared {
        let held_at = [(s2(), constant_of(toy::Solution(vec![toy::Part::Int(3)])))];
        let held = if hold_s2 { &held_at[..] } else { &[] };
        let edited =
            EditedSnapshot::of_chain(design, chain, held).expect("the chain's places are members");
        let paths: BTreeSet<ModelPath> = held.iter().map(|(path, _)| path.clone()).collect();
        compared(chain, &edited, &paths)
    }

    /// The places of `compared`'s reads, in order.
    fn places(compared: &Compared) -> Vec<ModelPath> {
        compared.reads.iter().map(|read| read.place.clone()).collect()
    }

    /// The nesting shapes of the read of `place` in `compared`.
    fn nesting_of(compared: &Compared, place: &ModelPath) -> BTreeSet<Nesting> {
        let read = compared.reads.iter().find(|read| read.place == *place);
        read.unwrap_or_else(|| panic!("{place:?} is compared: {compared:?}"))
            .nesting
            .clone()
    }

    #[test]
    fn at_depth_one_reads_reaching_openers_that_followed_the_trial_are_compared() {
        let design = three_views(false);
        let reference = probed(&design, &p());
        let [chain] = chains_of(&reference, &[p()])
            .try_into()
            .unwrap_or_else(|_| panic!("the probe tries n = 1 only"));
        let compared = compared_on(&design, &chain, false);
        assert_eq!(places(&compared), [n2(), m(), k()]);
        for place in [n2(), m()] {
            assert_eq!(
                nesting_of(&compared, &place),
                BTreeSet::from([Nesting::ReachedFollower]),
                "{place:?}"
            );
        }
        assert!(compared.reads.iter().all(|read| !read.on_loop));
    }

    #[test]
    fn at_depth_two_a_read_reaching_a_solve_deferred_to_the_probe_trial_is_compared() {
        let design = three_views(false);
        let reference = probed(&design, &p());
        let under_s2 = chains_of(&reference, &[p(), s2()]);
        let chain = under_s2.last().expect("S2's last trial, n2 = 1, holds");
        let compared = compared_on(&design, chain, false);
        assert_eq!(places(&compared), [follow(), defer()]);
        assert_eq!(
            nesting_of(&compared, &follow()),
            BTreeSet::from([Nesting::ReachedFollower]),
            "follow reaches S3, which opens its view inside two views"
        );
        assert_eq!(
            nesting_of(&compared, &defer()),
            BTreeSet::from([Nesting::ReachedDeferredFromTwoViews]),
            "defer reaches d's solve, deferred from S2's trial to the probe trial's"
        );
    }

    #[test]
    fn at_depth_three_q_is_compared_its_walk_stopping_at_n2_which_the_chain_holds() {
        let design = three_views(false);
        let reference = probed(&design, &p());
        let deepest = chains_of(&reference, &[p(), s2(), s3()]);
        assert_eq!(deepest.len(), 9);
        for chain in &deepest {
            let compared = compared_on(&design, chain, false);
            assert_eq!(places(&compared), [q()]);
            assert_eq!(
                nesting_of(&compared, &q()),
                BTreeSet::from([Nesting::ThreeViewsDeep])
            );
        }
    }

    /// The design of `three_views(false)` with S2's first constraint,
    /// follow, replaced by `follow`.
    fn with_follow(follow: Decl) -> Inputs {
        let mut design = three_views(false);
        let Some(Val::Members(group)) = design.get_mut(&named("group.m")) else {
            panic!("the group's members are an input");
        };
        group.insert(step("follow"), follow);
        design
    }

    /// The design of `three_views(false)` with follow a cell over the
    /// probe's path, passed down from r through elems and its element.
    fn follow_over_the_probe() -> Inputs {
        let mut design = with_follow(cell([passed("probe", [])]));
        let Some(Val::Members(held)) = design.get_mut(&named("r.m")) else {
            panic!("r's members are an input");
        };
        let elems = held.get_mut(&step("elems")).expect("r holds elems");
        elems.bindings.insert(String::from("probe"), read(&["p"]));
        let Some(Val::Decl(group)) = design.get_mut(&named("group")) else {
            panic!("the group's declaration is an input");
        };
        group
            .bindings
            .insert(String::from("probe"), passed("probe", []));
        design
    }

    #[test]
    fn a_read_reaching_an_opener_of_the_chain_is_not_compared() {
        let over_s2 = with_follow(cell([read(&["solve"])]));
        for design in [over_s2, follow_over_the_probe()] {
            let reference = probed(&design, &p());
            let under_s2 = chains_of(&reference, &[p(), s2()]);
            assert!(!under_s2.is_empty(), "S2 ran a trial under the probe's");
            for chain in &under_s2 {
                let compared = compared_on(&design, chain, false);
                assert!(
                    !places(&compared).contains(&follow()),
                    "follow reaches S2 or the probe: {compared:?}"
                );
            }
        }
    }

    #[test]
    fn with_s2_held_q_under_the_probe_s_trial_is_compared_as_reaching_a_held_opener() {
        let design = three_views(false);
        let reference = probed(&design, &p());
        let under_s3 = chains_of(&reference, &[p(), s3()]);
        assert_eq!(under_s3.len(), 4);
        for chain in &under_s3 {
            let held = compared_on(&design, chain, true);
            assert_eq!(places(&held), [q()]);
            assert_eq!(
                nesting_of(&held, &q()),
                BTreeSet::from([Nesting::ReachedHeldOpener])
            );
            let unheld = compared_on(&design, chain, false);
            assert!(
                places(&unheld).is_empty(),
                "without S2 held, q reaches S2, whose trials reach S3: {unheld:?}"
            );
        }
    }

    #[test]
    fn with_the_pair_ka_in_a_s_trial_reaches_a_loop() {
        let design = three_views(true);
        let reference = probed(&design, &p());
        let under_a = chains_of(&reference, &[p(), in_pair("a")]);
        assert!(!under_a.is_empty(), "a ran a trial under the probe's");
        for chain in &under_a {
            let compared = compared_on(&design, chain, false);
            let ka = compared
                .reads
                .iter()
                .find(|read| read.place == in_pair("ka"))
                .unwrap_or_else(|| panic!("ka is compared: {compared:?}"));
            assert!(
                ka.on_loop,
                "b, deferred, reads au, which a's trial holds, and neither took the other in"
            );
        }
    }

    #[test]
    fn a_chain_with_a_what_if_link_selects_what_one_view_does() {
        let design = r(
            [
                ("n", cell([input("n0")])),
                ("over_n", cell([read(&["n"]), constant(int(10))])),
                (
                    "p",
                    probe(
                        input("problem"),
                        [read(&["n"])],
                        [read(&["over_n"]), read(&["n"])],
                    ),
                ),
            ],
            [
                (named("n0"), int(1)),
                (named("problem"), problem([vec![Part::Int(2)]], 2)),
            ],
        );
        let reference = probed(&design, &at(&["p"]));
        let all = chains(&reference, &at(&["p"]));
        let [chain] = &all[..] else {
            panic!("the probe tries one candidate and nothing opens inside it");
        };
        let edited = EditedSnapshot::of_chain(&design, chain, &[]).expect("n is a member");
        let by_chain = compared(chain, &edited, &BTreeSet::new());
        let one_view = single_view_reads::compared(chain.innermost().trial, &p(), &edited);
        let by_chain_reads: Vec<(usize, ModelPath)> = by_chain
            .reads
            .iter()
            .map(|read| (read.constraint, read.place.clone()))
            .collect();
        let one_view_reads: Vec<(usize, ModelPath)> = one_view
            .reads
            .iter()
            .map(|read| (read.constraint, read.place.clone()))
            .collect();
        assert!(!one_view_reads.is_empty(), "over_n is compared");
        assert_eq!(by_chain_reads, one_view_reads);
        assert_eq!(by_chain.shapes, one_view.shapes);
        let plain = |read: &super::Read| !read.on_loop && read.nesting.is_empty();
        assert!(by_chain.reads.iter().all(plain));
    }
}
