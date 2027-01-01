//! Runs only the finding of things on pictures that were dumped before: replay <folder> ... [-v]
use mimicwright_core::{eye::{Lens, Picture, Tracker}, math::V3, things::{Item, Kind}};

fn main() {
    let a: Vec<String> = std::env::args().skip(1).collect();
    let loud = a.iter().any(|a| a == "-v");
    let (eye, at) = (V3::new(1.00, -0.16, 0.60), V3::new(0.37, -0.01, 0.04));
    let lens = Lens::looking(eye, at, 50.0, 640, 360);
    for folder in a.iter().filter(|a| *a != "-v") {
        let load = |n: &str| Picture { w: 640, h: 360, rgb: std::fs::read(format!("{folder}/{n}.rgb")).unwrap() };
        let track: Vec<(usize, Option<Vec<V3>>, Vec<Item>)> = std::fs::read_to_string(format!("{folder}/track.txt")).unwrap().lines().map(|l| serde_json::from_str(l).unwrap()).collect();
        let kinds: Vec<Kind> = track[0].2.iter().map(|i| i.kind).collect();
        let mut t = Tracker::new(&lens, &load("empty"), &kinds);
        t.loud = loud;
        let first = t.look(&load("before"), None);
        let miss = |g: &Option<Item>, truth: &[Item]| g.map_or("  -- ".into(), |g| {
            let d = truth.iter().filter(|i| i.kind == g.kind).map(|i| (i.x - g.x).hypot(i.y - g.y) + (i.z - g.z).abs()).fold(9.0, f64::min);
            format!("{:5.1}", d * 1e3)
        });
        println!("{folder} begin (mm off): {}", first.iter().map(|g| miss(g, &track[0].2)).collect::<Vec<_>>().join(" "));
        let n = track.len();
        let mut last = Vec::new();
        for (j, (k, hand, truth)) in track.into_iter().enumerate() {
            if loud { println!(" {k}") }
            let got = t.frame(&load(&format!("{k:04}")), hand).items;
            if j + 1 == n || j % 12 == 0 {
                last.push(format!("   {k:4}: {}", got.iter().map(|g| miss(g, &truth)).collect::<Vec<_>>().join(" ")));
            }
        }
        println!("{}", last.join("\n"));
    }
}
