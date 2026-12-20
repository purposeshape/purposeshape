//! The OCCT version this crate is stamped with, compiled against and bound to
//! at runtime agree (task #7440).
//!
//! The reify process loads OCCT twice: system 7.8 directly, and the deps
//! tree's 7.9 through libgmsh. These tests pin the compile-time half of that
//! guard: `OCCT_KERNEL_VERSION` is the version the C++ wrapper was compiled
//! against, and that version is the linked SONAME's at major.minor.

/// The first two dot segments: the SONAME/ABI unit, as
/// `scripts/check-manifold-deps.sh`'s `occt_majmin` projects it.
fn major_minor(version: &str) -> Vec<&str> {
    version.split('.').take(2).collect()
}

#[test]
fn kernel_version_stamp_is_the_version_the_wrapper_compiled_against() {
    assert_eq!(
        crate::OCCT_KERNEL_VERSION,
        crate::runtime_version::compiled_occt_version_from_wrapper(),
        "OCCT_KERNEL_VERSION must be the OCC_VERSION_COMPLETE the C++ wrapper \
         translation units were compiled with, not a literal"
    );
}

#[test]
fn kernel_version_stamp_matches_the_linked_soname_at_major_minor() {
    assert_eq!(
        major_minor(crate::OCCT_KERNEL_VERSION),
        major_minor(crate::occt_soname()),
        "OCCT_KERNEL_VERSION {} must agree at major.minor with the SONAME \
         build.rs linked ({})",
        crate::OCCT_KERNEL_VERSION,
        crate::occt_soname()
    );
}
