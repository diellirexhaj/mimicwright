//! From the pictures of one demonstration to a track that can be learned from.

use crate::hands::{Seen, place};
use mimicwright_core::eye::{Lens, News, Picture, Tracker, WIDE};
use mimicwright_core::hand::pinch;
use mimicwright_core::math::{V3, median};
use mimicwright_core::people::{FPS, Frame, Track};
use mimicwright_core::things::{Item, Kind};

/// One picture of a demonstration.
pub struct Shot {
    /// Seconds since the beginning.
    pub t: f64,
    pub hand: Option<Seen>,
    /// The small picture, for some of them. Things that stand still need no more.
    pub picture: Option<Picture>,
}

/// What is there before anybody moves.
pub struct Setup {
    /// Belongs to the small pictures as well as `empty` does.
    pub lens: Lens,
    pub empty: Picture,
    /// The things without a hand.
    pub before: Picture,
    pub kinds: Vec<Kind>,
}

/// Looks for the things in one picture without a hand.
pub fn things(s: &Setup) -> Vec<Option<Item>> {
    Tracker::new(&s.lens, &s.empty, &s.kinds).look(&s.before, None)
}

/// How large the hand is, 1 for an average one. One camera cannot tell a small hand from one that is
/// far away. But whoever carries a thing was at its place twice, and where that is is known.
fn size(shots: &[Shot], lens: &Lens, places: &[V3]) -> Option<f64> {
    let hands: Vec<V3> = shots.iter().filter_map(|s| Some(pinch(&place(s.hand.as_ref()?, lens, 1.0)?).0)).collect();
    let eye = lens.eye();
    let mut ratios = Vec::new();
    for q in places {
        // Where the fingers are in the picture does not depend on the size. When they are at the thing
        // there, they are at the thing in the room, too, because they close around it.
        let at = lens.project(*q)?;
        let mut near: Vec<(f64, f64)> = hands.iter().filter_map(|p| Some(((lens.project(*p)? - at).norm() / lens.f, (q - eye).norm() / (p - eye).norm()))).collect();
        near.sort_by(|a, b| a.0.total_cmp(&b.0));
        ratios.extend(near.iter().take(8).filter(|n| n.0 < 0.03).map(|n| n.1));
    }
    (!ratios.is_empty()).then(|| median(&mut ratios).clamp(0.7, 1.8))
}

/// Takes out hands that are none. The model is quite sure about some cups, too. But a real hand hangs on an
/// arm that comes in over the edge of the picture, at least in one picture of every uninterrupted stretch.
fn clean(shots: &mut [Shot], setup: &Setup) {
    let empty = setup.empty.smaller(WIDE);
    let k = empty.w as f64 / setup.empty.w as f64;
    let mut a = 0;
    while a < shots.len() {
        let mut b = a + 1;
        while b < shots.len()
            && match (&shots[b - 1].hand, &shots[b].hand) {
                (Some(p), Some(q)) => (q.points[9][0] - p.points[9][0]).hypot(q.points[9][1] - p.points[9][1]) < setup.empty.w as f64 * 0.11,
                (p, q) => p.is_none() && q.is_none(),
            }
        {
            b += 1;
        }
        let arm = shots[a..b].iter().any(|s| {
            let (Some(h), Some(p)) = (&s.hand, &s.picture) else { return false };
            News::new(&empty, &p.smaller(WIDE), 0.55, 0.01).hangs(&h.points.map(|q| [q[0] * k, q[1] * k]))
        });
        if !arm {
            shots[a..b].iter_mut().for_each(|s| s.hand = None);
        }
        a = b;
    }
}

/// Things do not tremble. What is seen a little beside its place is still there, and a place that is
/// seen only once is none.
fn calm(seen: &mut [(f64, Vec<Option<Item>>)], things: usize) {
    for k in 0..things {
        let at: Vec<usize> = (0..seen.len()).filter(|i| seen[*i].1[k].is_some()).collect();
        let Some(mut stands) = at.first().and_then(|i| seen[*i].1[k]) else { continue };
        for (n, &i) in at.iter().enumerate() {
            let Some(now) = seen[i].1[k] else { continue };
            let far = |a: &Item, b: &Item| (a.x - b.x).hypot(a.y - b.y).max((a.z - b.z).abs());
            if far(&now, &stands) < 0.030 {
                seen[i].1[k] = Some(stands);
            } else if at.get(n + 1).is_none_or(|j| seen[*j].1[k].is_some_and(|next| far(&next, &now) < 0.012)) {
                stands = now;
            } else {
                seen[i].1[k] = None;
            }
        }
    }
}

/// `size` of the hand comes back too.
pub fn understand(setup: &Setup, shots: &mut [Shot]) -> Result<(Track, f64), String> {
    let end = shots.last().ok_or("no pictures were taken")?.t;
    let first = things(setup);
    if let Some(k) = first.iter().position(Option::is_none) {
        return Err(format!("the {} was not found before the hand came in", setup.kinds[k].name()));
    }
    clean(shots, setup);
    let shots = &*shots;
    let follow = |size: f64| -> Vec<(f64, Vec<Option<Item>>)> {
        let mut tracker = Tracker::new(&setup.lens, &setup.empty, &setup.kinds);
        let mut seen = vec![(0.0, tracker.look(&setup.before, None))];
        for s in shots {
            if let Some(p) = &s.picture {
                let hand = s.hand.as_ref().and_then(|h| place(h, &setup.lens, size)).map(|h| h.to_vec());
                seen.push((s.t, tracker.frame(p, hand).items));
            }
        }
        calm(&mut seen, setup.kinds.len());
        seen
    };
    // The first time shows what was moved, which gives the size of the hand. With that the second time
    // knows where the fingers opened.
    let mut seen = follow(1.0);
    let mut places = Vec::new();
    for (k, a) in first.iter().enumerate() {
        let Some(a) = a else { continue };
        let grip = |i: &Item| i.at() + V3::z() * i.kind.height() * 0.6;
        match seen.last().and_then(|s| s.1[k]) {
            Some(b) if (a.x - b.x).hypot(a.y - b.y) > 0.018 => places.extend([grip(a), grip(&b)]),
            Some(_) => {}
            None => places.push(grip(a)),
        }
    }
    let size = size(shots, &setup.lens, &places).unwrap_or(1.0);
    if (size - 1.0).abs() > 0.02 {
        seen = follow(size);
    }
    // A camera is never quite regular. The track has a picture at every thirtieth of a second.
    let n = (end * FPS) as usize + 1;
    let hands: Vec<(f64, Vec<V3>)> = shots.iter().filter_map(|s| Some((s.t, place(s.hand.as_ref()?, &setup.lens, size)?.to_vec()))).collect();
    let mut frames = Vec::with_capacity(n);
    for f in 0..n {
        let t = f as f64 / FPS;
        let after = hands.partition_point(|h| h.0 < t);
        let hand = match (after.checked_sub(1).map(|i| &hands[i]), hands.get(after)) {
            (_, Some(b)) if b.0 - t < 1e-6 => Some(b.1.clone()),
            (Some(a), Some(b)) if b.0 - a.0 < 0.2 => {
                let s = (t - a.0) / (b.0 - a.0);
                Some(a.1.iter().zip(&b.1).map(|(p, q)| p + (q - p) * s).collect())
            }
            _ => None,
        };
        frames.push(Frame { hand, items: vec![None; setup.kinds.len()] });
    }
    for (t, items) in seen {
        frames[((t * FPS).round() as usize).min(n - 1)].items = items;
    }
    // Before the hand comes and after it has gone, nobody needs to see it.
    let from = frames.iter().position(|f| f.hand.is_some()).ok_or("no hand was seen")?;
    let to = frames.iter().rposition(|f| f.hand.is_some()).unwrap_or(from);
    let start = frames[..=from].iter().rev().find_map(|f| f.items.iter().all(Option::is_some).then(|| f.items.clone())).unwrap_or(first);
    let last = frames[to..].iter().rev().find_map(|f| f.items.iter().any(Option::is_some).then(|| f.items.clone()));
    let mut frames: Vec<Frame> = frames.drain(from..=to).collect();
    frames[0].items = start;
    if let Some(last) = last {
        // Long enough to be believed.
        for _ in 0..10 {
            let hand = frames[frames.len() - 1].hand.clone();
            frames.push(Frame { hand, items: last.clone() });
        }
    }
    Ok((Track { fps: FPS, kinds: setup.kinds.clone(), frames }, size))
}

/// Seconds that were cut off at the beginning, for showing the pictures beside the track.
pub fn lead(shots: &[Shot]) -> f64 {
    shots.iter().find(|s| s.hand.is_some()).map_or(0.0, |s| s.t)
}
