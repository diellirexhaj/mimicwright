//! Puts the arm, the bench, the things and the hand into views that the renderer draws.

use crate::draw::{Camera, View, numbers};
use mimicwright_core::arm::Arm;
use mimicwright_core::hand::POINTS;
use mimicwright_core::math::{Pose, V3};
use mimicwright_core::things::Kind;
use mimicwright_shop::mesh::{Mesh, ball, tube};
use mimicwright_shop::parts::{Cut, Frame, Group, Loop, Mat, Part, Posture, Shop};
use mimicwright_shop::robot::Cable;
use mimicwright_shop::{bench, robot, skin};
use std::collections::BTreeMap;
use std::sync::Arc;

pub struct Stage {
    pub meshes: Vec<Mesh>,
    pub parts: Vec<Part>,
    pub belts: Vec<Loop>,
    cables: Vec<Cable>,
    /// Meshes and surfaces of every kind of thing. Cubes have two colours.
    things: BTreeMap<(usize, bool), Vec<(usize, Mat)>>,
    /// Parts in the order of their meshes.
    order: Vec<usize>,
    pub arm_parts: usize,
    pub arm_triangles: usize,
    reach: Vec<f64>,
    room: usize,
}

/// How the arm is shown.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Look {
    /// From 0 to 1: moved apart, cut open, and how much of the housings can be seen through.
    pub burst: f64,
    pub cut: f64,
    pub glass: f64,
    /// This group shines.
    pub chosen: Option<Group>,
    /// Only this group is shown solid.
    pub only: Option<Group>,
}

impl Default for Look {
    fn default() -> Self {
        Self { burst: 0.0, cut: 0.0, glass: 0.0, chosen: None, only: None }
    }
}

/// One moment of the robot's bench.
pub struct Moment<'a> {
    pub q: &'a [f64],
    pub half: f64,
    pub things: &'a [(Kind, Pose)],
    /// Lines in the air: points, thickness, surface, light.
    pub lines: Vec<(Vec<V3>, f64, Mat, f32)>,
}

impl Default for Stage {
    fn default() -> Self {
        Self::new()
    }
}

impl Stage {
    pub fn new() -> Self {
        let mut shop = Shop::default();
        let cables = robot::robot(&mut shop);
        let arm_parts = shop.parts.len();
        let arm_triangles = shop.triangles();
        bench::bench(&mut shop);
        let Shop { mut meshes, parts, belts, .. } = shop;
        let mut things = BTreeMap::new();
        for kind in Kind::ALL {
            for second in [false, true] {
                if second && kind != Kind::Cube {
                    continue;
                }
                let list = bench::thing(kind, second)
                    .into_iter()
                    .map(|(m, mat)| {
                        meshes.push(m);
                        (meshes.len() - 1, mat)
                    })
                    .collect();
                things.insert((kind as usize, second), list);
            }
        }
        let room = meshes.len();
        meshes.push(ball(6.0, 48));
        let mut order: Vec<usize> = (0..parts.len()).collect();
        order.sort_by_key(|i| parts[*i].mesh);
        let reach = meshes.iter().map(|m| m.at.iter().map(|p| p[0].hypot(p[1]).hypot(p[2])).fold(0.0f32, f32::max).into()).collect();
        Self { meshes, parts, belts, cables, things, order, arm_parts, arm_triangles, reach, room }
    }

    fn put_things(&self, things: &[(Kind, Pose)], runs: &mut Vec<(u32, u32)>, out: &mut Vec<f32>) {
        let mut cubes = 0;
        for (kind, pose) in things {
            let second = *kind == Kind::Cube && {
                cubes += 1;
                cubes == 2
            };
            for (mesh, mat) in &self.things[&(*kind as usize, second)] {
                runs.push((*mesh as u32, 1));
                numbers(out, pose, [f32::from(*mat as u8), 0.0, 1.0, 0.0], [0.0; 4]);
            }
        }
    }

    fn put_room(&self, runs: &mut Vec<(u32, u32)>, out: &mut Vec<f32>) {
        runs.push((self.room as u32, 1));
        numbers(out, &Pose::identity(), [f32::from(Mat::Room as u8), 0.0, 1.0, 0.0], [0.0; 4]);
    }

    /// Parts that are too small to be seen from here are left out.
    fn put_parts(&self, camera: &Camera, height: f64, runs: &mut Vec<(u32, u32)>, out: &mut Vec<f32>, mut place: impl FnMut(&Part) -> Option<(Pose, [f32; 4], [f32; 4])>) {
        let scale = height / (2.0 * (camera.fov.to_radians() / 2.0).tan());
        for i in &self.order {
            let p = &self.parts[*i];
            let Some((pose, what, cut)) = place(p) else { continue };
            let far = (pose.t - camera.eye).norm() - self.reach[p.mesh];
            if far > 0.0 && self.reach[p.mesh] / far * scale < 0.55 {
                continue;
            }
            match runs.last_mut() {
                Some((m, n)) if *m == p.mesh as u32 => *n += 1,
                _ => runs.push((p.mesh as u32, 1)),
            }
            numbers(out, &pose, what, cut);
        }
    }

    /// The arm at its bench. `height` is the height of the picture in pixels.
    pub fn robot(&self, arm: &Arm, now: Moment, look: &Look, camera: Camera, height: f64, screen: Option<Arc<(u32, u32, Vec<u8>)>>) -> View {
        let posture = Posture::new(arm, now.q, now.half, look.burst);
        let (mut runs, mut out) = (Vec::new(), Vec::new());
        self.put_parts(&camera, height, &mut runs, &mut out, |p| {
            let mine = p.group != Group::Bench && p.frame != Frame::World;
            let mut solid = 1.0;
            if p.group == Group::Shells && mine {
                solid = 1.0 - look.glass * 0.93;
            }
            if let Some(g) = look.only
                && mine
                && p.group != g
            {
                solid = 0.07;
            }
            if solid < 0.02 {
                return None;
            }
            let shine = if mine && look.chosen == Some(p.group) { 1.0 } else { 0.0 };
            let c = look.cut as f32;
            let (kind, cut) = match p.cut {
                Cut::No => (0.0, [0.0; 4]),
                _ if c < 0.001 => (0.0, [0.0; 4]),
                Cut::Wedge(mid, half) => (1.0, [mid, half * c, 0.0, 0.0]),
                // The plane comes in from far outside.
                Cut::Side(n, at) => (2.0, [n[0], n[1], n[2], at + (1.0 - c) * 0.075]),
            };
            Some((posture.place(p, &self.belts), [f32::from(p.mat as u8), shine, solid as f32, kind], cut))
        });
        self.put_room(&mut runs, &mut out);
        self.put_things(now.things, &mut runs, &mut out);
        let mut loose: Vec<(Mesh, f32, f32)> = Vec::new();
        if look.only.is_none_or(|g| g == Group::Belts) {
            let shine = if look.chosen == Some(Group::Belts) { 1.0 } else { 0.0 };
            for c in &self.cables {
                let end = |(f, at, dir): (Frame, V3, V3), burst: V3| {
                    let p = posture.frame(f);
                    (p * (at + burst * look.burst), p.r * dir)
                };
                let ((a, da), (b, db)) = (end(c.from, c.burst[0]), end(c.to, c.burst[1]));
                // How far it bows depends on how far the ends are apart.
                let long = ((b - a).norm() * 0.9).clamp(0.02, 0.35);
                let (da, db) = (da.normalize() * long * 1.35, db.normalize() * long * 1.35);
                let way: Vec<V3> = (0..=26)
                    .map(|i| f64::from(i) / 26.0)
                    .map(|t| {
                        let (t2, t3) = (t * t, t * t * t);
                        a * (2.0 * t3 - 3.0 * t2 + 1.0) + da * (t3 - 2.0 * t2 + t) + b * (3.0 * t2 - 2.0 * t3) + db * (t3 - t2)
                    })
                    .collect();
                loose.push((tube(&way, c.r, 9, false), f32::from(c.mat as u8), shine));
            }
        }
        for (way, r, mat, light) in now.lines {
            loose.push((tube(&way, r, 6, false), f32::from(mat as u8), light));
        }
        View { id: 1, camera, runs, numbers: out, loose, samples: 4, more: false, exposure: 1.0, focus: (V3::new(0.22, 0.05, 0.22), 0.95), screen }
    }

    /// What the webcam sees: the same bench, but with a hand instead of the arm.
    pub fn person(&self, hand: Option<&[V3; POINTS]>, things: &[(Kind, Pose)], camera: Camera, height: f64) -> View {
        let (mut runs, mut out) = (Vec::new(), Vec::new());
        self.put_parts(&camera, height, &mut runs, &mut out, |p| {
            let there = p.frame == Frame::World && !p.name.starts_with("webcam");
            there.then(|| (p.links.iter().fold(Pose::identity(), |a, l| if let mimicwright_shop::parts::Link::Fix(f) = l { a * *f } else { a }), [f32::from(p.mat as u8), 0.0, 1.0, 0.0], [0.0; 4]))
        });
        self.put_room(&mut runs, &mut out);
        self.put_things(things, &mut runs, &mut out);
        let mut loose = Vec::new();
        if let Some(h) = hand {
            let [glove, sleeve] = skin::hand(h, 0.0028);
            loose.push((glove, f32::from(Mat::Glove as u8), 0.0));
            loose.push((sleeve, f32::from(Mat::Sleeve as u8), 0.0));
        }
        View { id: 2, camera, runs, numbers: out, loose, samples: 4, more: false, exposure: 1.0, focus: (V3::new(0.32, 0.0, 0.1), 0.62), screen: None }
    }
}

/// The camera from which the demonstration is filmed.
pub fn webcam() -> Camera {
    Camera { eye: mimicwright_core::people::webcam(), at: V3::new(0.36, 0.0, 0.03), fov: 48.0, lens: 0.0 }
}

/// A webcam on the other side of the bench, opposite to the person. From there the sleeve does not hide
/// the fingers.
pub fn facing() -> Camera {
    Camera { eye: V3::new(1.00, -0.16, 0.60), at: V3::new(0.37, -0.01, 0.04), fov: 50.0, lens: 0.0 }
}
