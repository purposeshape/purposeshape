//! The typed `Shaper`: the one parser from a `Shaper` `Value` to what the
//! `input_shape` composer runs (PRD
//! `docs/prds/v0_6/kinematics-typed-kinds-and-mechanism-record.md` C9).
//!
//! [`Shaper::from_value`] is the only place that matches a shaper's structure
//! name or reads its fields. Every declared field must be there: the `.ri`
//! constructor fills the declared defaults, so an absent field is a malformed
//! value and no Rust number stands in for it. An `Undef` field is one that has
//! not resolved yet, which is not a mistake.

use std::f64::consts::PI;
use std::fmt;

use reify_ir::arg_acceptance::{
    ArgSpec, FieldAcceptance, FieldRejection, accept_field, dimensionless_spec, frequency_spec,
};
use reify_ir::{StructureInstanceData, Value};

use super::impulse_shaper::ImpulseTrain;

/// A parsed `Shaper`.
#[derive(Debug, Clone, PartialEq)]
pub enum Shaper {
    /// Convolves the command with an impulse train.
    Impulse(ImpulseShaper),
}

/// A shaper that has an impulse train. `natural_frequency` is the angular
/// ω_n in rad/s, and the two ratios are dimensionless.
#[derive(Debug, Clone, PartialEq)]
pub enum ImpulseShaper {
    Zv {
        natural_frequency: f64,
        damping_ratio: f64,
    },
    Zvd {
        natural_frequency: f64,
        damping_ratio: f64,
    },
    Ei {
        natural_frequency: f64,
        damping_ratio: f64,
        vibration_tolerance: f64,
    },
    /// The convolution of its children's trains; empty is the identity.
    Cascaded(Vec<ImpulseShaper>),
}

/// Why a `Value` is not a [`Shaper`].
#[derive(Debug, Clone, PartialEq)]
pub enum ShaperError {
    /// An instance of a structure that is not a known shaper, or (`None`) a
    /// value that is not a structure instance at all.
    NotAShaper { type_name: Option<String> },
    /// A declared field that is absent or `none`.
    Missing { path: String },
    /// A value that has not resolved yet (`Undef`): not a mistake.
    Unresolved { path: String },
    /// A defined value of the wrong shape.
    WrongShape {
        path: String,
        expected: &'static str,
    },
    /// A present field its declared dimension refuses.
    Rejected(FieldRejection),
}

impl fmt::Display for ShaperError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            ShaperError::NotAShaper {
                type_name: Some(name),
            } => write!(f, "{name} is not a known shaper structure"),
            ShaperError::NotAShaper { type_name: None } => {
                f.write_str("the shaper is not a structure instance")
            }
            ShaperError::Missing { path } => write!(f, "{path}: missing"),
            ShaperError::Unresolved { path } => write!(f, "{path}: unresolved"),
            ShaperError::WrongShape { path, expected } => write!(f, "{path}: expected {expected}"),
            ShaperError::Rejected(rejection) => write!(f, "{rejection}"),
        }
    }
}

impl Shaper {
    /// Parse a `Shaper` `Value`.
    ///
    /// Every field (and every child of a cascade) is read before a fault is
    /// reported, so of several faults the first one the caller must fix wins
    /// over any that is merely unresolved.
    pub fn from_value(value: &Value) -> Result<Shaper, ShaperError> {
        let data = match value {
            Value::StructureInstance(data) => data,
            Value::Undef => {
                return Err(ShaperError::Unresolved {
                    path: "shaper".to_string(),
                });
            }
            _ => return Err(ShaperError::NotAShaper { type_name: None }),
        };
        let ratio = |key| read_field(data, key, &dimensionless_spec());
        let design = || both(natural_frequency(data), ratio("damping_ratio"));
        let shaper = match data.type_name.as_str() {
            "ZVShaper" => {
                let (natural_frequency, damping_ratio) = design()?;
                ImpulseShaper::Zv {
                    natural_frequency,
                    damping_ratio,
                }
            }
            "ZVDShaper" => {
                let (natural_frequency, damping_ratio) = design()?;
                ImpulseShaper::Zvd {
                    natural_frequency,
                    damping_ratio,
                }
            }
            "EIShaper" => {
                let ((natural_frequency, damping_ratio), vibration_tolerance) =
                    both(design(), ratio("vibration_tolerance"))?;
                ImpulseShaper::Ei {
                    natural_frequency,
                    damping_ratio,
                    vibration_tolerance,
                }
            }
            "CascadedShaper" => ImpulseShaper::Cascaded(cascade_children(data)?),
            name => {
                return Err(ShaperError::NotAShaper {
                    type_name: Some(name.to_string()),
                });
            }
        };
        Ok(Shaper::Impulse(shaper))
    }
}

impl ImpulseShaper {
    /// The impulse train this shaper convolves a command with.
    pub(crate) fn train(&self) -> ImpulseTrain {
        match self {
            ImpulseShaper::Zv {
                natural_frequency,
                damping_ratio,
            } => ImpulseTrain::zv(*natural_frequency, *damping_ratio),
            ImpulseShaper::Zvd {
                natural_frequency,
                damping_ratio,
            } => ImpulseTrain::zvd(*natural_frequency, *damping_ratio),
            ImpulseShaper::Ei {
                natural_frequency,
                damping_ratio,
                vibration_tolerance,
            } => ImpulseTrain::ei(*natural_frequency, *damping_ratio, *vibration_tolerance),
            ImpulseShaper::Cascaded(children) => {
                let trains: Vec<_> = children.iter().map(ImpulseShaper::train).collect();
                ImpulseTrain::cascade(&trains)
            }
        }
    }

    /// The damping ratio ζ this shaper was designed at. A cascade has none of
    /// its own: its children may each have another.
    pub(crate) fn damping_ratio(&self) -> Option<f64> {
        match self {
            ImpulseShaper::Zv { damping_ratio, .. }
            | ImpulseShaper::Zvd { damping_ratio, .. }
            | ImpulseShaper::Ei { damping_ratio, .. } => Some(*damping_ratio),
            ImpulseShaper::Cascaded(_) => None,
        }
    }
}

/// `ω_n = 2π·f` (rad/s) of an impulse shaper's `target_frequency` `f`, a
/// FREQUENCY in Hz.
///
/// This is a **D4 rad/cycle crossing**: 2π rad·cycle⁻¹ is its own crossing
/// class in the angle-dimension doctrine, distinct from the η = 1 rad
/// SI-coherence identity. The typed layer forces the distinction (FREQUENCY ≠
/// ANGULAR_VELOCITY as `DimensionVector`s) and `frequency_spec` refuses the
/// other one here, so the `f64` returned is the only place the type
/// distinction is dropped. The inverse crossing is
/// `modal::free_vibration::eigenvalue_to_frequency_hz`. See
/// `docs/prds/v0_6/angle-dimension-completion.md` D4 (#6184).
fn natural_frequency(data: &StructureInstanceData) -> Result<f64, ShaperError> {
    Ok(2.0 * PI * read_field(data, "target_frequency", &frequency_spec())?)
}

/// Every child of a `CascadedShaper`, in order. One that cannot be read fails
/// the cascade: dropping it would shape the command more weakly than asked.
fn cascade_children(data: &StructureInstanceData) -> Result<Vec<ImpulseShaper>, ShaperError> {
    let path = field_path(data, "shapers");
    let children = match data.fields.get("shapers") {
        None | Some(Value::Option(None)) => return Err(ShaperError::Missing { path }),
        Some(Value::Undef) => return Err(ShaperError::Unresolved { path }),
        Some(Value::List(children)) => children,
        Some(_) => {
            return Err(ShaperError::WrongShape {
                path,
                expected: "a list of shapers",
            });
        }
    };
    let read = |(index, child): (usize, &Value)| match child {
        Value::Undef => Err(ShaperError::Unresolved {
            path: format!("{path}[{index}]"),
        }),
        child => {
            let Shaper::Impulse(child) = Shaper::from_value(child)?;
            Ok(child)
        }
    };
    children.iter().enumerate().map(read).fold(
        Ok(Vec::with_capacity(children.len())),
        |read, child| {
            both(read, child).map(|(mut children, child)| {
                children.push(child);
                children
            })
        },
    )
}

/// Read a declared field against its dimension.
fn read_field(data: &StructureInstanceData, key: &str, spec: &ArgSpec) -> Result<f64, ShaperError> {
    match accept_field(data, key, spec) {
        FieldAcceptance::Accepted(si) => Ok(si),
        FieldAcceptance::Absent => Err(ShaperError::Missing {
            path: field_path(data, key),
        }),
        FieldAcceptance::Undefined => Err(ShaperError::Unresolved {
            path: field_path(data, key),
        }),
        FieldAcceptance::Rejected(rejection) => Err(ShaperError::Rejected(FieldRejection::new(
            &data.type_name,
            key,
            rejection,
        ))),
    }
}

fn field_path(data: &StructureInstanceData, key: &str) -> String {
    format!("{}.{key}", data.type_name)
}

/// Both readings, or the fault to report: the first one the caller must fix,
/// else the first unresolved one. Nesting preserves the rule.
fn both<A, B>(
    first: Result<A, ShaperError>,
    second: Result<B, ShaperError>,
) -> Result<(A, B), ShaperError> {
    match (first, second) {
        (Ok(first), Ok(second)) => Ok((first, second)),
        (Err(ShaperError::Unresolved { .. }), Err(second))
            if !matches!(second, ShaperError::Unresolved { .. }) =>
        {
            Err(second)
        }
        (Err(first), _) => Err(first),
        (Ok(_), Err(second)) => Err(second),
    }
}

#[cfg(test)]
mod tests;
