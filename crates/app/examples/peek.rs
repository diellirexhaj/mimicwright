use mimicwright::brain::{Ask, Lesson, work};
use mimicwright_core::{arm::Arm, people::Task};
fn main() {
    let arm = Arm::six();
    for task in Task::ALL {
        let l = Lesson::new(task, 4).unwrap();
        let m = work(&arm, &Ask { skill: l.learned.clone(), items: l.truth.items[0].clone(), trial: None, blind: None }).unwrap();
        println!("{} {:?}", task.name(), m.record.verdict);
        for k in 0..6 {
            let (i, s) = m.record.shots.iter().enumerate().max_by(|a, b| a.1.tau[k].abs().total_cmp(&b.1.tau[k].abs())).unwrap();
            let span = m.plan.span(i as f64 * 0.01).map(|z| m.plan.spans[z]);
            println!("  joint {k}: {:.0} % (planned {:.0} %) at {:.2} in {:?} since {:.2}", s.tau[k].abs() / arm.joints[k].torque * 100.0, m.plan.peaks[k].torque * 100.0, i as f64 * 0.01, span.map(|s| s.step), span.map_or(0.0, |s| s.from));
        }
        let mut worst = (0.0, 0, 0);
        for i in 1..m.plan.samples.len() {
            for k in 0..6 {
                let d = (m.plan.samples[i].q[k] - m.plan.samples[i - 1].q[k]).abs();
                if d > worst.0 { worst = (d, i, k); }
            }
        }
        println!("  largest jump {:?}", worst);
        for e in &m.record.events { println!("  {:.2} {}", e.t, e.text); }
    }
}
