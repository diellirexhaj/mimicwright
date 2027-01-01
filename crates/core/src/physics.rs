//! Loose things, a gripper and the bench.
//!
//! The surface of every thing is a cloud of points. Each point that enters the bench, a finger, the palm
//! or another thing is pushed out by a stiff spring with a damper, and held sideways by a second spring
//! that slips as soon as it pulls harder than friction allows (Coulomb friction, Cundall and Strack).
//! Grown out of the gripping physics of Graspwright by the same author.

use crate::math::{M3, Pose, Rng, V3, exp, orthonormal};
use crate::things::{Item, Kind, Solid};

pub const DT: f64 = 1e-4;
const STIFF: f64 = 5000.0;
const GRAVITY: f64 = 9.81;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Touch {
    Bench,
    Left,
    Right,
    Palm,
    Thing(usize),
}

/// Measures of the gripper in metres. The frame of the hand has its origin between the pads, z points
/// out of the hand and the fingers close along x.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Hand {
    pub opening: f64,
    pub width: f64,
    pub thick: f64,
    pub tip: f64,
    pub palm: f64,
}

impl Default for Hand {
    fn default() -> Self {
        Self { opening: 0.092, width: 0.022, thick: 0.009, tip: 0.012, palm: 0.062 }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Gripper {
    pub hand: Hand,
    pub pose: Pose,
    pub spin: V3,
    pub speed: V3,
    pub half: f64,
    pub closing: f64,
    /// Wanted speed of one finger (negative closes), and the largest force of the motor.
    pub want: f64,
    pub force: f64,
}

impl Gripper {
    pub fn new(hand: Hand, pose: Pose) -> Self {
        Self { hand, pose, spin: V3::zeros(), speed: V3::zeros(), half: hand.opening / 2.0, closing: 0.0, want: 0.0, force: 12.0 }
    }
    fn block(&self, t: Touch) -> (V3, V3) {
        let h = &self.hand;
        let long = (h.tip + h.palm) / 2.0;
        let mid = h.tip - long;
        match t {
            Touch::Left => (V3::new(self.half + h.thick / 2.0, 0.0, mid), V3::new(h.thick / 2.0, h.width / 2.0, long)),
            Touch::Right => (V3::new(-self.half - h.thick / 2.0, 0.0, mid), V3::new(h.thick / 2.0, h.width / 2.0, long)),
            _ => (V3::new(0.0, 0.0, -h.palm - 0.014), V3::new(0.058, 0.024, 0.014)),
        }
    }
}

/// What the gripper felt during a step.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Felt {
    pub left: f64,
    pub right: f64,
    /// Everything that pushes on the hand, in the world, and its turning effect around the hand.
    pub force: V3,
    pub torque: V3,
}

#[derive(Clone, Debug)]
pub struct Thing {
    pub kind: Kind,
    pub mass: f64,
    pub friction: f64,
    solids: Vec<Solid>,
    inertia: M3,
    center: V3,
    points: Vec<V3>,
    holds: Vec<Option<(Touch, V3)>>,
    reach: f64,
    /// Of the middle of mass.
    pub pose: Pose,
    pub v: V3,
    pub w: V3,
    pub asleep: bool,
    still: f64,
    /// Touched by the gripper in the last step.
    pub held: [bool; 2],
}

impl Thing {
    pub fn new(kind: Kind, mass: f64, friction: f64) -> Self {
        let solids = kind.solids();
        let gap = if matches!(kind, Kind::Bin | Kind::Tray) { 0.022 } else { 0.0065 };
        let mut points: Vec<V3> = Vec::new();
        for (own, s) in solids.iter().enumerate() {
            let mut skin = Vec::new();
            s.shape.skin(gap, &mut skin);
            for p in skin {
                let p = s.at * p;
                let hidden = solids.iter().enumerate().any(|(i, o)| i != own && o.shape.deep(o.at.inverse() * p).is_some());
                if !hidden && points.iter().all(|q| (p - q).norm_squared() > (gap * 0.55).powi(2)) {
                    points.push(p);
                }
            }
        }
        // Mass is spread evenly over the material, found by throwing darts.
        let far = solids.iter().map(|s| s.at.t.norm() + s.shape.reach()).fold(0.0, f64::max);
        let mut rng = Rng::new(0x7419);
        let (mut n, mut sum, mut square) = (0.0, V3::zeros(), M3::zeros());
        let tall = kind.height();
        for _ in 0..60000 {
            let p = V3::new(rng.range(-far, far), rng.range(-far, far), rng.range(0.0, tall));
            if !kind.hollow(p) && solids.iter().any(|s| s.shape.deep(s.at.inverse() * p).is_some()) {
                n += 1.0;
                sum += p;
                square += p * p.transpose();
            }
        }
        let center = sum / n;
        let c = square / n - center * center.transpose();
        let inertia = (M3::identity() * c.trace() - c) * mass;
        let holds = vec![None; points.len()];
        let points: Vec<V3> = points.into_iter().map(|p| p - center).collect();
        let reach = points.iter().map(|p| p.norm()).fold(0.0, f64::max);
        Self { kind, mass, friction, solids, inertia, center, points, holds, reach, pose: Pose::identity(), v: V3::zeros(), w: V3::zeros(), asleep: false, still: 0.0, held: [false; 2] }
    }

    /// Pose of its own frame, whose origin is the middle of the footprint.
    pub fn frame(&self) -> Pose {
        self.pose * Pose::shift(-self.center)
    }
    pub fn place(&mut self, frame: Pose) {
        self.pose = frame * Pose::shift(self.center);
        (self.v, self.w) = (V3::zeros(), V3::zeros());
        self.holds.fill(None);
        (self.asleep, self.still) = (false, 0.0);
    }
    /// Angle between its own up and the real one.
    pub fn tilt(&self) -> f64 {
        self.pose.r[(2, 2)].clamp(-1.0, 1.0).acos()
    }
    pub fn item(&self) -> Item {
        let f = self.frame();
        Item { kind: self.kind, x: f.t.x, y: f.t.y, yaw: f.r[(1, 0)].atan2(f.r[(0, 0)]), z: f.t.z }
    }
}

#[derive(Clone, Debug)]
pub struct World {
    pub things: Vec<Thing>,
}

impl World {
    pub fn new(items: &[Item], mut property: impl FnMut(Kind) -> (f64, f64)) -> Self {
        let things = items
            .iter()
            .map(|i| {
                let (mass, friction) = property(i.kind);
                let mut t = Thing::new(i.kind, i.kind.mass() * mass, friction);
                t.place(i.pose() * Pose::shift(V3::z() * 1e-4));
                t
            })
            .collect();
        Self { things }
    }

    /// Moves everything by one step of time, the fingers too.
    pub fn step(&mut self, g: &mut Gripper) -> Felt {
        let mut felt = Felt::default();
        let n = self.things.len();
        let mut push = [(V3::zeros(), V3::zeros()); 8];
        for (i, t) in self.things.iter().enumerate() {
            push[i].0 = V3::new(0.0, 0.0, -GRAVITY * t.mass);
        }
        let back = g.pose.inverse();
        let blocks = [Touch::Left, Touch::Right, Touch::Palm].map(|t| (t, g.block(t)));
        // A thing wakes when the hand or something that moves comes near.
        for i in 0..n {
            if self.things[i].asleep {
                let t = &self.things[i];
                let near_hand = (g.pose.t - g.pose.r.column(2) * 0.03 - t.pose.t).norm() < t.reach + 0.085;
                let near_thing = (0..n).any(|k| k != i && !self.things[k].asleep && (self.things[k].pose.t - t.pose.t).norm() < self.things[k].reach + t.reach + 0.004);
                if near_hand || near_thing {
                    self.things[i].asleep = false;
                    self.things[i].still = 0.0;
                }
            }
        }
        for i in 0..n {
            if self.things[i].asleep {
                continue;
            }
            let mut holds = std::mem::take(&mut self.things[i].holds);
            let me = &self.things[i];
            let damp = 0.35 * (STIFF * me.mass / 20.0).sqrt();
            let hand_near = (g.pose.t - g.pose.r.column(2) * 0.03 - me.pose.t).norm() < me.reach + 0.10;
            let mut others = [0usize; 8];
            let mut count = 0;
            for k in 0..n {
                if k != i && (self.things[k].pose.t - me.pose.t).norm() < self.things[k].reach + me.reach {
                    others[count] = k;
                    count += 1;
                }
            }
            let mut held = [false; 2];
            let low = me.pose.t.z < me.reach;
            for (p, hold) in me.points.iter().zip(&mut holds) {
                let arm = me.pose.r * p;
                let at = me.pose.t + arm;
                // What it touches, the way out, how deep, where in the frame of the other, its speed and turn.
                let mut touched: Option<(Touch, V3, f64, V3, V3, M3)> = None;
                if low && at.z < 0.0 {
                    touched = Some((Touch::Bench, V3::z(), -at.z, at, V3::zeros(), M3::identity()));
                }
                if touched.is_none() && hand_near {
                    let q = back * at;
                    if q.z < g.hand.tip && q.y.abs() < 0.025 {
                        for (t, (c, s)) in &blocks {
                            let d = q - c;
                            let deep = s - d.abs();
                            if deep.x <= 0.0 || deep.y <= 0.0 || deep.z <= 0.0 {
                                continue;
                            }
                            let i = deep.imin();
                            let mut n = V3::zeros();
                            n[i] = if d[i] < 0.0 { -1.0 } else { 1.0 };
                            let slide = match t {
                                Touch::Left => V3::new(g.closing, 0.0, 0.0),
                                Touch::Right => V3::new(-g.closing, 0.0, 0.0),
                                _ => V3::zeros(),
                            };
                            let speed = g.speed + g.spin.cross(&(at - g.pose.t)) + g.pose.r * slide;
                            touched = Some((*t, g.pose.r * n, deep[i], d, speed, g.pose.r));
                            break;
                        }
                    }
                }
                if touched.is_none() {
                    'found: for &k in &others[..count] {
                        let o = &self.things[k];
                        let away = at - o.pose.t;
                        if away.norm_squared() > o.reach * o.reach {
                            continue;
                        }
                        let q = o.pose.r.transpose() * away + o.center;
                        for s in &o.solids {
                            let w = s.at.r.transpose() * (q - s.at.t);
                            if let Some((n, d)) = s.shape.deep(w) {
                                touched = Some((Touch::Thing(k), o.pose.r * (s.at.r * n), d, q, o.v + o.w.cross(&away), o.pose.r));
                                break 'found;
                            }
                        }
                    }
                }
                let Some((t, n, deep, own, speed, turn)) = touched else {
                    *hold = None;
                    continue;
                };
                let v = me.v + me.w.cross(&arm) - speed;
                let press = (STIFF * deep - damp * v.dot(&n)).max(0.0);
                let anchor = match hold {
                    Some((k, a)) if *k == t => *a,
                    _ => own,
                };
                let mut gone = turn * (own - anchor);
                gone -= n * gone.dot(&n);
                let vt = v - n * v.dot(&n);
                let mut pull = -gone * STIFF - vt * damp;
                let most = me.friction * press;
                let size = pull.norm();
                if size > most {
                    pull *= most / size.max(1e-12);
                    gone = -(pull + vt * damp) / STIFF;
                }
                *hold = Some((t, own - turn.transpose() * gone));
                let f = n * press + pull;
                push[i].0 += f;
                push[i].1 += arm.cross(&f);
                match t {
                    Touch::Bench => {}
                    Touch::Thing(k) => {
                        push[k].0 -= f;
                        push[k].1 -= (at - self.things[k].pose.t).cross(&f);
                    }
                    finger => {
                        let on = -(g.pose.r.transpose() * f).x;
                        match finger {
                            Touch::Left => (felt.left, held[0]) = (felt.left + on, true),
                            Touch::Right => (felt.right, held[1]) = (felt.right - on, true),
                            _ => {}
                        }
                        felt.force -= f;
                        felt.torque -= (at - g.pose.t).cross(&f);
                    }
                }
            }
            self.things[i].holds = holds;
            self.things[i].held = held;
        }
        for (t, (force, torque)) in self.things.iter_mut().zip(push) {
            if t.asleep {
                continue;
            }
            t.v += force / t.mass * DT;
            let inertia = t.pose.r * t.inertia * t.pose.r.transpose();
            let turn = torque - t.w.cross(&(inertia * t.w));
            t.w += inertia.try_inverse().unwrap_or_else(M3::zeros) * turn * DT;
            t.v *= 1.0 - 0.05 * DT;
            t.w *= 1.0 - 2.0 * DT;
            t.pose.t += t.v * DT;
            t.pose.r = nearly(exp(t.w * DT) * t.pose.r);
            let calm = t.v.norm() < 1.5e-3 && t.w.norm() < 0.03 && t.held == [false; 2];
            t.still = if calm { t.still + DT } else { 0.0 };
            if t.still > 0.15 {
                t.asleep = true;
                (t.v, t.w) = (V3::zeros(), V3::zeros());
            }
        }
        // Both fingers hang on one motor, so they move together.
        let drive = ((g.want - g.closing) * 600.0).clamp(-g.force, g.force) * 2.0;
        g.closing += (drive + felt.left + felt.right) / (2.0 * 0.06) * DT;
        g.half += g.closing * DT;
        if g.half < 0.0 || g.half > g.hand.opening / 2.0 {
            g.half = g.half.clamp(0.0, g.hand.opening / 2.0);
            g.closing = 0.0;
        }
        g.pose.t += g.speed * DT;
        if g.spin != V3::zeros() {
            g.pose.r = nearly(exp(g.spin * DT) * g.pose.r);
        }
        felt
    }
}

/// One step towards a true rotation. Enough, because the error of a single step of time is tiny.
fn nearly(m: M3) -> M3 {
    let near = m * 1.5 - m * m.transpose() * m * 0.5;
    if (near.determinant() - 1.0).abs() > 1e-3 { orthonormal(&near) } else { near }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn away() -> Gripper {
        Gripper::new(Hand::default(), Pose::shift(V3::new(0.0, 0.0, 2.0)))
    }

    #[test]
    fn a_cup_falls_like_everything_else_and_rests() {
        let mut w = World::new(&[Item { z: 0.5, ..Item::new(Kind::Cup, 0.0, 0.0, 0.0) }], |_| (1.0, 0.5));
        let from = w.things[0].pose.t.z;
        let mut g = away();
        (0..2000).for_each(|_| _ = w.step(&mut g));
        assert!((from - w.things[0].pose.t.z - 0.1962).abs() < 1e-3);
        let mut w = World::new(&[Item { z: 0.01, ..Item::new(Kind::Cup, 0.0, 0.0, 0.0) }], |_| (1.0, 0.5));
        (0..12000).for_each(|_| _ = w.step(&mut g));
        let t = &w.things[0];
        assert!(t.frame().t.z.abs() < 1e-3 && t.tilt() < 0.02 && t.asleep, "{:?} {}", t.frame().t, t.tilt());
    }

    #[test]
    fn a_cube_stays_on_another_cube_and_falls_from_its_edge() {
        let stack = |off: f64| {
            let mut w = World::new(&[Item::new(Kind::Cube, 0.0, 0.0, 0.0), Item { z: 0.041, ..Item::new(Kind::Cube, off, 0.0, 0.0) }], |_| (1.0, 0.5));
            let mut g = away();
            (0..15000).for_each(|_| _ = w.step(&mut g));
            w.things[1].frame().t.z
        };
        assert!((stack(0.010) - 0.040).abs() < 1e-3, "{}", stack(0.010));
        assert!(stack(0.024) < 0.03, "{}", stack(0.024));
    }

    /// Two fingers hold a weight of up to 2 m F.
    #[test]
    fn the_grip_holds_what_friction_allows() {
        let lifted = |force: f64| {
            let mut w = World::new(&[Item::new(Kind::Cube, 0.0, 0.0, 0.0)], |_| (0.2 / 0.045, 0.5));
            let down = Pose { r: M3::new(1.0, 0.0, 0.0, 0.0, -1.0, 0.0, 0.0, 0.0, -1.0), t: V3::new(0.0, 0.0, 0.02) };
            let mut g = Gripper::new(Hand::default(), down);
            (g.force, g.want) = (force, -0.05);
            (0..6000).for_each(|_| _ = w.step(&mut g));
            g.speed = V3::new(0.0, 0.0, 0.1);
            (0..8000).for_each(|_| _ = w.step(&mut g));
            g.speed = V3::zeros();
            (0..3000).for_each(|_| _ = w.step(&mut g));
            w.things[0].frame().t.z
        };
        // 0.2 kg are 1.96 N, so each finger has to press with 1.96 N at a friction of 0.5.
        assert!(lifted(2.7) > 0.07, "{}", lifted(2.7));
        assert!(lifted(1.4) < 0.03, "{}", lifted(1.4));
    }
}
