//! The whole way of the webcam without a camera: rendered pictures go through the real hand models.
//! webcam <seed> <count> [save]
use mimicwright::{film::Studio, stage::Stage};
use mimicwright_core::{arm::Arm, eye::{Lens, Picture}, hand::pinch, learn::{Goal, learn}, math::{Rng, median}, people::{Eyes, FPS, Person, Task, example}, trials::once};
use mimicwright_sight::{hands::{Hands, place}, session::{Setup, Shot, understand}};

/// Small pictures without a header, for trying out the tracker alone.
fn dump(folder: &str, setup: &Setup, shots: &[Shot], truth: &mimicwright_core::people::Truth, size: f64) {
    std::fs::create_dir_all(folder).unwrap();
    let put = |name: String, p: &Picture| std::fs::write(format!("{folder}/{name}.rgb"), &p.smaller(mimicwright_core::eye::WIDE).rgb).unwrap();
    put("empty".into(), &setup.empty);
    put("before".into(), &setup.before);
    let mut lines = Vec::new();
    for (k, s) in shots.iter().enumerate() {
        if let Some(p) = &s.picture {
            put(format!("{k:04}"), p);
            let hand = s.hand.as_ref().and_then(|h| place(h, &setup.lens, size)).map(|h| h.to_vec());
            lines.push(serde_json::to_string(&(k, hand, &truth.items[k.min(truth.items.len() - 1)])).unwrap());
        }
    }
    std::fs::write(format!("{folder}/track.txt"), lines.join("\n")).unwrap();
}

fn main() {
    let a: Vec<u64> = std::env::args().skip(1).filter_map(|v| v.parse().ok()).collect();
    let save = std::env::args().any(|a| a == "save");
    let stage = Stage::new();
    let mut studio = Studio::new(&stage, 1280, 720).unwrap();
    let camera = mimicwright::stage::facing();
    let lens = Lens::looking(camera.eye, camera.at, camera.fov, 1280, 720);
    let mut rng = Rng::new(9);
    let mut shoot = |hand: Option<&[mimicwright_core::math::V3; 21]>, items: &[mimicwright_core::things::Item]| -> Picture {
        let things: Vec<_> = items.iter().map(|i| (i.kind, i.pose())).collect();
        let mut p = studio.shoot(stage.person(hand, &things, camera, 720.0), 2).unwrap();
        mimicwright::headless::bare(&mut p.rgb);
        for v in &mut p.rgb {
            *v = (f64::from(*v) + rng.normal() * 5.0).clamp(0.0, 255.0) as u8;
        }
        p
    };
    let empty = shoot(None, &[]);
    let arm = Arm::six();
    let mut hands = Hands::new().unwrap();
    let (mut right, mut good, mut all) = (0, 0, 0);
    let (mut flat, mut deep, mut wide, mut found, mut pictures, mut spent) = (Vec::new(), Vec::new(), Vec::new(), 0, 0, 0.0);
    for task in Task::ALL {
        for seed in a[0]..a[0] + a[1] {
            all += 1;
            let who = Person::new(&mut Rng::new(seed ^ 0xabcd));
            let (truth, track) = example(task, seed, &who, &Eyes::WEBCAM);
            let setup = Setup { lens: lens.clone(), empty: empty.clone(), before: shoot(None, &truth.items[0]), kinds: track.kinds.clone() };
            let mut shots = Vec::new();
            for f in 0..truth.hands.len() {
                let p = shoot(Some(&truth.hands[f]), &truth.items[f]);
                let start = std::time::Instant::now();
                let hand = hands.find(&p).unwrap();
                spent += start.elapsed().as_secs_f64();
                pictures += 1;
                if save && f % 30 == 15 {
                    let mut p = p.clone();
                    for q in hand.iter().flat_map(|h| h.points) {
                        for (x, y) in (-3..=3).flat_map(|x| (-3..=3).map(move |y| (x, y))) {
                            let (x, y) = (q[0] as i32 + x, q[1] as i32 + y);
                            if x >= 0 && y >= 0 && x < 1280 && y < 720 {
                                let i = (y as usize * 1280 + x as usize) * 3;
                                p.rgb[i..i + 3].copy_from_slice(&[0, 255, 120]);
                            }
                        }
                    }
                    mimicwright::headless::save(std::path::Path::new(&format!("out/cam-{}-{seed}-{f}.png", task as u8)), [1280, 720], &p.rgb).unwrap();
                }
                found += usize::from(hand.is_some());
                shots.push(Shot { t: f as f64 / FPS, picture: (f % 3 == 0).then(|| p), hand });
            }
            let t = shots.len() as f64 / FPS;
            shots.push(Shot { t, hand: None, picture: Some(shoot(None, truth.items.last().unwrap())) });
            let result = understand(&setup, &mut shots).and_then(|(track, size)| {
                if let Ok(folder) = std::env::var("MIMIC_DUMP") {
                    dump(&format!("{folder}/{}-{seed}", task as u8), &setup, &shots, &truth, size);
                }
                for (s, h) in shots.iter().zip(&truth.hands) {
                    if let Some(g) = s.hand.as_ref().and_then(|s| place(s, &lens, size)) {
                        let ((p, w, _), (q, v, _)) = (pinch(&g), pinch(h));
                        flat.push((p.x - q.x).hypot(p.y - q.y));
                        deep.push((p.z - q.z).abs());
                        wide.push((w - v).abs());
                    }
                }
                learn(&track, task.name()).map(|s| (s, size))
            });
            let words = match &result {
                Err(e) => format!("not understood: {e}"),
                Ok((s, size)) => {
                    let ok = s.carries.len() == task.wishes().len() && s.carries.iter().zip(task.wishes()).all(|(c, w)| s.kinds[c.thing] == s.kinds[w.thing] && matches!(c.goal, Goal::At(g) if g != c.thing && s.kinds[g] == s.kinds[w.onto]));
                    if ok {
                        right += 1;
                        let end = once(&arm, s, task, &truth.items[0], seed + 500, &Eyes::WEBCAM, false);
                        good += usize::from(end.good);
                        format!("hand size {size:.2}; {}", if end.good { "done by the arm".into() } else { end.why })
                    } else {
                        format!("hand size {size:.2}; understood wrong: {:?}", s.carries.iter().map(|c| (c.thing, c.goal)).collect::<Vec<_>>())
                    }
                }
            };
            println!("{:20} {seed}: {words}", task.name());
            if result.is_err() {
                // What was found at the beginning and at the end, against the truth.
                let show = |i: &Option<mimicwright_core::things::Item>| i.map_or("-".into(), |i| format!("{} {:.0} {:.0}", i.kind.name(), i.x * 1e3, i.y * 1e3));
                println!("   found {:?}", mimicwright_sight::session::things(&setup).iter().map(show).collect::<Vec<_>>());
                println!("   truth {:?} to {:?}", truth.items[0].iter().map(|i| show(&Some(*i))).collect::<Vec<_>>(), truth.items.last().unwrap().iter().map(|i| show(&Some(*i))).collect::<Vec<_>>());
            }
        }
    }
    println!("hand found in {found} of {pictures} pictures, {:.0} ms each", spent / f64::from(pictures) * 1e3);
    let m = |v: &mut Vec<f64>| if v.is_empty() { 0.0 } else { median(v) * 1e3 };
    println!("fingertips: median {:.0} mm beside, {:.0} mm too high or low, gap wrong by {:.0} mm", m(&mut flat), m(&mut deep), m(&mut wide));
    println!("understood {right} of {all}, done by the arm {good} of {all}");
}
