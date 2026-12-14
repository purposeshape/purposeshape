#include "boolean_progress_indicator.h"

#include <cmath>
#include <cstring>

namespace occt {

namespace {

// Publish when the overall position moved this far, when this long has passed,
// or when the phase changed, whichever comes first.
constexpr double kMinPositionStep = 0.002;
constexpr auto kMinPublishInterval = std::chrono::milliseconds(50);

// The innermost scope with a name, walking out from `scope`; null when none has one.
const Message_ProgressScope* innermost_named(const Message_ProgressScope& scope) {
    for (const Message_ProgressScope* s = &scope; s != nullptr; s = s->Parent()) {
        const char* name = s->Name();
        if (name != nullptr && *name != '\0') {
            return s;
        }
    }
    return nullptr;
}

} // anonymous namespace

ReifyBooleanProgress::ReifyBooleanProgress(const BooleanProgressPort& port) : port_(port) {}

bool ReifyBooleanProgress::cancelled() const {
    return break_latched_.load(std::memory_order_relaxed) || port_.is_cancelled();
}

Standard_Boolean ReifyBooleanProgress::UserBreak() {
    if (port_.cancel_requested()) {
        break_latched_.store(true, std::memory_order_relaxed);
    }
    return break_latched_.load(std::memory_order_relaxed);
}

void ReifyBooleanProgress::Show(const Message_ProgressScope& scope, const Standard_Boolean is_force) {
    if (break_latched_.load(std::memory_order_relaxed)) {
        return;
    }
    const Message_ProgressScope* named = innermost_named(scope);
    if (named == nullptr) {
        return;
    }
    const char* phase = named->Name();
    const double position = GetPosition();
    const auto now = std::chrono::steady_clock::now();
    const bool due = is_force || last_phase_ != phase ||
                     std::fabs(position - last_position_) >= kMinPositionStep ||
                     now - last_publish_ >= kMinPublishInterval;
    if (!due) {
        return;
    }
    last_position_ = position;
    last_publish_ = now;
    last_phase_ = phase;
    port_.publish_progress(
        position,
        rust::Slice<const uint8_t>(reinterpret_cast<const uint8_t*>(phase), std::strlen(phase)),
        named->Value(), named->MaxValue());
}

BooleanBuildProgress::BooleanBuildProgress(const BooleanProgressPort& port)
    : indicator_(port.is_controlled() ? new ReifyBooleanProgress(port) : nullptr) {}

Message_ProgressRange BooleanBuildProgress::start() {
    return indicator_.IsNull() ? Message_ProgressRange() : indicator_->Start();
}

void BooleanBuildProgress::throw_if_cancelled(const char* where) {
    if (!indicator_.IsNull() && indicator_->cancelled()) {
        throw BooleanCancelled(std::string(where) + ": cancelled");
    }
}

} // namespace occt
