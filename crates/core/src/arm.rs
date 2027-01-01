//! Robot arms: a chain of joints, where the hand is, which angles bring it somewhere, and what its
//! motors have to do for a motion. The reaching comes from Graspwright by the same author.

use crate::math::{M3, Pose, Rng, V3, cross, exp, log, rpy};
use nalgebra::{DMatrix, DVector, Matrix6, Vector6};
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Joint {
    pub name: String,
    /// From the link before into this joint, at angle zero.
    pub at: Pose,
    pub axis: V3,
    pub limits: [f64; 2],
    /// Fastest turn in radians per second, and largest torque in newton metres.
    pub speed: f64,
    pub torque: f64,
    /// Inertia of the rotor behind its gears.
    pub rotor: f64,
    /// Mass that moves with this joint, where it is, and its inertia around its own axes.
    pub mass: f64,
    pub center: V3,
    pub inertia: V3,
}

/// Joints from the bench to the hand. The frame of the hand has its origin between the pads, z points
/// out of the hand and the fingers close along x.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Arm {
    pub name: String,
    pub joints: Vec<Joint>,
    pub hand: Pose,
    pub opening: f64,
    /// Angles for the way between tasks.
    pub rest: Vec<f64>,
}

/// Lengths of the big arm. The drawn model uses the same numbers.
pub const TURNTABLE: f64 = 0.115;
pub const SHOULDER: f64 = 0.105;
pub const UPPER: f64 = 0.320;
pub const FOREARM: f64 = 0.140;
pub const WRIST: f64 = 0.150;
pub const FLANGE: f64 = 0.075;
pub const TOOL: f64 = 0.170;

fn joint(name: &str, z: f64, axis: V3, limits: [f64; 2], speed: f64, torque: f64, mass: f64, center: f64, size: [f64; 2]) -> Joint {
    // Every link counts as a cylinder with this radius and length.
    let (r, l) = (size[0], size[1]);
    let side = mass * (r * r / 4.0 + l * l / 12.0);
    Joint {
        name: name.into(),
        at: Pose::shift(V3::new(0.0, 0.0, z)),
        axis,
        limits: limits.map(f64::to_radians),
        speed: speed.to_radians(),
        torque,
        rotor: torque * 0.004,
        mass,
        center: V3::new(0.0, 0.0, center),
        inertia: V3::new(side, side, mass * r * r / 2.0),
    }
}

impl Arm {
    /// Six joints, designed for this program. It exists only as a model.
    pub fn six() -> Self {
        Self {
            name: "MW-6".into(),
            joints: vec![
                joint("base", TURNTABLE, V3::z(), [-170.0, 170.0], 120.0, 40.0, 2.6, 0.06, [0.07, 0.12]),
                joint("shoulder", SHOULDER, V3::y(), [-100.0, 120.0], 110.0, 60.0, 2.4, 0.13, [0.05, 0.30]),
                joint("elbow", UPPER, V3::y(), [-10.0, 155.0], 140.0, 34.0, 1.3, 0.05, [0.045, 0.12]),
                joint("forearm", FOREARM, V3::z(), [-175.0, 175.0], 180.0, 14.0, 0.8, 0.08, [0.035, 0.15]),
                joint("wrist", WRIST, V3::y(), [-120.0, 120.0], 180.0, 12.0, 0.55, 0.03, [0.035, 0.07]),
                joint("turn", FLANGE, V3::z(), [-175.0, 175.0], 240.0, 7.0, 0.62, 0.06, [0.045, 0.10]),
            ],
            hand: Pose::shift(V3::new(0.0, 0.0, TOOL)),
            opening: 0.092,
            rest: [0.0f64, -15.0, 100.0, 0.0, 95.0, 0.0].map(f64::to_radians).to_vec(),
        }
    }

    /// Five joints with the lengths of the open SO-101 arm (upper arm 116 mm, forearm 135 mm). The mass
    /// and the hand are estimates, so its results show whether a motion fits, not how exact it will be.
    pub fn so101() -> Self {
        let mut a = Self {
            name: "SO-101".into(),
            joints: vec![
                joint("shoulder_pan", 0.054, V3::z(), [-110.0, 110.0], 180.0, 1.9, 0.10, 0.03, [0.03, 0.05]),
                joint("shoulder_lift", 0.063, V3::y(), [-100.0, 100.0], 180.0, 1.9, 0.10, 0.06, [0.02, 0.11]),
                joint("elbow_flex", 0.1159, V3::y(), [-10.0, 170.0], 180.0, 1.9, 0.10, 0.06, [0.02, 0.13]),
                joint("wrist_flex", 0.1350, V3::y(), [-95.0, 95.0], 180.0, 1.9, 0.08, 0.02, [0.02, 0.05]),
                joint("wrist_roll", 0.0601, V3::z(), [-160.0, 160.0], 180.0, 1.9, 0.09, 0.03, [0.02, 0.07]),
            ],
            hand: Pose::shift(V3::new(0.0, 0.0, 0.098)),
            opening: 0.090,
            rest: [0.0f64, -60.0, 140.0, 90.0, 0.0].map(f64::to_radians).to_vec(),
        };
        for j in &mut a.joints {
            j.rotor = 0.01;
        }
        a
    }

    pub fn len(&self) -> usize {
        self.joints.len()
    }
    pub fn is_empty(&self) -> bool {
        self.joints.is_empty()
    }

    /// Mass matrix, and the torques for gravity and for the turning that is there already.
    /// `load` is a mass in the hand.
    pub fn dynamics(&self, q: &[f64], v: &[f64], load: f64) -> (DMatrix<f64>, DVector<f64>) {
        let n = self.len();
        let frames = self.frames(q);
        let axes: Vec<V3> = (0..n).map(|i| frames[i].r * self.joints[i].axis).collect();
        let mut m = DMatrix::zeros(n, n);
        let mut bias = DVector::zeros(n);
        // Speeds and the accelerations that are there without any joint speeding up.
        let (mut w, mut dw, mut a, mut at) = (V3::zeros(), V3::zeros(), V3::new(0.0, 0.0, 9.81), V3::zeros());
        for k in 0..n {
            let d = frames[k].t - at;
            a += dw.cross(&d) + w.cross(&w.cross(&d));
            at = frames[k].t;
            dw += w.cross(&(axes[k] * v[k]));
            w += axes[k] * v[k];
            let mut bodies = vec![(self.joints[k].mass, frames[k] * self.joints[k].center, frames[k].r * M3::from_diagonal(&self.joints[k].inertia) * frames[k].r.transpose())];
            if k == n - 1 && load > 0.0 {
                bodies.push((load, frames[n].t, M3::zeros()));
            }
            for (mass, c, inertia) in bodies {
                let d = c - at;
                let ac = a + dw.cross(&d) + w.cross(&w.cross(&d));
                let turn = inertia * dw + w.cross(&(inertia * w));
                let jv: Vec<V3> = (0..=k).map(|i| axes[i].cross(&(c - frames[i].t))).collect();
                for i in 0..=k {
                    bias[i] += mass * jv[i].dot(&ac) + axes[i].dot(&turn);
                    let f = inertia * axes[i];
                    for j in 0..=k {
                        m[(i, j)] += mass * jv[i].dot(&jv[j]) + axes[j].dot(&f);
                    }
                }
            }
        }
        for i in 0..n {
            m[(i, i)] += self.joints[i].rotor;
        }
        (m, bias)
    }
    /// Frames of all joints after they turned, then the hand.
    pub fn frames(&self, q: &[f64]) -> Vec<Pose> {
        let mut p = Pose::identity();
        let mut out = Vec::with_capacity(q.len() + 1);
        for (j, a) in self.joints.iter().zip(q) {
            p = p * j.at * Pose::turn(j.axis * *a);
            out.push(p);
        }
        out.push(p * self.hand);
        out
    }

    pub fn hand_at(&self, q: &[f64]) -> Pose {
        *self.frames(q).last().unwrap()
    }

    /// How the hand moves (first turning, then moving) when each joint turns.
    pub fn jacobian(&self, q: &[f64]) -> DMatrix<f64> {
        let frames = self.frames(q);
        let hand = frames.last().unwrap().t;
        let mut j = DMatrix::zeros(6, self.joints.len());
        for (i, (joint, f)) in self.joints.iter().zip(&frames).enumerate() {
            let axis = f.r * joint.axis;
            let v = cross(axis) * (hand - f.t);
            for k in 0..3 {
                (j[(k, i)], j[(k + 3, i)]) = (axis[k], v[k]);
            }
        }
        j
    }

    pub fn allowed(&self, q: &[f64]) -> bool {
        self.joints.iter().zip(q).all(|(j, a)| (j.limits[0] - 1e-9..=j.limits[1] + 1e-9).contains(a))
    }

    /// Angles that bring the hand to a pose, near the given ones if possible.
    pub fn reach(&self, goal: &Pose, near: &[f64]) -> Option<Vec<f64>> {
        let mut rng = Rng::new(17);
        let mut best: Option<(f64, Vec<f64>)> = None;
        for start in 0..14 {
            let q0: Vec<f64> = match start {
                0 => near.to_vec(),
                1 => {
                    // Straight at it: elbow up, hand down.
                    let mut q = near.to_vec();
                    q[0] = goal.t.y.atan2(goal.t.x);
                    let last = q.len() - 1;
                    (q[1], q[2], q[last - 1]) = (0.2, 1.6, 1.3);
                    q
                }
                _ => self.joints.iter().map(|j| rng.range(j.limits[0], j.limits[1])).collect(),
            };
            if let Some(q) = self.reach_from(goal, q0) {
                let far = q.iter().zip(near).map(|(a, b)| (a - b).abs()).fold(0.0, f64::max);
                if best.as_ref().is_none_or(|b| far < b.0) {
                    best = Some((far, q));
                }
                if start <= 1 && far < 2.6 {
                    break;
                }
            }
        }
        best.map(|b| b.1)
    }

    fn reach_from(&self, goal: &Pose, mut q: Vec<f64>) -> Option<Vec<f64>> {
        // A turning error of 1 degree counts like 2 mm.
        const TURN: f64 = 0.115;
        for _ in 0..80 {
            let now = self.hand_at(&q);
            let w = log(&(goal.r * now.r.transpose()));
            let t = goal.t - now.t;
            if w.norm() < 2e-5 && t.norm() < 2e-6 {
                return self.allowed(&q).then_some(q);
            }
            let e = Vector6::new(w.x * TURN, w.y * TURN, w.z * TURN, t.x, t.y, t.z);
            let mut j = self.jacobian(&q);
            for r in 0..3 {
                j.row_mut(r).scale_mut(TURN);
            }
            let m: Matrix6<f64> = Matrix6::from_iterator((&j * j.transpose()).iter().copied()) + Matrix6::identity() * (1e-7 + 1e-2 * e.norm_squared());
            let step = j.transpose() * DVector::from_column_slice(m.cholesky()?.solve(&e).as_slice());
            let big = step.amax();
            let scale = if big > 0.35 { 0.35 / big } else { 1.0 };
            for ((a, s), j) in q.iter_mut().zip(step.iter()).zip(&self.joints) {
                *a = (*a + s * scale).clamp(j.limits[0], j.limits[1]);
            }
        }
        None
    }

    /// The hand straight down at a place, fingers closing along the direction `yaw`.
    pub fn down(at: V3, yaw: f64) -> Pose {
        Pose { r: rpy(std::f64::consts::PI, 0.0, yaw), t: at }
    }

    /// Angles for the hand straight down. Two fingers grip the same way after half a turn, so the nearer
    /// one of both is taken. Returns the direction of closing with it.
    pub fn reach_down(&self, at: V3, yaw: f64, near: &[f64]) -> Option<(f64, Vec<f64>)> {
        let far = |q: &[f64]| q.iter().zip(near).map(|(a, b)| (a - b).abs()).fold(0.0, f64::max);
        [yaw, yaw + std::f64::consts::PI].into_iter().filter_map(|y| Some((y, self.reach(&Self::down(at, y), near)?))).min_by(|a, b| far(&a.1).total_cmp(&far(&b.1)))
    }

}

/// Turns a small error of the hand into a pose.
pub fn shifted(p: &Pose, w: V3, t: V3) -> Pose {
    Pose { r: exp(w) * p.r, t: p.t + t }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_hand_gets_where_it_should() {
        let arm = Arm::six();
        for far in [0.28, 0.40, 0.52] {
            for side in [-0.95f64, 0.0, 0.95] {
                let (x, y) = (far * side.cos(), far * side.sin());
                for z in [0.02, 0.27] {
                    for yaw in [-1.2, 0.0, 1.2] {
                        let (yaw, q) = arm.reach_down(V3::new(x, y, z), yaw, &arm.rest).unwrap_or_else(|| panic!("cannot reach {x} {y} {z} {yaw}"));
                        let goal = Arm::down(V3::new(x, y, z), yaw);
                        let got = arm.hand_at(&q);
                        assert!((got.t - goal.t).norm() < 1e-5 && got.angle_to(&goal) < 1e-4);
                    }
                }
            }
        }
        assert!(arm.reach(&Arm::down(V3::new(0.9, 0.0, 0.1), 0.0), &arm.rest).is_none());
    }

    #[test]
    fn the_small_arm_reaches_down_too() {
        let arm = Arm::so101();
        for x in [0.14, 0.22] {
            assert!(arm.reach_down(V3::new(x, 0.05, 0.03), 0.4, &arm.rest).is_some(), "{x}");
        }
    }

    /// Gravity must be the slope of the height energy, and the mass matrix must give the kinetic energy.
    #[test]
    fn torques_agree_with_energy() {
        let arm = Arm::six();
        let q = [0.3, 0.2, 1.1, 0.4, 0.8, -0.5];
        let height = |q: &[f64]| {
            let f = arm.frames(q);
            arm.joints.iter().zip(&f).map(|(j, f)| j.mass * 9.81 * (*f * j.center).z).sum::<f64>() + 0.2 * 9.81 * f[6].t.z
        };
        let (_, g) = arm.dynamics(&q, &[0.0; 6], 0.2);
        for i in 0..6 {
            let (mut a, mut b) = (q, q);
            (a[i], b[i]) = (a[i] - 1e-6, b[i] + 1e-6);
            assert!((g[i] - (height(&b) - height(&a)) / 2e-6).abs() < 1e-5);
        }
        // Without torques the whole energy stays the same.
        let (mut q, mut v) = (q.to_vec(), vec![0.4, -0.3, 0.5, 0.2, -0.6, 0.9]);
        let energy = |q: &[f64], v: &[f64]| {
            let (m, _) = arm.dynamics(q, v, 0.2);
            let v = DVector::from_column_slice(v);
            0.5 * (v.transpose() * m * &v)[0] + height(q)
        };
        let from = energy(&q, &v);
        for _ in 0..4000 {
            let slope = |q: &[f64], v: &[f64]| {
                let (m, b) = arm.dynamics(q, v, 0.2);
                m.cholesky().unwrap().solve(&-b).as_slice().to_vec()
            };
            let h = 5e-5;
            let a = slope(&q, &v);
            let vm: Vec<f64> = v.iter().zip(&a).map(|(v, a)| v + a * h / 2.0).collect();
            let qm: Vec<f64> = q.iter().zip(&v).map(|(q, v)| q + v * h / 2.0).collect();
            let a = slope(&qm, &vm);
            for i in 0..6 {
                q[i] += vm[i] * h;
                v[i] += a[i] * h;
            }
        }
        assert!((energy(&q, &v) - from).abs() < 2e-3, "{} {}", energy(&q, &v), from);
    }
}
