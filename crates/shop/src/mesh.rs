//! Shapes made of triangles: turned, extruded, swept, and melted together from distance fields.

use mimicwright_core::math::{M3, Pose, V3};
use rayon::prelude::*;
use std::f64::consts::{PI, TAU};

pub type P2 = [f64; 2];

/// Triangles with one normal at every corner.
#[derive(Clone, Debug, Default)]
pub struct Mesh {
    pub at: Vec<[f32; 3]>,
    pub normal: Vec<[f32; 3]>,
    pub index: Vec<u32>,
}

fn f3(v: V3) -> [f32; 3] {
    [v.x as f32, v.y as f32, v.z as f32]
}

impl Mesh {
    pub fn point(&mut self, p: V3, n: V3) -> u32 {
        self.at.push(f3(p));
        self.normal.push(f3(n));
        self.at.len() as u32 - 1
    }
    pub fn tri(&mut self, a: V3, b: V3, c: V3) {
        let n = (b - a).cross(&(c - a));
        if n.norm_squared() < 1e-24 {
            return;
        }
        let n = n.normalize();
        let i = [a, b, c].map(|p| self.point(p, n));
        self.index.extend(i);
    }
    pub fn quad(&mut self, a: V3, b: V3, c: V3, d: V3) {
        self.tri(a, b, c);
        self.tri(a, c, d);
    }
    pub fn add(&mut self, o: &Mesh, p: &Pose) {
        let base = self.at.len() as u32;
        let to = |v: &[f32; 3]| V3::new(v[0].into(), v[1].into(), v[2].into());
        self.at.extend(o.at.iter().map(|v| f3(*p * to(v))));
        self.normal.extend(o.normal.iter().map(|v| f3(p.r * to(v))));
        self.index.extend(o.index.iter().map(|i| i + base));
    }
    pub fn with(mut self, o: &Mesh, p: &Pose) -> Self {
        self.add(o, p);
        self
    }
    pub fn moved(&self, p: &Pose) -> Mesh {
        Mesh::default().with(self, p)
    }
    pub fn up(&self, z: f64) -> Mesh {
        self.moved(&Pose::shift(V3::z() * z))
    }
    pub fn triangles(&self) -> usize {
        self.index.len() / 3
    }
    /// Volume inside, by the theorem of Gauss. Negative if the triangles look inwards.
    pub fn volume(&self) -> f64 {
        let p = |i: u32| {
            let v = self.at[i as usize];
            V3::new(v[0].into(), v[1].into(), v[2].into())
        };
        self.index.as_chunks::<3>().0.iter().map(|t| p(t[0]).dot(&p(t[1]).cross(&p(t[2]))) / 6.0).sum()
    }
}

/// Turns a closed outline of (radius, height) around z. The outline runs so that the material is on
/// its left when radius points right and height up. Edges sharper than 35 degrees stay sharp.
pub fn lathe(outline: &[P2], parts: usize) -> Mesh {
    let mut out = Mesh::default();
    let n = outline.len();
    let area: f64 = (0..n).map(|i| outline[i][0] * outline[(i + 1) % n][1] - outline[(i + 1) % n][0] * outline[i][1]).sum();
    let line: Vec<P2> = if area > 0.0 { outline.to_vec() } else { outline.iter().rev().copied().collect() };
    // Normal of the edge from i to i + 1, outwards.
    let edge = |i: usize| {
        let (a, b) = (line[i % n], line[(i + 1) % n]);
        let (dx, dy) = (b[0] - a[0], b[1] - a[1]);
        let l = dx.hypot(dy).max(1e-12);
        [dy / l, -dx / l]
    };
    let soft = |a: P2, b: P2| if a[0] * b[0] + a[1] * b[1] > 0.82 { [a[0] + b[0], a[1] + b[1]] } else { b };
    for i in 0..n {
        let (a, b) = (line[i], line[(i + 1) % n]);
        if (a[0] - b[0]).hypot(a[1] - b[1]) < 1e-9 || a[0] < 1e-9 && b[0] < 1e-9 {
            continue;
        }
        let e = edge(i);
        let na = soft(edge((i + n - 1) % n), e);
        let nb = soft(edge(i + 1), e);
        let base = out.at.len() as u32;
        for k in 0..=parts {
            let (s, c) = (k as f64 / parts as f64 * TAU).sin_cos();
            for (p, m) in [(a, na), (b, nb)] {
                let l = m[0].hypot(m[1]);
                out.point(V3::new(p[0] * c, p[0] * s, p[1]), V3::new(m[0] * c, m[0] * s, m[1]) / l);
            }
        }
        for k in 0..parts as u32 {
            let j = base + k * 2;
            if a[0] > 1e-9 {
                out.index.extend([j, j + 2, j + 1]);
            }
            if b[0] > 1e-9 {
                out.index.extend([j + 1, j + 2, j + 3]);
            }
        }
    }
    out
}

/// A ring from `z0` to `z1` with softly broken edges.
pub fn ring(inner: f64, outer: f64, z0: f64, z1: f64, edge: f64, parts: usize) -> Mesh {
    let e = edge;
    if inner < 1e-6 {
        return lathe(&[[0.0, z0], [outer - e, z0], [outer, z0 + e], [outer, z1 - e], [outer - e, z1], [0.0, z1]], parts);
    }
    lathe(&[[inner + e, z0], [outer - e, z0], [outer, z0 + e], [outer, z1 - e], [outer - e, z1], [inner + e, z1], [inner, z1 - e], [inner, z0 + e]], parts)
}

pub fn disc(r: f64, z0: f64, z1: f64, edge: f64, parts: usize) -> Mesh {
    ring(0.0, r, z0, z1, edge, parts)
}

pub fn ball(r: f64, parts: usize) -> Mesh {
    let v: Vec<P2> = (0..=parts / 2).map(|i| (i as f64 / (parts / 2) as f64 * PI - PI / 2.0).sin_cos()).map(|(s, c)| [(r * c).max(0.0), r * s]).collect();
    lathe(&v, parts)
}

/// Around x and y in a circle of radius `r`, as thick as `t`.
pub fn donut(r: f64, t: f64, parts: usize, round: usize) -> Mesh {
    let v: Vec<P2> = (0..round).map(|i| (i as f64 / round as f64 * TAU).sin_cos()).map(|(s, c)| [r + t * c, t * s]).collect();
    lathe(&v, parts)
}

fn cross2(a: P2, b: P2, c: P2) -> f64 {
    (b[0] - a[0]) * (c[1] - a[1]) - (b[1] - a[1]) * (c[0] - a[0])
}

fn area(v: &[P2]) -> f64 {
    (0..v.len()).map(|i| v[i][0] * v[(i + 1) % v.len()][1] - v[(i + 1) % v.len()][0] * v[i][1]).sum::<f64>() / 2.0
}

/// Cuts an outline with holes into triangles by clipping ears.
pub fn triangles(outline: &[P2], holes: &[Vec<P2>]) -> Vec<[P2; 3]> {
    let mut v: Vec<P2> = if area(outline) > 0.0 { outline.to_vec() } else { outline.iter().rev().copied().collect() };
    let mut holes: Vec<Vec<P2>> = holes.iter().map(|h| if area(h) < 0.0 { h.clone() } else { h.iter().rev().copied().collect() }).collect();
    let right = |h: &Vec<P2>| h.iter().map(|p| p[0]).fold(f64::MIN, f64::max);
    holes.sort_by(|a, b| right(b).total_cmp(&right(a)));
    // Every hole is joined to the outline by a cut from its rightmost point.
    for h in &holes {
        let i = (0..h.len()).max_by(|a, b| h[*a][0].total_cmp(&h[*b][0])).unwrap();
        let p = h[i];
        let free = |k: usize| {
            let q = v[k];
            let hit = |a: P2, b: P2| {
                if a == q || b == q || a == p || b == p {
                    return false;
                }
                cross2(p, q, a) * cross2(p, q, b) < 0.0 && cross2(a, b, p) * cross2(a, b, q) < 0.0
            };
            let clear = (0..v.len()).all(|e| !hit(v[e], v[(e + 1) % v.len()])) && (0..h.len()).all(|e| !hit(h[e], h[(e + 1) % h.len()]));
            // The cut has to leave the corner towards the inside.
            let (a, b) = (v[(k + v.len() - 1) % v.len()], v[(k + 1) % v.len()]);
            let inside = if cross2(a, q, b) >= 0.0 { cross2(a, q, p) >= 0.0 && cross2(q, b, p) >= 0.0 } else { !(cross2(a, q, p) <= 0.0 && cross2(q, b, p) <= 0.0) };
            clear && inside
        };
        let d = |k: usize| (v[k][0] - p[0]).hypot(v[k][1] - p[1]);
        let Some(k) = (0..v.len()).filter(|k| free(*k)).min_by(|a, b| d(*a).total_cmp(&d(*b))) else { continue };
        let mut joined = v[..=k].to_vec();
        joined.extend((0..=h.len()).map(|j| h[(i + j) % h.len()]));
        joined.extend(&v[k..]);
        v = joined;
    }
    let mut out = Vec::with_capacity(v.len());
    let mut at = 0;
    let mut tries = 0;
    while v.len() > 3 && tries < v.len() * 2 {
        let n = v.len();
        let (a, b, c) = (v[(at + n - 1) % n], v[at % n], v[(at + 1) % n]);
        let turn = cross2(a, b, c);
        let ear = turn > 1e-18
            && !v.iter().any(|p| *p != a && *p != b && *p != c && cross2(a, b, *p) >= 0.0 && cross2(b, c, *p) >= 0.0 && cross2(c, a, *p) >= 0.0);
        if ear || turn.abs() <= 1e-18 {
            if ear {
                out.push([a, b, c]);
            }
            v.remove(at % n);
            tries = 0;
            // Skipping one keeps the triangles wide.
            at = if v.is_empty() { 0 } else { (at + 1) % v.len() };
        } else {
            at = (at + 1) % n;
            tries += 1;
        }
    }
    if v.len() == 3 {
        out.push([v[0], v[1], v[2]]);
    }
    out
}

/// Moves every corner of an outline inwards.
fn inset(v: &[P2], by: f64) -> Vec<P2> {
    let n = v.len();
    let s = area(v).signum();
    (0..n)
        .map(|i| {
            let (a, b, c) = (v[(i + n - 1) % n], v[i], v[(i + 1) % n]);
            let normal = |p: P2, q: P2| {
                let l = (q[0] - p[0]).hypot(q[1] - p[1]).max(1e-12);
                [-(q[1] - p[1]) / l * s, (q[0] - p[0]) / l * s]
            };
            let (m, k) = (normal(a, b), normal(b, c));
            let (x, y) = (m[0] + k[0], m[1] + k[1]);
            let d = (x * m[0] + y * m[1]).max(0.35);
            [b[0] + x / d * by, b[1] + y / d * by]
        })
        .collect()
}

/// Pulls an outline with holes up to a height, with broken edges, turned by `twist` on the way.
pub fn extrude(outline: &[P2], holes: &[Vec<P2>], height: f64, edge: f64, twist: f64) -> Mesh {
    let mut out = Mesh::default();
    let turn = |p: P2, z: f64| {
        let (s, c) = (twist * z / height).sin_cos();
        V3::new(c * p[0] - s * p[1], s * p[0] + c * p[1], z)
    };
    let loops: Vec<(Vec<P2>, bool)> = std::iter::once((outline.to_vec(), true)).chain(holes.iter().map(|h| (h.clone(), false))).collect();
    let mut small: Vec<Vec<P2>> = Vec::new();
    let layers = if twist == 0.0 { 1 } else { 6 };
    for (v, outer) in &loops {
        let v: Vec<P2> = if (area(v) > 0.0) == *outer { v.clone() } else { v.iter().rev().copied().collect() };
        let inner = if edge > 0.0 { inset(&v, if *outer { edge } else { -edge }) } else { v.clone() };
        let n = v.len();
        // Soft normals along round outlines, hard ones at corners.
        let normal = |i: usize| {
            let (a, b) = (v[i % n], v[(i + 1) % n]);
            let l = (b[0] - a[0]).hypot(b[1] - a[1]).max(1e-12);
            [(b[1] - a[1]) / l, -(b[0] - a[0]) / l]
        };
        for i in 0..n {
            let e = normal(i);
            let blend = |o: P2| if o[0] * e[0] + o[1] * e[1] > 0.80 { [o[0] + e[0], o[1] + e[1]] } else { e };
            let (na, nb) = (blend(normal(i + n - 1)), blend(normal(i + 1)));
            let (a, b, c, d) = (v[i], v[(i + 1) % n], inner[i], inner[(i + 1) % n]);
            let mut rows: Vec<(P2, P2, f64, f64)> = Vec::new();
            if edge > 0.0 {
                rows.push((c, d, 0.0, -0.7));
            }
            for k in 0..=layers {
                rows.push((a, b, edge + (height - 2.0 * edge) * k as f64 / layers as f64, 0.0));
            }
            if edge > 0.0 {
                rows.push((c, d, height, 0.7));
            }
            for w in rows.windows(2) {
                let slope = if w[0].3 != 0.0 { -0.7 } else { w[1].3 };
                let push = |out: &mut Mesh, p: P2, m: P2, z: f64| {
                    let q = turn(p, z);
                    let (s, c) = (twist * z / height).sin_cos();
                    let l = m[0].hypot(m[1]).max(1e-12);
                    let n = V3::new((c * m[0] - s * m[1]) / l, (s * m[0] + c * m[1]) / l, slope);
                    out.point(q, n.normalize())
                };
                let i0 = push(&mut out, w[0].0, na, w[0].2);
                let i1 = push(&mut out, w[0].1, nb, w[0].2);
                let i2 = push(&mut out, w[1].1, nb, w[1].2);
                let i3 = push(&mut out, w[1].0, na, w[1].2);
                out.index.extend([i0, i1, i2, i0, i2, i3]);
            }
        }
        small.push(inner);
    }
    for [a, b, c] in triangles(&small[0], &small[1..]) {
        out.tri(turn(a, height), turn(b, height), turn(c, height));
        out.tri(turn(a, 0.0), turn(c, 0.0), turn(b, 0.0));
    }
    out
}

pub fn circle(x: f64, y: f64, r: f64, parts: usize) -> Vec<P2> {
    (0..parts).map(|i| (i as f64 / parts as f64 * TAU).sin_cos()).map(|(s, c)| [x + r * c, y + r * s]).collect()
}

/// A rectangle around the origin with round corners.
pub fn slab(w: f64, h: f64, r: f64) -> Vec<P2> {
    let mut out = Vec::new();
    for (k, (x, y)) in [(1.0, 1.0), (-1.0, 1.0), (-1.0, -1.0), (1.0, -1.0)].into_iter().enumerate() {
        for i in 0..=5 {
            let a = (k as f64 + i as f64 / 5.0) * PI / 2.0;
            out.push([x * (w / 2.0 - r) + r * a.cos(), y * (h / 2.0 - r) + r * a.sin()]);
        }
    }
    out
}

/// A box around the origin of x and y, standing on z = 0.
pub fn brick(w: f64, d: f64, h: f64, round: f64, edge: f64) -> Mesh {
    extrude(&slab(w, d, round.max(1e-5)), &[], h, edge, 0.0)
}

/// Involute teeth, one of them centred on the x axis.
pub fn teeth(module: f64, count: usize, inner: bool) -> Vec<P2> {
    let n = count as f64;
    let pitch = module * n / 2.0;
    let press = 20f64.to_radians();
    let base = pitch * press.cos();
    let (low, high) = if inner { (pitch - 0.80 * module, pitch + 1.15 * module) } else { (pitch - 1.15 * module, pitch + 0.95 * module) };
    let inv = |r: f64| {
        let a = (base / r).min(1.0).acos();
        a.tan() - a
    };
    // Half the angle of a tooth at a radius. A little less than half the pitch leaves some play.
    let half = |r: f64| (PI / (2.0 * n) * 0.96 + inv(pitch) - inv(r.max(base))).max(0.12 * PI / n);
    let mut out = Vec::new();
    let steps = 5;
    for t in 0..count {
        let mid = t as f64 * TAU / n;
        let r = |k: usize| low + (high - low) * k as f64 / steps as f64;
        let mut go = |r: f64, a: f64| out.push([r * (mid + a).cos(), r * (mid + a).sin()]);
        if inner {
            // The material is outside, so gaps have the shape of the teeth of the partner.
            let gap = |r: f64| PI / n - (PI / (2.0 * n) * 0.96 + inv(pitch) - inv(r.max(base))).max(0.1 * PI / n);
            for k in (0..=steps).rev() {
                go(r(k), -gap(r(k)));
            }
            for k in 0..=steps {
                go(r(k), gap(r(k)));
            }
        } else {
            for k in 0..=steps {
                go(r(k), -half(r(k)));
            }
            for k in (0..=steps).rev() {
                go(r(k), half(r(k)));
            }
        }
    }
    out
}

/// A pipe along points. `closed` joins the end to the start.
pub fn tube(way: &[V3], r: f64, round: usize, closed: bool) -> Mesh {
    let mut out = Mesh::default();
    let n = way.len();
    if n < 2 {
        return out;
    }
    let dir = |i: usize| {
        let (a, b) = if closed { (way[(i + n - 1) % n], way[(i + 1) % n]) } else { (way[i.saturating_sub(1)], way[(i + 1).min(n - 1)]) };
        (b - a).try_normalize(1e-12).unwrap_or(V3::z())
    };
    let first = dir(0);
    let mut side = first.cross(&if first.z.abs() < 0.9 { V3::z() } else { V3::x() }).normalize();
    let count = if closed { n + 1 } else { n };
    for i in 0..count {
        let d = dir(i % n);
        side = (side - d * side.dot(&d)).try_normalize(1e-9).unwrap_or(side);
        let up = d.cross(&side);
        for k in 0..=round {
            let (s, c) = (k as f64 / round as f64 * TAU).sin_cos();
            let m = side * c + up * s;
            out.point(way[i % n] + m * r, m);
        }
    }
    let w = round as u32 + 1;
    for i in 0..count as u32 - 1 {
        for k in 0..round as u32 {
            let a = i * w + k;
            out.index.extend([a, a + 1, a + w + 1, a, a + w + 1, a + w]);
        }
    }
    if !closed {
        for (i, s) in [(0, -1.0), (n - 1, 1.0)] {
            let d = dir(i) * s;
            let c = out.point(way[i], d);
            let ring: Vec<u32> = (0..=round)
                .map(|k| {
                    let p = out.at[i * (round + 1) + k];
                    out.point(V3::new(p[0].into(), p[1].into(), p[2].into()), d)
                })
                .collect();
            for k in 0..round {
                out.index.extend(if s > 0.0 { [c, ring[k], ring[k + 1]] } else { [c, ring[k + 1], ring[k]] });
            }
        }
    }
    out
}

/// A soft line through points.
pub fn curve(p: &[V3], parts: usize) -> Vec<V3> {
    let n = p.len() as isize;
    let g = |k: isize| p[k.clamp(0, n - 1) as usize];
    let mut out = Vec::new();
    for i in 0..n - 1 {
        for k in 0..parts {
            let t = k as f64 / parts as f64;
            let (a, b, c, d) = (g(i - 1), g(i), g(i + 1), g(i + 2));
            out.push(b + (c - a + (a * 2.0 - b * 5.0 + c * 4.0 - d + ((b - c) * 3.0 + d - a) * t) * t) * 0.5 * t);
        }
    }
    out.push(p[p.len() - 1]);
    out
}

/// A screw with a round head and a hexagon socket. The head stands on z = 0, the thread goes down.
pub fn screw(d: f64, long: f64) -> Mesh {
    let (r, h) = (d * 0.86, d);
    let hex: Vec<P2> = circle(0.0, 0.0, d * 0.48, 6);
    let mut m = extrude(&circle(0.0, 0.0, r, 24), &[hex], h * 0.6, 0.0, 0.0).up(h * 0.4 - 1e-5);
    m.add(&disc(r, 0.0, h * 0.4, d * 0.04, 24), &Pose::identity());
    m.add(&lathe(&[[r * 0.97, h * 0.99], [r - d * 0.1, h * 1.06], [d * 0.5, h * 1.06], [d * 0.5, h * 0.99]], 24), &Pose::identity());
    // Rings instead of a spiral, too small to tell the difference.
    let turns = (long / (d * 0.18)) as usize;
    let mut line = vec![[0.0, 0.0]];
    for i in 0..turns {
        let z = -(i as f64) * d * 0.18;
        line.push([d * 0.5, z - d * 0.04]);
        line.push([d * 0.41, z - d * 0.13]);
    }
    line.push([0.0, -long]);
    m.add(&lathe(&line, 14), &Pose::identity());
    m
}

pub fn nut(d: f64) -> Mesh {
    extrude(&circle(0.0, 0.0, d * 1.0, 6), &[circle(0.0, 0.0, d * 0.5, 18)], d * 0.8, d * 0.06, 0.0)
}

/// Points where a distance field is zero become triangles (surface nets). `cell` is the fineness.
pub fn melt(low: V3, high: V3, cell: f64, field: impl Fn(V3) -> f64 + Sync) -> Mesh {
    let n = ((high - low) / cell).map(|v| v.ceil() as usize + 1);
    let at = |x: usize, y: usize, z: usize| low + V3::new(x as f64, y as f64, z as f64) * cell;
    let (nx, ny, nz) = (n.x, n.y, n.z);
    let d: Vec<f32> = (0..nz).into_par_iter().flat_map_iter(|z| (0..ny).flat_map(move |y| (0..nx).map(move |x| (x, y, z)))).map(|(x, y, z)| field(at(x, y, z)) as f32).collect();
    let id = |x: usize, y: usize, z: usize| (z * ny + y) * nx + x;
    let slices: Vec<Vec<(usize, V3)>> = (0..nz - 1)
        .into_par_iter()
        .map(|z| {
            let mut out = Vec::new();
            for y in 0..ny - 1 {
                for x in 0..nx - 1 {
                    let c: [f64; 8] = std::array::from_fn(|i| d[id(x + (i & 1), y + (i >> 1 & 1), z + (i >> 2))].into());
                    let inside = c.iter().filter(|v| **v < 0.0).count();
                    if inside == 0 || inside == 8 {
                        continue;
                    }
                    let (mut sum, mut count) = (V3::zeros(), 0.0);
                    for i in 0..8usize {
                        for b in [1usize, 2, 4] {
                            let j = i | b;
                            if j != i && (c[i] < 0.0) != (c[j] < 0.0) {
                                let t = c[i] / (c[i] - c[j]);
                                let p = |i: usize| V3::new((i & 1) as f64, (i >> 1 & 1) as f64, (i >> 2) as f64);
                                sum += p(i) + (p(j) - p(i)) * t;
                                count += 1.0;
                            }
                        }
                    }
                    out.push((id(x, y, z), at(x, y, z) + sum / count * cell));
                }
            }
            out
        })
        .collect();
    let flat: Vec<(usize, V3)> = slices.into_iter().flatten().collect();
    let e = cell * 0.25;
    let slope = |p: V3| V3::new(field(p + V3::x() * e) - field(p - V3::x() * e), field(p + V3::y() * e) - field(p - V3::y() * e), field(p + V3::z() * e) - field(p - V3::z() * e)) / (2.0 * e);
    let fine: Vec<(V3, V3)> = flat
        .par_iter()
        .map(|(_, p)| {
            let mut p = *p;
            for _ in 0..2 {
                let g = slope(p);
                let l = g.norm_squared().max(0.05);
                let step = g * (field(p) / l);
                p -= if step.norm() > cell * 0.5 { step.normalize() * cell * 0.5 } else { step };
            }
            (p, slope(p).try_normalize(1e-9).unwrap_or(V3::z()))
        })
        .collect();
    let mut number = vec![u32::MAX; nx * ny * nz];
    let mut out = Mesh::default();
    for ((i, _), (p, m)) in flat.iter().zip(&fine) {
        number[*i] = out.point(*p, *m);
    }
    for z in 1..nz - 1 {
        for y in 1..ny - 1 {
            for x in 1..nx - 1 {
                let here = d[id(x, y, z)] < 0.0;
                let mut face = |other: bool, q: [usize; 4]| {
                    if here == other {
                        return;
                    }
                    let [a, b, c, e] = q.map(|i| number[i]);
                    if here { out.index.extend([a, b, c, a, c, e]) } else { out.index.extend([a, c, b, a, e, c]) }
                };
                if x + 1 < nx - 1 {
                    face(d[id(x + 1, y, z)] < 0.0, [id(x, y - 1, z - 1), id(x, y, z - 1), id(x, y, z), id(x, y - 1, z)]);
                }
                if y + 1 < ny - 1 {
                    face(d[id(x, y + 1, z)] < 0.0, [id(x - 1, y, z - 1), id(x - 1, y, z), id(x, y, z), id(x, y, z - 1)]);
                }
                if z + 1 < nz - 1 {
                    face(d[id(x, y, z + 1)] < 0.0, [id(x - 1, y - 1, z), id(x, y - 1, z), id(x, y, z), id(x - 1, y, z)]);
                }
            }
        }
    }
    out
}

/// Distance fields and how to join them.
pub mod field {
    use super::V3;

    pub fn capsule(p: V3, a: V3, b: V3, ra: f64, rb: f64) -> f64 {
        let (pa, ba) = (p - a, b - a);
        let h = (pa.dot(&ba) / ba.norm_squared()).clamp(0.0, 1.0);
        (pa - ba * h).norm() - (ra + (rb - ra) * h)
    }
    /// Half sizes, with round edges inside of them.
    pub fn block(p: V3, s: V3, round: f64) -> f64 {
        let q = p.abs() - s.map(|v| v - round);
        q.map(|v| v.max(0.0)).norm() + q.max().min(0.0) - round
    }
    /// Around z, from `-h` to `h`.
    pub fn can(p: V3, r: f64, h: f64, round: f64) -> f64 {
        let (x, y) = (p.xy().norm() - r + round, p.z.abs() - h + round);
        x.max(0.0).hypot(y.max(0.0)) + x.max(y).min(0.0) - round
    }
    /// The same around y.
    pub fn can_y(p: V3, r: f64, h: f64, round: f64) -> f64 {
        can(V3::new(p.x, p.z, p.y), r, h, round)
    }
    pub fn join(a: f64, b: f64, soft: f64) -> f64 {
        let h = (soft - (a - b).abs()).max(0.0) / soft;
        a.min(b) - h * h * soft * 0.25
    }
    pub fn cut(a: f64, b: f64, soft: f64) -> f64 {
        -join(-a, b, soft)
    }
}

/// Points z towards `d`.
pub fn towards(d: V3) -> M3 {
    let z = d.normalize();
    let x = if z.x.abs() > 0.9 { V3::y() } else { V3::x() };
    let y = z.cross(&x).normalize();
    M3::from_columns(&[y.cross(&z), y, z])
}

pub fn put(d: V3, t: V3) -> Pose {
    Pose { r: towards(d), t }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn close(m: &Mesh, want: f64) {
        assert!((m.volume() / want - 1.0).abs() < 0.03, "{} instead of {want}", m.volume());
    }

    #[test]
    fn volumes_are_right_and_all_faces_look_outwards() {
        close(&disc(0.02, 0.0, 0.03, 0.0001, 64), PI * 0.0004 * 0.03);
        close(&ring(0.01, 0.02, 0.0, 0.03, 0.0001, 64), PI * 0.0003 * 0.03);
        close(&ball(0.02, 48), 4.0 / 3.0 * PI * 8e-6);
        close(&brick(0.02, 0.03, 0.04, 0.0, 0.0), 24e-6);
        close(&extrude(&slab(0.04, 0.04, 0.001), &[circle(0.0, 0.0, 0.01, 40), circle(0.014, 0.014, 0.002, 12)], 0.01, 0.0, 0.0), (0.0016 - PI * 1e-4 - PI * 4e-6) * 0.01);
        close(&tube(&[V3::zeros(), V3::new(0.0, 0.0, 0.1)], 0.01, 40, false), PI * 1e-5);
        close(&melt(V3::repeat(-0.03), V3::repeat(0.03), 0.0015, |p| p.norm() - 0.02), 4.0 / 3.0 * PI * 8e-6);
    }

    #[test]
    fn gears_mesh_without_cutting_into_each_other() {
        // Sun 12, planet 24, ring 60, as in the drives.
        let inside = |v: &[P2], p: P2| {
            let mut odd = false;
            for i in 0..v.len() {
                let (a, b) = (v[i], v[(i + 1) % v.len()]);
                if (a[1] > p[1]) != (b[1] > p[1]) && p[0] < (b[0] - a[0]) * (p[1] - a[1]) / (b[1] - a[1]) + a[0] {
                    odd = !odd;
                }
            }
            odd
        };
        let (sun, planet, ring) = (teeth(1.0, 12, false), teeth(1.0, 24, false), teeth(1.0, 60, true));
        for turn in [0.0, 0.03, 0.09, 0.2] {
            // The carrier stands still and the sun turns.
            let (s, c) = (PI / 24.0 - turn * 0.5).sin_cos();
            let planet: Vec<P2> = planet.iter().map(|p| [c * p[0] - s * p[1] + 18.0, s * p[0] + c * p[1]]).collect();
            let (s, c) = turn.sin_cos();
            let sun: Vec<P2> = sun.iter().map(|p| [c * p[0] - s * p[1], s * p[0] + c * p[1]]).collect();
            let (s, c) = (-turn * 0.5 * 24.0 / 60.0).sin_cos();
            let ring: Vec<P2> = ring.iter().map(|p| [c * p[0] - s * p[1], s * p[0] + c * p[1]]).collect();
            let bad = planet.iter().filter(|p| inside(&sun, **p)).count() + sun.iter().filter(|p| inside(&planet, **p)).count();
            assert!(bad <= 2, "sun and planet at {turn}: {bad}");
            let bad = planet.iter().filter(|p| !inside(&ring, **p)).count();
            assert!(bad <= 6, "planet and ring at {turn}: {bad}");
        }
    }
}
