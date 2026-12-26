//! Which OCCT this crate was compiled against, and which it runs on (tasks
//! #7440, #8269).
//!
//! Since #8269 the reify process maps exactly one OCCT: the deps tree's build
//! (8.0.2 since #12857), which this crate links and libgmsh loads too. Before
//! #8269, the process mapped two (system 7.8 through reify's own NEEDED
//! entries, 7.9 through libgmsh), and since OCCT uses no symbol versioning one
//! global lookup decided which copy every OCCT call bound into. This check
//! stays the runtime guard that every call binds into the OCCT the wrapper was
//! compiled against, whatever else a future closure or `LD_LIBRARY_PATH` maps;
//! docs/notes/occt-dual-load.md holds the measured state.
//!
//! The compile-time half is [`COMPILED_OCCT_VERSION`]: the
//! `OCC_VERSION_COMPLETE` that build.rs read from the headers the C++ wrapper
//! compiles against, after `reify_build_utils::occt_compiled_version` checked
//! it against the linked SONAME at major.minor.
//!
//! This module imports no other module of the crate, so `register` can take
//! its stamp from here without adding a module cycle.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt;
use std::path::{Path, PathBuf};
use std::str::FromStr;
use std::sync::OnceLock;

#[cxx::bridge(namespace = "occt")]
mod ffi {
    unsafe extern "C++" {
        include!("occt_runtime_probe.h");

        /// `OCC_VERSION_COMPLETE` as the wrapper's C++ was compiled.
        fn occt_compiled_version() -> String;

        /// The address the wrapper's own `Standard::Allocate` calls resolve
        /// to: inside the libTKernel copy its OCCT calls bind into.
        fn occt_tkernel_probe_address() -> usize;
    }
}

/// The OCCT version the C++ wrapper was compiled against: the
/// `OCC_VERSION_COMPLETE` of its `Standard_Version.hxx`, as build.rs read it.
pub(crate) const COMPILED_OCCT_VERSION: &str = env!("REIFY_OCCT_VERSION");

/// `OCC_VERSION_COMPLETE` as the wrapper's C++ translation units saw it.
pub(crate) fn compiled_occt_version_from_wrapper() -> String {
    ffi::occt_compiled_version()
}

/// The address the wrapper's own `Standard::Allocate` calls resolve to.
pub(crate) fn occt_tkernel_probe_address() -> usize {
    ffi::occt_tkernel_probe_address()
}

/// An OCCT version: `major.minor[.maintenance]`.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct OcctVersion {
    pub(crate) major: u32,
    pub(crate) minor: u32,
    pub(crate) maintenance: Option<u32>,
}

impl OcctVersion {
    /// Whether the two share an ABI: OCCT's SONAME carries major.minor, so
    /// maintenance releases of one major.minor are link-compatible.
    pub(crate) fn same_abi(&self, other: &OcctVersion) -> bool {
        (self.major, self.minor) == (other.major, other.minor)
    }
}

impl fmt::Display for OcctVersion {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}.{}", self.major, self.minor)?;
        if let Some(maintenance) = self.maintenance {
            write!(f, ".{maintenance}")?;
        }
        Ok(())
    }
}

impl FromStr for OcctVersion {
    type Err = String;

    fn from_str(text: &str) -> Result<Self, Self::Err> {
        let invalid = || format!("{text:?} is not an OCCT version (major.minor[.maintenance])");
        let segment = |s: &str| -> Result<u32, String> {
            if s.is_empty() || !s.bytes().all(|b| b.is_ascii_digit()) {
                return Err(invalid());
            }
            s.parse().map_err(|_| invalid())
        };
        let mut parts = text.split('.');
        let major = segment(parts.next().ok_or_else(invalid)?)?;
        let minor = segment(parts.next().ok_or_else(invalid)?)?;
        let maintenance = parts.next().map(segment).transpose()?;
        if parts.next().is_some() {
            return Err(invalid());
        }
        Ok(OcctVersion {
            major,
            minor,
            maintenance,
        })
    }
}

/// The libTKernel copy the wrapper's OCCT calls bind into.
#[derive(Clone, PartialEq, Eq, Debug)]
pub(crate) struct BoundTkernel {
    pub(crate) version: OcctVersion,
    pub(crate) path: PathBuf,
}

/// Why the OCCT the process runs on cannot be vouched for.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum OcctRuntimeVersionError {
    /// The wrapper's calls bind into an OCCT of another major.minor.
    Mismatch {
        compiled: OcctVersion,
        bound: OcctVersion,
        library: PathBuf,
    },
    /// The probe address lies in no versioned libTKernel file.
    Undeterminable {
        compiled: OcctVersion,
        probe_address: usize,
        mapping: Option<PathBuf>,
        reason: String,
    },
}

/// Where the dual-load hazard and its guards are written down.
const DUAL_LOAD_NOTE: &str = "docs/notes/occt-dual-load.md";

impl fmt::Display for OcctRuntimeVersionError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Mismatch {
                compiled,
                bound,
                library,
            } => write!(
                f,
                "OCCT runtime version mismatch: reify-kernel-occt was compiled against \
                 OCCT {compiled}, but its OCCT calls bind to OCCT {bound} ({}). The two \
                 differ at major.minor, so the class layouts and ABI the wrapper compiled \
                 against are not guaranteed; see {DUAL_LOAD_NOTE}",
                library.display()
            ),
            Self::Undeterminable {
                compiled,
                probe_address,
                mapping,
                reason,
            } => {
                write!(
                    f,
                    "OCCT runtime version undeterminable: reify-kernel-occt was compiled \
                     against OCCT {compiled}, but the libTKernel its calls bind to (probe \
                     address {probe_address:#x}"
                )?;
                if let Some(mapping) = mapping {
                    write!(f, ", in {}", mapping.display())?;
                }
                write!(
                    f,
                    ") names no OCCT version: {reason}. Expected and found cannot be \
                     compared at major.minor, so the class layouts and ABI the wrapper \
                     compiled against are not guaranteed; see {DUAL_LOAD_NOTE}"
                )
            }
        }
    }
}

impl std::error::Error for OcctRuntimeVersionError {}

/// One /proc/self/maps line: its address range and the mapped path, if any.
struct MapsLine {
    start: usize,
    end: usize,
    path: Option<PathBuf>,
}

/// Parse a maps line: `start-end perms offset dev inode [path]`. The path is
/// every field after the fifth (a path may hold spaces), with a trailing
/// ` (deleted)` (a library replaced on disk after load) stripped.
fn parse_maps_line(line: &str) -> Option<MapsLine> {
    let mut fields = line.split_whitespace();
    let (start, end) = fields.next()?.split_once('-')?;
    let start = usize::from_str_radix(start, 16).ok()?;
    let end = usize::from_str_radix(end, 16).ok()?;
    let rest: Vec<&str> = fields.skip(4).collect();
    let path = (!rest.is_empty()).then(|| {
        let joined = rest.join(" ");
        PathBuf::from(joined.strip_suffix(" (deleted)").unwrap_or(&joined))
    });
    Some(MapsLine { start, end, path })
}

/// The `<version>` of a `lib<toolkit>.so.<version>` file name.
fn soname_version<'p>(path: &'p Path, toolkit: &str) -> Option<&'p str> {
    path.file_name()?
        .to_str()?
        .strip_prefix("lib")?
        .strip_prefix(toolkit)?
        .strip_prefix(".so.")
}

/// Verify that `probe_address` (where the wrapper's calls bind) lies in a
/// libTKernel of `compiled`'s major.minor, per the `maps` text.
pub(crate) fn verify_bound_tkernel(
    compiled: &OcctVersion,
    maps: &str,
    probe_address: usize,
) -> Result<BoundTkernel, OcctRuntimeVersionError> {
    let undeterminable =
        |mapping: Option<PathBuf>, reason: &str| OcctRuntimeVersionError::Undeterminable {
            compiled: compiled.clone(),
            probe_address,
            mapping,
            reason: reason.to_string(),
        };
    let Some(path) = maps
        .lines()
        .filter_map(parse_maps_line)
        .find(|line| (line.start..line.end).contains(&probe_address))
        .map(|line| line.path)
    else {
        return Err(undeterminable(None, "no mapping covers the address"));
    };
    let Some(path) = path else {
        return Err(undeterminable(None, "the covering mapping is anonymous"));
    };
    let Some(suffix) = soname_version(&path, "TKernel") else {
        return Err(undeterminable(
            Some(path),
            "the covering mapping is not a libTKernel.so.<version> file",
        ));
    };
    let Ok(bound) = suffix.parse::<OcctVersion>() else {
        return Err(undeterminable(
            Some(path),
            "the libTKernel file name carries no OCCT version",
        ));
    };
    if !bound.same_abi(compiled) {
        return Err(OcctRuntimeVersionError::Mismatch {
            compiled: compiled.clone(),
            bound,
            library: path,
        });
    }
    Ok(BoundTkernel {
        version: bound,
        path,
    })
}

/// Every mapped OCCT toolkit file (`libTK<name>.so.<version>`), grouped by
/// version; a file mapped in several segments appears once.
pub(crate) fn mapped_occt_toolkits(maps: &str) -> BTreeMap<String, BTreeSet<PathBuf>> {
    let mut groups: BTreeMap<String, BTreeSet<PathBuf>> = BTreeMap::new();
    for line in maps.lines().filter_map(parse_maps_line) {
        let Some(path) = line.path else { continue };
        let Some(name) = path.file_name().and_then(|n| n.to_str()) else {
            continue;
        };
        let Some((stem, version)) = name.split_once(".so.") else {
            continue;
        };
        let is_toolkit = stem.strip_prefix("libTK").is_some_and(|rest| {
            !rest.is_empty() && rest.bytes().all(|b| b.is_ascii_alphanumeric())
        });
        if !is_toolkit || version.parse::<OcctVersion>().is_err() {
            continue;
        }
        groups.entry(version.to_string()).or_default().insert(path);
    }
    groups
}

/// One line describing the mapped OCCT toolkits: how many versions, and per
/// version its toolkit count and directories.
pub(crate) fn describe_mapped_toolkits(groups: &BTreeMap<String, BTreeSet<PathBuf>>) -> String {
    let per_version: Vec<String> = groups
        .iter()
        .map(|(version, paths)| {
            let dirs: BTreeSet<String> = paths
                .iter()
                .filter_map(|p| p.parent())
                .map(|d| d.display().to_string())
                .collect();
            let dirs: Vec<String> = dirs.into_iter().collect();
            format!(
                "OCCT {version}: {} toolkits in {}",
                paths.len(),
                dirs.join(", ")
            )
        })
        .collect();
    let count = groups.len();
    let noun = if count == 1 { "version" } else { "versions" };
    format!("{count} OCCT {noun} mapped; {}", per_version.join("; "))
}

/// The process's one verdict on which OCCT its OCCT calls bind into.
static VERDICT: OnceLock<Result<BoundTkernel, OcctRuntimeVersionError>> = OnceLock::new();

/// Whether the wrapper's OCCT calls bind into a libTKernel of
/// [`COMPILED_OCCT_VERSION`]'s major.minor, as a structured error naming
/// expected and found when they do not.
///
/// For entries that can already fail (`StepDocument::read`). The check, and
/// its one DEBUG event listing the mapped OCCT toolkits, run once per process
/// whichever entry comes first; every later call repeats the stored verdict.
pub(crate) fn compiled_occt_verdict() -> Result<(), OcctRuntimeVersionError> {
    match VERDICT.get_or_init(check_runtime_occt) {
        Ok(_) => Ok(()),
        Err(err) => Err(err.clone()),
    }
}

/// Panic, with [`OcctRuntimeVersionError`]'s Display naming expected and
/// found, unless the wrapper's OCCT calls bind into a libTKernel of
/// [`COMPILED_OCCT_VERSION`]'s major.minor.
///
/// For the infallible entry `OcctKernel::new`; it shares
/// [`compiled_occt_verdict`]'s once-per-process verdict. On an
/// `OcctKernelHandle`'s kernel thread the panic is recorded as
/// `ActorState::Panicked`, so every request then refuses naming both versions.
pub(crate) fn require_compiled_occt() {
    enforce(VERDICT.get_or_init(check_runtime_occt));
}

/// Panic with the error's Display on a bad verdict; return on a good one.
/// Split from [`require_compiled_occt`] so the panic is testable on an
/// injected verdict, not only on this process's real binding.
pub(crate) fn enforce(verdict: &Result<BoundTkernel, OcctRuntimeVersionError>) {
    if let Err(err) = verdict {
        panic!("{err}");
    }
}

/// Read this process's maps and probe address, verify the binding, and log
/// what is mapped.
fn check_runtime_occt() -> Result<BoundTkernel, OcctRuntimeVersionError> {
    let compiled: OcctVersion = COMPILED_OCCT_VERSION.parse().unwrap_or_else(|err| {
        panic!("build.rs stamped an OCC_VERSION_COMPLETE this crate cannot read: {err}")
    });
    let probe_address = occt_tkernel_probe_address();
    let (mapped, verdict) = match std::fs::read_to_string("/proc/self/maps") {
        Ok(maps) => (
            describe_mapped_toolkits(&mapped_occt_toolkits(&maps)),
            verify_bound_tkernel(&compiled, &maps, probe_address),
        ),
        Err(err) => (
            "mapped OCCT toolkits unknown".to_string(),
            Err(OcctRuntimeVersionError::Undeterminable {
                compiled,
                probe_address,
                mapping: None,
                reason: format!("/proc/self/maps is unreadable: {err}"),
            }),
        ),
    };
    log_runtime_occt(&mapped, &verdict);
    verdict
}

/// The one startup event: what is mapped, and what the wrapper binds to.
fn log_runtime_occt(mapped: &str, verdict: &Result<BoundTkernel, OcctRuntimeVersionError>) {
    let headers = compiled_occt_version_from_wrapper();
    match verdict {
        Ok(bound) => tracing::debug!(
            "OCCT runtime: {mapped}. reify-kernel-occt compiled against OCCT \
             {COMPILED_OCCT_VERSION} (C++ headers: {headers}); its OCCT calls bind to \
             OCCT {} at {}",
            bound.version,
            bound.path.display()
        ),
        Err(err) => tracing::debug!(
            "OCCT runtime: {mapped}. reify-kernel-occt compiled against OCCT \
             {COMPILED_OCCT_VERSION} (C++ headers: {headers}); {err}"
        ),
    }
}
