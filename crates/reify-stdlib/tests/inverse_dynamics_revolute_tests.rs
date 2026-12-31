//! Inverse dynamics of chains whose links rotate, driven through the public
//! `eval_builtin` seam and checked against closed forms (the mechanism's energy,
//! or Newton's equations for a single body) that do not come from the
//! Newton-Euler recursion. A planar joint is also checked against the same
//! motion built from simpler joints.
//!
//! Gravity is -z, motion is in the xz plane where a closed form is the reference,
//! and a link's mass hangs along its own -z axis unless its `com` says otherwise.
//! A positive angle about +y swings that axis towards -x, so holding a link still
//! at angle q takes dV/dq = m*g*L*sin q: the torque has the sign of the angle.

use reify_core::vecmath::{quat_conj, quat_rotate, sub3};
use reify_ir::{StructureInstanceData, Value};
use reify_stdlib::dynamics::mass_props::MassProperties;
use reify_stdlib::{eval_builtin, set_mount_origin};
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

    /// The moment of inertia about +y through this link's frame origin.
    fn inertia_about_origin(&self) -> f64 {
        self.iyy + self.mass * (self.com[0].powi(2) + self.com[2].powi(2))
    }

    /// dV/dq of this link while it turns by q about +y through its frame origin.
    fn gravity_torque(&self, q: f64) -> f64 {
        -self.mass * G * (self.com[0] * q.cos() + self.com[2] * q.sin())
    }
}

/// A body frame in the moving frame of the body's joint: turned by the quaternion
/// `rotation` (w, x, y, z), with its origin at `shift` (m).
#[derive(Clone, Copy, Debug)]
struct Pose {
    rotation: [f64; 4],
    shift: [f64; 3],
}

impl Pose {
    /// No turn, with the origin at `shift`.
    fn shifted(shift: [f64; 3]) -> Pose {
        Pose::about_y(0.0, shift)
    }

    fn about_x(angle: f64, shift: [f64; 3]) -> Pose {
        let (sin, cos) = (angle / 2.0).sin_cos();
        let rotation = [cos, sin, 0.0, 0.0];
        Pose { rotation, shift }
    }

    fn about_y(angle: f64, shift: [f64; 3]) -> Pose {
        let (sin, cos) = (angle / 2.0).sin_cos();
        let rotation = [cos, 0.0, sin, 0.0];
        Pose { rotation, shift }
    }

    fn value(&self) -> Value {
        let [w, x, y, z] = self.rotation;
        Value::Transform {
            rotation: Box::new(Value::Orientation { w, x, y, z }),
            translation: Box::new(Value::Vector(
                self.shift.iter().map(|&x| Value::length(x)).collect(),
            )),
        }
    }

    /// The coordinates in this frame of a `point` given in the joint's frame, for
    /// a unit `rotation`.
    fn coordinates_of(&self, point: [f64; 3]) -> [f64; 3] {
        quat_rotate(quat_conj(self.rotation), sub3(point, self.shift))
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
        pose: Pose::shifted([0.0; 3]),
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

/// The range `-upper .. upper` in the unit of `quantity`.
fn symmetric_range(upper: f64, quantity: fn(f64) -> Value) -> Value {
    Value::Range {
        lower: Some(Box::new(quantity(-upper))),
        upper: Some(Box::new(quantity(upper))),
        lower_inclusive: true,
        upper_inclusive: true,
    }
}

/// A revolute joint about +y at `pivot` in the parent frame, with range
/// `-upper .. upper` rad. A mechanism tells its joints apart by value, so two
/// joints at the same pivot need different `upper` bounds.
fn revolute_y(pivot: [f64; 3], upper: f64) -> Value {
    let range = symmetric_range(upper, Value::angle);
    let pivot = Value::Point(pivot.iter().map(|&x| Value::length(x)).collect());
    eval_builtin("revolute", &[direction_val(0.0, 1.0, 0.0), range, pivot])
}

/// A planar joint that slides along +x and +z. Its angle is about x cross z,
/// which is -y, so a positive one turns +x towards +z.
fn planar_xz() -> Value {
    let reach = symmetric_range(1.0, Value::length);
    let turn = symmetric_range(3.0, Value::angle);
    let (x, z) = (direction_val(1.0, 0.0, 0.0), direction_val(0.0, 0.0, 1.0));
    eval_builtin("planar", &[x, z, reach.clone(), reach, turn])
}

/// The coordinate of a [`planar_xz`] joint.
fn planar_position([x, z, theta]: [f64; 3]) -> Value {
    Value::List(vec![
        Value::length(x),
        Value::length(z),
        Value::angle(theta),
    ])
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

/// Assert that the closed chain's forces at `state` do the work `expected` per
/// unit of loop motion, where `along_loop` is the joint-space direction of that
/// motion.
///
/// Every tree joint is actuated, so how the force splits between the joints is
/// the solver's choice. The work along the loop's own motion is not, because
/// constraint forces do none there.
fn assert_work_along_loop(bodies: &[Body], state: &State, along_loop: &[f64], expected: f64) {
    let forces = trajectory_forces(bodies, state);
    assert_eq!(forces.len(), along_loop.len(), "one force per tree DOF");
    let got: f64 = forces.iter().zip(along_loop).map(|(f, t)| f * t).sum();
    let poses: Vec<Pose> = bodies.iter().map(|body| body.pose).collect();
    // The loop Jacobian is a finite difference, good to about 1e-8.
    assert!(
        (got - expected).abs() < 1e-6,
        "at {state}, body poses {poses:?}: expected {expected}, got {got}"
    );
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
        pose: Pose::shifted([0.0, 0.0, -0.1]),
        ..body(point, &revolute_y([0.0; 3], 3.0), None)
    });
}

/// A pose out of the plane of motion tilts the joint's axes in the body frame. It
/// is still the same body, so it owes the same forces.
#[test]
fn a_pose_that_tilts_the_joint_axes_leaves_the_forces_alone() {
    let link = Link {
        mass: 2.0,
        com: [0.03, 0.02, -0.1],
        iyy: 0.01,
    };
    let tilt = Pose::about_x(std::f64::consts::FRAC_PI_2, [0.05, -0.04, 0.02]);
    let reach = symmetric_range(1.0, Value::length);
    let turn = symmetric_range(3.0, Value::angle);
    let cylindrical = eval_builtin("cylindrical", &[direction_val(0.0, 1.0, 0.0), reach, turn]);
    let spherical = eval_builtin("spherical", &[symmetric_range(3.0, Value::angle)]);
    let swung = Value::Orientation {
        w: 0.5,
        x: 0.5,
        y: -0.1,
        z: 0.7,
    };

    let cases: [(Value, Value, &[f64], &[f64]); 4] = [
        (
            revolute_y([0.0; 3], 3.0),
            Value::angle(0.6),
            &[2.0],
            &[-3.0],
        ),
        (
            cylindrical,
            Value::List(vec![Value::length(0.2), Value::angle(0.6)]),
            &[0.4, 2.0],
            &[1.5, -3.0],
        ),
        (spherical, swung, &[1.0, 2.0, -1.5], &[-3.0, 0.5, 4.0]),
        (
            planar_xz(),
            planar_position([0.2, -0.1, 0.6]),
            &[0.3, -0.5, 2.0],
            &[1.0, 2.0, -4.0],
        ),
    ];
    for (joint, q, qd, qdd) in cases {
        let state = State { q: &[q], qd, qdd };
        let plain = body(link, &joint, None);
        let expected = trajectory_forces(std::slice::from_ref(&plain), &state);
        assert_open_chain_forces(&[plain.posed(tilt)], &state, &expected);
    }
}

/// A quaternion's length carries no rotation, so a pose with a scaled one places
/// the same body and owes the same torque.
#[test]
fn a_pose_quaternion_need_not_be_normalized() {
    let link = Link {
        mass: 1.0,
        com: [0.0, 0.0, -0.1],
        iyy: 0.01,
    };
    let unit = Pose::about_y(0.7, [0.05, 0.0, -0.02]);
    let scaled = Pose {
        rotation: unit.rotation.map(|c| 2.0 * c),
        ..unit
    };
    let state = State {
        q: &[Value::angle(0.6)],
        qd: &[2.0],
        qdd: &[-3.0],
    };
    let posed = body(link, &revolute_y([0.0; 3], 3.0), None).posed(unit);
    let expected = trajectory_forces(std::slice::from_ref(&posed), &state);
    let rescaled = Body {
        pose: scaled,
        ..posed
    };
    assert_open_chain_forces(&[rescaled], &state, &expected);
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
            upper.posed(Pose::about_y(0.7, [0.05, 0.0, -0.02])),
            lower.posed(Pose::about_y(-1.9, [-0.04, 0.0, 0.11])),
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
/// the coupler between them translates without turning. The loop's motion has a
/// constant joint-space direction t, so its power balance is
/// tau . t = J*q'' + dV/dq. Posing the tree links changes neither side.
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
            body.posed(Pose::about_y(turn, shift))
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
        .map(Link::inertia_about_origin)
        .chain(translating.iter().map(|l| l.mass * a * a))
        .sum::<f64>();
    let gravity = |q: f64| {
        swinging
            .iter()
            .map(|l| l.gravity_torque(q))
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
            for bodies in [&plain, &posed] {
                assert_work_along_loop(bodies, &state, &along_loop, expected);
            }
        }
    }
}

/// One body on a planar joint, against Newton's equations about the joint's
/// moved origin. The offset r of the centre of mass turns with theta, while the
/// two forces and the rates of x and z stay along the joint's fixed axes.
#[test]
fn planar_forces_match_newton_in_the_fixed_axes() {
    let on_planar = |link| {
        let plain = body(link, &planar_xz(), None);
        let posed = plain.clone().posed(Pose::about_y(0.7, [0.05, 0.0, -0.02]));
        [[plain], [posed]]
    };

    // A weight at the joint's origin loads the z axis alone, whatever theta is.
    let point = Link {
        mass: 1.0,
        com: [0.0; 3],
        iyy: 0.0,
    };
    let quarter_turn = State {
        q: &[planar_position([0.0, 0.0, 90.0_f64.to_radians()])],
        qd: &[0.0; 3],
        qdd: &[0.0; 3],
    };
    for bodies in on_planar(point) {
        assert_open_chain_forces(&bodies, &quarter_turn, &[0.0, 9.81, 0.0]);
    }

    let link = Link {
        mass: 2.0,
        com: [0.03, 0.0, -0.1],
        iyy: 0.01,
    };
    let newton = |theta: f64, [_, _, turn_rate]: [f64; 3], [ax, az, turn_accel]: [f64; 3]| {
        let (sin, cos) = theta.sin_cos();
        let [cx, _, cz] = link.com;
        let (rx, rz) = (cx * cos - cz * sin, cx * sin + cz * cos);
        let fx = link.mass * (ax - turn_accel * rz - turn_rate.powi(2) * rx);
        let fz = link.mass * (az + turn_accel * rx - turn_rate.powi(2) * rz + G);
        [fx, fz, link.iyy * turn_accel + rx * fz - rz * fx]
    };
    let still = [0.0; 3];
    for (theta, qd, qdd) in [
        (0.0, still, still),
        (1.1, still, still),
        (1.1, [0.3, -0.5, 0.0], still),
        // Sliding while turning: the fixed axes sweep through the body frame.
        (1.1, [0.3, -0.5, 2.0], still),
        (-2.0, [0.3, -0.5, 2.0], [1.0, 2.0, -4.0]),
    ] {
        let state = State {
            q: &[planar_position([0.2, -0.1, theta])],
            qd: &qd,
            qdd: &qdd,
        };
        for bodies in on_planar(link) {
            assert_open_chain_forces(&bodies, &state, &newton(theta, qd, qdd));
        }
    }
}

/// A planar joint is two slides and a turn in series, here on a turned mount
/// that a moving parent carries. The parent's own pose moves neither.
#[test]
fn a_planar_joint_equals_two_prismatics_and_a_revolute_in_series() {
    let mount = {
        let pose = Pose::about_y(0.4, [0.06, 0.0, -0.2]);
        let Value::Transform { rotation, .. } = pose.value() else {
            unreachable!("Pose::value builds a Transform");
        };
        Value::Frame {
            origin: Box::new(Value::Point(
                pose.shift.iter().map(|&x| Value::length(x)).collect(),
            )),
            basis: rotation,
        }
    };
    let hip = {
        let link = Link {
            mass: 1.5,
            com: [0.02, 0.0, -0.1],
            iyy: 0.01,
        };
        body(link, &revolute_y([0.0; 3], 3.0), None).posed(Pose::about_y(-0.8, [0.03, 0.0, 0.07]))
    };
    let load_on = |joint: &Value, parent| {
        let link = Link {
            mass: 2.0,
            com: [0.03, 0.0, -0.1],
            iyy: 0.02,
        };
        body(link, joint, Some(parent)).posed(Pose::about_y(0.7, [0.05, 0.0, -0.02]))
    };

    let planar = [
        hip.clone(),
        load_on(&set_mount_origin(planar_xz(), &mount), 0),
    ];

    let slide = |axis| {
        let reach = symmetric_range(1.0, Value::length);
        eval_builtin("prismatic", &[axis, reach])
    };
    let slide_x = set_mount_origin(slide(direction_val(1.0, 0.0, 0.0)), &mount);
    let slide_z = slide(direction_val(0.0, 0.0, 1.0));
    let turn = {
        let range = symmetric_range(3.0, Value::angle);
        eval_builtin("revolute", &[direction_val(0.0, -1.0, 0.0), range])
    };
    // A mechanism refuses two equal solids, so the massless ones differ in com.
    let massless = |x| Link {
        mass: 0.0,
        com: [x, 0.0, 0.0],
        iyy: 0.0,
    };
    let series = [
        hip,
        body(massless(0.0), &slide_x, Some(0)),
        body(massless(0.1), &slide_z, Some(1)),
        load_on(&turn, 2),
    ];

    let (hip, x, z, theta) = (0.5, 0.2, -0.1, 1.1);
    let (qd, qdd) = ([1.5, 0.3, -0.5, 2.0], [-3.0, 1.0, 2.0, -4.0]);
    let in_series = State {
        q: &[
            Value::angle(hip),
            Value::length(x),
            Value::length(z),
            Value::angle(theta),
        ],
        qd: &qd,
        qdd: &qdd,
    };
    let in_plane = State {
        q: &[Value::angle(hip), planar_position([x, z, theta])],
        qd: &qd,
        qdd: &qdd,
    };
    let expected = trajectory_forces(&series, &in_series);
    assert_open_chain_forces(&planar, &in_plane, &expected);
}

/// A crank of length `a` whose tip is tied rigidly to a link that floats on a
/// planar joint, so that the two swing about the crank's pivot as one body.
///
/// The tip is at x = -a*sin q, z = -a*cos q and turns by theta = -q. The
/// loop's joint-space direction t therefore changes with q, and the planar
/// joint accelerates along t*q'' + t'*q'.
#[test]
fn a_floating_link_tied_to_a_crank_satisfies_the_power_balance() {
    let a = 0.2;
    let link = |mass, com, iyy| Link { mass, com, iyy };
    let crank = link(2.0, [0.02, 0.0, -0.1], 0.01);
    let floating = link(1.5, [0.04, 0.0, -0.06], 0.02);
    let from_pivot = Link {
        com: [floating.com[0], 0.0, floating.com[2] - a],
        ..floating
    };
    let swinging = [crank, from_pivot];

    let bodies = [
        body(crank, &revolute_y([0.0; 3], 3.1), None).posed(Pose::about_y(0.7, [0.05, 0.0, -0.02])),
        body(floating, &planar_xz(), None).posed(Pose::about_y(-1.9, [-0.04, 0.0, 0.11])),
        // Closed-chain dynamics leaves the closing body's mass out (#8883), so
        // the expected energy does too.
        Body {
            pose: Pose::shifted([0.0, 0.0, -a]),
            ..body(link(0.3, [0.0; 3], 0.005), &planar_xz(), Some(0))
        },
    ];

    for degrees in [30.0_f64, -50.0] {
        for (qd, qdd) in [(0.0, 0.0), (0.0, 7.0), (2.0, 7.0)] {
            let q = degrees.to_radians();
            let (sin, cos) = q.sin_cos();
            let along_loop = [1.0, -a * cos, a * sin, -1.0];
            let bend = [0.0, a * sin, a * cos, 0.0];
            let tip = planar_position([-a * sin, -a * cos, -q]);
            let state = State {
                q: &[Value::angle(q), tip.clone(), tip],
                qd: &along_loop.map(|t| t * qd),
                qdd: &[0, 1, 2, 3].map(|i| along_loop[i] * qdd + bend[i] * qd * qd),
            };
            let expected = swinging
                .iter()
                .map(|l| l.inertia_about_origin() * qdd + l.gravity_torque(q))
                .sum();
            assert_work_along_loop(&bodies, &state, &along_loop, expected);
        }
    }
}
