//! OCCT's process-global messenger, routed into `tracing` (task #5206).
//!
//! OCCT's `Message::DefaultMessenger()` ships with one printer, a
//! `Message_PrinterOStream` on `std::cout` with ANSI colour on. Everything OCCT
//! reports through it would then land on reify's stdout, which is a data
//! channel: `reify eval` cell lines, `reify build` output, and the stdio
//! JSON-RPC of reify-mcp and reify-lsp. Two things reach it in practice: the
//! STEP writer's per-export transfer statistics ("Statistics on Transfer
//! (Write)", "Step File Name : … Write Done"), and reify's own
//! `Message_Warning` from the revolve face-record synthesis in occt_wrapper.cpp.
//!
//! [`route_occt_messages_to_tracing`] replaces that printer, once per process,
//! with one that hands every message to [`forward_occt_message`], which emits it
//! as a `tracing` event on target `occt`. The messages stay observable wherever
//! a subscriber is installed (the GUI, the LSP) and are silent where none is
//! (the CLI). It is installed by the crate's two entries that drive OCCT:
//! `OcctKernel::new()`, before a kernel's first operation, and
//! `StepDocument::read`, which reads STEP with no kernel.
//!
//! The messenger is NOT reify's error path. A genuine OCCT failure is a C++
//! exception, which `wrap_occt_call` turns into a fault and then a reify
//! diagnostic; nothing here touches that.
//!
//! Gravity maps to level as Trace → TRACE, Info → DEBUG, Warning → WARN, and
//! Alarm, Fail or any unknown gravity → ERROR. Info is DEBUG rather than INFO
//! because the STEP writer emits its statistics on every routine export.

#[cxx::bridge(namespace = "occt")]
mod ffi {
    extern "Rust" {
        fn forward_occt_message(gravity: u8, text: &[u8]);
    }

    unsafe extern "C++" {
        include!("occt_message_routing.h");

        /// Replace the default messenger's `std::cout` printer with one that
        /// calls `forward_occt_message`. Runs its body once per process.
        fn route_occt_messages_to_tracing();
    }
}

/// Route OCCT's default messenger into `tracing`; idempotent and thread-safe.
pub(crate) fn route_occt_messages_to_tracing() {
    ffi::route_occt_messages_to_tracing();
}

/// Emit one OCCT messenger message as a `tracing` event on target `occt`.
///
/// `gravity` is OCCT's `Message_Gravity` (0 = Trace … 4 = Fail). `text` is
/// decoded lossily and its trailing line break trimmed. Called from C++ across
/// the FFI boundary, so it must never panic.
pub(crate) fn forward_occt_message(gravity: u8, text: &[u8]) {
    let decoded = String::from_utf8_lossy(text);
    let message = decoded.trim_end_matches(['\r', '\n']);
    match gravity {
        0 => tracing::trace!(target: "occt", "{message}"),
        1 => tracing::debug!(target: "occt", "{message}"),
        2 => tracing::warn!(target: "occt", "{message}"),
        _ => tracing::error!(target: "occt", "{message}"),
    }
}
