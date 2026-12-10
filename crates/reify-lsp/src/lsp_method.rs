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
            (LspMethod::DocumentHighlight, "textDocument/documentHighlight"),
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
        for name in ["textDocument/notAThing", "", "Initialize", "textDocument/hover "] {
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
