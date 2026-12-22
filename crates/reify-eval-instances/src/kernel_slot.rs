#[cfg(test)]
mod tests {
    use reify_eval_core::KindId;

    use super::KernelSlot;

    const REALIZE: KindId = KindId("instances.test.realize");
    const TESSELLATE: KindId = KindId("instances.test.tessellate");
    const VOLUME: KindId = KindId("instances.test.volume");

    /// An empty slot names no kind for a member's `brep` or `mesh`, nor
    /// for any call.
    #[test]
    fn an_empty_slot_names_no_kind() {
        let slot = KernelSlot::empty();
        assert_eq!(slot.brep(), None);
        assert_eq!(slot.mesh(), None);
        assert_eq!(slot.call("volume"), None);
        assert_eq!(slot.call("distance"), None);
    }

    /// Each builder names its kind, and only that one.
    #[test]
    fn each_builder_names_its_kind() {
        let slot = KernelSlot::empty()
            .with_brep(REALIZE)
            .with_mesh(TESSELLATE)
            .with_call("volume", VOLUME);
        assert_eq!(slot.brep(), Some(REALIZE));
        assert_eq!(slot.mesh(), Some(TESSELLATE));
        assert_eq!(slot.call("volume"), Some(VOLUME));
        assert_eq!(slot.call("distance"), None);
    }

    /// Two slots that differ in one id differ in content, so a table of
    /// member kinds holding either is a different input.
    #[test]
    fn slots_differing_in_one_id_differ_in_content() {
        let with = |kind| {
            KernelSlot::empty()
                .with_brep(REALIZE)
                .with_call("volume", kind)
        };
        assert_ne!(with(VOLUME).content(), with(TESSELLATE).content());
        assert_ne!(
            KernelSlot::empty().with_brep(REALIZE).content(),
            KernelSlot::empty().with_mesh(REALIZE).content()
        );
        assert_eq!(with(VOLUME).content(), with(VOLUME).content());
    }
}
