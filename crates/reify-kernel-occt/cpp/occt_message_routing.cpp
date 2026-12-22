// OCCT messenger → Rust `tracing` routing; see occt_message_routing.h and
// src/occt_messages.rs.

#include "occt_message_routing.h"

#include "reify-kernel-occt/src/occt_messages.rs.h"

#include <cstddef>
#include <cstdint>
#include <mutex>

#include <Message.hxx>
#include <Message_Gravity.hxx>
#include <Message_Messenger.hxx>
#include <Message_Printer.hxx>
#include <Message_PrinterOStream.hxx>
#include <TCollection_AsciiString.hxx>

namespace occt {

namespace {

// Forwards every message the messenger sends to Rust, which emits it as a
// `tracing` event. It never writes to a stream of its own.
class TracingPrinter : public Message_Printer {
    DEFINE_STANDARD_RTTI_INLINE(TracingPrinter, Message_Printer)

public:
    TracingPrinter() {
        // Every gravity reaches Rust; the subscriber decides what is shown.
        SetTraceLevel(Message_Trace);
    }

protected:
    void send(const TCollection_AsciiString& theString,
              const Message_Gravity theGravity) const override {
        const auto* bytes = reinterpret_cast<const std::uint8_t*>(theString.ToCString());
        const auto length = static_cast<std::size_t>(theString.Length());
        forward_occt_message(static_cast<std::uint8_t>(theGravity),
                             rust::Slice<const std::uint8_t>(bytes, length));
    }
};

}  // namespace

void route_occt_messages_to_tracing() {
    static std::once_flag routed;
    std::call_once(routed, [] {
        const Handle(Message_Messenger)& messenger = Message::DefaultMessenger();
        // Drop only the default std::cout printer; any other printer someone
        // installed stays.
        messenger->RemovePrinters(STANDARD_TYPE(Message_PrinterOStream));
        messenger->AddPrinter(new TracingPrinter());
    });
}

}  // namespace occt
