//! The `GeometryKernel::reset` contract: a reset frees every handle the
//! kernel minted, never reuses an id, and leaves the kernel usable.

use reify_ir::{GeometryHandleId, GeometryKernel, TessError};

/// Assert that `kernel.reset()` frees every handle minted before it.
///
/// `mint` makes one fresh handle that `tessellate` answers. The helper mints
/// one and tessellates it, resets, and then requires that tessellating the
/// old handle is `Err(TessError::InvalidHandle(handle))`. It then mints a
/// second handle, which must have a different id (ids are never reused) and
/// must tessellate (the kernel stays usable). `tolerance` is passed to every
/// `tessellate`, so pick one the kernel meshes quickly.
///
/// Panics naming the kernel type and the handle.
pub fn assert_reset_frees_every_handle<K: GeometryKernel>(
    kernel: &mut K,
    mint: impl Fn(&mut K) -> GeometryHandleId,
    tolerance: f64,
) {
    let kernel_type = std::any::type_name::<K>();
    let before = mint(kernel);
    if let Err(e) = kernel.tessellate(before, tolerance) {
        panic!("{kernel_type}: the freshly minted handle {before:?} must tessellate: {e:?}");
    }

    kernel.reset();
    match kernel.tessellate(before, tolerance) {
        Err(TessError::InvalidHandle(refused)) if refused == before => {}
        Err(other) => panic!(
            "{kernel_type}: after reset, the pre-reset handle {before:?} must be refused with \
             TessError::InvalidHandle({before:?}); got {other:?}"
        ),
        Ok(_) => panic!(
            "{kernel_type}: reset left the pre-reset handle {before:?} live: it still tessellates"
        ),
    }

    let after = mint(kernel);
    assert_ne!(
        after, before,
        "{kernel_type}: the first handle minted after reset reuses the id {before:?}"
    );
    if let Err(e) = kernel.tessellate(after, tolerance) {
        panic!("{kernel_type}: the handle {after:?} minted after reset must tessellate: {e:?}");
    }
}

#[cfg(test)]
mod tests {
    use reify_ir::{GeometryKernel, GeometryOp};

    use super::assert_reset_frees_every_handle;
    use crate::mocks::MockGeometryKernel;
    use crate::quantities::metres;

    /// Mock's reset only counts calls, so its handles outlive the reset.
    #[test]
    #[should_panic(expected = "reset left the pre-reset handle")]
    fn a_reset_that_frees_nothing_is_caught() {
        let mut kernel = MockGeometryKernel::new().strict_handles();
        assert_reset_frees_every_handle(
            &mut kernel,
            |k| {
                k.execute(&GeometryOp::Box {
                    size_x: metres(0.01),
                    size_y: metres(0.02),
                    size_z: metres(0.03),
                })
                .expect("Mock executes a Box")
                .id
            },
            0.1,
        );
    }
}
