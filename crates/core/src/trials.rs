//! Tests with places that the program has never seen.

use crate::arm::Arm;
use crate::learn::{Goal, Skill, learn};
use crate::math::{Rng, share};
use crate::people::{Eyes, Person, Task, example};
use crate::plan::plan;
use crate::run::{Flaws, Physics, run};
use crate::things::Item;
use rayon::prelude::*;
use serde::{Deserialize, Serialize};

/// Numbers from here on were never used while the program was written.
pub const UNSEEN: u64 = 1_000_000;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Trial {
    pub task: Task,
    pub seed: u64,
    pub items: Vec<Item>,
    pub good: bool,
    /// Before anything moved, the program said that it will not work.
    pub refused: bool,
    pub why: String,
    pub seconds: f64,
}

/// The bench of one trial: where things are, where the camera thinks they are, the flaws of the arm, and
/// factors of the mass and friction of every thing.
pub fn scene(arm: &Arm, task: Task, seed: u64, eyes: &Eyes) -> (Vec<Item>, Vec<Item>, Flaws, Vec<(f64, f64)>) {
    let mut rng = Rng::new(seed);
    let items = task.scatter(&mut rng);
    let seen = eyes.look(&items, &mut rng);
    let flaws = Flaws::some(arm, &mut rng);
    let property = items.iter().map(|_| (rng.range(0.7, 1.4), rng.range(0.35, 0.7))).collect();
    (items, seen, flaws, property)
}

/// One bench: random places, an arm with flaws, things with other masses and friction than believed.
/// `blind` repeats the shown places instead of looking.
pub fn once(arm: &Arm, skill: &Skill, task: Task, shown: &[Item], seed: u64, eyes: &Eyes, blind: bool) -> Trial {
    let (items, looked, flaws, property) = scene(arm, task, seed, eyes);
    let seen = if blind { shown.to_vec() } else { looked };
    let mut out = Trial { task, seed, items: items.clone(), good: false, refused: false, why: String::new(), seconds: 0.0 };
    match plan(arm, skill, &seen, &arm.rest) {
        Err(e) => (out.refused, out.why) = (true, e),
        Ok(p) => {
            let r = run(arm, skill, &p, &items, Physics { flaws: &flaws, property: &property });
            (out.good, out.why, out.seconds) = (r.verdict.good, r.verdict.why, p.seconds());
        }
    }
    out
}

/// A new person shows the task once at other places, then the arm does it on this bench.
/// The goal is checked against what the person meant, not against what was understood.
pub fn whole(arm: &Arm, task: Task, seed: u64, eyes: &Eyes, blind: bool) -> Trial {
    let mut rng = Rng::new(seed ^ 0x5eed_0000_0000);
    let who = Person::new(&mut rng);
    let (truth, track) = example(task, rng.bits(), &who, eyes);
    let failed = |why: String| Trial { task, seed, items: Vec::new(), good: false, refused: true, why, seconds: 0.0 };
    match learn(&track, task.name()) {
        Err(e) => failed(format!("not understood: {e}")),
        Ok(skill) => {
            let right = skill.carries.len() == task.wishes().len() && skill.carries.iter().zip(task.wishes()).all(|(c, w)| c.thing == w.thing && c.goal == Goal::At(w.onto));
            if !right {
                return failed("understood something else than the person meant".into());
            }
            once(arm, &skill, task, &truth.items[0], seed, eyes, blind)
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Score {
    pub good: usize,
    pub refused: usize,
    pub all: usize,
}

impl Score {
    pub fn of<'a>(t: impl Iterator<Item = &'a Trial>) -> Self {
        t.fold(Self::default(), |s, t| Self { good: s.good + usize::from(t.good), refused: s.refused + usize::from(t.refused), all: s.all + 1 })
    }
    /// The range in which the true share lies with 95 % confidence.
    pub fn range(&self) -> [f64; 2] {
        share(self.good, self.all)
    }
}

pub fn many(arm: &Arm, tasks: &[Task], from: u64, count: usize, eyes: &Eyes, blind: bool) -> Vec<Trial> {
    let jobs: Vec<(Task, u64)> = tasks.iter().flat_map(|t| (0..count as u64).map(move |i| (*t, from + i))).collect();
    jobs.into_par_iter().map(|(t, s)| whole(arm, t, s, eyes, blind)).collect()
}
