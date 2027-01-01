//! A hand in a work glove, melted together from the 21 points of a tracker.

use crate::mesh::{Mesh, field::*, melt, tube};
use mimicwright_core::hand::POINTS;
use mimicwright_core::math::V3;

/// Radius of the hand at every point.
const THICK: [f64; POINTS] = [0.0215, 0.0165, 0.0135, 0.0112, 0.0092, 0.0125, 0.0100, 0.0088, 0.0076, 0.0125, 0.0103, 0.0090, 0.0078, 0.0120, 0.0098, 0.0086, 0.0074, 0.0110, 0.0088, 0.0076, 0.0066];

/// The glove, and the sleeve behind it.
pub fn hand(p: &[V3; POINTS], cell: f64) -> [Mesh; 2] {
    let (mut low, mut high) = (V3::repeat(f64::MAX), V3::repeat(f64::MIN));
    for (q, r) in p.iter().zip(THICK) {
        low = low.inf(&(q - V3::repeat(r + 0.006)));
        high = high.sup(&(q + V3::repeat(r + 0.006)));
    }
    let palm = (p[5] + p[17]) / 2.0 - p[0];
    let across = p[17] - p[5];
    let back = across.cross(&palm).try_normalize(1e-9).unwrap_or(V3::z());
    // The forearm goes on in the direction of the palm, but flatter.
    let mut away = -palm.normalize();
    away.z = away.z.clamp(0.10, 0.62);
    let away = away.normalize();
    let cuff = p[0] + away * 0.045;
    low = low.inf(&(cuff - V3::repeat(0.036)));
    high = high.sup(&(cuff + V3::repeat(0.036)));
    let field = |x: V3| {
        let mut d = capsule(x, p[0], p[0] + away * 0.040, 0.0225, 0.0270);
        // The palm is a fan of flat bones.
        for (tip, r) in [(5, 0.0150), (9, 0.0155), (13, 0.0148), (17, 0.0130)] {
            d = join(d, capsule(x, p[0] - palm * 0.02, p[tip] - back * 0.004, 0.0190, r), 0.014);
        }
        d = join(d, capsule(x, p[1], p[2], THICK[1], THICK[2]), 0.018);
        // The muscle of the thumb, and the skin between thumb and index finger.
        d = join(d, capsule(x, p[1] * 0.6 + p[5] * 0.4, p[2] * 0.45 + p[5] * 0.55, 0.011, 0.0075), 0.016);
        d = join(d, capsule(x, p[2], p[3], THICK[2], THICK[3]), 0.005);
        d = join(d, capsule(x, p[3], p[4], THICK[3], THICK[4]), 0.004);
        let mut fingers = f64::MAX;
        for k in 1..5 {
            let i = 1 + 4 * k;
            let mut f = f64::MAX;
            for j in 0..3 {
                f = join(f, capsule(x, p[i + j], p[i + j + 1], THICK[i + j], THICK[i + j + 1]), 0.003);
            }
            // Folds of the glove at the joints.
            for j in 1..3 {
                let axis = (p[i + j + 1] - p[i + j - 1]).normalize();
                let s = (x - p[i + j]).dot(&axis);
                let near = (-(s / 0.007).powi(2)).exp() * (-(((x - p[i + j]).norm() - 0.010) / 0.006).max(0.0).powi(2)).exp();
                f += near * 0.00045 * (s * 2200.0).cos();
            }
            fingers = fingers.min(f);
        }
        join(d, fingers, 0.007)
    };
    let glove = melt(low, high, cell, field);
    // A sleeve with folds.
    let from = p[0] + away * 0.030;
    let way: Vec<V3> = (0..=40).map(|i| from + away * (i as f64 * 0.0085)).collect();
    let mut sleeve = tube(&way, 1.0, 40, false);
    for (i, w) in way.iter().enumerate() {
        for k in 0..=40 {
            let a = k as f64 / 40.0 * std::f64::consts::TAU;
            let s = i as f64 / 40.0;
            let r = 0.0325 + 0.016 * s + 0.0012 * (i as f64 * 1.1 + 1.6 * a.sin()).sin() * (1.0 - s * 0.5) - if i < 3 { 0.0015 } else { 0.0 };
            let n = &sleeve.normal[i * 41 + k];
            let n = V3::new(n[0].into(), n[1].into(), n[2].into());
            let q = w + n * r;
            sleeve.at[i * 41 + k] = [q.x as f32, q.y as f32, q.z as f32];
            let tilt = 0.0012 * 1.1 / 0.0085 * (i as f64 * 1.1 + 1.6 * a.sin()).cos() * (1.0 - s * 0.5);
            let m = (n - away * tilt).normalize();
            sleeve.normal[i * 41 + k] = [m.x as f32, m.y as f32, m.z as f32];
        }
    }
    // The lids still have the size of the pipe it was made from.
    for i in 41 * 41..sleeve.at.len() {
        let first = i < 41 * 41 + 42;
        let at = if first { way[0] } else { way[40] };
        let q = V3::new(sleeve.at[i][0].into(), sleeve.at[i][1].into(), sleeve.at[i][2].into());
        let q = at + (q - at) * if first { 0.031 } else { 0.0485 };
        sleeve.at[i] = [q.x as f32, q.y as f32, q.z as f32];
    }
    [glove, sleeve]
}
