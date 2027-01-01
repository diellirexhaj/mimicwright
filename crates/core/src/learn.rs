//! From a track to steps: which thing was carried, when the fingers closed and opened, where it went,
//! and which of that matters when everything stands somewhere else.

use crate::hand::{POINTS, pinch};
use crate::math::{V3, median};
use crate::people::{Track, wrap, wrap4};
use crate::things::{Item, Kind};
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Step {
    Reach,
    Grab,
    Lift,
    Move,
    Place,
    Release,
    Retreat,
}

impl Step {
    pub const ALL: [Step; 7] = [Step::Reach, Step::Grab, Step::Lift, Step::Move, Step::Place, Step::Release, Step::Retreat];
    pub fn name(self) -> &'static str {
        ["Reach", "Grab", "Lift", "Move", "Place", "Release", "Retreat"][self as usize]
    }
}

/// What the end of a movement belongs to.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Goal {
    /// On or in another thing, wherever that stands.
    At(usize),
    /// Always at the same place of the bench.
    Spot,
}

/// One thing that was taken from one place to another.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Carry {
    pub thing: usize,
    /// Height of the fingers over the lowest side of the thing.
    pub hold: f64,
    /// Direction of closing: against the thing if that matters, otherwise against the line from the arm.
    pub closing: f64,
    pub force: f64,
    pub goal: Goal,
    /// Place from the middle of the goal, or on the bench.
    pub offset: [f64; 2],
    /// Height above the surface where the fingers open.
    pub drop: f64,
    /// How much the thing is turned on the way.
    pub turned: f64,
    /// The way from start to end: along the line, beside it (both as a share of its length), and the
    /// height over the start in metres.
    pub way: Vec<[f64; 3]>,
    /// Highest point of the way over the start.
    pub lift: f64,
    /// Borders of the seven steps in the demonstration, in seconds.
    pub times: [f64; 8],
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Skill {
    pub name: String,
    pub kinds: Vec<Kind>,
    pub carries: Vec<Carry>,
    /// 1 is as fast as the person, if the motors allow it.
    pub speed: f64,
    /// Sentences about what was understood.
    #[serde(default)]
    pub notes: Vec<String>,
}

/// The hand over the whole demonstration, smooth and without gaps.
#[derive(Clone, Debug)]
pub struct Signals {
    pub at: Vec<V3>,
    pub gap: Vec<f64>,
    pub yaw: Vec<f64>,
}

fn smooth(v: &[f64], reach: usize) -> Vec<f64> {
    // First the median against single wrong pictures, then a soft average.
    let n = v.len();
    let mid: Vec<f64> = (0..n)
        .map(|i| {
            let mut w: Vec<f64> = v[i.saturating_sub(2)..(i + 3).min(n)].to_vec();
            median(&mut w)
        })
        .collect();
    (0..n)
        .map(|i| {
            let (mut sum, mut weight) = (0.0, 0.0);
            for k in i.saturating_sub(reach)..(i + reach + 1).min(n) {
                let d = (k as f64 - i as f64) / (reach as f64 * 0.5 + 0.1);
                let w = (-0.5 * d * d).exp();
                sum += mid[k] * w;
                weight += w;
            }
            sum / weight
        })
        .collect()
}

pub fn signals(track: &Track) -> Result<Signals, String> {
    let n = track.frames.len();
    let mut raw: Vec<Option<(V3, f64, f64)>> = track
        .frames
        .iter()
        .map(|f| {
            let h: [V3; POINTS] = f.hand.as_ref()?.as_slice().try_into().ok()?;
            Some(pinch(&h))
        })
        .collect();
    let seen = raw.iter().flatten().count();
    if n < 20 || seen * 2 < n {
        return Err(format!("the hand was found in only {seen} of {n} pictures"));
    }
    // Gaps are filled with a straight line.
    let known: Vec<usize> = (0..n).filter(|i| raw[*i].is_some()).collect();
    for i in 0..n {
        if raw[i].is_none() {
            let after = known.partition_point(|k| *k < i);
            let (a, b) = (known[after.saturating_sub(1)], known[after.min(known.len() - 1)]);
            let s = if b > a { ((i as f64 - a as f64) / (b - a) as f64).clamp(0.0, 1.0) } else { 0.0 };
            let (p, q) = (raw[a].unwrap(), raw[b].unwrap());
            raw[i] = Some((p.0 + (q.0 - p.0) * s, p.1 + (q.1 - p.1) * s, p.2 + wrap(q.2 - p.2) * s));
        }
    }
    let raw: Vec<_> = raw.into_iter().flatten().collect();
    let line = |f: fn(&(V3, f64, f64)) -> f64| smooth(&raw.iter().map(f).collect::<Vec<_>>(), 3);
    let (x, y, z) = (line(|r| r.0.x), line(|r| r.0.y), line(|r| r.0.z));
    let mut yaw: Vec<f64> = raw.iter().map(|r| r.2).collect();
    for i in 1..n {
        yaw[i] = yaw[i - 1] + wrap(yaw[i] - yaw[i - 1]);
    }
    Ok(Signals { at: (0..n).map(|i| V3::new(x[i], y[i], z[i])).collect(), gap: line(|r| r.1), yaw: smooth(&yaw, 4) })
}

/// The middle of what was seen of a thing in a stretch of time.
fn stood(track: &Track, k: usize, from: usize, to: usize) -> Option<Item> {
    let seen: Vec<Item> = track.frames[from..to].iter().filter_map(|f| f.items[k]).collect();
    let first = *seen.first()?;
    let mid = |f: fn(&Item) -> f64| median(&mut seen.iter().map(f).collect::<Vec<_>>());
    let yaw = median(&mut seen.iter().map(|i| wrap(i.yaw - first.yaw)).collect::<Vec<_>>()) + first.yaw;
    Some(Item { x: mid(|i| i.x), y: mid(|i| i.y), z: mid(|i| i.z), yaw, ..first })
}

/// How far fingers may be over the lowest side of a thing.
pub fn hold_range(kind: Kind) -> [f64; 2] {
    let h = crate::physics::Hand::default();
    let low = (h.tip + 0.006).max(kind.height() - h.palm + 0.006);
    [low, (kind.height() - 0.012).max(low)]
}

pub fn learn(track: &Track, name: &str) -> Result<Skill, String> {
    let s = signals(track)?;
    let n = track.frames.len();
    let time = |i: usize| i as f64 / track.fps;
    // Things that stand somewhere else later, in the order in which they left.
    struct Trip {
        k: usize,
        left: usize,
        came: usize,
        from: Item,
        to: Item,
    }
    let mut trips: Vec<Trip> = Vec::new();
    for k in 0..track.kinds.len() {
        let seen: Vec<(usize, Item)> = (0..n).filter_map(|i| Some((i, track.frames[i].items[k]?))).collect();
        let Some(first) = seen.first() else { continue };
        let mut anchor = first.1;
        let mut last = first.0;
        for &(i, item) in &seen {
            if (item.x - anchor.x).hypot(item.y - anchor.y) > 0.018 {
                // The new place has to hold for a few pictures.
                let holds = seen.iter().filter(|(j, o)| *j >= i && *j < i + 8 && (o.x - item.x).hypot(o.y - item.y) < 0.012).count();
                if holds >= 3 {
                    let from = stood(track, k, trips.iter().filter(|t| t.k == k).map(|t| t.came).max().unwrap_or(0), last + 1).unwrap_or(anchor);
                    let to = stood(track, k, i, (i + 30).min(n)).unwrap_or(item);
                    trips.push(Trip { k, left: last, came: i, from, to });
                    anchor = item;
                }
            }
            if (item.x - anchor.x).hypot(item.y - anchor.y) <= 0.018 {
                last = i;
            }
        }
    }
    trips.sort_by_key(|t| t.left);
    // Whatever happens to one thing before the next one is touched is one way: the places in between
    // are pauses, or something that was seen wrongly in passing.
    let mut kept: Vec<Trip> = Vec::new();
    for t in trips {
        match kept.last_mut() {
            Some(o) if o.k == t.k => (o.to, o.came) = (t.to, t.came),
            _ => kept.push(t),
        }
    }
    kept.retain(|t| (t.to.x - t.from.x).hypot(t.to.y - t.from.y) > 0.018);
    let trips = kept;
    if trips.is_empty() {
        return Err("nothing on the bench was moved to another place".into());
    }
    let mut carries = Vec::new();
    let mut notes = Vec::new();
    let mut before = 0;
    let borders: Vec<usize> = trips.iter().map(|t| t.left).collect();
    for (count, trip) in trips.iter().enumerate() {
        let kind = track.kinds[trip.k];
        let after = borders.get(count + 1).copied().unwrap_or(n - 1).max(trip.came);
        let near = |i: usize, p: &Item| (s.at[i].x - p.x).hypot(s.at[i].y - p.y);
        // While the thing travels, the fingers are as far apart as it is wide.
        let middle = |a: usize, b: usize, share: f64| a + ((b - a) as f64 * share) as usize;
        // The time in which the hand is at neither place, but on its way between them.
        let way = V3::new(trip.to.x - trip.from.x, trip.to.y - trip.from.y, 0.0);
        let along = |i: usize| (s.at[i] - trip.from.at()).dot(&way) / way.norm_squared();
        let half = (trip.left..trip.came).filter(|&i| i > before && along(i) > 0.35 && along(i) < 0.65).min_by(|a, b| (along(*a) - 0.5).abs().total_cmp(&(along(*b) - 0.5).abs())).unwrap_or(middle(trip.left, trip.came, 0.5));
        let mut around: Vec<f64> = s.gap[half.saturating_sub(3)..(half + 4).min(n)].to_vec();
        let held = median(&mut around);
        // Backwards from there: until the fingers are open.
        let mut wide_before = held;
        for i in (before..half).rev() {
            if near(i, &trip.from) < 0.09 {
                wide_before = wide_before.max(s.gap[i]);
            }
        }
        let edge = |wide: f64, share: f64| held + (wide - held).max(0.006) * share;
        let shut = (before..half).rev().find(|&i| s.gap[i] > edge(wide_before, 0.22)).map_or(before + 1, |i| i + 1);
        let closing = (before..shut).rev().find(|&i| s.gap[i] > edge(wide_before, 0.80) || s.gap[i] > s.gap[i + 1] + 0.05).unwrap_or(before).max(before + 1);
        let mut wide_after = held;
        for i in half..after {
            if near(i, &trip.to) < 0.09 {
                wide_after = wide_after.max(s.gap[i]);
            }
        }
        let opening = (half..after).find(|&i| s.gap[i] > edge(wide_after, 0.18)).unwrap_or(trip.came);
        let open = (opening..after).find(|&i| s.gap[i] > edge(wide_after, 0.80)).unwrap_or((opening + 6).min(after)).max(opening + 1);
        // The camera is worst at distances. At both ends the hand has to be where the thing is.
        let miss_a = trip.from.at() - V3::new(s.at[shut].x, s.at[shut].y, 0.0);
        let miss_b = trip.to.at() - V3::new(s.at[opening].x, s.at[opening].y, 0.0);
        let fixed = |i: usize| {
            let t = ((i as f64 - shut as f64) / (opening as f64 - shut as f64).max(1.0)).clamp(0.0, 1.0);
            let m = miss_a + (miss_b - miss_a) * t;
            s.at[i] + V3::new(m.x, m.y, 0.0)
        };
        let (a, b) = (fixed(shut), fixed(opening));
        let line = V3::new(b.x - a.x, b.y - a.y, 0.0);
        let long = line.norm().max(0.02);
        let (ahead, aside) = (line / long, V3::new(-line.y, line.x, 0.0) / long);
        let share = |i: usize| (fixed(i) - a).dot(&ahead) / long;
        let top = (shut..=opening).map(|i| s.at[i].z).fold(f64::MIN, f64::max) - s.at[shut].z;
        let lifted = (shut..opening).find(|&i| share(i) > 0.12 && s.at[i].z - s.at[shut].z > 0.35 * top || share(i) > 0.3).unwrap_or(middle(shut, opening, 0.25)).max(shut + 1);
        let down = (lifted..opening).rev().find(|&i| share(i) < 0.88).unwrap_or(middle(shut, opening, 0.75)).clamp(lifted + 1, opening.max(lifted + 2) - 1);
        let end = if count + 1 < trips.len() {
            // The hand goes up and on to the next thing. The step ends when it is highest.
            (open..after).max_by(|a, b| (s.at[*a].z * 1000.0 - *a as f64 * 0.2).total_cmp(&(s.at[*b].z * 1000.0 - *b as f64 * 0.2))).unwrap_or(open + 1).min(open + (0.8 * track.fps) as usize)
        } else {
            n - 1
        }
        .max(open + 1);
        const PARTS: usize = 24;
        let way = (0..=PARTS)
            .map(|k| {
                let f = shut as f64 + (opening - shut) as f64 * k as f64 / PARTS as f64;
                let i = (f as usize).min(n - 2);
                let p = fixed(i) + (fixed(i + 1) - fixed(i)) * f.fract();
                let d = p - a;
                [d.dot(&ahead) / long, d.dot(&aside) / long, d.z]
            })
            .collect::<Vec<_>>();
        // Height of the grip: the best guess of both ends, because the bench is level.
        let under = support(track, trip.k, &trip.to, trip.came);
        let floor = under.map_or(0.0, |(k, i)| i.z + track.kinds[k].top());
        let [low, high] = hold_range(kind);
        let measured = s.at[shut].z - trip.from.z;
        let hold = measured.clamp(low, high);
        let (goal, offset) = match under {
            Some((k, i)) => {
                let (c, sn) = (i.yaw.cos(), i.yaw.sin());
                let (dx, dy) = (trip.to.x - i.x, trip.to.y - i.y);
                let turn = if track.kinds[k].round() { [dx, dy] } else { [c * dx + sn * dy, c * dy - sn * dx] };
                // Nobody means the last centimetre.
                (Goal::At(k), if dx.hypot(dy) < 0.014 { [0.0; 2] } else { turn })
            }
            None => (Goal::Spot, [trip.to.x, trip.to.y]),
        };
        let bin = matches!(goal, Goal::At(k) if track.kinds[k] == Kind::Bin);
        let drop = if bin { (s.at[opening].z - measured - floor).clamp(0.02, 0.09) } else { 0.0 };
        let yaw = s.yaw[shut];
        let closing_dir = if kind.round() { wrap(yaw - (trip.from.y / trip.from.x).atan()) } else { wrap(yaw - trip.from.yaw) };
        let turned = if kind == Kind::Cube { wrap4(trip.to.yaw - trip.from.yaw) } else { wrap(trip.to.yaw - trip.from.yaw) };
        notes.push(match goal {
            Goal::At(k) => format!("the {} goes {} the {}, wherever that stands", kind.name(), if bin { "into" } else { "onto" }, track.kinds[k].name()),
            Goal::Spot => format!("the {} goes to a fixed place on the bench, nothing was under it", kind.name()),
        });
        carries.push(Carry {
            thing: trip.k,
            hold,
            closing: closing_dir,
            force: if kind == Kind::Can { 6.0 } else { 9.0 },
            goal,
            offset,
            drop,
            turned,
            way,
            lift: top.max(0.03),
            times: [before, closing, shut, lifted, down, opening, open, end].map(time),
        });
        before = end;
    }
    Ok(Skill { name: name.into(), kinds: track.kinds.clone(), carries, speed: 1.0, notes })
}

/// The thing that carries another one at the end of its way.
fn support(track: &Track, thing: usize, to: &Item, at: usize) -> Option<(usize, Item)> {
    (0..track.kinds.len())
        .filter(|k| *k != thing)
        .filter_map(|k| {
            let holds = track.kinds[k].holds()?;
            let i = stood(track, k, at.saturating_sub(40), (at + 30).min(track.frames.len())).or_else(|| stood(track, k, 0, at))?;
            let d = (i.x - to.x).hypot(i.y - to.y);
            (d < holds + 0.02).then_some((d, k, i))
        })
        .min_by(|a, b| a.0.total_cmp(&b.0))
        .map(|(_, k, i)| (k, i))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::math::Rng;
    use crate::people::{Eyes, Person, Task, example};

    #[test]
    fn it_understands_what_was_carried_where() {
        let mut wrong = Vec::new();
        for task in Task::ALL {
            for seed in 0..20 {
                let who = Person::new(&mut Rng::new(seed + 500));
                let (_, track) = example(task, seed, &who, &Eyes::WEBCAM);
                match learn(&track, "x") {
                    Ok(s) => {
                        let got: Vec<_> = s.carries.iter().map(|c| (c.thing, c.goal)).collect();
                        let want: Vec<_> = task.wishes().iter().map(|w| (w.thing, Goal::At(w.onto))).collect();
                        if got != want {
                            wrong.push(format!("{task:?} {seed}: {got:?}"));
                        }
                        for c in &s.carries {
                            assert!(c.times.windows(2).all(|w| w[1] > w[0]), "{task:?} {seed}: {:?}", c.times);
                        }
                    }
                    Err(e) => wrong.push(format!("{task:?} {seed}: {e}")),
                }
            }
        }
        assert!(wrong.is_empty(), "{wrong:#?}");
    }
}
