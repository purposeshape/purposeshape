#pragma once

// The progress indicator every BOP Build() carries: OCCT polls it for a user
// break and reports its progress through it, and it forwards both to the op's
// BooleanProgressPort (src/boolean_progress.rs).
//
// A break, once seen, is LATCHED for the rest of the Build: OCCT can report
// IsDone() == true for a Build it broke off, with a wrong result, so the caller
// must learn of the break from the indicator, never from OCCT's status.

#include "reify-kernel-occt/src/ffi.rs.h"

#include <atomic>
#include <chrono>
#include <stdexcept>
#include <string>

#include <Message_ProgressIndicator.hxx>
#include <Message_ProgressRange.hxx>
#include <Message_ProgressScope.hxx>

namespace occt {

// Thrown when a cancelled Build's result would otherwise be used.
struct BooleanCancelled : std::runtime_error {
    using std::runtime_error::runtime_error;
};

class ReifyBooleanProgress : public Message_ProgressIndicator {
public:
    explicit ReifyBooleanProgress(const BooleanProgressPort& port);

    // Whether a break has been seen, or the op has been cancelled since. Not a
    // poll: the port does not count it.
    bool cancelled() const;

protected:
    // Called concurrently from OCCT worker threads with no lock held. Every
    // call is one poll of the port, latched or not, so a test-fixtures probe
    // sees how long a broken-off Build keeps running.
    Standard_Boolean UserBreak() override;

    // Called under the indicator's own mutex, so it must never call back into
    // anything that advances a scope.
    void Show(const Message_ProgressScope& scope, const Standard_Boolean is_force) override;

private:
    const BooleanProgressPort& port_;
    std::atomic<bool> break_latched_{false};

    // Guarded by the indicator's mutex: only Show reads or writes them.
    double last_position_ = -1.0;
    std::chrono::steady_clock::time_point last_publish_{};
    std::string last_phase_;
};

// One Build's indicator, alive until the op's result has left the C++ side.
// An uncontrolled port gets none: its Build runs on an empty range, as every
// Build did before progress existed.
class BooleanBuildProgress {
public:
    explicit BooleanBuildProgress(const BooleanProgressPort& port);

    // The root range to hand to Build().
    Message_ProgressRange start();

    // Throws BooleanCancelled naming `where` once the op has been cancelled.
    // Never throws for an uncontrolled port.
    void throw_if_cancelled(const char* where);

private:
    Handle(ReifyBooleanProgress) indicator_;
};

} // namespace occt
