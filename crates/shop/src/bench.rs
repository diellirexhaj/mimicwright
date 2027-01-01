//! The bench with tools and instruments, and the things that are carried around.

use crate::mesh::*;
use crate::parts::{Frame, Group, Link, Mat, Shop, turned};
use crate::robot::board;
use mimicwright_core::math::{Pose, Rng, V3, exp};
use mimicwright_core::things::Kind;
use std::f64::consts::{FRAC_PI_2, PI, TAU};

fn at(x: f64, y: f64, z: f64) -> Pose {
    Pose::shift(V3::new(x, y, z))
}

/// Meshes of one thing with their surfaces, standing on z = 0.
pub fn thing(kind: Kind, second: bool) -> Vec<(Mesh, Mat)> {
    match kind {
        Kind::Cup => {
            let mut v: Vec<P2> = vec![[0.0, 0.0012], [0.0215, 0.0012], [0.0225, 0.0], [0.0265, 0.0], [0.0290, 0.0025]];
            v.extend((1..=8).map(|i| i as f64 / 8.0).map(|t| [0.0290 + 0.0025 * (t * FRAC_PI_2).sin(), 0.0025 + 0.0580 * t]));
            v.extend([[0.0312, 0.0618], [0.0300, 0.0622], [0.0289, 0.0612]]);
            v.extend((0..=8).rev().map(|i| i as f64 / 8.0).map(|t| [0.0262 + 0.0026 * (t * FRAC_PI_2).sin(), 0.0075 + 0.0530 * t]));
            v.extend([[0.0240, 0.0052], [0.0, 0.0045]]);
            let handle = curve(&[V3::new(0.0290, 0.0, 0.0500), V3::new(0.0400, 0.0, 0.0515), V3::new(0.0492, 0.0, 0.0420), V3::new(0.0470, 0.0, 0.0270), V3::new(0.0370, 0.0, 0.0160), V3::new(0.0285, 0.0, 0.0140)], 10);
            let coffee = disc(0.0279, 0.0440, 0.0445, 0.0001, 60);
            let band = lathe(&[[0.03105, 0.0300], [0.03152, 0.0300], [0.03160, 0.0350], [0.03110, 0.0350]], 90);
            vec![(lathe(&v, 90).with(&tube(&handle, 0.0038, 16, false), &Pose::identity()), Mat::Ceramic), (coffee, Mat::Sleeve), (band, Mat::Accent)]
        }
        Kind::Plate => {
            let v = [[0.0, 0.0012], [0.0360, 0.0012], [0.0370, 0.0], [0.0420, 0.0], [0.0430, 0.0014], [0.0580, 0.0045], [0.0745, 0.0100], [0.0752, 0.0112], [0.0740, 0.0120], [0.0600, 0.0076], [0.0500, 0.0046], [0.0470, 0.0040], [0.0, 0.0040]];
            let band = lathe(&[[0.0670, 0.0092], [0.0700, 0.0102], [0.0700, 0.01080], [0.0670, 0.00980]], 120);
            vec![(lathe(&v, 120), Mat::Ceramic), (band, Mat::Accent)]
        }
        Kind::Can => {
            let v = [[0.0, 0.0050], [0.0180, 0.0040], [0.0235, 0.0008], [0.0255, 0.0], [0.0275, 0.0008], [0.0328, 0.0095], [0.0328, 0.0990], [0.0322, 0.1035], [0.0275, 0.1110], [0.0275, 0.1140], [0.0268, 0.1150], [0.0258, 0.1140], [0.0250, 0.1100], [0.0238, 0.1095], [0.0, 0.1105]];
            let print = lathe(&[[0.0320, 0.0120], [0.0331, 0.0120], [0.0331, 0.0970], [0.0320, 0.0970]], 90);
            let mut tab = extrude(&slab(0.0230, 0.0150, 0.0070), &[circle(0.0060, 0.0, 0.0042, 20)], 0.0011, 0.0003, 0.0).up(0.1112);
            tab.add(&disc(0.0024, 0.1100, 0.1130, 0.0004, 16), &at(-0.0055, 0.0, 0.0));
            vec![(lathe(&v, 90), Mat::Aluminium), (print, Mat::Print), (tab, Mat::Chrome)]
        }
        Kind::Bin => {
            let side = 0.162;
            let mut m = extrude(&slab(side, side, 0.010), &[slab(side - 0.0120, side - 0.0120, 0.006)], 0.128, 0.0010, 0.0);
            m.add(&brick(side - 0.010, side - 0.010, 0.005, 0.005, 0.0), &Pose::identity());
            let rim = extrude(&slab(side + 0.004, side + 0.004, 0.012), &[slab(side - 0.0125, side - 0.0125, 0.006)], 0.008, 0.0016, 0.0).up(0.122);
            let mut sign = Mesh::default();
            // Three bent arrows, drawn as pieces of a ring.
            for i in 0..3 {
                let a = i as f64 * TAU / 3.0;
                let mut v: Vec<P2> = (0..=10).map(|k| a + k as f64 * 0.145).map(|b| [0.030 * b.cos(), 0.030 * b.sin()]).collect();
                let b = a + 1.45;
                v.extend([[0.0345 * b.cos(), 0.0345 * b.sin()], [0.0255 * (b + 0.42).cos(), 0.0255 * (b + 0.42).sin()], [0.0165 * b.cos(), 0.0165 * b.sin()]]);
                v.extend((0..=10).rev().map(|k| a + k as f64 * 0.145).map(|b| [0.021 * b.cos(), 0.021 * b.sin()]));
                let arrow = extrude(&v, &[], 0.0012, 0.0, 0.0);
                for back in [0.0, PI] {
                    sign.add(&arrow, &(turned(back) * at(0.0, -side / 2.0 - 0.0002, 0.062) * Pose::turn(V3::x() * FRAC_PI_2)));
                }
            }
            vec![(m, Mat::Bin), (rim, Mat::Bin), (sign, Mat::White)]
        }
        Kind::Cube => {
            let body = melt(V3::new(-0.022, -0.022, -0.002), V3::new(0.022, 0.022, 0.042), 0.0011, |p| {
                let q = p - V3::z() * 0.020;
                let mut d = field::block(q, V3::repeat(0.020), 0.0028);
                // A round dent in every side.
                for i in 0..3 {
                    let mut c = V3::zeros();
                    c[i] = 0.0310 * q[i].signum();
                    d = field::cut(d, (q - c).norm() - 0.0140, 0.0012);
                }
                d
            });
            vec![(body, if second { Mat::CubeB } else { Mat::CubeA })]
        }
        Kind::Tray => {
            let m = extrude(&slab(0.200, 0.150, 0.010), &[slab(0.1900, 0.1400, 0.006)], 0.014, 0.0012, 0.0);
            vec![(m, Mat::Tray), (brick(0.194, 0.144, 0.004, 0.006, 0.0), Mat::Rubber)]
        }
        Kind::Shaker => {
            let v = [[0.0, 0.0], [0.0225, 0.0], [0.0240, 0.0015], [0.0236, 0.0200], [0.0222, 0.0780], [0.0, 0.0780]];
            let lid = lathe(&[[0.0, 0.0770], [0.0228, 0.0770], [0.0234, 0.0785], [0.0230, 0.0920], [0.0200, 0.1000], [0.0120, 0.1045], [0.0, 0.1055]], 70);
            let holes = (0..7).fold(Mesh::default(), |m, i| {
                let (r, a) = if i == 0 { (0.0, 0.0) } else { (0.0075, i as f64 * TAU / 6.0) };
                m.with(&disc(0.0012, 0.0, 0.0006, 0.0001, 12), &at(r * a.cos(), r * a.sin(), 0.1053 - r * 0.08))
            });
            vec![(lathe(&v, 12), Mat::White), (lid, Mat::Chrome), (holes, Mat::Dark)]
        }
    }
}

/// Outline of an open spanner, `k` times as large as the largest one.
fn spanner(k: f64) -> Vec<P2> {
    let mut v: Vec<P2> = Vec::new();
    let (r, jaw) = (0.0165 * k, 0.0080 * k);
    for side in [1.0, -1.0] {
        let turn = |x: f64, z: f64| [x * side, (0.082 * k + z) * side];
        for n in 0..=10 {
            let a = -1.10 + n as f64 / 10.0 * 2.12;
            v.push(turn(r * a.cos(), r * a.sin()));
        }
        v.extend([turn(jaw, r * 0.86), turn(jaw, -r * 0.05), turn(0.0, -r * 0.35), turn(-jaw, -r * 0.05), turn(-jaw, r * 0.86)]);
        for n in 0..=10 {
            let a = PI - 1.02 + n as f64 / 10.0 * 2.12;
            v.push(turn(r * a.cos(), r * a.sin()));
        }
    }
    v
}

/// Everything that only stands around.
pub fn bench(s: &mut Shop) {
    let w = Frame::World;
    let g = Group::Bench;
    let none = V3::zeros();
    let mut rng = Rng::new(12);
    // Staves of wood.
    for i in 0..15 {
        let m = s.mesh("stave", || brick(2.10, 0.0972, 0.040, 0.0015, 0.0010).up(-0.040));
        s.part("bench top", g, m, if i % 2 == 0 { Mat::Wood } else { Mat::Plank }, w, vec![Link::Fix(at(0.15, -0.62 + i as f64 * 0.098, 0.0))], none);
    }
    let m = s.mesh("mat", || extrude(&slab(0.520, 0.860, 0.010), &[], 0.0024, 0.0004, 0.0).up(-0.0021));
    s.part("cutting mat", g, m, Mat::Mat, w, vec![Link::Fix(at(0.405, 0.0, 0.0))], none);
    // Perforated wall with tools.
    let wall = 0.86;
    let m = s.mesh("wall", || brick(2.30, 0.012, 1.10, 0.0, 0.001));
    s.part("tool wall", g, m, Mat::Peg, w, vec![Link::Fix(at(0.10, wall, -0.02))], none);
    let face = |x: f64, z: f64| at(x, wall - 0.012, z) * Pose::turn(V3::x() * FRAC_PI_2);
    for i in 0..7 {
        let k = 1.0 - i as f64 * 0.09;
        let m = s.mesh(format!("spanner {i}"), || extrude(&spanner(k), &[], 0.0045 * k, 0.0006, 0.0));
        s.part("spanner", g, m, Mat::Chrome, w, vec![Link::Fix(face(-0.62 + i as f64 * 0.052, 0.50 + 0.010 * i as f64))], none);
    }
    for i in 0..6 {
        let x = -0.18 + i as f64 * 0.050;
        let long = 0.090 + 0.014 * i as f64;
        let mat = [Mat::Accent, Mat::Blue, Mat::Red, Mat::Yellow, Mat::Green, Mat::Accent][i];
        let m = s.mesh("driver grip", || {
            let v: Vec<P2> = (0..60).map(|k| k as f64 / 60.0 * TAU).map(|a| (a, 0.0125 + 0.0014 * (a * 6.0).cos())).map(|(a, r)| [r * a.cos(), r * a.sin()]).collect();
            extrude(&v, &[], 0.078, 0.002, 0.0).with(&disc(0.0080, 0.077, 0.090, 0.002, 30), &Pose::identity())
        });
        let p = at(x, wall - 0.022, 0.590) * Pose::turn(V3::x() * PI);
        s.part("screwdriver", g, m, mat, w, vec![Link::Fix(p)], none);
        let m = s.mesh(format!("blade {i}"), || disc(0.0029, 0.088, 0.088 + long, 0.0007, 16));
        s.part("screwdriver", g, m, Mat::Chrome, w, vec![Link::Fix(p)], none);
        let m = s.mesh("holder", || ring(0.0150, 0.0175, 0.0, 0.004, 0.0006, 30));
        s.part("tool holder", g, m, Mat::Dark, w, vec![Link::Fix(at(x, wall - 0.022, 0.520))], none);
    }
    for (i, x) in [0.20, 0.31].into_iter().enumerate() {
        for side in [-1.0, 1.0] {
            let m = s.mesh(format!("plier {side}"), || {
                let v = [[-0.004, 0.0], [0.010, -0.002], [0.009, 0.020], [0.0035, 0.052], [0.0004, 0.052], [0.0004, 0.018], [-0.006, 0.008]];
                extrude(&v.map(|p: P2| [p[0] * side, p[1]]), &[], 0.007, 0.0003, 0.0)
            });
            s.part("pliers", g, m, Mat::Steel, w, vec![Link::Fix(face(x, 0.590))], none);
            let grip = [V3::new(0.004 * side, 0.004, 0.0035), V3::new(0.014 * side, -0.020, 0.0035), V3::new(0.021 * side, -0.060, 0.0035), V3::new(0.015 * side, -0.105, 0.0035)];
            let m = s.mesh(format!("plier grip {side}"), || tube(&curve(&grip, 10), 0.0056, 14, false));
            s.part("pliers", g, m, [Mat::Red, Mat::Blue][i], w, vec![Link::Fix(face(x, 0.590))], none);
        }
        let m = s.mesh("plier bolt", || disc(0.0065, 0.0, 0.010, 0.001, 24));
        s.part("pliers", g, m, Mat::Chrome, w, vec![Link::Fix(face(x, 0.591))], none);
    }
    let hammer = face(0.45, 0.62) * at(0.0, 0.0, 0.012);
    let m = s.mesh("hammer handle", || tube(&[V3::zeros(), V3::new(0.0, -0.10, 0.0), V3::new(0.0, -0.22, 0.0)], 0.0105, 20, false));
    s.part("hammer", g, m, Mat::Wood, w, vec![Link::Fix(hammer)], none);
    let m = s.mesh("hammer head", || {
        let head = [[0.0, -0.045], [0.012, -0.045], [0.0135, -0.043], [0.0135, -0.028], [0.010, -0.022], [0.010, 0.022], [0.006, 0.040], [0.002, 0.052], [0.0, 0.052]];
        lathe(&head, 30).moved(&Pose::turn(V3::y() * FRAC_PI_2))
    });
    s.part("hammer", g, m, Mat::Steel, w, vec![Link::Fix(hammer * at(0.0, 0.004, 0.0))], none);

    // Oscilloscope that shows the real joint angles.
    let scope = at(0.42, 0.66, 0.0) * turned(-0.10);
    let m = s.mesh("scope", || brick(0.36, 0.12, 0.215, 0.012, 0.004).up(0.012));
    s.part("oscilloscope", g, m, Mat::Dark, w, vec![Link::Fix(scope)], none);
    let front = scope * at(0.0, -0.0602, 0.0) * Pose::turn(V3::x() * FRAC_PI_2);
    let m = s.mesh("scope frame", || extrude(&slab(0.232, 0.166, 0.008), &[slab(0.208, 0.142, 0.004)], 0.006, 0.0012, 0.0));
    s.part("oscilloscope", g, m, Mat::Shell, w, vec![Link::Fix(front * at(-0.052, 0.124, 0.0))], none);
    let m = s.mesh("screen", || extrude(&slab(0.209, 0.143, 0.004), &[], 0.0015, 0.0, 0.0));
    s.part("screen", g, m, Mat::Screen, w, vec![Link::Fix(front * at(-0.052, 0.124, 0.0))], none);
    for i in 0..12 {
        let (x, y) = (0.088 + (i % 3) as f64 * 0.031, 0.190 - (i / 3) as f64 * 0.036);
        let big = i < 3 || i == 10;
        let r = if big { 0.0115 } else { 0.0078 };
        let m = s.mesh(format!("knob {big}"), || {
            let v: Vec<P2> = (0..72).map(|k| (k as f64 / 72.0 * TAU, if k % 4 < 2 { 1.0 } else { 0.955 })).map(|(a, q)| [r * q * a.cos(), r * q * a.sin()]).collect();
            extrude(&v, &[], 0.012, 0.0002, 0.0)
        });
        let turn = turned(rng.range(0.0, 6.0));
        s.part("knob", g, m, if big { Mat::Aluminium } else { Mat::Shell }, w, vec![Link::Fix(front * at(x, y, 0.0) * turn)], none);
        let m = s.mesh("knob line", || brick(0.0012, r * 0.7, 0.0006, 0.0, 0.0).moved(&at(0.0, r * 0.45, 0.012)));
        s.part("knob", g, m, Mat::Accent, w, vec![Link::Fix(front * at(x, y, 0.0) * turn)], none);
    }
    for i in 0..4 {
        let p = front * at(-0.13 + i as f64 * 0.050, 0.030, 0.0);
        let m = s.mesh("bnc", || ring(0.0040, 0.0062, 0.0, 0.013, 0.0005, 30).with(&ring(0.0060, 0.0085, 0.0, 0.003, 0.0004, 6), &Pose::identity()).with(&disc(0.0011, 0.0, 0.011, 0.0001, 10), &Pose::identity()));
        s.part("socket", g, m, Mat::Chrome, w, vec![Link::Fix(p)], none);
        let m = s.mesh("bnc ring", || ring(0.0095, 0.0110, 0.0, 0.0009, 0.0002, 36));
        s.part("socket", g, m, [Mat::Yellow, Mat::Green, Mat::Blue, Mat::Red][i], w, vec![Link::Fix(p)], none);
    }
    // Soldering station.
    let sol = at(-0.42, 0.62, 0.0) * turned(0.25);
    let m = s.mesh("solder box", || brick(0.13, 0.14, 0.095, 0.010, 0.004));
    s.part("soldering station", g, m, Mat::Blue, w, vec![Link::Fix(sol)], none);
    let m = s.mesh("solder face", || brick(0.112, 0.004, 0.076, 0.001, 0.0005));
    s.part("soldering station", g, m, Mat::Dark, w, vec![Link::Fix(sol * at(0.0, -0.071, 0.010))], none);
    let m = s.mesh("solder screen", || brick(0.062, 0.002, 0.026, 0.0005, 0.0002));
    s.part("soldering station", g, m, Mat::Glow, w, vec![Link::Fix(sol * at(-0.012, -0.0735, 0.050))], none);
    let m = s.mesh("solder knob", || disc(0.012, 0.0, 0.013, 0.002, 40).moved(&Pose::turn(V3::x() * FRAC_PI_2)));
    s.part("soldering station", g, m, Mat::Aluminium, w, vec![Link::Fix(sol * at(0.028, -0.073, 0.028))], none);
    let stand = at(-0.24, 0.55, 0.0);
    let tilt = Pose::turn(V3::y() * 0.95);
    let m = s.mesh("iron spring", || {
        let way: Vec<V3> = (0..260).map(f64::from).map(|i| (i, 0.0145 + i * 0.000012)).map(|(i, r)| V3::new(r * (i * 0.32).cos(), r * (i * 0.32).sin(), i * 0.00042)).collect();
        tube(&way, 0.0012, 6, false)
    });
    s.part("iron stand", g, m, Mat::Chrome, w, vec![Link::Fix(stand * at(0.0, 0.0, 0.030) * tilt)], none);
    let m = s.mesh("iron foot", || brick(0.085, 0.075, 0.018, 0.010, 0.003));
    s.part("iron stand", g, m, Mat::Dark, w, vec![Link::Fix(stand)], none);
    let m = s.mesh("iron", || lathe(&[[0.0, 0.0], [0.0012, 0.0], [0.0030, 0.014], [0.0035, 0.060], [0.0075, 0.066], [0.0085, 0.100], [0.0120, 0.108], [0.0110, 0.150], [0.0095, 0.215], [0.0050, 0.222], [0.0, 0.222]], 40));
    s.part("soldering iron", g, m, Mat::Yellow, w, vec![Link::Fix(stand * at(0.004, 0.0, 0.034) * tilt)], none);

    // Coils of wire on a rod.
    for (i, mat) in [Mat::Red, Mat::Yellow, Mat::Green, Mat::Blue, Mat::Copper].into_iter().enumerate() {
        let p = at(-0.10 + i as f64 * 0.044, 0.72, 0.056) * Pose::turn(V3::y() * FRAC_PI_2);
        let m = s.mesh("spool", || lathe(&[[0.010, -0.018], [0.044, -0.018], [0.044, -0.015], [0.016, -0.015], [0.016, 0.015], [0.044, 0.015], [0.044, 0.018], [0.010, 0.018]], 60));
        s.part("wire spool", g, m, Mat::Dark, w, vec![Link::Fix(p)], none);
        let m = s.mesh("spool wire", || {
            let mut v = vec![[0.0161, -0.0148]];
            v.extend((0..12).map(|i| -0.0148 + f64::from(i) * 0.00247).flat_map(|z| [[0.0355, z + 0.0002], [0.0367, z + 0.0012], [0.0355, z + 0.0023]]));
            v.push([0.0161, 0.0148]);
            lathe(&v, 60)
        });
        s.part("wire spool", g, m, mat, w, vec![Link::Fix(p)], none);
    }
    // A box with screws, nuts, balls.
    let boxed = at(-0.45, 0.34, 0.0) * turned(0.18);
    let middle = |c: usize| (-0.072 + (c % 4) as f64 * 0.048, -0.029 + (c / 4) as f64 * 0.058);
    let m = s.mesh("sorting box", || {
        let holes: Vec<Vec<P2>> = (0..8).map(|c| slab(0.044, 0.052, 0.004).into_iter().map(|p| [p[0] + middle(c).0, p[1] + middle(c).1]).collect()).collect();
        extrude(&slab(0.200, 0.124, 0.008), &holes, 0.030, 0.0008, 0.0)
    });
    s.part("sorting box", g, m, Mat::Accent, w, vec![Link::Fix(boxed)], none);
    let m = s.mesh("sorting floor", || brick(0.194, 0.118, 0.003, 0.006, 0.0));
    s.part("sorting box", g, m, Mat::Dark, w, vec![Link::Fix(boxed)], none);
    for c in 0..8 {
        let (key, mat): (&str, Mat) = [("m4", Mat::Steel), ("loose nut", Mat::Brass), ("m3", Mat::Steel), ("loose washer", Mat::Chrome), ("loose ball", Mat::Chrome), ("m2", Mat::Brass), ("loose nut", Mat::Chrome), ("m3 short", Mat::Dark)][c];
        for k in 0..16 {
            let m = s.mesh(key, || match key {
                "loose nut" => nut(0.004),
                "loose washer" => ring(0.0024, 0.0050, 0.0, 0.0008, 0.0002, 24),
                "loose ball" => ball(0.0032, 16),
                "m4" => screw(0.004, 0.012),
                "m2" => screw(0.002, 0.007),
                "m3" => screw(0.003, 0.010),
                _ => screw(0.003, 0.008),
            });
            let lies = Pose::turn(V3::z() * rng.range(0.0, 6.0)) * Pose { r: exp(V3::new(rng.range(1.2, 1.9), rng.range(-0.4, 0.4), 0.0)), t: V3::zeros() };
            let p = boxed * at(middle(c).0 + rng.range(-0.016, 0.016), middle(c).1 + rng.range(-0.020, 0.020), 0.0055 + 0.0035 * (k / 6) as f64) * lies;
            s.part("small part", g, m, mat, w, vec![Link::Fix(p)], none);
        }
    }
    // Spare gears lie around, and a caliper that measured them.
    for (x, y, n, k) in [(-0.20, 0.33, 36, 0.0013), (-0.255, 0.285, 20, 0.0013), (-0.185, 0.265, 14, 0.0014)] {
        let m = s.mesh(format!("spare {n}"), || {
            let r = k * n as f64 / 2.0;
            let mut holes = vec![circle(0.0, 0.0, 0.0040, 24)];
            if n > 24 {
                holes.extend((0..6).map(|i| f64::from(i) * TAU / 6.0).map(|a| circle(r * 0.58 * a.cos(), r * 0.58 * a.sin(), r * 0.17, 20)));
            }
            extrude(&teeth(k, n, false), &holes, 0.008, 0.0, 0.0)
        });
        s.part("spare gear", g, m, Mat::Brass, w, vec![Link::Fix(at(x, y, 0.0) * turned(rng.range(0.0, 1.0)))], none);
    }
    let cal = at(-0.30, -0.33, 0.0) * turned(0.55);
    let m = s.mesh("caliper", || {
        let v = [[0.0, 0.0], [0.180, 0.0], [0.180, 0.013], [0.006, 0.013], [0.004, 0.026], [0.0, 0.026], [-0.010, 0.013], [-0.010, -0.006], [-0.001, -0.036], [0.0, -0.036]];
        extrude(&v, &[], 0.0032, 0.0002, 0.0)
    });
    s.part("caliper", g, m, Mat::Steel, w, vec![Link::Fix(cal)], none);
    let m = s.mesh("caliper slide", || {
        let v = [[0.0, -0.004], [0.066, -0.004], [0.066, 0.018], [0.004, 0.018], [0.002, 0.026], [0.0, 0.026], [0.0, 0.014]];
        let jaw = extrude(&[[0.0, -0.036], [0.0010, -0.036], [0.012, -0.004], [0.0, -0.004]], &[], 0.0032, 0.0, 0.0);
        extrude(&v, &[], 0.0085, 0.0005, 0.0).with(&jaw, &Pose::identity())
    });
    s.part("caliper", g, m, Mat::Dark, w, vec![Link::Fix(cal * at(0.0370, 0.0, 0.0))], none);
    let m = s.mesh("caliper screen", || brick(0.030, 0.011, 0.0006, 0.001, 0.0));
    s.part("caliper", g, m, Mat::Tin, w, vec![Link::Fix(cal * at(0.0660, 0.007, 0.0083))], none);
    // Controller of the arm, on feet.
    let brain = at(-0.36, 0.06, 0.012) * turned(0.08);
    board(s, "controller", 0.110, 0.080, 21, w, brain, none);
    for (x, y) in [(-1.0, -1.0), (1.0, -1.0), (-1.0, 1.0), (1.0, 1.0)] {
        let m = s.mesh("spacer", || disc(0.0032, -0.012, 0.0, 0.0002, 6));
        s.part("spacer", g, m, Mat::Brass, w, vec![Link::Fix(brain * at(x * 0.0525, y * 0.0375, 0.0))], none);
    }
    // A notebook with a pencil.
    let book = at(-0.02, -0.40, 0.0) * turned(-0.22);
    let m = s.mesh("book", || brick(0.150, 0.205, 0.012, 0.004, 0.0008));
    s.part("notebook", g, m, Mat::Dark, w, vec![Link::Fix(book)], none);
    let m = s.mesh("pages", || brick(0.142, 0.198, 0.0012, 0.003, 0.0));
    s.part("notebook", g, m, Mat::Paper, w, vec![Link::Fix(book * at(0.002, 0.0, 0.0118))], none);
    for i in 0..17 {
        let m = s.mesh("book ring", || donut(0.0065, 0.0008, 24, 6).moved(&Pose::turn(V3::x() * FRAC_PI_2)));
        s.part("notebook", g, m, Mat::Chrome, w, vec![Link::Fix(book * at(-0.071, -0.090 + i as f64 * 0.01125, 0.0085))], none);
    }
    let pen = book * at(-0.030, -0.030, 0.0166) * turned(0.9) * Pose::turn(V3::y() * FRAC_PI_2);
    let m = s.mesh("pencil", || disc(0.0039, 0.0, 0.130, 0.0002, 6));
    s.part("pencil", g, m, Mat::Yellow, w, vec![Link::Fix(pen)], none);
    let m = s.mesh("pencil tip", || lathe(&[[0.0, 0.130], [0.0037, 0.130], [0.0006, 0.148], [0.0, 0.150]], 12));
    s.part("pencil", g, m, Mat::Plank, w, vec![Link::Fix(pen)], none);
    // The webcam on its bent arm. This is where the picture of the hand comes from.
    let eye = mimicwright_core::people::webcam();
    let look = (V3::new(0.36, 0.0, 0.03) - eye).normalize();
    let head = Pose { r: towards(look), t: eye - look * 0.045 };
    let m = s.mesh("webcam", || lathe(&[[0.0, -0.012], [0.020, -0.012], [0.027, -0.006], [0.029, 0.004], [0.029, 0.022], [0.026, 0.026], [0.017, 0.026], [0.016, 0.022], [0.0, 0.022]], 60));
    s.part("webcam", g, m, Mat::Dark, w, vec![Link::Fix(head)], none);
    let m = s.mesh("webcam lens", || disc(0.0105, 0.022, 0.0255, 0.0015, 40));
    s.part("webcam", g, m, Mat::Chip, w, vec![Link::Fix(head)], none);
    let m = s.mesh("webcam ring", || ring(0.0150, 0.0172, 0.0255, 0.0270, 0.0004, 50));
    s.part("webcam", g, m, Mat::Accent, w, vec![Link::Fix(head)], none);
    let m = s.mesh("gooseneck", || {
        let way = curve(&[V3::new(-0.26, -0.56, 0.0), V3::new(-0.26, -0.56, 0.22), V3::new(-0.24, -0.555, 0.50), V3::new(-0.14, -0.54, 0.70), eye - look * 0.055], 45);
        let mut m = Mesh::default();
        for w in way.windows(2) {
            let long = (w[1] - w[0]).norm();
            m.add(&disc(0.0068, 0.0, long * 0.80, long * 0.2, 14), &put(w[1] - w[0], w[0]));
            m.add(&disc(0.0052, 0.0, long, 0.0, 10), &put(w[1] - w[0], w[0]));
        }
        m
    });
    s.part("webcam arm", g, m, Mat::Dark, w, vec![], none);
    let m = s.mesh("webcam foot", || lathe(&[[0.0, 0.0], [0.050, 0.0], [0.050, 0.006], [0.046, 0.010], [0.014, 0.014], [0.011, 0.030], [0.0, 0.030]], 60));
    s.part("webcam arm", g, m, Mat::Steel, w, vec![Link::Fix(at(-0.26, -0.56, 0.0))], none);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::parts::Posture;
    use mimicwright_core::arm::Arm;

    #[test]
    fn everything_is_closed_and_looks_outwards() {
        let mut s = Shop::default();
        crate::robot::robot(&mut s);
        let own = s.parts.len();
        bench(&mut s);
        println!("{own} parts in the arm, {} with the bench, {} meshes, {} triangles", s.parts.len(), s.meshes.len(), s.triangles());
        let mut bad = Vec::new();
        for p in &s.parts {
            let m = &s.meshes[p.mesh];
            assert!(m.at.iter().flatten().chain(m.normal.iter().flatten()).all(|v| v.is_finite()), "{}", p.name);
            if m.triangles() < 4 || m.volume() <= 0.0 {
                bad.push((p.name, m.triangles(), m.volume()));
            }
        }
        for k in Kind::ALL {
            for (i, (m, _)) in thing(k, false).iter().enumerate() {
                assert!(m.volume() > 0.0, "{k:?} {i}");
            }
        }
        bad.dedup();
        assert!(bad.is_empty(), "{bad:?}");
    }

    #[test]
    fn the_drawn_fingers_are_where_the_physics_thinks() {
        let mut s = Shop::default();
        crate::robot::robot(&mut s);
        let arm = Arm::six();
        let pose = Posture::new(&arm, &arm.rest, 0.030, 0.0);
        let back = arm.hand_at(&arm.rest).inverse();
        let hand = mimicwright_core::physics::Hand::default();
        for p in s.parts.iter().filter(|p| p.name == "rubber pad" || p.name == "finger") {
            let at = back * pose.place(p, &s.belts);
            for v in &s.meshes[p.mesh].at {
                let q = at * V3::new(v[0].into(), v[1].into(), v[2].into());
                assert!(q.x.abs() > 0.0299 && q.z < hand.tip + 1e-4 && q.y.abs() < hand.width / 2.0 + 4e-4, "{q:?}");
            }
        }
    }
}
