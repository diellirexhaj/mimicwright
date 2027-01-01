//! cargo run --release -p mimicwright-core --example trials -- <dev|unseen> <count> [offset] [blind|perfect] [file.json]
use mimicwright_core::{arm::Arm, people::{Eyes, Task}, trials::{Score, UNSEEN, many}};
use std::collections::BTreeMap;

fn main() {
    let a: Vec<String> = std::env::args().skip(1).collect();
    let from = if a[0] == "unseen" { UNSEEN } else { 0 } + a.get(2).and_then(|s| s.parse().ok()).unwrap_or(0);
    let count: usize = a[1].parse().unwrap();
    let eyes = if a.iter().any(|s| s == "perfect") { Eyes::PERFECT } else { Eyes::WEBCAM };
    // "place=8" makes the camera wrong by 8 mm (one sigma) about where things stand.
    let mut eyes = eyes;
    for (k, v) in a.iter().filter_map(|s| s.split_once('=')) {
        let v: f64 = v.parse().unwrap();
        match k {
            "place" => eyes.place = v / 1e3,
            "drift" => eyes.drift = v / 1e3,
            "turn" => eyes.turn = v.to_radians(),
            _ => panic!("{k}?"),
        }
    }
    let start = std::time::Instant::now();
    let all = many(&Arm::six(), &Task::ALL, from, count, &eyes, a.iter().any(|s| s == "blind"));
    for t in Task::ALL {
        let mine: Vec<_> = all.iter().filter(|x| x.task == t).collect();
        let s = Score::of(mine.iter().copied());
        let r = s.range();
        println!("{:<20} {:>4} of {} good ({:.1} to {:.1} %), {} refused before moving", t.name(), s.good, s.all, r[0] * 100.0, r[1] * 100.0, s.refused);
        let mut why: BTreeMap<String, Vec<u64>> = BTreeMap::new();
        for x in mine.iter().filter(|x| !x.good) {
            let key: String = x.why.chars().map(|c| if c.is_ascii_digit() { '#' } else { c }).collect();
            why.entry(key).or_default().push(x.seed);
        }
        for (w, s) in why {
            println!("      {:>3}  {w}   {:?}", s.len(), &s[..s.len().min(5)]);
        }
    }
    let s = Score::of(all.iter());
    println!("all: {} of {}, {:.1} s", s.good, s.all, start.elapsed().as_secs_f64());
    if let Some(f) = a.iter().find(|s| s.ends_with(".json")) {
        std::fs::write(f, serde_json::to_string(&all).unwrap()).unwrap();
    }
}
