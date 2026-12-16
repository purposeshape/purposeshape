use super::*;

#[test]
fn list_engagement_not_engaged_on_none() {
    assert_eq!(list_engagement(None), Engagement::<&Type>::NotEngaged);
}

#[test]
fn list_engagement_resolve_on_matching_list() {
    let ty = Type::List(Box::new(Type::Int));
    let elem = Type::Int;
    assert_eq!(list_engagement(Some(&ty)), Engagement::Resolve(&elem));
}

#[test]
fn list_engagement_kind_mismatch_on_non_list() {
    let ty = Type::Int;
    assert_eq!(list_engagement(Some(&ty)), Engagement::<&Type>::KindMismatch);
}

#[test]
fn set_engagement_not_engaged_on_none() {
    assert_eq!(set_engagement(None), Engagement::<&Type>::NotEngaged);
}

#[test]
fn set_engagement_resolve_on_matching_set() {
    let ty = Type::Set(Box::new(Type::Int));
    let elem = Type::Int;
    assert_eq!(set_engagement(Some(&ty)), Engagement::Resolve(&elem));
}

#[test]
fn set_engagement_kind_mismatch_on_non_set() {
    let ty = Type::Int;
    assert_eq!(set_engagement(Some(&ty)), Engagement::<&Type>::KindMismatch);
}

#[test]
fn map_engagement_not_engaged_on_none() {
    assert_eq!(map_engagement(None), Engagement::<(&Type, &Type)>::NotEngaged);
}

#[test]
fn map_engagement_resolve_on_matching_map() {
    let ty = Type::Map(Box::new(Type::String), Box::new(Type::Int));
    let k = Type::String;
    let v = Type::Int;
    assert_eq!(map_engagement(Some(&ty)), Engagement::Resolve((&k, &v)));
}

#[test]
fn map_engagement_kind_mismatch_on_non_map() {
    let ty = Type::List(Box::new(Type::Int));
    assert_eq!(map_engagement(Some(&ty)), Engagement::<(&Type, &Type)>::KindMismatch);
}
