use reify_build_utils::NativeDep;

fn main() {
    // Mechanism A″ (task #5192): the tbb pin goes first so it leads the
    // worker's RUNPATH, ahead of the gmsh directories emitted after it.
    reify_build_utils::emit_tbb_pin_for_bins();
    reify_build_utils::emit_rpath_for_bins(NativeDep::Gmsh);
}
