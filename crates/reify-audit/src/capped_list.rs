//! The one truncation rule for a list of items named in a single-line
//! diagnostic or finding detail: name at most [`NAMED_AT_MOST`] of them, in the
//! order given, then say how many more there are. The caller states the full
//! count beside the list, so truncating never hides how many there were.
//!
//! A sweep reads the whole ~10k-task corpus, so one systematic defect (a
//! status spelling drift, a field every old task lacks) would otherwise put
//! thousands of names on one stderr line.
//!
//! A leaf: it imports nothing from the crate.

use std::fmt::Display;

/// At most this many items are named; the rest are counted.
pub(crate) const NAMED_AT_MOST: usize = 20;

/// The first [`NAMED_AT_MOST`] of `items`, joined with `", "`, followed by
/// `"and N more"` when there are more. Only the named items are formatted.
pub(crate) fn join_capped<T: Display>(items: impl IntoIterator<Item = T>) -> String {
    let mut items = items.into_iter();
    let mut named: Vec<String> = items
        .by_ref()
        .take(NAMED_AT_MOST)
        .map(|item| item.to_string())
        .collect();
    let more = items.count();
    if more > 0 {
        named.push(format!("and {more} more"));
    }
    named.join(", ")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_list_within_the_cap_is_named_whole() {
        assert_eq!(join_capped(["a", "b", "c"]), "a, b, c");
        assert_eq!(join_capped(Vec::<String>::new()), "");
        let exactly: Vec<String> = (0..NAMED_AT_MOST).map(|i| i.to_string()).collect();
        assert!(
            !join_capped(&exactly).contains("more"),
            "a list of exactly the cap has no tail"
        );
    }

    #[test]
    fn a_list_past_the_cap_names_the_first_items_in_order_and_counts_the_rest() {
        let items: Vec<String> = (0..NAMED_AT_MOST + 3).map(|i| format!("#{i}")).collect();
        let line = join_capped(&items);
        let parts: Vec<&str> = line.split(", ").collect();
        assert_eq!(
            parts.len(),
            NAMED_AT_MOST + 1,
            "the cap, then the tail; got {line:?}"
        );
        assert_eq!(parts[..NAMED_AT_MOST], items[..NAMED_AT_MOST]);
        assert_eq!(parts[NAMED_AT_MOST], "and 3 more");
    }
}
