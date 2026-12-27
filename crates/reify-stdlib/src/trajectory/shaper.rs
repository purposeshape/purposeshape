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
    ArgSpec, FieldAcceptance, FieldRejection, acceleration_spec, accept_field,
    accept_field_or_bare, angular_acceleration_spec, angular_velocity_spec, dimensionless_spec,
    force_spec, frequency_spec, read_field, torque_spec, velocity_spec,
};
use reify_ir::{StructureInstanceData, Value};

use super::impulse_shaper::ImpulseTrain;
use super::marshal::value_to_modal_model;
use super::simulate::ModalModel;

/// A parsed `Shaper`.
#[derive(Debug, Clone, PartialEq)]
pub enum Shaper {
    /// Convolves the command with an impulse train.
    Impulse(ImpulseShaper),
    /// Re-times the move by a time-optimal solve.
    Tots(TotsSpec),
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

/// The joint kind a TOTS-family shaper constrains: the per-joint-kind duality
/// declared in `trajectory.ri`. It selects the dimension each limit is read in;
/// the solver itself is kind-agnostic.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum TotsKind {
    /// `TOTSShaper`: prismatic (`Scalar<Velocity>` / `Scalar<Acceleration>`
    /// limits, `JointLimit` forces).
    Linear,
    /// `RevoluteTOTSShaper`: revolute (`Scalar<AngularVelocity>` /
    /// `Rate<AngularVelocity>` limits, `RevoluteJointLimit` torques).
    Revolute,
}

/// The constraints and solver settings of a TOTS-family shaper, in SI. The two
/// kinematic limits apply to every joint.
#[derive(Debug, Clone, PartialEq)]
pub struct TotsSpec {
    pub(crate) kind: TotsKind,
    pub(crate) velocity_limit: f64,
    pub(crate) acceleration_limit: f64,
    pub(crate) vibration_tolerance: f64,
    pub(crate) max_iters: usize,
    pub(crate) tol: f64,
    pub(crate) modal: ModalModel,
    actuator_limits: Vec<ActuatorLimit>,
}

/// One resolved `actuator_limits` entry: the force (or torque) bound of the
/// profile joint whose index is `joint`.
#[derive(Debug, Clone, PartialEq)]
struct ActuatorLimit {
    joint: f64,
    max_force: f64,
}

/// Why a `Value` is not a [`Shaper`]. Every variant's path says where:
/// `<Struct>.<field>`, or `shaper` for the whole value. A fault inside a
/// cascade child has that child's path in front.
#[derive(Debug, Clone, PartialEq)]
pub enum ShaperError {
    /// An instance of a structure that is not a known shaper; the path is that
    /// structure's name.
    NotAShaper { path: String },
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
            ShaperError::NotAShaper { path } => {
                write!(f, "{path} is not a known shaper structure")
            }
            ShaperError::Missing { path } => write!(f, "{path}: missing"),
            ShaperError::Unresolved { path } => write!(f, "{path}: unresolved"),
            ShaperError::WrongShape { path, expected } => write!(f, "{path}: expected {expected}"),
            ShaperError::Rejected(rejection) => write!(f, "{rejection}"),
        }
    }
}

impl ShaperError {
    /// This fault of the cascade child at `child`, naming which child it is in.
    fn in_child(mut self, child: &str) -> ShaperError {
        let path = match &mut self {
            ShaperError::NotAShaper { path }
            | ShaperError::Missing { path }
            | ShaperError::Unresolved { path }
            | ShaperError::WrongShape { path, .. } => path,
            ShaperError::Rejected(rejection) => &mut rejection.path,
        };
        *path = format!("{child}: {path}");
        self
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
            _ => {
                return Err(ShaperError::WrongShape {
                    path: "shaper".to_string(),
                    expected: "a shaper",
                });
            }
        };
        let ratio = |key| declared_field(data, key, &dimensionless_spec());
        let design = || both(natural_frequency(data), ratio("damping_ratio"));
        let impulse = match data.type_name.as_str() {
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
            "TOTSShaper" => return TotsSpec::read(value, data, TotsKind::Linear).map(Shaper::Tots),
            "RevoluteTOTSShaper" => {
                return TotsSpec::read(value, data, TotsKind::Revolute).map(Shaper::Tots);
            }
            name => {
                return Err(ShaperError::NotAShaper {
                    path: name.to_string(),
                });
            }
        };
        Ok(Shaper::Impulse(impulse))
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

impl TotsSpec {
    /// Read a shaper of joint kind `kind`, whose limits are m·s⁻¹ / m·s⁻² / N
    /// or rad·s⁻¹ / rad·s⁻² / N·m. `shaper` is the value whose fields are
    /// `data`.
    ///
    /// The two kinematic limits also take the legacy bare (SI) spelling:
    /// `examples/trajectory/printer_print_envelope.ri` keeps `velocity_limit:
    /// 300.0` / `acceleration_limit: 5000.0` bare by Leo's esc-5758-4 ruling
    /// until #5847 dimensions them together with that file's waypoints (alone,
    /// the dimensioned spelling makes its TOTS solve infeasible). A limit of
    /// the wrong dimension is refused either way.
    fn read(
        shaper: &Value,
        data: &StructureInstanceData,
        kind: TotsKind,
    ) -> Result<TotsSpec, ShaperError> {
        let (velocity, acceleration, force) = match kind {
            TotsKind::Linear => (velocity_spec(), acceleration_spec(), force_spec()),
            TotsKind::Revolute => (
                angular_velocity_spec(),
                angular_acceleration_spec(),
                torque_spec(),
            ),
        };
        let limit = |key, spec| settled(data, key, accept_field_or_bare(data, key, spec));
        let ratio = |key| declared_field(data, key, &dimensionless_spec());

        let kinematic = both(
            limit("velocity_limit", &velocity),
            limit("acceleration_limit", &acceleration),
        );
        let solver = both(ratio("max_iters"), ratio("tol"));
        let vibration = both(
            ratio("vibration_tolerance"),
            // What a `Mode` inside the list lacks is #11271's.
            list_field(data, "modes", "a list of modes").map(|_| value_to_modal_model(shaper)),
        );
        let actuators = read_actuator_limits(data, &force).map_err(ShaperError::Rejected);
        let (
            ((velocity_limit, acceleration_limit), (max_iters, tol)),
            ((vibration_tolerance, modal), actuator_limits),
        ) = both(both(kinematic, solver), both(vibration, actuators))?;
        Ok(TotsSpec {
            kind,
            velocity_limit,
            acceleration_limit,
            vibration_tolerance,
            max_iters: max_iters as usize,
            tol,
            modal,
            actuator_limits,
        })
    }

    /// The force bound of profile joint `joint`: the `max_force` of the
    /// actuator limit whose `joint` index is `joint`, or `None` when no limit
    /// covers it — a joint that must not be solved, never one solved against a
    /// substituted bound.
    pub(crate) fn max_force(&self, joint: usize) -> Option<f64> {
        self.actuator_limits
            .iter()
            .find(|limit| limit.joint == joint as f64)
            .map(|limit| limit.max_force)
    }
}

/// Every `actuator_limits` entry whose `joint` and `max_force` (read against
/// `force`) both resolve. A list that is not there covers no joint, which the
/// composer reports per joint.
fn read_actuator_limits(
    shaper: &StructureInstanceData,
    force: &ArgSpec,
) -> Result<Vec<ActuatorLimit>, FieldRejection> {
    let Some(Value::List(entries)) = shaper.fields.get("actuator_limits") else {
        return Ok(Vec::new());
    };
    let mut limits = Vec::with_capacity(entries.len());
    for entry in entries {
        let Value::StructureInstance(limit) = entry else {
            continue;
        };
        let joint = read_field(limit, "joint", &dimensionless_spec())?;
        let max_force = read_field(limit, "max_force", force)?;
        if let (Some(joint), Some(max_force)) = (joint, max_force) {
            limits.push(ActuatorLimit { joint, max_force });
        }
    }
    Ok(limits)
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
    Ok(2.0 * PI * declared_field(data, "target_frequency", &frequency_spec())?)
}

/// Every child of a `CascadedShaper`, in order. One that cannot be read fails
/// the cascade: dropping it would shape the command more weakly than asked.
/// The fault names the child by its index.
fn cascade_children(data: &StructureInstanceData) -> Result<Vec<ImpulseShaper>, ShaperError> {
    let children = list_field(data, "shapers", "a list of shapers")?;
    let mut read = Ok(Vec::with_capacity(children.len()));
    for (index, child) in children.iter().enumerate() {
        let path = format!("{}[{index}]", field_path(data, "shapers"));
        let child = match (child, Shaper::from_value(child)) {
            (_, Ok(Shaper::Impulse(child))) => Ok(child),
            (Value::Undef, _) => Err(ShaperError::Unresolved { path }),
            (Value::StructureInstance(_), Err(fault)) => Err(fault.in_child(&path)),
            // A TOTS shaper, or a value that is not a structure instance.
            _ => Err(ShaperError::WrongShape {
                path,
                expected: "an impulse shaper",
            }),
        };
        read = both(read, child).map(|(mut children, child)| {
            children.push(child);
            children
        });
    }
    read
}

/// Read a declared list field; `expected` names what it holds.
fn list_field<'a>(
    data: &'a StructureInstanceData,
    key: &str,
    expected: &'static str,
) -> Result<&'a [Value], ShaperError> {
    let path = || field_path(data, key);
    match data.fields.get(key) {
        None | Some(Value::Option(None)) => Err(ShaperError::Missing { path: path() }),
        Some(Value::Undef) => Err(ShaperError::Unresolved { path: path() }),
        Some(Value::List(items)) => Ok(items),
        Some(_) => Err(ShaperError::WrongShape {
            path: path(),
            expected,
        }),
    }
}

/// Read a declared field in its dimension.
fn declared_field(
    data: &StructureInstanceData,
    key: &str,
    spec: &ArgSpec,
) -> Result<f64, ShaperError> {
    settled(data, key, accept_field(data, key, spec))
}

/// The number a declared field holds, or why it holds none.
fn settled(
    data: &StructureInstanceData,
    key: &str,
    field: FieldAcceptance,
) -> Result<f64, ShaperError> {
    match field {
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
