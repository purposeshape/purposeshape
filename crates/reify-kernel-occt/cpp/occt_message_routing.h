#pragma once

// Routes OCCT's process-global Message::DefaultMessenger() off std::cout and
// into Rust `tracing` (target "occt"); see src/occt_messages.rs.
//
// This header only declares the entry point. It deliberately does not include
// the bridge's generated header: that header includes this one.

namespace occt {

// Replace the default messenger's std::cout printer with one that forwards
// every message to occt::forward_occt_message. Idempotent and thread-safe:
// the replacement happens once per process.
void route_occt_messages_to_tracing();

}  // namespace occt
