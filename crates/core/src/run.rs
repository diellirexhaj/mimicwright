//! Carries out a plan with simulated motors, a simulated gripper and loose things, and records it.

use crate::arm::Arm;
use crate::learn::{Goal, Skill, Step};
use crate::math::{Pose, Rng, V3};
use crate::physics::{self, Gripper, Hand, World};
use crate::plan::Plan;
use crate::things::{Item, Kind};
use nalgebra::DVector;

/// How the real arm differs from what the plan believes.
#[derive(Clone, Debug, PartialEq)]
pub struct Flaws {
    /// Error of the zero of every joint, in radians.
    pub zero: Vec<f64>,
    /// Its masses, as a share of the believed ones.
    pub mass: f64,
    /// Friction in the joints, as a share of the largest torque.
    pub friction: f64,
    /// Shift between what the camera calls a place and what the arm calls it.
    pub shift: V3,
}

impl Flaws {
    pub fn none(arm: &Arm) -> Self {
        Self { zero: vec![0.0; arm.len()], mass: 1.0, friction: 0.0, shift: V3::zeros() }
    }
    /// An arm as it might come off somebody's desk.
    pub fn some(arm: &Arm, rng: &mut Rng) -> Self {
        Self {
            zero: arm.joints.iter().map(|_| rng.normal() * 0.15f64.to_radians()).collect(),
            mass: rng.range(0.92, 1.08),
            friction: rng.range(0.005, 0.03),
            shift: V3::new(rng.normal(), rng.normal(), 0.0) * 0.0015 + V3::z() * rng.normal() * 0.001,
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Shot {
    /// Real angles, turning speeds and torques.
    pub q: Vec<f64>,
    pub v: Vec<f64>,
    pub tau: Vec<f64>,
    pub half: f64,
    /// Force of the fingers, and the largest that anything pushed against the hand.
    pub squeeze: f64,
    pub push: f64,
    /// Frames of all things.
    pub things: Vec<Pose>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Event {
    pub t: f64,
    pub text: String,
    pub bad: bool,
}

/// How a run ended.
#[derive(Clone, Debug, PartialEq)]
pub struct Verdict {
    pub good: bool,
    pub why: String,
}

/// 100 pictures a second.
#[derive(Clone, Debug)]
pub struct Record {
    pub shots: Vec<Shot>,
    pub events: Vec<Event>,
    pub verdict: Verdict,
    /// Largest error between the wanted and the real place of the hand.
    pub off: f64,
}

pub struct Physics<'a> {
    pub flaws: &'a Flaws,
    /// Factor of the mass and friction for every thing.
    pub property: &'a [(f64, f64)],
}

pub fn run(arm: &Arm, skill: &Skill, plan: &Plan, items: &[Item], nature: Physics) -> Record {
    let n = arm.len();
    let mut i = 0;
    let mut world = World::new(items, |_| {
        i += 1;
        nature.property.get(i - 1).copied().unwrap_or((1.0, 0.5))
    });
    let flaws = nature.flaws;
    // The arm as it is. Its angles are the ones its sensors tell plus the error of the zero.
    let mut real = arm.clone();
    for j in &mut real.joints {
        j.mass *= flaws.mass;
        j.inertia *= flaws.mass;
    }
    let place = |q: &[f64]| -> Pose {
        let q: Vec<f64> = q.iter().zip(&flaws.zero).map(|(a, b)| a + b).collect();
        let p = arm.hand_at(&q);
        Pose { r: p.r, t: p.t + flaws.shift }
    };
    let mut q = plan.samples[0].q.clone();
    let mut v = vec![0.0; n];
    let mut g = Gripper::new(Hand::default(), place(&q));
    g.half = plan.samples[0].half;
    const DT: f64 = 1e-3;
    let sub = (DT / physics::DT).round() as usize;
    let mut shots = Vec::with_capacity(plan.samples.len());
    let mut events: Vec<Event> = Vec::new();
    let mut outside = (V3::zeros(), V3::zeros());
    let mut off: f64 = 0.0;
    let mut held_before = false;
    let mut lost = false;
    let mut said = usize::MAX;
    let steps = plan.samples.len() * 10;
    for k in 0..steps {
        let t = k as f64 * DT;
        let (s0, s1) = (&plan.samples[k / 10], &plan.samples[(k / 10 + 1).min(plan.samples.len() - 1)]);
        let f = (k % 10) as f64 / 10.0;
        let mix = |a: &[f64], b: &[f64]| -> Vec<f64> { a.iter().zip(b).map(|(a, b)| a + (b - a) * f).collect() };
        let (wq, wv, wa) = (mix(&s0.q, &s1.q), mix(&s0.v, &s1.v), mix(&s0.a, &s1.a));
        // The controller knows its own model, not the flaws and not the load.
        let pull: Vec<f64> = (0..n).map(|i| wa[i] + 900.0 * (wq[i] - q[i]) + 60.0 * (wv[i] - v[i])).collect();
        let (m, b) = arm.dynamics(&q, &v, 0.0);
        let tau: Vec<f64> = (m * DVector::from_vec(pull) + b).iter().zip(&arm.joints).map(|(t, j)| t.clamp(-j.torque, j.torque)).collect();
        let (m, b) = real.dynamics(&q, &v, 0.0);
        let jac = arm.jacobian(&q);
        let mut sum = DVector::zeros(n);
        for i in 0..n {
            let rub = real.joints[i].torque * flaws.friction * (v[i] / 0.02).tanh();
            let felt: f64 = (0..3).map(|c| jac[(c, i)] * outside.1[c] + jac[(c + 3, i)] * outside.0[c]).sum();
            sum[i] = tau[i] - b[i] - rub + felt;
        }
        let acc = m.cholesky().map(|c| c.solve(&sum)).unwrap_or_else(|| DVector::zeros(n));
        for i in 0..n {
            v[i] += acc[i] * DT;
            q[i] += v[i] * DT;
        }
        // The hand moves evenly to where the joints put it.
        let next = place(&q);
        g.speed = (next.t - g.pose.t) / DT;
        g.spin = crate::math::log(&(next.r * g.pose.r.transpose())) / DT;
        g.force = s0.force;
        g.want = ((s0.half - g.half) * 25.0).clamp(-0.09, 0.09);
        let (mut force, mut torque, mut squeeze) = (V3::zeros(), V3::zeros(), 0.0);
        for _ in 0..sub {
            let felt = world.step(&mut g);
            force += felt.force / sub as f64;
            torque += felt.torque / sub as f64;
            squeeze += (felt.left.max(0.0) + felt.right.max(0.0)) / 2.0 / sub as f64;
        }
        outside = (force, torque);
        off = off.max((arm.hand_at(&q).t - arm.hand_at(&wq).t).norm());
        if k % 10 == 0 {
            shots.push(Shot { q: q.clone(), v: v.clone(), tau, half: g.half, squeeze, push: force.norm(), things: world.things.iter().map(|t| t.frame()).collect() });
            if let Some(at) = plan.span(t) {
                let span = plan.spans[at];
                let c = &skill.carries[span.carry];
                let name = skill.kinds[c.thing].name();
                if at != said {
                    said = at;
                    if span.step == Step::Lift {
                        held_before = world.things[c.thing].held == [true; 2];
                        lost = false;
                        let text = if held_before { format!("holds the {name} with {squeeze:.1} N") } else { format!("closed, but the {name} is not between the fingers") };
                        events.push(Event { t, text, bad: !held_before });
                    } else if span.step == Step::Release {
                        events.push(Event { t, text: format!("lets go of the {name}"), bad: false });
                    }
                }
                if matches!(span.step, Step::Lift | Step::Move) && held_before && !lost && squeeze < 0.2 {
                    lost = true;
                    events.push(Event { t, text: format!("lost the {name} on the way"), bad: true });
                }
            }
        }
    }
    let verdict = judge(skill, items, &world);
    events.push(Event { t: plan.seconds(), text: if verdict.good { "done, everything is where it belongs".into() } else { verdict.why.clone() }, bad: !verdict.good });
    Record { shots, events, verdict, off }
}

/// Looks at the bench after a run. Only what really stands where counts, not what the plan wanted.
fn judge(skill: &Skill, before: &[Item], world: &World) -> Verdict {
    let bad = |why: String| Verdict { good: false, why };
    let mut moved = vec![false; before.len()];
    for c in &skill.carries {
        moved[c.thing] = true;
        let t = &world.things[c.thing];
        let (i, name) = (t.item(), t.kind.name());
        match c.goal {
            Goal::At(k) => {
                let o = &world.things[k];
                let base = o.item();
                let d = (i.x - base.x).hypot(i.y - base.y);
                let on = o.kind.name();
                if o.kind == Kind::Bin {
                    let inside = o.frame().inverse() * t.pose.t;
                    if inside.x.abs() > 0.075 || inside.y.abs() > 0.075 || inside.z > 0.13 || inside.z < 0.0 {
                        return bad(format!("the {name} is not in the bin"));
                    }
                } else {
                    if t.tilt() > 0.2 {
                        return bad(format!("the {name} fell over"));
                    }
                    if (i.z - base.z - o.kind.top()).abs() > 0.006 {
                        return bad(format!("the {name} does not stand on the {on}"));
                    }
                    if d > o.kind.holds().unwrap_or(0.0) {
                        return bad(format!("the {name} stands {:.0} mm from the middle of the {on}", d * 1e3));
                    }
                }
            }
            Goal::Spot => {
                if t.tilt() > 0.2 {
                    return bad(format!("the {name} fell over"));
                }
                let d = (i.x - c.offset[0]).hypot(i.y - c.offset[1]);
                if d > 0.02 {
                    return bad(format!("the {name} is {:.0} mm away from its place", d * 1e3));
                }
            }
        }
    }
    for (k, (t, b)) in world.things.iter().zip(before).enumerate() {
        if moved[k] {
            continue;
        }
        let i = t.item();
        if t.tilt() > 0.2 {
            return bad(format!("the {} was knocked over", t.kind.name()));
        }
        if (i.x - b.x).hypot(i.y - b.y) > 0.03 {
            return bad(format!("the {} was pushed away by {:.0} mm", t.kind.name(), (i.x - b.x).hypot(i.y - b.y) * 1e3));
        }
    }
    Verdict { good: true, why: "everything stands where it should".into() }
}
