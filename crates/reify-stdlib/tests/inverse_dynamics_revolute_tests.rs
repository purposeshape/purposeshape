//! Inverse dynamics of chains whose links rotate, driven through the public
//! `eval_builtin` seam and checked against closed forms that are derived from
//! the energy of the mechanism, not from the Newton-Euler recursion.
//!
//! All motion is in the xz plane, gravity is -z, and a link's mass hangs along
//! its own -z axis unless its `com` says otherwise. A positive angle about +y
//! swings that axis towards -x, so holding a link still at angle q takes
//! dV/dq = m*g*L*sin q: the torque has the sign of the angle.

use reify_ir::{StructureInstanceData, Value};
use reify_stdlib::dynamics::mass_props::MassProperties;
use reify_stdlib::eval_builtin;
use reify_test_support::direction_val;

const G: f64 = 9.81;

/// A rigid link: mass (kg), centre of mass in the link frame (m) and the moment
/// of inertia about +y through it (kg m^2).
#[derive(Clone, Copy)]
struct Link {
    mass: f64,
    com: [f64; 3],
    iyy: f64,
}

impl Link {
    fn solid(&self) -> Value {
        MassProperties {
            mass: self.mass,
            com: self.com,
            inertia: [
                [self.iyy, 0.0, 0.0],
                [0.0, self.iyy, 0.0],
                [0.0, 0.0, self.iyy],
            ],
        }
        .to_value()
    }
}

/// A body frame in the moving frame of the body's joint: turned about +y by
/// `turn` (rad), with its origin at `shift` (m).
#[derive(Clone, Copy, Debug, Default)]
struct Pose {
    turn: f64,
    shift: [f64; 3],
}

impl Pose {
    fn value(&self) -> Value {
        let (sin, cos) = (self.turn / 2.0).sin_cos();
        Value::Transform {
            rotation: Box::new(Value::Orientation {
                w: cos,
                x: 0.0,
                y: sin,
                z: 0.0,
            }),
            translation: Box::new(Value::Vector(
                self.shift.iter().map(|&x| Value::length(x)).collect(),
            )),
        }
    }

    /// The coordinates in this frame of a `point` given in the joint's frame.
    fn coordinates_of(&self, point: [f64; 3]) -> [f64; 3] {
        let (sin, cos) = self.turn.sin_cos();
        let [x, y, z] = [0, 1, 2].map(|i| point[i] - self.shift[i]);
        [cos * x - sin * z, y, sin * x + cos * z]
    }
}

/// One body of a mechanism; `parent` indexes an earlier body, `None` is world.
/// Its `link` is given in the frame that `pose` places on the joint.
#[derive(Clone)]
struct Body {
    link: Link,
    joint: Value,
    parent: Option<usize>,
    pose: Pose,
}

/// A body whose own frame is its joint's moving frame.
fn body(link: Link, joint: &Value, parent: Option<usize>) -> Body {
    Body {
        link,
        joint: joint.clone(),
        parent,
        pose: Pose::default(),
    }
}

impl Body {
    /// The same physical body as `self`, a [`body`] with no pose yet, described
    /// in the frame `pose`. A [`Link::solid`]'s inertia is isotropic, so a turn
    /// leaves it unchanged.
    fn posed(mut self, pose: Pose) -> Body {
        self.link.com = pose.coordinates_of(self.link.com);
        self.pose = pose;
        self
    }
}

/// One instant of a motion: a coordinate per body, and a velocity and an
/// acceleration per degree of freedom of the tree joints.
struct State<'a> {
    q: &'a [Value],
    qd: &'a [f64],
    qdd: &'a [f64],
}

impl std::fmt::Display for State<'_> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let q: Vec<String> = self.q.iter().map(Value::to_string).collect();
        write!(f, "q = {q:?}, q' = {:?}, q'' = {:?}", self.qd, self.qdd)
    }
}

/// A revolute joint about +y at `pivot` in the parent frame, with range
/// `-upper .. upper` rad. A mechanism tells its joints apart by value, so two
/// joints at the same pivot need different `upper` bounds.
fn revolute_y(pivot: [f64; 3], upper: f64) -> Value {
    let range = Value::Range {
        lower: Some(Box::new(Value::angle(-upper))),
        upper: Some(Box::new(Value::angle(upper))),
        lower_inclusive: true,
        upper_inclusive: true,
    };
    let pivot = Value::Point(pivot.iter().map(|&x| Value::length(x)).collect());
    eval_builtin("revolute", &[direction_val(0.0, 1.0, 0.0), range, pivot])
}

fn mechanism(bodies: &[Body]) -> Value {
    let built = bodies
        .iter()
        .fold(eval_builtin("mechanism", &[]), |mech, body| {
            let parent = match body.parent {
                Some(p) => bodies[p].joint.clone(),
                None => eval_builtin("world", &[]),
            };
            let (solid, joint) = (body.link.solid(), body.joint.clone());
            eval_builtin("body", &[mech, solid, joint, parent, body.pose.value()])
        });
    assert!(
        matches!(built, Value::Map(_)),
        "the mechanism must build, got {built:?}"
    );
    built
}

fn instance(type_name: &str, fields: Vec<(&str, Value)>) -> Value {
    Value::StructureInstance(Box::new(StructureInstanceData::registry_free(
        type_name,
        fields
            .into_iter()
            .map(|(k, v)| (k.to_string(), v))
            .collect(),
    )))
}

fn reals(xs: &[f64]) -> Value {
    Value::List(xs.iter().map(|&x| Value::Real(x)).collect())
}

/// The field `name` of a `type_name` instance.
fn field<'a>(v: &'a Value, type_name: &str, name: &str) -> &'a Value {
    match v {
        Value::StructureInstance(data) if data.type_name == type_name => data
            .fields
            .get(name)
            .unwrap_or_else(|| panic!("{type_name} has no `{name}`")),
        other => panic!("expected a {type_name}, got {other:?}"),
    }
}

/// The generalized forces of a `List<JointForce>`, one per degree of freedom, in
/// N or N m.
fn generalized_forces(forces: &Value) -> Vec<f64> {
    let Value::List(forces) = forces else {
        panic!("expected a List<JointForce>, got {forces:?}");
    };
    forces
        .iter()
        .flat_map(|force| {
            let value = field(force, "JointForce", "value");
            let Value::StructureInstance(data) = value else {
                panic!("expected a JointForceValue, got {value:?}");
            };
            let cells = match data.type_name.as_str() {
                kind @ ("ScalarTorque" | "ScalarForce") => {
                    std::slice::from_ref(field(value, kind, "magnitude"))
                }
                kind => match field(value, kind, "components") {
                    Value::List(components) => components.as_slice(),
                    other => panic!("expected a List of components, got {other:?}"),
                },
            };
            cells.iter().map(|cell| {
                cell.as_f64()
                    .unwrap_or_else(|| panic!("expected a number, got {cell:?}"))
            })
        })
        .collect()
}

/// Generalized forces at `state` through a one-sample `inverse_dynamics`
/// trajectory, which gives a one-component coordinate as a bare SI number.
fn trajectory_forces(bodies: &[Body], state: &State) -> Vec<f64> {
    let values = state
        .q
        .iter()
        .map(|q| match q {
            Value::Scalar { si_value, .. } => Value::Real(*si_value),
            other => other.clone(),
        })
        .collect();
    let sample = instance(
        "TrajectorySample",
        vec![
            ("t", Value::Real(0.0)),
            ("values", Value::List(values)),
            ("vels", reals(state.qd)),
            ("accels", reals(state.qdd)),
        ],
    );
    let trajectory = instance(
        "MotionTrajectory",
        vec![
            ("mechanism", Value::Real(0.0)),
            ("samples", Value::List(vec![sample])),
        ],
    );
    match eval_builtin("inverse_dynamics_lower", &[mechanism(bodies), trajectory]) {
        Value::List(per_sample) if per_sample.len() == 1 => generalized_forces(&per_sample[0]),
        other => panic!("expected one List<JointForce>, got {other:?}"),
    }
}

/// Generalized forces at `state` through `inverse_dynamics_at_snapshot`.
fn snapshot_forces(bodies: &[Body], state: &State) -> Vec<f64> {
    let mech = mechanism(bodies);
    let bindings = bodies
        .iter()
        .zip(state.q)
        .map(|(body, q)| eval_builtin("bind", &[body.joint.clone(), q.clone()]))
        .collect();
    let snapshot = eval_builtin("snapshot", &[mech.clone(), Value::List(bindings)]);
    generalized_forces(&eval_builtin(
        "inverse_dynamics_at_snapshot_lower",
        &[mech, snapshot, reals(state.qd), reals(state.qdd)],
    ))
}

/// Assert that both open-chain entry points return `expected` at `state`.
fn assert_open_chain_forces(bodies: &[Body], state: &State, expected: &[f64]) {
    let poses: Vec<Pose> = bodies.iter().map(|body| body.pose).collect();
    for (entry, got) in [
        ("trajectory", trajectory_forces(bodies, state)),
        ("snapshot", snapshot_forces(bodies, state)),
    ] {
        assert_eq!(got.len(), expected.len(), "{entry}: one force per DOF");
        assert!(
            got.iter().zip(expected).all(|(g, e)| (g - e).abs() < 1e-9),
            "{entry} at {state}, body poses {poses:?}: expected {expected:?}, got {got:?}"
        );
    }
}

/// Assert tau = m*L^2*q'' + m*g*L*sin q for `mass`, a body that puts a 1 kg
/// point mass at L = 0.1 m on a massless arm.
fn assert_pendulum_torques(mass: Body) {
    let pendulum = [mass];
    for (degrees, qdd, tau) in [
        (30.0_f64, 0.0, 0.4905),
        (-30.0, 0.0, -0.4905),
        (30.0, 50.0, 0.9905),
        (-30.0, 50.0, 0.0095),
    ] {
        let state = State {
            q: &[Value::angle(degrees.to_radians())],
            qd: &[0.0],
            qdd: &[qdd],
        };
        assert_open_chain_forces(&pendulum, &state, &[tau]);
    }
}

#[test]
fn pendulum_torque_follows_the_sign_of_the_angle() {
    let arm = Link {
        mass: 1.0,
        com: [0.0, 0.0, -0.1],
        iyy: 0.0,
    };
    assert_pendulum_torques(body(arm, &revolute_y([0.0; 3], 3.0), None));
}

/// The arm is the body's `pose` alone: its mass sits at its own origin.
#[test]
fn a_pendulum_mass_can_hang_by_its_pose() {
    let point = Link {
        mass: 1.0,
        com: [0.0; 3],
        iyy: 0.0,
    };
    assert_pendulum_torques(Body {
        pose: Pose {
            turn: 0.0,
            shift: [0.0, 0.0, -0.1],
        },
        ..body(point, &revolute_y([0.0; 3], 3.0), None)
    });
}

/// Two hanging links in series, against the Lagrangian of the double pendulum.
/// A pose only changes the frame a link is described in, so the posed links owe
/// the same torques.
#[test]
fn double_pendulum_torques_match_the_lagrangian() {
    let upper = Link {
        mass: 2.0,
        com: [0.0, 0.0, -0.1],
        iyy: 0.01,
    };
    let lower = Link {
        mass: 1.0,
        com: [0.0, 0.0, -0.15],
        iyy: 0.002,
    };
    let l = 0.2; // from the first pivot to the second
    let plain = [
        body(upper, &revolute_y([0.0; 3], 3.0), None),
        body(lower, &revolute_y([0.0, 0.0, -l], 3.0), Some(0)),
    ];
    let posed = {
        let [upper, lower] = plain.clone();
        [
            upper.posed(Pose {
                turn: 0.7,
                shift: [0.05, 0.0, -0.02],
            }),
            lower.posed(Pose {
                turn: -1.9,
                shift: [-0.04, 0.0, 0.11],
            }),
        ]
    };

    let lagrangian = |[q1, q2]: [f64; 2], [qd1, qd2]: [f64; 2], [qdd1, qdd2]: [f64; 2]| {
        let (m1, m2) = (upper.mass, lower.mass);
        let (c1, c2) = (0.1, 0.15); // from each pivot to its link's centre of mass
        let k = m2 * l * c2;
        let m22 = lower.iyy + m2 * c2 * c2;
        let m12 = m22 + k * q2.cos();
        let m11 = upper.iyy + m1 * c1 * c1 + m2 * l * l + m12 + k * q2.cos();
        let h = k * q2.sin();
        let g2 = m2 * G * c2 * (q1 + q2).sin();
        let g1 = (m1 * c1 + m2 * l) * G * q1.sin() + g2;
        [
            m11 * qdd1 + m12 * qdd2 - h * qd2 * (2.0 * qd1 + qd2) + g1,
            m12 * qdd1 + m22 * qdd2 + h * qd1 * qd1 + g2,
        ]
    };

    let bent = [30.0_f64.to_radians(), 20.0_f64.to_radians()];
    let at_rest = lagrangian(bent, [0.0; 2], [0.0; 2]);
    assert!(
        (at_rest[0] - 3.089234).abs() < 1e-6 && (at_rest[1] - 1.127234).abs() < 1e-6,
        "the reference itself must give the hand-worked rest torques, got {at_rest:?}"
    );

    for (q, qd, qdd) in [
        (bent, [0.0, 0.0], [0.0, 0.0]),
        (bent, [0.0, 0.0], [1.0, 0.0]),
        (bent, [2.0, 3.0], [0.0, 0.0]),
        (bent, [2.0, 3.0], [1.0, -2.0]),
        ([-1.0, 2.0], [-1.0, 3.0], [4.0, -2.0]),
    ] {
        let state = State {
            q: &q.map(Value::angle),
            qd: &qd,
            qdd: &qdd,
        };
        for bodies in [&plain, &posed] {
            assert_open_chain_forces(bodies, &state, &lagrangian(q, qd, qdd));
        }
    }
}

/// A revolute parallelogram: crank and rocker of length `a` turn together, and
/// the coupler between them translates without turning.
///
/// Every tree joint is actuated, so how the torque splits between the joints is
/// the solver's choice. The work along the loop's own motion is not: constraint
/// forces do none there, which leaves tau . t = J*q'' + dV/dq, with t the
/// constant joint-space direction of the motion. Posing the tree links changes
/// neither side.
#[test]
fn closed_parallelogram_torques_satisfy_the_power_balance() {
    let (a, d) = (0.2, 0.3);
    let link = |mass, com, iyy| Link { mass, com, iyy };
    let crank = link(2.0, [0.02, 0.0, -0.1], 0.01);
    let coupler = link(3.0, [0.15, 0.0, 0.03], 0.02);
    let coupler_tip = link(0.5, [0.01, 0.0, 0.02], 0.003);
    let rocker = link(1.0, [-0.03, 0.0, -0.12], 0.004);
    let rocker_tip = link(0.4, [0.02, 0.0, 0.01], 0.001);
    // Closed-chain dynamics leaves the closing body's mass out (#8883), so the
    // expected energy does too.
    let closing = link(0.3, [0.0; 3], 0.005);

    let tip = revolute_y([d, 0.0, 0.0], 3.3);
    let plain = [
        body(crank, &revolute_y([0.0; 3], 3.1), None),
        body(coupler, &revolute_y([0.0, 0.0, -a], 3.2), Some(0)),
        body(coupler_tip, &tip, Some(1)),
        body(rocker, &revolute_y([d, 0.0, 0.0], 3.4), None),
        body(rocker_tip, &revolute_y([0.0, 0.0, -a], 3.5), Some(3)),
        body(closing, &tip, Some(4)),
    ];
    let posed = {
        let posed = |body: Body, turn, x, z| {
            let shift = [x, 0.0, z];
            body.posed(Pose { turn, shift })
        };
        let [crank, coupler, coupler_tip, rocker, rocker_tip, closing] = plain.clone();
        [
            posed(crank, 0.7, 0.05, -0.02),
            posed(coupler, -1.9, -0.04, 0.11),
            posed(coupler_tip, 2.6, 0.03, 0.06),
            posed(rocker, -0.4, 0.08, -0.07),
            posed(rocker_tip, 1.3, -0.06, -0.09),
            closing,
        ]
    };
    let along_loop = [1.0, -1.0, 0.0, 1.0, -1.0];

    let swinging = [crank, rocker];
    let translating = [coupler, coupler_tip, rocker_tip];
    let inertia = swinging
        .iter()
        .map(|l| l.iyy + l.mass * (l.com[0].powi(2) + l.com[2].powi(2)))
        .chain(translating.iter().map(|l| l.mass * a * a))
        .sum::<f64>();
    let gravity = |q: f64| {
        swinging
            .iter()
            .map(|l| -l.mass * G * (l.com[0] * q.cos() + l.com[2] * q.sin()))
            .chain(translating.iter().map(|l| l.mass * G * a * q.sin()))
            .sum::<f64>()
    };

    for degrees in [30.0_f64, -36.0] {
        for (qd, qdd) in [(0.0, 0.0), (0.0, 7.0), (2.0, 7.0)] {
            let q = degrees.to_radians();
            let state = State {
                q: &[q, -q, 0.0, q, -q, 0.0].map(Value::angle),
                qd: &along_loop.map(|t| t * qd),
                qdd: &along_loop.map(|t| t * qdd),
            };
            let expected = inertia * qdd + gravity(q);
            for (links, bodies) in [("plain", &plain), ("posed", &posed)] {
                let torques = trajectory_forces(bodies, &state);
                assert_eq!(torques.len(), along_loop.len(), "one torque per tree joint");

                let got: f64 = torques.iter().zip(along_loop).map(|(tau, t)| tau * t).sum();
                // The loop Jacobian is a finite difference, good to about 1e-8.
                assert!(
                    (got - expected).abs() < 1e-6,
                    "{links} links at {degrees} deg, q' = {qd}, q'' = {qdd}: \
                     expected {expected}, got {got}"
                );
            }
        }
    }
}
