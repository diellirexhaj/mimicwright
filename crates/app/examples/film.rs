//! Films of the real program: film <name> <file.mp4> [quality]
//! `MIMIC_FFMPEG` names the encoder.
use eframe::egui::{self, Pos2, pos2};
use mimicwright::{
    app::{App, Orbit, Phase, Tab},
    brain::{Ask, Lesson, Motion, index, work},
    film::Studio,
    headless::Hidden,
    stage::{Look, Moment, Stage},
};
use mimicwright_core::{arm::Arm, learn::Step, math::{Rng, V3}, people::Task};
use mimicwright_shop::parts::Mat;
use std::io::Write;
use std::process::{Child, Command, Stdio};

const FPS: f64 = 30.0;

struct Tape(Child);

impl Tape {
    fn new(file: &str, w: u32, h: u32) -> Self {
        let tool = std::env::var("MIMIC_FFMPEG").unwrap_or("ffmpeg".into());
        let size = format!("{w}x{h}");
        let c = Command::new(tool)
            .args(["-y", "-loglevel", "error", "-f", "rawvideo", "-pix_fmt", "rgb24", "-s", &size, "-r", "30", "-i", "-", "-c:v", "libx264", "-preset", "slow", "-crf", "16", "-pix_fmt", "yuv420p", "-movflags", "+faststart", file])
            .stdin(Stdio::piped())
            .spawn()
            .expect("ffmpeg");
        Self(c)
    }
    fn add(&mut self, rgb: &[u8]) {
        self.0.stdin.as_mut().unwrap().write_all(rgb).unwrap();
    }
    fn end(mut self) {
        drop(self.0.stdin.take());
        self.0.wait().unwrap();
    }
}

fn ease(t: f64) -> f64 {
    let t = t.clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// From one value to the next between times.
fn keys(t: f64, k: &[(f64, f64)]) -> f64 {
    if t <= k[0].0 {
        return k[0].1;
    }
    for w in k.windows(2) {
        if t < w[1].0 {
            return w[0].1 + (w[1].1 - w[0].1) * ease((t - w[0].0) / (w[1].0 - w[0].0));
        }
    }
    k.last().unwrap().1
}

/// The mouse as it is seen on a screen.
fn cursor(ctx: &egui::Context, at: Pos2, down: bool) {
    let p = ctx.layer_painter(egui::LayerId::new(egui::Order::Foreground, egui::Id::unique("cursor")));
    let pts = [(0.0, 0.0), (0.0, 16.5), (3.9, 12.9), (6.4, 18.6), (9.0, 17.4), (6.5, 11.9), (11.8, 11.6)].map(|(x, y)| at + egui::vec2(x, y));
    if down {
        p.circle_stroke(at, 11.0, egui::Stroke::new(2.0, egui::Color32::WHITE));
    }
    p.add(egui::Shape::Path(egui::epaint::PathShape { points: pts.to_vec(), closed: true, fill: egui::Color32::WHITE, stroke: egui::Stroke::new(1.0, egui::Color32::BLACK).into() }));
}

/// The whole window, with a hand on the mouse. `play` gives the place of the mouse and whether it is pressed.
fn window(file: &str, quality: u32, seconds: f64, mut set: impl FnMut(&mut App, &egui::Context), mut play: impl FnMut(&mut App, &egui::Context, f64) -> (Pos2, bool)) {
    let mut h = Hidden::new(1600.0, 900.0, 1.2).unwrap();
    let ctx = h.ctx.clone();
    let mut app = App::with_look(&ctx, true);
    app.quality = quality;
    set(&mut app, &ctx);
    h.frame(0.0, vec![], false, |ui| app.frame(ui, 0.0));
    let [w, hh] = h.size();
    let mut tape = Tape::new(file, w, hh);
    let mut was = false;
    for f in 0..(seconds * FPS) as usize {
        let t = f as f64 / FPS;
        let (at, down) = play(&mut app, &ctx, t);
        let mut events = vec![egui::Event::PointerMoved(at)];
        if down != was {
            events.push(egui::Event::PointerButton { pos: at, button: egui::PointerButton::Primary, pressed: down, modifiers: egui::Modifiers::default() });
            was = down;
        }
        let p = h.frame(1.0 / FPS, events, true, |ui| {
            app.frame(ui, 1.0 / FPS);
            cursor(ui.ctx(), at, down);
        });
        tape.add(&p.unwrap());
    }
    tape.end();
}

fn path(t: f64, k: &[(f64, f32, f32)]) -> Pos2 {
    let x: Vec<(f64, f64)> = k.iter().map(|k| (k.0, f64::from(k.1))).collect();
    let y: Vec<(f64, f64)> = k.iter().map(|k| (k.0, f64::from(k.2))).collect();
    pos2(keys(t, &x) as f32, keys(t, &y) as f32)
}

fn moment(m: &Motion, t: f64, line: bool) -> Moment<'_> {
    let s = &m.record.shots[index(t, m.record.shots.len())];
    let things: Vec<_> = m.items.iter().zip(&s.things).map(|(i, p)| (i.kind, *p)).collect();
    let mut lines = Vec::new();
    if line {
        let mut way: Vec<V3> = Vec::new();
        for p in m.plan.way[index(t, m.plan.way.len())..].iter().step_by(4) {
            if way.last().is_none_or(|l| (l - p).norm() > 0.0035) {
                way.push(*p);
            }
        }
        if way.len() > 2 {
            lines.push((way, 0.0011, Mat::Glow, 0.0));
        }
    }
    Moment { q: &s.q, half: s.half, things: things.leak(), lines }
}

fn main() {
    let a: Vec<String> = std::env::args().skip(1).collect();
    let file = a[1].as_str();
    let quality: u32 = a.get(2).map_or(8, |q| q.parse().unwrap());
    match a[0].as_str() {
        // The whole story in the window.
        "story" => window(file, quality, 20.5, |_, _| {}, |_, _, t| (path(t, &[(0.0, 760.0, 470.0), (0.5, 760.0, 470.0), (1.25, 1064.0, 28.0), (2.0, 1064.0, 28.0), (3.2, 1180.0, 430.0), (30.0, 1180.0, 430.0)]), (1.4..1.55).contains(&t))),
        // Things are put somewhere else, and the arm follows at once.
        "drag" => {
            // When, which thing, and where it goes.
            let moves = [(0.8, 1usize, 0.46, 0.0), (11.6, 3, 0.36, 0.30)];
            let mut from = [pos2(0.0, 0.0); 2];
            let rest = pos2(960.0, 560.0);
            window(
                file,
                quality,
                21.5,
                |app, ctx| {
                    app.pick(ctx, Task::ClearDesk, 4);
                    (app.phase, app.t) = (Phase::Do, 0.0);
                    app.tab = Tab::Limits;
                },
                |app, _, t| {
                    app.speed = 1.6;
                    let n = usize::from(t >= 10.6);
                    let (at, thing, x, y) = moves[n];
                    if t < at {
                        from[n] = app.on_map(app.bench[thing].x, app.bench[thing].y);
                    }
                    let to = app.on_map(x, y);
                    let p = path(t - at, &[(-0.8, rest.x, rest.y), (-0.05, from[n].x, from[n].y), (0.15, from[n].x, from[n].y), (1.6, to.x, to.y), (2.0, to.x, to.y), (2.8, rest.x, rest.y)]);
                    let frame = (t * FPS).round() as i64;
                    if frame == ((at + 2.5) * FPS).round() as i64 {
                        println!("after dragging: {:?} {:?}", app.trouble, app.motion.as_ref().map(|m| m.record.verdict.clone()));
                        (app.phase, app.t, app.playing) = (Phase::Do, 0.0, true);
                    }
                    (p, (0.05..1.8).contains(&(t - at)))
                },
            );
        }
        // The arm alone, opened while it works.
        "inside" => inside(file, quality),
        // The same demonstration: copied on the left, understood on the right.
        "twins" => twins(file, quality),
        n => panic!("no film called {n}"),
    }
}

fn inside(file: &str, quality: u32) {
    let stage = Stage::new();
    let arm = Arm::six();
    let (w, h) = (1080u32, 1350u32);
    let mut studio = Studio::new(&stage, w, h).unwrap();
    let l = Lesson::new(Task::ClearDesk, 4).unwrap();
    let items = Task::ClearDesk.scatter(&mut Rng::new(77));
    let m = work(&arm, &Ask { skill: l.learned.clone(), items, trial: None, blind: None }).unwrap();
    let mut tape = Tape::new(file, w, h);
    let long = 24.0;
    for f in 0..(long * FPS) as usize {
        let t = f as f64 / FPS;
        let o = Orbit {
            at: V3::new(keys(t, &[(0.0, 0.22), (6.0, 0.10), (10.0, 0.12), (15.0, 0.16), (24.0, 0.20)]), keys(t, &[(0.0, 0.0), (6.0, -0.04), (15.0, -0.10), (24.0, 0.0)]), keys(t, &[(0.0, 0.20), (6.0, 0.27), (10.0, 0.30), (15.0, 0.33), (24.0, 0.22)])),
            yaw: keys(t, &[(0.0, -0.55), (6.0, -1.15), (12.0, -1.45), (24.0, -0.75)]),
            pitch: keys(t, &[(0.0, 0.22), (6.0, 0.16), (15.0, 0.20), (24.0, 0.30)]),
            far: keys(t, &[(0.0, 1.75), (5.5, 0.92), (9.5, 0.92), (13.0, 1.80), (18.0, 1.80), (24.0, 1.85)]),
        };
        let look = Look { burst: keys(t, &[(9.5, 0.0), (13.0, 1.0), (18.0, 1.0), (20.8, 0.0)]), cut: keys(t, &[(3.0, 0.0), (5.5, 1.0), (9.0, 1.0), (10.5, 0.0)]), ..Look::default() };
        // Goes on from the beginning when the task is over.
        let tm = (t * 0.8) % (m.plan.seconds() + 0.5);
        let camera = mimicwright::draw::Camera { fov: 40.0, ..o.camera() };
        let screen = std::sync::Arc::new(mimicwright::scope::picture(&arm, &m.record, tm));
        let v = stage.robot(&arm, moment(&m, tm, false), &look, camera, f64::from(h), Some(screen));
        tape.add(&studio.shoot(v, quality).unwrap().rgb);
    }
    tape.end();
}

fn twins(file: &str, quality: u32) {
    let stage = Stage::new();
    let arm = Arm::six();
    let (w, h) = (958u32, 1080u32);
    let mut studio = Studio::new(&stage, w, h).unwrap();
    let l = Lesson::new(Task::CupOnPlate, 4).unwrap();
    let mut tape = Tape::new(file, 1920, 1080);
    let shown = l.truth.items[0].clone();
    // First the bench of the demonstration, then three others.
    for (n, seed) in [0u64, 77, 2107, 2111].into_iter().enumerate() {
        let items = if n == 0 { shown.clone() } else { Task::CupOnPlate.scatter(&mut Rng::new(seed)) };
        let ask = |blind: bool| Ask { skill: l.learned.clone(), items: items.clone(), trial: None, blind: blind.then(|| shown.clone()) };
        let (a, b) = (work(&arm, &ask(true)).unwrap(), work(&arm, &ask(false)).unwrap());
        println!("bench {n}: copied {:?}, understood {:?}", a.record.verdict, b.record.verdict);
        let place = |m: &Motion| m.plan.spans.iter().find(|s| s.step == Step::Retreat).map_or(5.0, |s| s.from + 0.7);
        let long = place(&a).max(place(&b)) / 1.25 + 0.4;
        for f in 0..(long * FPS) as usize {
            let t = f as f64 / FPS * 1.25;
            let mut out = vec![0u8; 1920 * 1080 * 3];
            for (side, m) in [&a, &b].into_iter().enumerate() {
                let o = Orbit { at: V3::new(0.27, 0.0, 0.16), yaw: -0.62 + 0.012 * (t + n as f64 * 5.0), pitch: 0.42, far: 1.45 };
                let screen = std::sync::Arc::new(mimicwright::scope::picture(&arm, &m.record, t));
                let v = stage.robot(&arm, moment(m, t, true), &Look::default(), o.camera(), f64::from(h), Some(screen));
                let p = studio.shoot(v, quality).unwrap();
                for y in 0..1080 {
                    let to = (y * 1920 + side * 962) * 3;
                    out[to..to + 958 * 3].copy_from_slice(&p.rgb[y * 958 * 3..(y + 1) * 958 * 3]);
                }
            }
            tape.add(&out);
        }
    }
    tape.end();
}
