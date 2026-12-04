//! The OCCT-backed `ForeignModuleProvider` for STEP assemblies: reads a STEP
//! file through `reify-kernel-occt`, measures its parts, and generates the
//! foreign module through `reify-foreign-module`
//! (`docs/prds/v0_6/step-assembly-import.md` §5 C3, D11).
