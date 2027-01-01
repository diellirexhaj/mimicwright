//! Goes through the webcam panel with rendered pictures in place of a camera: live <folder> [seed]
//! No camera is switched on.
use mimicwright::{app::App, film::Studio, headless::{Hidden, save}, live::{Feed, SHEET, Stage as Part}, stage::Stage};
use mimicwright_core::{eye::{Lens, Picture}, math::{Rng, V3}, people::{Eyes, Person, Task, example}};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

struct Rendered {
    now: Arc<Mutex<usize>>,
    all: Arc<Vec<Picture>>,
}

impl Feed for Rendered {
    fn next(&mut self) -> Result<Picture, String> {
        std::thread::sleep(Duration::from_millis(66));
        let mut n = self.now.lock().unwrap();
        let p = self.all[*n].clone();
        // The first two wait, the rest is the film.
        if *n > 1 && *n + 1 < self.all.len() {
            *n += 1;
        }
        Ok(p)
    }
}

fn main() {
    let a: Vec<String> = std::env::args().skip(1).collect();
    let seed = a.get(1).map_or(20, |s| s.parse().unwrap());
    let stage = Stage::new();
    let camera = mimicwright::stage::facing();
    let lens = Lens::looking(camera.eye, camera.at, camera.fov, 1280, 720);
    let (truth, _) = example(Task::CupOnPlate, seed, &Person::new(&mut Rng::new(seed ^ 0xabcd)), &Eyes::WEBCAM);
    let pictures = {
        let mut studio = Studio::new(&stage, 1280, 720).unwrap();
        let mut rng = Rng::new(3);
        let mut shoot = |hand: Option<usize>, f: Option<usize>| {
            let things: Vec<_> = f.map(|f| truth.items[f].iter().map(|i| (i.kind, i.pose())).collect()).unwrap_or_default();
            let mut p = studio.shoot(stage.person(hand.map(|h| &truth.hands[h]), &things, camera, 720.0), 2).unwrap();
            mimicwright::headless::bare(&mut p.rgb);
            p.rgb.iter_mut().for_each(|v| *v = (f64::from(*v) + rng.normal() * 5.0).clamp(0.0, 255.0) as u8);
            p
        };
        let n = truth.hands.len();
        let mut all = vec![shoot(None, None), shoot(None, Some(0))];
        all.extend((0..n).step_by(2).map(|f| shoot(Some(f), Some(f))));
        all.push(shoot(None, Some(n - 1)));
        Arc::new(all)
    };
    println!("{} pictures", pictures.len());
    let mut h = Hidden::new(1600.0, 900.0, 1.0).unwrap();
    let ctx = h.ctx.clone();
    let mut app = App::with_look(&ctx, false);
    let now = Arc::new(Mutex::new(0));
    let mut show = |app: &mut App, name: &str, seconds: f64| {
        let end = Instant::now() + Duration::from_secs_f64(seconds);
        while Instant::now() < end {
            h.frame(0.033, vec![], false, |ui| app.frame(ui, 0.033));
            std::thread::sleep(Duration::from_millis(20));
        }
        if !name.is_empty() {
            let p = h.frame(0.02, vec![], true, |ui| app.frame(ui, 0.0)).unwrap();
            save(&std::path::Path::new(&a[0]).join(format!("live-{name}.png")), h.size(), &p).unwrap();
        }
    };
    app.go_live();
    show(&mut app, "0-off", 0.1);
    let (n, all) = (now.clone(), pictures.clone());
    let live = app.live.as_mut().unwrap();
    live.feed = Some(Box::new(move || Ok(Box::new(Rendered { now: n, all }) as Box<dyn Feed>)));
    live.switch_on(&ctx);
    show(&mut app, "", 1.0);
    for p in SHEET {
        let q = lens.project(V3::new(p.x, p.y, 0.0)).unwrap();
        app.live.as_mut().unwrap().click([q.x + 0.4, q.y - 0.3], [1280, 720]);
    }
    show(&mut app, "1-sheet", 0.3);
    app.live.as_mut().unwrap().next(&ctx);
    show(&mut app, "2-empty", 0.3);
    app.live.as_mut().unwrap().next(&ctx);
    *now.lock().unwrap() = 1;
    show(&mut app, "3-things", 1.0);
    app.live.as_mut().unwrap().next(&ctx);
    println!("after the things: {:?} {:?}", app.live.as_ref().unwrap().stage, app.live.as_ref().unwrap().trouble);
    assert_eq!(app.live.as_ref().unwrap().stage, Part::Show);
    show(&mut app, "4-found", 2.0);
    app.live.as_mut().unwrap().next(&ctx);
    *now.lock().unwrap() = 2;
    let long = pictures.len() as f64 * 0.067;
    show(&mut app, "5-showing", long * 0.5);
    show(&mut app, "", long * 0.5 + 2.0);
    app.live.as_mut().unwrap().next(&ctx);
    let start = Instant::now();
    while app.live.as_ref().is_some_and(|l| l.stage == Part::Think) && start.elapsed() < Duration::from_secs(60) {
        show(&mut app, "", 0.1);
    }
    println!("thought for {:.1} s; {:?}", start.elapsed().as_secs_f64(), app.live.as_ref().map(|l| l.trouble.clone()));
    if app.live.is_none() {
        for (k, c) in app.skill.carries.iter().enumerate() {
            println!("carry {k}: {:?} to {:?}, times {:.1?}", app.skill.kinds[c.thing], c.goal, c.times);
        }
        println!("{:?}\n{:?}", app.skill.notes, app.trouble);
        show(&mut app, "6-learned", 3.0);
    }
}
