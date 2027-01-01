//! Hands a motion over: joint angles for LeRobot arms, a table, and the skill itself.

use crate::arm::Arm;
use crate::learn::{Goal, Skill};
use crate::plan::{DT, Plan, plan};
use crate::things::Item;
use std::fmt::Write;

/// A table with one row for every moment: seconds, joint angles in degrees, and the gripper from 0
/// (shut) to 100 (open), named as LeRobot names them.
pub fn table(arm: &Arm, plan: &Plan, fps: f64) -> String {
    let mut out = String::from("time");
    for j in &arm.joints {
        let _ = write!(out, ",{}.pos", j.name);
    }
    out.push_str(",gripper.pos\n");
    let n = (plan.seconds() * fps) as usize;
    for i in 0..=n {
        let t = i as f64 / fps;
        let s = plan.at(t);
        let _ = write!(out, "{t:.4}");
        for q in &s.q {
            let _ = write!(out, ",{:.3}", q.to_degrees());
        }
        let _ = writeln!(out, ",{:.1}", (s.half * 2.0 / arm.opening * 100.0).clamp(0.0, 100.0));
    }
    out
}

/// A small Python program that plays the table on an SO-101 with LeRobot. It has never moved a real arm.
pub fn player(csv: &str) -> String {
    format!(
        r#"# Plays a motion from Mimicwright on an SO-101 follower arm with LeRobot.
# THIS HAS NEVER RUN ON A REAL ARM. The zero and the direction of every joint must be checked first.
#   python play.py --port COM5 --id my_arm            shows what it would send
#   python play.py --port COM5 --id my_arm --go       moves the arm, slowly
import argparse, csv, time

p = argparse.ArgumentParser()
p.add_argument("--port", required=True)
p.add_argument("--id", required=True)
p.add_argument("--go", action="store_true")
p.add_argument("--slower", type=float, default=3.0)
p.add_argument("--sign", type=float, nargs=5, default=[1, 1, 1, 1, 1], help="1 or -1 for every joint")
p.add_argument("--zero", type=float, nargs=5, default=[0, 0, 0, 0, 0], help="degrees added to every joint")
a = p.parse_args()

with open({csv:?}, newline="") as f:
    rows = [{{k: float(v) for k, v in r.items()}} for r in csv.DictReader(f)]
names = [k for k in rows[0] if k not in ("time", "gripper.pos")]
for r in rows:
    for n, s, z in zip(names, a.sign, a.zero):
        r[n] = r[n] * s + z

if not a.go:
    for r in rows[::10]:
        print(" ".join(f"{{k}}={{v:.1f}}" for k, v in r.items()))
    raise SystemExit("Nothing was moved. Add --go when the numbers look right.")

from lerobot.robots.so_follower import SO101Follower, SO101FollowerConfig

robot = SO101Follower(SO101FollowerConfig(port=a.port, id=a.id, use_degrees=True, max_relative_target=8.0))
robot.connect()
try:
    begin = time.perf_counter()
    for r in rows:
        time.sleep(max(0.0, begin + r["time"] * a.slower - time.perf_counter()))
        robot.send_action({{k: v for k, v in r.items() if k != "time"}})
finally:
    robot.disconnect()
"#
    )
}

/// The big arm as a robot description, for other simulators.
pub fn urdf(arm: &Arm) -> String {
    let mut out = format!("<?xml version=\"1.0\"?>\n<robot name=\"{}\">\n  <link name=\"base_link\"/>\n", arm.name);
    let mut parent = "base_link".to_string();
    for j in &arm.joints {
        let r = nalgebra::Rotation3::from_matrix_unchecked(j.at.r).euler_angles();
        let _ = write!(
            out,
            "  <link name=\"{0}_link\"><inertial><origin xyz=\"{1:.5} {2:.5} {3:.5}\"/><mass value=\"{4:.4}\"/><inertia ixx=\"{5:.6}\" iyy=\"{6:.6}\" izz=\"{7:.6}\" ixy=\"0\" ixz=\"0\" iyz=\"0\"/></inertial></link>\n  <joint name=\"{0}\" type=\"revolute\"><parent link=\"{8}\"/><child link=\"{0}_link\"/><origin xyz=\"{9:.5} {10:.5} {11:.5}\" rpy=\"{12:.5} {13:.5} {14:.5}\"/><axis xyz=\"{15} {16} {17}\"/><limit lower=\"{18:.5}\" upper=\"{19:.5}\" velocity=\"{20:.4}\" effort=\"{21:.3}\"/></joint>\n",
            j.name, j.center.x, j.center.y, j.center.z, j.mass, j.inertia.x, j.inertia.y, j.inertia.z, parent, j.at.t.x, j.at.t.y, j.at.t.z, r.0, r.1, r.2, j.axis.x, j.axis.y, j.axis.z, j.limits[0], j.limits[1], j.speed, j.torque
        );
        parent = format!("{}_link", j.name);
    }
    let _ = write!(out, "  <link name=\"tool\"/>\n  <joint name=\"tool\" type=\"fixed\"><parent link=\"{parent}\"/><child link=\"tool\"/><origin xyz=\"0 0 {:.5}\"/></joint>\n</robot>\n", arm.hand.t.z);
    out
}

/// The same task planned again for the small arm, and where that has to stand.
pub struct Small {
    pub arm: Arm,
    pub plan: Plan,
    /// Place of its foot, seen from the foot of the big arm. The height is a block to stand it on.
    pub foot: [f64; 3],
}

/// The wrist of the small arm bends only 95 degrees, so with the hand pointing down it cannot hover over
/// things that stand at the height of its own foot. It has to stand near them, and mostly on a block.
/// Tries places from low to high and takes the first from which the whole task fits.
pub fn small(skill: &Skill, items: &[Item]) -> Result<Small, String> {
    let arm = Arm::so101();
    let used: Vec<usize> = skill.carries.iter().flat_map(|c| [Some(c.thing), if let Goal::At(g) = c.goal { Some(g) } else { None }]).flatten().collect();
    let share = 1.0 / used.len().max(1) as f64;
    let (x, y) = used.iter().fold((0.0, 0.0), |s, i| (s.0 + items[*i].x * share, s.1 + items[*i].y * share));
    let mut why = String::from("no free place for its foot");
    for high in [0.0, 0.05, 0.10, 0.15] {
        let mut places: Vec<(f64, [f64; 2])> = Vec::new();
        for i in 0..14 {
            for k in -9i32..=9 {
                let foot = [x - 0.06 - 0.015 * f64::from(i), y + 0.02 * f64::from(k)];
                let far = used.iter().map(|i| ((items[*i].x - foot[0]).hypot(items[*i].y - foot[1]) - 0.175).abs()).fold(0.0, f64::max);
                // Nothing may stand where the foot is.
                if items.iter().all(|i| (i.x - foot[0]).hypot(i.y - foot[1]) > i.kind.radius() + 0.06) {
                    places.push((far, foot));
                }
            }
        }
        places.sort_by(|a, b| a.0.total_cmp(&b.0));
        for (_, foot) in places.into_iter().take(16) {
            let moved: Vec<Item> = items.iter().map(|i| Item { x: i.x - foot[0], y: i.y - foot[1], z: i.z - high, ..*i }).collect();
            let mut skill = skill.clone();
            for c in &mut skill.carries {
                c.lift = c.lift.min(0.05);
                if c.goal == Goal::Spot {
                    c.offset = [c.offset[0] - foot[0], c.offset[1] - foot[1]];
                }
            }
            match plan(&arm, &skill, &moved, &arm.rest) {
                Ok(plan) => return Ok(Small { arm, plan, foot: [foot[0], foot[1], high] }),
                Err(e) => why = e,
            }
        }
    }
    Err(why)
}

/// Seconds between two rows of a plan.
pub const fn step() -> f64 {
    DT
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::learn::learn;
    use crate::people::{Eyes, Person, Task, example};

    #[test]
    fn the_small_arm_gets_a_place_and_a_motion() {
        let (truth, track) = example(Task::Tower, 5, &Person::calm(), &Eyes::PERFECT);
        let skill = learn(&track, "x").unwrap();
        // Both cubes near each other, as on a small table.
        let mut items = truth.items[0].clone();
        (items[1].x, items[1].y) = (items[0].x + 0.05, items[0].y + 0.09);
        let s = small(&skill, &items).expect("fits");
        println!("foot at {:?}, {:.1} s", s.foot, s.plan.seconds());
        assert!(s.plan.peaks.iter().all(|p| p.torque <= 0.801 && p.speed <= 1.001 && p.room > -1e-9));
        let t = table(&s.arm, &s.plan, 50.0);
        assert!(t.starts_with("time,shoulder_pan.pos,shoulder_lift.pos,elbow_flex.pos,wrist_flex.pos,wrist_roll.pos,gripper.pos\n"));
        assert!(t.lines().count() > 100);
        assert!(urdf(&Arm::six()).matches("<joint").count() == 7);
    }
}
