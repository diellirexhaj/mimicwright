//! What can stand on the bench: shapes for touching, masses, and where a hand can hold them.

use crate::math::{Pose, V3};
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug)]
pub enum Shape {
    /// Around z from `-h` to `h`, with a radius at the bottom and one at the top.
    Cone { low: f64, high: f64, h: f64 },
    /// Half sizes.
    Block(V3),
    /// A plate standing on z = 0: flat inside `flat`, then rising to the rim.
    Dish { flat: f64, rim: f64, low: f64, high: f64 },
}

#[derive(Clone, Debug)]
pub struct Solid {
    pub shape: Shape,
    pub at: Pose,
}

impl Shape {
    /// How deep a point is inside, and the shortest way out.
    #[inline]
    pub fn deep(&self, p: V3) -> Option<(V3, f64)> {
        match *self {
            Shape::Block(s) => {
                let d = s - p.abs();
                if d.x <= 0.0 || d.y <= 0.0 || d.z <= 0.0 {
                    return None;
                }
                let i = d.imin();
                let mut n = V3::zeros();
                n[i] = if p[i] < 0.0 { -1.0 } else { 1.0 };
                Some((n, d[i]))
            }
            Shape::Cone { low, high, h } => {
                let up = h - p.z.abs();
                if up <= 0.0 {
                    return None;
                }
                let k = (high - low) / (2.0 * h);
                let r = p.xy().norm();
                let side = (low + high) * 0.5 + k * p.z - r;
                if side <= 0.0 {
                    return None;
                }
                if up < side || r < 1e-9 {
                    Some((V3::new(0.0, 0.0, p.z.signum()), up))
                } else {
                    Some((V3::new(p.x / r, p.y / r, -k).normalize(), side))
                }
            }
            Shape::Dish { flat, rim, low, high } => {
                if p.z <= 0.0 || p.z >= high {
                    return None;
                }
                let r = p.xy().norm();
                if r >= rim {
                    return None;
                }
                let k = (high - low) / (rim - flat);
                let top = if r > flat { low + k * (r - flat) } else { low };
                let up = top - p.z;
                if up <= 0.0 {
                    return None;
                }
                if rim - r < up {
                    return Some((V3::new(p.x / r, p.y / r, 0.0), rim - r));
                }
                let n = if r > flat { V3::new(-k * p.x / r, -k * p.y / r, 1.0).normalize() } else { V3::z() };
                Some((n, up * n.z))
            }
        }
    }

    /// Whether a point is inside, or nearer than `margin` to it. A negative margin allows to enter a bit.
    pub fn near(&self, p: V3, margin: f64) -> bool {
        match *self {
            Shape::Block(s) => (0..3).all(|i| p[i].abs() < s[i] + margin),
            Shape::Cone { low, high, h } => p.z.abs() < h + margin && p.xy().norm() < (low + high) * 0.5 + (high - low) / (2.0 * h) * p.z + margin,
            Shape::Dish { flat, rim, low, high } => {
                let r = p.xy().norm();
                r < rim + margin && p.z < margin + low + ((r - flat) / (rim - flat)).clamp(0.0, 1.0) * (high - low)
            }
        }
    }

    pub fn reach(&self) -> f64 {
        match *self {
            Shape::Cone { low, high, h } => low.max(high).hypot(h),
            Shape::Block(s) => s.norm(),
            Shape::Dish { rim, high, .. } => rim.hypot(high),
        }
    }

    /// Points on the surface, about `gap` apart.
    pub fn skin(&self, gap: f64, out: &mut Vec<V3>) {
        let mut ring = |r: f64, z: f64| {
            let n = ((std::f64::consts::TAU * r / gap).ceil() as usize).max(1);
            for i in 0..n {
                let a = i as f64 / n as f64 * std::f64::consts::TAU;
                out.push(V3::new(r * a.cos(), r * a.sin(), z));
            }
        };
        match *self {
            Shape::Cone { low, high, h } => {
                let n = (2.0 * h / gap).ceil() as usize;
                for i in 0..=n {
                    let t = i as f64 / n as f64;
                    ring(low + (high - low) * t, -h + 2.0 * h * t);
                }
                for (r, z) in [(low, -h), (high, h)] {
                    for k in 1..=(r / (gap * 2.0)) as usize {
                        ring(r - k as f64 * gap * 2.0, z);
                    }
                }
            }
            Shape::Dish { flat, rim, low, high } => {
                for r in [flat * 0.5, flat] {
                    ring(r, 0.0);
                }
                ring(rim, high);
                ring(flat * 0.6, low);
            }
            Shape::Block(s) => {
                let n = s.map(|v| ((2.0 * v / gap).ceil() as i32).max(1));
                for x in 0..=n.x {
                    for y in 0..=n.y {
                        for z in 0..=n.z {
                            if x == 0 || x == n.x || y == 0 || y == n.y || z == 0 || z == n.z {
                                out.push(V3::new(
                                    s.x * (2.0 * x as f64 / n.x as f64 - 1.0),
                                    s.y * (2.0 * y as f64 / n.y as f64 - 1.0),
                                    s.z * (2.0 * z as f64 / n.z as f64 - 1.0),
                                ));
                            }
                        }
                    }
                }
            }
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Kind {
    Cup,
    Plate,
    Can,
    Bin,
    Cube,
    Tray,
    Shaker,
}

impl Kind {
    pub const ALL: [Kind; 7] = [Kind::Cup, Kind::Plate, Kind::Can, Kind::Bin, Kind::Cube, Kind::Tray, Kind::Shaker];

    pub fn name(self) -> &'static str {
        match self {
            Kind::Cup => "cup",
            Kind::Plate => "plate",
            Kind::Can => "can",
            Kind::Bin => "bin",
            Kind::Cube => "cube",
            Kind::Tray => "tray",
            Kind::Shaker => "shaker",
        }
    }
    pub fn height(self) -> f64 {
        match self {
            Kind::Cup => 0.062,
            Kind::Plate => 0.012,
            Kind::Can => 0.115,
            Kind::Bin => 0.130,
            Kind::Cube => 0.040,
            Kind::Tray => 0.014,
            Kind::Shaker => 0.105,
        }
    }
    /// Radius of a circle around everything, seen from above.
    pub fn radius(self) -> f64 {
        match self {
            Kind::Cup => 0.032,
            Kind::Plate => 0.075,
            Kind::Can => 0.033,
            Kind::Bin => 0.115,
            Kind::Cube => 0.0283,
            Kind::Tray => 0.125,
            Kind::Shaker => 0.024,
        }
    }
    /// How wide it is where fingers hold it.
    pub fn width(self) -> f64 {
        match self {
            Kind::Cup => 0.061,
            Kind::Can => 0.066,
            Kind::Cube => 0.040,
            Kind::Shaker => 0.046,
            _ => 0.2,
        }
    }
    /// Height of the surface that carries other things.
    pub fn top(self) -> f64 {
        match self {
            Kind::Plate | Kind::Tray => 0.004,
            Kind::Bin => 0.005,
            other => other.height(),
        }
    }
    /// Things can be put onto it or into it, within this distance of its middle.
    pub fn holds(self) -> Option<f64> {
        match self {
            Kind::Plate => Some(0.040),
            Kind::Bin => Some(0.060),
            Kind::Cube => Some(0.018),
            Kind::Tray => Some(0.085),
            _ => None,
        }
    }
    pub fn round(self) -> bool {
        matches!(self, Kind::Plate | Kind::Can | Kind::Shaker)
    }
    pub fn mass(self) -> f64 {
        match self {
            Kind::Cup => 0.140,
            Kind::Plate => 0.190,
            Kind::Can => 0.030,
            Kind::Bin => 0.650,
            Kind::Cube => 0.045,
            Kind::Tray => 0.420,
            Kind::Shaker => 0.160,
        }
    }
    /// Directions in which fingers may close, seen from the thing itself. Everything within the
    /// second number of the first is fine. The handle of a cup is at angle zero.
    pub fn grips(self) -> &'static [(f64, f64)] {
        const Q: f64 = std::f64::consts::FRAC_PI_2;
        match self {
            Kind::Cup => &[(Q, 0.85)],
            Kind::Cube => &[(0.0, 0.05), (Q, 0.05)],
            _ => &[(0.0, 9.0)],
        }
    }

    /// Solids with the origin in the middle of the footprint.
    pub fn solids(self) -> Vec<Solid> {
        let at = |x: f64, y: f64, z: f64| Pose::shift(V3::new(x, y, z));
        let cone = |low, high, tall: f64| vec![Solid { shape: Shape::Cone { low, high, h: tall / 2.0 }, at: at(0.0, 0.0, tall / 2.0) }];
        let wall = |x: f64, y: f64, sx: f64, sy: f64, tall: f64| Solid { shape: Shape::Block(V3::new(sx, sy, tall / 2.0)), at: at(x, y, tall / 2.0) };
        match self {
            Kind::Cup => {
                let mut v = cone(0.0300, 0.0315, 0.062);
                v.push(Solid { shape: Shape::Block(V3::new(0.010, 0.0035, 0.017)), at: at(0.040, 0.0, 0.032) });
                v
            }
            Kind::Can => cone(0.0330, 0.0330, 0.115),
            Kind::Shaker => cone(0.0240, 0.0220, 0.105),
            Kind::Plate => vec![Solid { shape: Shape::Dish { flat: 0.047, rim: 0.075, low: 0.004, high: 0.012 }, at: Pose::identity() }],
            Kind::Cube => vec![wall(0.0, 0.0, 0.020, 0.020, 0.040)],
            Kind::Bin => vec![
                Solid { shape: Shape::Block(V3::new(0.081, 0.081, 0.0025)), at: at(0.0, 0.0, 0.0025) },
                wall(0.077, 0.0, 0.004, 0.081, 0.130),
                wall(-0.077, 0.0, 0.004, 0.081, 0.130),
                wall(0.0, 0.077, 0.073, 0.004, 0.130),
                wall(0.0, -0.077, 0.073, 0.004, 0.130),
            ],
            Kind::Tray => vec![
                Solid { shape: Shape::Block(V3::new(0.100, 0.075, 0.002)), at: at(0.0, 0.0, 0.002) },
                wall(0.0975, 0.0, 0.0025, 0.075, 0.014),
                wall(-0.0975, 0.0, 0.0025, 0.075, 0.014),
                wall(0.0, 0.0725, 0.095, 0.0025, 0.014),
                wall(0.0, -0.0725, 0.095, 0.0025, 0.014),
            ],
        }
    }

    /// Whether mass is at this place. The shapes for touching are filled, a real cup is not.
    pub fn hollow(self, p: V3) -> bool {
        match self {
            Kind::Cup => p.z > 0.006 && p.xy().norm() < 0.0275,
            Kind::Can => p.z > 0.002 && p.z < 0.113 && p.xy().norm() < 0.0315,
            _ => false,
        }
    }
}

/// A thing on the bench: where the middle of its footprint is, and how it is turned.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Item {
    pub kind: Kind,
    pub x: f64,
    pub y: f64,
    pub yaw: f64,
    /// Height of its lowest side.
    #[serde(default)]
    pub z: f64,
}

impl Item {
    pub fn new(kind: Kind, x: f64, y: f64, yaw: f64) -> Self {
        Self { kind, x, y, yaw, z: 0.0 }
    }
    pub fn at(&self) -> V3 {
        V3::new(self.x, self.y, self.z)
    }
    pub fn pose(&self) -> Pose {
        Pose { r: crate::math::exp(V3::z() * self.yaw), t: self.at() }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_surface_point_is_on_the_edge() {
        for k in Kind::ALL {
            for s in k.solids() {
                let mut v = Vec::new();
                s.shape.skin(0.006, &mut v);
                assert!(v.len() > 20);
                for p in v {
                    assert!(s.shape.deep(p * 1.02 + (p - V3::new(0.0, 0.0, 0.0)).normalize() * 1e-3).is_none_or(|(_, d)| d < 6e-3), "{k:?}");
                }
            }
        }
    }
}
