//! Finds the things on the bench in the pictures of one ordinary webcam.
//!
//! The camera learns where it stands from four points on the bench. One picture of the empty bench shows
//! what does not belong there later. The outline of every known thing is then moved about on the bench
//! until it covers what is new in the picture.

use crate::math::{M3, V2, V3, exp};
use crate::people::{Frame, wrap};
use crate::things::{Item, Kind};
use nalgebra::{DMatrix, DVector, Matrix3};

/// A picture with three bytes for every pixel, from top to bottom.
#[derive(Clone, Debug, PartialEq)]
pub struct Picture {
    pub w: usize,
    pub h: usize,
    pub rgb: Vec<u8>,
}

impl Picture {
    /// Averages blocks until the picture is at most this wide.
    pub fn smaller(&self, wide: usize) -> Self {
        let k = self.w.div_ceil(wide).max(1);
        let (w, h) = (self.w / k, self.h / k);
        let mut rgb = Vec::with_capacity(w * h * 3);
        for y in 0..h {
            for x in 0..w {
                for c in 0..3 {
                    let s: u32 = (0..k * k).map(|i| u32::from(self.rgb[((y * k + i / k) * self.w + x * k + i % k) * 3 + c])).sum();
                    rgb.push((s / (k * k) as u32) as u8);
                }
            }
        }
        Self { w, h, rgb }
    }
}

/// A camera without distortion, looking at the bench.
#[derive(Clone, Debug, PartialEq)]
pub struct Lens {
    pub f: f64,
    pub center: V2,
    /// From the bench into the camera: x to the right, y down, z ahead.
    pub r: M3,
    pub t: V3,
}

impl Lens {
    /// Standing at `eye` and looking at a point, with this upright opening angle in degrees.
    pub fn looking(eye: V3, at: V3, fov: f64, w: usize, h: usize) -> Self {
        let z = (at - eye).normalize();
        let x = z.cross(&V3::z()).normalize();
        let y = z.cross(&x);
        let r = M3::from_rows(&[x.transpose(), y.transpose(), z.transpose()]);
        Self { f: h as f64 / 2.0 / (fov.to_radians() / 2.0).tan(), center: V2::new(w as f64, h as f64) / 2.0, r, t: -(r * eye) }
    }

    /// Learns everything from four points of the bench (in metres) and where they are in the picture.
    pub fn from_corners(bench: &[V2; 4], seen: &[V2; 4], w: usize, h: usize) -> Result<Self, String> {
        let center = V2::new(w as f64, h as f64) / 2.0;
        let unit = w as f64;
        let mut a = DMatrix::<f64>::zeros(9, 9);
        for (i, (b, s)) in bench.iter().zip(seen).enumerate() {
            let s = (s - center) / unit;
            for (row, k) in [(2 * i, 0), (2 * i + 1, 1)] {
                a[(row, 3 * k)] = b.x;
                a[(row, 3 * k + 1)] = b.y;
                a[(row, 3 * k + 2)] = 1.0;
                a[(row, 6)] = -s[k] * b.x;
                a[(row, 7)] = -s[k] * b.y;
                a[(row, 8)] = -s[k];
            }
        }
        let svd = a.svd(false, true);
        let v = svd.v_t.ok_or("no solution")?;
        let least = svd.singular_values.imin();
        let m = Matrix3::from_fn(|r, c| v[(least, r * 3 + c)]);
        let (p, q) = (m.column(0), m.column(1));
        // Both directions of the bench are square to each other and equally long. Each gives the focal length.
        let rows = [(p[0] * q[0] + p[1] * q[1], p[2] * q[2]), (p[0] * p[0] + p[1] * p[1] - q[0] * q[0] - q[1] * q[1], p[2] * p[2] - q[2] * q[2])];
        let (top, low) = rows.iter().fold((0.0, 0.0), |s, (a, b)| (s.0 - a * b, s.1 + b * b));
        let g = top / low.max(1e-15);
        if !(g.is_finite() && g > 0.02) {
            return Err("the four points do not fit a flat bench seen from the side; is their order right?".into());
        }
        let f = g.sqrt();
        let k = |c: nalgebra::Vector3<f64>| V3::new(c[0] / f, c[1] / f, c[2]);
        let (x, y, t) = (k(m.column(0).into()), k(m.column(1).into()), k(m.column(2).into()));
        let mut size = 2.0 / (x.norm() + y.norm());
        if t.z * size < 0.0 {
            size = -size;
        }
        let (x, y, t) = (x * size, y * size, t * size);
        // The nearest pair that is really square.
        let (s, d) = ((x + y).normalize(), (x - y).normalize());
        let (x, y) = ((s + d) / 2f64.sqrt(), (s - d) / 2f64.sqrt());
        let r = M3::from_columns(&[x, y, x.cross(&y)]);
        let eye = -(r.transpose() * t);
        if eye.z < 0.02 {
            return Err("the four points were given the wrong way round".into());
        }
        let mut lens = Self { f: f * unit, center, r, t };
        // Clicks are never exact. Turn, shift and focal length together find the smallest miss.
        let miss = |l: &Self| -> Option<DVector<f64>> {
            let mut e = DVector::zeros(8);
            for i in 0..4 {
                let d = l.project(V3::new(bench[i].x, bench[i].y, 0.0))? - seen[i];
                (e[2 * i], e[2 * i + 1]) = (d.x, d.y);
            }
            Some(e)
        };
        let moved = |l: &Self, d: &DVector<f64>| Self { f: l.f * (1.0 + d[6]), center, r: exp(V3::new(d[0], d[1], d[2])) * l.r, t: l.t + V3::new(d[3], d[4], d[5]) };
        for _ in 0..12 {
            let Some(e) = miss(&lens) else { break };
            let mut j = DMatrix::zeros(8, 7);
            for k in 0..7 {
                let mut d = DVector::zeros(7);
                d[k] = 1e-6;
                if let Some(a) = miss(&moved(&lens, &d)) {
                    j.set_column(k, &((a - &e) / 1e-6));
                }
            }
            let a = j.transpose() * &j + DMatrix::identity(7, 7) * 1e-3;
            let Some(d) = a.lu().solve(&(-(j.transpose() * &e))) else { break };
            let next = moved(&lens, &d);
            if miss(&next).is_some_and(|n| n.norm() < e.norm()) { lens = next } else { break }
        }
        Ok(lens)
    }

    pub fn eye(&self) -> V3 {
        -(self.r.transpose() * self.t)
    }
    pub fn project(&self, p: V3) -> Option<V2> {
        let c = self.r * p + self.t;
        (c.z > 0.02).then(|| self.center + V2::new(c.x, c.y) * (self.f / c.z))
    }
    /// Where the ray through a pixel meets a level plane.
    pub fn at_height(&self, p: V2, z: f64) -> Option<V3> {
        let d = self.r.transpose() * V3::new((p.x - self.center.x) / self.f, (p.y - self.center.y) / self.f, 1.0);
        let e = self.eye();
        let s = (z - e.z) / d.z;
        (d.z.abs() > 1e-6 && s > 0.0).then(|| e + d * s)
    }
    /// The same camera for a picture of another size.
    pub fn scaled(&self, k: f64) -> Self {
        Self { f: self.f * k, center: self.center * k, ..self.clone() }
    }
}

/// Outline of a thing as one stretch of pixels in every row.
struct Shade {
    top: i32,
    rows: Vec<(f32, f32)>,
}

impl Shade {
    fn has(&self, p: V2) -> bool {
        usize::try_from(p.y as i32 - self.top).ok().and_then(|k| self.rows.get(k)).is_some_and(|r| (p.x as f32) > r.0 && (p.x as f32) < r.1)
    }
}

fn hull(mut p: Vec<V2>) -> Vec<V2> {
    p.sort_by(|a, b| a.x.total_cmp(&b.x).then(a.y.total_cmp(&b.y)));
    let turn = |a: V2, b: V2, c: V2| (b - a).perp(&(c - a));
    let half = |it: &mut dyn Iterator<Item = V2>| {
        let mut h: Vec<V2> = Vec::new();
        for q in it {
            while h.len() > 1 && turn(h[h.len() - 2], h[h.len() - 1], q) <= 0.0 {
                h.pop();
            }
            h.push(q);
        }
        h.pop();
        h
    };
    let mut a = half(&mut p.iter().copied());
    a.extend(half(&mut p.iter().rev().copied()));
    a
}

struct Model {
    points: Vec<V3>,
}

impl Model {
    fn new(kind: Kind) -> Self {
        let mut points = Vec::new();
        for s in kind.solids() {
            let mut skin = Vec::new();
            s.shape.skin(0.012, &mut skin);
            points.extend(skin.into_iter().map(|p| s.at * p));
        }
        Self { points }
    }
    fn shade(&self, lens: &Lens, i: &Item) -> Option<Shade> {
        let pose = i.pose();
        let p: Option<Vec<V2>> = self.points.iter().map(|p| lens.project(pose * *p)).collect();
        let h = hull(p?);
        let (lo, hi) = h.iter().fold((f64::INFINITY, f64::NEG_INFINITY), |s, p| (s.0.min(p.y), s.1.max(p.y)));
        let (top, end) = ((lo - 0.5).ceil() as i32, (hi - 0.5).floor() as i32);
        if end - top > 5000 {
            return None;
        }
        let mut rows = vec![(f32::INFINITY, f32::NEG_INFINITY); (end - top + 1).max(0) as usize];
        for k in 0..h.len() {
            let (a, b) = (h[k], h[(k + 1) % h.len()]);
            let (a, b) = if a.y < b.y { (a, b) } else { (b, a) };
            for y in ((a.y - 0.5).ceil() as i32).max(top)..=((b.y - 0.5).floor() as i32).min(end) {
                let x = (a.x + (b.x - a.x) * (f64::from(y) + 0.5 - a.y) / (b.y - a.y).max(1e-9)) as f32;
                let r = &mut rows[(y - top) as usize];
                (r.0, r.1) = (r.0.min(x), r.1.max(x));
            }
        }
        Some(Shade { top, rows })
    }
}

/// What is new in a picture, in connected areas.
pub struct News {
    w: usize,
    h: usize,
    /// Number of the area of every pixel, 0 for the bench.
    pub area: Vec<u16>,
    pub areas: Vec<Area>,
}

#[derive(Clone, Debug, Default)]
pub struct Area {
    pub count: usize,
    pub middle: V2,
    /// The hand always comes in over the edge of the picture. Things stand inside.
    pub edge: bool,
}

/// Much darker than the bench, but in its colour: a shadow or a dark side of a thing. It speaks neither
/// for an outline nor against it.
const PERHAPS: u16 = u16::MAX;

impl News {
    /// Compares with an older picture. Shadows make a place darker, but hardly change its colour. Down to
    /// the share `bench` of the light that is still the bare bench, and down to `darkest` nobody knows.
    pub fn new(empty: &Picture, now: &Picture, bench: f32, darkest: f32) -> Self {
        let (w, h) = (now.w, now.h);
        let soft = |v: u8| (f32::from(v) / 255.0).powf(2.2);
        let mut raw = vec![false; w * h];
        let mut perhaps = vec![false; w * h];
        for i in 0..w * h {
            let e: [f32; 3] = std::array::from_fn(|c| soft(empty.rgb[i * 3 + c]) + 0.004);
            let n: [f32; 3] = std::array::from_fn(|c| soft(now.rgb[i * 3 + c]) + 0.004);
            let k = ((e[0] * n[0] + e[1] * n[1] + e[2] * n[2]) / (e[0] * e[0] + e[1] * e[1] + e[2] * e[2])).clamp(darkest, 1.12);
            perhaps[i] = k < bench;
            let far = (0..3).map(|c| (n[c] - k * e[c]).powi(2)).sum::<f32>().sqrt();
            let light = n.iter().sum::<f32>() / 3.0;
            raw[i] = far > 0.018 + 0.16 * light.max(e.iter().sum::<f32>() / 3.0 * k);
        }
        // Single pixels go, small holes close.
        let vote = |m: &[bool], need: usize| -> Vec<bool> {
            (0..w * h)
                .map(|i| {
                    let (x, y) = (i % w, i / w);
                    let mut n = 0;
                    for yy in y.saturating_sub(1)..(y + 2).min(h) {
                        for xx in x.saturating_sub(1)..(x + 2).min(w) {
                            n += usize::from(m[yy * w + xx]);
                        }
                    }
                    n >= need
                })
                .collect()
        };
        let m = vote(&vote(&vote(&raw, 5), 4), 5);
        let mut area = vec![0u16; w * h];
        let mut areas = vec![Area::default()];
        let mut stack = Vec::new();
        for s in 0..w * h {
            if !m[s] || area[s] != 0 {
                continue;
            }
            let n = areas.len() as u16;
            let mut a = Area::default();
            area[s] = n;
            stack.push(s);
            while let Some(i) = stack.pop() {
                let (x, y) = (i % w, i / w);
                a.count += 1;
                a.middle += V2::new(x as f64 + 0.5, y as f64 + 0.5);
                a.edge |= x == 0 || y == 0 || x + 1 == w || y + 1 == h;
                for j in [(x > 0).then(|| i - 1), (x + 1 < w).then_some(i + 1), (y > 0).then(|| i - w), (y + 1 < h).then_some(i + w)].into_iter().flatten() {
                    if m[j] && area[j] == 0 {
                        area[j] = n;
                        stack.push(j);
                    }
                }
            }
            a.middle /= a.count as f64;
            if a.count < 40 || areas.len() > 60_000 {
                area.iter_mut().filter(|v| **v == n).for_each(|v| *v = 0);
                continue;
            }
            areas.push(a);
        }
        for i in 0..w * h {
            // Single new pixels are not clear either.
            if area[i] == 0 && (perhaps[i] || raw[i]) {
                area[i] = PERHAPS;
            }
        }
        Self { w, h, area, areas }
    }

    /// How well outlines cover areas: what both have, as a share of what either has.
    fn cover(&self, shades: &[&Shade], of: &[u16]) -> f64 {
        let total: usize = of.iter().map(|a| self.areas[*a as usize].count).sum();
        let top = shades.iter().map(|s| s.top).min().unwrap_or(0);
        let end = shades.iter().map(|s| s.top + s.rows.len() as i32).max().unwrap_or(0);
        let (mut both, mut mine) = (0usize, 0usize);
        for y in top..end {
            let mut inside: Vec<(i32, i32)> = shades
                .iter()
                .filter_map(|s| s.rows.get(usize::try_from(y - s.top).ok()?).filter(|r| r.1 > r.0).map(|r| ((r.0 - 0.5).ceil() as i32, (r.1 - 0.5).floor() as i32)))
                .collect();
            inside.sort_unstable();
            let mut from = i32::MIN;
            for (a, b) in inside {
                let a = a.max(from);
                if b < a {
                    continue;
                }
                mine += (b - a + 1) as usize;
                from = b + 1;
                if y >= 0 && (y as usize) < self.h {
                    let row = y as usize * self.w;
                    for x in a.max(0)..=b.min(self.w as i32 - 1) {
                        let n = self.area[row + x as usize];
                        both += usize::from(of.contains(&n));
                        mine -= usize::from(n == PERHAPS);
                    }
                }
            }
        }
        both as f64 / (total + mine - both).max(1) as f64
    }

    /// Whether these points hang on something that comes in from the side of the picture. An arm in a dark
    /// sleeve may look like a shadow, so that counts, too, and in front of something black it ends early.
    pub fn hangs(&self, points: &[[f64; 2]]) -> bool {
        let (w, h) = (self.w, self.h);
        let edge = h / 9;
        let mut been = vec![false; w * h];
        let mut stack: Vec<usize> = points.iter().filter(|p| p[0] >= 0.0 && p[1] >= 0.0 && (p[0] as usize) < w && (p[1] as usize) < h).map(|p| p[1] as usize * w + p[0] as usize).filter(|i| self.area[*i] != 0).collect();
        if stack.len() * 3 < points.len() {
            return false;
        }
        while let Some(i) = stack.pop() {
            if been[i] {
                continue;
            }
            been[i] = true;
            let (x, y) = (i % w, i / w);
            if x < edge || y < edge || x + edge >= w || y + edge >= h {
                return true;
            }
            stack.extend([i - 1, i + 1, i - w, i + w].into_iter().filter(|j| self.area[*j] != 0 && !been[*j]));
        }
        false
    }

    /// Middle of the part of an area that an outline leaves free.
    fn rest(&self, a: u16, s: &Shade) -> Option<V2> {
        let (mut n, mut c) = (0, V2::zeros());
        for i in (0..self.w * self.h).filter(|i| self.area[*i] == a) {
            let (x, y) = ((i % self.w) as f64 + 0.5, (i / self.w) as f64 + 0.5);
            let row = usize::try_from((i / self.w) as i32 - s.top).ok().and_then(|r| s.rows.get(r));
            if row.is_none_or(|r| (x as f32) < r.0 || (x as f32) > r.1) {
                n += 1;
                c += V2::new(x, y);
            }
        }
        (n > 30).then(|| c / f64::from(n))
    }

    /// Share of an outline that lies on each area, without what may be shadow. Nothing if more
    /// than `darkest` of it is not clear.
    fn under(&self, s: &Shade, darkest: f64) -> Option<Vec<(u16, f64)>> {
        let mut n = vec![0usize; self.areas.len()];
        let (mut all, mut dark) = (0, 0);
        for (k, r) in s.rows.iter().enumerate() {
            let y = s.top + k as i32;
            for x in (r.0 - 0.5).ceil() as i32..=(r.1 - 0.5).floor() as i32 {
                all += 1;
                if x >= 0 && y >= 0 && (x as usize) < self.w && (y as usize) < self.h {
                    match self.area[y as usize * self.w + x as usize] {
                        PERHAPS => dark += 1,
                        a => n[a as usize] += 1,
                    }
                }
            }
        }
        let clear = f64::from((all - dark).max(1));
        (f64::from(dark) < darkest * f64::from(all)).then(|| n.into_iter().enumerate().skip(1).filter(|(_, c)| *c > 0).map(|(i, c)| (i as u16, c as f64 / clear)).collect())
    }
}

/// Whether fingers that had closed opened again over a place. Passing by is not enough.
fn opened(trail: &[(V3, f64)], at: V3) -> bool {
    let mut shut = f64::INFINITY;
    trail.iter().any(|(h, gap)| {
        shut = shut.min(*gap);
        gap - shut > 0.012 && (h - at).xy().norm() < 0.09
    })
}

/// Mean colour inside an outline, without its brightness.
fn tint(p: &Picture, s: &Shade) -> [f32; 3] {
    let mut c = [0.0f32; 3];
    for (k, r) in s.rows.iter().enumerate() {
        let y = s.top + k as i32;
        for x in (r.0 - 0.5).ceil() as i32..=(r.1 - 0.5).floor() as i32 {
            if x >= 0 && y >= 0 && (x as usize) < p.w && (y as usize) < p.h {
                let i = (y as usize * p.w + x as usize) * 3;
                for j in 0..3 {
                    c[j] += f32::from(p.rgb[i + j]);
                }
            }
        }
    }
    let all = c.iter().sum::<f32>().max(1.0);
    c.map(|v| v / all)
}

fn apart(a: [f32; 3], b: [f32; 3]) -> f64 {
    f64::from((0..3).map(|i| (a[i] - b[i]).powi(2)).sum::<f32>().sqrt())
}

/// Follows the things through a demonstration.
pub struct Tracker {
    lens: Lens,
    empty: Picture,
    kinds: Vec<Kind>,
    models: Vec<Model>,
    /// Where everything was when it was last seen.
    pub known: Vec<Option<Item>>,
    missing: Vec<usize>,
    /// Where the hand was since a thing is missing.
    trail: Vec<Vec<(V3, f64)>>,
    /// The last picture in which the place of everything was known.
    settled: Option<Picture>,
    /// Colours of everything, from pictures in which it stood alone.
    tints: Vec<Option<[f32; 3]>>,
    /// Tells on the console why things are or are not found.
    pub loud: bool,
}

/// Pictures are made about this wide before anything is searched in them.
pub const WIDE: usize = 640;

impl Tracker {
    /// `lens` belongs to pictures of the size of `empty`.
    pub fn new(lens: &Lens, empty: &Picture, kinds: &[Kind]) -> Self {
        let small = empty.smaller(WIDE);
        let k = small.w as f64 / empty.w as f64;
        Self { lens: lens.scaled(k), empty: small, kinds: kinds.to_vec(), models: kinds.iter().map(|k| Model::new(*k)).collect(), known: vec![None; kinds.len()], missing: vec![0; kinds.len()], trail: vec![Vec::new(); kinds.len()], settled: None, tints: vec![None; kinds.len()], loud: false }
    }

    /// Moves one thing until its outline, together with `others`, covers the area best.
    fn fit(&self, news: &News, k: usize, start: Item, others: &[&Shade], of: &[u16]) -> (f64, Item) {
        let score = |i: &Item| {
            self.models[k].shade(&self.lens, i).map_or(0.0, |s| {
                let mut all = vec![&s];
                all.extend(others);
                news.cover(&all, of)
            })
        };
        let kind = self.kinds[k];
        let turns: &[f64] = match kind {
            Kind::Cube => &[0.0, 0.4, 0.8, 1.2],
            Kind::Bin => &[0.0, 0.4, 0.8, 1.2],
            Kind::Cup => &[0.0, 0.8, 1.6, 2.4, 3.1, 3.9, 4.7, 5.5],
            Kind::Tray => &[0.0, 0.5, 1.0, 1.5, 2.0, 2.5],
            _ => &[0.0],
        };
        let mut best = (score(&start), start);
        for t in turns {
            let i = Item { yaw: start.yaw + t, ..start };
            let s = score(&i);
            if s > best.0 + 1e-9 {
                best = (s, i);
            }
        }
        let mut step = 0.024;
        while step > 0.0004 {
            let mut moved = false;
            for (dx, dy, da) in [(1.0, 0.0, 0.0), (-1.0, 0.0, 0.0), (0.0, 1.0, 0.0), (0.0, -1.0, 0.0), (0.0, 0.0, 1.0), (0.0, 0.0, -1.0)] {
                if da != 0.0 && kind.round() {
                    continue;
                }
                let i = Item { x: best.1.x + dx * step, y: best.1.y + dy * step, yaw: best.1.yaw + da * step * 12.0, ..best.1 };
                let s = score(&i);
                if s > best.0 + 1e-9 {
                    best = (s, i);
                    moved = true;
                }
            }
            if !moved {
                step *= 0.5;
            }
        }
        best
    }

    /// The first picture: which area is which thing?
    fn begin(&mut self, news: &News) {
        let free: Vec<u16> = (1..news.areas.len() as u16).filter(|a| !news.areas[*a as usize].edge).collect();
        let mut pairs: Vec<(f64, usize, u16, Item)> = Vec::new();
        for k in 0..self.kinds.len() {
            for a in &free {
                // Of a dark bin only the edge at the top is clear, so the middle may be at the top, too.
                let fits = [0.5, 1.0].into_iter().filter_map(|h| {
                    let p = self.lens.at_height(news.areas[*a as usize].middle, self.kinds[k].height() * h)?;
                    Some(self.fit(news, k, Item::new(self.kinds[k], p.x, p.y, 0.0), &[], &[*a]))
                });
                if let Some((s, i)) = fits.max_by(|a, b| a.0.total_cmp(&b.0)) {
                    if self.loud {
                        println!("  {:?} in area {a} ({}): {s:.2} at {:.0} {:.0}", self.kinds[k], news.areas[*a as usize].count, i.x * 1e3, i.y * 1e3);
                    }
                    pairs.push((s, k, *a, i));
                }
            }
        }
        pairs.sort_by(|a, b| b.0.total_cmp(&a.0));
        let mut used = Vec::new();
        for (s, k, a, i) in pairs {
            if s > if self.kinds[k] == Kind::Bin { 0.62 } else { 0.70 } && self.known[k].is_none() && !used.contains(&a) {
                self.known[k] = Some(i);
                used.push(a);
            }
        }
        // Two things in front of each other make one area.
        for a in free.into_iter().filter(|a| !used.contains(a)) {
            let open: Vec<usize> = (0..self.kinds.len()).filter(|k| self.known[*k].is_none()).collect();
            let mut best: Option<(f64, [(usize, Item); 2])> = None;
            for &k in &open {
                for &m in open.iter().filter(|m| **m != k) {
                    let Some(p) = self.lens.at_height(news.areas[a as usize].middle, self.kinds[k].height() * 0.5) else { continue };
                    let (_, mut one) = self.fit(news, k, Item::new(self.kinds[k], p.x, p.y, 0.0), &[], &[a]);
                    let mut two = None;
                    let mut fits = 0.0;
                    for _ in 0..3 {
                        let Some(s) = self.models[k].shade(&self.lens, &one) else { break };
                        let start = match two {
                            Some(t) => t,
                            None => match news.rest(a, &s).and_then(|c| self.lens.at_height(c, self.kinds[m].height() * 0.5)) {
                                Some(p) => Item::new(self.kinds[m], p.x, p.y, 0.0),
                                None => break,
                            },
                        };
                        let (_, t) = self.fit(news, m, start, &[&s], &[a]);
                        two = Some(t);
                        let Some(o) = self.models[m].shade(&self.lens, &t) else { break };
                        (fits, one) = self.fit(news, k, one, &[&o], &[a]);
                    }
                    if let Some(two) = two
                        && fits > 0.84
                        && (one.x - two.x).hypot(one.y - two.y) > 0.03
                        && best.is_none_or(|b| fits > b.0)
                    {
                        best = Some((fits, [(k, one), (m, two)]));
                    }
                }
            }
            for (k, i) in best.into_iter().flat_map(|b| b.1) {
                self.known[k] = Some(i);
            }
        }
    }

    /// How much the colour at a place speaks against a thing, from 0 to 0.3.
    fn strange(&self, picture: &Picture, k: usize, at: &Item) -> f64 {
        let (Some(t), Some(s)) = (self.tints[k], self.models[k].shade(&self.lens, at)) else { return 0.0 };
        ((apart(t, tint(picture, &s)) - 0.05) * 3.0).clamp(0.0, 0.3)
    }

    /// The best explanation of an area by one thing more than those that were there.
    fn newcomer(&self, picture: &Picture, news: &News, a: u16, here: &[usize], gone: &[usize], shades: &[Option<Shade>]) -> Option<(f64, usize, Item)> {
        let mut best: Option<(f64, usize, Item)> = None;
        for k in (0..self.kinds.len()).filter(|k| self.known[*k].is_some() && (gone.contains(k) || here.contains(k))) {
            let rest: Vec<usize> = here.iter().copied().filter(|o| *o != k).collect();
            let others: Vec<&Shade> = rest.iter().filter_map(|o| shades[*o].as_ref()).collect();
            let mut starts = Vec::new();
            if let Some(p) = self.lens.at_height(news.areas[a as usize].middle, self.kinds[k].height() * 0.5) {
                starts.push(Item { x: p.x, y: p.y, z: 0.0, ..self.known[k].unwrap() });
            }
            for o in &rest {
                let b = self.known[*o].unwrap();
                if self.kinds[*o].holds().is_some() {
                    starts.push(Item { x: b.x, y: b.y, z: b.z + self.kinds[*o].top(), ..self.known[k].unwrap() });
                }
            }
            for s in starts {
                let (c, i) = self.fit(news, k, s, &others, &[a]);
                // Something of another colour is another thing, even if it has the same outline.
                let c = c - self.strange(picture, k, &i);
                // On a thing means over it, not beside it in the air.
                let held = i.z == 0.0 || rest.iter().any(|o| self.kinds[*o].holds().is_some_and(|h| (self.known[*o].unwrap().x - i.x).hypot(self.known[*o].unwrap().y - i.y) < h + 0.02));
                // Nobody puts anything out of reach, and what is behind something else cannot be seen.
                let there = (0.05..0.80).contains(&i.x) && i.y.abs() < 0.65;
                let eye = self.lens.eye();
                let m = news.areas[a as usize].middle;
                let hidden = i.z == 0.0
                    && (0..self.kinds.len()).any(|o| {
                        o != k && !gone.contains(&o) && shades[o].as_ref().is_some_and(|s| s.has(m)) && (i.at() - eye).xy().norm() > (self.known[o].unwrap().at() - eye).xy().norm()
                    });
                // Two things cannot be in the same place.
                let inside = i.z == 0.0
                    && (0..self.kinds.len()).any(|o| {
                        o != k && !gone.contains(&o) && self.known[o].is_some_and(|b| b.z == 0.0 && (b.x - i.x).hypot(b.y - i.y) < 0.9 * (self.kinds[k].radius() + 0.7 * self.kinds[o].radius()))
                    });
                if held && there && !hidden && !inside && best.is_none_or(|b| c > b.0) {
                    best = Some((c, k, i));
                }
            }
        }
        best
    }

    /// Everything that can be seen in this picture. `hand` has 21 points, if it was found.
    pub fn look(&mut self, picture: &Picture, hand: Option<&[V3]>) -> Vec<Option<Item>> {
        let small = picture.smaller(WIDE);
        let n = self.kinds.len();
        let news = News::new(&self.empty, &small, 0.55, 0.01);
        if self.known.iter().any(Option::is_none) {
            self.begin(&news);
            if self.loud {
                println!("  begin {:?} of {:?}", self.known.iter().map(|k| k.map(|i| (i.kind, (i.x * 1e3) as i32, (i.y * 1e3) as i32))).collect::<Vec<_>>(), news.areas.iter().skip(1).map(|a| (a.count, a.edge)).collect::<Vec<_>>());
            }
        }
        let mut edges: Vec<bool> = news.areas.iter().map(|a| a.edge).collect();
        // A dark sleeve can be lost in front of something dark. Then the hand seems to stand alone.
        // What is between the fingers or beside them is looked at when the hand has left.
        let near = small.w as f64 * 0.07;
        for q in hand.into_iter().flatten().filter_map(|p| self.lens.project(*p)) {
            for (a, edge) in news.areas.iter().zip(&mut edges).skip(1) {
                *edge |= (a.middle - q).norm() < near;
            }
            if q.x >= 0.0 && q.y >= 0.0 && (q.x as usize) < news.w && (q.y as usize) < news.h {
                let a = news.area[q.y as usize * news.w + q.x as usize];
                if a != 0 && a != PERHAPS {
                    edges[a as usize] = true;
                }
            }
        }
        let hand = hand.and_then(|h| h.try_into().ok()).map(|h: [V3; 21]| crate::hand::pinch(&h)).map(|p| (p.0, p.1));
        let shades: Vec<Option<Shade>> = (0..n).map(|k| self.known[k].and_then(|i| self.models[k].shade(&self.lens, &i))).collect();
        let mut out = vec![None; n];
        let mut gone = Vec::new();
        // Which area does every thing belong to, if it still stands where it was?
        let mut home: Vec<Option<u16>> = vec![None; n];
        for k in 0..n {
            let Some(s) = &shades[k] else { continue };
            let Some(under) = news.under(s, if self.kinds[k] == Kind::Bin { 0.97 } else { 0.87 }) else {
                self.trail[k].extend(hand);
                continue;
            };
            let arm: f64 = under.iter().filter(|u| edges[u.0 as usize]).map(|u| u.1).sum();
            if arm > 0.02 {
                self.trail[k].extend(hand);
                continue;
            }
            // What lies on a tray or in a bin cuts it into pieces. All of them together count.
            let holder = self.kinds[k].holds().is_some();
            let all: f64 = under.iter().map(|u| u.1).sum();
            match under.iter().max_by(|a, b| a.1.total_cmp(&b.1)) {
                Some((a, share)) if (if holder { all } else { *share }) > if self.kinds[k] == Kind::Bin { 0.45 } else { 0.75 } => home[k] = Some(*a),
                _ => gone.push(k),
            }
        }
        for a in 1..news.areas.len() as u16 {
            if edges[a as usize] {
                continue;
            }
            let here: Vec<usize> = (0..n).filter(|k| home[*k] == Some(a)).collect();
            let of: Vec<&Shade> = here.iter().filter_map(|k| shades[*k].as_ref()).collect();
            let fits = if of.is_empty() { 0.0 } else { news.cover(&of, &[a]) };
            // What is clear of a dark bin changes with everything that lies in it.
            if gone.is_empty() && fits > 0.5 && here.iter().all(|k| self.kinds[*k] == Kind::Bin) {
                here.iter().for_each(|k| out[*k] = self.known[*k]);
                continue;
            }
            // Something may have come here. Either it stands alone, or on one of the things that were here.
            let best = if fits > 0.92 && gone.is_empty() { None } else { self.newcomer(&small, &news, a, &here, &gone, &shades) };
            if self.loud {
                println!("  area {a} of {} at {:.0} {:.0}: here {here:?} fits {fits:.2}, gone {gone:?}, best {:?}", news.areas[a as usize].count, news.areas[a as usize].middle.x, news.areas[a as usize].middle.y, best.map(|b| (b.0, b.1, (b.2.x * 1e3) as i32, (b.2.y * 1e3) as i32, (b.2.z * 1e3) as i32)));
            }
            if fits > 0.86 && best.is_none_or(|b| b.0 < fits + 0.02) {
                for &k in &here {
                    let others: Vec<&Shade> = here.iter().filter(|o| **o != k).filter_map(|o| shades[*o].as_ref()).collect();
                    let (_, i) = if self.kinds[k] == Kind::Can && !others.is_empty() { (fits, self.known[k].unwrap()) } else { self.fit(&news, k, self.known[k].unwrap(), &others, &[a]) };
                    out[k] = Some(i);
                }
                continue;
            }
            if let Some((c, k, i)) = best
                && c > 0.78
                && c > fits + 0.02
            {
                out[k] = Some(i);
                gone.retain(|g| *g != k);
                for o in here.iter().filter(|o| **o != k) {
                    out[*o] = self.known[*o];
                }
            } else if fits > 0.72 {
                for &k in &here {
                    out[k] = self.known[k];
                }
            }
        }
        for k in (0..n).filter(|k| self.kinds[*k].holds().is_some() && !gone.contains(k) && home[*k].is_some()) {
            out[k] = out[k].or(self.known[k]);
        }
        // A thing that is nowhere stands on another, inside of its outline. Then that one looks different.
        let changed = self.settled.as_ref().filter(|_| !gone.is_empty()).map(|s| News::new(s, &small, 0.80, 0.80));
        for k in gone {
            self.missing[k] += 1;
            self.trail[k].extend(hand);
            let was = self.known[k].unwrap();
            let mut best: Option<(f64, Item)> = None;
            for o in (0..n).filter(|o| *o != k && out[*o].is_some() && self.kinds[*o].holds().is_some()) {
                let (Some(b), Some(c)) = (self.known[o], changed.as_ref()) else { continue };
                // Something that stood on it already does not count twice.
                if (0..n).any(|m| m != k && m != o && self.known[m].is_some_and(|i| i.z > 0.0 && (i.x - b.x).hypot(i.y - b.y) < self.kinds[o].radius())) {
                    continue;
                }
                let on = Item { x: b.x, y: b.y, z: b.z + self.kinds[o].top(), ..was };
                let Some(s) = self.models[k].shade(&self.lens, &on) else { continue };
                let under: Vec<(u16, f64)> = c.under(&s, 0.87).unwrap_or_default().into_iter().filter(|u| u.1 > 0.04).collect();
                let share: f64 = under.iter().map(|u| u.1).sum();
                // What is being carried is not on the next best thing that the shadow of the arm has changed.
                if share > 0.30 && (self.kinds[o] == Kind::Bin || self.strange(&small, k, &on) < 0.15) && best.is_none_or(|b| share > b.0) {
                    let of: Vec<u16> = under.iter().map(|u| u.0).collect();
                    let (fits, i) = self.fit(c, k, on, &[], &of);
                    let near = (i.x - b.x).hypot(i.y - b.y) < self.kinds[o].holds().unwrap();
                    best = Some((share, if fits > 0.60 && near { i } else { on }));
                }
            }
            if best.is_none() && hand.is_none() {
                // Something new looks out of a bin. What else should it be than the thing that is missing?
                best = (0..n)
                    .filter(|o| *o != k && self.kinds[*o] == Kind::Bin && out[*o].is_some())
                    .find(|o| (1..news.areas.len()).any(|a| home[*o] != Some(a as u16) && !edges[a] && news.areas[a].count > 60 && shades[*o].as_ref().is_some_and(|s| s.has(news.areas[a].middle))))
                    .and_then(|o| self.known[o].map(|b| (0.0, Item { x: b.x, y: b.y, z: b.z + self.kinds[o].top(), ..was })));
            }
            if best.is_none() && self.missing[k] > 15 {
                // Deep in a bin it cannot be seen at all. But the fingers opened there.
                best = (0..n)
                    .filter(|o| *o != k && self.kinds[*o] == Kind::Bin)
                    .filter_map(|o| self.known[o].map(|i| (o, i)))
                    .find(|(_, b)| opened(&self.trail[k], b.at()))
                    .map(|(o, b)| (0.0, Item { x: b.x, y: b.y, z: b.z + self.kinds[o].top(), ..was }));
            }
            out[k] = best.map(|b| b.1);
        }
        for k in 0..n {
            if out[k].is_some() {
                self.known[k] = out[k];
                self.missing[k] = 0;
                self.trail[k].clear();
            }
        }
        if out.iter().all(Option::is_some) {
            for k in 0..n {
                if self.tints[k].is_none() {
                    self.tints[k] = self.models[k].shade(&self.lens, &out[k].unwrap()).map(|s| tint(&small, &s));
                }
            }
            self.settled = Some(small);
        }
        out
    }

    pub fn frame(&mut self, picture: &Picture, hand: Option<Vec<V3>>) -> Frame {
        Frame { items: self.look(picture, hand.as_deref()), hand }
    }
}

/// Difference of two directions of a thing, as far as it can be seen.
pub fn yaw_error(kind: Kind, a: f64, b: f64) -> f64 {
    match kind {
        Kind::Cube | Kind::Bin => crate::people::wrap4(a - b),
        Kind::Tray => wrap(2.0 * (a - b)) / 2.0,
        k if k.round() => 0.0,
        _ => wrap(a - b),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::people::webcam;

    #[test]
    fn four_corners_tell_where_the_camera_stands() {
        let real = Lens::looking(webcam(), V3::new(0.36, 0.0, 0.03), 48.0, 1280, 720);
        let bench = [V2::new(0.2, -0.1), V2::new(0.497, -0.1), V2::new(0.497, 0.11), V2::new(0.2, 0.11)];
        let seen = bench.map(|b| real.project(V3::new(b.x, b.y, 0.0)).unwrap());
        let l = Lens::from_corners(&bench, &seen, 1280, 720).unwrap();
        assert!((l.eye() - real.eye()).norm() < 1e-6 && (l.f - real.f).abs() < 1e-3, "{l:?}");
        // Clicked half a pixel beside.
        let off = std::array::from_fn(|i| seen[i] + V2::new([0.5, -0.4, 0.3, -0.5][i], [-0.4, 0.5, 0.4, -0.3][i]));
        let l = Lens::from_corners(&bench, &off, 1280, 720).unwrap();
        // A sheet of paper is small: half a pixel at its corners is up to half a centimetre elsewhere.
        let p = real.project(V3::new(0.4, 0.05, 0.0)).unwrap();
        let far = (l.at_height(p, 0.0).unwrap() - V3::new(0.4, 0.05, 0.0)).norm();
        assert!(far < 0.005, "{far}");
        let wrong = [seen[1], seen[0], seen[3], seen[2]];
        assert!(Lens::from_corners(&bench, &wrong, 1280, 720).is_err());
    }

    /// Flat colours instead of a real picture.
    fn painted(lens: &Lens, items: &[Item]) -> Picture {
        let mut p = Picture { w: 640, h: 360, rgb: [40, 110, 100].repeat(640 * 360) };
        for i in items {
            let s = Model::new(i.kind).shade(lens, i).unwrap();
            for (k, r) in s.rows.iter().enumerate() {
                for x in (r.0 - 0.5).ceil() as usize..=(r.1 - 0.5).floor() as usize {
                    let at = ((s.top as usize + k) * 640 + x) * 3;
                    p.rgb[at..at + 3].copy_from_slice(&[230, 225, 215]);
                }
            }
        }
        p
    }

    #[test]
    fn things_are_found_and_followed_onto_another() {
        let lens = Lens::looking(webcam(), V3::new(0.36, 0.0, 0.03), 48.0, 640, 360);
        let (cup, plate) = (Item::new(Kind::Cup, 0.33, 0.12, 0.0), Item::new(Kind::Plate, 0.42, -0.13, 0.0));
        let mut t = Tracker::new(&lens, &painted(&lens, &[]), &[Kind::Cup, Kind::Plate]);
        let a = t.look(&painted(&lens, &[cup, plate]), None);
        for (a, b) in a.iter().zip([cup, plate]) {
            let a = a.expect("both can be seen");
            assert!((a.x - b.x).hypot(a.y - b.y) < 0.004, "{a:?} {b:?}");
        }
        let on = Item { x: plate.x, y: plate.y, z: Kind::Plate.top(), ..cup };
        let a = t.look(&painted(&lens, &[on, plate]), None);
        let c = a[0].unwrap_or_else(|| panic!("the cup is on the plate {a:?}"));
        assert!((c.x - on.x).hypot(c.y - on.y) < 0.008 && c.z > 0.0, "{c:?}");
    }
}
