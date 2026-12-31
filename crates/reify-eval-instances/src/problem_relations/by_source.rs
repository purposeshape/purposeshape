//! A problem's names for some of its tables' sources, found by source. A
//! relation names the sources of each place, constraint, term and argument,
//! and where M unknowns are joined each of those lists all M, so a source is
//! looked up, never searched for.

use std::collections::{BTreeSet, HashMap};

use reify_eval_source::Source;

use crate::relation_steps::step;

/// What a problem calls each of some sources: the unknowns it lists, or the
/// inputs it is given.
pub(super) struct BySource<T> {
    listed: Vec<(Source, T)>,
    /// Where each source stands in `listed`, ascending: once for each time
    /// it is listed.
    at: HashMap<Source, Vec<usize>>,
}

impl<T: Clone> BySource<T> {
    pub(super) fn new(listed: Vec<(Source, T)>) -> Self {
        let mut at: HashMap<Source, Vec<usize>> = HashMap::new();
        for (position, (source, _)) in listed.iter().enumerate() {
            at.entry(source.clone()).or_default().push(position);
        }
        Self { listed, at }
    }

    /// Each source with its name, in the order given.
    pub(super) fn listed(&self) -> &[(Source, T)] {
        &self.listed
    }

    /// The names of `sources`, in the order listed, each once; a source
    /// that is not listed has none.
    pub(super) fn among(&self, sources: &[Source]) -> Vec<T> {
        let positions: BTreeSet<usize> = sources
            .iter()
            .inspect(|_| step())
            .filter_map(|source| self.at.get(source))
            .flatten()
            .copied()
            .collect();
        positions
            .into_iter()
            .map(|position| self.listed[position].1.clone())
            .collect()
    }

    /// Where `source` is first listed.
    pub(super) fn position(&self, source: &Source) -> Option<usize> {
        step();
        self.at.get(source)?.first().copied()
    }
}

#[cfg(test)]
mod tests {
    use reify_core::PathName;
    use reify_eval_source::Source;

    use super::BySource;

    fn member(name: &str) -> Source {
        Source::Member(PathName::new(name).expect("an identifier"))
    }

    /// Names come in the order listed, whatever the order they are asked
    /// for in, each once; a source listed twice has both its names, and one
    /// not listed has none.
    #[test]
    fn the_names_of_sources_come_in_the_order_listed_each_once() {
        let names = BySource::new(vec![
            (member("a"), "a, first"),
            (member("b"), "b"),
            (member("a"), "a, again"),
            (member("c"), "c"),
        ]);
        let among = |sources: &[&str]| {
            let sources: Vec<Source> = sources.iter().map(|name| member(name)).collect();
            names.among(&sources)
        };
        assert_eq!(among(&["c", "b"]), ["b", "c"]);
        assert_eq!(among(&["b", "c", "b"]), ["b", "c"]);
        assert_eq!(among(&["c", "a"]), ["a, first", "a, again", "c"]);
        assert_eq!(among(&["elsewhere"]), Vec::<&str>::new());
        assert_eq!(names.position(&member("a")), Some(0));
        assert_eq!(names.position(&member("c")), Some(3));
        assert_eq!(names.position(&member("elsewhere")), None);
    }
}
