//! A human hand as 21 points, in the order that hand trackers use: wrist, then four points for each
//! finger from the palm to the tip, beginning with the thumb.

use crate::math::{Pose, V3, exp};

pub const POINTS: usize = 21;
pub const THUMB: usize = 4;
pub const INDEX: usize = 8;
pub const MIDDLE: usize = 12;
/// Lines between points that belong together.
pub const BONES: [(usize, usize); 21] = [
    (0, 1), (1, 2), (2, 3), (3, 4), (0, 5), (5, 6), (6, 7), (7, 8), (5, 9), (9, 10), (10, 11), (11, 12), (9, 13), (13, 14), (14, 15), (15, 16),
    (13, 17), (0, 17), (17, 18), (18, 19), (19, 20),
];

/// Roots of the fingers in the frame of a right hand. x goes from the thumb to the little finger, y
/// along the fingers, z out of the back of the hand.
const ROOTS: [[f64; 3]; 5] = [[-0.022, 0.024, -0.012], [-0.026, 0.092, 0.0], [-0.004, 0.097, 0.003], [0.017, 0.091, 0.001], [0.035, 0.080, -0.004]];
const LONG: [[f64; 3]; 5] = [[0.044, 0.034, 0.028], [0.043, 0.026, 0.023], [0.047, 0.030, 0.024], [0.043, 0.028, 0.024], [0.034, 0.021, 0.021]];

/// Angles of one finger: sideways, first and second bend. The third follows the second.
type Bend = [f64; 3];

fn finger(k: usize, b: Bend) -> [V3; 4] {
    let mut at = V3::from(ROOTS[k]);
    let mut r = if k == 0 {
        // The thumb starts beside the palm and bends across it.
        exp(V3::new(-0.75, 0.0, 0.0)) * exp(V3::new(0.0, 0.0, 0.62 + b[0]))
    } else {
        exp(V3::new(0.0, 0.0, b[0]))
    };
    let mut out = [at; 4];
    let bends = [b[1], b[2], b[2] * 0.65];
    for i in 0..3 {
        r *= exp(V3::new(-bends[i], 0.0, 0.0));
        at += r * V3::new(0.0, LONG[k][i], 0.0);
        out[i + 1] = at;
    }
    out
}

const LOW: [Bend; 2] = [[-0.9, -0.7, -0.3], [-0.35, -0.35, 0.02]];
const HIGH: [Bend; 2] = [[0.9, 0.9, 1.2], [0.35, 1.45, 1.75]];

/// Bends a finger so that its tip comes as near to a place as it can.
fn aim(k: usize, goal: V3, mut b: Bend) -> Bend {
    let (low, high) = (LOW[usize::from(k > 0)], HIGH[usize::from(k > 0)]);
    let tip = |b: Bend| finger(k, b)[3];
    for _ in 0..25 {
        let e = goal - tip(b);
        if e.norm() < 2e-4 {
            break;
        }
        let j = nalgebra::Matrix3::from_columns(&std::array::from_fn::<_, 3, _>(|i| {
            let mut c = b;
            c[i] += 1e-4;
            (tip(c) - tip(b)) / 1e-4
        }));
        let m = j * j.transpose() + nalgebra::Matrix3::identity() * 2e-6;
        let step = j.transpose() * m.try_inverse().unwrap_or_else(nalgebra::Matrix3::zeros) * e;
        for i in 0..3 {
            b[i] = (b[i] + step[i].clamp(-0.3, 0.3)).clamp(low[i], high[i]);
        }
    }
    b
}

/// The whole hand, holding or about to hold something: `at` is the middle between the fingertips, `yaw`
/// the direction from the thumb to the fingers, `gap` how far they are apart. The arm comes from the
/// side of the thumb, tipped by `pitch` from upright.
pub fn hand(at: V3, yaw: f64, gap: f64, pitch: f64) -> [V3; POINTS] {
    let turn = exp(V3::z() * yaw);
    let along = turn * V3::x();
    let side = turn * V3::y();
    let up = V3::z();
    // Fingers point down and forward, the back of the hand looks up and forward.
    let fingers = (along * pitch.sin() - up * pitch.cos()).normalize();
    let back = (along * pitch.cos() + up * pitch.sin()).normalize();
    let r = nalgebra::Matrix3::from_columns(&[fingers.cross(&back), fingers, back]);
    // With the fingers bent like this, the pinch is here in the frame of the hand.
    let pinch = V3::new(-0.012, 0.128, -0.050);
    let wrist = Pose { r, t: at - r * pinch };
    let to = |p: V3| wrist.inverse() * p;
    let half = gap / 2.0 + 0.006;
    let goals = [at - along * half, at + along * half + side * 0.011, at + along * half - side * 0.011, at + along * (half * 0.92) - side * 0.031 + up * 0.008, at + along * (half * 0.75) - side * 0.049 + up * 0.020];
    let mut out = [wrist.t; POINTS];
    for k in 0..5 {
        let b = aim(k, to(goals[k]), if k == 0 { [0.2, 0.2, 0.3] } else { [0.0, 0.7, 0.6] });
        for (i, p) in finger(k, b).into_iter().enumerate() {
            out[1 + 4 * k + i] = wrist * p;
        }
    }
    out
}

/// Middle between thumb and the first two fingers, how far they are apart, and the direction.
pub fn pinch(p: &[V3; POINTS]) -> (V3, f64, f64) {
    let far = (p[INDEX] + p[MIDDLE]) / 2.0;
    let d = far - p[THUMB];
    ((far + p[THUMB]) / 2.0, d.norm(), d.y.atan2(d.x))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_fingertips_come_where_they_should() {
        for gap in [0.02, 0.04, 0.066, 0.09] {
            for yaw in [-0.5, 0.0, 0.6] {
                let at = V3::new(0.4, 0.1, 0.05);
                let h = hand(at, yaw, gap, 0.75);
                let (m, g, y) = pinch(&h);
                assert!((m - at).norm() < 0.008, "{gap} {yaw}: {:?}", m - at);
                assert!((g - gap - 0.012).abs() < 0.016, "{gap}: {g}");
                assert!((y - yaw).abs() < 0.12, "{yaw}: {y}");
            }
        }
    }
}
