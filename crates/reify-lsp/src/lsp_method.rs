//! The one home of the LSP method set the language server answers: each
//! method's wire name and the properties keyed by it (PRD
//! `docs/prds/v0_6/tooling-front-end.md` §4.3).

use std::fmt;
use std::str::FromStr;

/// An LSP method the in-process bridge's `InProcessLsp::handle_request`
/// dispatches.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, strum::EnumCount)]
pub enum LspMethod {
    Initialize,
    Initialized,
    DidOpen,
    DidChange,
    DidClose,
    Completion,
    Hover,
    Definition,
    DocumentSymbol,
    DocumentHighlight,
    PrepareRename,
    Rename,
    References,
    Shutdown,
}

/// Whether an LSP method may run concurrently with others against one server.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LspConcurrency {
    /// Mutates server-side document or session state, or is lifecycle:
    /// reordering two such methods corrupts that state.
    Ordered,
    /// Read-only against server state: reordering one against a notification
    /// yields a stale answer, never corruption.
    ConcurrentQuery,
}

impl LspMethod {
    /// Every method, in declaration order. Sized by the derived variant
    /// count, so a variant left out of it fails to compile.
    pub const ALL: [LspMethod; <LspMethod as strum::EnumCount>::COUNT] = [
        LspMethod::Initialize,
        LspMethod::Initialized,
        LspMethod::DidOpen,
        LspMethod::DidChange,
        LspMethod::DidClose,
        LspMethod::Completion,
        LspMethod::Hover,
        LspMethod::Definition,
        LspMethod::DocumentSymbol,
        LspMethod::DocumentHighlight,
        LspMethod::PrepareRename,
        LspMethod::Rename,
        LspMethod::References,
        LspMethod::Shutdown,
    ];

    /// The JSON-RPC method name.
    pub const fn as_str(self) -> &'static str {
        match self {
            LspMethod::Initialize => "initialize",
            LspMethod::Initialized => "initialized",
            LspMethod::DidOpen => "textDocument/didOpen",
            LspMethod::DidChange => "textDocument/didChange",
            LspMethod::DidClose => "textDocument/didClose",
            LspMethod::Completion => "textDocument/completion",
            LspMethod::Hover => "textDocument/hover",
            LspMethod::Definition => "textDocument/definition",
            LspMethod::DocumentSymbol => "textDocument/documentSymbol",
            LspMethod::DocumentHighlight => "textDocument/documentHighlight",
            LspMethod::PrepareRename => "textDocument/prepareRename",
            LspMethod::Rename => "textDocument/rename",
            LspMethod::References => "textDocument/references",
            LspMethod::Shutdown => "shutdown",
        }
    }

    /// The LSP protocol semantics of this method against server state, the
    /// one classification an embedder routes on.
    ///
    /// The queries each take the state read lock, clone what they need and
    /// drop it; none mutates the document set. `Rename` is a query too: its
    /// edit is version-stamped, and a stale one is refused client-side.
    // G-allow: consumed by reify-gui lsp_bridge::lane_for_method (outside the audit scope)
    pub const fn concurrency(self) -> LspConcurrency {
        match self {
            LspMethod::Initialize
            | LspMethod::Initialized
            | LspMethod::DidOpen
            | LspMethod::DidChange
            | LspMethod::DidClose
            | LspMethod::Shutdown => LspConcurrency::Ordered,
            LspMethod::Completion
            | LspMethod::Hover
            | LspMethod::Definition
            | LspMethod::DocumentSymbol
            | LspMethod::DocumentHighlight
            | LspMethod::PrepareRename
            | LspMethod::Rename
            | LspMethod::References => LspConcurrency::ConcurrentQuery,
        }
    }

    /// `true`: the server's handler runs its parse/compile work through
    /// `BlockingWorkPlacement`. `false`: the handler runs entirely on the task
    /// polling it — didOpen/didChange by decision (PRD
    /// `docs/prds/v0_6/tooling-front-end.md` §12 Q2).
    /// `blocking_work::test_support` derives both placement rigs' method sets
    /// from it.
    pub const fn runs_blocking_work(self) -> bool {
        match self {
            LspMethod::Initialize
            | LspMethod::Initialized
            | LspMethod::DidOpen
            | LspMethod::DidChange
            | LspMethod::DidClose
            | LspMethod::Shutdown => false,
            LspMethod::Completion
            | LspMethod::Hover
            | LspMethod::Definition
            | LspMethod::DocumentSymbol
            | LspMethod::DocumentHighlight
            | LspMethod::PrepareRename
            | LspMethod::Rename
            | LspMethod::References => true,
        }
    }

    /// The prefix of the error a malformed params payload for this method
    /// produces, or `None` for a method whose handler reads no params.
    pub const fn params_error_prefix(self) -> Option<&'static str> {
        match self {
            LspMethod::Initialize => Some("initialize params error"),
            LspMethod::Initialized => Some("initialized params error"),
            LspMethod::DidOpen => Some("didOpen params error"),
            LspMethod::DidChange => Some("didChange params error"),
            LspMethod::DidClose => Some("didClose params error"),
            LspMethod::Completion => Some("completion params error"),
            LspMethod::Hover => Some("hover params error"),
            LspMethod::Definition => Some("definition params error"),
            LspMethod::DocumentSymbol => Some("documentSymbol params error"),
            LspMethod::DocumentHighlight => Some("documentHighlight params error"),
            LspMethod::PrepareRename => Some("prepareRename params error"),
            LspMethod::Rename => Some("rename params error"),
            LspMethod::References => Some("references params error"),
            LspMethod::Shutdown => None,
        }
    }
}

impl fmt::Display for LspMethod {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

impl FromStr for LspMethod {
    type Err = UnsupportedLspMethod;

    fn from_str(name: &str) -> Result<Self, Self::Err> {
        LspMethod::ALL
            .into_iter()
            .find(|method| method.as_str() == name)
            .ok_or_else(|| UnsupportedLspMethod {
                name: name.to_owned(),
            })
    }
}

/// A method name that is not an [`LspMethod`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct UnsupportedLspMethod {
    name: String,
}

impl UnsupportedLspMethod {
    /// The start of this error's message, which continues with the name.
    pub const MESSAGE_PREFIX: &'static str = "unsupported LSP method:";
}

impl fmt::Display for UnsupportedLspMethod {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{} {}", Self::MESSAGE_PREFIX, self.name)
    }
}

impl std::error::Error for UnsupportedLspMethod {}

#[cfg(test)]
mod tests {
    use std::collections::{BTreeSet, HashSet};

    use super::{LspConcurrency, LspMethod, UnsupportedLspMethod};

    const CONCURRENT_QUERIES: [LspMethod; 8] = [
        LspMethod::Completion,
        LspMethod::Hover,
        LspMethod::Definition,
        LspMethod::DocumentSymbol,
        LspMethod::DocumentHighlight,
        LspMethod::PrepareRename,
        LspMethod::Rename,
        LspMethod::References,
    ];

    fn members_where(keep: impl Fn(LspMethod) -> bool) -> HashSet<LspMethod> {
        LspMethod::ALL.into_iter().filter(|m| keep(*m)).collect()
    }

    #[test]
    fn wire_names_are_the_json_rpc_method_names() {
        let table = [
            (LspMethod::Initialize, "initialize"),
            (LspMethod::Initialized, "initialized"),
            (LspMethod::DidOpen, "textDocument/didOpen"),
            (LspMethod::DidChange, "textDocument/didChange"),
            (LspMethod::DidClose, "textDocument/didClose"),
            (LspMethod::Completion, "textDocument/completion"),
            (LspMethod::Hover, "textDocument/hover"),
            (LspMethod::Definition, "textDocument/definition"),
            (LspMethod::DocumentSymbol, "textDocument/documentSymbol"),
            (
                LspMethod::DocumentHighlight,
                "textDocument/documentHighlight",
            ),
            (LspMethod::PrepareRename, "textDocument/prepareRename"),
            (LspMethod::Rename, "textDocument/rename"),
            (LspMethod::References, "textDocument/references"),
            (LspMethod::Shutdown, "shutdown"),
        ];
        for (method, wire) in table {
            assert_eq!(method.as_str(), wire, "{method:?}");
        }
        let tabled: HashSet<LspMethod> = table.iter().map(|(m, _)| *m).collect();
        assert_eq!(tabled, members_where(|_| true));
    }

    #[test]
    fn params_error_prefixes_are_todays_text() {
        let table = [
            (LspMethod::Initialize, Some("initialize params error")),
            (LspMethod::Initialized, Some("initialized params error")),
            (LspMethod::DidOpen, Some("didOpen params error")),
            (LspMethod::DidChange, Some("didChange params error")),
            (LspMethod::DidClose, Some("didClose params error")),
            (LspMethod::Completion, Some("completion params error")),
            (LspMethod::Hover, Some("hover params error")),
            (LspMethod::Definition, Some("definition params error")),
            (
                LspMethod::DocumentSymbol,
                Some("documentSymbol params error"),
            ),
            (
                LspMethod::DocumentHighlight,
                Some("documentHighlight params error"),
            ),
            (LspMethod::PrepareRename, Some("prepareRename params error")),
            (LspMethod::Rename, Some("rename params error")),
            (LspMethod::References, Some("references params error")),
            (LspMethod::Shutdown, None),
        ];
        for (method, prefix) in table {
            assert_eq!(method.params_error_prefix(), prefix, "{method:?}");
        }
        let tabled: HashSet<LspMethod> = table.iter().map(|(m, _)| *m).collect();
        assert_eq!(tabled, members_where(|_| true));
    }

    #[test]
    fn every_member_round_trips_through_from_str() {
        for method in LspMethod::ALL {
            assert_eq!(method.as_str().parse::<LspMethod>(), Ok(method));
            assert_eq!(method.to_string(), method.as_str());
        }
        let wire_names: BTreeSet<&str> = LspMethod::ALL.iter().map(|m| m.as_str()).collect();
        assert_eq!(wire_names.len(), LspMethod::ALL.len());
    }

    #[test]
    fn unknown_names_are_unsupported_with_todays_text() {
        for name in [
            "textDocument/notAThing",
            "",
            "Initialize",
            "textDocument/hover ",
        ] {
            let error: UnsupportedLspMethod = name
                .parse::<LspMethod>()
                .expect_err("an unknown name must not parse");
            let text = error.to_string();
            assert_eq!(text, format!("unsupported LSP method: {name}"));
            assert!(text.starts_with(UnsupportedLspMethod::MESSAGE_PREFIX));
        }
    }

    #[test]
    fn concurrency_preserves_todays_lane_classification() {
        assert_eq!(
            members_where(|m| m.concurrency() == LspConcurrency::ConcurrentQuery),
            HashSet::from(CONCURRENT_QUERIES)
        );
        for method in LspMethod::ALL {
            if !CONCURRENT_QUERIES.contains(&method) {
                assert_eq!(method.concurrency(), LspConcurrency::Ordered, "{method}");
            }
        }
    }

    #[test]
    fn runs_blocking_work_is_the_eight_query_handlers() {
        assert_eq!(
            members_where(LspMethod::runs_blocking_work),
            HashSet::from(CONCURRENT_QUERIES)
        );
    }
}
