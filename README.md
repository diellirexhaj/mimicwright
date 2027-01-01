# Mimicwright

Show a robot arm a task once, with your hand. It works out the steps and does it, also when the cup starts somewhere else.

**There is no real arm behind this yet. Everything here is simulated**, and the hand in the examples is drawn by the program.

![The program](media/1-app.png)

## Film

<a href="https://github.com/diellirexhaj/mimicwright/blob/main/media/film-1-show-it-once.mp4"><img src="media/film.jpg" width="720" alt="A white robot arm on a workbench with a mug and a plate, marked as an AI-generated clip, with a play button"></a>

Click the picture to play it. The first four seconds are an AI-generated clip and it says so. There is no real arm. Everything after that comes from the program.

## What it does

You put a cup on a plate. Mimicwright follows the hand and the things on the bench and splits what happened into steps: reach, grab, lift, move, place, release, retreat. It remembers *the cup goes onto the plate*, not the path through the air. When the things stand elsewhere, it plans a new motion, checks reach, collisions and motor limits, and runs it in a physics simulation with friction and contact.

- Your hand on the left, the arm on the right, in step with each other
- A timeline of the steps. Click one to change grip height, grip force, lift height, angle or speed, or leave it out
- Drag things on the map, and the arm plans again at once
- Angle, speed and load of all six joints, grip force, limits, a log
- A test with new random benches, and *Copy only* for comparison
- An arm with 2,109 parts that all move while it works: pull it apart, cut it open or see through it
- *Your webcam*, experimental: show a task with your own hand (see the limits below). The camera goes on only when you press the button, and pictures stay in memory
- *Hand over* saves the motion as CSV and JSON, for this arm and, where its shorter reach allows it, for the SO-101

## Start

Download `mimicwright-windows-x64.zip` from [Releases](https://github.com/diellirexhaj/mimicwright/releases), unpack it and start `mimicwright.exe`. It needs Windows and a graphics card with OpenGL 3.3. The file is not signed, so Windows may warn you.

Or build it yourself with Rust:

```
cargo run --release -p mimicwright
```

Press **Show it to the robot**. An example is already loaded.

## How well it works

Measured on 31 December 2026 on benches the program had not seen before. The rules were fixed before this run, and it was run once. One demonstration per try, with errors like those of a webcam added to the tracks (things 2 mm and 2° off, the hand 3 mm noisy and 12 mm adrift, one sigma), and an arm that is not perfect either.

| Task | Good |
|---|---|
| Cup on plate | 200 of 200 |
| Can into bin | 199 of 200, one refused because it was out of reach |
| Cube on cube | 200 of 200 |
| Cup over the shaker | 200 of 200 |
| Clear the desk (two things) | 200 of 200 |
| **All** | **999 of 1000** |
| Only copying the hand, 40 of each | 1 of 200 |

The weak spot is seeing. The same test, 40 of each task, with a camera that is wrong about where things stand:

| Error of the camera (one sigma) | Good |
|---|---|
| 4 mm | 200 of 200 |
| 8 mm | 179 of 200 |
| 12 mm | 121 of 200 |

Learning was changed a little on 1 January 2027, after the first run. The same benches were run again with more of them, 1000 of each task: 4999 of 5000, the same one refused. Copying and the camera table were measured again, too. At 12 mm it had been 78 of 200 before the change.

Raw results are in [docs](docs). Do it again with `cargo run --release -p mimicwright-core --example trials -- unseen 200`.

### From pictures alone

The numbers above start from tracks with added errors. A second test starts from pictures: 20 new benches are rendered, real hand models look for the hand, the program looks for the things, and the arm does what was understood. The drawn hand is coloured like skin for this.

**14 of 20** were understood and done. Three failed because a can or a cube was not found before the hand came in, one because the hand was seen in too few pictures, and two because "Cup over the shaker" was misunderstood. An earlier version got 12 of 20 on other benches. Its mistakes there were used to improve it, and the 14 of 20 are from benches it had not seen. Twenty is a small number, so take it as a rough figure.

The place of the fingers in depth is poor: 10 to 16 cm off on most benches. That is why the arm goes by the things and not by the fingers.

Do it again with `cargo run --release -p mimicwright --example webcam -- 40 4`.

## What it does not do

- **The webcam part is experimental.** It understood 14 of 20 new benches from rendered pictures. No real hand in front of a real camera was tried. A real room, real light and a real sleeve will be harder. In one of three runs in the window the task was right but the times of the steps came out too short. The reason is not known yet.
- It needs a bare hand, an A4 sheet for the scale, a camera that stands still, and things of about the built-in sizes.
- **No real arm has moved.** The motion files for the SO-101 come from its published sizes and limits and were never run on one.
- Things have to be known: cup, plate, can, cube, bin, tray, shaker. Nothing soft, nothing that pours.
- It grips from above only, and the arm does not watch while it moves.
- Simulated physics is kinder than a real bench.

## What else there is

Teaching by showing is an active field. [LeRobot](https://github.com/huggingface/lerobot) is the open standard for cheap arms. ORION and EasyMimic do research on learning from human video. Small open projects such as train-by-hand and OneShotRoutine go in the same direction, and companies such as Wandelbots and Nordbo sell teaching for industrial arms. What is different here: one demonstration with a bare hand becomes steps you can read and change, they are planned again for each new bench and tested with contact physics, in one Rust program without Python.

## Parts

| Crate | What |
|---|---|
| `crates/core` | Arm, hand, learning, planning, physics, trials, seeing |
| `crates/shop` | The parts of the arm and the bench, made in code |
| `crates/sight` | The two hand models and the webcam |
| `crates/app` | Drawing and the window |

Tests: `cargo test --release`

MIT licence. Fonts and libraries: [THIRD-PARTY.md](THIRD-PARTY.md).
