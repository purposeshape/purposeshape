//! OCCT's process-global `Message::DefaultMessenger()` is routed off stdout and
//! into `tracing` under target `occt` (task #5206).
//!
//! stdout is a data channel (eval cell lines, `reify build` output, the stdio
//! JSON-RPC of reify-mcp and reify-lsp), so OCCT's default `std::cout` printer
//! must not write there. These tests observe the other side of that move: the
//! messages arrive as `tracing` events instead.
//!
//! `CapturingSubscriberBuilder` records events at exactly ONE level, so each
//! capture below is built at the level the message is expected on. A capture at
//! level L that sees a message proves the message was emitted at L.
//!
//! The kernel runs on the TEST thread (a raw `OcctKernel`, not an
//! `OcctKernelHandle`), so the forwarded events fire on the thread whose
//! `with_default` subscriber captures them.

use reify_ir::{ExportFormat, GeometryOp};
use reify_test_support::CapturingSubscriberBuilder;
use tracing::Level;

use crate::OcctKernel;
use crate::occt_messages::forward_occt_message;
use reify_test_support::quantities::metres;

/// Every level a forwarded message could land on, for the exactly-one check.
const ALL_LEVELS: [Level; 5] = [
    Level::TRACE,
    Level::DEBUG,
    Level::INFO,
    Level::WARN,
    Level::ERROR,
];

/// Names the malformed STEP file for the re-exec'd child of
/// `malformed_step_read_keeps_the_parser_error_off_stdout`.
const GARBAGE_STEP_ENV: &str = "REIFY_OCCT_MESSAGES_GARBAGE_STEP";

/// Printed by that child once its assertions pass, so the parent can tell a
/// real pass from libtest's filter matching zero tests.
const CHILD_ASSERTED: &str = "reify-kernel-occt: malformed-read child asserted";

/// Run `f` under a capture of `occt`-target events at `level`, and return the
/// captured message strings.
fn occt_messages_at(level: Level, f: impl FnOnce()) -> Vec<String> {
    let (subscriber, capture) = CapturingSubscriberBuilder::new(level)
        .target_prefix("occt")
        .build();
    tracing::subscriber::with_default(subscriber, f);
    capture.messages()
}

#[test]
fn step_export_routes_writer_statistics_into_tracing() {
    // The STEP writer's transfer statistics and "Write Done" lines are
    // Message_Info gravity, which maps to DEBUG.
    let mut exported: Option<Result<usize, String>> = None;
    let messages = occt_messages_at(Level::DEBUG, || {
        let mut kernel = OcctKernel::new();
        let handle = kernel
            .execute(&GeometryOp::Box {
                size_x: metres(20.0),
                size_y: metres(10.0),
                size_z: metres(5.0),
            })
            .expect("Box creation must succeed")
            .id;
        let mut bytes = Vec::new();
        exported = Some(
            kernel
                .export(handle, ExportFormat::Step, &mut bytes)
                .map(|()| bytes.len())
                .map_err(|e| format!("{e:?}")),
        );
    });

    let written = exported
        .expect("the export ran")
        .expect("STEP export of a box must succeed");
    assert!(written > 0, "STEP export wrote no bytes");
    assert!(
        messages
            .iter()
            .any(|m| m.contains("Statistics on Transfer") || m.contains("Write")),
        "a STEP export must route the OCCT STEP writer's transfer text into \
         `tracing` (target \"occt\", DEBUG) instead of printing it on stdout; \
         captured DEBUG occt messages: {messages:?}"
    );
}

#[test]
fn forward_occt_message_maps_each_gravity_to_a_tracing_level() {
    // (gravity, expected level): Message_Trace, Message_Info, Message_Warning,
    // Message_Alarm, Message_Fail, and one out-of-range value.
    let cases: [(u8, Level); 6] = [
        (0, Level::TRACE),
        (1, Level::DEBUG),
        (2, Level::WARN),
        (3, Level::ERROR),
        (4, Level::ERROR),
        (200, Level::ERROR),
    ];

    for (gravity, expected) in cases {
        let text = format!("occt gravity {gravity} probe");
        for level in ALL_LEVELS {
            let messages =
                occt_messages_at(level, || forward_occt_message(gravity, text.as_bytes()));
            if level == expected {
                assert_eq!(
                    messages,
                    vec![text.clone()],
                    "gravity {gravity} must emit exactly one `occt` event at \
                     {expected}, carrying the text verbatim"
                );
            } else {
                assert!(
                    messages.is_empty(),
                    "gravity {gravity} must emit at {expected} only, but an \
                     `occt` event landed at {level}: {messages:?}"
                );
            }
        }
    }
}

#[test]
fn forward_occt_message_trims_the_trailing_newline() {
    let messages = occt_messages_at(Level::WARN, || forward_occt_message(2, b"a warning line\n"));
    assert_eq!(messages, vec!["a warning line".to_string()]);
}

#[test]
fn forward_occt_message_forwards_non_utf8_lossily() {
    // An invalid UTF-8 byte must never panic across the FFI boundary: it is
    // replaced, and the rest of the text survives.
    let bytes: &[u8] = b"bad \xff byte";
    let messages = occt_messages_at(Level::WARN, || forward_occt_message(2, bytes));
    assert_eq!(messages.len(), 1, "exactly one event: {messages:?}");
    assert!(
        messages[0].starts_with("bad ") && messages[0].ends_with(" byte"),
        "the valid text must survive a lossy decode: {messages:?}"
    );
    assert!(
        messages[0].contains('\u{FFFD}'),
        "the invalid byte must be replaced, not dropped silently: {messages:?}"
    );
}

/// Child of `malformed_step_read_keeps_the_parser_error_off_stdout`. No-op
/// unless re-exec'd by that parent, which names the malformed file in
/// `GARBAGE_STEP_ENV` at spawn.
#[test]
fn malformed_step_read_child_routes_the_parser_error_into_tracing() {
    let Some(garbage) = std::env::var_os(GARBAGE_STEP_ENV) else {
        return;
    };
    let garbage = std::path::PathBuf::from(garbage);

    let mut read_failed = false;
    let messages = occt_messages_at(Level::ERROR, || {
        read_failed = crate::StepDocument::read(&garbage).is_err();
    });

    assert!(
        read_failed,
        "a malformed STEP file must not read successfully"
    );
    assert!(
        messages.iter().any(|m| m.contains("StepFile")),
        "OCCT's STEP parser error must reach `tracing` (target \"occt\", \
         ERROR) instead of stdout; captured ERROR occt messages: {messages:?}"
    );
    println!("{CHILD_ASSERTED}");
}

/// `StepDocument::read` drives OCCT's STEP reader without any `OcctKernel`,
/// so it must install the messenger routing itself. That install is a
/// process-global `std::call_once`, and every other test here that builds an
/// `OcctKernel` installs it too, so in a shared `cargo test` process this pin
/// would pass even with `StepDocument::read`'s own install deleted. It
/// therefore re-execs this test binary running ONLY the child test above: a
/// fresh process in which `StepDocument::read` is the sole install, and whose
/// stdout (a data channel: reify-mcp's JSON-RPC) can be read directly.
#[test]
fn malformed_step_read_keeps_the_parser_error_off_stdout() {
    let dir = reify_test_support::prefixed_tempdir("reify-occt-messages-");
    let garbage = dir.path().join("garbage.step");
    std::fs::write(&garbage, "this is not a step file").expect("write the malformed STEP file");

    let exe = std::env::current_exe().expect("path to this test binary");
    let out = std::process::Command::new(exe)
        .args([
            "--exact",
            "occt_messages_tests::malformed_step_read_child_routes_the_parser_error_into_tracing",
            "--nocapture",
            "--test-threads=1",
            "--color",
            "never",
        ])
        .env(GARBAGE_STEP_ENV, &garbage)
        .output()
        .expect("re-exec this test binary");

    let stdout = String::from_utf8_lossy(&out.stdout);
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(
        out.status.success(),
        "child test failed ({}):\n--- stdout ---\n{stdout}\n--- stderr ---\n{stderr}",
        out.status
    );
    assert!(
        stdout.contains(CHILD_ASSERTED),
        "child never reached its assertions (filter matched no test?):\n\
         --- stdout ---\n{stdout}\n--- stderr ---\n{stderr}"
    );
    let chatter: Vec<&str> = stdout
        .lines()
        .filter(|line| line.contains('\u{1b}') || line.contains("StepFile"))
        .collect();
    assert!(
        !out.stdout.contains(&0x1b) && chatter.is_empty(),
        "OCCT's STEP parser error must not reach stdout (a data channel: \
         reify-mcp's JSON-RPC) when `StepDocument::read` runs in a fresh \
         process; offending stdout lines: {chatter:?}\n\
         --- stdout ---\n{stdout}\n--- stderr ---\n{stderr}"
    );
}
