//! Pictures of the model: still <out.png> [w h samples] [key=value ...]
use eframe::glow::HasContext as _;
use mimicwright::{draw::{Camera, Renderer}, headless::{Hidden, save}, stage::{Look, Moment, Stage, webcam}};
use mimicwright_core::{arm::Arm, math::V3, people::{Eyes, Person, Task, example}};
use std::collections::HashMap;

fn main() {
    let a: Vec<String> = std::env::args().skip(1).collect();
    let n = |i: usize, d: f32| a.get(i).and_then(|v| v.parse().ok()).unwrap_or(d);
    let (w, h, samples) = (n(1, 1280.0), n(2, 720.0), n(3, 48.0) as u32);
    let mut k: HashMap<&str, f64> = a.iter().filter_map(|s| s.split_once('=')).map(|(k, v)| (k, v.parse().unwrap())).collect();
    let mut g = |n: &'static str, d: f64| *k.entry(n).or_insert(d);
    let start = std::time::Instant::now();
    let stage = Stage::new();
    println!("{} parts in the arm, {} triangles, made in {:.2} s", stage.arm_parts, stage.arm_triangles, start.elapsed().as_secs_f64());
    let hidden = Hidden::new(w, h, 1.0).unwrap();
    let mut r = unsafe { Renderer::new(&hidden.gl, &stage.meshes) }.unwrap();
    let arm = Arm::six();
    let (truth, _) = example(Task::CupOnPlate, g("seed", 4.0) as u64, &Person::calm(), &Eyes::PERFECT);
    let things: Vec<_> = truth.items[0].iter().map(|i| (i.kind, i.pose())).collect();
    let mut view = if g("hand", 0.0) > 0.0 {
        let f = (g("t", 0.35) * truth.hands.len() as f64) as usize;
        let things: Vec<_> = truth.items[f].iter().map(|i| (i.kind, i.pose())).collect();
        stage.person(Some(&truth.hands[f]), &things, webcam(), h as f64)
    } else {
        let mut q = arm.rest.clone();
        for (i, n) in ["q0", "q1", "q2", "q3", "q4", "q5"].into_iter().enumerate() {
            q[i] += g(n, 0.0);
        }
        let look = Look { burst: g("burst", 0.0), cut: g("cut", 0.0), glass: g("glass", 0.0), ..Look::default() };
        let camera = Camera { eye: V3::new(g("ex", 0.95), g("ey", -1.05), g("ez", 0.62)), at: V3::new(g("ax", 0.13), g("ay", 0.0), g("az", 0.27)), fov: g("fov", 34.0), lens: g("lens", 0.004) };
        stage.robot(&arm, Moment { q: &q, half: g("half", 0.034), things: &things, lines: Vec::new() }, &look, camera, h as f64, None)
    };
    view.samples = 16;
    let start = std::time::Instant::now();
    for i in 0..samples.div_ceil(16) {
        view.more = i > 0;
        unsafe {
            hidden.gl.bind_framebuffer(eframe::glow::FRAMEBUFFER, Some(hidden.canvas()));
            hidden.gl.scissor(0, 0, w as i32, h as i32);
            r.draw(&hidden.gl, &view, [0, 0, w as i32, h as i32]).unwrap();
        }
    }
    save(std::path::Path::new(&a[0]), hidden.size(), &hidden.read()).unwrap();
    println!("{} triangles in {:.0} ms", view.runs.iter().map(|(m, n)| stage.meshes[*m as usize].triangles() * *n as usize).sum::<usize>(), start.elapsed().as_secs_f64() * 1e3);
}
