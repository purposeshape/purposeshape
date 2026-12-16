//! The check that what a result holds inside a resource is released once,
//! on that resource's thread, after its last holder lets go, and is never
//! used after (statement T10), judged from a world's record of what
//! happens to the things its resources make (`held_record`).

pub mod rules;
