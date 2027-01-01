//! The picture on the oscilloscope that stands on the bench: the torque of all motors, live.

use crate::look::JOINT;
use mimicwright_core::arm::Arm;
use mimicwright_core::plan::DT;
use mimicwright_core::run::Record;

const W: usize = 420;
const H: usize = 288;

pub fn picture(arm: &Arm, r: &Record, t: f64) -> (u32, u32, Vec<u8>) {
    let mut c = vec![[0.004f32, 0.010, 0.012]; W * H];
    for y in 0..H {
        for x in 0..W {
            let (a, b) = (x % 42 == 0 && x > 0, y % 36 == 0 && y > 0);
            if a || b {
                c[y * W + x] = if x == W / 2 || y == H / 2 { [0.05, 0.085, 0.09] } else { [0.018, 0.032, 0.036] };
            }
        }
    }
    // Three seconds, the newest on the right.
    let long = 3.0;
    for (k, j) in arm.joints.iter().enumerate() {
        let color = [JOINT[k].r(), JOINT[k].g(), JOINT[k].b()].map(|v| (f32::from(v) / 255.0).powf(2.2));
        let most = r.shots.iter().map(|s| s.tau[k].abs()).fold(0.05 * j.torque, f64::max);
        let mut before: Option<f64> = None;
        for x in 0..W - 8 {
            let at = t - long * (1.0 - x as f64 / (W - 8) as f64);
            if at < 0.0 {
                continue;
            }
            let s = &r.shots[((at / DT) as usize).min(r.shots.len() - 1)];
            // Every motor has its own lane.
            let mid = H as f64 * (k as f64 + 0.5) / arm.len() as f64;
            let y = mid - s.tau[k] / most * 21.0;
            let from = before.unwrap_or(y);
            let (a, b) = (from.min(y), from.max(y));
            for yy in ((a - 3.0).max(0.0) as usize)..=((b + 3.0) as usize).min(H - 1) {
                let far = (a - yy as f64).max(yy as f64 - b).max(0.0);
                let light = (-far * far * 0.9).exp() as f32 * (0.35 + 0.65 * x as f32 / W as f32);
                for (d, v) in c[yy * W + x].iter_mut().zip(color) {
                    *d += v * light * 1.3;
                }
            }
            before = Some(y);
        }
    }
    (W as u32, H as u32, c.iter().flat_map(|p| [p[0], p[1], p[2], 1.0].map(|v| (v.clamp(0.0, 1.0) * 255.0) as u8)).collect())
}
