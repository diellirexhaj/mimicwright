//! Finds one hand in a picture and puts it into the room above the bench.
//!
//! Two small networks of MediaPipe (Google, Apache-2.0, as ONNX files from OpenCV Zoo) do the seeing:
//! the first finds the palm in the whole picture, the second finds 21 points in a turned cutout. While
//! the hand stays in sight, the last points say where to cut and the first network rests.

use mimicwright_core::eye::{Lens, Picture};
use mimicwright_core::hand::POINTS;
use mimicwright_core::math::{M3, V3};
use rayon::prelude::*;
use tract_onnx::prelude::*;

type Net = Arc<TypedRunnableModel>;

const PALM: &[u8] = include_bytes!("../models/palm.onnx");
const HAND: &[u8] = include_bytes!("../models/hand.onnx");
/// Side of the pictures that the networks were trained on.
const PALM_SIDE: usize = 192;
const HAND_SIDE: usize = 224;

/// A hand in a picture.
#[derive(Clone, Debug, PartialEq)]
pub struct Seen {
    /// Pixels of the whole picture.
    pub points: [[f64; 2]; POINTS],
    /// Metres around the middle of the hand, as the camera sees it: right, down, ahead. Its size is
    /// that of an average hand.
    pub shape: [V3; POINTS],
    pub sure: f64,
}

/// A turned square in a picture.
#[derive(Clone, Copy, Debug)]
struct Cut {
    middle: [f64; 2],
    side: f64,
    /// Clockwise turn of the picture content, in radians.
    turn: f64,
}

pub struct Hands {
    palm: Net,
    hand: Net,
    next: Option<Cut>,
}

fn told(e: TractError) -> String {
    format!("the hand model does not run: {e:#}")
}

fn load(bytes: &[u8], side: usize) -> Result<Net, String> {
    let mut r = std::io::Cursor::new(bytes);
    let m = tract_onnx::onnx().model_for_read(&mut r).map_err(told)?;
    let m = m.with_input_fact(0, f32::fact([1, side, side, 3]).into()).map_err(told)?;
    m.into_optimized().and_then(|m| m.into_runnable()).map_err(told)
}

/// Colour between pixels, black outside.
fn sample(p: &Picture, x: f64, y: f64) -> [f32; 3] {
    let (x, y) = (x - 0.5, y - 0.5);
    let (i, j) = (x.floor(), y.floor());
    let (u, v) = ((x - i) as f32, (y - j) as f32);
    let at = |x: f64, y: f64| -> [f32; 3] {
        if x < 0.0 || y < 0.0 || x >= p.w as f64 || y >= p.h as f64 {
            return [0.0; 3];
        }
        let k = (y as usize * p.w + x as usize) * 3;
        [p.rgb[k], p.rgb[k + 1], p.rgb[k + 2]].map(f32::from)
    };
    let (a, b, c, d) = (at(i, j), at(i + 1.0, j), at(i, j + 1.0), at(i + 1.0, j + 1.0));
    std::array::from_fn(|k| ((a[k] * (1.0 - u) + b[k] * u) * (1.0 - v) + (c[k] * (1.0 - u) + d[k] * u) * v) / 255.0)
}

impl Cut {
    /// From the cutout, each side from -0.5 to 0.5, into the picture.
    fn out(&self, x: f64, y: f64) -> [f64; 2] {
        let (s, c) = self.turn.sin_cos();
        [self.middle[0] + (c * x - s * y) * self.side, self.middle[1] + (s * x + c * y) * self.side]
    }

    fn pixels(&self, p: &Picture, side: usize) -> Tensor {
        // Large pictures are averaged, otherwise thin fingers flicker.
        let fine = ((self.side / side as f64).round() as usize).clamp(1, 4);
        let all = (side * fine) as f64;
        let mut v = Vec::with_capacity(side * side * 3);
        for y in 0..side {
            for x in 0..side {
                let mut sum = [0.0f32; 3];
                for j in 0..fine {
                    for i in 0..fine {
                        let q = self.out(((x * fine + i) as f64 + 0.5) / all - 0.5, ((y * fine + j) as f64 + 0.5) / all - 0.5);
                        let s = sample(p, q[0], q[1]);
                        (0..3).for_each(|k| sum[k] += s[k]);
                    }
                }
                v.extend(sum.map(|s| s / (fine * fine) as f32));
            }
        }
        Tensor::from_shape(&[1, side, side, 3], &v).expect("the size fits")
    }

    /// Around points, with the line from `a` to `b` upright, shifted towards `b`.
    fn around(points: &[[f64; 2]], a: [f64; 2], b: [f64; 2], shift: f64, wider: f64) -> Self {
        let turn = (b[0] - a[0]).atan2(a[1] - b[1]);
        let (s, c) = turn.sin_cos();
        // In a frame that is turned with the hand.
        let (mut lo, mut hi) = ([f64::INFINITY; 2], [f64::NEG_INFINITY; 2]);
        for p in points {
            for (k, v) in [c * p[0] + s * p[1], c * p[1] - s * p[0]].into_iter().enumerate() {
                lo[k] = lo[k].min(v);
                hi[k] = hi[k].max(v);
            }
        }
        let (w, h) = (hi[0] - lo[0], hi[1] - lo[1]);
        let m = [(lo[0] + hi[0]) / 2.0, (lo[1] + hi[1]) / 2.0 - shift * h];
        Self { middle: [c * m[0] - s * m[1], s * m[0] + c * m[1]], side: w.max(h) * wider, turn }
    }
}

impl Hands {
    pub fn new() -> Result<Self, String> {
        Ok(Self { palm: load(PALM, PALM_SIDE)?, hand: load(HAND, HAND_SIDE)?, next: None })
    }

    fn run(net: &Net, input: Tensor) -> Result<Vec<Vec<f32>>, String> {
        let out = net.run(tvec!(input.into())).map_err(told)?;
        out.iter().map(|t| Ok(t.try_as_plain_ram().and_then(|t| t.as_slice::<f32>()).map_err(told)?.to_vec())).collect()
    }

    /// Looks for palms in one square of the picture: how sure, and where to cut.
    fn palm(&self, p: &Picture, square: Cut) -> Result<(f64, Cut), String> {
        let out = Self::run(&self.palm, square.pixels(p, PALM_SIDE))?;
        let (boxes, scores) = (&out[0], &out[1]);
        let (best, score) = scores.iter().enumerate().max_by(|a, b| a.1.total_cmp(b.1)).ok_or("the palm model said nothing")?;
        // Two guesses in each of 24 x 24 places, then six in each of 12 x 12.
        let (cell, n) = if best < 1152 { (best / 2, 24) } else { ((best - 1152) / 6, 12) };
        let anchor = [((cell % n) as f64 + 0.5) / n as f64, ((cell / n) as f64 + 0.5) / n as f64];
        let b = &boxes[best * 18..best * 18 + 18];
        let points: Vec<[f64; 2]> = (0..7)
            .map(|k| {
                let q = [0, 1].map(|i| f64::from(b[4 + 2 * k + i]) / PALM_SIDE as f64 + anchor[i] - 0.5);
                square.out(q[0], q[1])
            })
            .collect();
        Ok((1.0 / (1.0 + (-f64::from(*score)).exp()), Cut::around(&points, points[0], points[2], 0.4, 3.0)))
    }

    /// A hand over a bench is small in the picture, and the first network sees 192 pixels only. So it
    /// looks at the whole picture and at squares of two sizes that overlap.
    fn search(&self, p: &Picture) -> Result<Option<Seen>, String> {
        let (w, h) = (p.w as f64, p.h as f64);
        let mut squares = vec![Cut { middle: [w / 2.0, h / 2.0], side: w.max(h), turn: 0.0 }];
        for share in [0.5, 0.3] {
            let side = w * share;
            let steps = |long: f64| ((long / side - 1.0) / 0.6).ceil().max(0.0) as usize + 1;
            let (nx, ny) = (steps(w), steps(h));
            let at = |k: usize, n: usize, long: f64| if n == 1 { long / 2.0 } else { side / 2.0 + (long - side) * k as f64 / (n - 1) as f64 };
            squares.extend((0..nx * ny).map(|k| Cut { middle: [at(k % nx, nx, w), at(k / nx, ny, h)], side, turn: 0.0 }));
        }
        let mut palms = squares.par_iter().map(|s| self.palm(p, *s)).collect::<Result<Vec<_>, _>>()?;
        palms.retain(|c| c.0 > 0.45);
        palms.sort_by(|a, b| b.0.total_cmp(&a.0));
        palms.truncate(6);
        // Much looks like a palm. The second network knows better.
        let seen = palms.par_iter().map(|c| self.points(p, c.1)).collect::<Result<Vec<_>, _>>()?;
        Ok(seen.into_iter().max_by(|a, b| a.sure.total_cmp(&b.sure)))
    }

    fn points(&self, p: &Picture, cut: Cut) -> Result<Seen, String> {
        let out = Self::run(&self.hand, cut.pixels(p, HAND_SIDE))?;
        let (flat, room) = (&out[0], &out[3]);
        let (s, c) = cut.turn.sin_cos();
        let points = std::array::from_fn(|k| cut.out(f64::from(flat[k * 3]) / HAND_SIDE as f64 - 0.5, f64::from(flat[k * 3 + 1]) / HAND_SIDE as f64 - 0.5));
        let shape = std::array::from_fn(|k| {
            let v = [0, 1, 2].map(|i| f64::from(room[k * 3 + i]));
            V3::new(c * v[0] - s * v[1], s * v[0] + c * v[1], v[2])
        });
        Ok(Seen { points, shape, sure: f64::from(out[1][0]) })
    }

    pub fn find(&mut self, p: &Picture) -> Result<Option<Seen>, String> {
        const ENOUGH: f64 = 0.6;
        let mut seen = match self.next.take() {
            Some(cut) => Some(self.points(p, cut)?).filter(|s| s.sure > ENOUGH),
            None => None,
        };
        if seen.is_none() {
            seen = self.search(p)?.filter(|s| s.sure > ENOUGH);
        }
        self.next = seen.as_ref().map(|s| {
            let steady: Vec<[f64; 2]> = [0, 1, 2, 3, 5, 6, 9, 10, 13, 14, 17, 18].iter().map(|k| s.points[*k]).collect();
            Cut::around(&steady, s.points[0], s.points[9], 0.1, 2.0)
        });
        Ok(seen)
    }
}

/// Where the hand is over the bench. `size` is 1 for an average hand; a wrong size gives a wrong distance.
pub fn place(seen: &Seen, lens: &Lens, size: f64) -> Option<[V3; POINTS]> {
    let ray = |p: [f64; 2]| [(p[0] - lens.center.x) / lens.f, (p[1] - lens.center.y) / lens.f];
    // The network looks straight at its cutout, which is not where the camera looks.
    let m = seen.points.iter().fold([0.0; 2], |s, p| [s[0] + p[0] / POINTS as f64, s[1] + p[1] / POINTS as f64]);
    let m = ray(m);
    let z = V3::new(m[0], m[1], 1.0).normalize();
    let x = V3::y().cross(&z).normalize();
    let turn = M3::from_columns(&[x, z.cross(&x), z]);
    let shape = seen.shape.map(|v| turn * v * size);
    // (X + a) / (Z + c) = u and the same for y: linear in the three unknown numbers.
    let (mut a, mut b) = (M3::zeros(), V3::zeros());
    for (p, s) in seen.points.iter().zip(&shape) {
        let u = ray(*p);
        for (row, y) in [(V3::new(1.0, 0.0, -u[0]), u[0] * s.z - s.x), (V3::new(0.0, 1.0, -u[1]), u[1] * s.z - s.y)] {
            a += row * row.transpose();
            b += row * y;
        }
    }
    let t = a.lu().solve(&b)?;
    (t.z > 0.05 && t.z < 5.0).then(|| shape.map(|s| lens.r.transpose() * (s + t - lens.t)))
}

#[cfg(test)]
mod tests {
    use super::*;
    use mimicwright_core::hand::hand;

    #[test]
    fn a_known_hand_comes_back_to_its_place() {
        let lens = Lens::looking(V3::new(0.02, -0.52, 0.62), V3::new(0.3, 0.0, 0.05), 55.0, 1280, 720);
        let truth = hand(V3::new(0.35, 0.1, 0.09), 1.2, 0.06, 0.4);
        let camera = truth.map(|p| lens.r * p + lens.t);
        let middle = camera.iter().sum::<V3>() / POINTS as f64;
        let points = truth.map(|p| lens.project(p).map(|q| [q.x, q.y]).unwrap());
        // The cutout's view of it.
        let m = points.iter().fold([0.0; 2], |s, p| [s[0] + p[0] / 21.0, s[1] + p[1] / 21.0]);
        let z = V3::new((m[0] - lens.center.x) / lens.f, (m[1] - lens.center.y) / lens.f, 1.0).normalize();
        let x = V3::y().cross(&z).normalize();
        let turn = M3::from_columns(&[x, z.cross(&x), z]);
        let seen = Seen { points, shape: camera.map(|p| turn.transpose() * (p - middle)), sure: 1.0 };
        let got = place(&seen, &lens, 1.0).unwrap();
        for (a, b) in got.iter().zip(&truth) {
            assert!((a - b).norm() < 1e-6, "{a} {b}");
        }
    }

    #[test]
    fn an_empty_picture_has_no_hand() {
        let mut h = Hands::new().unwrap();
        let p = Picture { w: 640, h: 360, rgb: vec![120; 640 * 360 * 3] };
        assert!(h.find(&p).unwrap().is_none());
    }
}
