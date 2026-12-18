//! The permutations several tests ask in: a test that checks an answer does
//! not depend on the order its paths are asked in asks them in every order.

/// Every order of `0..count`.
pub fn orders(count: usize) -> Vec<Vec<usize>> {
    let Some(last) = count.checked_sub(1) else {
        return vec![Vec::new()];
    };
    orders(last)
        .into_iter()
        .flat_map(|order| {
            (0..count).map(move |at| {
                let mut order = order.clone();
                order.insert(at, last);
                order
            })
        })
        .collect()
}

#[test]
fn orders_gives_each_permutation_once() {
    assert_eq!(orders(0), vec![Vec::<usize>::new()], "one order of nothing");
    for count in 1..=5 {
        let every = orders(count);
        let factorial: usize = (1..=count).product();
        assert_eq!(every.len(), factorial, "{count}! orders of {count}");
        let distinct: std::collections::BTreeSet<&Vec<usize>> = every.iter().collect();
        assert_eq!(distinct.len(), every.len(), "no order of {count} twice");
        for order in &every {
            let mut sorted = order.clone();
            sorted.sort_unstable();
            assert_eq!(
                sorted,
                (0..count).collect::<Vec<_>>(),
                "{order:?} is an order of 0..{count}"
            );
        }
    }
}
