//! What every model here is made of: parts that hang on a joint, turn with gear ratios, move apart in
//! the exploded view and can be cut open.

use crate::mesh::Mesh;
use mimicwright_core::math::{Pose, V3, exp};
use std::collections::HashMap;

/// Surfaces. The number is the place in the table of the renderer.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[repr(u8)]
pub enum Mat {
    Shell,
    Accent,
    Dark,
    Steel,
    Chrome,
    Brass,
    Copper,
    Lamination,
    MagnetN,
    MagnetS,
    Rubber,
    Board,
    Chip,
    Gold,
    White,
    Red,
    Blue,
    Yellow,
    Wood,
    Plank,
    Mat,
    Ceramic,
    Tin,
    Glove,
    Screen,
    Lamp,
    Peg,
    Aluminium,
    Green,
    Glow,
    Paper,
    Sleeve,
    CubeA,
    CubeB,
    Bin,
    Tray,
    Print,
    Room,
}

/// Where a part hangs.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Frame {
    /// The bench
    World,
    /// After this many joints
    Joint(u8),
    Left,
    Right,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Link {
    Fix(Pose),
    /// Around z: angle of a joint times a ratio, plus a phase.
    Turn(u8, f64, f64),
    /// Around z, driven by the fingers: half opening in metres times a ratio.
    Finger(f64, f64),
    /// On a belt: joint, ratio from angle to metres, metres from the start, which belt.
    Belt(u8, f64, f64, u8),
}

/// How a part opens in the cutaway, in the frame of its own mesh.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Cut {
    No,
    /// A piece of cake around z: middle and half width, in radians.
    Wedge(f32, f32),
    /// Everything beyond a plane.
    Side([f32; 3], f32),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Group {
    Shells,
    Screws,
    Bearings,
    Gears,
    Motors,
    Electronics,
    Belts,
    Fingers,
    Bench,
}

impl Group {
    pub const ALL: [Group; 9] = [Group::Shells, Group::Screws, Group::Bearings, Group::Gears, Group::Motors, Group::Electronics, Group::Belts, Group::Fingers, Group::Bench];
    pub fn name(self) -> &'static str {
        ["housings", "screws", "bearings", "gears", "motors", "electronics", "belts and cables", "gripper", "bench"][self as usize]
    }
}

#[derive(Clone, Debug)]
pub struct Part {
    pub mesh: usize,
    pub mat: Mat,
    pub frame: Frame,
    pub links: Vec<Link>,
    /// Way in the exploded view, in the frame it hangs on.
    pub burst: V3,
    pub cut: Cut,
    pub group: Group,
    pub name: &'static str,
}

/// A closed belt around two wheels, in the frame of its carrier: x across, z along.
#[derive(Clone, Copy, Debug)]
pub struct Loop {
    pub from: V3,
    pub to: V3,
    pub r: f64,
}

impl Loop {
    pub fn long(&self) -> f64 {
        2.0 * (self.to - self.from).norm() + std::f64::consts::TAU * self.r
    }
    /// Pose at a distance along the belt. x goes along it, z out of it.
    pub fn at(&self, s: f64) -> Pose {
        use std::f64::consts::PI;
        let span = (self.to - self.from).norm();
        let s = s.rem_euclid(self.long());
        let up = (self.to - self.from) / span;
        let out = V3::y().cross(&up);
        let bow = PI * self.r;
        let (c, a) = if s < span {
            (self.from + up * s, 0.0)
        } else if s < span + bow {
            (self.to, (s - span) / self.r)
        } else if s < 2.0 * span + bow {
            (self.to - up * (s - span - bow), PI)
        } else {
            (self.from, PI + (s - 2.0 * span - bow) / self.r)
        };
        let along = up * a.cos() - out * a.sin();
        let away = out * a.cos() + up * a.sin();
        Pose { r: mimicwright_core::math::M3::from_columns(&[along, away.cross(&along), away]), t: c + away * self.r }
    }
}

#[derive(Default)]
pub struct Shop {
    pub meshes: Vec<Mesh>,
    pub parts: Vec<Part>,
    pub belts: Vec<Loop>,
    names: HashMap<String, usize>,
}

impl Shop {
    /// Makes a mesh once and gives its number.
    pub fn mesh(&mut self, key: impl Into<String>, make: impl FnOnce() -> Mesh) -> usize {
        let key = key.into();
        if let Some(i) = self.names.get(&key) {
            return *i;
        }
        self.meshes.push(make());
        self.names.insert(key, self.meshes.len() - 1);
        self.meshes.len() - 1
    }
    pub fn part(&mut self, name: &'static str, group: Group, mesh: usize, mat: Mat, frame: Frame, links: Vec<Link>, burst: V3) -> &mut Part {
        self.parts.push(Part { mesh, mat, frame, links, burst, cut: Cut::No, group, name });
        self.parts.last_mut().unwrap()
    }
    pub fn triangles(&self) -> usize {
        self.parts.iter().map(|p| self.meshes[p.mesh].triangles()).sum()
    }
}

/// Everything that decides where the parts are.
#[derive(Clone, Debug)]
pub struct Posture {
    pub q: Vec<f64>,
    pub half: f64,
    /// From 0 to 1.
    pub burst: f64,
    /// Frames of the joints 0 to 6. The first is the foot.
    pub frames: Vec<Pose>,
}

impl Posture {
    pub fn new(arm: &mimicwright_core::arm::Arm, q: &[f64], half: f64, burst: f64) -> Self {
        // In the exploded view the links move apart along their own axis as well.
        let gaps = [0.0, 0.10, 0.03, 0.05, 0.13, 0.10, 0.11];
        let mut frames = vec![Pose::identity()];
        let mut at = Pose::identity();
        for (i, (j, a)) in arm.joints.iter().zip(q).enumerate() {
            at = at * Pose::shift(V3::z() * gaps[(i + 1).min(6)] * burst) * j.at * Pose::turn(j.axis * *a);
            frames.push(at);
        }
        Self { q: q.to_vec(), half, burst, frames }
    }

    pub fn frame(&self, f: Frame) -> Pose {
        match f {
            Frame::World => Pose::identity(),
            Frame::Joint(k) => self.frames[k as usize],
            Frame::Left => self.frames[6] * Pose::shift(V3::x() * self.half),
            Frame::Right => self.frames[6] * Pose { r: exp(V3::z() * std::f64::consts::PI), t: V3::x() * -self.half },
        }
    }

    pub fn place(&self, p: &Part, belts: &[Loop]) -> Pose {
        let mut at = self.frame(p.frame) * Pose::shift(p.burst * self.burst);
        for l in &p.links {
            at = at
                * match *l {
                    Link::Fix(p) => p,
                    Link::Turn(j, ratio, phase) => turned(self.q[j as usize] * ratio + phase),
                    Link::Finger(ratio, phase) => turned(self.half * ratio + phase),
                    Link::Belt(j, ratio, s, belt) => belts[belt as usize].at(self.q[j as usize] * ratio + s),
                };
        }
        at
    }
}

pub fn turned(a: f64) -> Pose {
    Pose::turn(V3::z() * a)
}
