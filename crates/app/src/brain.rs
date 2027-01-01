//! What the program knows, and the work that runs beside the window.

use mimicwright_core::arm::Arm;
use mimicwright_core::export;
use mimicwright_core::eye::{Lens, Picture};
use mimicwright_core::learn::{Goal, Skill, learn, signals};
use mimicwright_core::math::{Rng, V3};
use mimicwright_core::people::{Eyes, FPS, Person, Task, Track, Truth, example};
use mimicwright_core::plan::{DT, Plan, plan};
use mimicwright_core::run::{Flaws, Physics, Record, run};
use mimicwright_core::things::Item;
use mimicwright_core::trials::{Trial, once, scene};
use rayon::prelude::*;
use std::sync::mpsc::{Receiver, Sender, channel};
use std::sync::{Arc, Mutex};

/// The pictures of a real demonstration, and the camera that took them.
pub struct Film {
    pub lens: Lens,
    /// Seconds in the demonstration, and the picture.
    pub pictures: Vec<(f64, Arc<Picture>)>,
}

/// One demonstration and what was understood of it.
#[derive(Clone)]
pub struct Lesson {
    pub task: Task,
    pub truth: Arc<Truth>,
    pub track: Arc<Track>,
    pub seconds: f64,
    /// Finger gap of every picture in metres, smooth.
    pub gap: Arc<Vec<f64>>,
    /// Height of the fingers over the bench.
    pub height: Arc<Vec<f64>>,
    /// As it was understood, before anybody changed a step.
    pub learned: Skill,
    /// Only if somebody showed it in front of the webcam.
    pub film: Option<Arc<Film>>,
    /// One of the examples does the same, so that the test knows when it went well.
    pub known: bool,
}

impl Lesson {
    pub fn new(task: Task, seed: u64) -> Result<Self, String> {
        let mut rng = Rng::new(seed ^ 0xabcd);
        let who = Person::new(&mut rng);
        let (truth, track) = example(task, seed, &who, &Eyes::WEBCAM);
        let learned = learn(&track, task.name())?;
        let s = signals(&track)?;
        Ok(Self { task, seconds: truth.hands.len() as f64 / FPS, truth: Arc::new(truth), track: Arc::new(track), gap: Arc::new(s.gap), height: Arc::new(s.at.iter().map(|p| p.z).collect()), learned, film: None, known: true })
    }

    /// From a webcam. There is no truth, only what was seen.
    pub fn own(track: Track, mut learned: Skill, film: Film, size: f64) -> Result<Self, String> {
        let s = signals(&track)?;
        let n = track.frames.len();
        let mut hands: Vec<[V3; 21]> = Vec::with_capacity(n);
        let first = track.frames.iter().find_map(|f| f.hand.clone()).ok_or("no hand")?;
        let mut last: [V3; 21] = first.as_slice().try_into().map_err(|_| "no whole hand")?;
        for f in &track.frames {
            if let Some(h) = f.hand.as_deref().and_then(|h| h.try_into().ok()) {
                last = h;
            }
            hands.push(last);
        }
        let mut items: Vec<Vec<Item>> = Vec::with_capacity(n);
        let mut stands: Vec<Item> = track.frames[0].items.iter().copied().collect::<Option<_>>().ok_or("a thing was not seen at the beginning")?;
        for (f, frame) in track.frames.iter().enumerate() {
            let t = f as f64 / FPS;
            for (k, i) in stands.iter_mut().enumerate() {
                if let Some(seen) = frame.items[k] {
                    *i = seen;
                } else if let Some(c) = learned.carries.iter().find(|c| c.thing == k && t >= c.times[1] && t < c.times[6])
                    && t >= c.times[2]
                    && t <= c.times[5]
                {
                    (i.x, i.y, i.z) = (s.at[f].x, s.at[f].y, (s.at[f].z - c.hold).max(0.0));
                }
            }
            items.push(stands.clone());
        }
        let same = |t: &Task| {
            t.kinds() == track.kinds && t.wishes().len() == learned.carries.len() && t.wishes().iter().zip(&learned.carries).all(|(w, c)| w.thing == c.thing && matches!(c.goal, Goal::At(g) if g == w.onto))
        };
        let task = Task::ALL.into_iter().find(same);
        learned.notes.insert(0, format!("your hand is {} times an average one", crate::look::num(size, 2)));
        Ok(Self { task: task.unwrap_or(Task::CupOnPlate), known: task.is_some(), seconds: n as f64 / FPS, truth: Arc::new(Truth { hands, items }), track: Arc::new(track), gap: Arc::new(s.gap), height: Arc::new(s.at.iter().map(|p| p.z).collect()), learned, film: Some(Arc::new(film)) })
    }
}

/// What the arm did on one bench.
pub struct Motion {
    pub items: Vec<Item>,
    pub plan: Plan,
    pub record: Record,
    /// Time that planning and simulating took, in seconds.
    pub cost: [f64; 2],
    /// Flaws of the arm in this run, if there were any.
    pub flawed: bool,
}

#[derive(Clone)]
pub struct Ask {
    pub skill: Skill,
    pub items: Vec<Item>,
    /// Repeats one bench of the test with its flaws.
    pub trial: Option<(Task, u64)>,
    /// Moves to the places of the demonstration, wherever the things are now.
    pub blind: Option<Vec<Item>>,
}

pub fn work(arm: &Arm, ask: &Ask) -> Result<Motion, String> {
    let start = std::time::Instant::now();
    let (items, seen, flaws, property) = match ask.trial {
        Some((task, seed)) => scene(arm, task, seed, &Eyes::WEBCAM),
        None => (ask.items.clone(), ask.items.clone(), Flaws::none(arm), Vec::new()),
    };
    let seen = ask.blind.clone().unwrap_or(seen);
    let p = plan(arm, &ask.skill, &seen, &arm.rest)?;
    let planned = start.elapsed().as_secs_f64();
    let r = run(arm, &ask.skill, &p, &items, Physics { flaws: &flaws, property: &property });
    Ok(Motion { items, plan: p, record: r, cost: [planned, start.elapsed().as_secs_f64() - planned], flawed: ask.trial.is_some() })
}

pub enum News {
    Motion(u64, Result<Box<Motion>, String>),
    Trial(u64, Trial),
    Small(Result<Box<export::Small>, String>),
}

pub struct Worker {
    pub arm: Arc<Arm>,
    out: Sender<News>,
    pub news: Receiver<News>,
    /// The newest question. Older ones are skipped.
    next: Arc<Mutex<Option<(u64, Ask)>>>,
    busy: Arc<Mutex<bool>>,
    pub asked: u64,
    pub tests: Arc<std::sync::atomic::AtomicU64>,
    /// Does everything at once and in order, for films.
    pub direct: bool,
}

impl Worker {
    pub fn new(direct: bool) -> Self {
        let (out, news) = channel();
        Self { arm: Arc::new(Arm::six()), out, news, next: Arc::default(), busy: Arc::default(), asked: 0, tests: Arc::default(), direct }
    }

    pub fn motion(&mut self, ask: Ask, wake: impl Fn() + Send + 'static) {
        self.asked += 1;
        if self.direct {
            let _ = self.out.send(News::Motion(self.asked, work(&self.arm, &ask).map(Box::new)));
            return;
        }
        *self.next.lock().unwrap() = Some((self.asked, ask));
        let mut busy = self.busy.lock().unwrap();
        if *busy {
            return;
        }
        *busy = true;
        let (arm, out, next, flag) = (self.arm.clone(), self.out.clone(), self.next.clone(), self.busy.clone());
        std::thread::spawn(move || {
            loop {
                let Some((n, ask)) = ({
                    // Both locks, so that no question can slip in between looking and stopping.
                    let mut busy = flag.lock().unwrap();
                    let job = next.lock().unwrap().take();
                    *busy = job.is_some();
                    job
                }) else {
                    return;
                };
                let done = std::panic::catch_unwind(|| work(&arm, &ask)).unwrap_or_else(|_| Err("the calculation broke off, please report this bench".into()));
                let _ = out.send(News::Motion(n, done.map(Box::new)));
                wake();
            }
        });
    }

    /// The same skill on many random benches.
    pub fn test(&mut self, skill: &Skill, task: Task, shown: Vec<Item>, blind: bool, from: u64, count: u64, wake: impl Fn() + Send + Sync + 'static) -> u64 {
        use std::sync::atomic::Ordering::Relaxed;
        let round = self.tests.fetch_add(1, Relaxed) + 1;
        let (arm, out, tests, skill) = (self.arm.clone(), self.out.clone(), self.tests.clone(), skill.clone());
        let job = move || {
            // Two processors stay free for the window.
            let threads = std::thread::available_parallelism().map_or(4, usize::from).saturating_sub(2).clamp(1, 8);
            let Ok(pool) = rayon::ThreadPoolBuilder::new().num_threads(threads).build() else { return };
            pool.install(|| {
                (from..from + count).into_par_iter().for_each(|seed| {
                    if tests.load(Relaxed) != round {
                        return;
                    }
                    let t = once(&arm, &skill, task, &shown, seed, &Eyes::WEBCAM, blind);
                    let _ = out.send(News::Trial(round, t));
                    wake();
                });
            });
        };
        if self.direct { job() } else { _ = std::thread::spawn(job) }
        round
    }

    pub fn small(&self, skill: Skill, items: Vec<Item>, wake: impl Fn() + Send + 'static) {
        let out = self.out.clone();
        let job = move || {
            let _ = out.send(News::Small(export::small(&skill, &items).map(Box::new)));
            wake();
        };
        if self.direct { job() } else { _ = std::thread::spawn(job) }
    }
}

/// Curves of a motion, ready for the charts: one value for every hundredth of a second.
pub fn index(t: f64, n: usize) -> usize {
    ((t / DT) as usize).min(n.saturating_sub(1))
}

/// Between two pictures of the demonstration.
pub fn between(truth: &Truth, t: f64) -> ([V3; 21], Vec<Item>) {
    let n = truth.hands.len();
    let f = (t * FPS).clamp(0.0, (n - 1) as f64);
    let (a, u) = (f as usize, f.fract());
    let b = (a + 1).min(n - 1);
    let hand = std::array::from_fn(|i| truth.hands[a][i] * (1.0 - u) + truth.hands[b][i] * u);
    let items = truth.items[a]
        .iter()
        .zip(&truth.items[b])
        .map(|(p, q)| {
            let k = |a: f64, b: f64| a * (1.0 - u) + b * u;
            Item { x: k(p.x, q.x), y: k(p.y, q.y), z: k(p.z, q.z), yaw: p.yaw + mimicwright_core::people::wrap(q.yaw - p.yaw) * u, ..*p }
        })
        .collect();
    (hand, items)
}
