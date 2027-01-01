//! Vectors, poses, random numbers and small least squares.

use nalgebra::{DMatrix, DVector, Matrix3, Rotation3, Vector2, Vector3};
use serde::{Deserialize, Serialize};

pub type V2 = Vector2<f64>;
pub type V3 = Vector3<f64>;
pub type M3 = Matrix3<f64>;

/// The matrix that does the same as a cross product with `v`.
pub fn cross(v: V3) -> M3 {
    M3::new(0.0, -v.z, v.y, v.z, 0.0, -v.x, -v.y, v.x, 0.0)
}

/// Rotation by the length of `w` around its direction.
pub fn exp(w: V3) -> M3 {
    let a = w.norm();
    if a < 1e-9 {
        return M3::identity() + cross(w);
    }
    let k = cross(w / a);
    M3::identity() + k * a.sin() + k * k * (1.0 - a.cos())
}

/// The other way round.
pub fn log(r: &M3) -> V3 {
    let v = V3::new(r[(2, 1)] - r[(1, 2)], r[(0, 2)] - r[(2, 0)], r[(1, 0)] - r[(0, 1)]) * 0.5;
    let (s, c) = (v.norm(), ((r.trace() - 1.0) * 0.5).clamp(-1.0, 1.0));
    let a = s.atan2(c);
    if s > 1e-7 {
        return v * (a / s);
    }
    if c > 0.0 {
        return v;
    }
    // Half a turn: the axis is the largest column of r + 1.
    let m = r + M3::identity();
    let col = (0..3).map(|i| m.column(i).into_owned()).max_by(|a, b| a.norm().total_cmp(&b.norm())).unwrap();
    col.normalize() * a
}

/// The nearest real rotation.
pub fn orthonormal(m: &M3) -> M3 {
    let svd = m.svd(true, true);
    let (u, v) = (svd.u.unwrap(), svd.v_t.unwrap());
    let d = (u * v).determinant().signum();
    u * M3::from_diagonal(&V3::new(1.0, 1.0, d)) * v
}

/// Takes points from one frame into another: `r * p + t`.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(from = "[f64; 6]", into = "[f64; 6]")]
pub struct Pose {
    pub r: M3,
    pub t: V3,
}

impl From<[f64; 6]> for Pose {
    fn from(v: [f64; 6]) -> Self {
        Self { r: exp(V3::new(v[0], v[1], v[2])), t: V3::new(v[3], v[4], v[5]) }
    }
}

impl From<Pose> for [f64; 6] {
    fn from(p: Pose) -> Self {
        let w = log(&p.r);
        [w.x, w.y, w.z, p.t.x, p.t.y, p.t.z]
    }
}

impl Default for Pose {
    fn default() -> Self {
        Self::identity()
    }
}

impl std::ops::Mul for Pose {
    type Output = Pose;
    fn mul(self, o: Pose) -> Pose {
        Pose { r: self.r * o.r, t: self.r * o.t + self.t }
    }
}

impl std::ops::Mul<V3> for Pose {
    type Output = V3;
    fn mul(self, p: V3) -> V3 {
        self.r * p + self.t
    }
}

impl Pose {
    pub fn new(r: M3, t: V3) -> Self {
        Self { r, t }
    }
    pub fn identity() -> Self {
        Self { r: M3::identity(), t: V3::zeros() }
    }
    pub fn shift(t: V3) -> Self {
        Self { r: M3::identity(), t }
    }
    pub fn turn(w: V3) -> Self {
        Self { r: exp(w), t: V3::zeros() }
    }
    pub fn inverse(&self) -> Self {
        let r = self.r.transpose();
        Self { r, t: -(r * self.t) }
    }
    /// A small step in the frame that the pose leads to.
    pub fn nudged(&self, w: V3, t: V3) -> Self {
        let r = exp(w);
        Self { r: orthonormal(&(r * self.r)), t: r * self.t + t }
    }
    /// Seen from `eye`, looking at `at`, with `up` upwards in the picture. Takes the world into the camera.
    pub fn look(eye: V3, at: V3, up: V3) -> Self {
        let z = (at - eye).normalize();
        let x = z.cross(&up).normalize();
        let y = z.cross(&x);
        let r = M3::from_rows(&[x.transpose(), y.transpose(), z.transpose()]);
        Self { r, t: -(r * eye) }
    }
    /// Angle to another pose.
    pub fn angle_to(&self, o: &Pose) -> f64 {
        log(&(self.r.transpose() * o.r)).norm()
    }
}

/// Turn around z, then y, then x, as `rpy` in robot descriptions.
pub fn rpy(roll: f64, pitch: f64, yaw: f64) -> M3 {
    Rotation3::from_euler_angles(roll, pitch, yaw).into_inner()
}

/// xoshiro256++, so that a seed gives the same scene on every computer.
#[derive(Clone, Debug)]
pub struct Rng([u64; 4]);

impl Rng {
    pub fn new(seed: u64) -> Self {
        let mut z = seed;
        Self(std::array::from_fn(|_| {
            z = z.wrapping_add(0x9e3779b97f4a7c15);
            let mut x = z;
            x = (x ^ (x >> 30)).wrapping_mul(0xbf58476d1ce4e5b9);
            x = (x ^ (x >> 27)).wrapping_mul(0x94d049bb133111eb);
            x ^ (x >> 31)
        }))
    }
    pub fn bits(&mut self) -> u64 {
        let s = &mut self.0;
        let out = s[0].wrapping_add(s[3]).rotate_left(23).wrapping_add(s[0]);
        let t = s[1] << 17;
        s[2] ^= s[0];
        s[3] ^= s[1];
        s[1] ^= s[2];
        s[0] ^= s[3];
        s[2] ^= t;
        s[3] = s[3].rotate_left(45);
        out
    }
    /// From 0 to 1.
    pub fn unit(&mut self) -> f64 {
        (self.bits() >> 11) as f64 / (1u64 << 53) as f64
    }
    pub fn range(&mut self, a: f64, b: f64) -> f64 {
        a + (b - a) * self.unit()
    }
    pub fn below(&mut self, n: usize) -> usize {
        (self.unit() * n as f64) as usize
    }
    /// Bell curve with spread 1.
    pub fn normal(&mut self) -> f64 {
        (-2.0 * (1.0 - self.unit()).ln()).sqrt() * (std::f64::consts::TAU * self.unit()).cos()
    }
    pub fn vector(&mut self, spread: f64) -> V3 {
        V3::new(self.normal(), self.normal(), self.normal()) * spread
    }
}

/// Least squares with a numeric derivative, for problems with few unknowns. Returns the unknowns and
/// their covariance, scaled by how well it fits.
pub fn fit(start: DVector<f64>, steps: usize, mut f: impl FnMut(&DVector<f64>) -> DVector<f64>) -> (DVector<f64>, DMatrix<f64>) {
    let n = start.len();
    let (mut x, mut damp) = (start, 1e-4);
    let mut r = f(&x);
    let mut h = DMatrix::zeros(n, n);
    for _ in 0..steps {
        let mut j = DMatrix::zeros(r.len(), n);
        for k in 0..n {
            let e = 1e-6 * x[k].abs().max(1e-2);
            let mut y = x.clone();
            y[k] += e;
            j.set_column(k, &((f(&y) - &r) / e));
        }
        h = j.transpose() * &j;
        let g = j.transpose() * &r;
        let mut better = false;
        for _ in 0..8 {
            let mut a = h.clone();
            for k in 0..n {
                a[(k, k)] += damp * (h[(k, k)] + 1e-12);
            }
            let Some(c) = a.cholesky() else {
                damp *= 10.0;
                continue;
            };
            let y = &x - c.solve(&g);
            let q = f(&y);
            if q.norm_squared() < r.norm_squared() {
                let gain = r.norm_squared() - q.norm_squared();
                better = gain > 1e-10 * r.norm_squared();
                (x, r) = (y, q);
                damp = (damp * 0.2).max(1e-9);
                break;
            }
            damp *= 10.0;
        }
        if !better {
            break;
        }
    }
    let free = r.len().saturating_sub(n).max(1);
    let cov = h.try_inverse().unwrap_or_else(|| DMatrix::identity(n, n) * f64::INFINITY) * (r.norm_squared() / free as f64);
    (x, cov)
}

/// The value below which `q` of all values lie. Sorts them.
pub fn quantile(v: &mut [f64], q: f64) -> f64 {
    if v.is_empty() {
        return f64::NAN;
    }
    let at = ((v.len() - 1) as f64 * q).clamp(0.0, (v.len() - 1) as f64);
    v.sort_unstable_by(f64::total_cmp);
    let (i, f) = (at as usize, at.fract());
    v[i] + (v[(i + 1).min(v.len() - 1)] - v[i]) * f
}

pub fn median(v: &mut [f64]) -> f64 {
    quantile(v, 0.5)
}

/// The range in which the true share lies with 95 % confidence, for `k` successes in `n` tries (Wilson).
pub fn share(k: usize, n: usize) -> [f64; 2] {
    if n == 0 {
        return [0.0, 1.0];
    }
    let (n, p, z) = (n as f64, k as f64 / n as f64, 1.959964);
    let mid = (p + z * z / (2.0 * n)) / (1.0 + z * z / n);
    let half = z * (p * (1.0 - p) / n + z * z / (4.0 * n * n)).sqrt() / (1.0 + z * z / n);
    [(mid - half).max(0.0), (mid + half).min(1.0)]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rotations_survive_the_round_trip() {
        let mut rng = Rng::new(1);
        for _ in 0..200 {
            let w = rng.vector(1.0);
            let w = if w.norm() > 3.1 { w.normalize() * 3.1 } else { w };
            assert!((log(&exp(w)) - w).norm() < 1e-6);
        }
        let half = V3::new(0.0, std::f64::consts::PI, 0.0);
        assert!((exp(log(&exp(half))) - exp(half)).norm() < 1e-6);
    }

    #[test]
    fn a_pose_and_its_inverse_cancel() {
        let p = Pose::from([0.3, -0.2, 0.9, 1.0, 2.0, -3.0]);
        let q = p * p.inverse();
        assert!((q.r - M3::identity()).norm() < 1e-12 && q.t.norm() < 1e-12);
    }

    #[test]
    fn shares_match_known_values() {
        // Wilson interval for 10 of 10 is 72.2 % to 100 %.
        let [a, b] = share(10, 10);
        assert!((a - 0.7225).abs() < 1e-3 && b > 0.999);
    }

    #[test]
    fn a_line_is_fitted() {
        let (x, _) = fit(DVector::from_vec(vec![0.0, 0.0]), 20, |p| DVector::from_fn(10, |i, _| p[0] + p[1] * i as f64 - (2.0 + 3.0 * i as f64)));
        assert!((x[0] - 2.0).abs() < 1e-6 && (x[1] - 3.0).abs() < 1e-6);
    }
}
