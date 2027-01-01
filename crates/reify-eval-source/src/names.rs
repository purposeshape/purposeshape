//! A set of names, each once, in the order of their text: what the second
//! output's relations (`table_reads.rs`, `table_affects.rs`) hold names in.
//! A leaf module, so `table_affects.rs` can hold names without importing
//! `table_reads.rs`, which takes `HandedPath` from it: the import between
//! the two is one-way (INV-ARCH-1).

use reify_core::PathName;

/// Names, each once, in the order of their text.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Default)]
pub struct Names {
    names: Vec<PathName>,
}

impl Names {
    pub fn iter(&self) -> std::slice::Iter<'_, PathName> {
        self.names.iter()
    }

    pub fn contains(&self, name: &str) -> bool {
        self.position(name).is_ok()
    }

    pub fn len(&self) -> usize {
        self.names.len()
    }

    pub fn is_empty(&self) -> bool {
        self.names.is_empty()
    }

    /// Adds `name`; whether it was not held.
    pub(crate) fn insert(&mut self, name: &PathName) -> bool {
        match self.position(name.as_str()) {
            Ok(_) => false,
            Err(at) => {
                self.names.insert(at, name.clone());
                true
            }
        }
    }

    /// Adds each of `other`; whether any was not held.
    pub(crate) fn absorb(&mut self, other: &Names) -> bool {
        let mut grew = false;
        for name in other {
            grew |= self.insert(name);
        }
        grew
    }

    fn position(&self, name: &str) -> Result<usize, usize> {
        self.names.binary_search_by(|held| held.as_str().cmp(name))
    }
}

impl<'n> IntoIterator for &'n Names {
    type Item = &'n PathName;
    type IntoIter = std::slice::Iter<'n, PathName>;

    fn into_iter(self) -> Self::IntoIter {
        self.iter()
    }
}
