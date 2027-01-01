//! The window: who shows, what was understood, and what the arm does with it.

use crate::brain::{Ask, Lesson, Motion, News, Worker, between, index};
use crate::draw::{Camera, Renderer, View};
use crate::live::{Live, Said, bones, mark};
use crate::look::*;
use crate::scope;
use crate::stage::{Look, Moment, Stage, webcam};
use eframe::egui::{self, Align2, Color32, Context, Key, Pos2, Rect, Sense, Shape, Stroke, StrokeKind, Ui, Vec2, pos2, vec2};
use eframe::egui_glow::CallbackFn;
use mimicwright_core::export::{self, Small};
use mimicwright_core::hand::{INDEX, THUMB};
use mimicwright_core::learn::{Goal, Skill, Step, hold_range};
use mimicwright_core::math::V3;
use mimicwright_core::people::{FPS, Task};
use mimicwright_core::plan::{DT, MOTOR};
use mimicwright_core::things::Kind;
use mimicwright_core::trials::{Score, Trial, UNSEEN};
use mimicwright_shop::parts::{Group, Mat};
use std::sync::{Arc, Mutex};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Phase {
    /// The person shows, the arm waits.
    Show,
    /// The steps appear.
    Think,
    /// The arm does it, and the person beside it at the same step.
    Do,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Chart {
    Angle,
    Speed,
    Load,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tab {
    Log,
    Test,
    Limits,
    Export,
}

/// A camera that is moved with the mouse.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Orbit {
    pub at: V3,
    pub yaw: f64,
    pub pitch: f64,
    pub far: f64,
}

impl Orbit {
    pub const BENCH: Self = Self { at: V3::new(0.20, 0.02, 0.23), yaw: -0.86, pitch: 0.30, far: 1.62 };
    pub fn camera(&self) -> Camera {
        let (s, c) = self.pitch.sin_cos();
        Camera { eye: self.at + V3::new(self.yaw.cos() * c, self.yaw.sin() * c, s) * self.far, at: self.at, fov: 32.0, lens: 0.0025 }
    }
    pub fn mix(&self, o: &Self, t: f64) -> Self {
        let k = |a: f64, b: f64| a + (b - a) * t;
        Self { at: self.at * (1.0 - t) + o.at * t, yaw: k(self.yaw, o.yaw), pitch: k(self.pitch, o.pitch), far: k(self.far, o.far) }
    }
}

const VIEWS: [(&str, Orbit, &str); 4] = [
    ("Bench", Orbit::BENCH, "The whole bench"),
    ("Shoulder", Orbit { at: V3::new(0.0, -0.05, 0.24), yaw: -1.05, pitch: 0.22, far: 0.80 }, "The drives of the shoulder and the elbow"),
    ("Gripper", Orbit { at: V3::new(0.36, 0.0, 0.16), yaw: -0.95, pitch: 0.16, far: 0.80 }, "Follows the fingers"),
    ("Top", Orbit { at: V3::new(0.30, 0.0, 0.05), yaw: -std::f64::consts::FRAC_PI_2, pitch: 1.35, far: 1.55 }, "From above"),
];

type Painter3 = Arc<Mutex<Result<Option<Renderer>, String>>>;

pub struct App {
    pub stage: Arc<Stage>,
    renderer: Painter3,
    pub worker: Worker,
    pub lesson: Lesson,
    pub skill: Skill,
    /// Where things stand for the arm.
    pub bench: Vec<mimicwright_core::things::Item>,
    pub motion: Option<Motion>,
    pub trouble: Option<String>,
    waiting: bool,
    pub phase: Phase,
    pub t: f64,
    pub playing: bool,
    pub speed: f64,
    pub chosen: (usize, Step),
    pub look: Look,
    pub burst_to: f64,
    pub orbit: Orbit,
    pub orbit_to: Option<Orbit>,
    pub follow: bool,
    pub chart: Chart,
    pub tab: Tab,
    log: Vec<(Color32, String)>,
    pub trials: Vec<Trial>,
    round: u64,
    pub test_from: u64,
    small: Option<Result<Box<Small>, String>>,
    small_busy: bool,
    saved: Option<String>,
    drag: Option<usize>,
    seed: u64,
    /// Foot of the arm and scale of the map.
    map_at: (Pos2, f32),
    last: [(Option<Arc<View>>, u32); 2],
    /// Samples for a moving picture. Films use more.
    pub quality: u32,
    pub labels: bool,
    pub now: f64,
    pub trial: Option<(Task, u64)>,
    /// Only copies the hand and does not look where things are.
    pub blind: bool,
    /// The webcam, while somebody is at it.
    pub live: Option<Live>,
    /// Kept for the next time, as long as the camera does not move.
    rest: Option<Live>,
    shown: Option<(usize, egui::TextureHandle)>,
}

fn glow_of(c: Color32) -> Stroke {
    Stroke::new(1.6, c)
}

impl App {
    pub fn new(direct: bool) -> Self {
        let lesson = Lesson::new(Task::CupOnPlate, 4).expect("the example is always understood");
        let mut a = Self {
            stage: Arc::new(Stage::new()),
            renderer: Arc::new(Mutex::new(Ok(None))),
            worker: Worker::new(direct),
            skill: lesson.learned.clone(),
            bench: Vec::new(),
            lesson,
            motion: None,
            trouble: None,
            waiting: false,
            phase: Phase::Show,
            t: 0.0,
            playing: false,
            speed: 1.0,
            chosen: (0, Step::Grab),
            look: Look::default(),
            burst_to: 0.0,
            orbit: Orbit::BENCH,
            orbit_to: None,
            follow: false,
            chart: Chart::Load,
            tab: Tab::Log,
            log: Vec::new(),
            trials: Vec::new(),
            round: 0,
            test_from: 1,
            small: None,
            small_busy: false,
            saved: None,
            drag: None,
            seed: 4,
            map_at: (Pos2::ZERO, 1.0),
            last: [(None, 0), (None, 0)],
            quality: 2,
            labels: true,
            now: 0.0,
            trial: None,
            blind: false,
            live: None,
            rest: None,
            shown: None,
        };
        a.fresh_bench(77);
        a.tell_lesson();
        a
    }

    pub fn with_look(ctx: &Context, direct: bool) -> Self {
        install(ctx);
        let mut a = Self::new(direct);
        a.solve(ctx);
        a
    }

    fn tell_lesson(&mut self) {
        self.log.clear();
        self.log.push((HUMAN, match &self.lesson.film {
            None => format!("Example “{}”: {} pictures of a rendered hand", self.lesson.task.name(), self.lesson.truth.hands.len()),
            Some(f) => format!("Your own hand: {} s, {} pictures kept", num(self.lesson.seconds, 1), f.pictures.len()),
        }));
        for n in &self.lesson.learned.notes {
            self.log.push((TEXT, n.clone()));
        }
    }

    /// Other places for everything, which the person never showed.
    pub fn fresh_bench(&mut self, seed: u64) {
        let mut rng = mimicwright_core::math::Rng::new(seed);
        self.bench = if self.lesson.film.is_some() { mimicwright_core::people::scatter(&self.lesson.learned.kinds, &mut rng) } else { self.lesson.task.scatter(&mut rng) };
        self.trial = None;
    }

    pub fn pick(&mut self, ctx: &Context, task: Task, seed: u64) {
        match Lesson::new(task, seed) {
            Ok(l) => self.take(ctx, l, seed),
            Err(e) => self.log.push((RED, format!("Not understood: {e}"))),
        }
    }

    fn take(&mut self, ctx: &Context, l: Lesson, seed: u64) {
        self.lesson = l;
        self.skill = self.lesson.learned.clone();
        self.seed = seed;
        self.fresh_bench(seed + 73);
        (self.phase, self.t, self.playing, self.chosen) = (Phase::Show, 0.0, false, (0, Step::Grab));
        self.motion = None;
        self.trials.clear();
        self.small = None;
        self.shown = None;
        self.tell_lesson();
        self.solve(ctx);
    }

    /// Opens the webcam panel. The camera itself waits for another button.
    pub fn go_live(&mut self) {
        if self.live.is_none() {
            self.playing = false;
            self.live = Some(self.rest.take().unwrap_or_default());
        }
    }

    /// Plans and simulates again, because something has changed.
    pub fn solve(&mut self, ctx: &Context) {
        self.waiting = true;
        self.small = None;
        let ctx = ctx.clone();
        self.worker.motion(Ask { skill: self.skill.clone(), items: self.bench.clone(), trial: self.trial, blind: self.blind.then(|| self.lesson.truth.items[0].clone()) }, move || ctx.request_repaint());
        if self.worker.direct {
            self.hear();
        }
    }

    pub fn test(&mut self, ctx: &Context, count: u64) {
        self.trials.clear();
        self.tab = Tab::Test;
        let ctx = ctx.clone();
        self.round = self.worker.test(&self.skill, self.lesson.task, self.lesson.truth.items[0].clone(), self.blind, self.test_from, count, move || ctx.request_repaint());
    }

    fn hear(&mut self) {
        while let Ok(n) = self.worker.news.try_recv() {
            match n {
                News::Motion(n, m) if n == self.worker.asked => {
                    self.waiting = false;
                    match m {
                        Ok(m) => {
                            self.bench = m.items.clone();
                            self.trouble = None;
                            self.motion = Some(*m);
                        }
                        Err(e) => {
                            self.trouble = Some(e);
                            self.motion = None;
                            if self.phase == Phase::Do {
                                (self.playing, self.t) = (false, 0.0);
                            }
                        }
                    }
                }
                News::Trial(r, t) if r == self.round => self.trials.push(t),
                News::Small(s) => {
                    self.small_busy = false;
                    self.small = Some(s);
                }
                _ => {}
            }
        }
    }

    fn long(&self) -> f64 {
        match self.phase {
            Phase::Show => self.lesson.seconds,
            Phase::Think => 2.2,
            Phase::Do => self.motion.as_ref().map_or(0.0, |m| m.plan.seconds()),
        }
    }

    /// Moment of the demonstration and of the arm.
    pub fn clocks(&self) -> [f64; 2] {
        match self.phase {
            Phase::Show => [self.t, 0.0],
            Phase::Think => [self.lesson.seconds, 0.0],
            Phase::Do => [self.motion.as_ref().map_or(0.0, |m| m.plan.shown_at(self.t)), self.t],
        }
    }

    /// How many of the steps are visible, from 0 to 1.
    fn known(&self) -> f64 {
        match self.phase {
            Phase::Show if self.playing || self.t > 0.0 => 0.0,
            Phase::Think => (self.t / 1.5).min(1.0),
            _ => 1.0,
        }
    }

    pub fn step_time(&mut self, dt: f64) {
        self.now += dt;
        self.look.burst += (self.burst_to - self.look.burst) * (1.0 - (-dt * 5.0).exp());
        if (self.burst_to - self.look.burst).abs() < 2e-4 {
            self.look.burst = self.burst_to;
        }
        if let Some(to) = self.orbit_to {
            self.orbit = self.orbit.mix(&to, 1.0 - (-dt * 6.0).exp());
            if (self.orbit.at - to.at).norm() + (self.orbit.yaw - to.yaw).abs() + (self.orbit.far - to.far).abs() < 1e-3 {
                self.orbit_to = None;
            }
        }
        if !self.playing {
            return;
        }
        self.t += dt * self.speed;
        if self.t >= self.long() {
            match self.phase {
                Phase::Show => (self.phase, self.t) = (Phase::Think, 0.0),
                Phase::Think if self.motion.is_some() => (self.phase, self.t) = (Phase::Do, 0.0),
                Phase::Think if self.waiting => self.t = self.long(),
                _ => (self.t, self.playing) = (self.long(), false),
            }
        }
    }

    pub fn start(&mut self) {
        (self.phase, self.t, self.playing) = (Phase::Show, 0.0, true);
        self.tab = Tab::Log;
    }

    pub fn frame(&mut self, ui: &mut Ui, dt: f64) {
        self.hear();
        self.keys(ui);
        self.step_time(dt);
        let all = ui.max_rect();
        ui.painter().rect_filled(all, 0.0, BACK);
        let top = Rect::from_min_size(all.min, vec2(all.width(), 46.0));
        self.header(ui, top);
        let rest = Rect::from_min_max(pos2(all.left() + 4.0, top.bottom()), all.max - vec2(4.0, 4.0));
        const G: f32 = 4.0;
        let low = (rest.height() * 0.315).clamp(212.0, 330.0);
        let line = 122.0;
        let high = rest.height() - low - line - 2.0 * G;
        let hand_w = (rest.width() * 0.355).round();
        let hand = Rect::from_min_size(rest.min, vec2(hand_w, high));
        let robot = Rect::from_min_max(pos2(hand.right() + G, rest.top()), pos2(rest.right(), rest.top() + high));
        self.hand_view(ui, hand);
        self.robot_view(ui, robot);
        let time = Rect::from_min_size(pos2(rest.left(), hand.bottom() + G), vec2(rest.width(), line));
        self.timeline(ui, time);
        let y = time.bottom() + G..=rest.bottom();
        let w = rest.width() - 4.0 * G;
        let shares = [0.158, 0.200, 0.300, 0.142, 0.200];
        let mut x = rest.left();
        for (k, s) in shares.into_iter().enumerate() {
            let r = Rect::from_x_y_ranges(x..=(x + w * s).round(), y.clone());
            x = r.right() + G;
            match k {
                0 => self.map(ui, r),
                1 => self.editor(ui, r),
                2 => self.joints(ui, r),
                3 => self.fingers(ui, r),
                _ => self.tabs(ui, r),
            }
        }
        let moving = self.playing || self.waiting || self.look.burst != self.burst_to || self.orbit_to.is_some();
        if moving || self.last.iter().any(|l| l.1 < 48) {
            ui.ctx().request_repaint();
        }
    }

    fn keys(&mut self, ui: &Ui) {
        if ui.ctx().memory(|m| m.focused().is_some()) {
            return;
        }
        let (space, left, right) = ui.input(|i| (i.key_pressed(Key::Space), i.key_down(Key::ArrowLeft), i.key_down(Key::ArrowRight)));
        if space {
            self.toggle();
        }
        if left != right {
            self.playing = false;
            self.t = (self.t + if right { 0.02 } else { -0.02 }).clamp(0.0, self.long());
            ui.ctx().request_repaint();
        }
    }

    fn toggle(&mut self) {
        if self.t >= self.long() - 1e-6 && self.phase == Phase::Do {
            self.t = 0.0;
        }
        self.playing = !self.playing;
    }

    fn header(&mut self, ui: &Ui, r: Rect) {
        let y = r.center().y;
        let p = ui.painter();
        // Two dots that belong together: the hand and its copy.
        p.circle_filled(pos2(r.left() + 18.0, y), 5.0, HUMAN);
        p.circle_stroke(pos2(r.left() + 27.0, y), 5.0, Stroke::new(2.0, ROBOT));
        let n = p.text(pos2(r.left() + 41.0, y), Align2::LEFT_CENTER, "Mimicwright", bold(17.0), TEXT);
        let mut x = n.right() + 22.0;
        for t in Task::ALL {
            let w = ui.painter().layout_no_wrap(t.name().into(), words(12.5), TEXT).size().x + 20.0;
            let on = self.live.is_none() && self.lesson.film.is_none() && self.lesson.task == t;
            if button(ui, Rect::from_min_size(pos2(x, y - 13.0), vec2(w, 26.0)), t.name(), on, HUMAN, "Shows another example. The hand in it is drawn, not filmed.").clicked() {
                self.rest = self.live.take().filter(|l| !l.camera_on());
                self.pick(ui.ctx(), t, self.seed);
            }
            x += w + 4.0;
        }
        let w = ui.painter().layout_no_wrap("Your webcam".into(), words(12.5), TEXT).size().x + 20.0;
        if button(ui, Rect::from_min_size(pos2(x + 8.0, y - 13.0), vec2(w, 26.0)), "Your webcam", self.live.is_some() || self.lesson.film.is_some(), HUMAN, "Show a task with your own hand. This does not switch the camera on yet.").clicked() {
            self.go_live();
        }
        let right = r.right() - 12.0;
        let badge = "SIMULATED  ·  no real arm";
        let w = ui.painter().layout_no_wrap(badge.into(), bold(11.5), AMBER).size().x + 18.0;
        let b = Rect::from_min_max(pos2(right - w, y - 11.0), pos2(right, y + 11.0));
        ui.painter().rect_stroke(b, 2.0, Stroke::new(1.0, mix(BACK, AMBER, 0.55)), StrokeKind::Inside);
        text(ui, b.center(), Align2::CENTER_CENTER, badge, bold(11.5), AMBER);
        ui.interact(b, ui.scope_id().with("badge"), Sense::hover()).on_hover_text("The arm, its motors and the things exist only in this program. Nothing here was measured on a real robot.");
        // The three stages are also the way through the program.
        let mut x = b.left() - 18.0;
        for (i, (phase, name, color)) in [(Phase::Do, "Do", ROBOT), (Phase::Think, "Understand", TEXT), (Phase::Show, "Show", HUMAN)].into_iter().enumerate() {
            let on = self.phase == phase && (self.playing || self.t > 0.0);
            let g = ui.painter().layout_no_wrap(name.into(), if on { bold(13.0) } else { words(13.0) }, if on { color } else { FAINT });
            let w = g.size().x;
            x -= w;
            ui.painter().galley(pos2(x, y - g.size().y / 2.0), g, TEXT);
            let c = pos2(x - 13.0, y);
            ui.painter().circle_filled(c, 8.5, if on { color } else { RAISED });
            text(ui, c, Align2::CENTER_CENTER, 3 - i, bold(11.0), if on { BACK } else { QUIET });
            x = c.x - 14.0;
            if i < 2 {
                ui.painter().hline(x - 22.0..=x, y, Stroke::new(1.0, LINE));
                x -= 30.0;
            }
        }
        let play = Rect::from_min_max(pos2(x - 178.0, y - 15.0), pos2(x - 8.0, y + 15.0));
        let busy = self.playing;
        let say = if busy { "Pause" } else if self.t > 0.0 && self.t < self.long() { "Go on" } else { "Show it to the robot" };
        if main_button(ui, play, say, busy, "The hand shows the task once. Then the arm does it, with everything standing somewhere else. Space does the same.").clicked() {
            if busy || (self.t > 0.0 && self.t < self.long()) { self.playing = !busy } else { self.start() }
        }
    }

    /// Hands a picture to the graphics card. Still pictures get better with every frame.
    fn paint(&mut self, ui: &Ui, r: Rect, mut view: View) {
        let k = view.id as usize - 1;
        let same = self.last[k].0.as_ref().is_some_and(|l| l.camera == view.camera && l.numbers == view.numbers && l.loose.len() == view.loose.len() && l.loose.iter().zip(&view.loose).all(|(a, b)| a.0.at == b.0.at && a.2 == b.2));
        view.samples = if view.id == 2 { self.quality.max(2) } else { self.quality };
        if same && self.quality <= 4 {
            if self.last[k].1 >= 48 {
                view.samples = 0;
            }
            view.more = true;
            self.last[k].1 += view.samples;
        } else {
            self.last[k].1 = view.samples;
        }
        let view = Arc::new(view);
        self.last[k].0 = Some(view.clone());
        let (renderer, stage) = (self.renderer.clone(), self.stage.clone());
        let call = CallbackFn::new(move |info, painter| {
            let mut hold = renderer.lock().unwrap();
            // SAFETY: egui calls this while its context is current, always on the same thread.
            unsafe {
                if matches!(&*hold, Ok(None)) {
                    *hold = Renderer::new(painter.gl(), &stage.meshes).map(Some);
                }
                if let Ok(Some(r)) = &mut *hold {
                    let v = info.viewport_in_pixels();
                    if let Err(e) = r.draw(painter.gl(), &view, [v.left_px, v.from_bottom_px, v.width_px, v.height_px]) {
                        *hold = Err(e);
                    }
                }
            }
        });
        ui.painter().add(egui::PaintCallback { rect: r, callback: Arc::new(call) });
        if let Err(e) = &*self.renderer.lock().unwrap() {
            text(ui, r.center(), Align2::CENTER_CENTER, format!("The graphics card cannot draw this: {e}"), words(13.0), RED);
        }
    }

    fn hand_view(&mut self, ui: &Ui, r: Rect) {
        if let Some(live) = &mut self.live {
            let on = live.camera_on();
            let r = panel(ui, r, "Your hand", if on { "the camera is on" } else { "the camera is off" }, HUMAN);
            match live.draw(ui, r) {
                Said::Nothing => {}
                Said::Leave => self.live = None,
                Said::Learned(l) => {
                    self.rest = self.live.take();
                    self.take(ui.ctx(), *l, self.seed);
                    self.start();
                }
            }
            return;
        }
        let [th, _] = self.clocks();
        if let Some(film) = self.lesson.film.clone() {
            return self.own_view(ui, r, &film, th);
        }
        let r = panel(ui, r, "Your hand", "example, drawn by this program as a webcam would see it", HUMAN);
        let (hand, items) = between(&self.lesson.truth, th);
        let camera = webcam();
        let scale = f64::from(ui.ctx().pixels_per_point());
        let things: Vec<_> = items.iter().map(|i| (i.kind, i.pose())).collect();
        let view = self.stage.person(Some(&hand), &things, camera, f64::from(r.height()) * scale);
        self.paint(ui, r, view);
        let p = ui.painter().with_clip_rect(r);
        let put = |v: V3| camera.project(v, [r.width(), r.height()]).map(|q| r.min + vec2(q[0], q[1]));
        // Things as the tracker has them.
        for i in &items {
            mark(&p, i, &put);
        }
        self.measured(ui, r, th, &put);
    }

    /// The pictures of the webcam with everything that was found in them.
    fn own_view(&mut self, ui: &Ui, r: Rect, film: &crate::brain::Film, th: f64) {
        let r = panel(ui, r, "Your hand", "from your webcam, kept only in memory", HUMAN);
        let n = film.pictures.partition_point(|p| p.0 <= th + 1e-6).saturating_sub(1);
        let Some((_, picture)) = film.pictures.get(n) else { return };
        if self.shown.as_ref().is_none_or(|s| s.0 != n) {
            let image = egui::ColorImage::from_rgb([picture.w, picture.h], &picture.rgb);
            self.shown = Some((n, ui.ctx().load_texture("film", image, egui::TextureOptions::LINEAR)));
        }
        let size = vec2(picture.w as f32, picture.h as f32);
        let k = (r.width() / size.x).min(r.height() / size.y);
        let at = Rect::from_center_size(r.center(), size * k);
        let p = ui.painter().with_clip_rect(r);
        if let Some((_, t)) = &self.shown {
            p.image(t.id(), at, Rect::from_min_max(Pos2::ZERO, pos2(1.0, 1.0)), Color32::WHITE);
        }
        let put = |v: V3| film.lens.project(v).map(|q| at.min + vec2(q.x as f32, q.y as f32) * k);
        for i in &between(&self.lesson.truth, th).1 {
            mark(&p, i, &put);
        }
        self.measured(ui, r, th, &put);
    }

    fn measured(&self, ui: &Ui, r: Rect, th: f64, put: &dyn Fn(V3) -> Option<Pos2>) {
        let p = ui.painter().with_clip_rect(r);
        // The hand as it was measured, with all its errors.
        let f = ((th * FPS).round() as usize).min(self.lesson.track.frames.len() - 1);
        if let Some(h) = &self.lesson.track.frames[f].hand {
            let q: [Option<Pos2>; 21] = std::array::from_fn(|k| h.get(k).and_then(|v| put(*v)));
            bones(&p, &q);
            if let (Some(a), Some(b)) = (q[THUMB], q[INDEX]) {
                p.add(Shape::dashed_line(&[a, b], Stroke::new(1.4, AMBER), 4.0, 3.0));
                let m = a + (b - a) * 0.5 + vec2(0.0, 16.0);
                let s = format!("{} mm", num(self.lesson.gap[f] * 1000.0, 0));
                let g = p.layout_no_wrap(s, mono(11.0), AMBER);
                p.rect_filled(Rect::from_center_size(m, g.size()).expand2(vec2(4.0, 1.0)), 1.0, fade(BACK, 0.72));
                p.galley(m - g.size() / 2.0, g, AMBER);
            }
        } else {
            p.text(r.center_top() + vec2(0.0, 26.0), Align2::CENTER_CENTER, "no hand in this picture", mono(12.0), RED);
        }
        let s = self.shown_step(th);
        self.caption(ui, r, s.map(|s| s.1), HUMAN, th, self.lesson.seconds);
    }

    fn shown_step(&self, th: f64) -> Option<(usize, Step)> {
        if self.known() < 1.0 || (self.phase == Phase::Show && self.t == 0.0) {
            return None;
        }
        self.skill.carries.iter().enumerate().find_map(|(n, c)| (0..7).find(|k| th >= c.times[*k] && th < c.times[*k + 1]).map(|k| (n, Step::ALL[k])))
    }

    fn caption(&self, ui: &Ui, r: Rect, s: Option<Step>, color: Color32, t: f64, all: f64) {
        let p = ui.painter();
        let foot = Rect::from_min_max(pos2(r.left(), r.bottom() - 34.0), r.max);
        let mut m = egui::Mesh::default();
        m.colored_vertex(foot.left_top() - vec2(0.0, 26.0), Color32::TRANSPARENT);
        m.colored_vertex(foot.right_top() - vec2(0.0, 26.0), Color32::TRANSPARENT);
        m.colored_vertex(foot.right_bottom(), fade(BACK, 0.85));
        m.colored_vertex(foot.left_bottom(), fade(BACK, 0.85));
        m.add_triangle(0, 1, 2);
        m.add_triangle(0, 2, 3);
        p.add(m);
        if let Some(s) = s {
            p.text(pos2(r.left() + 13.0, r.bottom() - 10.0), Align2::LEFT_BOTTOM, s.name(), bold(24.0), color);
        }
        p.text(pos2(r.right() - 12.0, r.bottom() - 12.0), Align2::RIGHT_BOTTOM, format!("{} / {} s", num(t, 2), num(all, 2)), mono(12.0), TEXT);
    }

    fn robot_view(&mut self, ui: &Ui, r: Rect) {
        let [_, t] = self.clocks();
        let note = format!("six joints, {} parts, {} triangles, own design", count(self.stage.arm_parts), count(self.stage.arm_triangles));
        let r = panel(ui, r, "The arm", &note, ROBOT);
        let a = ui.interact(r, ui.scope_id().with("robot view"), Sense::click_and_drag());
        let arm = self.worker.arm.clone();
        let (q, half, things) = match &self.motion {
            Some(m) => {
                let s = &m.record.shots[index(t, m.record.shots.len())];
                (s.q.clone(), s.half, m.items.iter().zip(&s.things).map(|(i, p)| (i.kind, *p)).collect::<Vec<_>>())
            }
            None => (arm.rest.clone(), 0.034, self.bench.iter().map(|i| (i.kind, i.pose())).collect()),
        };
        // The mouse: turn, move, nearer.
        let (drag, scroll, shift) = (a.drag_delta(), if a.hovered() { ui.input(|i| i.smooth_scroll_delta().y) } else { 0.0 }, ui.input(|i| i.modifiers.shift));
        if drag != Vec2::ZERO && self.drag.is_none() {
            self.orbit_to = None;
            if shift || a.dragged_by(egui::PointerButton::Middle) || a.dragged_by(egui::PointerButton::Secondary) {
                let k = self.orbit.far * 0.0011;
                let side = V3::new(-self.orbit.yaw.sin(), self.orbit.yaw.cos(), 0.0);
                self.orbit.at += side * -f64::from(drag.x) * k + V3::z() * f64::from(drag.y) * k;
                self.follow = false;
            } else {
                self.orbit.yaw -= f64::from(drag.x) * 0.007;
                self.orbit.pitch = (self.orbit.pitch + f64::from(drag.y) * 0.006).clamp(0.02, 1.45);
            }
        }
        if scroll != 0.0 {
            self.orbit_to = None;
            self.orbit.far = (self.orbit.far * (-f64::from(scroll) * 0.0016).exp()).clamp(0.22, 2.6);
        }
        if self.follow {
            let h = arm.hand_at(&q).t + V3::z() * 0.05;
            self.orbit.at = self.orbit.at * 0.86 + h * 0.14;
        }
        let camera = self.orbit.camera();
        let mut lines = Vec::new();
        if let Some(m) = &self.motion {
            let k = index(t, m.plan.way.len());
            let ahead: Vec<V3> = m.plan.way[k..].iter().step_by(4).copied().collect();
            // Points on top of each other would make a tube without a direction.
            let mut way: Vec<V3> = Vec::new();
            for p in ahead {
                if way.last().is_none_or(|l| (l - p).norm() > 0.0035) {
                    way.push(p);
                }
            }
            if way.len() > 2 && self.look.burst < 0.01 {
                lines.push((way, 0.0011, Mat::Glow, 0.0));
            }
        }
        let scale = f64::from(ui.ctx().pixels_per_point());
        let screen = self.motion.as_ref().map(|m| Arc::new(scope::picture(&arm, &m.record, t)));
        let view = self.stage.robot(&arm, Moment { q: &q, half, things: &things, lines }, &self.look, camera, f64::from(r.height()) * scale, screen);
        self.paint(ui, r, view);
        let p = ui.painter().with_clip_rect(r);
        let put = |v: V3| camera.project(v, [r.width(), r.height()]).map(|q| r.min + vec2(q[0], q[1]));
        // Goals of the carries that are still to come.
        if let Some(m) = &self.motion
            && self.look.burst < 0.01
            && let Some(s) = m.plan.span(t).map(|i| m.plan.spans[i]).filter(|s| (s.step as u8) < Step::Release as u8)
        {
            let c = &self.skill.carries[s.carry];
            let kind = m.items[c.thing].kind;
            let at = match c.goal {
                Goal::At(g) => m.record.shots[index(t, m.record.shots.len())].things[g].t + V3::z() * m.items[g].kind.top(),
                Goal::Spot => V3::new(c.offset[0], c.offset[1], 0.0),
            };
            let ring: Vec<Pos2> = (0..=48).filter_map(|k| put(at + V3::new((f64::from(k) * 0.1309).cos(), (f64::from(k) * 0.1309).sin(), 0.02) * kind.radius())).collect();
            p.extend(Shape::dashed_line(&ring, glow_of(fade(ROBOT, 0.9)), 6.0, 5.0));
        }
        if self.labels && self.look.burst > 0.6 {
            self.names(&p, r, &q, half, &put, ((self.look.burst - 0.6) / 0.4) as f32);
        }
        let s = self.motion.as_ref().filter(|_| self.phase == Phase::Do).and_then(|m| m.plan.span(t).map(|i| m.plan.spans[i].step));
        self.caption(ui, r, s, ROBOT, t, self.motion.as_ref().map_or(0.0, |m| m.plan.seconds()));
        self.view_tools(ui, r);
        if let Some(e) = &self.trouble {
            let c = pos2(r.center().x, r.top() + 60.0);
            let g = ui.painter().layout(format!("The arm refuses: {e}. Drag a thing nearer, or change a step."), words(14.0), TEXT, r.width() * 0.6);
            let b = Rect::from_center_size(c, g.size()).expand2(vec2(14.0, 9.0));
            ui.painter().rect_filled(b, 2.0, fade(BACK, 0.9));
            ui.painter().rect_stroke(b, 2.0, Stroke::new(1.0, RED), StrokeKind::Inside);
            ui.painter().galley(b.min + vec2(14.0, 9.0), g, TEXT);
        } else if self.phase == Phase::Do
            && !self.playing
            && self.t >= self.long() - 1e-6
            && let Some(m) = &self.motion
        {
            let v = &m.record.verdict;
            let (c, s) = if v.good { (ROBOT, format!("Done: {}", v.why)) } else { (RED, format!("Failed: {}", v.why)) };
            let g = ui.painter().layout_no_wrap(s, bold(16.0), c);
            let b = Rect::from_center_size(pos2(r.center().x, r.top() + 40.0), g.size()).expand2(vec2(16.0, 9.0));
            ui.painter().rect_filled(b, 2.0, fade(BACK, 0.88));
            ui.painter().rect_stroke(b, 2.0, Stroke::new(1.0, c), StrokeKind::Inside);
            ui.painter().galley(b.min + vec2(16.0, 9.0), g, c);
        }
    }

    /// Names of the big parts beside the pulled apart arm, with lines to them.
    fn names(&self, p: &egui::Painter, r: Rect, q: &[f64], half: f64, put: &dyn Fn(V3) -> Option<Pos2>, alpha: f32) {
        const SHOWN: [&str; 16] = ["rotor magnet", "stator sheet", "copper coil", "sun gear", "planet gear", "ring gear", "planet carrier", "bearing ball", "encoder board", "belt tooth", "belt wheel", "bevel gear", "rack", "rail", "finger", "slip ring"];
        let post = mimicwright_shop::parts::Posture::new(&self.worker.arm, q, half, self.look.burst);
        let mut found: Vec<(Pos2, &str)> = Vec::new();
        for n in SHOWN {
            if self.look.only.is_some_and(|g| self.stage.parts.iter().any(|x| x.name == n && x.group != g)) {
                continue;
            }
            // The one that is nearest to the eye.
            let eye = self.orbit.camera().eye;
            let best = self.stage.parts[..self.stage.arm_parts].iter().filter(|x| x.name == n).map(|x| post.place(x, &self.stage.belts).t).min_by(|a, b| (a - eye).norm().total_cmp(&(b - eye).norm()));
            if let Some(c) = best.and_then(put).filter(|c| r.shrink(20.0).contains(*c)) {
                found.push((c, n));
            }
        }
        found.sort_by(|a, b| a.0.y.total_cmp(&b.0.y));
        let mut across: Vec<f32> = found.iter().map(|f| f.0.x).collect();
        across.sort_by(f32::total_cmp);
        let mid = across.get(across.len() / 2).copied().unwrap_or(0.0);
        for left in [true, false] {
            let list: Vec<_> = found.iter().filter(|f| (f.0.x < mid) == left).collect();
            let mut y = r.top() + 62.0;
            for (c, n) in list {
                y = y.max(c.y - 10.0);
                let g = p.layout_no_wrap((*n).into(), words(12.5), fade(TEXT, alpha));
                let x = if left { r.left() + 18.0 } else { r.right() - 170.0 - g.size().x };
                let end = pos2(if left { x + g.size().x + 6.0 } else { x - 6.0 }, y);
                let knee = pos2(end.x + (y - c.y).abs().min(40.0) * if left { 1.0 } else { -1.0 }, end.y);
                let s = Stroke::new(1.0, fade(ROBOT, 0.75 * alpha));
                p.line_segment([end, knee], s);
                p.line_segment([knee, *c], s);
                p.circle_filled(*c, 2.5, fade(ROBOT, alpha));
                p.rect_filled(Rect::from_min_size(pos2(x, y - g.size().y / 2.0), g.size()).expand2(vec2(3.0, 0.0)), 1.0, fade(BACK, 0.55 * alpha));
                p.galley(pos2(x, y - g.size().y / 2.0), g, TEXT);
                y += 21.0;
            }
        }
    }

    fn view_tools(&mut self, ui: &Ui, r: Rect) {
        let mut x = r.left() + 10.0;
        for (i, (n, o, tip)) in VIEWS.into_iter().enumerate() {
            let w = 26.0 + n.len() as f32 * 6.4;
            let on = if i == 2 { self.follow } else { !self.follow && (self.orbit.at - o.at).norm() + (self.orbit.yaw - o.yaw).abs() + (self.orbit.pitch - o.pitch).abs() < 0.02 };
            if button(ui, Rect::from_min_size(pos2(x, r.top() + 10.0), vec2(w, 24.0)), n, on, ROBOT, tip).clicked() {
                self.follow = i == 2;
                self.orbit_to = Some(o);
            }
            x += w + 4.0;
        }
        // Groups of parts, with how many there are.
        let w = 146.0;
        let mut y = r.top() + 10.0;
        let mut over = None;
        for g in Group::ALL.into_iter().filter(|g| *g != Group::Bench) {
            let n = self.stage.parts[..self.stage.arm_parts].iter().filter(|p| p.group == g).count();
            let b = Rect::from_min_size(pos2(r.right() - w - 10.0, y), vec2(w, 20.0));
            let on = self.look.only == Some(g);
            let a = ui.interact(b, ui.scope_id().with(("group", g as usize)), Sense::click()).on_hover_text("Click to see only these parts, click again for all");
            a.widget_info(|| egui::WidgetInfo::selected(egui::Role::Button, true, on, g.name()));
            let hot = a.hovered() || on;
            ui.painter().rect_filled(b, 1.0, fade(if hot { RAISED } else { BACK }, if hot { 0.95 } else { 0.62 }));
            if on {
                ui.painter().vline(b.left() + 1.0, b.y_range(), Stroke::new(2.0, ROBOT));
            }
            text(ui, pos2(b.left() + 9.0, b.center().y), Align2::LEFT_CENTER, g.name(), words(12.0), if hot { TEXT } else { QUIET });
            text(ui, pos2(b.right() - 8.0, b.center().y), Align2::RIGHT_CENTER, n, mono(11.0), if hot { ROBOT } else { FAINT });
            if a.hovered() {
                over = Some(g);
            }
            if a.clicked() {
                self.look.only = if on { None } else { Some(g) };
            }
            y += 21.0;
        }
        self.look.chosen = over;
        let mut y = y + 10.0;
        let back = Rect::from_min_size(pos2(r.right() - w - 10.0, y), vec2(w, 96.0));
        ui.painter().rect_filled(back, 1.0, fade(BACK, 0.72));
        let look = &mut self.look;
        for (label, v, tip) in [("Pull apart", &mut self.burst_to, "Moves all parts away from each other. The arm goes on working."), ("Cut open", &mut look.cut, "Takes a piece out of the housings, so that the motors and gears can be seen"), ("See through", &mut look.glass, "Makes the housings clear")] {
            let s = Scale { label, range: [0.0, 1.0], unit: " %", times: 100.0, digits: 0, color: ROBOT, tip, mark: None };
            slider(ui, Rect::from_min_size(pos2(back.left() + 9.0, y + 3.0), vec2(w - 18.0, 27.0)), v, &s);
            y += 31.0;
        }
    }

    fn timeline(&mut self, ui: &Ui, r: Rect) {
        let r = panel(ui, r, "Steps", "above: what the hand did, below: what the arm makes of it. Click a step to change it, drag along to move in time.", TEXT);
        let [th, tr] = self.clocks();
        let left = r.left() + 62.0;
        let right = r.right() - 116.0;
        let up = Rect::from_min_max(pos2(left, r.top() + 7.0), pos2(right, r.top() + 34.0));
        let low = Rect::from_min_max(pos2(left, r.bottom() - 34.0), pos2(right, r.bottom() - 7.0));
        let hs = self.lesson.seconds;
        let rs = self.motion.as_ref().map_or(1.0, |m| m.plan.seconds());
        let hx = |t: f64| left + (right - left) * (t / hs) as f32;
        let rx = |t: f64| left + (right - left) * (t / rs) as f32;
        let p = ui.painter().with_clip_rect(r);
        text(ui, pos2(left - 9.0, up.center().y), Align2::RIGHT_CENTER, "Hand", bold(12.0), HUMAN);
        text(ui, pos2(left - 9.0, low.center().y), Align2::RIGHT_CENTER, "Arm", bold(12.0), ROBOT);
        p.rect_filled(up, 1.0, BACK);
        p.rect_filled(low, 1.0, BACK);
        // Finger gap and height of the hand, faint behind its steps.
        let curve = |v: &[f64], top: f64, c: Color32| {
            let pts: Vec<Pos2> = v.iter().enumerate().filter(|(i, _)| *i as f64 / FPS <= th || self.known() >= 1.0).map(|(i, g)| pos2(hx(i as f64 / FPS), up.bottom() - 2.0 - (g / top).clamp(0.0, 1.0) as f32 * (up.height() - 4.0))).collect();
            p.add(Shape::line(pts, Stroke::new(1.2, c)));
        };
        let known = self.known();
        if known < 1.0 {
            curve(&self.lesson.gap, 0.13, AMBER);
            curve(&self.lesson.height, 0.35, HUMAN);
        }
        let all = self.skill.carries.len() * 7;
        let shown = (known * all as f64).ceil() as usize;
        let mut hit = None;
        for (n, c) in self.skill.carries.iter().enumerate() {
            for (k, s) in Step::ALL.into_iter().enumerate() {
                if n * 7 + k >= shown {
                    break;
                }
                let a = Rect::from_x_y_ranges(hx(c.times[k])..=hx(c.times[k + 1]), up.y_range());
                let on = self.chosen == (n, s);
                self.block(&p, a, s, HUMAN, on, th >= c.times[k] && th < c.times[k + 1] && self.t > 0.0);
                let ra = ui.interact(a, ui.scope_id().with(("hand step", n, k)), Sense::click());
                ra.widget_info(|| egui::WidgetInfo::selected(egui::Role::Button, true, on, format!("{} of carry {}", s.name(), n + 1)));
                if ra.clicked() {
                    hit = Some((n, s));
                }
                let mut b = None;
                if let Some(m) = &self.motion
                    && let Some(z) = m.plan.spans.iter().find(|z| z.carry == n && z.step == s)
                {
                    let q = Rect::from_x_y_ranges(rx(z.from)..=rx(z.to), low.y_range());
                    // The same step above and below.
                    let c = fade(mix(step_color(s, HUMAN), step_color(s, ROBOT), 0.5), if on { 0.55 } else { 0.20 });
                    p.add(Shape::convex_polygon(vec![pos2(a.left() + 0.5, up.bottom()), pos2(a.right() - 0.5, up.bottom()), pos2(q.right() - 0.5, low.top()), pos2(q.left() + 0.5, low.top())], c, Stroke::NONE));
                    b = Some((q, *z));
                }
                if let Some((q, z)) = b {
                    self.block(&p, q, s, ROBOT, on, self.phase == Phase::Do && tr >= z.from && tr < z.to);
                    if ui.interact(q, ui.scope_id().with(("arm step", n, k)), Sense::click()).clicked() {
                        hit = Some((n, s));
                    }
                }
            }
        }
        if let Some(h) = hit {
            self.chosen = h;
        }
        // Playheads, joined through the middle.
        if self.phase == Phase::Do || self.t > 0.0 {
            let (a, b) = (hx(th), rx(tr));
            p.vline(a, up.top() - 5.0..=up.bottom(), Stroke::new(2.0, Color32::WHITE));
            if self.phase == Phase::Do {
                p.line_segment([pos2(a, up.bottom()), pos2(b, low.top())], Stroke::new(1.0, fade(Color32::WHITE, 0.6)));
                p.vline(b, low.top()..=low.bottom() + 5.0, Stroke::new(2.0, Color32::WHITE));
            }
        }
        // Dragging in a row moves the time there.
        for (rect, phase, len) in [(up, Phase::Show, hs), (low, Phase::Do, rs)] {
            let a = ui.interact(rect.expand2(vec2(0.0, 5.0)), ui.scope_id().with(("scrub", phase as usize)), Sense::drag());
            if let Some(q) = a.interact_pointer_pos().filter(|_| a.dragged() && (phase == Phase::Show || self.motion.is_some())) {
                (self.phase, self.playing) = (phase, false);
                self.t = (f64::from((q.x - left) / (right - left)) * len).clamp(0.001, len);
            }
        }
        let x = right + 12.0;
        if button(ui, Rect::from_min_size(pos2(x, up.top()), vec2(94.0, 26.0)), if self.playing { "Pause" } else { "Play" }, self.playing, TEXT, "Space").clicked() {
            self.toggle();
        }
        for (i, s) in [0.25, 1.0, 2.0].into_iter().enumerate() {
            let b = Rect::from_min_size(pos2(x + 32.0 * i as f32, low.top()), vec2(30.0, 26.0));
            if button(ui, b, ["¼×", "1×", "2×"][i], self.speed == s, TEXT, "How fast the time runs").clicked() {
                self.speed = s;
            }
        }
    }

    fn block(&self, p: &egui::Painter, r: Rect, s: Step, base: Color32, on: bool, now: bool) {
        let c = step_color(s, base);
        let r = Rect::from_min_max(r.min + vec2(0.5, 0.0), r.max - vec2(0.5, 0.0));
        p.rect_filled(r, 1.0, if now { mix(c, Color32::WHITE, 0.22) } else { c });
        if on {
            p.rect_stroke(r.expand(1.5), 2.0, Stroke::new(1.5, Color32::WHITE), StrokeKind::Outside);
        }
        let dark = matches!(s, Step::Grab | Step::Release | Step::Move | Step::Lift | Step::Place);
        let g = p.layout_no_wrap(s.name().into(), bold(12.0), if dark { rgb(0x120d0a) } else { TEXT });
        if g.size().x + 6.0 < r.width() {
            p.galley(r.center() - g.size() / 2.0, g, TEXT);
        }
    }

    /// Where a place of the bench is drawn on the map.
    pub fn on_map(&self, x: f64, y: f64) -> Pos2 {
        let (foot, k) = self.map_at;
        pos2(foot.x - y as f32 * k, foot.y - x as f32 * k)
    }

    fn map(&mut self, ui: &Ui, r: Rect) {
        let r = panel(ui, r, "Bench from above", "drag a thing", ROBOT);
        let area = Rect::from_min_max(r.min, pos2(r.right(), r.bottom() - 32.0));
        let p = ui.painter().with_clip_rect(area);
        // x of the bench goes up, y goes left, as seen from the foot of the arm.
        let k = (area.width() / 1.00).min(area.height() / 0.76);
        let foot = pos2(area.center().x, area.center().y + 0.31 * k);
        self.map_at = (foot, k);
        let to = |x: f64, y: f64| pos2(foot.x - y as f32 * k, foot.y - x as f32 * k);
        for rr in [0.2f32, 0.4, 0.6] {
            p.circle_stroke(foot, rr * k, Stroke::new(1.0, GRID));
            p.text(pos2(foot.x + 3.0, foot.y - rr * k), Align2::LEFT_BOTTOM, format!("{:.0} cm", rr * 100.0), mono(9.5), FAINT);
        }
        let mat = Rect::from_two_pos(to(0.155, 0.42), to(0.655, -0.42));
        p.rect_stroke(mat, 1.0, Stroke::new(1.0, LINE), StrokeKind::Inside);
        // Benches of the test, with how they ended.
        for t in &self.trials {
            if let Some(c) = self.skill.carries.first()
                && let Some(i) = t.items.get(c.thing)
            {
                p.circle_filled(to(i.x, i.y), 2.2, fade(if t.good { ROBOT } else { RED }, if t.good { 0.55 } else { 1.0 }));
            }
        }
        let [_, t] = self.clocks();
        if let Some(m) = &self.motion {
            let way: Vec<Pos2> = m.plan.way.iter().step_by(5).map(|v| to(v.x, v.y)).collect();
            p.add(Shape::line(way, Stroke::new(1.2, fade(ROBOT, 0.5))));
            let h = self.worker.arm.hand_at(&m.record.shots[index(t, m.record.shots.len())].q).t;
            p.circle_stroke(to(h.x, h.y), 4.5, Stroke::new(1.6, ROBOT));
        }
        p.circle_filled(foot, 0.055 * k, RAISED);
        p.circle_stroke(foot, 0.055 * k, Stroke::new(1.2, ROBOT));
        // Where it was shown, faint, and where it is now.
        for i in &self.lesson.truth.items[0] {
            p.circle_stroke(to(i.x, i.y), i.kind.radius() as f32 * k, Stroke::new(1.0, fade(HUMAN, 0.55)));
        }
        let a = ui.interact(area, ui.scope_id().with("map"), Sense::click_and_drag());
        let at = a.interact_pointer_pos().map(|q| (f64::from((foot.y - q.y) / k), f64::from((foot.x - q.x) / k)));
        if a.drag_started() || (a.is_pointer_button_down_on() && self.drag.is_none()) {
            self.drag = at.and_then(|(x, y)| (0..self.bench.len()).filter(|i| (self.bench[*i].x - x).hypot(self.bench[*i].y - y) < self.bench[*i].kind.radius() + 0.02).min_by(|a, b| self.bench[*a].kind.radius().total_cmp(&self.bench[*b].kind.radius())));
        }
        if let (Some(i), Some((x, y))) = (self.drag, at) {
            let (x, y) = (x.clamp(0.12, 0.64), y.clamp(-0.55, 0.55));
            // Two things cannot stand in the same place.
            let me = self.bench[i].kind.radius();
            let free = self.bench.iter().enumerate().all(|(k, o)| k == i || (o.x - x).hypot(o.y - y) > o.kind.radius() + me + 0.004);
            if free && (self.bench[i].x - x).hypot(self.bench[i].y - y) > 1e-4 {
                (self.bench[i].x, self.bench[i].y) = (x, y);
                (self.phase, self.t, self.playing) = (Phase::Do, 0.0, false);
                self.trial = None;
                self.motion = None;
                self.solve(ui.ctx());
            }
        }
        if !a.is_pointer_button_down_on() && !a.dragged() {
            self.drag = None;
        }
        for (n, i) in self.bench.iter().enumerate() {
            let c = to(i.x, i.y);
            let rr = i.kind.radius() as f32 * k;
            let on = self.drag == Some(n);
            let fill = mix(PANEL, TEXT, if on { 0.5 } else { 0.24 });
            if i.kind == Kind::Cup {
                let rr = 0.031 * k;
                p.line_segment([c, to(i.x + 0.048 * i.yaw.cos(), i.y + 0.048 * i.yaw.sin())], Stroke::new(3.0, TEXT));
                p.circle(c, rr, fill, Stroke::new(1.3, TEXT));
            } else if i.kind.round() {
                p.circle(c, rr, fill, Stroke::new(1.3, TEXT));
            } else {
                let w = i.kind.width() / 2.0;
                let l = if matches!(i.kind, Kind::Cube) { w } else { (i.kind.radius().powi(2) - w * w).max(w * w).sqrt() };
                let (s, co) = i.yaw.sin_cos();
                let pts = [(l, w), (-l, w), (-l, -w), (l, -w)].map(|(a, b)| to(i.x + a * co - b * s, i.y + a * s + b * co)).to_vec();
                p.add(Shape::convex_polygon(pts, fill, Stroke::new(1.3, TEXT)));
            }
            let small = rr < 15.0;
            p.text(if small { c + vec2(0.0, rr + 2.0) } else { c }, if small { Align2::CENTER_TOP } else { Align2::CENTER_CENTER }, i.kind.name(), words(11.0), TEXT);
        }
        let b = Rect::from_min_max(pos2(r.left() + 6.0, r.bottom() - 28.0), r.max - vec2(6.0, 5.0));
        let half = b.width() / 2.0 - 2.0;
        if button(ui, Rect::from_min_size(b.min, vec2(half, b.height())), "Other places", false, ROBOT, "Puts everything somewhere else, where the hand never showed it").clicked() {
            self.seed += 1;
            self.fresh_bench(self.seed * 31);
            (self.phase, self.t, self.playing) = (Phase::Do, 0.0, true);
            self.solve(ui.ctx());
        }
        if button(ui, Rect::from_min_size(b.min + vec2(half + 4.0, 0.0), vec2(half, b.height())), "As shown", false, HUMAN, "Puts everything back to where the hand found it").clicked() {
            self.bench = self.lesson.truth.items[0].clone();
            self.trial = None;
            (self.phase, self.t, self.playing) = (Phase::Do, 0.0, true);
            self.solve(ui.ctx());
        }
    }

    fn editor(&mut self, ui: &Ui, r: Rect) {
        let (n, step) = self.chosen;
        let n = n.min(self.skill.carries.len().saturating_sub(1));
        let title = format!("{}, carry {} of {}", step.name(), n + 1, self.skill.carries.len());
        let r = panel(ui, r, &title, "", TEXT).shrink2(vec2(9.0, 5.0));
        let before = self.skill.clone();
        let kinds = self.skill.kinds.clone();
        let first = self.lesson.learned.carries.get(n).cloned();
        if self.skill.carries.is_empty() {
            text(ui, r.center(), Align2::CENTER_CENTER, "No steps are left", words(13.0), QUIET);
        } else {
            let c = &mut self.skill.carries[n];
            let kind = kinds[c.thing];
            let goal = match c.goal {
                Goal::At(g) => format!("{} → {}", kind.name(), kinds[g].name()),
                Goal::Spot => format!("{} → this place on the bench", kind.name()),
            };
            text(ui, r.min, Align2::LEFT_TOP, goal, bold(14.0), ROBOT);
            // Where it belongs: another thing, or a fixed place.
            let mut x = r.right();
            for (name, g, tip) in [("fixed place", Goal::Spot, "Always puts it at the same place of the bench"), ("on the thing", first.as_ref().map_or(Goal::Spot, |f| f.goal), "Puts it onto the other thing, wherever that stands")] {
                if g == Goal::Spot && name != "fixed place" {
                    continue;
                }
                let w = 78.0;
                x -= w;
                if button(ui, Rect::from_min_size(pos2(x, r.top() - 2.0), vec2(w - 3.0, 20.0)), name, c.goal == g, ROBOT, tip).clicked() && c.goal != g {
                    c.offset = match (g, c.goal) {
                        (Goal::Spot, Goal::At(k)) => [self.bench[k].x, self.bench[k].y],
                        _ => first.as_ref().map_or([0.0; 2], |f| f.offset),
                    };
                    c.goal = g;
                }
            }
            let hold = hold_range(kind);
            let wide = if c.goal == Goal::Spot { [[0.16, 0.60], [-0.45, 0.45]] } else { [[-0.12, 0.12]; 2] };
            let f = first.unwrap_or_else(|| c.clone());
            let same = c.goal == f.goal;
            type Row<'a> = (&'a str, &'a mut f64, [f64; 2], &'a str, f64, usize, &'a str, Option<f64>, &'a [Step]);
            let [ox, oy] = &mut c.offset;
            let rows: [Row; 8] = [
                ("Grip height", &mut c.hold, hold, " mm", 1000.0, 0, "How high the fingers take it", Some(f.hold), &[Step::Reach, Step::Grab]),
                ("Grip force", &mut c.force, [2.0, 40.0], " N", 1.0, 1, "Too little and it slips, too much and a real cup would break", Some(f.force), &[Step::Grab]),
                ("Lift height", &mut c.lift, [0.03, 0.30], " mm", 1000.0, 0, "Highest point of the way", Some(f.lift), &[Step::Lift, Step::Move]),
                ("Turn", &mut c.turned, [-std::f64::consts::PI, std::f64::consts::PI], "°", 57.29578, 0, "How far it is turned on the way", Some(f.turned), &[Step::Move]),
                ("Forward", ox, wide[0], " mm", 1000.0, 0, "Where it is put down, away from the arm", same.then_some(f.offset[0]), &[Step::Place]),
                ("Sideways", oy, wide[1], " mm", 1000.0, 0, "Where it is put down, to the left of the arm", same.then_some(f.offset[1]), &[Step::Place]),
                ("Let go at", &mut c.drop, [0.0, 0.06], " mm", 1000.0, 0, "Height over the surface where the fingers open", Some(f.drop), &[Step::Place, Step::Release]),
                ("Speed", &mut self.skill.speed, [0.25, 2.5], "×", 1.0, 2, "1 is as fast as the hand. The motors may not manage it.", Some(1.0), &[Step::Reach, Step::Retreat, Step::Move]),
            ];
            let top = r.top() + 27.0;
            let h = ((r.bottom() - 28.0 - top) / 4.0).min(38.0);
            let w = (r.width() - 14.0) / 2.0;
            for (i, (label, v, range, unit, times, digits, tip, mark, steps)) in rows.into_iter().enumerate() {
                let at = pos2(r.left() + (w + 14.0) * (i / 4) as f32, top + h * (i % 4) as f32);
                let color = if steps.contains(&step) { ROBOT } else { FAINT };
                slider(ui, Rect::from_min_size(at, vec2(w, 28.0)), v, &Scale { label, range, unit, times, digits, color, tip, mark });
            }
            let y = r.bottom() - 23.0;
            let b = (r.width() - 8.0) / 3.0;
            if button(ui, Rect::from_min_size(pos2(r.left(), y), vec2(b, 24.0)), "As shown", false, HUMAN, "Forgets all changes. The coral marks on the scales are what the hand showed.").clicked() {
                self.skill = self.lesson.learned.clone();
            }
            if button(ui, Rect::from_min_size(pos2(r.left() + b + 4.0, y), vec2(b, 24.0)), "Later", false, TEXT, "Does this carry after the next one").clicked() && n + 1 < self.skill.carries.len() {
                self.skill.carries.swap(n, n + 1);
                self.chosen.0 = n + 1;
            }
            if button(ui, Rect::from_min_size(pos2(r.left() + 2.0 * (b + 4.0), y), vec2(b, 24.0)), "Leave out", false, RED, "Takes this carry out. “As shown” brings it back.").clicked() && self.skill.carries.len() > 1 {
                self.skill.carries.remove(n);
                self.chosen.0 = 0;
            }
        }
        if self.skill != before {
            if self.phase != Phase::Do {
                (self.phase, self.t, self.playing) = (Phase::Do, 0.0, false);
            }
            self.trial = None;
            self.solve(ui.ctx());
        }
    }

    fn joints(&mut self, ui: &Ui, r: Rect) {
        let note = match self.chart {
            Chart::Angle => "degrees, shaded: ends of the joint",
            Chart::Speed => "share of the fastest speed",
            Chart::Load => "share of the largest torque, planned up to 80 %",
        };
        let full = r;
        let r = panel(ui, r, "Joints", note, ROBOT);
        let mut x = full.right() - 5.0;
        for (c, n) in [(Chart::Load, "Load"), (Chart::Speed, "Speed"), (Chart::Angle, "Angle")] {
            x -= 48.0;
            if button(ui, Rect::from_min_size(pos2(x, full.top() + 2.0), vec2(46.0, 19.0)), n, self.chart == c, ROBOT, "").clicked() {
                self.chart = c;
            }
        }
        let Some(m) = &self.motion else {
            text(ui, r.center(), Align2::CENTER_CENTER, if self.waiting { "Planning…" } else { "No motion: the arm refused this bench" }, words(12.5), FAINT);
            return;
        };
        let arm = &self.worker.arm;
        let [_, t] = self.clocks();
        let long = m.plan.seconds();
        let (w, h) = (r.width() / 2.0, r.height() / 3.0);
        for k in 0..6 {
            let j = &arm.joints[k];
            let b = Rect::from_min_size(r.min + vec2(w * (k / 3) as f32, h * (k % 3) as f32), vec2(w, h));
            let p = ui.painter().with_clip_rect(b);
            p.rect_stroke(b, 0.0, Stroke::new(0.5, LINE), StrokeKind::Inside);
            let q = Rect::from_min_max(b.min + vec2(6.0, 19.0), b.max - vec2(6.0, 5.0));
            let (lo, hi) = match self.chart {
                Chart::Angle => {
                    let v = m.record.shots.iter().map(|s| s.q[k]);
                    let (a, b) = v.fold((f64::INFINITY, f64::NEG_INFINITY), |s, v| (s.0.min(v), s.1.max(v)));
                    let pad = ((b - a) * 0.15).max(0.12);
                    (a - pad, b + pad)
                }
                _ => {
                    let v = m.record.shots.iter().map(|s| if self.chart == Chart::Load { s.tau[k] / j.torque } else { s.v[k] / j.speed });
                    let top = (v.map(f64::abs).fold(0.0, f64::max) * 1.25).clamp(0.12, 1.0);
                    (-top, top)
                }
            };
            let y = |v: f64| q.bottom() - q.height() * ((v - lo) / (hi - lo)).clamp(0.0, 1.0) as f32;
            let xx = |t: f64| q.left() + q.width() * (t / long) as f32;
            match self.chart {
                Chart::Angle => {
                    for l in j.limits {
                        if l > lo && l < hi {
                            let z = if l == j.limits[0] { q.bottom() } else { q.top() };
                            p.rect_filled(Rect::from_two_pos(pos2(q.left(), y(l)), pos2(q.right(), z)), 0.0, fade(RED, 0.18));
                        }
                    }
                    for v in ticks(lo.to_degrees(), hi.to_degrees(), 3) {
                        p.hline(q.x_range(), y(v.to_radians()), Stroke::new(1.0, GRID));
                    }
                }
                _ => {
                    for v in ticks(lo, hi, 4) {
                        p.hline(q.x_range(), y(v), Stroke::new(1.0, if v.abs() < 1e-9 { LINE } else { GRID }));
                    }
                    p.text(pos2(q.left(), q.top() - 1.0), Align2::LEFT_TOP, format!("{} %", num(hi * 100.0, 0)), mono(9.5), FAINT);
                    if self.chart == Chart::Load {
                        for s in [MOTOR, -MOTOR].into_iter().filter(|s| s.abs() < hi) {
                            p.add(Shape::dashed_line(&[pos2(q.left(), y(s)), pos2(q.right(), y(s))], Stroke::new(1.0, fade(RED, 0.6)), 3.0, 3.0));
                        }
                    }
                }
            }
            for z in &m.plan.spans {
                p.vline(xx(z.from), q.y_range(), Stroke::new(1.0, GRID));
            }
            let real = |s: &mimicwright_core::run::Shot| match self.chart {
                Chart::Angle => s.q[k],
                Chart::Speed => s.v[k] / j.speed,
                Chart::Load => s.tau[k] / j.torque,
            };
            let shots = &m.record.shots;
            let skip = (shots.len() / (q.width() as usize).max(1)).max(1);
            let now = index(t, shots.len());
            let pts: Vec<Pos2> = shots.iter().step_by(skip).enumerate().map(|(i, s)| pos2(xx((i * skip) as f64 * DT), y(real(s)))).collect();
            let c = JOINT[k];
            if self.chart != Chart::Load {
                let want: Vec<Pos2> = m.plan.samples.iter().step_by(skip).enumerate().map(|(i, s)| pos2(xx((i * skip) as f64 * DT), y(if self.chart == Chart::Angle { s.q[k] } else { s.v[k] / j.speed }))).collect();
                p.add(Shape::line(want, Stroke::new(1.0, fade(TEXT, 0.35))));
            }
            let split = (now / skip + 1).min(pts.len());
            p.add(Shape::line(pts.clone(), Stroke::new(1.0, fade(c, 0.35))));
            p.add(Shape::line(pts[..split].to_vec(), Stroke::new(1.7, c)));
            p.circle_filled(pts[split - 1], 2.6, Color32::WHITE);
            let v = real(&shots[now]);
            text(ui, b.min + vec2(7.0, 3.0), Align2::LEFT_TOP, format!("{} {}", k + 1, j.name), words(11.5), c);
            let s = match self.chart {
                Chart::Angle => format!("{}°", num(v.to_degrees(), 1)),
                Chart::Speed => format!("{} °/s", num(v * j.speed.to_degrees(), 0)),
                Chart::Load => format!("{} Nm  {} %", num(v * j.torque, 1), num(v.abs() * 100.0, 0)),
            };
            text(ui, pos2(b.right() - 7.0, b.top() + 3.0), Align2::RIGHT_TOP, s, mono(11.0), TEXT);
        }
    }

    fn fingers(&mut self, ui: &Ui, r: Rect) {
        let r = panel(ui, r, "Fingers", "", ROBOT);
        let [th, t] = self.clocks();
        let Some(m) = &self.motion else { return };
        let shots = &m.record.shots;
        let now = index(t, shots.len());
        let s = &shots[now];
        let h = r.height() / 3.0;
        // A small drawing of the hand and of the gripper, both to scale.
        let a = Rect::from_min_size(r.min, vec2(r.width(), h));
        let p = ui.painter().with_clip_rect(r);
        let f = ((th * FPS) as usize).min(self.lesson.gap.len() - 1);
        for (i, (name, gap, c)) in [("hand", self.lesson.gap[f], HUMAN), ("gripper", s.half * 2.0, ROBOT)].into_iter().enumerate() {
            let y = a.top() + h * (0.27 + 0.44 * i as f32);
            let k = (r.width() - 90.0) / 0.13;
            let x0 = r.left() + 58.0;
            text(ui, pos2(r.left() + 8.0, y), Align2::LEFT_CENTER, name, words(11.5), QUIET);
            let w = (gap as f32 * k).min(r.width() - 74.0);
            p.hline(x0..=x0 + w, y, Stroke::new(1.0, fade(c, 0.6)));
            for x in [x0, x0 + w] {
                p.rect_filled(Rect::from_center_size(pos2(x, y), vec2(4.0, h * 0.30)), 1.0, c);
            }
            text(ui, pos2(x0 + w / 2.0, y - 2.0), Align2::CENTER_BOTTOM, format!("{} mm", num(gap * 1000.0, 0)), mono(10.5), TEXT);
        }
        let long = m.plan.seconds();
        for (i, (name, top, c)) in [("grip force", m.record.shots.iter().map(|s| s.squeeze).fold(5.0, f64::max) * 1.1, ROBOT), ("push on the hand", m.record.shots.iter().map(|s| s.push).fold(5.0, f64::max) * 1.1, AMBER)].into_iter().enumerate() {
            let b = Rect::from_min_size(pos2(r.left(), r.top() + h * (i + 1) as f32), vec2(r.width(), h));
            p.hline(b.x_range(), b.top(), Stroke::new(1.0, LINE));
            let q = Rect::from_min_max(b.min + vec2(7.0, 20.0), b.max - vec2(7.0, 5.0));
            let get = |s: &mimicwright_core::run::Shot| if i == 0 { s.squeeze } else { s.push };
            let skip = (shots.len() / (q.width() as usize).max(1)).max(1);
            let pts: Vec<Pos2> = shots.iter().step_by(skip).enumerate().map(|(n, s)| pos2(q.left() + q.width() * ((n * skip) as f64 * DT / long) as f32, q.bottom() - q.height() * (get(s) / top) as f32)).collect();
            let split = (now / skip + 1).min(pts.len());
            p.hline(q.x_range(), q.bottom(), Stroke::new(1.0, LINE));
            p.add(Shape::line(pts.clone(), Stroke::new(1.0, fade(c, 0.4))));
            p.add(Shape::line(pts[..split].to_vec(), Stroke::new(1.8, c)));
            text(ui, b.min + vec2(7.0, 3.0), Align2::LEFT_TOP, name, words(11.5), QUIET);
            text(ui, pos2(b.right() - 7.0, b.top() + 3.0), Align2::RIGHT_TOP, format!("{} N", num(get(s), 1)), mono(11.0), TEXT);
        }
    }

    fn tabs(&mut self, ui: &Ui, r: Rect) {
        let inside = panel(ui, r, "", "", TEXT).shrink2(vec2(9.0, 6.0));
        let w = (r.width() - 8.0) / 4.0;
        for (i, (t, n)) in [(Tab::Log, "Log"), (Tab::Test, "Test"), (Tab::Limits, "Limits"), (Tab::Export, "Hand over")].into_iter().enumerate() {
            if button(ui, Rect::from_min_size(pos2(r.left() + 4.0 + w * i as f32, r.top() + 2.0), vec2(w - 2.0, 19.0)), n, self.tab == t, TEXT, "").clicked() {
                self.tab = t;
            }
        }
        match self.tab {
            Tab::Log => self.log_tab(ui, inside),
            Tab::Test => self.test_tab(ui, inside),
            Tab::Limits => self.limits_tab(ui, inside),
            Tab::Export => self.export_tab(ui, inside),
        }
    }

    fn log_tab(&self, ui: &Ui, r: Rect) {
        let mut lines: Vec<(String, Color32, String)> = Vec::new();
        let [_, t] = self.clocks();
        if self.known() >= 1.0 || self.phase == Phase::Think {
            for (c, s) in &self.log {
                lines.push(("hand".into(), *c, s.clone()));
            }
        } else {
            lines.push(("hand".into(), HUMAN, "Watching the hand…".into()));
        }
        if let Some(m) = &self.motion
            && self.known() >= 1.0
        {
            if self.blind {
                lines.push(("plan".into(), HUMAN, "Copies the hand without looking where things are".into()));
            }
            lines.push(("plan".into(), QUIET, format!("Planned in {} ms, simulated in {} s", num(m.cost[0] * 1e3, 0), num(m.cost[1], 2))));
            for n in &m.plan.notes {
                lines.push(("plan".into(), AMBER, n.clone()));
            }
            if self.phase == Phase::Do {
                for e in m.record.events.iter().filter(|e| e.t <= t) {
                    lines.push((num(e.t, 2), if e.bad { RED } else { TEXT }, e.text.clone()));
                }
            }
        }
        if let Some(e) = &self.trouble {
            lines.push(("plan".into(), RED, format!("Refused: {e}")));
        }
        // From the newest at the bottom upwards, as far as there is room.
        let p = ui.painter().with_clip_rect(r.expand(2.0));
        let galleys: Vec<_> = lines.iter().map(|(a, c, s)| (a, p.layout(s.clone(), words(12.0), *c, r.width() - 42.0))).collect();
        let high: f32 = galleys.iter().map(|g| g.1.size().y + 4.0).sum();
        let mut y = if high > r.height() { r.bottom() - high } else { r.top() };
        for (a, g) in galleys {
            p.text(pos2(r.left() + 32.0, y + 1.5), Align2::RIGHT_TOP, a, mono(10.5), FAINT);
            let s = g.size().y;
            p.galley(pos2(r.left() + 42.0, y), g, TEXT);
            y += s + 4.0;
        }
    }

    fn test_tab(&mut self, ui: &Ui, r: Rect) {
        if !self.lesson.known {
            let g = ui.painter().layout("The test has to know when a task went well, and it knows that only for the five examples. This one is your own.".into(), words(12.5), QUIET, r.width());
            ui.painter().galley(r.min, g, QUIET);
            return;
        }
        if button(ui, Rect::from_min_size(r.min, vec2(r.width() * 0.62, 26.0)), "Test 100 other benches", false, ROBOT, "The same steps on 100 benches with random places, an arm with small errors, and things with other weights and friction").clicked() {
            self.test_from = UNSEEN / 2 + (self.now * 1000.0) as u64 % 100_000 * 100;
            self.test(ui.ctx(), 100);
        }
        if button(ui, Rect::from_min_max(pos2(r.left() + r.width() * 0.62 + 4.0, r.top()), pos2(r.right(), r.top() + 26.0)), "Copy only", self.blind, HUMAN, "For comparison: repeats the motion of the hand and does not look where the things are").clicked() {
            self.blind = !self.blind;
            self.trials.clear();
            (self.phase, self.t, self.playing) = (Phase::Do, 0.0, true);
            self.solve(ui.ctx());
        }
        let s = Score::of(self.trials.iter());
        if s.all == 0 {
            let g = ui.painter().layout("Everything stands somewhere else every time, the arm has small errors, and the camera is a few millimetres off. Red dots appear on the bench where it failed. Click one here to watch it.".into(), words(12.5), QUIET, r.width());
            ui.painter().galley(r.min + vec2(0.0, 38.0), g, QUIET);
            return;
        }
        let [a, b] = s.range();
        let big = text(ui, r.min + vec2(0.0, 34.0), Align2::LEFT_TOP, s.good, bold(38.0), ROBOT);
        text(ui, pos2(big.right() + 8.0, big.bottom() - 8.0), Align2::LEFT_BOTTOM, format!("of {} worked", s.all), words(14.0), TEXT);
        text(ui, pos2(r.right(), big.bottom() - 8.0), Align2::RIGHT_BOTTOM, format!("true share {}–{} %", num(a * 100.0, 0), num(b * 100.0, 0)), mono(11.0), QUIET);
        // One square for every bench.
        let top = big.bottom() + 4.0;
        let n = 25.0;
        let c = r.width() / n;
        let mut order: Vec<&Trial> = self.trials.iter().collect();
        order.sort_by_key(|t| t.seed);
        let mut go = None;
        for t in &order {
            let i = (t.seed - self.test_from) as usize;
            let b = Rect::from_min_size(pos2(r.left() + c * (i % 25) as f32, top + 11.0 * (i / 25) as f32), vec2(c - 2.0, 9.0));
            let color = if t.good { mix(PANEL, ROBOT, 0.7) } else if t.refused { AMBER } else { RED };
            ui.painter().rect_filled(b, 1.0, color);
            let a = ui.interact(b, ui.scope_id().with(("bench", t.seed)), Sense::click());
            if a.on_hover_text(if t.good { "worked, click to watch".to_string() } else if t.refused { format!("refused before moving: {}", t.why) } else { t.why.clone() }).clicked() {
                go = Some((t.task, t.seed));
            }
        }
        let mut y = top + 50.0;
        let bad: Vec<&&Trial> = order.iter().filter(|t| !t.good).collect();
        for t in bad.iter().take(((r.bottom() - y) / 17.0).max(0.0) as usize) {
            fit(ui, pos2(r.left(), y), r.width(), &format!("{} {}", if t.refused { "refused:" } else { "failed:" }, t.why), words(12.0), if t.refused { AMBER } else { RED });
            y += 17.0;
        }
        if bad.is_empty() && s.all >= 100 {
            text(ui, pos2(r.left(), y), Align2::LEFT_TOP, "No bench failed.", words(12.5), QUIET);
        }
        if let Some(g) = go {
            self.trial = Some(g);
            (self.phase, self.t, self.playing) = (Phase::Do, 0.0, true);
            self.solve(ui.ctx());
        }
    }

    fn limits_tab(&self, ui: &Ui, r: Rect) {
        let Some(m) = &self.motion else { return };
        let w = r.width();
        for (x, s) in [(0.44, "speed"), (0.70, "motor load"), (1.0, "room left")] {
            text(ui, r.min + vec2(w * x, 0.0), Align2::RIGHT_TOP, s, words(11.5), FAINT);
        }
        let h = ((r.height() - 40.0) / 6.0).min(27.0);
        for (k, p) in m.plan.peaks.iter().enumerate() {
            let y = r.top() + 19.0 + h * k as f32;
            text(ui, pos2(r.left(), y), Align2::LEFT_TOP, &self.worker.arm.joints[k].name, words(12.0), JOINT[k]);
            for (x, v, top) in [(0.44, p.speed, 1.0), (0.70, p.torque, MOTOR)] {
                let c = if v > top + 1e-3 { RED } else if v > top * 0.93 { AMBER } else { TEXT };
                text(ui, pos2(r.left() + w * x, y), Align2::RIGHT_TOP, format!("{} %", num(v * 100.0, 0)), mono(11.5), c);
                let b = Rect::from_min_size(pos2(r.left() + w * (x - 0.19), y + 15.0), vec2(w * 0.19, 2.5));
                ui.painter().rect_filled(b, 0.0, RAISED);
                ui.painter().rect_filled(Rect::from_min_size(b.min, vec2(b.width() * v.min(1.0) as f32, b.height())), 0.0, mix(PANEL, c, 0.8));
            }
            text(ui, pos2(r.right(), y), Align2::RIGHT_TOP, format!("{}°", num(p.room.to_degrees(), 0)), mono(11.5), if p.room < 0.09 { AMBER } else { TEXT });
        }
        fit(ui, pos2(r.left(), r.bottom() - 15.0), w, &format!("Hand at most {} mm from its way", num(m.record.off * 1000.0, 1)), words(12.0), QUIET);
    }

    fn export_tab(&mut self, ui: &Ui, r: Rect) {
        let w = (r.width() - 4.0) / 2.0;
        let b = |i: usize| Rect::from_min_size(r.min + vec2((w + 4.0) * (i % 2) as f32, 28.0 * (i / 2) as f32), vec2(w, 25.0));
        if button(ui, b(0), if self.small_busy { "Planning…" } else { "Fit it to an SO-101" }, false, ROBOT, "Plans the same task again for the small open arm with five joints").clicked() && !self.small_busy {
            self.small_busy = true;
            let ctx = ui.ctx().clone();
            self.worker.small(self.skill.clone(), self.bench.clone(), move || ctx.request_repaint());
        }
        if button(ui, b(1), "Save everything", false, ROBOT, "Skill, joint angles and robot description, into Documents/Mimicwright").clicked() {
            self.saved = Some(self.save().unwrap_or_else(|e| format!("Not saved: {e}")));
        }
        let mut y = r.top() + 38.0;
        let say = |y: &mut f32, s: String, c: Color32| {
            let g = ui.painter().layout(s, words(12.0), c, r.width());
            let h = g.size().y;
            ui.painter().galley(pos2(r.left(), *y), g, c);
            *y += h + 5.0;
        };
        match &self.small {
            Some(Ok(s)) => {
                let load = s.plan.peaks.iter().map(|p| p.torque).fold(0.0, f64::max);
                say(&mut y, format!("It fits: {} s, motors at {} % at most.", num(s.plan.seconds(), 1), num(load * 100.0, 0)), ROBOT);
                say(&mut y, format!("Its foot goes {} cm forward and {} cm to the {} of the big one{}.", num(s.foot[0] * 100.0, 1), num(s.foot[1].abs() * 100.0, 1), if s.foot[1] < 0.0 { "right" } else { "left" }, if s.foot[2] > 0.0 { format!(", on a block {} cm high", num(s.foot[2] * 100.0, 0)) } else { String::new() }), TEXT);
            }
            Some(Err(e)) => say(&mut y, format!("It does not fit the small arm: {e}."), AMBER),
            None => say(&mut y, "The SO-101 is a cheap open arm. Its motion is saved as a table with the joint names of LeRobot and a small Python player.".into(), QUIET),
        }
        say(&mut y, "Never run on a real arm. Check the zero and the direction of every joint first.".into(), AMBER);
        if let Some(s) = &self.saved {
            say(&mut y, s.clone(), TEXT);
        }
    }

    fn save(&self) -> Result<String, String> {
        let home = std::env::var_os("USERPROFILE").or_else(|| std::env::var_os("HOME")).ok_or("no home folder")?;
        let folder = std::path::Path::new(&home).join("Documents").join("Mimicwright");
        self.save_to(&folder)?;
        Ok(format!("Saved in {}", folder.display()))
    }

    pub fn save_to(&self, folder: &std::path::Path) -> Result<(), String> {
        std::fs::create_dir_all(folder).map_err(|e| e.to_string())?;
        let put = |n: &str, s: String| std::fs::write(folder.join(n), s).map_err(|e| format!("{n}: {e}"));
        put("skill.json", serde_json::to_string_pretty(&self.skill).map_err(|e| e.to_string())?)?;
        put("mw6.urdf", export::urdf(&self.worker.arm))?;
        if let Some(m) = &self.motion {
            put("mw6-motion.csv", export::table(&self.worker.arm, &m.plan, 50.0))?;
        }
        if let Some(Ok(s)) = &self.small {
            put("so101-motion.csv", export::table(&s.arm, &s.plan, 50.0))?;
            put("so101-play.py", export::player("so101-motion.csv"))?;
        }
        Ok(())
    }
}

impl eframe::App for App {
    fn ui(&mut self, ui: &mut Ui, _: &mut eframe::Frame) {
        let dt = ui.input(|i| f64::from(i.stable_dt)).min(0.1);
        self.frame(ui, dt);
    }
}
