//! The reads check of G0 (leaf υ, PRD 12.2), run on each snapshot with
//! told answers once the work of the last event is done. `Core::reads` at
//! each told answer check 1 compares is the reference interpreter's record
//! of what its node read where the node ran no trial, and starts with that
//! record where it did, the members of what its trials rested on
//! following. Over the told paths and every path their reads are at,
//! closed under reads, `Core::readers` is the inverse of `Core::reads`.
//! The snapshot-function walk's P9 judges by the same two rules (`agrees`,
//! `readers_against_reads`).

use std::collections::{BTreeMap, BTreeSet};

use reify_eval_core::{Core, Path, Read, Snapshot};

use super::design::ModelPath;
use super::mismatch::Mismatch;
use super::reach::Shape;
use super::reference::Reference;
use super::warm_told::warm_reads;

/// Checks the answers told on snapshot `snapshot`, which the core knows
/// as `at` and whose reference is `reference`: each told path with its
/// model path. Returns the shapes the compared reads reached.
pub fn check(
    core: &Core,
    (snapshot, at): (usize, &Snapshot),
    reference: &mut Reference,
    told: &BTreeMap<Path, ModelPath>,
) -> Result<BTreeSet<Shape>, Mismatch> {
    let mut shapes = BTreeSet::new();
    for (path, model_path) in told {
        let compared = against_reference(core, (snapshot, at), reference, path, model_path)?;
        shapes.extend(compared);
    }
    let checked = readers_against_reads(core, at, told.keys());
    checked.map_err(|not| Mismatch::Readers {
        snapshot,
        path: not.path,
        reader: not.reader,
        listed: not.listed,
    })?;
    Ok(shapes)
}

/// Whether `told`, what `Core::reads` gave at an answer, agrees with
/// `reference`'s record of what the node at `path` read, the reference
/// having answered there: the same reads where the node ran no trial;
/// where it ran trials, the record first, then the members of what its
/// trials rested on.
pub fn agrees(told: &[Read], reference: &Reference, path: &ModelPath) -> bool {
    let recorded = reference.reads_of(path);
    match reference.trials(path).is_empty() {
        true => told == recorded,
        false => told.starts_with(recorded),
    }
}

/// Where `Core::readers` is not the inverse of `Core::reads`: at `path` it
/// lists `reader`, whose reads have no read there, or, not `listed`, omits
/// it though they have one.
#[derive(Debug)]
pub struct NotInverse {
    pub path: Path,
    pub reader: Path,
    pub listed: bool,
}

/// Over `told` and every path their reads are at, closed under reads, on
/// the snapshot the core knows as `at`: each path a read of `q` is at lists
/// `q` among its readers, and each reader listed there has a read at it.
/// Returns how many reads naming a path it checked.
pub fn readers_against_reads<'p>(
    core: &Core,
    at: &Snapshot,
    told: impl IntoIterator<Item = &'p Path>,
) -> Result<usize, NotInverse> {
    Inverse::new(core, at).check(told)
}

/// `Core::reads` at the told answer at `path` against the reference's
/// record at `model_path` (`agrees`), unless check 1 does not compare that
/// answer, as when it reads a warm node told nothing in its snapshot.
fn against_reference(
    core: &Core,
    (snapshot, at): (usize, &Snapshot),
    reference: &mut Reference,
    path: &Path,
    model_path: &ModelPath,
) -> Result<Vec<Shape>, Mismatch> {
    if warm_reads(reference, model_path).unhanded {
        return Ok(Vec::new());
    }
    let told = core.reads(at, path);
    let recorded = reference.reads_of(model_path);
    if !agrees(&told, reference, model_path) {
        return Err(Mismatch::Reads {
            snapshot,
            path: model_path.clone(),
            core: told,
            reference: recorded.to_vec(),
        });
    }
    let ran_trials = !reference.trials(model_path).is_empty();
    Ok(match ran_trials {
        true => Vec::from_iter(
            (told.len() > recorded.len()).then_some(Shape::ReadsListedRestedOnMember),
        ),
        false => told.iter().filter_map(listed).collect(),
    })
}

/// The shape a read listed by a node that ran no trial reached, if any.
fn listed(read: &Read) -> Option<Shape> {
    match read {
        Read::Declaration(_) => Some(Shape::ReadsListedDeclaration),
        Read::Child(_) => Some(Shape::ReadsListedChild),
        Read::Input(_) => Some(Shape::ReadsListedInput),
        Read::Answer(_) => None,
    }
}

/// The path `read`, made by the answer at `reader`, is at; none for an
/// input.
fn place_of(reader: &Path, read: &Read) -> Option<Path> {
    match read {
        Read::Answer(place) | Read::Declaration(place) => Some(place.clone()),
        Read::Child(step) => Some(reader.child(step.clone())),
        Read::Input(_) => None,
    }
}

/// `Core::readers` against `Core::reads` on one snapshot, each asked once
/// per path.
struct Inverse<'a> {
    core: &'a Core,
    at: &'a Snapshot,
    /// The paths each answer's reads are at, in order.
    places: BTreeMap<Path, Vec<Path>>,
    /// The readers `Core::readers` gives at each path.
    readers: BTreeMap<Path, Vec<Path>>,
}

impl<'a> Inverse<'a> {
    fn new(core: &'a Core, at: &'a Snapshot) -> Self {
        Self {
            core,
            at,
            places: BTreeMap::new(),
            readers: BTreeMap::new(),
        }
    }

    /// `readers_against_reads`.
    fn check<'p>(&mut self, told: impl IntoIterator<Item = &'p Path>) -> Result<usize, NotInverse> {
        let closure = self.closure(told);
        let mut checked = 0;
        for reader in &closure {
            for place in self.places(reader).to_vec() {
                if !self.readers(&place).contains(reader) {
                    return Err(NotInverse {
                        path: place,
                        reader: reader.clone(),
                        listed: false,
                    });
                }
                checked += 1;
            }
        }
        for place in &closure {
            for reader in self.readers(place).to_vec() {
                if !self.places(&reader).contains(place) {
                    return Err(NotInverse {
                        path: place.clone(),
                        reader,
                        listed: true,
                    });
                }
            }
        }
        Ok(checked)
    }

    /// `told` and every path their reads are at, closed under reads.
    fn closure<'p>(&mut self, told: impl IntoIterator<Item = &'p Path>) -> BTreeSet<Path> {
        let mut closure = BTreeSet::new();
        let mut to_visit: Vec<Path> = told.into_iter().cloned().collect();
        while let Some(path) = to_visit.pop() {
            if closure.insert(path.clone()) {
                to_visit.extend(self.places(&path).iter().cloned());
            }
        }
        closure
    }

    fn places(&mut self, reader: &Path) -> &[Path] {
        let (core, at) = (self.core, self.at);
        self.places.entry(reader.clone()).or_insert_with(|| {
            let reads = core.reads(at, reader);
            reads
                .iter()
                .filter_map(|read| place_of(reader, read))
                .collect()
        })
    }

    fn readers(&mut self, place: &Path) -> &[Path] {
        let (core, at) = (self.core, self.at);
        self.readers
            .entry(place.clone())
            .or_insert_with(|| core.readers(at, place))
    }
}
