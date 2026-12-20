//! The status-source handle's live opener,
//! `fused_memory_client::open_status_source`, driven against a hermetic mock
//! fused-memory.
//!
//! The opener pages `get_statuses` to completion and yields one census, or
//! `Unavailable` with a cause. Every way the census could be wrong without
//! the server saying so (no forward progress, a merged size that disagrees
//! with the server's total, an answer that is not a statuses mapping) must
//! be `Unavailable`, never a smaller `Open` map: a lane reading a short map
//! reports cites as unknown that are not.

mod common;

use std::sync::{Arc, Mutex};

use common::mcp_mock::spawn_mock_mcp;
use common::net::unreachable_mcp_url;
use reify_audit::fused_memory_client::open_status_source;
use reify_audit::task_rows::StatusSource;
use reify_audit::task_status::TaskStatus;
use serde_json::{Value, json};

/// The ceiling fused-memory documents for one `get_statuses` page.
const SAFE_PAGE_SIZE: u64 = 2000;

/// A responder serving `get_statuses` from `pages`, keyed on the requested
/// `offset`, and recording every arguments object it is handed.
fn paged_responder(
    pages: Vec<(u64, Value)>,
    calls: Arc<Mutex<Vec<Value>>>,
) -> impl Fn(&Value) -> Option<Value> + Send + Sync + 'static {
    move |args: &Value| {
        calls.lock().unwrap().push(args.clone());
        let offset = args.get("offset").and_then(Value::as_u64).unwrap_or(0);
        pages
            .iter()
            .find(|(at, _)| *at == offset)
            .map(|(_, reply)| reply.clone())
    }
}

fn page(statuses: Value, offset: u64, page_size: u64, total: u64, has_more: bool) -> Value {
    let returned = statuses.as_object().map_or(0, |m| m.len());
    json!({
        "statuses": statuses,
        "pagination": {
            "total": total,
            "offset": offset,
            "page_size": page_size,
            "returned": returned,
            "has_more": has_more,
            "auto_paginated": false,
        },
    })
}

fn project_root() -> tempfile::TempDir {
    tempfile::tempdir().expect("tempdir")
}

fn unavailable_cause(source: &StatusSource) -> &str {
    source
        .unavailable_cause()
        .unwrap_or_else(|| panic!("expected Unavailable, got an Open source"))
}

#[test]
fn pages_to_completion_advancing_by_the_served_page_size() {
    let calls = Arc::new(Mutex::new(Vec::new()));
    let pages = vec![
        (0, page(json!({"1": "done", "2": "pending"}), 0, 2, 5, true)),
        (
            2,
            page(json!({"3": "cancelled", "4": "blocked"}), 2, 2, 5, true),
        ),
        (4, page(json!({"5": "in-progress"}), 4, 2, 5, false)),
    ];
    let mock = spawn_mock_mcp(paged_responder(pages, Arc::clone(&calls)));
    let root = project_root();

    let source = open_status_source(mock.url(), root.path());

    let statuses = source
        .statuses()
        .unwrap_or_else(|| panic!("expected Open, got {:?}", source.unavailable_cause()));
    assert_eq!(statuses.len(), 5);
    assert_eq!(statuses.status("1"), Some(&TaskStatus::Done));
    assert_eq!(statuses.status("3"), Some(&TaskStatus::Cancelled));
    assert_eq!(statuses.status("5"), Some(&TaskStatus::InProgress));

    let calls = calls.lock().unwrap();
    let offsets: Vec<u64> = calls
        .iter()
        .map(|a| {
            a.get("offset")
                .and_then(Value::as_u64)
                .expect("offset sent")
        })
        .collect();
    assert_eq!(
        offsets,
        vec![0, 2, 4],
        "offset advances by the SERVED page_size"
    );
    for args in calls.iter() {
        let page_size = args
            .get("page_size")
            .and_then(Value::as_u64)
            .expect("page_size sent");
        assert!(
            page_size <= SAFE_PAGE_SIZE,
            "page_size {page_size} exceeds the documented-safe {SAFE_PAGE_SIZE}"
        );
        assert!(args.get("project_root").and_then(Value::as_str).is_some());
    }
}

#[test]
fn a_reply_without_pagination_is_complete_after_one_call() {
    let calls = Arc::new(Mutex::new(Vec::new()));
    let pages = vec![(0, json!({"statuses": {"7": "done", "8": "pending"}}))];
    let mock = spawn_mock_mcp(paged_responder(pages, Arc::clone(&calls)));
    let root = project_root();

    let source = open_status_source(mock.url(), root.path());

    assert_eq!(source.statuses().map(|s| s.len()), Some(2));
    assert_eq!(calls.lock().unwrap().len(), 1);
}

#[test]
fn an_unreachable_endpoint_is_unavailable_naming_the_url() {
    let url = unreachable_mcp_url();
    let root = project_root();

    let source = open_status_source(&url, root.path());

    assert!(source.statuses().is_none());
    let cause = unavailable_cause(&source);
    assert!(cause.contains(&url), "cause must name the URL: {cause}");
}

#[test]
fn an_answer_that_is_not_a_statuses_mapping_is_unavailable() {
    let mock = spawn_mock_mcp(|_args| Some(json!({"tasks": []})));
    let root = project_root();

    let source = open_status_source(mock.url(), root.path());

    assert!(
        source.statuses().is_none(),
        "a get_tasks-shaped reply is not a census"
    );
}

#[test]
fn a_page_that_makes_no_forward_progress_is_unavailable() {
    let calls = Arc::new(Mutex::new(Vec::new()));
    let stuck = json!({
        "statuses": {},
        "pagination": {
            "total": 5, "offset": 0, "page_size": 2, "returned": 0,
            "has_more": true, "auto_paginated": false,
        },
    });
    let recorder = Arc::clone(&calls);
    let mock = spawn_mock_mcp(move |args| {
        recorder.lock().unwrap().push(args.clone());
        Some(stuck.clone())
    });
    let root = project_root();

    let source = open_status_source(mock.url(), root.path());

    assert!(source.statuses().is_none());
    assert_eq!(
        calls.lock().unwrap().len(),
        1,
        "a stuck page is refused, not re-asked"
    );
}

#[test]
fn a_merged_census_smaller_than_the_server_total_is_unavailable() {
    let calls = Arc::new(Mutex::new(Vec::new()));
    let pages = vec![
        (0, page(json!({"1": "done", "2": "pending"}), 0, 2, 6, true)),
        (2, page(json!({"3": "done", "4": "pending"}), 2, 2, 6, true)),
        (4, page(json!({"5": "done"}), 4, 2, 6, false)),
    ];
    let mock = spawn_mock_mcp(paged_responder(pages, Arc::clone(&calls)));
    let root = project_root();

    let source = open_status_source(mock.url(), root.path());

    assert!(source.statuses().is_none());
    let cause = unavailable_cause(&source);
    assert!(
        cause.contains('6') && cause.contains('5'),
        "cause names both sizes: {cause}"
    );
}
