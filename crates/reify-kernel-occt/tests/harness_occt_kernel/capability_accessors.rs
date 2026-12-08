//! The capabilities `OcctKernelHandle` serves are exactly the sub-traits its
//! source implements, and its flat capability overrides agree with them.

#![cfg(has_occt)]

use std::collections::BTreeSet;

use reify_ir::KernelCapability;
use reify_kernel_occt::OcctKernelHandle;
use reify_test_support::kernel_capabilities::{
    assert_served_capabilities_match_source, served_capabilities,
};

#[test]
fn occt_serves_exactly_the_capabilities_it_overrides() {
    let mut k = OcctKernelHandle::spawn();
    assert_served_capabilities_match_source(
        &mut k,
        include_str!("../../src/handle.rs"),
        "OcctKernelHandle",
    );
    assert_eq!(
        served_capabilities(&mut k),
        BTreeSet::from([
            KernelCapability::TopologyExtraction,
            KernelCapability::MultiBody,
            KernelCapability::OpHistory,
            KernelCapability::BRepProbe,
            KernelCapability::BatchQuery,
            KernelCapability::OptionedExport,
            KernelCapability::TopologyTessellation,
            KernelCapability::ShapeRelease,
        ]),
    );
}
