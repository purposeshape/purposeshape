// OCCT version probes; see occt_runtime_probe.h and src/runtime_version.rs.

#include "occt_runtime_probe.h"

#include "reify-kernel-occt/src/runtime_version.rs.h"

#include <Standard.hxx>
#include <Standard_Version.hxx>

namespace occt {

rust::String occt_compiled_version() {
    return rust::String(OCC_VERSION_COMPLETE);
}

std::size_t occt_tkernel_probe_address() {
    return reinterpret_cast<std::size_t>(&Standard::Allocate);
}

}  // namespace occt
