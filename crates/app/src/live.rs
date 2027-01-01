//! Showing a task with the own hand. The camera stays off until a button is pressed, and the pictures
//! stay in the memory of this program.

use crate::brain::{Film, Lesson};
use crate::look::*;
use eframe::egui::{self, Align2, Color32, Pos2, Rect, Sense, Stroke, Ui, pos2, vec2};
use mimicwright_core::eye::{Lens, Picture, WIDE};
use mimicwright_core::hand::BONES;
use mimicwright_core::learn::learn;
use mimicwright_core::math::{V2, V3};
use mimicwright_core::things::{Item, Kind};
use mimicwright_sight::hands::{Hands, Seen};
use mimicwright_sight::session::{Setup, Shot, lead, things, understand};
use mimicwright_sight::webcam::{Webcam, list};
use std::sync::mpsc::{Receiver, channel};
use std::sync::{Arc, Mutex};
use std::time::Instant;

/// A sheet of A4 with its long side towards the arm, clockwise from the right corner next to the arm.
/// That says where everything is, and where the arm would stand.
pub const SHEET: [V2; 4] = [V2::new(0.30, -0.1485), V2::new(0.30, 0.1485), V2::new(0.51, 0.1485), V2::new(0.51, -0.1485)];
/// Nobody needs longer, and the pictures have to fit into the memory.
const LONGEST: f64 = 40.0;
const HAND: &str = "This looks as if a hand were in the picture. Take it away, or press again if there is none.";

/// Where pictures come from. In tests they are rendered.
pub trait Feed {
    fn next(&mut self) -> Result<Picture, String>;
}

impl Feed for Webcam {
    fn next(&mut self) -> Result<Picture, String> {
        Webcam::picture(self)
    }
}

pub type Open = Box<dyn FnOnce() -> Result<Box<dyn Feed>, String> + Send>;

#[derive(Default)]
struct Shared {
    stop: bool,
    /// Number of the newest picture, for the two that look at it.
    count: u64,
    picture: Option<Arc<Picture>>,
    hand: Option<Seen>,
    /// Number of the picture in which that hand was.
    hand_at: u64,
    ready: bool,
    since: Option<Instant>,
    shots: Vec<Shot>,
    trouble: Option<String>,
}

/// A camera that is switched on. It goes off when this is dropped.
struct On(Arc<Mutex<Shared>>);

impl Drop for On {
    fn drop(&mut self) {
        self.0.lock().unwrap().stop = true;
    }
}

impl On {
    fn new(open: Open, wake: impl Fn() + Send + 'static) -> Self {
        let all = Arc::new(Mutex::new(Shared::default()));
        let s = all.clone();
        std::thread::spawn(move || {
            let mut feed = match open() {
                Ok(f) => f,
                Err(e) => {
                    s.lock().unwrap().trouble = Some(e);
                    return wake();
                }
            };
            loop {
                let p = feed.next();
                let mut s = s.lock().unwrap();
                if s.stop {
                    return;
                }
                match p {
                    Ok(p) => {
                        s.count += 1;
                        s.picture = Some(Arc::new(p));
                    }
                    Err(e) => {
                        s.trouble = Some(e);
                        return wake();
                    }
                }
                drop(s);
                wake();
            }
        });
        let s = all.clone();
        std::thread::spawn(move || {
            let mut hands = match Hands::new() {
                Ok(h) => h,
                Err(e) => return s.lock().unwrap().trouble = Some(e),
            };
            let mut last = 0;
            let mut kept = -1.0;
            loop {
                let (n, p, since) = {
                    let mut s = s.lock().unwrap();
                    s.ready = true;
                    if s.stop || s.trouble.is_some() {
                        return;
                    }
                    (s.count, s.picture.clone().filter(|_| s.count != last), s.since)
                };
                let Some(p) = p else {
                    std::thread::sleep(std::time::Duration::from_millis(3));
                    continue;
                };
                last = n;
                let taken = Instant::now();
                let seen = hands.find(&p).unwrap_or(None);
                if seen.is_none() && since.is_none() {
                    // Searching is work. Nobody is showing anything yet, so three times a second will do.
                    std::thread::sleep(std::time::Duration::from_millis(300));
                }
                // Things need fewer pictures than the hand.
                let t = since.map(|a| taken.duration_since(a).as_secs_f64());
                if t.is_none() {
                    kept = -1.0;
                }
                let small = t.filter(|t| t - kept > 0.095).map(|t| {
                    kept = t;
                    p.smaller(WIDE)
                });
                let mut s = s.lock().unwrap();
                (s.hand, s.hand_at) = (seen.clone(), n);
                if let (Some(t), true) = (t, s.since == since) {
                    s.shots.push(Shot { t, hand: seen, picture: small });
                }
            }
        });
        Self(all)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Stage {
    Sheet,
    Empty,
    Things,
    Show,
    Think,
}

type Answer = Result<Box<Lesson>, String>;

pub struct Live {
    names: Vec<String>,
    chosen: usize,
    on: Option<On>,
    pub stage: Stage,
    pub corners: Vec<[f64; 2]>,
    lens: Option<Lens>,
    empty: Option<Arc<Picture>>,
    kinds: Vec<Kind>,
    found: Vec<Option<Item>>,
    before: Option<Arc<Picture>>,
    answer: Option<Receiver<Answer>>,
    pub trouble: Option<String>,
    screen: Option<(u64, egui::TextureHandle)>,
    /// For tests: rendered pictures in place of a camera.
    pub feed: Option<Open>,
}

impl Default for Live {
    fn default() -> Self {
        Self::new()
    }
}

/// What a press of a button leads to outside of this panel.
pub enum Said {
    Nothing,
    Leave,
    Learned(Box<Lesson>),
}

impl Live {
    /// Asks Windows for the names of the cameras. That does not switch any of them on.
    pub fn new() -> Self {
        Self { names: list(), chosen: 0, on: None, stage: Stage::Sheet, corners: Vec::new(), lens: None, empty: None, kinds: vec![Kind::Cup, Kind::Plate], found: Vec::new(), before: None, answer: None, trouble: None, screen: None, feed: None }
    }

    pub fn camera_on(&self) -> bool {
        self.on.is_some()
    }

    pub fn switch_on(&mut self, ctx: &egui::Context) {
        let n = self.chosen;
        let open = self.feed.take().unwrap_or_else(|| Box::new(move || Webcam::open(n).map(|w| Box::new(w) as Box<dyn Feed>)));
        let ctx = ctx.clone();
        self.trouble = None;
        self.on = Some(On::new(open, move || ctx.request_repaint()));
    }

    pub fn click(&mut self, at: [f64; 2], size: [usize; 2]) {
        if self.corners.len() == 4 {
            return;
        }
        self.corners.push(at);
        self.trouble = None;
        if let Ok(c) = <[[f64; 2]; 4]>::try_from(self.corners.clone()) {
            match Lens::from_corners(&SHEET, &c.map(|p| V2::new(p[0], p[1])), size[0], size[1]) {
                Ok(l) => self.lens = Some(l),
                Err(e) => {
                    self.trouble = Some(format!("These corners do not work: {e}"));
                    self.corners.clear();
                }
            }
        }
    }

    fn setup(&self, before: &Arc<Picture>) -> Option<Setup> {
        Some(Setup { lens: self.lens.clone()?, empty: (**self.empty.as_ref()?).clone(), before: (**before).clone(), kinds: self.kinds.clone() })
    }

    /// The button that leads on.
    pub fn next(&mut self, ctx: &egui::Context) {
        let Some(on) = &self.on else { return };
        let (picture, hand) = {
            let s = on.0.lock().unwrap();
            (s.picture.clone(), s.hand.is_some())
        };
        let Some(picture) = picture else { return };
        // The model takes some cups for a hand. Whoever presses again knows better.
        let warned = self.trouble.take().is_some_and(|t| t == HAND);
        match self.stage {
            Stage::Sheet if self.lens.is_some() => self.stage = Stage::Empty,
            Stage::Sheet => {}
            Stage::Empty | Stage::Things if hand && !warned => self.trouble = Some(HAND.into()),
            Stage::Empty => (self.empty, self.stage) = (Some(picture), Stage::Things),
            Stage::Things => {
                let Some(s) = self.setup(&picture) else { return };
                self.found = things(&s);
                let missing: Vec<&str> = self.found.iter().zip(&self.kinds).filter(|f| f.0.is_none()).map(|f| f.1.name()).collect();
                if missing.is_empty() {
                    (self.before, self.stage) = (Some(picture), Stage::Show);
                } else {
                    self.trouble = Some(format!("Not found: {}. Does it have the size that is written there, and some room around it?", missing.join(", ")));
                }
            }
            Stage::Show => {
                let mut s = on.0.lock().unwrap();
                if s.since.is_none() {
                    s.shots.clear();
                    s.since = Some(Instant::now());
                    return;
                }
                s.since = None;
                let mut shots = std::mem::take(&mut s.shots);
                drop(s);
                let Some(setup) = self.before.as_ref().and_then(|b| self.setup(b)) else { return };
                let (out, answer) = channel();
                let ctx = ctx.clone();
                std::thread::spawn(move || {
                    let done = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| lesson(&setup, &mut shots))).unwrap_or_else(|_| Err("the calculation broke off".into()));
                    let _ = out.send(done);
                    ctx.request_repaint();
                });
                (self.answer, self.stage) = (Some(answer), Stage::Think);
            }
            Stage::Think => {}
        }
    }

    pub fn recording(&self) -> Option<f64> {
        let s = self.on.as_ref()?.0.lock().unwrap();
        s.since.map(|a| a.elapsed().as_secs_f64())
    }

    pub fn draw(&mut self, ui: &Ui, r: Rect) -> Said {
        if let Some(a) = self.answer.as_ref().and_then(|a| a.try_recv().ok()) {
            self.answer = None;
            match a {
                Ok(l) => {
                    // Everything is understood, so the camera goes off.
                    (self.on, self.stage) = (None, Stage::Show);
                    return Said::Learned(l);
                }
                Err(e) => {
                    self.stage = Stage::Things;
                    self.trouble = Some(format!("Not understood: {e}. Put the things back and show it again."));
                }
            }
        }
        if let Some(on) = &self.on {
            let e = on.0.lock().unwrap().trouble.clone();
            if let Some(e) = e {
                self.on = None;
                self.trouble = Some(format!("The camera: {e}"));
            }
        }
        if self.recording().is_some_and(|t| t > LONGEST) {
            self.next(ui.ctx());
        }
        let foot = Rect::from_min_max(pos2(r.left() + 10.0, r.bottom() - 104.0), r.max - vec2(10.0, 8.0));
        let room = Rect::from_min_max(r.min, pos2(r.right(), foot.top() - 4.0));
        let high = foot.bottom() - 30.0;
        let side = Rect::from_min_max(pos2(foot.right() - 92.0, high), foot.max);
        let go = Rect::from_min_max(pos2(foot.left(), high), pos2(side.left() - 6.0, foot.bottom()));
        let say = |s: &str, c: Color32| {
            let g = ui.painter().layout(s.into(), words(12.5), c, foot.width());
            ui.painter().galley(foot.min, g, c);
        };
        if button(ui, side, "Examples", false, HUMAN, "Switches the camera off and goes back to the examples").clicked() {
            return Said::Leave;
        }
        let Some(on) = &self.on else {
            self.welcome(ui, room);
            match &self.trouble {
                Some(t) => say(t, RED),
                None => say("The camera is off. It goes on only when you press the button. The pictures stay in the memory of this program: nothing is saved and nothing is sent.", QUIET),
            }
            if (!self.names.is_empty() || self.feed.is_some()) && main(ui, go, "Turn the camera on") {
                self.switch_on(ui.ctx());
            }
            return Said::Nothing;
        };
        let (count, picture, hand, ready) = {
            let s = on.0.lock().unwrap();
            (s.count, s.picture.clone(), s.hand.clone().filter(|_| s.count < s.hand_at + 8), s.ready)
        };
        let Some(picture) = picture else {
            text(ui, room.center(), Align2::CENTER_CENTER, "Waiting for the camera…", words(14.0), QUIET);
            return Said::Nothing;
        };
        // The picture as large as it fits.
        let size = vec2(picture.w as f32, picture.h as f32);
        let k = (room.width() / size.x).min(room.height() / size.y);
        let shown = Rect::from_center_size(room.center(), size * k);
        if self.screen.as_ref().is_none_or(|s| s.0 != count) {
            let image = egui::ColorImage::from_rgb([picture.w, picture.h], &picture.rgb);
            match &mut self.screen {
                Some((n, t)) => {
                    t.set(image, egui::TextureOptions::LINEAR);
                    *n = count;
                }
                None => self.screen = Some((count, ui.ctx().load_texture("webcam", image, egui::TextureOptions::LINEAR))),
            }
        }
        let p = ui.painter().with_clip_rect(shown);
        if let Some((_, t)) = &self.screen {
            p.image(t.id(), shown, Rect::from_min_max(Pos2::ZERO, pos2(1.0, 1.0)), Color32::WHITE);
        }
        let to = |q: [f64; 2]| shown.min + vec2(q[0] as f32, q[1] as f32) * k;
        if let Some(l) = &self.lens {
            grid(&p, &|v| l.project(v).map(|q| to([q.x, q.y])), self.stage == Stage::Sheet);
            if self.stage == Stage::Show {
                for i in self.found.iter().flatten() {
                    mark(&p, i, &|v| l.project(v).map(|q| to([q.x, q.y])));
                }
            }
        }
        if let Some(h) = &hand {
            bones(&p, &h.points.map(|q| Some(to(q))));
        }
        if self.stage == Stage::Sheet {
            for (n, c) in self.corners.iter().enumerate() {
                p.circle(to(*c), 5.0, HUMAN, Stroke::new(1.5, Color32::WHITE));
                p.text(to(*c) + vec2(9.0, -9.0), Align2::CENTER_CENTER, n + 1, bold(13.0), Color32::WHITE);
            }
            let a = ui.interact(shown, ui.scope_id().with("sheet"), Sense::click());
            if self.corners.len() < 4 && a.hovered() {
                ui.ctx().set_cursor_icon(egui::CursorIcon::Crosshair);
            }
            if a.clicked()
                && let Some(q) = a.interact_pointer_pos()
            {
                let q = (q - shown.min) / k;
                self.click([f64::from(q.x), f64::from(q.y)], [picture.w, picture.h]);
            }
        }
        // The four stages over the picture.
        let mut x = shown.left() + 8.0;
        for (n, (s, name)) in [(Stage::Sheet, "Sheet"), (Stage::Empty, "Empty bench"), (Stage::Things, "Things"), (Stage::Show, "Show")].into_iter().enumerate() {
            let on = self.stage == s;
            let c = if on { HUMAN } else if self.stage > s { TEXT } else { FAINT };
            let g = ui.painter().layout_no_wrap(format!("{} {name}", n + 1), if on { bold(12.0) } else { words(12.0) }, c);
            let b = Rect::from_min_size(pos2(x, shown.top() + 7.0), g.size() + vec2(12.0, 6.0));
            p.rect_filled(b, 2.0, fade(BACK, 0.78));
            p.galley(b.min + vec2(6.0, 3.0), g, c);
            x = b.right() + 4.0;
        }
        let recording = self.recording();
        if let Some(t) = recording {
            let c = pos2(shown.right() - 76.0, shown.top() + 18.0);
            p.rect_filled(Rect::from_min_max(c - vec2(14.0, 11.0), pos2(shown.right() - 7.0, c.y + 11.0)), 2.0, fade(BACK, 0.78));
            p.circle_filled(c, 4.5, RED);
            p.text(c + vec2(11.0, 0.0), Align2::LEFT_CENTER, format!("{} s", num(t, 1)), mono(12.5), TEXT);
        }
        let half = Rect::from_min_max(pos2(go.right() - 96.0, go.top()), go.max);
        let wide = Rect::from_min_max(go.min, pos2(half.left() - 6.0, go.bottom()));
        match self.stage {
            Stage::Sheet => {
                match (&self.trouble, self.corners.len()) {
                    (Some(t), _) => say(t, RED),
                    (None, 4) => say("The lines should lie flat on the bench. If they do not, click the corners again. Then take the sheet away. From now on the camera must not move.", TEXT),
                    (None, n) => say(&format!("Lay a sheet of A4 on the bench. One long side is where the arm would stand. Click the corners clockwise, beginning with the first corner of that side. Next: corner {}.", n + 1), TEXT),
                }
                if button(ui, half, "Again", false, HUMAN, "Forgets the four corners").clicked() {
                    (self.corners, self.lens) = (Vec::new(), None);
                }
                if self.lens.is_some() && main(ui, wide, "It fits, the sheet is gone") {
                    self.next(ui.ctx());
                }
            }
            Stage::Empty => {
                match &self.trouble {
                    Some(t) => say(t, RED),
                    None => say("Clear the bench and keep your hands out of the picture. This picture shows the program what belongs to the bench.", TEXT),
                }
                if button(ui, half, "Back", false, HUMAN, "Back to the sheet").clicked() {
                    self.stage = Stage::Sheet;
                }
                if main(ui, wide, "The bench is empty") {
                    self.next(ui.ctx());
                }
            }
            Stage::Things => {
                let line = foot.top() + 17.0;
                if let Some(t) = &self.trouble {
                    say(t, RED);
                } else {
                    say("What is on the bench? Put it there and take the hand away.", TEXT);
                }
                let w = (foot.width() + 4.0) / Kind::ALL.len() as f32;
                for (n, kind) in Kind::ALL.into_iter().enumerate() {
                    let many = self.kinds.iter().filter(|k| **k == kind).count();
                    let b = Rect::from_min_size(pos2(foot.left() + w * n as f32, line + 17.0), vec2(w - 4.0, 23.0));
                    let name = if many > 1 { format!("{many} {}s", kind.name()) } else { kind.name().into() };
                    if button(ui, b, &name, many > 0, HUMAN, &measures(kind)).clicked() {
                        // Two equal cubes can stand on each other, everything else is there once.
                        if many == usize::from(kind == Kind::Cube) + 1 { self.kinds.retain(|k| *k != kind) } else { self.kinds.push(kind) }
                        self.trouble = None;
                    }
                }
                if button(ui, half, "Back", false, HUMAN, "Takes the picture of the empty bench again").clicked() {
                    self.stage = Stage::Empty;
                }
                if !self.kinds.is_empty() && main(ui, wide, "Find them") {
                    self.next(ui.ctx());
                }
            }
            Stage::Show => {
                if recording.is_some() {
                    say("Take one thing between thumb and fingers and put it where it belongs. Then pull the hand out of the picture and press the button.", TEXT);
                } else {
                    say("Found. Press the button, then show it once with one bare hand. A glove confuses the hand model.", TEXT);
                }
                if recording.is_none() && button(ui, half, "Back", false, HUMAN, "Other things").clicked() {
                    self.stage = Stage::Things;
                }
                let name = if recording.is_some() { "Done" } else if ready { "Start" } else { "The hand model loads…" };
                if main(ui, if recording.is_some() { go } else { wide }, name) && ready {
                    self.next(ui.ctx());
                }
            }
            Stage::Think => {
                say("Looking through the pictures…", TEXT);
            }
        }
        Said::Nothing
    }

    /// What is seen before the camera is on.
    fn welcome(&mut self, ui: &Ui, r: Rect) {
        let x = r.left() + 24.0;
        let mut y = r.top() + 20.0;
        text(ui, pos2(x, y), Align2::LEFT_TOP, "Show it with your own hand", bold(20.0), TEXT);
        y += 36.0;
        for (n, s) in [
            "Put the camera on the far side of the bench, facing you and looking down.",
            "Lay a sheet of A4 there and click its corners. That gives the scale.",
            "Take a picture of the empty bench, then put the things on it.",
            "Show the task once. The simulated arm does the rest.",
        ]
        .into_iter()
        .enumerate()
        {
            ui.painter().circle_filled(pos2(x + 9.0, y + 8.0), 9.0, mix(PANEL, HUMAN, 0.25));
            text(ui, pos2(x + 9.0, y + 8.0), Align2::CENTER_CENTER, n + 1, bold(11.5), HUMAN);
            let g = ui.painter().layout(s.into(), words(13.5), TEXT, r.width() - 70.0);
            let h = g.size().y;
            ui.painter().galley(pos2(x + 28.0, y), g, TEXT);
            y += h + 9.0;
        }
        let g = ui.painter().layout("Experimental. From rendered pictures it understood 14 of 20 new benches. No real hand in front of a real camera was tried.".into(), words(12.5), AMBER, r.width() - 48.0);
        let h = g.size().y;
        ui.painter().galley(pos2(x, y + 2.0), g, AMBER);
        y += h + 14.0;
        if self.names.is_empty() {
            text(ui, pos2(x, y), Align2::LEFT_TOP, "Windows knows no camera at this computer.", words(13.0), QUIET);
        }
        for (n, s) in self.names.clone().iter().enumerate() {
            let b = Rect::from_min_size(pos2(x, y + 28.0 * n as f32), vec2((r.width() - 48.0).min(300.0), 24.0));
            if b.bottom() < r.bottom() && button(ui, b, s, self.chosen == n, HUMAN, "Chooses this camera. It stays off for now.").clicked() {
                self.chosen = n;
            }
        }
    }
}

fn main(ui: &Ui, r: Rect, s: &str) -> bool {
    named_button(ui, "live", r, s, false, "").clicked()
}

fn measures(k: Kind) -> String {
    format!("The program knows a {} that is {} cm wide and {} cm high. Yours should be about that size.", k.name(), num(k.radius() * 200.0, 0), num(k.height() * 100.0, 0))
}

fn lesson(setup: &Setup, shots: &mut [Shot]) -> Answer {
    let (track, size) = understand(setup, shots)?;
    let skill = learn(&track, "Your task")?;
    let cut = lead(shots);
    let pictures: Vec<(f64, Arc<Picture>)> = shots.iter().filter(|s| s.t >= cut - 0.1).filter_map(|s| Some((s.t - cut, Arc::new(s.picture.clone()?)))).collect();
    let wide = pictures.first().map_or(1.0, |p| p.1.w as f64);
    let film = Film { lens: setup.lens.scaled(wide / setup.empty.w as f64), pictures };
    Ok(Box::new(Lesson::own(track, skill, film, size)?))
}

/// Lines on the bench every ten centimetres, to see whether the corners were right.
fn grid(p: &egui::Painter, to: &dyn Fn(V3) -> Option<Pos2>, strong: bool) {
    let c = fade(ROBOT, if strong { 0.75 } else { 0.22 });
    for k in 0..=4 {
        let x = 0.20 + 0.1 * f64::from(k);
        if let (Some(a), Some(b)) = (to(V3::new(x, -0.3, 0.0)), to(V3::new(x, 0.3, 0.0))) {
            p.line_segment([a, b], Stroke::new(1.0, c));
        }
    }
    for k in 0..=6 {
        let y = -0.3 + 0.1 * f64::from(k);
        if let (Some(a), Some(b)) = (to(V3::new(0.2, y, 0.0)), to(V3::new(0.6, y, 0.0))) {
            p.line_segment([a, b], Stroke::new(1.0, c));
        }
    }
}

/// Corners around a thing, and where it stands.
pub fn mark(p: &egui::Painter, i: &Item, to: &dyn Fn(V3) -> Option<Pos2>) {
    let (h, w) = (i.kind.height(), i.kind.radius());
    let mut b = Rect::NOTHING;
    for k in 0..12 {
        let a = f64::from(k) * std::f64::consts::TAU / 12.0;
        for z in [0.0, h] {
            if let Some(q) = to(i.at() + V3::new(a.cos() * w, a.sin() * w, z)) {
                b.extend_with(q);
            }
        }
    }
    let b = b.expand(5.0);
    corners(p, b, 9.0, Stroke::new(1.4, TEXT));
    let s = format!("{}  {} {} cm", i.kind.name(), num(i.x * 100.0, 1), num(i.y * 100.0, 1));
    let g = p.layout_no_wrap(s, mono(11.0), TEXT);
    let at = pos2(b.left(), b.bottom() + 3.0);
    p.rect_filled(Rect::from_min_size(at, g.size()).expand2(vec2(4.0, 1.0)), 1.0, fade(BACK, 0.72));
    p.galley(at, g, TEXT);
}

pub fn corners(p: &egui::Painter, b: Rect, l: f32, s: Stroke) {
    for (c, x, y) in [(b.left_top(), 1.0, 1.0), (b.right_top(), -1.0, 1.0), (b.left_bottom(), 1.0, -1.0), (b.right_bottom(), -1.0, -1.0)] {
        p.line_segment([c, c + vec2(l * x, 0.0)], s);
        p.line_segment([c, c + vec2(0.0, l * y)], s);
    }
}

pub fn bones(p: &egui::Painter, q: &[Option<Pos2>; 21]) {
    for (a, b) in BONES {
        if let (Some(a), Some(b)) = (q[a], q[b]) {
            p.line_segment([a, b], Stroke::new(1.6, mix(HUMAN, Color32::WHITE, 0.15)));
        }
    }
    for (k, c) in q.iter().enumerate() {
        if let Some(c) = c {
            let tip = [4, 8, 12].contains(&k);
            p.circle(*c, if tip { 4.0 } else { 2.4 }, if tip { Color32::WHITE } else { HUMAN }, Stroke::new(1.0, BACK));
        }
    }
}
