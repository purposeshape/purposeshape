//! Geometry operation compilation: evaluates `CompiledGeometryOp` into runtime
//! `GeometryOp`.
//!
//! The compile partition of `geometry_ops` moves here from `geometry_ops.rs`,
//! one op family per child file, each with its `*_COMPILERS` dispatch table.

#[cfg(test)]
mod tests;

#[cfg(test)]
mod dispatch_table_uniqueness;
