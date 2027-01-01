//! Colours, type and the small controls. Everything that belongs to the person is coral, everything
//! that belongs to the robot is mint.

use eframe::egui::{self, Align2, Color32, CornerRadius, FontData, FontDefinitions, FontFamily, FontId, Pos2, Rect, Response, Sense, Stroke, StrokeKind, Ui, Vec2, WidgetInfo, Role, pos2, vec2};
use mimicwright_core::learn::Step;
use std::sync::Arc;

pub const fn rgb(hex: u32) -> Color32 {
    Color32::from_rgb((hex >> 16) as u8, (hex >> 8) as u8, hex as u8)
}
pub const BACK: Color32 = rgb(0x0b0b0a);
pub const PANEL: Color32 = rgb(0x121210);
pub const RAISED: Color32 = rgb(0x1c1b18);
pub const LINE: Color32 = rgb(0x2b2925);
pub const GRID: Color32 = rgb(0x1f1e1b);
pub const TEXT: Color32 = rgb(0xe8e3d8);
pub const QUIET: Color32 = rgb(0x9d968a);
pub const FAINT: Color32 = rgb(0x6d675d);
pub const HUMAN: Color32 = rgb(0xff7c4c);
pub const ROBOT: Color32 = rgb(0x5fe0c4);
pub const RED: Color32 = rgb(0xff5146);
pub const AMBER: Color32 = rgb(0xf5bd4a);
/// The six joints, from foot to hand.
pub const JOINT: [Color32; 6] = [rgb(0x5fe0c4), rgb(0x64b4f2), rgb(0xa99bf5), rgb(0xe58ed0), rgb(0xf5bd4a), rgb(0x9fd665)];

pub fn mix(a: Color32, b: Color32, t: f32) -> Color32 {
    let f = |a: u8, b: u8| (f32::from(a) + (f32::from(b) - f32::from(a)) * t.clamp(0.0, 1.0)).round() as u8;
    Color32::from_rgb(f(a.r(), b.r()), f(a.g(), b.g()), f(a.b(), b.b()))
}
pub fn fade(c: Color32, a: f32) -> Color32 {
    c.gamma_multiply(a)
}

/// Steps with a full hand are strong, steps with an empty hand are quiet, closing and opening shine.
pub fn step_color(s: Step, base: Color32) -> Color32 {
    match s {
        Step::Reach | Step::Retreat => mix(PANEL, base, 0.26),
        Step::Grab | Step::Release => mix(base, Color32::WHITE, 0.30),
        Step::Lift | Step::Place => mix(PANEL, base, 0.62),
        Step::Move => mix(PANEL, base, 0.82),
    }
}

pub fn words(size: f32) -> FontId {
    FontId::new(size, FontFamily::Proportional)
}
pub fn bold(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name("bold".into()))
}
pub fn mono(size: f32) -> FontId {
    FontId::new(size, FontFamily::Monospace)
}

pub fn install(ctx: &egui::Context) {
    let mut f = FontDefinitions::empty();
    for (n, b) in [("figtree", &include_bytes!("../assets/figtree-regular.ttf")[..]), ("bold", &include_bytes!("../assets/figtree-semibold.ttf")[..]), ("mono", &include_bytes!("../assets/CascadiaMono.ttf")[..])] {
        f.font_data.insert(n.into(), Arc::new(FontData::from_static(b)));
    }
    let list = |a: &[&str]| a.iter().map(|s| s.to_string()).collect::<Vec<_>>();
    f.families.insert(FontFamily::Proportional, list(&["figtree", "mono"]));
    f.families.insert(FontFamily::Monospace, list(&["mono", "figtree"]));
    f.families.insert(FontFamily::Name("bold".into()), list(&["bold", "mono"]));
    ctx.set_fonts(f);
    ctx.set_theme(egui::Theme::Dark);
    ctx.all_styles_mut(|s| {
        s.visuals.panel_fill = BACK;
        s.visuals.window_fill = RAISED;
        s.visuals.window_stroke = Stroke::new(1.0, LINE);
        s.visuals.override_text_color = Some(TEXT);
        s.interaction.selectable_labels = false;
        s.interaction.tooltip_delay = 0.35;
        s.text_styles = [egui::TextStyle::Small, egui::TextStyle::Body, egui::TextStyle::Button, egui::TextStyle::Heading].into_iter().map(|t| (t, words(13.0))).chain([(egui::TextStyle::Monospace, mono(12.0))]).collect();
    });
}

pub fn num(x: f64, digits: usize) -> String {
    if !x.is_finite() {
        return "–".into();
    }
    let s = format!("{x:.digits$}");
    match s.strip_prefix('-') {
        Some(r) if r.chars().any(|c| ('1'..='9').contains(&c)) => format!("−{r}"),
        Some(r) => r.into(),
        None => s,
    }
}

pub fn count(n: usize) -> String {
    let s = n.to_string();
    let mut out = String::new();
    for (i, c) in s.chars().enumerate() {
        if i > 0 && (s.len() - i).is_multiple_of(3) {
            out.push(' ');
        }
        out.push(c);
    }
    out
}

pub fn text(ui: &Ui, at: Pos2, how: Align2, s: impl ToString, f: FontId, c: Color32) -> Rect {
    ui.painter().text(at, how, s, f, c)
}

/// Text that is cut off with a sign when it does not fit.
pub fn fit(ui: &Ui, at: Pos2, width: f32, s: &str, f: FontId, c: Color32) -> Rect {
    let mut job = egui::text::LayoutJob::simple_singleline(s.into(), f, c);
    job.wrap = egui::text::TextWrapping::truncate_at_width(width.max(8.0));
    let g = ui.painter().layout_job(job);
    let r = Rect::from_min_size(at, g.size());
    ui.painter().galley(at, g, c);
    r
}

/// A docked panel with its title. Gives the space inside.
pub fn panel(ui: &Ui, r: Rect, title: &str, note: &str, color: Color32) -> Rect {
    let p = ui.painter();
    p.rect_filled(r, 0.0, PANEL);
    p.rect_stroke(r, 0.0, Stroke::new(1.0, LINE), StrokeKind::Inside);
    let head = Rect::from_min_size(r.min, vec2(r.width(), 23.0));
    p.hline(r.x_range(), head.bottom(), Stroke::new(1.0, LINE));
    let t = p.text(pos2(r.left() + 9.0, head.center().y), Align2::LEFT_CENTER, title, bold(12.5), color);
    if !note.is_empty() {
        fit(ui, pos2(t.right() + 9.0, head.center().y - 7.0), r.right() - t.right() - 14.0, note, words(11.5), FAINT);
    }
    Rect::from_min_max(pos2(r.left() + 1.0, head.bottom() + 1.0), r.max - Vec2::splat(1.0))
}

fn named(r: &Response, kind: Role, on: bool, s: &str) {
    r.widget_info(|| WidgetInfo::selected(kind, true, on, s));
}

/// A flat button. `on` marks the chosen one of several.
pub fn button(ui: &Ui, r: Rect, s: &str, on: bool, color: Color32, tip: &str) -> Response {
    let a = ui.interact(r, ui.scope_id().with(("button", s, r.left() as i32, r.top() as i32)), Sense::click());
    named(&a, Role::Button, on, s);
    let p = ui.painter();
    let round = CornerRadius::same(2);
    let (fill, ink) = if on { (mix(PANEL, color, 0.24), color) } else { (if a.hovered() { RAISED } else { PANEL }, if a.hovered() { TEXT } else { QUIET }) };
    p.rect_filled(r, round, fill);
    p.rect_stroke(r, round, Stroke::new(1.0, if on { mix(PANEL, color, 0.6) } else { LINE }), StrokeKind::Inside);
    if a.has_focus() {
        p.rect_stroke(r.expand(1.5), round, Stroke::new(1.0, TEXT), StrokeKind::Outside);
    }
    p.text(r.center(), Align2::CENTER_CENTER, s, words(12.5), ink);
    if tip.is_empty() { a } else { a.on_hover_text(tip) }
}

/// The one button that a beginner should press.
pub fn main_button(ui: &Ui, r: Rect, s: &str, busy: bool, tip: &str) -> Response {
    named_button(ui, "main button", r, s, busy, tip)
}

/// The same look for the next step of something else. Every such button needs its own name.
pub fn named_button(ui: &Ui, name: &str, r: Rect, s: &str, busy: bool, tip: &str) -> Response {
    let a = ui.interact(r, ui.scope_id().with(name), Sense::click());
    named(&a, Role::Button, false, s);
    let p = ui.painter();
    let c = if busy { mix(PANEL, HUMAN, 0.35) } else if a.hovered() { mix(HUMAN, Color32::WHITE, 0.14) } else { HUMAN };
    p.rect_filled(r, CornerRadius::same(3), c);
    if a.has_focus() {
        p.rect_stroke(r.expand(2.0), CornerRadius::same(4), Stroke::new(1.5, TEXT), StrokeKind::Outside);
    }
    p.text(r.center(), Align2::CENTER_CENTER, s, bold(14.0), if busy { TEXT } else { rgb(0x1a0a04) });
    if tip.is_empty() { a } else { a.on_hover_text(tip) }
}

pub struct Scale<'a> {
    pub label: &'a str,
    pub range: [f64; 2],
    pub unit: &'a str,
    /// The number is shown multiplied by this.
    pub times: f64,
    pub digits: usize,
    pub color: Color32,
    pub tip: &'a str,
    /// A small mark, for example at the value that was shown.
    pub mark: Option<f64>,
}

/// Name on the left, number on the right, the scale below. True if it was changed.
pub fn slider(ui: &Ui, r: Rect, v: &mut f64, s: &Scale) -> bool {
    let a = ui.interact(r, ui.scope_id().with(("slider", s.label, r.left() as i32)), Sense::click_and_drag());
    let [lo, hi] = s.range;
    let mut changed = false;
    let bar = Rect::from_min_max(pos2(r.left(), r.bottom() - 7.0), pos2(r.right(), r.bottom() - 3.0));
    if let Some(p) = a.interact_pointer_pos().filter(|_| a.dragged() || a.clicked()) {
        let t = f64::from(((p.x - bar.left()) / bar.width()).clamp(0.0, 1.0));
        *v = lo + (hi - lo) * t;
        changed = true;
    }
    if a.has_focus() {
        let d = ui.input(|i| f64::from(i.key_pressed(egui::Key::ArrowRight) as i8 - i.key_pressed(egui::Key::ArrowLeft) as i8));
        if d != 0.0 {
            *v = (*v + d * (hi - lo) / 50.0).clamp(lo, hi);
            changed = true;
        }
    }
    a.widget_info(|| WidgetInfo::slider(true, *v, s.label));
    let p = ui.painter();
    let x = |v: f64| bar.left() + bar.width() * ((v - lo) / (hi - lo).max(1e-12)).clamp(0.0, 1.0) as f32;
    p.rect_filled(bar, 1.0, RAISED);
    let zero = if lo < 0.0 && hi > 0.0 { x(0.0) } else { bar.left() };
    let now = x(*v);
    p.rect_filled(Rect::from_x_y_ranges(zero.min(now)..=zero.max(now), bar.y_range()), 1.0, mix(PANEL, s.color, 0.75));
    if let Some(m) = s.mark {
        p.vline(x(m), bar.top() - 2.0..=bar.bottom() + 2.0, Stroke::new(1.0, HUMAN));
    }
    let hot = a.hovered() || a.dragged() || a.has_focus();
    p.rect_filled(Rect::from_center_size(pos2(now, bar.center().y), vec2(3.0, if hot { 13.0 } else { 10.0 })), 1.0, if hot { Color32::WHITE } else { s.color });
    let y = r.top() + 1.0;
    let n = p.text(pos2(r.right(), y), Align2::RIGHT_TOP, format!("{}{}", num(*v * s.times, s.digits), s.unit), mono(11.5), TEXT);
    fit(ui, pos2(r.left(), y), n.left() - r.left() - 4.0, s.label, words(12.0), QUIET);
    if !s.tip.is_empty() {
        a.on_hover_text(s.tip);
    }
    changed
}

/// Round numbers between two borders, about `n` of them.
pub fn ticks(a: f64, b: f64, n: usize) -> Vec<f64> {
    let s = (b - a) / n as f64;
    if !(s.is_finite() && s > 0.0) {
        return vec![a];
    }
    let p = 10f64.powf(s.log10().floor());
    let m = [1.0, 2.0, 5.0, 10.0].into_iter().find(|k| k * p >= s * 0.999_999).unwrap_or(10.0) * p;
    let first = (a / m - 1e-9).ceil() as i64;
    (first..).map(|i| i as f64 * m).take_while(|v| *v <= b + 1e-9 * m).collect()
}
