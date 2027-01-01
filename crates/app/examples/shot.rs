//! Pictures of the window: shot <folder> <width> <height> <scale> <scene> ...
use mimicwright::{app::{App, Phase, Tab}, headless::{Hidden, save}};
use mimicwright_core::{learn::Step, people::Task};

fn main() {
    let a: Vec<String> = std::env::args().skip(1).collect();
    let n = |i: usize| a[i].parse::<f32>().unwrap();
    let mut h = Hidden::new(n(1), n(2), n(3)).unwrap();
    for scene in &a[4..] {
        let ctx = h.ctx.clone();
        let mut app = App::with_look(&ctx, true);
        app.quality = 24;
        let m = |app: &App, step: Step, u: f64| app.motion.as_ref().and_then(|m| m.plan.spans.iter().find(|s| s.step == step).map(|s| s.from + (s.to - s.from) * u)).unwrap_or(0.0);
        match scene.as_str() {
            "start" => {}
            "show" => (app.phase, app.t) = (Phase::Show, 1.6),
            "do" => (app.phase, app.t) = (Phase::Do, m(&app, Step::Move, 0.5)),
            "burst" => {
                (app.phase, app.t) = (Phase::Do, m(&app, Step::Move, 0.5));
                (app.burst_to, app.look.burst) = (1.0, 1.0);
            }
            "test" => {
                app.test(&ctx, 100);
                (app.phase, app.t) = (Phase::Do, 1e9);
            }
            "desk" => {
                app.pick(&ctx, Task::ClearDesk, 4);
                (app.phase, app.t, app.tab) = (Phase::Do, m(&app, Step::Lift, 0.9), Tab::Limits);
            }
            _ => panic!("unknown scene"),
        }
        app.t = app.t.min(app.motion.as_ref().map_or(0.0, |m| m.plan.seconds()));
        h.frame(0.0, vec![], false, |ui| app.frame(ui, 0.0));
        let start = std::time::Instant::now();
        let p = h.frame(0.02, vec![], true, |ui| app.frame(ui, 0.0)).unwrap();
        println!("{scene}: {:.0} ms", start.elapsed().as_secs_f64() * 1e3);
        save(&std::path::Path::new(&a[0]).join(format!("{scene}.png")), h.size(), &p).unwrap();
    }
}
