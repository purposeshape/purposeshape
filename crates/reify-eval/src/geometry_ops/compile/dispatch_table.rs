//! `lock_dispatch_table!`, the compile-time length lock every family's
//! `*_COMPILERS` table carries beside its declaration.

/// Locks `$table`'s length to `$kind::VARIANT_COUNT` at compile time, so a variant
/// added to or removed from the kind enum without a matching dispatch-table row (or
/// vice versa) fails `cargo check` instead of only surfacing later as a `lookup_*`
/// miss at runtime.
macro_rules! lock_dispatch_table {
    ($table:ident, $kind:ty) => {
        const _: () = assert!(
            $table.len() == <$kind>::VARIANT_COUNT,
            concat!(
                stringify!($table),
                " / ",
                stringify!($kind),
                "::VARIANT_COUNT mismatch — a variant was added or removed without \
                 updating this production dispatch table"
            )
        );
    };
}

pub(super) use lock_dispatch_table;
