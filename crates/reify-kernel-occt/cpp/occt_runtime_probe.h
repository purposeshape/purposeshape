#pragma once

// The OCCT version the wrapper was compiled against, and which libTKernel copy
// its calls bind into at runtime; see src/runtime_version.rs (task #7440).
//
// This header only declares the entry points. It does not include the bridge's
// generated header: that header includes this one.

#include <cstddef>

#include "rust/cxx.h"

namespace occt {

// OCC_VERSION_COMPLETE from the Standard_Version.hxx this TU compiled with.
rust::String occt_compiled_version();

// The address of Standard::Allocate as this TU resolves it. The TU is
// position-independent, so the address is read through its GOT, which the
// dynamic loader filled by global lookup: it lies inside whichever libTKernel
// copy the wrapper's own OCCT calls bind into.
std::size_t occt_tkernel_probe_address();

}  // namespace occt
