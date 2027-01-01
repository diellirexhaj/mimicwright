//! The MW-6: an arm that exists only here, down to its last screw.
//!
//! Its joints, lengths and gear ratios are the ones that the planner and the simulation use. The motors
//! turn 36 times for one turn of a joint, and every wheel in between turns as fast as its teeth say.

use crate::mesh::*;
use crate::parts::{Cut, Frame, Group, Link, Loop, Mat, Shop, turned};
use mimicwright_core::arm::{FOREARM, SHOULDER, TOOL, TURNTABLE, UPPER, WRIST};
use mimicwright_core::math::{M3, Pose, Rng, V3, exp};
use std::f64::consts::{FRAC_PI_2, PI, TAU};

const RING: usize = 60;
const SUN: usize = 12;
const PLANET: usize = 24;
/// One turn of a stage needs this many turns of its sun.
pub const STAGE: f64 = 1.0 + RING as f64 / SUN as f64;

fn at(x: f64, y: f64, z: f64) -> Pose {
    Pose::shift(V3::new(x, y, z))
}
fn round(r: f64, a: f64, z: f64) -> Pose {
    turned(a) * at(r, 0.0, z)
}

/// A place in the arm where a drive sits.
struct Seat {
    /// Fixed part of the joint
    frame: Frame,
    /// Back of the drive, its z points to the output
    place: Pose,
    joint: u8,
    /// Turns of the output for one turn of the joint
    ratio: f64,
    r: f64,
    long: f64,
    /// How far it spreads in the exploded view, and from which height it counts
    spread: f64,
    pivot: f64,
    /// Middle of the opened piece
    open: f32,
    accent: Mat,
}

struct Kit<'a> {
    s: &'a mut Shop,
    seat: Seat,
    tag: String,
}

impl Kit<'_> {
    fn burst(&self, z: f64) -> V3 {
        self.seat.place.r * V3::z() * ((z / self.seat.long - self.seat.pivot) * self.seat.spread)
    }
    fn put(&mut self, name: &'static str, group: Group, key: &str, make: impl FnOnce() -> Mesh, mat: Mat, turn: f64, more: &[Link], z: f64) -> &mut crate::parts::Part {
        let mesh = self.s.mesh(format!("{} {key}", self.tag), make);
        let mut links = vec![Link::Fix(self.seat.place)];
        if turn != 0.0 {
            links.push(Link::Turn(self.seat.joint, turn * self.seat.ratio, 0.0));
        }
        links.extend(more);
        let burst = self.burst(z);
        self.s.part(name, group, mesh, mat, self.seat.frame, links, burst)
    }

    /// Balls between two rings. `turn` is how fast the inner one turns.
    fn bearing(&mut self, inner: f64, outer: f64, z: f64, w: f64, turn: f64) {
        let mid = (inner + outer) / 2.0;
        let b = ((outer - inner) * 0.27).min(w * 0.42);
        let key = format!("{:.1} {:.1} {:.1}", inner * 1e4, outer * 1e4, w * 1e4);
        // Rings from `a` to `c`; the side that looks at the balls has a groove for them.
        let race = |a: f64, c: f64, outside: bool| {
            let q = b * 1.04;
            let edge = if outside { a - mid } else { mid - c };
            let high = (q * q - edge * edge).max(0.0).sqrt();
            let arc: Vec<P2> = (0..=10).map(|i| (i as f64 / 5.0 - 1.0) * high).map(|z| ((q * q - z * z).max(0.0).sqrt(), w / 2.0 + z)).map(|(d, z)| [if outside { mid + d } else { mid - d }, z]).collect();
            let v: Vec<P2> = if outside { [vec![[a, 0.0], [c, 0.0], [c, w], [a, w]], arc.into_iter().rev().collect()].concat() } else { [vec![[a, 0.0], [c, 0.0]], arc, vec![[c, w], [a, w]]].concat() };
            lathe(&v, 72)
        };
        let gap = b * 0.55;
        self.put("inner race", Group::Bearings, &format!("inner {key}"), || race(inner, mid - gap, false), Mat::Chrome, turn, &[Link::Fix(at(0.0, 0.0, z))], z);
        self.put("outer race", Group::Bearings, &format!("outer {key}"), || race(mid + gap, outer, true), Mat::Chrome, 0.0, &[Link::Fix(at(0.0, 0.0, z))], z);
        let n = ((TAU * mid / (b * 2.35)) as usize).max(6);
        self.put("ball cage", Group::Bearings, &format!("cage {key}"), || ring(mid - gap * 0.55, mid + gap * 0.55, w * 0.32, w * 0.68, 0.0001, 60), Mat::Brass, turn * 0.42, &[Link::Fix(at(0.0, 0.0, z))], z);
        for i in 0..n {
            self.put("bearing ball", Group::Bearings, &format!("ball {:.0}", b * 1e6), || ball(b, 16), Mat::Chrome, turn * 0.42, &[Link::Fix(round(mid, i as f64 * TAU / n as f64, z + w / 2.0))], z);
        }
    }

    fn screws(&mut self, r: f64, n: usize, z: f64, d: f64, long: f64, turn: f64, phase: f64, out: f64) {
        for i in 0..n {
            let a = phase + i as f64 * TAU / n as f64;
            let flip = if out < 0.0 { Pose { r: exp(V3::x() * PI), t: V3::zeros() } } else { Pose::identity() };
            let p = self.put("screw", Group::Screws, &format!("screw {:.0} {:.0}", d * 1e5, long * 1e5), || screw(d, long), Mat::Steel, turn, &[Link::Fix(round(r, a, z) * flip * turned(a * 3.0))], z);
            p.burst += p.burst.try_normalize(1e-9).unwrap_or(V3::z()) * 0.028;
        }
    }

    fn drive(&mut self) {
        let Seat { r, long: l, open, accent, .. } = self.seat;
        let wall = r * 0.075;
        let inner = r - wall;
        let cake = Cut::Wedge(open, 1.18);
        let zz = |f: f64| f * l;
        // Housing with cooling fins around the motor.
        let fins = move || {
            let mut v = vec![[inner, zz(0.09)], [r, zz(0.09)], [r, zz(0.20)]];
            let n = 9;
            for i in 0..n {
                let (a, b) = (zz(0.20 + 0.36 * i as f64 / n as f64), zz(0.20 + 0.36 * (i as f64 + 0.5) / n as f64));
                let c = zz(0.20 + 0.36 * (i + 1) as f64 / n as f64);
                v.extend([[r, a], [r, b], [r - wall * 0.55, b + (c - b) * 0.15], [r - wall * 0.55, c - (c - b) * 0.15]]);
            }
            v.extend([[r, zz(0.56)], [r, zz(0.965)], [r - 0.0008, zz(0.97)], [inner, zz(0.97)]]);
            lathe(&v, 96)
        };
        self.put("motor housing", Group::Shells, "housing", fins, Mat::Dark, 0.0, &[], l * 0.40).cut = cake;
        self.put("coloured ring", Group::Shells, "accent", || ring(r - 0.0002, r + 0.0011, zz(0.60), zz(0.655), 0.0004, 96), accent, 0.0, &[], l * 0.40).cut = cake;
        self.put("rear cap", Group::Shells, "cap", || lathe(&[[0.0, zz(0.012)], [r * 0.30, zz(0.012)], [r * 0.34, 0.0], [r * 0.80, 0.0], [r, zz(0.05)], [r, zz(0.088)], [r * 0.90, zz(0.088)], [r * 0.90, zz(0.075)], [r * 0.12, zz(0.06)], [0.0, zz(0.06)]], 96), Mat::Dark, 0.0, &[], -l * 0.30).cut = cake;
        self.screws(r * 0.87, 6, zz(0.020), r * 0.05, zz(0.10), 0.0, 0.3, -1.0);
        // Encoder: a magnet on the shaft, and a board with its chip.
        self.put("encoder board", Group::Electronics, "board", || extrude(&circle(0.0, 0.0, r * 0.82, 60), &[circle(0.0, 0.0, r * 0.10, 20), circle(r * 0.7, 0.0, r * 0.05, 12), circle(-r * 0.7, 0.0, r * 0.05, 12)], 0.0012, 0.0, 0.0), Mat::Board, 0.0, &[Link::Fix(at(0.0, 0.0, zz(0.115)))], -l * 0.12);
        let mut rng = Rng::new(self.seat.joint as u64 + 9);
        for i in 0..11 {
            let a = i as f64 / 11.0 * TAU + 0.35;
            let big = i % 4 == 0;
            let s = r * if big { 0.17 } else { rng.range(0.05, 0.10) };
            let key = if big { "chip".into() } else { format!("part {i}") };
            let mat = if big { Mat::Chip } else { [Mat::Chip, Mat::Brass, Mat::White, Mat::Tin][i % 4] };
            self.put(if big { "encoder chip" } else { "small component" }, Group::Electronics, &key, || brick(s, s * 0.8, if big { 0.0013 } else { 0.0009 }, s * 0.04, 0.0001), mat, 0.0, &[Link::Fix(round(r * if big { 0.36 } else { 0.58 }, a, zz(0.115) - 0.0014))], -l * 0.12);
        }
        self.put("encoder magnet", Group::Electronics, "magnet", || disc(r * 0.085, 0.0, 0.0024, 0.0002, 30), Mat::MagnetN, STAGE * STAGE, &[Link::Fix(at(0.0, 0.0, zz(0.135)))], -l * 0.02);
        self.bearing(r * 0.13, r * 0.34, zz(0.165), zz(0.055), STAGE * STAGE);
        self.put("bearing seat", Group::Shells, "seat", || ring(r * 0.345, inner * 0.995, zz(0.170), zz(0.212), 0.0004, 72), Mat::Aluminium, 0.0, &[], l * 0.12).cut = cake;
        // Stator: single sheets of steel, and a copper coil around every tooth.
        let (outer, bore) = (inner * 0.985, r * 0.50);
        let sheet = move || {
            let mut hole = Vec::new();
            for t in 0..12 {
                let m = t as f64 * TAU / 12.0;
                let mut go = |rr: f64, a: f64| hole.push([rr * (m + a).cos(), rr * (m + a).sin()]);
                let neck = 0.075;
                go(outer * 0.86, -neck * 0.60);
                go(bore * 1.13, -neck * 1.15);
                go(bore * 1.06, -0.225);
                for k in 0..=4 {
                    go(bore, -0.215 + 0.43 * k as f64 / 4.0);
                }
                go(bore * 1.06, 0.225);
                go(bore * 1.13, neck * 1.15);
                go(outer * 0.86, neck * 0.60);
                go(outer * 0.87, TAU / 24.0);
            }
            extrude(&circle(0.0, 0.0, outer, 96), &[hole], zz(0.27) / 14.0 * 0.86, 0.0, 0.0)
        };
        for i in 0..14 {
            let z = zz(0.265 + 0.27 * i as f64 / 14.0);
            self.put("stator sheet", Group::Motors, "sheet", sheet, Mat::Lamination, 0.0, &[Link::Fix(at(0.0, 0.0, z))], l * 0.30 + (i as f64 - 6.5) * l * 0.018);
        }
        let coil = move || {
            let mut m = Mesh::default();
            let wire = r * 0.0125;
            for layer in 0..3 {
                let turns = 9 - layer;
                for k in 0..turns {
                    let rr = bore * 1.17 + (outer * 0.83 - bore * 1.17) * (k as f64 + 0.5 + layer as f64 * 0.5) / 9.0;
                    let grow = wire * 1.85 * layer as f64;
                    let (w, h) = (rr * 0.075 + wire * 1.3 + grow, zz(0.135) + wire * 1.4 + grow);
                    let path: Vec<V3> = slab(2.0 * w, 2.0 * h, w * 0.55).into_iter().map(|p| V3::new(rr, p[0], zz(0.40) + p[1])).collect();
                    m.add(&tube(&path, wire, 5, true), &Pose::identity());
                }
            }
            m
        };
        for i in 0..12 {
            self.put("copper coil", Group::Motors, "coil", coil, Mat::Copper, 0.0, &[Link::Fix(turned(i as f64 * TAU / 12.0))], l * 0.30);
        }
        // Rotor with magnets that point in and out in turn.
        let fast = STAGE * STAGE;
        self.put("rotor core", Group::Motors, "rotor", || ring(r * 0.13, r * 0.405, zz(0.27), zz(0.53), 0.0004, 60), Mat::Lamination, fast, &[], l * 0.62);
        for i in 0..14 {
            let mag = || {
                let v: Vec<P2> = (0..=6).map(|k| (k as f64 / 6.0 - 0.5) * TAU / 14.0 * 0.88).map(|a| [r * 0.478 * a.cos(), r * 0.478 * a.sin()]).chain((0..=6).rev().map(|k| (k as f64 / 6.0 - 0.5) * TAU / 14.0 * 0.88).map(|a| [r * 0.408 * a.cos(), r * 0.408 * a.sin()])).collect();
                extrude(&v, &[], zz(0.25), 0.0003, 0.0).up(zz(0.275))
            };
            self.put("rotor magnet", Group::Motors, "magnets", mag, if i % 2 == 0 { Mat::MagnetN } else { Mat::MagnetS }, fast, &[Link::Fix(turned(i as f64 * TAU / 14.0))], l * 0.62);
        }
        self.put("motor shaft", Group::Motors, "shaft", || lathe(&[[0.0, zz(0.13)], [r * 0.10, zz(0.13)], [r * 0.128, zz(0.145)], [r * 0.128, zz(0.60)], [r * 0.10, zz(0.61)], [r * 0.10, zz(0.735)], [0.0, zz(0.735)]], 36), Mat::Steel, fast, &[], l * 0.62);
        self.put("middle plate", Group::Shells, "plate", || ring(r * 0.30, inner * 0.99, zz(0.575), zz(0.612), 0.0005, 72), Mat::Aluminium, 0.0, &[], l * 0.80).cut = cake;
        self.bearing(r * 0.129, r * 0.298, zz(0.572), zz(0.045), fast);
        // Two planet stages that share one ring gear.
        let module = inner * 2.0 / (RING as f64 + 5.6);
        let pitch = module * RING as f64 / 2.0;
        self.put("ring gear", Group::Gears, "ring gear", || extrude(&circle(0.0, 0.0, inner * 0.992, 120), &[teeth(module, RING, true)], zz(0.255), 0.0, 0.0).up(zz(0.625)), Mat::Steel, 0.0, &[], l * 1.05).cut = cake;
        let orbit = module * (SUN + PLANET) as f64 / 2.0;
        for stage in 0..2 {
            let (z, w) = ([zz(0.645), zz(0.765)][stage], zz(0.085));
            let spin = [STAGE, 1.0][stage];
            let away = [l * 1.24, l * 1.55][stage];
            let count = [3, 4][stage];
            let sun = || extrude(&teeth(module, SUN, false), &[], w, module * 0.12, 0.0);
            self.put("sun gear", Group::Gears, "sun", sun, Mat::Brass, spin * STAGE, &[Link::Fix(at(0.0, 0.0, z))], away - l * 0.10);
            for i in 0..count {
                let a = i as f64 * TAU / count as f64;
                let wheel = || {
                    let holes: Vec<Vec<P2>> = std::iter::once(circle(0.0, 0.0, module * 4.0, 30)).chain((0..5).map(|k| k as f64 * TAU / 5.0).map(|b| circle(module * 7.4 * b.cos(), module * 7.4 * b.sin(), module * 1.7, 14))).collect();
                    extrude(&teeth(module, PLANET, false), &holes, w, module * 0.12, 0.0)
                };
                let ratio = RING as f64 / PLANET as f64;
                let more = [Link::Fix(round(orbit, a, z)), Link::Turn(self.seat.joint, -spin * ratio * self.seat.ratio, PI / PLANET as f64 - a * ratio)];
                self.put("planet gear", Group::Gears, "planet", wheel, Mat::Brass, spin, &more, away);
                self.put("planet pin", Group::Gears, "pin", || disc(module * 2.5, -zz(0.012), w + zz(0.02), 0.0003, 24), Mat::Chrome, spin, &[Link::Fix(round(orbit, a, z))], away + l * 0.05);
                for k in 0..10 {
                    let b = k as f64 * TAU / 10.0;
                    self.put("needle roller", Group::Bearings, "needle", || disc(module * 0.70, zz(0.004), w - zz(0.004), 0.0002, 10), Mat::Chrome, spin, &[Link::Fix(round(orbit, a, z) * round(module * 3.25, b, 0.0))], away);
                }
            }
            let n = count;
            let carrier = move || {
                let star: Vec<P2> = (0..90).map(|k| k as f64 * TAU / 90.0).map(|a| ((a * n as f64).cos() * 0.5 + 0.5, a)).map(|(t, a)| (module * (8.5 + 13.5 * t.powf(0.6)), a)).map(|(q, a)| [q * a.cos(), q * a.sin()]).collect();
                extrude(&star, &[circle(0.0, 0.0, module * 3.0, 24)], zz(0.02), 0.0004, 0.0).up(z + w + zz(0.005))
            };
            self.put("planet carrier", Group::Gears, ["carrier 1", "carrier 2"][stage], carrier, Mat::Aluminium, spin, &[], away + l * 0.13);
        }
        let _ = pitch;
        self.bearing(r * 0.66, inner * 0.99, zz(0.892), zz(0.066), 1.0);
        self.put("output flange", Group::Gears, "flange", || extrude(&circle(0.0, 0.0, r * 0.655, 80), &std::iter::once(circle(0.0, 0.0, r * 0.16, 30)).chain((0..8).map(|i| i as f64 * TAU / 8.0 + 0.39).map(|a| circle(r * 0.48 * a.cos(), r * 0.48 * a.sin(), r * 0.035, 12))).collect::<Vec<_>>(), zz(0.115), 0.0006, 0.0).up(zz(0.89)), Mat::Aluminium, 1.0, &[], l * 1.95);
        self.screws(r * 0.48, 8, zz(1.004), r * 0.045, zz(0.09), 1.0, 0.0, 1.0);
        self.screws(r * 0.925, 12, zz(0.97), r * 0.035, zz(0.06), 0.0, 0.1, 1.0);
        // Three thick wires out of the back.
        for (i, m) in [Mat::Red, Mat::Yellow, Mat::Blue].into_iter().enumerate() {
            let a = open as f64 + PI + (i as f64 - 1.0) * 0.16;
            let wire = move || {
                let p = |q: f64, z: f64| V3::new(q * a.cos(), q * a.sin(), z);
                tube(&curve(&[p(r * 0.66, zz(0.27)), p(r * 0.70, zz(0.22)), p(r * 0.60, zz(0.16)), p(r * 0.72, zz(0.128))], 7), r * 0.028, 8, false)
            };
            self.put("phase wire", Group::Motors, ["wire 0", "wire 1", "wire 2"][i], wire, m, 0.0, &[], l * 0.05);
        }
    }
}

fn drive(s: &mut Shop, tag: &str, seat: Seat) {
    Kit { s, seat, tag: tag.into() }.drive();
}

/// A plate in the plane of x and z, `y0` to `y0 + thick`.
fn cheek(outline: &[P2], holes: &[Vec<P2>], y0: f64, thick: f64, edge: f64) -> Mesh {
    // x stays x, the y of the drawing becomes z, and the height of the pull goes along -y.
    let p = Pose { r: M3::new(1.0, 0.0, 0.0, 0.0, 0.0, -1.0, 0.0, 1.0, 0.0), t: V3::new(0.0, y0 + thick, 0.0) };
    extrude(outline, holes, thick, edge, 0.0).moved(&p)
}

/// The convex outline around circles.
fn hull(circles: &[(f64, f64, f64)]) -> Vec<P2> {
    let mut p: Vec<P2> = circles.iter().flat_map(|(x, y, r)| circle(*x, *y, *r, 72)).collect();
    p.sort_by(|a, b| a[0].total_cmp(&b[0]).then(a[1].total_cmp(&b[1])));
    let cross = |o: P2, a: P2, b: P2| (a[0] - o[0]) * (b[1] - o[1]) - (a[1] - o[1]) * (b[0] - o[0]);
    let half = |it: &mut dyn Iterator<Item = P2>| {
        let mut h: Vec<P2> = Vec::new();
        for q in it {
            while h.len() > 1 && cross(h[h.len() - 2], h[h.len() - 1], q) <= 1e-12 {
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

/// A small circuit board with parts on it, standing on z = 0.
pub fn board(s: &mut Shop, key: &str, w: f64, d: f64, seed: u64, frame: Frame, place: Pose, burst: V3) {
    let mut rng = Rng::new(seed);
    let g = Group::Electronics;
    let holes: Vec<Vec<P2>> = [(-1.0, -1.0), (1.0, -1.0), (-1.0, 1.0), (1.0, 1.0)].iter().map(|(x, y)| circle(x * (w / 2.0 - 0.0025), y * (d / 2.0 - 0.0025), 0.0012, 14)).collect();
    let m = s.mesh(format!("board {key}"), || extrude(&slab(w, d, 0.002), &holes, 0.0015, 0.0, 0.0));
    s.part("circuit board", g, m, Mat::Board, frame, vec![Link::Fix(place)], burst);
    for (x, y) in [(-1.0, -1.0), (1.0, -1.0), (-1.0, 1.0), (1.0, 1.0)] {
        let m = s.mesh("board screw", || screw(0.002, 0.006));
        s.part("screw", Group::Screws, m, Mat::Steel, frame, vec![Link::Fix(place * at(x * (w / 2.0 - 0.0025), y * (d / 2.0 - 0.0025), 0.0015))], burst * 1.5);
    }
    let mut used: Vec<[f64; 4]> = Vec::new();
    let mut tries = 0;
    let mut n = 0;
    while n < 26 && tries < 500 {
        tries += 1;
        let kind = if n < 2 { 0 } else if n < 5 { 1 } else if n < 8 { 2 } else { 3 };
        let (a, b, h) = match kind {
            0 => (0.0085, 0.0085, 0.0014),
            1 => (0.0062, 0.0062, 0.0085),
            2 => (0.0100, 0.0042, 0.0060),
            _ => (0.0024, 0.0013, 0.0008),
        };
        if a > w - 0.008 || b > d - 0.006 {
            n += 1;
            continue;
        }
        let (x, y) = (rng.range(-(w - a) / 2.0 + 0.002, (w - a) / 2.0 - 0.002), rng.range(-(d - b) / 2.0 + 0.002, (d - b) / 2.0 - 0.002));
        if used.iter().any(|u| (u[0] - x).abs() < (u[2] + a) / 2.0 + 0.0008 && (u[1] - y).abs() < (u[3] + b) / 2.0 + 0.0008) || (x.abs() > w / 2.0 - 0.007 && y.abs() > d / 2.0 - 0.007) {
            continue;
        }
        used.push([x, y, a, b]);
        n += 1;
        let p = vec![Link::Fix(place * at(x, y, 0.0015))];
        match kind {
            0 => {
                let m = s.mesh("chip", || brick(a * 0.86, b * 0.86, h, 0.0002, 0.00015));
                s.part("processor", g, m, Mat::Chip, frame, p.clone(), burst);
                let m = s.mesh("chip legs", || {
                    let mut m = Mesh::default();
                    for side in 0..4 {
                        for k in 0..9 {
                            let q = turned(side as f64 * FRAC_PI_2) * at((k as f64 - 4.0) * 0.0008, a * 0.45, 0.0);
                            m.add(&brick(0.0003, 0.0011, 0.0005, 0.0, 0.0), &q);
                        }
                    }
                    m
                });
                s.part("chip legs", g, m, Mat::Tin, frame, p, burst);
            }
            1 => {
                let m = s.mesh("capacitor", || disc(a / 2.0, 0.0006, h, 0.0005, 28));
                s.part("capacitor", g, m, Mat::Aluminium, frame, p.clone(), burst);
                let m = s.mesh("capacitor foot", || brick(a * 1.02, a * 1.02, 0.0012, 0.0006, 0.0001));
                s.part("capacitor", g, m, Mat::Chip, frame, p, burst);
            }
            2 => {
                let m = s.mesh("socket", || extrude(&slab(a, b, 0.0004), &[slab(a * 0.86, b * 0.7, 0.0002)], h, 0.0001, 0.0));
                s.part("socket", g, m, Mat::White, frame, p.clone(), burst);
                let m = s.mesh("pins", || (0..4).fold(Mesh::default(), |m, i| m.with(&brick(0.0006, 0.0006, h * 0.8, 0.0, 0.0), &at((i as f64 - 1.5) * 0.0021, 0.0, 0.0))));
                s.part("pins", g, m, Mat::Gold, frame, p, burst);
            }
            _ => {
                let m = s.mesh("resistor", || brick(a * 0.6, b, h, 0.0, 0.0001));
                s.part("resistor", g, m, if n % 3 == 0 { Mat::Brass } else { Mat::Chip }, frame, p.clone(), burst);
                let m = s.mesh("resistor ends", || brick(a, b * 0.94, h * 0.92, 0.0, 0.0001));
                s.part("resistor", g, m, Mat::Tin, frame, p, burst);
            }
        }
    }
}

/// A bevel gear whose cone points to z = `apex`.
fn bevel(module: f64, count: usize, width: f64, apex: f64, bore: f64) -> Mesh {
    let mut m = extrude(&teeth(module, count, false), &[circle(0.0, 0.0, bore, 24)], width, 0.0, 0.0);
    for p in &mut m.at {
        let k = 1.0 - p[2] as f64 / apex;
        if (p[0] as f64).hypot(p[1] as f64) > bore * 1.05 {
            p[0] = (p[0] as f64 * k) as f32;
            p[1] = (p[1] as f64 * k) as f32;
        }
    }
    m
}

/// A cable between two links that bends as they move.
#[derive(Clone, Copy, Debug)]
pub struct Cable {
    pub from: (Frame, V3, V3),
    pub to: (Frame, V3, V3),
    pub r: f64,
    pub mat: Mat,
    pub burst: [V3; 2],
}

pub fn robot(s: &mut Shop) -> Vec<Cable> {
    let (sh, sc) = (Group::Shells, Group::Screws);
    let front = -FRAC_PI_2 as f32;
    let z0 = V3::z();
    let y_axis = Pose { r: exp(V3::x() * -FRAC_PI_2), t: V3::zeros() };
    // ---- Foot
    let j0 = Frame::Joint(0);
    let m = s.mesh("foot plate", || {
        let holes: Vec<_> = [(-1.0, -1.0), (1.0, -1.0), (-1.0, 1.0), (1.0, 1.0)].iter().map(|(x, y)| circle(x * 0.078, y * 0.078, 0.0045, 24)).collect();
        extrude(&slab(0.190, 0.190, 0.022), &holes, 0.012, 0.0012, 0.0)
    });
    s.part("foot plate", sh, m, Mat::Aluminium, j0, vec![], z0 * 0.0);
    for (x, y) in [(-1.0, -1.0), (1.0, -1.0), (-1.0, 1.0), (1.0, 1.0)] {
        let m = s.mesh("big screw", || screw(0.008, 0.024));
        s.part("mounting bolt", sc, m, Mat::Steel, j0, vec![Link::Fix(at(x * 0.078, y * 0.078, 0.0136))], z0 * 0.05);
        let m = s.mesh("big washer", || ring(0.0045, 0.0088, 0.0, 0.0015, 0.0003, 36));
        s.part("washer", sc, m, Mat::Chrome, j0, vec![Link::Fix(at(x * 0.078, y * 0.078, 0.012))], z0 * 0.03);
    }
    let m = s.mesh("foot shell", || {
        melt(V3::new(-0.105, -0.085, 0.008), V3::new(0.085, 0.085, 0.112), 0.0016, |p| {
            use field::*;
            let rr = p.xy().norm();
            // A bell that gets wider at the foot.
            let bell = |r: f64, top: f64| (rr - r - 0.016 * (-(p.z - 0.012) / 0.014).exp()).max(p.z - top) * 0.9;
            let mut d = join(bell(0.0655, 0.1085), block(p - V3::new(-0.072, 0.0, 0.036), V3::new(0.028, 0.028, 0.026), 0.006), 0.010);
            d = cut(d, can(p - z0 * 0.05, 0.0605, 0.0565, 0.001), 0.002);
            d = cut(d, block(p - V3::new(-0.070, 0.0, 0.034), V3::new(0.0245, 0.0235, 0.021), 0.002), 0.002);
            d = cut(d, block(p - V3::new(-0.098, 0.0, 0.036), V3::new(0.010, 0.020, 0.016), 0.002), 0.001);
            // Slits for the air, all around but not at the back.
            let a = p.y.atan2(p.x);
            if a.abs() < 2.5 {
                let k = (a / 0.30).round() * 0.30;
                let q = V3::new(p.x * k.cos() + p.y * k.sin() - 0.066, -p.x * k.sin() + p.y * k.cos(), p.z - 0.066);
                d = cut(d, capsule(q, V3::new(0.0, 0.0, -0.018), V3::new(0.0, 0.0, 0.018), 0.0034, 0.0034), 0.002);
            }
            d.max(0.0125 - p.z)
        })
    });
    s.part("foot housing", sh, m, Mat::Shell, j0, vec![], V3::new(0.0, 0.0, 0.0)).cut = Cut::Side([0.0, -1.0, 0.0], 0.004);
    drive(s, "J1", Seat { frame: j0, place: at(0.0, 0.0, 0.0125), joint: 0, ratio: 1.0, r: 0.0580, long: 0.0935, spread: 0.10, pivot: 0.1, open: front, accent: Mat::Accent });
    // Sockets at the back.
    for (i, (y, r)) in [(-0.011, 0.0075), (0.010, 0.0060)].into_iter().enumerate() {
        let p = Pose { r: exp(V3::y() * -FRAC_PI_2), t: V3::new(-0.092, y, 0.036) };
        let m = s.mesh(format!("plug {i}"), || lathe(&[[r * 0.72, 0.0], [r, 0.0], [r, 0.010], [r * 1.25, 0.011], [r * 1.25, 0.014], [r * 0.72, 0.014]], 40));
        s.part("socket", Group::Electronics, m, Mat::Chrome, j0, vec![Link::Fix(p)], V3::x() * -0.05);
        let m = s.mesh(format!("plug pins {i}"), || (0..5).map(|k| k as f64 * TAU / 5.0).fold(disc(r * 0.72, 0.0, 0.003, 0.0001, 30), |m, a| m.with(&disc(0.0006, 0.003, 0.010, 0.0001, 8), &round(r * 0.42, a, 0.0))));
        s.part("socket pins", Group::Electronics, m, Mat::Gold, j0, vec![Link::Fix(p)], V3::x() * -0.05);
    }
    board(s, "foot", 0.040, 0.036, 3, j0, at(-0.0665, 0.0, 0.016), V3::new(-0.10, 0.0, 0.0));

    // ---- Turntable with its two cheeks
    let j1 = Frame::Joint(1);
    let m = s.mesh("turntable", || extrude(&circle(0.0, 0.0, 0.070, 110), &[circle(0.0, 0.0, 0.012, 40)], 0.013, 0.0014, 0.0).up(-0.003));
    s.part("turntable", sh, m, Mat::Shell, j1, vec![], V3::zeros());
    let m = s.mesh("table ring", || ring(0.0698, 0.0716, 0.0005, 0.0055, 0.0006, 110));
    s.part("coloured ring", sh, m, Mat::Accent, j1, vec![], V3::zeros());
    for i in 0..10 {
        let m = s.mesh("m4", || screw(0.004, 0.012));
        s.part("screw", sc, m, Mat::Steel, j1, vec![Link::Fix(round(0.030, i as f64 * TAU / 10.0, 0.010))], z0 * 0.03);
    }
    for side in [-1.0, 1.0] {
        let y = if side < 0.0 { -0.058 } else { 0.046 };
        let m = s.mesh(format!("cheek {side}"), || {
            let bore = if side < 0.0 { 0.0400 } else { 0.0300 };
            let mut line = hull(&[(0.0, SHOULDER, 0.054), (-0.050, 0.014, 0.006), (0.050, 0.014, 0.006)]);
            line.dedup_by(|a, b| (a[0] - b[0]).hypot(a[1] - b[1]) < 1e-5);
            let holes = vec![circle(0.0, SHOULDER, bore, 80), hull(&[(-0.028, 0.024, 0.005), (-0.012, 0.024, 0.005), (-0.012, 0.038, 0.005)]), hull(&[(0.028, 0.024, 0.005), (0.012, 0.024, 0.005), (0.012, 0.038, 0.005)])];
            cheek(&line, &holes, y, 0.012, 0.0014)
        });
        s.part("shoulder cheek", sh, m, Mat::Shell, j1, vec![], V3::y() * side * 0.05);
        let m = s.mesh("cheek foot", || brick(0.104, 0.016, 0.012, 0.004, 0.001));
        s.part("cheek foot", sh, m, Mat::Aluminium, j1, vec![Link::Fix(at(0.0, side * 0.0375, 0.010))], V3::y() * side * 0.05);
        for x in [-0.040, -0.014, 0.014, 0.040] {
            let m = s.mesh("m4", || screw(0.004, 0.012));
            s.part("screw", sc, m, Mat::Steel, j1, vec![Link::Fix(at(x, side * 0.0375, 0.0215))], V3::new(0.0, side * 0.05, 0.03));
        }
    }
    drive(s, "J2", Seat { frame: j1, place: Pose { t: V3::new(0.0, -0.140, SHOULDER), ..y_axis }, joint: 1, ratio: 1.0, r: 0.0530, long: 0.0900, spread: 0.36, pivot: 1.35, open: -0.95, accent: Mat::Accent });
    // The bearing on the other side, with its lid.
    Kit { s, seat: Seat { frame: j1, place: Pose { t: V3::new(0.0, 0.0455, SHOULDER), ..y_axis }, joint: 1, ratio: 1.0, r: 0.03, long: 0.012, spread: 0.02, pivot: -5.0, open: 0.0, accent: Mat::Accent }, tag: "J2b".into() }.bearing(0.017, 0.030, 0.001, 0.0105, 1.0);
    let lid = Pose { t: V3::new(0.0, 0.058, SHOULDER), ..y_axis };
    let m = s.mesh("lid", || lathe(&[[0.0, 0.0], [0.040, 0.0], [0.040, 0.003], [0.036, 0.006], [0.018, 0.008], [0.0, 0.008]], 80));
    s.part("bearing lid", sh, m, Mat::Dark, j1, vec![Link::Fix(lid)], V3::y() * 0.16);
    for i in 0..8 {
        let m = s.mesh("m3", || screw(0.003, 0.010));
        s.part("screw", sc, m, Mat::Steel, j1, vec![Link::Fix(lid * round(0.0345, i as f64 * TAU / 8.0, 0.0062))], V3::y() * 0.20);
    }

    // ---- Upper arm
    let j2 = Frame::Joint(2);
    const DRIVE: f64 = 0.112;
    let m = s.mesh("upper arm", || {
        melt(V3::new(-0.060, -0.049, -0.060), V3::new(0.060, 0.049, UPPER + 0.050), 0.0017, |p| {
            use field::*;
            let t = (p.z / UPPER).clamp(0.0, 1.0);
            let shape = |by: f64| {
                let body = {
                    let q = V3::new(p.x, p.y, p.z - 0.150);
                    let s = V3::new(0.0435 - 0.010 * t, 0.0435 - 0.002 * t, 0.155);
                    block(q, s, 0.014) + by
                };
                let a = can_y(p, 0.0505, 0.0435, 0.004) + by;
                let b = can_y(p - z0 * UPPER, 0.0430, 0.0420, 0.004) + by;
                join(join(a, body, 0.022), b, 0.018)
            };
            let mut d = cut(shape(0.0), shape(0.0036), 0.001);
            // Room for the elbow between two lugs.
            d = cut(d, block(p - V3::new(0.0, 0.0, UPPER + 0.010), V3::new(0.09, 0.0312, 0.056), 0.004), 0.003);
            // Windows in front and at the back, and a row of slots at the sides.
            for (z, h, w) in [(0.190, 0.020, 0.018), (0.243, 0.008, 0.016)] {
                d = cut(d, block(p - V3::new(0.0, 0.0, z), V3::new(w, 0.09, h), 0.008), 0.003);
            }
            d = cut(d, can_y(p - z0 * DRIVE, 0.0355, 0.060, 0.001).max(p.y), 0.002);
            for i in 0..5 {
                let z = 0.085 + i as f64 * 0.032;
                d = cut(d, capsule(V3::new(0.0, p.y, p.z - z), V3::new(0.0, -0.014, 0.0), V3::new(0.0, 0.014, 0.0), 0.0072, 0.0072), 0.003);
            }
            // Bores for shafts.
            d = cut(d, can_y(p, 0.024, 0.09, 0.0), 0.002);
            cut(d, can_y(p - z0 * UPPER, 0.0135, 0.09, 0.0), 0.002)
        })
    });
    s.part("upper arm housing", sh, m, Mat::Shell, j2, vec![], V3::y() * 0.07).cut = Cut::Side([0.0, -1.0, 0.0], 0.012);
    // Shaft and hub at the shoulder.
    let m = s.mesh("shoulder shaft", || lathe(&[[0.010, -0.052], [0.0225, -0.052], [0.0235, -0.048], [0.0235, 0.040], [0.0168, 0.042], [0.0168, 0.056], [0.010, 0.056]], 60));
    s.part("shoulder shaft", Group::Gears, m, Mat::Steel, j2, vec![Link::Fix(y_axis)], V3::y() * 0.02);
    drive(s, "J3", Seat { frame: j2, place: Pose { r: exp(V3::x() * FRAC_PI_2), t: V3::new(0.0, 0.0365, DRIVE) }, joint: 2, ratio: -1.0, r: 0.0345, long: 0.0780, spread: 0.25, pivot: 0.2, open: 0.9, accent: Mat::Brass });
    // Belt from the drive to the elbow.
    const PULLEY: f64 = 0.0262;
    let belt = s.belts.len() as u8;
    let plane = -0.0525;
    let path = Loop { from: V3::new(0.0, plane, DRIVE), to: V3::new(0.0, plane, UPPER), r: PULLEY };
    s.belts.push(path);
    let wheel_teeth = 52;
    let pulley = || {
        let v: Vec<P2> = (0..wheel_teeth).flat_map(|i| [(0.0, 1.0), (0.42, 1.0), (0.5, 0.955), (0.92, 0.955)].map(|(o, k)| ((i as f64 + o) * TAU / wheel_teeth as f64, k * (PULLEY - 0.0004)))).map(|(a, r)| [r * a.cos(), r * a.sin()]).collect();
        let holes: Vec<Vec<P2>> = std::iter::once(circle(0.0, 0.0, 0.0080, 30)).chain((0..6).map(|i| i as f64 * TAU / 6.0).map(|a| circle(0.0165 * a.cos(), 0.0165 * a.sin(), 0.0045, 20))).collect();
        extrude(&v, &holes, 0.0100, 0.0, 0.0).up(-0.0050)
    };
    for (frame, z, turn, out) in [(j2, DRIVE, true, -0.20), (Frame::Joint(3), 0.0, false, -0.12)] {
        let mut links = vec![Link::Fix(Pose { t: V3::new(0.0, plane, z), ..y_axis })];
        if turn {
            links.push(Link::Turn(2, 1.0, 0.0));
        }
        let m = s.mesh("pulley", pulley);
        s.part("belt wheel", Group::Belts, m, Mat::Aluminium, frame, links.clone(), V3::y() * out);
        for side in [-1.0, 1.0] {
            let m = s.mesh("pulley rim", || ring(0.0225, 0.0290, -0.0006, 0.0006, 0.0003, 70));
            let mut l = links.clone();
            l.push(Link::Fix(at(0.0, 0.0, side * 0.0056)));
            s.part("belt wheel rim", Group::Belts, m, Mat::Accent, frame, l, V3::y() * (out + side * 0.012));
        }
        for i in 0..4 {
            let m = s.mesh("m3", || screw(0.003, 0.010));
            let mut l = links.clone();
            l.push(Link::Fix(round(0.0108, i as f64 * TAU / 4.0 + 0.4, -0.0052) * Pose { r: exp(V3::x() * PI), t: V3::zeros() }));
            s.part("screw", sc, m, Mat::Steel, frame, l, V3::y() * (out - 0.04));
        }
    }
    let count = (path.long() / 0.0030).round() as usize;
    let pitch = path.long() / count as f64;
    for i in 0..count {
        let m = s.mesh("belt tooth", || {
            let mut m = brick(pitch * 1.04, 0.0086, 0.0011, 0.0, 0.0);
            m.add(&brick(pitch * 0.42, 0.0086, 0.0013, 0.0002, 0.0).up(-0.0011), &Pose::identity());
            m
        });
        s.part("toothed belt", Group::Belts, m, Mat::Rubber, j2, vec![Link::Belt(2, -PULLEY, i as f64 * pitch, belt)], V3::y() * -0.16);
    }
    // Two rollers keep the belt tight.
    for side in [-1.0, 1.0] {
        let p = Pose { t: V3::new(side * (PULLEY + 0.0105), plane, 0.205), ..y_axis };
        let m = s.mesh("roller", || lathe(&[[0.0032, -0.0050], [0.0096, -0.0050], [0.0096, -0.0044], [0.0086, -0.0042], [0.0086, 0.0042], [0.0096, 0.0044], [0.0096, 0.0050], [0.0032, 0.0050]], 48));
        s.part("belt roller", Group::Belts, m, Mat::Chrome, j2, vec![Link::Fix(p), Link::Turn(2, -side * PULLEY / 0.0086, 0.0)], V3::y() * -0.18);
        let m = s.mesh("roller bolt", || screw(0.0045, 0.020));
        s.part("roller bolt", sc, m, Mat::Steel, j2, vec![Link::Fix(p * Pose { r: exp(V3::x() * PI), t: V3::new(0.0, 0.0, -0.0052) })], V3::y() * -0.24);
    }
    board(s, "arm", 0.044, 0.030, 8, j2, Pose { r: exp(V3::z() * FRAC_PI_2) * exp(V3::x() * FRAC_PI_2), t: V3::new(0.028, 0.0, 0.215) }, V3::new(0.10, 0.0, 0.0));

    // ---- Elbow with the drive that turns the forearm
    let j3 = Frame::Joint(3);
    let m = s.mesh("elbow shaft", || lathe(&[[0.004, -0.064], [0.0078, -0.064], [0.0078, 0.046], [0.004, 0.046]], 40));
    s.part("elbow shaft", Group::Gears, m, Mat::Steel, j3, vec![Link::Fix(y_axis)], V3::y() * 0.10);
    for (i, side) in [-1.0f64, 1.0].into_iter().enumerate() {
        let y = if side < 0.0 { -0.0415 } else { 0.0325 };
        Kit { s, seat: Seat { frame: j2, place: Pose { t: V3::new(0.0, y, UPPER), ..y_axis }, joint: 2, ratio: 1.0, r: 0.02, long: 0.01, spread: 0.02, pivot: side * -5.0, open: 0.0, accent: Mat::Accent }, tag: format!("J3{i}") }.bearing(0.0079, 0.0175, 0.0, 0.009, 1.0);
    }
    let m = s.mesh("elbow", || {
        melt(V3::new(-0.052, -0.046, -0.046), V3::new(0.052, 0.046, FOREARM + 0.004), 0.0015, |p| {
            use field::*;
            let shape = |by: f64| {
                let boss = can_y(p, 0.0410, 0.0295, 0.003) + by;
                let tube = can(p - z0 * 0.082, 0.0430, 0.0530, 0.003) + by;
                join(boss, tube, 0.020)
            };
            let mut d = cut(shape(0.0), shape(0.0034), 0.001);
            d = cut(d, can(p - z0 * 0.13, 0.0385, 0.030, 0.0), 0.001);
            d = cut(d, can_y(p, 0.0088, 0.09, 0.0), 0.002);
            let a = p.y.atan2(p.x);
            let k = (a / (TAU / 9.0)).round() * TAU / 9.0;
            let q = V3::new(p.x * k.cos() + p.y * k.sin() - 0.043, -p.x * k.sin() + p.y * k.cos(), p.z - 0.088);
            cut(d, capsule(q, V3::new(0.0, 0.0, -0.020), V3::new(0.0, 0.0, 0.020), 0.0058, 0.0058), 0.002)
        })
    });
    s.part("elbow housing", sh, m, Mat::Shell, j3, vec![], V3::y() * 0.06).cut = Cut::Side([0.0, -1.0, 0.0], 0.006);
    drive(s, "J4", Seat { frame: j3, place: at(0.0, 0.0, 0.0400), joint: 3, ratio: 1.0, r: 0.0378, long: 0.0950, spread: 0.13, pivot: 0.3, open: front, accent: Mat::Accent });

    // ---- Forearm
    let j4 = Frame::Joint(4);
    let m = s.mesh("forearm", || {
        melt(V3::new(-0.046, -0.046, -0.002), V3::new(0.046, 0.046, WRIST + 0.032), 0.0014, |p| {
            use field::*;
            let shape = |by: f64| {
                let tube = capsule(p, V3::new(0.0, 0.0, -0.01), V3::new(0.0, 0.0, 0.105), 0.0425, 0.0330) + by;
                let lugs = can_y(p - z0 * WRIST, 0.0290, 0.0345, 0.003) + by;
                join(tube, lugs, 0.022)
            };
            let mut d = cut(shape(0.0), shape(0.0032), 0.001).max(0.0020 - p.z);
            d = cut(d, block(p - V3::new(0.0, 0.0, WRIST + 0.012), V3::new(0.06, 0.0248, 0.044), 0.004), 0.003);
            d = cut(d, can_y(p - z0 * WRIST, 0.0085, 0.09, 0.0), 0.002);
            for (z, h) in [(0.040, 0.020), (0.084, 0.012)] {
                for a in [0.0, FRAC_PI_2] {
                    let q = V3::new(p.x * f64::cos(a) + p.y * f64::sin(a), -p.x * f64::sin(a) + p.y * f64::cos(a), p.z - z);
                    d = cut(d, block(q, V3::new(0.0125, 0.09, h), 0.007), 0.003);
                }
            }
            d
        })
    });
    s.part("forearm housing", sh, m, Mat::Shell, j4, vec![], V3::y() * 0.05).cut = Cut::Side([0.0, -1.0, 0.0], 0.005);
    let m = s.mesh("forearm ring", || ring(0.030, 0.0432, 0.0, 0.0045, 0.0006, 90));
    s.part("coloured ring", sh, m, Mat::Accent, j4, vec![], V3::zeros());
    const BIG: usize = 24;
    const SMALL: usize = 14;
    let gear = BIG as f64 / SMALL as f64;
    drive(s, "J5", Seat { frame: j4, place: at(0.0, 0.0, 0.0180), joint: 4, ratio: -gear, r: 0.0265, long: 0.0800, spread: 0.12, pivot: 0.3, open: front, accent: Mat::Brass });
    // Bevel gears: the small one on the drive, the large one on the wrist.
    let module = 0.0014;
    let (rs, rb) = (module * SMALL as f64 / 2.0, module * BIG as f64 / 2.0);
    let m = s.mesh("bevel small", || bevel(module, SMALL, 0.0065, rb, 0.003));
    s.part("bevel gear", Group::Gears, m, Mat::Brass, j4, vec![Link::Fix(at(0.0, 0.0, WRIST - rb)), Link::Turn(4, -gear, PI / SMALL as f64 + FRAC_PI_2)], z0 * 0.02);
    let m = s.mesh("bevel shaft", || disc(0.0055, 0.0, WRIST - rb - 0.098 + 0.0005, 0.0003, 30));
    s.part("bevel shaft", Group::Gears, m, Mat::Steel, j4, vec![Link::Fix(at(0.0, 0.0, 0.098)), Link::Turn(4, -gear, 0.0)], z0 * 0.01);
    let j5 = Frame::Joint(5);
    let m = s.mesh("bevel big", || bevel(module, BIG, 0.0055, rs, 0.0065));
    s.part("bevel gear", Group::Gears, m, Mat::Brass, j5, vec![Link::Fix(Pose { t: V3::new(0.0, -rs, 0.0), ..y_axis })], V3::y() * -0.05);
    let m = s.mesh("wrist shaft", || lathe(&[[0.003, -0.036], [0.0063, -0.036], [0.0063, 0.036], [0.003, 0.036]], 36));
    s.part("wrist shaft", Group::Gears, m, Mat::Steel, j5, vec![Link::Fix(y_axis)], V3::y() * 0.07);
    for (i, side) in [-1.0f64, 1.0].into_iter().enumerate() {
        let y = if side < 0.0 { -0.0335 } else { 0.0265 };
        Kit { s, seat: Seat { frame: j4, place: Pose { t: V3::new(0.0, y, WRIST), ..y_axis }, joint: 4, ratio: 1.0, r: 0.02, long: 0.01, spread: 0.014, pivot: side * -5.0, open: 0.0, accent: Mat::Accent }, tag: format!("J5{i}") }.bearing(0.0064, 0.0135, 0.0, 0.007, 1.0);
        let p = Pose { t: V3::new(0.0, side * 0.0350, WRIST), r: exp(V3::x() * -FRAC_PI_2 * side) };
        let m = s.mesh("wrist lid", || lathe(&[[0.0, 0.0], [0.0215, 0.0], [0.0215, 0.0015], [0.0190, 0.0035], [0.0, 0.0040]], 60));
        s.part("wrist lid", sh, m, if side < 0.0 { Mat::Accent } else { Mat::Dark }, j4, vec![Link::Fix(p)], V3::y() * side * 0.13).cut = if side < 0.0 { Cut::Side([0.0, 0.0, 1.0], -0.001) } else { Cut::No };
        for k in 0..5 {
            let m = s.mesh("m2", || screw(0.002, 0.007));
            s.part("screw", sc, m, Mat::Steel, j4, vec![Link::Fix(p * round(0.0165, k as f64 * TAU / 5.0, 0.0036))], V3::y() * side * 0.16);
        }
    }

    // ---- Wrist with the last drive
    let m = s.mesh("wrist", || {
        melt(V3::new(-0.040, -0.040, -0.028), V3::new(0.040, 0.040, 0.076), 0.0012, |p| {
            use field::*;
            let shape = |by: f64| {
                let boss = can_y(p, 0.0245, 0.0232, 0.003) + by;
                let tube = can(p - z0 * 0.0445, 0.0355, 0.0285, 0.003) + by;
                join(boss, tube, 0.012)
            };
            let mut d = cut(shape(0.0), shape(0.0028), 0.001);
            d = cut(d, can(p - z0 * 0.070, 0.0318, 0.020, 0.0), 0.001);
            // The small bevel gear has to get in.
            d = cut(d, block(p - V3::new(0.0, 0.0, -0.020), V3::new(0.030, 0.0165, 0.024), 0.003), 0.002);
            cut(d, can_y(p, 0.0075, 0.09, 0.0), 0.002)
        })
    });
    s.part("wrist housing", sh, m, Mat::Shell, j5, vec![], V3::y() * 0.04).cut = Cut::Side([0.0, -1.0, 0.0], 0.004);
    drive(s, "J6", Seat { frame: j5, place: at(0.0, 0.0, 0.0165), joint: 5, ratio: 1.0, r: 0.0312, long: 0.0560, spread: 0.10, pivot: 0.2, open: front, accent: Mat::Accent });

    // ---- Tool: motor, pinion, two racks on rails, fingers
    let j6 = Frame::Joint(6);
    let m = s.mesh("tool plate", || extrude(&circle(0.0, 0.0, 0.0350, 80), &[circle(0.0, 0.0, 0.008, 30)], 0.010, 0.0010, 0.0));
    s.part("tool plate", sh, m, Mat::Aluminium, j6, vec![], z0 * 0.0);
    let m = s.mesh("tool ring", || ring(0.0345, 0.0365, 0.0025, 0.0065, 0.0005, 90));
    s.part("light ring", Group::Electronics, m, Mat::Glow, j6, vec![], z0 * 0.0);
    let m = s.mesh("tool body", || {
        melt(V3::new(-0.066, -0.040, 0.008), V3::new(0.066, 0.040, 0.082), 0.0014, |p| {
            use field::*;
            let shape = |by: f64| {
                let neck = can(p - z0 * 0.032, 0.0330, 0.0230, 0.003) + by;
                let foot = block(p - z0 * 0.071, V3::new(0.0600, 0.0275, 0.0095), 0.004) + by;
                join(neck, foot, 0.030)
            };
            let mut d = cut(shape(0.0), shape(0.0030), 0.001).max(0.0105 - p.z).max(p.z - 0.0800);
            for x in [-0.040, 0.040] {
                d = cut(d, block(p - V3::new(x, 0.0, 0.070), V3::new(0.010, 0.09, 0.0035), 0.003), 0.002);
            }
            for a in [0.0, FRAC_PI_2] {
                let q = V3::new(p.x * f64::cos(a) + p.y * f64::sin(a), -p.x * f64::sin(a) + p.y * f64::cos(a), p.z - 0.036);
                d = cut(d, block(q, V3::new(0.0105, 0.09, 0.0135), 0.006), 0.003);
            }
            d
        })
    });
    s.part("tool housing", sh, m, Mat::Shell, j6, vec![], V3::y() * 0.06).cut = Cut::Side([0.0, -1.0, 0.0], 0.004);
    // The motor of the fingers, with a gear stage.
    let g = Group::Fingers;
    let m = s.mesh("finger motor", || lathe(&[[0.0, 0.0], [0.0125, 0.0], [0.0135, 0.001], [0.0135, 0.036], [0.0125, 0.037], [0.006, 0.037], [0.006, 0.039], [0.0, 0.039]], 50));
    s.part("finger motor", Group::Motors, m, Mat::Dark, j6, vec![Link::Fix(at(0.0, 0.0, 0.0135))], z0 * 0.02);
    for k in 0..3 {
        let m = s.mesh("motor band", || ring(0.0134, 0.0139, 0.0, 0.0012, 0.0002, 50));
        s.part("motor band", Group::Motors, m, Mat::Chrome, j6, vec![Link::Fix(at(0.0, 0.0, 0.022 + k as f64 * 0.008))], z0 * 0.02);
    }
    const PINION: f64 = 0.0100;
    let pm = PINION * 2.0 / 20.0;
    let m = s.mesh("pinion", || extrude(&teeth(pm, 20, false), &[circle(0.0, 0.0, 0.0025, 20)], 0.012, 0.0002, 0.0));
    s.part("pinion", Group::Gears, m, Mat::Brass, j6, vec![Link::Fix(at(0.0, 0.0, 0.0850)), Link::Finger(-1.0 / PINION, 0.0)], z0 * 0.10);
    let m = s.mesh("pinion shaft", || disc(0.0025, 0.0, 0.049, 0.0002, 20));
    s.part("pinion shaft", Group::Gears, m, Mat::Steel, j6, vec![Link::Fix(at(0.0, 0.0, 0.051)), Link::Finger(-1.0 / PINION, 0.0)], z0 * 0.07);
    let m = s.mesh("palm", || extrude(&slab(0.120, 0.055, 0.006), &[circle(0.0, 0.0, 0.0085, 40)], 0.0035, 0.0006, 0.0));
    s.part("palm plate", sh, m, Mat::Aluminium, j6, vec![Link::Fix(at(0.0, 0.0, 0.0805))], z0 * 0.045);
    let m = s.mesh("palm cover", || extrude(&slab(0.050, 0.034, 0.005), &[circle(0.0, 0.0, 0.0028, 20)], 0.0030, 0.0007, 0.0));
    s.part("palm cover", sh, m, Mat::Dark, j6, vec![Link::Fix(at(0.0, 0.0, 0.1040))], z0 * 0.20);
    for y in [-0.0215, 0.0215] {
        let m = s.mesh("rail", || cheek(&[[-0.0035, 0.0], [0.0035, 0.0], [0.0035, 0.0022], [0.0024, 0.0033], [0.0024, 0.0045], [0.0035, 0.0056], [0.0035, 0.0070], [-0.0035, 0.0070], [-0.0035, 0.0056], [-0.0024, 0.0045], [-0.0024, 0.0033], [-0.0035, 0.0022]], &[], -0.059, 0.118, 0.0).moved(&turned(FRAC_PI_2)));
        s.part("linear rail", Group::Bearings, m, Mat::Chrome, j6, vec![Link::Fix(at(0.0, y, 0.0840))], z0 * 0.07);
        for k in 0..7 {
            let m = s.mesh("m2", || screw(0.002, 0.007));
            s.part("screw", sc, m, Mat::Steel, j6, vec![Link::Fix(at((k as f64 - 3.0) * 0.018, y, 0.0895))], z0 * 0.09);
        }
    }
    for jaw in [Frame::Left, Frame::Right] {
        // In both frames x points outwards from the pad, so one drawing fits both fingers.
        let m = s.mesh("carriage", || brick(0.026, 0.0135, 0.0075, 0.0015, 0.0005));
        for y in [-0.0215, 0.0215] {
            s.part("rail carriage", Group::Bearings, m, Mat::Steel, jaw, vec![Link::Fix(at(0.0085, y, 0.0885))], z0 * 0.10);
            for (i, dx) in [-0.0105, -0.0070, -0.0035, 0.0, 0.0035, 0.0070, 0.0105].into_iter().enumerate() {
                let b = s.mesh("rail ball", || ball(0.00115, 10));
                s.part("rail ball", Group::Bearings, b, Mat::Chrome, jaw, vec![Link::Fix(at(0.0085 + dx, y + if i % 2 == 0 { 0.0038 } else { -0.0038 }, 0.0878))], z0 * 0.115);
            }
        }
        let rack = s.mesh("rack", || {
            let p = pm * PI;
            let n = 19;
            // Teeth look towards the pinion. It starts behind the finger and reaches over the middle.
            let mut v: Vec<P2> = vec![[0.012, PINION + 0.0042], [-(n as f64) * p + 0.012, PINION + 0.0042]];
            for i in 0..n {
                let x = -(n as f64) * p + 0.012 + i as f64 * p;
                v.extend([[x, PINION + 1.1 * pm], [x + p * 0.16, PINION + 1.1 * pm], [x + p * 0.36, PINION - 0.9 * pm], [x + p * 0.64, PINION - 0.9 * pm], [x + p * 0.84, PINION + 1.1 * pm]]);
            }
            v.push([0.012, PINION + 1.1 * pm]);
            extrude(&v, &[], 0.0075, 0.0, 0.0).up(0.0880)
        });
        s.part("gear rack", Group::Gears, rack, Mat::Brass, jaw, vec![], z0 * 0.10);
        let m = s.mesh("finger foot", || {
            let mut m = brick(0.030, 0.0560, 0.0080, 0.003, 0.0010).moved(&at(0.0125, 0.0, 0.0962));
            m.add(&brick(0.013, 0.024, 0.0050, 0.001, 0.0004), &at(0.0080, 0.0, 0.1035));
            m
        });
        s.part("finger carriage", g, m, Mat::Accent, jaw, vec![], z0 * 0.135);
        for (x, y) in [(0.004, -0.0215), (0.021, -0.0215), (0.004, 0.0215), (0.021, 0.0215)] {
            let m = s.mesh("m3 short", || screw(0.003, 0.008));
            s.part("screw", sc, m, Mat::Steel, jaw, vec![Link::Fix(at(x, y, 0.1042))], z0 * 0.17);
        }
        let m = s.mesh("finger", || {
            // Seen from the side: thick at the root, thin at the tip.
            let v = [[0.0022, 0.1040], [0.0140, 0.1040], [0.0140, 0.1120], [0.0090, 0.1300], [0.0080, 0.1780], [0.0058, 0.1820], [0.0022, 0.1820]];
            cheek(&v, &[], -0.0110, 0.0220, 0.0008)
        });
        s.part("finger", g, m, Mat::Aluminium, jaw, vec![], z0 * 0.155);
        for z in [0.114, 0.122, 0.130, 0.138] {
            let m = s.mesh("finger hole", || ring(0.0030, 0.0042, 0.0, 0.0006, 0.0002, 24));
            s.part("bushing", g, m, Mat::Brass, jaw, vec![Link::Fix(Pose { r: exp(V3::x() * FRAC_PI_2), t: V3::new(0.0062, -0.0109, z) })], z0 * 0.155);
        }
        let m = s.mesh("pad", || {
            // A rubber pad with grooves.
            let n = 11;
            let mut v: Vec<P2> = vec![[0.0024, 0.1470], [0.0024, 0.1815]];
            for i in (0..n).rev() {
                let z = 0.1472 + i as f64 * 0.0031;
                v.extend([[0.0000, z + 0.0029], [0.0000, z + 0.0011], [0.0009, z + 0.0008], [0.0009, z + 0.0002]]);
            }
            cheek(&v, &[], -0.0112, 0.0224, 0.0)
        });
        s.part("rubber pad", g, m, Mat::Rubber, jaw, vec![], V3::new(-0.02, 0.0, 0.165));
        let m = s.mesh("force cell", || brick(0.0024, 0.012, 0.014, 0.0005, 0.0002));
        s.part("force sensor", Group::Electronics, m, Mat::Gold, jaw, vec![Link::Fix(at(0.0034, 0.0, 0.1290))], V3::new(-0.01, 0.0, 0.155));
    }
    let _ = (TOOL, TURNTABLE);

    // ---- Cables from link to link
    let mut cables = Vec::new();
    let mats = [Mat::Dark, Mat::Accent, Mat::Dark, Mat::Blue];
    for (i, m) in mats.into_iter().enumerate() {
        let o = (i as f64 - 1.5) * 0.0058;
        let r = 0.0023;
        let zero = [V3::zeros(); 2];
        cables.push(Cable { from: (j1, V3::new(-0.058, 0.0 + o, 0.012), V3::new(-0.10, 0.0, 0.10)), to: (j2, V3::new(-0.0450, o, 0.075), V3::new(0.04, 0.0, 0.13)), r, mat: m, burst: zero });
        cables.push(Cable { from: (j2, V3::new(-0.0400, o, 0.130), V3::new(-0.05, 0.0, 0.10)), to: (j2, V3::new(-0.0375, o, 0.262), V3::new(0.03, 0.0, 0.10)), r, mat: m, burst: zero });
        cables.push(Cable { from: (j2, V3::new(-0.0370, o, 0.268), V3::new(-0.09, 0.0, 0.13)), to: (j3, V3::new(-0.0440, o, 0.055), V3::new(0.02, 0.0, 0.15)), r, mat: m, burst: zero });
        if i < 3 {
            cables.push(Cable { from: (j3, V3::new(-0.0425, o, 0.108), V3::new(-0.05, 0.0, 0.10)), to: (j4, V3::new(-0.0385, o, 0.045), V3::new(0.03, 0.0, 0.11)), r: r * 0.85, mat: m, burst: zero });
            cables.push(Cable { from: (j4, V3::new(-0.0330, o * 0.8, 0.100), V3::new(-0.08, 0.0, 0.09)), to: (j5, V3::new(-0.0355, o * 0.8, 0.045), V3::new(0.03, 0.0, 0.09)), r: r * 0.75, mat: m, burst: zero });
        }
    }
    for (frame, x, z, w) in [(j2, -0.0425, 0.076, 0.030), (j2, -0.0415, 0.132, 0.030), (j2, -0.0385, 0.262, 0.030), (j3, -0.0440, 0.056, 0.030), (j3, -0.0440, 0.107, 0.024), (j4, -0.0395, 0.046, 0.022), (j4, -0.0340, 0.099, 0.022)] {
        let m = s.mesh(format!("clip {w}"), || extrude(&slab(0.0085, w, 0.003), &[], 0.007, 0.0010, 0.0).up(-0.0035));
        s.part("cable clip", Group::Belts, m, Mat::Dark, frame, vec![Link::Fix(at(x, 0.0, z))], V3::x() * -0.02);
        for y in [-1.0, 1.0] {
            let m = s.mesh("m2", || screw(0.002, 0.007));
            s.part("screw", sc, m, Mat::Steel, frame, vec![Link::Fix(Pose { r: towards(-V3::x()), t: V3::new(x - 0.0040, y * (w / 2.0 - 0.0028), z) })], V3::x() * -0.05);
        }
    }
    // Plugs from the wall into the foot.
    cables.push(Cable { from: (j0, V3::new(-0.105, -0.011, 0.036), V3::new(-0.20, 0.0, 0.0)), to: (Frame::World, V3::new(-0.33, -0.10, 0.0045), V3::new(-0.10, -0.14, -0.06)), r: 0.0042, mat: Mat::Dark, burst: [V3::x() * -0.05, V3::zeros()] });
    cables.push(Cable { from: (j0, V3::new(-0.105, 0.010, 0.036), V3::new(-0.18, 0.03, 0.0)), to: (Frame::World, V3::new(-0.33, 0.14, 0.0035), V3::new(-0.08, 0.16, -0.05)), r: 0.0032, mat: Mat::Accent, burst: [V3::x() * -0.05, V3::zeros()] });
    cables
}
