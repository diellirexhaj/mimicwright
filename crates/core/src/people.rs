//! Simulated people who show a task, and a simulated webcam that sees them badly.
//!
//! No real person was filmed for this. The hand follows smooth, slightly crooked ways, every person
//! has their own speed and habits, and the truth is known at every moment.

use crate::hand::{POINTS, hand};
use crate::math::{Rng, V3};
use crate::things::{Item, Kind};
use serde::{Deserialize, Serialize};

pub const FPS: f64 = 30.0;

/// What is known about one picture of the webcam.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Frame {
    /// The hand in metres on the bench, if it was found.
    pub hand: Option<Vec<V3>>,
    /// Things that stand still and can be seen, in the order of `Track::kinds`.
    pub items: Vec<Option<Item>>,
}

/// A whole demonstration as a tracker delivers it.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Track {
    pub fps: f64,
    pub kinds: Vec<Kind>,
    pub frames: Vec<Frame>,
}

/// A demonstration as it really was: the hand and all things at every moment.
#[derive(Clone, Debug)]
pub struct Truth {
    pub hands: Vec<[V3; POINTS]>,
    pub items: Vec<Vec<Item>>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Task {
    CupOnPlate,
    CanInBin,
    Tower,
    AroundShaker,
    ClearDesk,
}

/// Put this thing onto or into that one.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Wish {
    pub thing: usize,
    pub onto: usize,
}

impl Task {
    pub const ALL: [Task; 5] = [Task::CupOnPlate, Task::CanInBin, Task::Tower, Task::AroundShaker, Task::ClearDesk];

    pub fn name(self) -> &'static str {
        match self {
            Task::CupOnPlate => "Cup on plate",
            Task::CanInBin => "Can into bin",
            Task::Tower => "Cube on cube",
            Task::AroundShaker => "Cup over the shaker",
            Task::ClearDesk => "Clear the desk",
        }
    }
    pub fn kinds(self) -> &'static [Kind] {
        match self {
            Task::CupOnPlate => &[Kind::Cup, Kind::Plate],
            Task::CanInBin => &[Kind::Can, Kind::Bin],
            Task::Tower => &[Kind::Cube, Kind::Cube],
            Task::AroundShaker => &[Kind::Cup, Kind::Plate, Kind::Shaker],
            Task::ClearDesk => &[Kind::Can, Kind::Bin, Kind::Cube, Kind::Tray],
        }
    }
    /// What the person has in mind. The learner never sees this.
    pub fn wishes(self) -> &'static [Wish] {
        match self {
            Task::ClearDesk => &[Wish { thing: 0, onto: 1 }, Wish { thing: 2, onto: 3 }],
            _ => &[Wish { thing: 0, onto: 1 }],
        }
    }

    /// The things somewhere on the bench where the arm can reach them, with room between them.
    pub fn scatter(self, rng: &mut Rng) -> Vec<Item> {
        'again: loop {
            let mut out = scatter(self.kinds(), rng);
            if self == Task::AroundShaker {
                // The shaker stands in the way.
                let (a, b) = (out[0], out[1]);
                let t = rng.range(0.35, 0.5);
                let (x, y) = (a.x + (b.x - a.x) * t, a.y + (b.y - a.y) * t);
                let free = |o: &Item, gap: f64| (o.x - x).hypot(o.y - y) > o.kind.radius() + Kind::Shaker.radius() + gap;
                if !free(&a, 0.045) || !free(&b, 0.012) {
                    continue 'again;
                }
                (out[2].x, out[2].y) = (x, y);
            }
            return out;
        }
    }
}

/// Any things somewhere on the bench, with room between them.
pub fn scatter(kinds: &[Kind], rng: &mut Rng) -> Vec<Item> {
    'again: loop {
        let mut out: Vec<Item> = Vec::new();
        for &kind in kinds {
            let r = rng.range(0.30, 0.52);
            let a = rng.range(-0.95, 0.95);
            let (x, y) = (r * a.cos(), r * a.sin());
            // Trays and bins stand about square to the edge of the bench.
            let yaw = if matches!(kind, Kind::Bin | Kind::Tray) { rng.range(-0.35, 0.35) } else { rng.range(-3.1, 3.1) };
            // Fingers need room beside a thing, and big things stay away from the foot of the arm.
            if r < 0.26 + kind.radius() * 0.6 {
                continue 'again;
            }
            for o in &out {
                if (o.x - x).hypot(o.y - y) < o.kind.radius() + kind.radius() + 0.045 {
                    continue 'again;
                }
            }
            out.push(Item::new(kind, x, y, yaw));
        }
        return out;
    }
}

/// How somebody moves.
#[derive(Clone, Debug)]
pub struct Person {
    pub speed: f64,
    pub arc: f64,
    pub bulge: f64,
    pub wobble: f64,
    pub yaw: f64,
    pub pitch: f64,
    pub grip: f64,
    pub pause: f64,
    /// How far from the middle they put things.
    pub sloppy: f64,
}

impl Person {
    pub fn new(rng: &mut Rng) -> Self {
        Self {
            speed: rng.range(0.28, 0.60),
            arc: rng.range(0.05, 0.12),
            bulge: rng.range(-0.05, 0.05),
            wobble: rng.range(0.001, 0.004),
            yaw: rng.range(-0.45, 0.35),
            pitch: rng.range(0.55, 0.90),
            grip: rng.range(0.40, 0.70),
            pause: rng.range(0.05, 0.35),
            sloppy: rng.range(0.0, 0.008),
        }
    }
    /// The calm person of the example.
    pub fn calm() -> Self {
        Self { speed: 0.34, arc: 0.09, bulge: 0.02, wobble: 0.0012, yaw: -0.1, pitch: 0.72, grip: 0.55, pause: 0.18, sloppy: 0.003 }
    }
}

fn ease(s: f64) -> f64 {
    let s = s.clamp(0.0, 1.0);
    s * s * s * (10.0 - 15.0 * s + 6.0 * s * s)
}

/// The nearest direction in which fingers fit around a thing.
pub fn fitting(kind: Kind, thing_yaw: f64, wanted: f64) -> f64 {
    let mut best = (f64::INFINITY, wanted);
    for (mid, free) in kind.grips() {
        for turn in [0.0, std::f64::consts::PI] {
            let off = wrap(wanted - thing_yaw - mid - turn);
            let fixed = off.clamp(-free, *free);
            if (off - fixed).abs() < best.0 {
                best = ((off - fixed).abs(), thing_yaw + mid + turn + fixed);
            }
        }
    }
    wanted + wrap(best.1 - wanted)
}

pub fn wrap(a: f64) -> f64 {
    use std::f64::consts::{PI, TAU};
    (a + PI).rem_euclid(TAU) - PI
}

/// Lets a person do the task.
pub fn show(task: Task, start: &[Item], who: &Person, rng: &mut Rng) -> Truth {
    let mut out = Truth { hands: Vec::new(), items: Vec::new() };
    let mut items = start.to_vec();
    let home = V3::new(0.16, -0.10, 0.13);
    let (mut at, mut yaw, mut gap) = (home, who.yaw, 0.075);
    let phase = rng.vector(3.0);
    let mut t = 0.0;
    let mut frame = |at: V3, yaw: f64, gap: f64, items: &[Item]| {
        let w = V3::new((t * 5.1 + phase.x).sin() + (t * 9.7 + phase.y).sin() * 0.4, (t * 4.3 + phase.y).sin() + (t * 11.1 + phase.z).sin() * 0.4, (t * 6.2 + phase.z).sin() * 0.7) * who.wobble;
        out.hands.push(hand(at + w, yaw, gap, who.pitch));
        out.items.push(items.to_vec());
        t += 1.0 / FPS;
    };
    for _ in 0..12 {
        frame(at, yaw, gap, &items);
    }
    for (n, wish) in task.wishes().iter().enumerate() {
        let thing = items[wish.thing];
        let kind = thing.kind;
        let hold = kind.height() * who.grip;
        let grip_yaw = fitting(kind, thing.yaw, who.yaw + (thing.y / thing.x).atan() * 0.5);
        let goal_item = items[wish.onto];
        let off = V3::new(rng.normal(), rng.normal(), 0.0) * who.sloppy.min(kind.radius() * 0.15) * 0.7;
        let base = goal_item.kind.top() + if goal_item.kind == Kind::Bin { 0.055 } else { 0.0 };
        let goal = V3::new(goal_item.x, goal_item.y, goal_item.z + base) + off;
        // Cubes and cans are turned a little so that they fit, the rest keeps its direction.
        let goal_yaw = if kind == Kind::Cube { grip_yaw + wrap4(goal_item.yaw - thing.yaw) } else { grip_yaw + rng.range(-0.15, 0.15) };
        let wide = kind.width() + 0.035;
        // Reach: up and over, then down onto the thing from above.
        let to = thing.at() + V3::z() * hold;
        let above = kind.height() - hold + 0.05;
        let from = (at, yaw, gap);
        let long = (to - at).norm() + above;
        let steps = (long / who.speed * 1.5 * FPS).ceil().max(14.0) as usize;
        for i in 1..=steps {
            let s = ease(i as f64 / steps as f64);
            let mut p = from.0 + (to - from.0) * ease(s * 1.25);
            p.z = from.0.z + (to.z - from.0.z) * s + above * (std::f64::consts::PI * s.powf(0.8)).sin().max(0.0) * 0.9;
            at = p;
            yaw = from.1 + wrap(grip_yaw - from.1) * ease(s * 1.3);
            gap = from.2 + (wide - from.2) * ease(s * 2.0);
            frame(at, yaw, gap, &items);
        }
        at = to;
        yaw = grip_yaw;
        let close = (0.32 / (who.speed / 0.4) * FPS) as usize + 3;
        for i in 1..=close {
            gap = wide + (kind.width() - wide) * ease(i as f64 / close as f64);
            frame(at, yaw, gap, &items);
        }
        for _ in 0..(who.pause * FPS) as usize {
            frame(at, yaw, gap, &items);
        }
        // Carry: over everything that is in the way.
        let end = goal + V3::z() * hold;
        let start = at;
        let mut arc = who.arc;
        let line = V3::new(end.x - start.x, end.y - start.y, 0.0);
        for (k, o) in items.iter().enumerate() {
            if k == wish.thing {
                continue;
            }
            let rel = V3::new(o.x - start.x, o.y - start.y, 0.0);
            let s = (rel.dot(&line) / line.norm_squared()).clamp(0.0, 1.0);
            if (rel - line * s).norm() < o.kind.radius() + kind.radius() + 0.02 {
                arc = arc.max(o.z + o.kind.height() + 0.035);
            }
        }
        let aside = V3::new(-line.y, line.x, 0.0) / line.norm().max(1e-6) * who.bulge;
        let long = line.norm() + 1.6 * arc;
        let steps = (long / who.speed * 1.5 * FPS).ceil().max(20.0) as usize;
        for i in 1..=steps {
            let s = ease(i as f64 / steps as f64);
            // Up first, across, then down.
            let across = ease(((s - 0.16) / 0.68).clamp(0.0, 1.0));
            let up = ease((s / 0.30).min(1.0)) * ease(((1.0 - s) / 0.30).min(1.0));
            at = start + line * across + aside * (std::f64::consts::PI * across).sin();
            at.z = start.z + (end.z - start.z) * across + arc * up;
            yaw = grip_yaw + (goal_yaw - grip_yaw) * across;
            let turned = yaw - grip_yaw;
            items[wish.thing] = Item { kind, x: at.x, y: at.y, z: at.z - hold, yaw: thing.yaw + turned };
            frame(at, yaw, gap, &items);
        }
        for _ in 0..(who.pause * 0.6 * FPS) as usize + 2 {
            frame(at, yaw, gap, &items);
        }
        for i in 1..=close {
            let s = ease(i as f64 / close as f64);
            gap = kind.width() + 0.03 * s;
            // In a bin the can drops the last bit.
            if goal_item.kind == Kind::Bin {
                items[wish.thing].z = goal_item.kind.top() + 0.055 * (1.0 - (i as f64 / close as f64 * 1.8).min(1.0).powi(2));
            }
            frame(at, yaw, gap, &items);
        }
        // Away: straight up, then home or on to the next thing.
        let last = n + 1 == task.wishes().len();
        let from = (at, yaw, gap);
        let top = at + V3::z() * (kind.height() - hold + 0.06);
        let steps = ((top - at).norm() / who.speed * 1.6 * FPS).ceil().max(8.0) as usize;
        for i in 1..=steps {
            at = from.0 + (top - from.0) * ease(i as f64 / steps as f64);
            frame(at, yaw, gap, &items);
        }
        if last {
            let from = (at, yaw, gap);
            let steps = ((home - at).norm() / who.speed * 1.5 * FPS).ceil().max(12.0) as usize;
            for i in 1..=steps {
                let s = ease(i as f64 / steps as f64);
                at = from.0 + (home - from.0) * s;
                yaw = from.1 + wrap(who.yaw - from.1) * s;
                frame(at, yaw, gap, &items);
            }
            for _ in 0..10 {
                frame(at, yaw, gap, &items);
            }
        }
    }
    out
}

/// The same for cubes, which look alike after a quarter turn.
pub fn wrap4(a: f64) -> f64 {
    use std::f64::consts::FRAC_PI_2;
    (a + FRAC_PI_2 / 2.0).rem_euclid(FRAC_PI_2) - FRAC_PI_2 / 2.0
}

/// How bad the eyes are.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Eyes {
    /// Slow error of the distance to the camera and fast error of every point, in metres.
    pub drift: f64,
    pub shake: f64,
    /// Error of the place of a thing on the bench, and of its direction.
    pub place: f64,
    pub turn: f64,
    /// Share of pictures without a hand.
    pub lost: f64,
}

impl Eyes {
    pub const WEBCAM: Self = Self { drift: 0.012, shake: 0.003, place: 0.002, turn: 0.035, lost: 0.03 };
    pub const PERFECT: Self = Self { drift: 0.0, shake: 0.0, place: 0.0, turn: 0.0, lost: 0.0 };

    /// What a camera at `eye` would tell about the truth.
    pub fn watch(&self, truth: &Truth, eye: V3, rng: &mut Rng) -> Track {
        let kinds: Vec<Kind> = truth.items[0].iter().map(|i| i.kind).collect();
        let n = truth.hands.len();
        let mut slow = rng.normal();
        let bias = rng.normal() * 0.7;
        let stand: Vec<[f64; 3]> = kinds.iter().map(|_| [rng.normal() * self.place, rng.normal() * self.place, rng.normal() * self.turn]).collect();
        let mut frames = Vec::with_capacity(n);
        for f in 0..n {
            // The error of the distance changes slowly, about once a second.
            slow = slow * 0.97 + rng.normal() * (1.0f64 - 0.97 * 0.97).sqrt();
            let h = &truth.hands[f];
            let ray = (h[9] - eye).normalize() * (bias + 0.7 * slow) * self.drift;
            let hand = (rng.unit() >= self.lost).then(|| h.iter().map(|p| p + ray + rng.vector(self.shake)).collect());
            let items = (0..kinds.len())
                .map(|k| {
                    let now = truth.items[f][k];
                    let moves = |a: usize| (truth.items[a][k].at() - now.at()).norm() > 5e-4;
                    // What moves, or is under the hand, is not measured.
                    let hidden = moves(f.saturating_sub(1)) || moves((f + 1).min(n - 1)) || (h[9] - now.at() - V3::z() * now.kind.height()).norm() < 0.10;
                    let e = stand[k];
                    (!hidden || f == 0).then(|| Item { x: now.x + e[0] + rng.normal() * self.place * 0.3, y: now.y + e[1] + rng.normal() * self.place * 0.3, yaw: now.yaw + e[2], ..now })
                })
                .collect();
            frames.push(Frame { hand, items });
        }
        Track { fps: FPS, kinds, frames }
    }

    /// The things on the bench, seen once before the arm starts.
    pub fn look(&self, items: &[Item], rng: &mut Rng) -> Vec<Item> {
        items.iter().map(|i| Item { x: i.x + rng.normal() * self.place, y: i.y + rng.normal() * self.place, yaw: i.yaw + rng.normal() * self.turn, ..*i }).collect()
    }
}

/// Where the simulated webcam stands.
pub fn webcam() -> V3 {
    V3::new(0.02, -0.52, 0.62)
}

/// A complete example: the truth and what the camera saw of it.
pub fn example(task: Task, seed: u64, who: &Person, eyes: &Eyes) -> (Truth, Track) {
    let mut rng = Rng::new(seed);
    let start = task.scatter(&mut rng);
    let truth = show(task, &start, who, &mut rng);
    let track = eyes.watch(&truth, webcam(), &mut rng);
    (truth, track)
}
