//! From steps to the motion of an arm, for things that stand anywhere: where to grip, a way that keeps
//! the shape the person showed, angles for every moment, and a speed that the motors can follow.

use crate::arm::Arm;
use crate::learn::{Carry, Goal, Skill, Step};
use crate::math::{Pose, V3};
use crate::people::{fitting, wrap, wrap4};
use crate::physics::Hand;
use crate::things::{Item, Kind, Solid};
use nalgebra::DVector;
use serde::{Deserialize, Serialize};

/// Seconds from one sample to the next.
pub const DT: f64 = 0.01;

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Span {
    pub carry: usize,
    pub step: Step,
    pub from: f64,
    pub to: f64,
    /// The same step in the demonstration.
    pub shown: [f64; 2],
}

#[derive(Clone, Debug, PartialEq)]
pub struct Sample {
    pub q: Vec<f64>,
    pub v: Vec<f64>,
    pub a: Vec<f64>,
    /// Wanted half opening of the fingers, and the largest force.
    pub half: f64,
    pub force: f64,
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Peak {
    /// Shares of what the motor can do.
    pub speed: f64,
    pub torque: f64,
    /// Nearest distance to an end of the joint, in radians.
    pub room: f64,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Plan {
    pub samples: Vec<Sample>,
    pub spans: Vec<Span>,
    pub peaks: Vec<Peak>,
    pub notes: Vec<String>,
    /// Place of the hand at every sample.
    pub way: Vec<V3>,
}

impl Plan {
    pub fn seconds(&self) -> f64 {
        self.samples.len() as f64 * DT
    }
    pub fn at(&self, t: f64) -> &Sample {
        &self.samples[((t / DT) as usize).min(self.samples.len() - 1)]
    }
    pub fn span(&self, t: f64) -> Option<usize> {
        self.spans.iter().rposition(|s| t >= s.from)
    }
    /// The moment of the demonstration that belongs to a moment of the robot.
    pub fn shown_at(&self, t: f64) -> f64 {
        let Some(s) = self.span(t).map(|i| self.spans[i]) else { return 0.0 };
        s.shown[0] + (s.shown[1] - s.shown[0]) * ((t - s.from) / (s.to - s.from).max(1e-6)).clamp(0.0, 1.0)
    }
}

/// What a motor may be asked for, as a share of what it can do.
pub const MOTOR: f64 = 0.80;

fn ease(s: f64) -> f64 {
    let s = s.clamp(0.0, 1.0);
    s * s * s * (10.0 - 15.0 * s + 6.0 * s * s)
}

/// A thing in the way.
struct Block {
    item: Item,
    solids: Vec<Solid>,
}

struct Site<'a> {
    arm: &'a Arm,
    hand: Hand,
    blocks: Vec<Block>,
    /// Height of the bench, seen from the foot of the arm.
    floor: f64,
}

fn box_points(c: V3, s: V3, n: [usize; 3]) -> Vec<V3> {
    let mut out = Vec::new();
    for x in 0..=n[0] {
        for y in 0..=n[1] {
            for z in 0..=n[2] {
                let f = |i: usize, n: usize| 2.0 * i as f64 / n as f64 - 1.0;
                out.push(c + V3::new(s.x * f(x, n[0]), s.y * f(y, n[1]), s.z * f(z, n[2])));
            }
        }
    }
    out
}

/// What the hand has to do with the things around it at one moment.
#[derive(Clone, Copy)]
struct Now {
    half: f64,
    /// The thing it is about to take, or has. Its own fingers may touch it.
    own: usize,
    carried: Option<(f64, f64)>,
    /// The thing on which it is put down.
    onto: Option<usize>,
}

impl Site<'_> {
    /// The first thing that the arm, the hand or its load would touch.
    fn touches(&self, q: &[f64], now: Now) -> Option<String> {
        let f = self.arm.frames(q);
        let tcp = *f.last().unwrap();
        let h = &self.hand;
        let n = self.arm.len();
        // Arm: capsules against the upright cylinder around each thing.
        let bones: [(V3, V3, f64); 3] = if n == 6 {
            [(f[1].t, f[2].t, 0.060), (f[2].t, f[4].t, 0.052), (f[4].t, f[5].t, 0.048)]
        } else {
            [(f[1].t, f[2].t, 0.030), (f[2].t, f[3].t, 0.030), (f[3].t, f[4].t, 0.030)]
        };
        for (a, b, r) in bones {
            for i in 0..=8 {
                let p = a + (b - a) * (i as f64 / 8.0);
                if p.z < self.floor + r + 0.004 && i > 0 {
                    return Some("the bench".into());
                }
                for (k, o) in self.blocks.iter().enumerate() {
                    if k == now.own && now.carried.is_some() {
                        continue;
                    }
                    let side = (p.x - o.item.x).hypot(p.y - o.item.y) - o.item.kind.radius();
                    let up = p.z - (o.item.z + o.item.kind.height());
                    if side.max(0.0).hypot(up.max(0.0)) < r + 0.004 {
                        return Some(format!("the {}", o.item.kind.name()));
                    }
                }
            }
        }
        let long = (h.tip + h.palm) / 2.0;
        let mut points = box_points(V3::new(now.half + h.thick / 2.0, 0.0, h.tip - long), V3::new(h.thick / 2.0, h.width / 2.0, long), [1, 1, 5]);
        points.extend(points.clone().iter().map(|p| V3::new(-p.x, p.y, p.z)));
        let fingers = points.len();
        points.extend(box_points(V3::new(0.0, 0.0, -h.palm - 0.014), V3::new(0.058, 0.030, 0.014), [5, 2, 1]));
        for (i, p) in points.iter().enumerate() {
            let p = tcp * *p;
            if p.z < self.floor + 0.0025 {
                return Some("the bench".into());
            }
            for (k, o) in self.blocks.iter().enumerate() {
                if k == now.own && i < fingers {
                    continue;
                }
                let margin = if k == now.own || Some(k) == now.onto { 0.002 } else { 0.007 };
                let inside = o.item.pose().inverse() * p;
                if o.solids.iter().any(|s| s.shape.near(s.at.inverse() * inside, margin)) {
                    return Some(format!("the {}", o.item.kind.name()));
                }
            }
        }
        if let Some((hold, yaw)) = now.carried {
            let me = &self.blocks[now.own];
            let closing = tcp.r[(1, 0)].atan2(tcp.r[(0, 0)]);
            let pose = Item { x: tcp.t.x, y: tcp.t.y, z: tcp.t.z - hold, yaw: closing + yaw, ..me.item }.pose();
            let (r, tall) = (me.item.kind.radius().min(0.040), me.item.kind.height());
            for z in [0.0, tall * 0.5, tall] {
                for i in 0..12 {
                    let a = i as f64 / 12.0 * std::f64::consts::TAU;
                    let p = pose * V3::new(r * a.cos(), r * a.sin(), z);
                    for (k, o) in self.blocks.iter().enumerate() {
                        if k == now.own {
                            continue;
                        }
                        let margin = if Some(k) == now.onto { -0.004 } else { 0.007 };
                        let inside = o.item.pose().inverse() * p;
                        if o.solids.iter().any(|s| s.shape.near(s.at.inverse() * inside, margin)) {
                            return Some(format!("the {}", o.item.kind.name()));
                        }
                    }
                }
            }
        }
        None
    }
}

/// Soft corners, and points at equal distances. Both ends stay.
fn soften(way: &[V3], parts: usize) -> Vec<V3> {
    let mut v = spread(way, parts);
    for _ in 0..3 {
        let old = v.clone();
        for i in 0..v.len() {
            // The window shrinks towards the ends, so they keep their place and direction.
            let r = (parts / 14).min(i).min(v.len() - 1 - i);
            v[i] = old[i - r..=i + r].iter().sum::<V3>() / (2 * r + 1) as f64;
        }
    }
    spread(&v, parts)
}

fn spread(way: &[V3], parts: usize) -> Vec<V3> {
    let mut far = vec![0.0];
    for w in way.windows(2) {
        far.push(far.last().unwrap() + (w[1] - w[0]).norm());
    }
    let all = *far.last().unwrap();
    let mut k = 0;
    (0..=parts)
        .map(|i| {
            let d = all * i as f64 / parts as f64;
            while k + 2 < far.len() && far[k + 1] < d {
                k += 1;
            }
            let s = ((d - far[k]) / (far[k + 1] - far[k]).max(1e-12)).clamp(0.0, 1.0);
            way[k] + (way[k + 1] - way[k]) * s
        })
        .collect()
}

/// A piece of the motion that starts and ends at rest.
struct Leg {
    q: Vec<Vec<f64>>,
    seconds: f64,
    load: f64,
    half: [f64; 2],
    force: f64,
    /// Steps in it, with the share of the way at which each ends.
    steps: Vec<(Step, f64, [f64; 2])>,
    carry: usize,
}

const PARTS: usize = 120;

struct Failure(String);

/// Everything that is fixed for one try at one carry.
struct Attempt {
    legs: Vec<Leg>,
    end: Vec<f64>,
    item: Item,
    note: Option<String>,
}

fn follow(site: &Site, way: &[(V3, f64)], from: &[f64], now: impl Fn(usize) -> Now) -> Result<Vec<Vec<f64>>, (Failure, bool)> {
    let mut out: Vec<Vec<f64>> = Vec::with_capacity(way.len());
    let mut near = from.to_vec();
    for (i, (p, yaw)) in way.iter().enumerate() {
        let Some(q) = site.arm.reach(&Arm::down(*p, *yaw), &near) else {
            return Err((Failure(format!("the arm does not reach {:.0} / {:.0} / {:.0} mm", p.x * 1e3, p.y * 1e3, p.z * 1e3)), false));
        };
        if i > 0 && q.iter().zip(&near).any(|(a, b)| (a - b).abs() > 0.5) {
            return Err((Failure("a joint would have to flip over".into()), false));
        }
        if (i % 3 == 0 || i + 1 == way.len())
            && let Some(what) = site.touches(&q, now(i))
        {
            return Err((Failure(format!("the arm would touch {what}")), true));
        }
        near.clone_from(&q);
        out.push(q);
    }
    Ok(out)
}

/// One carry with one direction of the fingers.
fn attempt(site: &Site, c: &Carry, n: usize, start: &[f64], closing: f64, last: bool) -> Result<Attempt, Failure> {
    let item = site.blocks[c.thing].item;
    let kind = item.kind;
    let hold = c.hold;
    let shown = |s: Step| [c.times[s as usize], c.times[s as usize + 1]];
    let took = |a: Step, b: Step| c.times[b as usize + 1] - c.times[a as usize];
    let wide = (kind.width() / 2.0 + 0.015).min(site.hand.opening / 2.0);
    let shut = kind.width() / 2.0;
    let grip = item.at() + V3::z() * hold;
    // Where it goes.
    let (goal, goal_yaw, onto) = match c.goal {
        Goal::At(k) => {
            let o = &site.blocks[k].item;
            let (cs, sn) = (o.yaw.cos(), o.yaw.sin());
            let d = if o.kind.round() { c.offset } else { [cs * c.offset[0] - sn * c.offset[1], sn * c.offset[0] + cs * c.offset[1]] };
            let yaw = if kind == Kind::Cube && !o.kind.round() { item.yaw + wrap4(o.yaw - item.yaw) } else { item.yaw };
            (V3::new(o.x + d[0], o.y + d[1], o.z + o.kind.top() + c.drop + 0.0015), yaw, Some(k))
        }
        Goal::Spot => (V3::new(c.offset[0], c.offset[1], site.floor + c.drop + 0.0015), item.yaw + c.turned, None),
    };
    let put = goal + V3::z() * hold;
    let put_closing = closing + wrap(goal_yaw - item.yaw);
    let here = site.arm.hand_at(start);
    let here_yaw = here.r[(1, 0)].atan2(here.r[(0, 0)]);
    let mut legs = Vec::new();
    // Reach: across at a safe height, then straight down.
    let mut above = kind.height() - hold + site.hand.tip + 0.030;
    let (q1, reach_note) = loop {
        let high = grip + V3::z() * above;
        let mut corner = high;
        corner.z = corner.z.max(here.t.z.min(high.z + 0.05));
        let way = soften(&[here.t, corner, high, grip], PARTS);
        let level = (grip.z + above * 0.75, here.t.z);
        let turned = wrap(closing - here_yaw);
        let whole: Vec<(V3, f64)> = way.iter().enumerate().map(|(i, p)| (*p, here_yaw + turned * ease(i as f64 / PARTS as f64 / 0.62))).collect();
        let _ = level;
        match follow(site, &whole, start, |_| Now { half: wide, own: c.thing, carried: None, onto: None }) {
            Ok(q) => break (q, None::<String>),
            Err((_, true)) if above < 0.26 => above += 0.035,
            Err((f, _)) => return Err(f),
        }
    };
    let _ = reach_note;
    let at_grip = q1.last().unwrap().clone();
    legs.push(Leg { q: q1, seconds: took(Step::Reach, Step::Reach), load: 0.0, half: [wide; 2], force: c.force, steps: vec![(Step::Reach, 1.0, shown(Step::Reach))], carry: n });
    legs.push(Leg { q: vec![at_grip.clone()], seconds: took(Step::Grab, Step::Grab).clamp(0.45, 0.8), load: 0.0, half: [wide, 0.0], force: c.force, steps: vec![(Step::Grab, 1.0, shown(Step::Grab))], carry: n });
    // Lift, move, place: the way the person went, stretched between the new places.
    let line = V3::new(put.x - grip.x, put.y - grip.y, 0.0);
    let long = line.norm();
    let aside = V3::new(-line.y, line.x, 0.0);
    let end = c.way.last().map_or(0.0, |w| w[2]);
    let bump = c.way.iter().map(|w| w[2] - w[0].clamp(0.0, 1.0) * end).fold(0.0, f64::max).max(0.01);
    let floor = onto.map_or(site.floor, |k| site.blocks[k].item.z + site.blocks[k].item.kind.height()).max(item.z);
    let mut clear = (c.lift).clamp(0.05, 0.14);
    let least = (floor + 0.02 + hold - grip.z.min(put.z)).max(0.045);
    let mut raised = false;
    let (q3, borders, clear) = loop {
        let lift = clear.max(least);
        let mut raw = vec![grip];
        for w in &c.way[1..c.way.len() - 1] {
            let s = w[0].clamp(0.0, 1.0);
            let mut p = grip + line * s + aside * w[1].clamp(-0.4, 0.4);
            let human = grip.z + (put.z - grip.z) * s + (w[2] - w[0].clamp(0.0, 1.0) * end) / bump * lift;
            // Near both ends it goes almost straight up and down.
            let a = grip.z + (V3::new(p.x - grip.x, p.y - grip.y, 0.0).norm() - 0.004) * 7.0;
            let b = put.z + (V3::new(p.x - put.x, p.y - put.y, 0.0).norm() - 0.004) * 7.0;
            let safe = grip.z.max(put.z).max(grip.z.min(put.z) + lift);
            p.z = human.max(safe.min(a).min(b));
            raw.push(p);
        }
        raw.push(put);
        // A last piece that is really upright.
        let top = grip.z.max(put.z).max(grip.z.min(put.z) + lift);
        let mut way = vec![grip, V3::new(grip.x, grip.y, grip.z + (top - grip.z) * 0.6)];
        way.extend(raw.iter().skip(1).take(raw.len() - 2).filter(|p| p.z > grip.z.max(put.z).min(top) - 0.25 * lift.min(0.1)).copied());
        way.push(V3::new(put.x, put.y, put.z + (top - put.z) * 0.6));
        way.push(put);
        let way = soften(&way, PARTS);
        let share = |p: &V3| if long > 1e-6 { ((p - grip).dot(&line) / (long * long)).clamp(0.0, 1.0) } else { 0.0 };
        let turned = put_closing - closing;
        let whole: Vec<(V3, f64)> = way.iter().map(|p| (*p, closing + turned * ease(share(p)))).collect();
        let carried = Some((hold, item.yaw - closing));
        let now = |i: usize| Now { half: shut, own: c.thing, carried, onto: onto.filter(|_| share(&way[i]) > 0.5) };
        match follow(site, &whole, &at_grip, now) {
            Ok(q) => {
                let up = way.iter().position(|p| share(p) > 0.10).unwrap_or(PARTS / 4).max(1) as f64 / PARTS as f64;
                let down = way.iter().rposition(|p| share(p) < 0.93).unwrap_or(PARTS * 3 / 4).min(PARTS - 1) as f64 / PARTS as f64;
                break (q, (up, down.max(up + 0.05).min(0.98)), lift);
            }
            Err((_, true)) if lift < 0.30 => (clear, raised) = (lift + 0.025, true),
            Err((f, _)) => return Err(f),
        }
    };
    let at_put = q3.last().unwrap().clone();
    legs.push(Leg {
        q: q3,
        seconds: took(Step::Lift, Step::Place),
        load: kind.mass(),
        half: [0.0; 2],
        force: c.force,
        steps: vec![(Step::Lift, borders.0, shown(Step::Lift)), (Step::Move, borders.1, shown(Step::Move)), (Step::Place, 1.0, shown(Step::Place))],
        carry: n,
    });
    let free = (kind.width() / 2.0 + 0.013).min(site.hand.opening / 2.0);
    legs.push(Leg { q: vec![at_put.clone()], seconds: took(Step::Release, Step::Release).clamp(0.45, 0.8), load: 0.0, half: [free; 2], force: c.force, steps: vec![(Step::Release, 1.0, shown(Step::Release))], carry: n });
    // Away: straight up, and at the end home.
    let up = V3::new(put.x, put.y, put.z + kind.height() - hold + site.hand.tip + 0.05);
    let way: Vec<(V3, f64)> = soften(&[put, up], 40).into_iter().map(|p| (p, put_closing)).collect();
    let mut q5 = follow(site, &way, &at_put, |_| Now { half: free, own: c.thing, carried: None, onto: None }).or_else(|_| follow(site, &way, &at_put, |_| Now { half: free, own: c.thing, carried: None, onto })).map_err(|e| e.0)?;
    let put_item = Item { x: goal.x, y: goal.y, z: goal.z - 0.0015 - if matches!(onto, Some(k) if site.blocks[k].item.kind == Kind::Bin) { c.drop } else { 0.0 }, yaw: goal_yaw, kind };
    if last {
        let a = q5.last().unwrap().clone();
        for i in 1..=80 {
            let s = i as f64 / 80.0;
            q5.push(a.iter().zip(&site.arm.rest).map(|(a, b)| a + (b - a) * s).collect());
        }
        // Without this the turn home would begin with a jerk.
        for _ in 0..3 {
            let old = q5.clone();
            for i in 0..q5.len() {
                let r = 14.min(i).min(q5.len() - 1 - i);
                q5[i] = (0..site.arm.len()).map(|k| old[i - r..=i + r].iter().map(|q| q[k]).sum::<f64>() / (2 * r + 1) as f64).collect();
            }
        }
    }
    let end = q5.last().unwrap().clone();
    legs.push(Leg { q: q5, seconds: took(Step::Retreat, Step::Retreat).max(0.8), load: 0.0, half: [free; 2], force: c.force, steps: vec![(Step::Retreat, 1.0, shown(Step::Retreat))], carry: n });
    let note = raised.then(|| format!("carry {}: higher than shown ({:.0} mm), so that nothing is touched", n + 1, clear * 1e3));
    Ok(Attempt { legs, end, item: put_item, note })
}

/// Angles at a share of the way, with soft joints between the points.
fn between(q: &[Vec<f64>], s: f64) -> Vec<f64> {
    if q.len() == 1 {
        return q[0].clone();
    }
    let f = s.clamp(0.0, 1.0) * (q.len() - 1) as f64;
    let i = (f as usize).min(q.len() - 2);
    let t = f - i as f64;
    let g = |k: isize| &q[k.clamp(0, q.len() as isize - 1) as usize];
    let i = i as isize;
    (0..q[0].len())
        .map(|j| {
            let (a, b, c, d) = (g(i - 1)[j], g(i)[j], g(i + 1)[j], g(i + 2)[j]);
            b + 0.5 * t * (c - a + t * (2.0 * a - 5.0 * b + 4.0 * c - d + t * (3.0 * (b - c) + d - a)))
        })
        .collect()
}

/// A leg over time, and how much of its motors it uses.
fn timed(arm: &Arm, leg: &Leg, seconds: f64) -> (Vec<Sample>, f64) {
    let n = ((seconds / DT).round() as usize).max(2);
    let q: Vec<Vec<f64>> = (0..=n).map(|i| between(&leg.q, ease(i as f64 / n as f64))).collect();
    let mut out = Vec::with_capacity(n);
    let mut most: f64 = 0.0;
    let j = arm.len();
    for i in 0..n {
        let (a, b, c) = (&q[i.saturating_sub(1)], &q[i], &q[i + 1]);
        let v: Vec<f64> = (0..j).map(|k| (c[k] - a[k]) / (DT * if i == 0 { 1.0 } else { 2.0 })).collect();
        let acc: Vec<f64> = if i == 0 { vec![0.0; j] } else { (0..j).map(|k| (c[k] - 2.0 * b[k] + a[k]) / (DT * DT)).collect() };
        if leg.q.len() > 1 {
            let tau = torque(arm, b, &v, &acc, leg.load);
            for k in 0..j {
                most = most.max(v[k].abs() / arm.joints[k].speed / MOTOR).max(tau[k].abs() / arm.joints[k].torque / MOTOR);
            }
        }
        let s = i as f64 / n as f64;
        out.push(Sample { q: b.clone(), v, a: acc, half: leg.half[usize::from(s > 0.05)], force: leg.force });
    }
    (out, most)
}

pub fn torque(arm: &Arm, q: &[f64], v: &[f64], a: &[f64], load: f64) -> Vec<f64> {
    let (m, b) = arm.dynamics(q, v, load);
    (m * DVector::from_column_slice(a) + b).as_slice().to_vec()
}

/// Plans the whole skill for things that stand like this. The error says in plain words what is wrong.
pub fn plan(arm: &Arm, skill: &Skill, items: &[Item], start: &[f64]) -> Result<Plan, String> {
    if items.len() != skill.kinds.len() || items.iter().zip(&skill.kinds).any(|(i, k)| i.kind != *k) {
        return Err("other things stand on the bench than in the demonstration".into());
    }
    let floor = items.iter().map(|i| i.z).fold(f64::INFINITY, f64::min);
    let mut site = Site { arm, hand: Hand::default(), floor, blocks: items.iter().map(|i| Block { item: *i, solids: i.kind.solids() }).collect() };
    let mut at = start.to_vec();
    let mut legs: Vec<Leg> = Vec::new();
    let mut notes = Vec::new();
    for (n, c) in skill.carries.iter().enumerate() {
        let item = site.blocks[c.thing].item;
        let wanted = if item.kind.round() { c.closing + (item.y / item.x).atan() } else { item.yaw + c.closing };
        // The direction the person used first, then more and more different ones.
        let mut tried: Vec<f64> = Vec::new();
        let mut why = None;
        let mut found = None;
        'search: for ring in 0..8 {
            for side in if ring == 0 { &[1.0][..] } else { &[1.0, -1.0][..] } {
                let yaw = fitting(item.kind, item.yaw, wanted + side * ring as f64 * 0.22);
                if tried.iter().any(|t| wrap(2.0 * (t - yaw)).abs() < 0.1) {
                    continue;
                }
                tried.push(yaw);
                // Two fingers grip the same way after half a turn. The shorter way for the last joint first.
                let mut both: Vec<(f64, f64)> = [yaw, yaw + std::f64::consts::PI]
                    .into_iter()
                    .filter_map(|y| {
                        let q = arm.reach(&Arm::down(item.at() + V3::z() * (c.hold + 0.05), y), &at)?;
                        Some((q.last().unwrap().abs() + 0.3 * (q.last().unwrap() - at.last().unwrap()).abs(), y))
                    })
                    .collect();
                both.sort_by(|a, b| a.0.total_cmp(&b.0));
                if both.is_empty() {
                    why.get_or_insert(format!("the {} is out of reach", item.kind.name()));
                }
                for (_, y) in both {
                    match attempt(&site, c, n, &at, y, n + 1 == skill.carries.len()) {
                        Ok(a) => {
                            found = Some((a, y));
                            break 'search;
                        }
                        Err(f) => _ = why.get_or_insert(f.0),
                    }
                }
            }
        }
        let Some((a, yaw)) = found else {
            return Err(format!("no way found for the {}: {}", item.kind.name(), why.unwrap_or_default()));
        };
        let off = wrap(2.0 * (yaw - wanted)).abs() / 2.0;
        if off > 0.12 {
            notes.push(format!("carry {}: fingers turned by {:.0} degrees against the shown grip", n + 1, off.to_degrees()));
        }
        notes.extend(a.note);
        legs.extend(a.legs);
        at = a.end;
        site.blocks[c.thing].item = a.item;
    }
    let mut out = Plan { samples: Vec::new(), spans: Vec::new(), peaks: vec![Peak { room: f64::INFINITY, ..Peak::default() }; arm.len()], notes, way: Vec::new() };
    let mut slower: f64 = 1.0;
    for leg in &legs {
        let still = leg.q.len() == 1;
        let mut seconds = if still { leg.seconds } else { (leg.seconds / skill.speed.clamp(0.1, 4.0)).max(0.5) };
        let first = seconds;
        let mut samples;
        loop {
            let most;
            (samples, most) = timed(arm, leg, seconds);
            if still || most <= 1.0 {
                break;
            }
            seconds *= most.clamp(1.03, 1.6);
            if seconds > 60.0 {
                return Err(format!("the motors are too weak for the {}", items[skill.carries[leg.carry].thing].kind.name()));
            }
        }
        slower = slower.max(seconds / first);
        let from = out.samples.len() as f64 * DT;
        let n = samples.len();
        let mut before = 0.0;
        for (step, share, shown) in &leg.steps {
            // The time at which this share of the way is behind the hand.
            let t = (0..=n).find(|i| ease(*i as f64 / n as f64) >= *share - 1e-9).unwrap_or(n) as f64 * DT;
            out.spans.push(Span { carry: leg.carry, step: *step, from: from + before, to: from + t, shown: *shown });
            before = t;
        }
        for s in &samples {
            let tau = torque(arm, &s.q, &s.v, &s.a, leg.load);
            for (k, p) in out.peaks.iter_mut().enumerate() {
                let j = &arm.joints[k];
                p.speed = p.speed.max(s.v[k].abs() / j.speed);
                p.torque = p.torque.max(tau[k].abs() / j.torque);
                p.room = p.room.min((s.q[k] - j.limits[0]).min(j.limits[1] - s.q[k]));
            }
            out.way.push(arm.hand_at(&s.q).t);
        }
        out.samples.extend(samples);
    }
    if slower > 1.05 {
        out.notes.push(format!("up to {slower:.1} times slower than the hand, because of the motors"));
    }
    let end = legs.last().and_then(|l| l.q.last()).cloned().unwrap_or(at);
    let zero = vec![0.0; arm.len()];
    let half = out.samples.last().map_or(0.046, |s| s.half);
    for _ in 0..40 {
        out.way.push(arm.hand_at(&end).t);
        out.samples.push(Sample { q: end.clone(), v: zero.clone(), a: zero.clone(), half, force: 6.0 });
    }
    Ok(out)
}

/// The recorded hand, repeated without understanding anything. Only for comparison in the tests: the
/// arm goes to the places of the demonstration, wherever the things are now.
pub fn replay(arm: &Arm, skill: &Skill, shown: &[Item], start: &[f64]) -> Result<Plan, String> {
    plan(arm, skill, shown, start)
}

/// Pose of a thing in a closed hand.
pub fn held_pose(tcp: &Pose, hold: f64) -> V3 {
    tcp.t - V3::z() * hold
}
