use super::*;
use crate::geometry_id::GeometryHandleId;

type Shared<'a> = GeometryOpParents<&'a GeometryHandleId, &'a [GeometryHandleId]>;

fn ids(parents: Shared<'_>) -> Vec<GeometryHandleId> {
    parents.into_iter().copied().collect()
}

#[test]
fn role_names_the_parent_role_of_each_shape() {
    let h = GeometryHandleId(1);
    let profiles = [GeometryHandleId(2)];
    let operands = [GeometryHandleId(3), GeometryHandleId(4)];
    let cases: [(Shared<'_>, ParentRole); 7] = [
        (GeometryOpParents::None, ParentRole::None),
        (
            GeometryOpParents::Pair {
                left: &h,
                right: &h,
            },
            ParentRole::Pair,
        ),
        (
            GeometryOpParents::SingleTarget(&h),
            ParentRole::SingleTarget,
        ),
        (
            GeometryOpParents::SingleProfile(&h),
            ParentRole::SingleProfile,
        ),
        (
            GeometryOpParents::VariadicProfiles(&profiles),
            ParentRole::VariadicProfiles,
        ),
        (
            GeometryOpParents::TopologySelector(&h),
            ParentRole::TopologySelector,
        ),
        (
            GeometryOpParents::VariadicOperands(&operands),
            ParentRole::VariadicOperands,
        ),
    ];
    for (parents, expected) in cases {
        assert_eq!(parents.role(), expected, "role of {parents:?}");
    }
}

#[test]
fn into_iter_yields_each_shapes_handles_in_field_order() {
    let h1 = GeometryHandleId(1);
    let h2 = GeometryHandleId(2);
    let h3 = GeometryHandleId(3);
    let profiles = [h1, h2, h3];

    assert_eq!(ids(GeometryOpParents::None), Vec::<GeometryHandleId>::new());
    assert_eq!(
        ids(GeometryOpParents::Pair {
            left: &h1,
            right: &h2,
        }),
        vec![h1, h2],
        "Pair yields left before right"
    );
    assert_eq!(ids(GeometryOpParents::SingleTarget(&h1)), vec![h1]);
    assert_eq!(ids(GeometryOpParents::SingleProfile(&h1)), vec![h1]);
    assert_eq!(ids(GeometryOpParents::TopologySelector(&h1)), vec![h1]);
    assert_eq!(
        ids(GeometryOpParents::VariadicProfiles(&profiles)),
        vec![h1, h2, h3]
    );
    assert_eq!(
        ids(GeometryOpParents::VariadicProfiles(&[])),
        Vec::<GeometryHandleId>::new()
    );
    assert_eq!(
        ids(GeometryOpParents::VariadicOperands(&profiles)),
        vec![h1, h2, h3],
        "VariadicOperands yields the base, then every tool, in order"
    );
}

#[test]
fn into_iter_over_mut_handles_rewrites_them_in_place() {
    let mut a = GeometryHandleId(1);
    let mut b = GeometryHandleId(2);
    let pair: GeometryOpParents<&mut GeometryHandleId, &mut [GeometryHandleId]> =
        GeometryOpParents::Pair {
            left: &mut a,
            right: &mut b,
        };
    for h in pair {
        *h = GeometryHandleId(h.0 + 100);
    }
    assert_eq!((a, b), (GeometryHandleId(101), GeometryHandleId(102)));

    let mut v = vec![GeometryHandleId(3), GeometryHandleId(4)];
    let profiles: GeometryOpParents<&mut GeometryHandleId, &mut [GeometryHandleId]> =
        GeometryOpParents::VariadicProfiles(&mut v[..]);
    for h in profiles {
        *h = GeometryHandleId(h.0 + 100);
    }
    assert_eq!(v, vec![GeometryHandleId(103), GeometryHandleId(104)]);
}
