//! Draws the shop with the graphics card.
//!
//! A picture is the average of several samples. Every sample moves the camera by less than a pixel, the
//! lamp by a few centimetres, and takes light from another direction of the sky, each with its own
//! shadows. Four samples are enough to work with, 64 make a picture for a poster.

use eframe::glow::{self, HasContext as _};
use mimicwright_core::math::{Pose, V3};
use mimicwright_shop::mesh::Mesh;
use std::collections::HashMap;
use std::sync::Arc;

/// Numbers of one instance: three rows of its place, what it is, how it is cut.
pub const NUMBERS: usize = 20;
const MATS: usize = 38;

/// Colour, metal, roughness, clear coat, light of its own, pattern.
type Paint = ([f32; 3], f32, f32, f32, f32, f32);
#[rustfmt::skip]
const PAINT: [Paint; MATS] = [
    ([0.800, 0.780, 0.730], 0.0, 0.38, 0.35, 0.0, 1.0),  // Shell
    ([0.900, 0.215, 0.030], 0.0, 0.30, 0.60, 0.0, 0.0),  // Accent
    ([0.030, 0.031, 0.034], 0.0, 0.42, 0.10, 0.0, 1.0),  // Dark
    ([0.520, 0.530, 0.550], 1.0, 0.34, 0.0, 0.0, 2.0),   // Steel
    ([0.780, 0.790, 0.810], 1.0, 0.12, 0.0, 0.0, 0.0),   // Chrome
    ([0.830, 0.560, 0.210], 1.0, 0.27, 0.0, 0.0, 2.0),   // Brass
    ([0.900, 0.390, 0.180], 1.0, 0.24, 0.0, 0.0, 0.0),   // Copper
    ([0.270, 0.280, 0.310], 1.0, 0.40, 0.0, 0.0, 13.0),  // Lamination
    ([0.620, 0.630, 0.660], 1.0, 0.20, 0.0, 0.0, 0.0),   // MagnetN
    ([0.250, 0.270, 0.330], 1.0, 0.22, 0.0, 0.0, 0.0),   // MagnetS
    ([0.022, 0.022, 0.023], 0.0, 0.75, 0.0, 0.0, 0.0),   // Rubber
    ([0.004, 0.052, 0.046], 0.0, 0.32, 0.5, 0.0, 7.0),   // Board
    ([0.013, 0.013, 0.015], 0.0, 0.36, 0.0, 0.0, 0.0),   // Chip
    ([0.950, 0.680, 0.270], 1.0, 0.22, 0.0, 0.0, 0.0),   // Gold
    ([0.760, 0.750, 0.720], 0.0, 0.45, 0.2, 0.0, 0.0),   // White
    ([0.560, 0.022, 0.018], 0.0, 0.36, 0.4, 0.0, 0.0),   // Red
    ([0.018, 0.105, 0.340], 0.0, 0.38, 0.3, 0.0, 0.0),   // Blue
    ([0.820, 0.460, 0.020], 0.0, 0.38, 0.3, 0.0, 0.0),   // Yellow
    ([0.420, 0.235, 0.110], 0.0, 0.50, 0.12, 0.0, 3.0),  // Wood
    ([0.360, 0.190, 0.085], 0.0, 0.50, 0.12, 0.0, 4.0),  // Plank
    ([0.018, 0.062, 0.062], 0.0, 0.68, 0.0, 0.0, 5.0),   // Mat
    ([0.830, 0.810, 0.760], 0.0, 0.22, 0.9, 0.0, 0.0),   // Ceramic
    ([0.660, 0.670, 0.680], 1.0, 0.36, 0.0, 0.0, 0.0),   // Tin
    ([0.050, 0.240, 0.420], 0.0, 0.42, 0.18, 0.0, 9.0),  // Glove
    ([0.005, 0.007, 0.008], 0.0, 0.18, 0.5, 0.0, 8.0),   // Screen
    ([1.000, 0.900, 0.700], 0.0, 0.50, 0.0, 6.0, 0.0),   // Lamp
    ([0.085, 0.080, 0.076], 0.0, 0.62, 0.0, 0.0, 6.0),   // Peg
    ([0.720, 0.730, 0.750], 1.0, 0.36, 0.0, 0.0, 2.0),   // Aluminium
    ([0.030, 0.270, 0.085], 0.0, 0.38, 0.3, 0.0, 0.0),   // Green
    ([0.040, 0.720, 0.950], 0.0, 0.40, 0.0, 2.6, 0.0),   // Glow
    ([0.740, 0.700, 0.600], 0.0, 0.85, 0.0, 0.0, 10.0),  // Paper
    ([0.050, 0.042, 0.038], 0.0, 0.90, 0.0, 0.0, 11.0),  // Sleeve
    ([0.880, 0.250, 0.040], 0.0, 0.34, 0.5, 0.0, 0.0),   // CubeA
    ([0.030, 0.330, 0.400], 0.0, 0.34, 0.5, 0.0, 0.0),   // CubeB
    ([0.028, 0.230, 0.120], 0.0, 0.44, 0.25, 0.0, 1.0),  // Bin
    ([0.420, 0.410, 0.390], 0.0, 0.40, 0.2, 0.0, 1.0),   // Tray
    ([0.560, 0.022, 0.018], 0.0, 0.26, 0.6, 0.0, 12.0),  // Print
    ([0.030, 0.030, 0.032], 0.0, 1.00, 0.0, 0.0, 14.0),  // Room
];

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Camera {
    pub eye: V3,
    pub at: V3,
    /// Upright opening angle in degrees.
    pub fov: f64,
    /// Radius of the lens in metres. Things nearer or farther than `at` get soft.
    pub lens: f64,
}

type M4 = [f32; 16];

fn times(a: &M4, b: &M4) -> M4 {
    std::array::from_fn(|i| (0..4).map(|k| a[k * 4 + i % 4] * b[i / 4 * 4 + k]).sum())
}

fn look(eye: V3, at: V3, up: V3) -> M4 {
    let f = (at - eye).normalize();
    let s = f.cross(&up).normalize();
    let u = s.cross(&f);
    let c = |a: f64| a as f32;
    [c(s.x), c(u.x), c(-f.x), 0.0, c(s.y), c(u.y), c(-f.y), 0.0, c(s.z), c(u.z), c(-f.z), 0.0, c(-s.dot(&eye)), c(-u.dot(&eye)), c(f.dot(&eye)), 1.0]
}

impl Camera {
    pub const NEAR: f64 = 0.03;
    pub const FAR: f64 = 12.0;
    fn matrix(&self, wide: f64, jitter: [f64; 2], lens: [f64; 2]) -> (M4, V3) {
        let f = (self.at - self.eye).normalize();
        let s = f.cross(&V3::z()).normalize();
        let u = s.cross(&f);
        let eye = self.eye + (s * lens[0] + u * lens[1]) * self.lens;
        let far = (self.at - self.eye).norm();
        let high = (self.fov.to_radians() / 2.0).tan();
        let (n, r) = (Self::NEAR, Self::FAR);
        let k = |a: f64| a as f32;
        // The picture plane stays, only the eye moves on the lens.
        let shift = [lens[0] * self.lens / far / (high * wide), lens[1] * self.lens / far / high];
        let p: M4 = [k(1.0 / (high * wide)), 0.0, 0.0, 0.0, 0.0, k(1.0 / high), 0.0, 0.0, k(-shift[0] + jitter[0]), k(-shift[1] + jitter[1]), k(-(r + n) / (r - n)), -1.0, 0.0, 0.0, k(-2.0 * r * n / (r - n)), 0.0];
        // The view has to look parallel to the real one, not towards the target.
        (times(&p, &look(eye, eye + f, V3::z())), eye)
    }
    /// Where a point is in a picture of this size, if it is in front of the camera.
    pub fn project(&self, p: V3, size: [f32; 2]) -> Option<[f32; 2]> {
        let f = (self.at - self.eye).normalize();
        let s = f.cross(&V3::z()).normalize();
        let u = s.cross(&f);
        let d = p - self.eye;
        let z = d.dot(&f);
        if z < Self::NEAR {
            return None;
        }
        let k = 0.5 * size[1] as f64 / (self.fov.to_radians() / 2.0).tan() / z;
        Some([(size[0] as f64 / 2.0 + d.dot(&s) * k) as f32, (size[1] as f64 / 2.0 - d.dot(&u) * k) as f32])
    }
}

/// Everything that one picture needs.
#[derive(Clone)]
pub struct View {
    /// Pictures with the same number share their memory.
    pub id: u32,
    pub camera: Camera,
    /// How many instances of which mesh follow each other in `numbers`.
    pub runs: Vec<(u32, u32)>,
    pub numbers: Vec<f32>,
    /// Meshes that are new in every picture, with their surface.
    pub loose: Vec<(Mesh, f32, f32)>,
    pub samples: u32,
    /// Goes on adding to the last picture, because nothing has changed.
    pub more: bool,
    pub exposure: f32,
    /// Middle and radius of what gets sharp shadows.
    pub focus: (V3, f64),
    pub screen: Option<Arc<(u32, u32, Vec<u8>)>>,
}

pub fn numbers(out: &mut Vec<f32>, p: &Pose, what: [f32; 4], cut: [f32; 4]) {
    for i in 0..3 {
        out.extend([p.r[(i, 0)] as f32, p.r[(i, 1)] as f32, p.r[(i, 2)] as f32, p.t[i] as f32]);
    }
    out.extend(what);
    out.extend(cut);
}

struct Piece {
    first: u32,
    count: u32,
    base: u32,
}

struct Target {
    size: [i32; 2],
    draw: glow::Framebuffer,
    color: glow::Texture,
    depth: glow::Renderbuffer,
    sum: glow::Framebuffer,
    sum_color: glow::Texture,
    soft: [(glow::Framebuffer, glow::Texture); 2],
    samples: u32,
    began: u32,
}

pub struct Renderer {
    part: glow::Program,
    shadow: glow::Program,
    blur: glow::Program,
    tone: glow::Program,
    add: glow::Program,
    array: glow::VertexArray,
    loose_array: glow::VertexArray,
    empty: glow::VertexArray,
    instances: glow::Buffer,
    loose: [glow::Buffer; 2],
    loose_instance: glow::Buffer,
    pieces: Vec<Piece>,
    maps: [(glow::Framebuffer, glow::Texture); 2],
    screen: glow::Texture,
    targets: HashMap<u32, Target>,
}

const MAP: i32 = 2048;

fn bytes<T>(v: &[T]) -> &[u8] {
    // SAFETY: only called with f32 and u32, whose bits are all valid bytes, and the slice covers just these.
    unsafe { std::slice::from_raw_parts(v.as_ptr().cast(), size_of_val(v)) }
}

// SAFETY of everything below: the context is current on this thread, and all objects were made in it.
unsafe fn program(gl: &glow::Context, vertex: &str, fragment: &str) -> Result<glow::Program, String> {
    unsafe {
        let program = gl.create_program()?;
        for (kind, text) in [(glow::VERTEX_SHADER, vertex), (glow::FRAGMENT_SHADER, fragment)] {
            let shader = gl.create_shader(kind)?;
            gl.shader_source(shader, &format!("#version 330 core\n#define MATS {MATS}\n{text}"));
            gl.compile_shader(shader);
            if !gl.get_shader_compile_status(shader) {
                return Err(gl.get_shader_info_log(shader));
            }
            gl.attach_shader(program, shader);
            gl.delete_shader(shader);
        }
        gl.link_program(program);
        if gl.get_program_link_status(program) { Ok(program) } else { Err(gl.get_program_info_log(program)) }
    }
}

unsafe fn texture(gl: &glow::Context, inside: u32, [w, h]: [i32; 2], format: u32, kind: u32, filter: u32) -> Result<glow::Texture, String> {
    unsafe {
        let t = gl.create_texture()?;
        gl.bind_texture(glow::TEXTURE_2D, Some(t));
        gl.tex_image_2d(glow::TEXTURE_2D, 0, inside as i32, w, h, 0, format, kind, glow::PixelUnpackData::Slice(None));
        for (k, v) in [(glow::TEXTURE_MIN_FILTER, filter), (glow::TEXTURE_MAG_FILTER, filter), (glow::TEXTURE_WRAP_S, glow::CLAMP_TO_EDGE), (glow::TEXTURE_WRAP_T, glow::CLAMP_TO_EDGE)] {
            gl.tex_parameter_i32(glow::TEXTURE_2D, k, v as i32);
        }
        Ok(t)
    }
}

unsafe fn canvas(gl: &glow::Context, inside: u32, size: [i32; 2]) -> Result<(glow::Framebuffer, glow::Texture), String> {
    unsafe {
        let t = texture(gl, inside, size, glow::RGBA, glow::FLOAT, glow::LINEAR)?;
        let f = gl.create_framebuffer()?;
        gl.bind_framebuffer(glow::FRAMEBUFFER, Some(f));
        gl.framebuffer_texture_2d(glow::FRAMEBUFFER, glow::COLOR_ATTACHMENT0, glow::TEXTURE_2D, Some(t), 0);
        Ok((f, t))
    }
}

/// Points spread evenly, the same in every picture.
fn halton(mut i: u32, base: u32) -> f64 {
    let (mut f, mut r) = (1.0, 0.0);
    while i > 0 {
        f /= f64::from(base);
        r += f * f64::from(i % base);
        i /= base;
    }
    r
}

impl Renderer {
    /// # Safety
    /// The context has to be current on this thread, now and in every later call.
    pub unsafe fn new(gl: &glow::Context, meshes: &[Mesh]) -> Result<Self, String> {
        unsafe {
            // In a window this happens in the middle of a picture, so its canvas has to come back.
            let out = gl.get_parameter_framebuffer(glow::DRAW_FRAMEBUFFER_BINDING);
            let cut = include_str!("shaders/cut.glsl");
            let vertex = include_str!("shaders/part.vert");
            let full = include_str!("shaders/full.vert");
            let part = program(gl, vertex, &format!("{cut}{}", include_str!("shaders/part.frag")))?;
            let shadow = program(gl, vertex, &format!("{cut}{}", include_str!("shaders/shadow.frag")))?;
            let blur = program(gl, full, include_str!("shaders/blur.frag"))?;
            let tone = program(gl, full, include_str!("shaders/tone.frag"))?;
            let add = program(gl, full, "in vec2 uv; uniform sampler2D from; out vec4 o; void main() { o = min(texture(from, uv), vec4(60.0)); }")?;
            let (mut points, mut index, mut pieces) = (Vec::<f32>::new(), Vec::<u32>::new(), Vec::new());
            for m in meshes {
                pieces.push(Piece { first: index.len() as u32, count: m.index.len() as u32, base: (points.len() / 6) as u32 });
                points.extend(m.at.iter().zip(&m.normal).flat_map(|(a, n)| [a[0], a[1], a[2], n[0], n[1], n[2]]));
                index.extend(&m.index);
            }
            let corner = |gl: &glow::Context| {
                gl.enable_vertex_attrib_array(0);
                gl.vertex_attrib_pointer_f32(0, 3, glow::FLOAT, false, 24, 0);
                gl.enable_vertex_attrib_array(1);
                gl.vertex_attrib_pointer_f32(1, 3, glow::FLOAT, false, 24, 12);
            };
            let array = gl.create_vertex_array()?;
            gl.bind_vertex_array(Some(array));
            let b = gl.create_buffer()?;
            gl.bind_buffer(glow::ARRAY_BUFFER, Some(b));
            gl.buffer_data_u8_slice(glow::ARRAY_BUFFER, bytes(&points), glow::STATIC_DRAW);
            corner(gl);
            let e = gl.create_buffer()?;
            gl.bind_buffer(glow::ELEMENT_ARRAY_BUFFER, Some(e));
            gl.buffer_data_u8_slice(glow::ELEMENT_ARRAY_BUFFER, bytes(&index), glow::STATIC_DRAW);
            let instances = gl.create_buffer()?;
            let loose_array = gl.create_vertex_array()?;
            gl.bind_vertex_array(Some(loose_array));
            let loose = [gl.create_buffer()?, gl.create_buffer()?];
            gl.bind_buffer(glow::ARRAY_BUFFER, Some(loose[0]));
            corner(gl);
            gl.bind_buffer(glow::ELEMENT_ARRAY_BUFFER, Some(loose[1]));
            let loose_instance = gl.create_buffer()?;
            let empty = gl.create_vertex_array()?;
            let mut maps = Vec::new();
            for _ in 0..2 {
                let t = texture(gl, glow::DEPTH_COMPONENT24, [MAP; 2], glow::DEPTH_COMPONENT, glow::UNSIGNED_INT, glow::LINEAR)?;
                gl.tex_parameter_i32(glow::TEXTURE_2D, glow::TEXTURE_COMPARE_MODE, glow::COMPARE_REF_TO_TEXTURE as i32);
                gl.tex_parameter_i32(glow::TEXTURE_2D, glow::TEXTURE_COMPARE_FUNC, glow::LEQUAL as i32);
                let f = gl.create_framebuffer()?;
                gl.bind_framebuffer(glow::FRAMEBUFFER, Some(f));
                gl.framebuffer_texture_2d(glow::FRAMEBUFFER, glow::DEPTH_ATTACHMENT, glow::TEXTURE_2D, Some(t), 0);
                gl.draw_buffers(&[glow::NONE]);
                maps.push((f, t));
            }
            let screen = texture(gl, glow::RGBA8, [4, 4], glow::RGBA, glow::UNSIGNED_BYTE, glow::LINEAR)?;
            gl.bind_vertex_array(None);
            gl.bind_framebuffer(glow::FRAMEBUFFER, out);
            Ok(Self { part, shadow, blur, tone, add, array, loose_array, empty, instances, loose, loose_instance, pieces, maps: [maps[0], maps[1]], screen, targets: HashMap::new() })
        }
    }

    unsafe fn target(&mut self, gl: &glow::Context, id: u32, size: [i32; 2]) -> Result<(), String> {
        if self.targets.get(&id).is_some_and(|t| t.size == size) {
            return Ok(());
        }
        unsafe {
            if let Some(t) = self.targets.remove(&id) {
                for f in [t.draw, t.sum, t.soft[0].0, t.soft[1].0] {
                    gl.delete_framebuffer(f);
                }
                for x in [t.color, t.sum_color, t.soft[0].1, t.soft[1].1] {
                    gl.delete_texture(x);
                }
                gl.delete_renderbuffer(t.depth);
            }
            let (draw, color) = canvas(gl, glow::RGBA16F, size)?;
            let depth = gl.create_renderbuffer()?;
            gl.bind_renderbuffer(glow::RENDERBUFFER, Some(depth));
            gl.renderbuffer_storage(glow::RENDERBUFFER, glow::DEPTH_COMPONENT24, size[0], size[1]);
            gl.framebuffer_renderbuffer(glow::FRAMEBUFFER, glow::DEPTH_ATTACHMENT, glow::RENDERBUFFER, Some(depth));
            let (sum, sum_color) = canvas(gl, glow::RGBA32F, size)?;
            let half = [(size[0] / 4).max(1), (size[1] / 4).max(1)];
            let soft = [canvas(gl, glow::RGBA16F, half)?, canvas(gl, glow::RGBA16F, half)?];
            self.targets.insert(id, Target { size, draw, color, depth, sum, sum_color, soft, samples: 0, began: 0 });
        }
        Ok(())
    }

    unsafe fn instance(gl: &glow::Context, from: usize) {
        unsafe {
            for k in 0..5u32 {
                gl.enable_vertex_attrib_array(2 + k);
                gl.vertex_attrib_pointer_f32(2 + k, 4, glow::FLOAT, false, (NUMBERS * 4) as i32, (from * NUMBERS * 4) as i32 + k as i32 * 16);
                gl.vertex_attrib_divisor(2 + k, 1);
            }
        }
    }

    unsafe fn all(&self, gl: &glow::Context, v: &View, loose: &[(i32, i32, i32)]) {
        unsafe {
            gl.bind_vertex_array(Some(self.array));
            gl.bind_buffer(glow::ARRAY_BUFFER, Some(self.instances));
            let mut from = 0;
            for (mesh, n) in &v.runs {
                let p = &self.pieces[*mesh as usize];
                Self::instance(gl, from);
                gl.draw_elements_instanced_base_vertex(glow::TRIANGLES, p.count as i32, glow::UNSIGNED_INT, p.first as i32 * 4, *n as i32, p.base as i32);
                from += *n as usize;
            }
            gl.bind_vertex_array(Some(self.loose_array));
            gl.bind_buffer(glow::ARRAY_BUFFER, Some(self.loose_instance));
            for (i, (first, count, base)) in loose.iter().enumerate() {
                Self::instance(gl, i);
                gl.draw_elements_instanced_base_vertex(glow::TRIANGLES, *count, glow::UNSIGNED_INT, first * 4, 1, *base);
            }
        }
    }

    /// Draws into the canvas that is bound now, at this place in pixels from the lower left corner.
    ///
    /// # Safety
    /// See `new`.
    pub unsafe fn draw(&mut self, gl: &glow::Context, v: &View, [left, low, w, h]: [i32; 4]) -> Result<(), String> {
        if w < 2 || h < 2 {
            return Ok(());
        }
        unsafe {
            let out = gl.get_parameter_framebuffer(glow::DRAW_FRAMEBUFFER_BINDING);
            let mut scissor = [0; 4];
            gl.get_parameter_i32_slice(glow::SCISSOR_BOX, &mut scissor);
            self.target(gl, v.id, [w, h])?;
            gl.disable(glow::SCISSOR_TEST);
            gl.disable(glow::BLEND);
            gl.disable(glow::CULL_FACE);
            gl.disable(glow::FRAMEBUFFER_SRGB);
            gl.color_mask(true, true, true, true);
            gl.depth_mask(true);
            gl.depth_func(glow::LEQUAL);
            gl.clear_depth_f32(1.0);
            // What is new in this picture.
            gl.bind_buffer(glow::ARRAY_BUFFER, Some(self.instances));
            gl.buffer_data_u8_slice(glow::ARRAY_BUFFER, bytes(&v.numbers), glow::STREAM_DRAW);
            let (mut points, mut index, mut places, mut loose) = (Vec::<f32>::new(), Vec::<u32>::new(), Vec::<f32>::new(), Vec::new());
            for (m, mat, glows) in &v.loose {
                loose.push((index.len() as i32, m.index.len() as i32, (points.len() / 6) as i32));
                points.extend(m.at.iter().zip(&m.normal).flat_map(|(a, n)| [a[0], a[1], a[2], n[0], n[1], n[2]]));
                index.extend(&m.index);
                numbers(&mut places, &Pose::identity(), [*mat, *glows, 1.0, 0.0], [0.0; 4]);
            }
            gl.bind_vertex_array(Some(self.loose_array));
            gl.bind_buffer(glow::ARRAY_BUFFER, Some(self.loose[0]));
            gl.buffer_data_u8_slice(glow::ARRAY_BUFFER, bytes(&points), glow::STREAM_DRAW);
            gl.buffer_data_u8_slice(glow::ELEMENT_ARRAY_BUFFER, bytes(&index), glow::STREAM_DRAW);
            gl.bind_buffer(glow::ARRAY_BUFFER, Some(self.loose_instance));
            gl.buffer_data_u8_slice(glow::ARRAY_BUFFER, bytes(&places), glow::STREAM_DRAW);
            if let Some(s) = &v.screen {
                gl.bind_texture(glow::TEXTURE_2D, Some(self.screen));
                gl.pixel_store_i32(glow::UNPACK_ALIGNMENT, 1);
                gl.tex_image_2d(glow::TEXTURE_2D, 0, glow::RGBA8 as i32, s.0 as i32, s.1 as i32, 0, glow::RGBA, glow::UNSIGNED_BYTE, glow::PixelUnpackData::Slice(Some(&s.2)));
            }
            let still = v.samples > 8;
            {
                let t = self.targets.get_mut(&v.id).unwrap();
                if !v.more || t.samples == 0 {
                    (t.samples, t.began) = (0, 0);
                    gl.bind_framebuffer(glow::FRAMEBUFFER, Some(t.sum));
                    gl.clear_color(0.0, 0.0, 0.0, 0.0);
                    gl.clear(glow::COLOR_BUFFER_BIT);
                }
            }
            let begun = self.targets[&v.id].began;
            let paint: Vec<f32> = PAINT.iter().flat_map(|p| [p.0[0], p.0[1], p.0[2], p.1, p.2, p.3, p.4, p.5]).collect();
            let back = [0.012f32, 0.012, 0.013];
            for i in begun..begun + v.samples {
                let (a, b) = (halton(i + 1, 2), halton(i + 1, 3));
                // The lamp is a disc of about 20 cm, two metres away.
                let lamp = {
                    let (r, t) = (halton(i + 1, 5).sqrt() * 0.075, halton(i + 1, 7) * std::f64::consts::TAU);
                    V3::new(-0.42 + r * t.cos(), -0.62 + r * t.sin(), 1.0).normalize()
                };
                let sky = {
                    let z = 0.12 + 0.88 * (f64::from(i) + 0.5).mul_add(0.754_877_666, 0.0).fract();
                    let t = (f64::from(i) + 0.3).mul_add(0.569_840_291, 0.0).fract() * std::f64::consts::TAU;
                    let r = (1.0 - z * z).sqrt();
                    V3::new(r * t.cos(), r * t.sin(), z)
                };
                let (middle, r) = v.focus;
                let cast = |d: V3| {
                    let view = look(middle + d * 3.0, middle, if d.z > 0.98 { V3::y() } else { V3::z() });
                    let k = 1.0 / r as f32;
                    let p: M4 = [k, 0.0, 0.0, 0.0, 0.0, k, 0.0, 0.0, 0.0, 0.0, -1.0 / 2.0, 0.0, 0.0, 0.0, -3.0 / 2.0, 1.0];
                    times(&p, &view)
                };
                let views = [cast(lamp), cast(sky)];
                gl.enable(glow::DEPTH_TEST);
                gl.use_program(Some(self.shadow));
                gl.uniform_1_f32(gl.get_uniform_location(self.shadow, "seed").as_ref(), (i % 64) as f32);
                gl.viewport(0, 0, MAP, MAP);
                for (k, view) in views.iter().enumerate() {
                    gl.bind_framebuffer(glow::FRAMEBUFFER, Some(self.maps[k].0));
                    gl.clear(glow::DEPTH_BUFFER_BIT);
                    gl.uniform_matrix_4_f32_slice(gl.get_uniform_location(self.shadow, "view").as_ref(), false, view);
                    self.all(gl, v, &loose);
                }
                let t = &self.targets[&v.id];
                gl.bind_framebuffer(glow::FRAMEBUFFER, Some(t.draw));
                gl.viewport(0, 0, w, h);
                gl.clear_color(back[0], back[1], back[2], 1.0);
                gl.clear(glow::COLOR_BUFFER_BIT | glow::DEPTH_BUFFER_BIT);
                let p = self.part;
                gl.use_program(Some(p));
                let at = |n: &str| gl.get_uniform_location(p, n);
                let jitter = [(a - 0.5) * 2.0 / f64::from(w), (b - 0.5) * 2.0 / f64::from(h)];
                let on_lens = {
                    let (r, t) = (halton(i + 1, 11).sqrt(), halton(i + 1, 13) * std::f64::consts::TAU);
                    [r * t.cos(), r * t.sin()]
                };
                let (m, eye) = v.camera.matrix(f64::from(w) / f64::from(h), jitter, on_lens);
                let three = |v: V3| [v.x as f32, v.y as f32, v.z as f32];
                gl.uniform_matrix_4_f32_slice(at("view").as_ref(), false, &m);
                gl.uniform_matrix_4_f32_slice(at("key_view").as_ref(), false, &views[0]);
                gl.uniform_matrix_4_f32_slice(at("sky_view").as_ref(), false, &views[1]);
                gl.uniform_3_f32_slice(at("eye").as_ref(), &three(eye));
                gl.uniform_3_f32_slice(at("key_dir").as_ref(), &three(lamp));
                gl.uniform_3_f32_slice(at("sky_dir").as_ref(), &three(sky));
                gl.uniform_3_f32_slice(at("key_color").as_ref(), &[4.9, 4.2, 3.35]);
                gl.uniform_3_f32_slice(at("back_color").as_ref(), &back);
                gl.uniform_1_f32(at("seed").as_ref(), (i % 64) as f32);
                gl.uniform_1_f32(at("dim").as_ref(), 1.0);
                gl.uniform_1_f32(at("live").as_ref(), if still { 0.0 } else { 1.0 });
                gl.uniform_4_f32_slice(at("paint").as_ref(), &paint);
                for (k, (n, x)) in [("key_map", self.maps[0].1), ("sky_map", self.maps[1].1), ("screen", self.screen)].into_iter().enumerate() {
                    gl.active_texture(glow::TEXTURE0 + k as u32);
                    gl.bind_texture(glow::TEXTURE_2D, Some(x));
                    gl.uniform_1_i32(at(n).as_ref(), k as i32);
                }
                self.all(gl, v, &loose);
                // Add it to the sum.
                gl.disable(glow::DEPTH_TEST);
                gl.enable(glow::BLEND);
                gl.blend_equation(glow::FUNC_ADD);
                gl.blend_func(glow::ONE, glow::ONE);
                gl.bind_framebuffer(glow::FRAMEBUFFER, Some(t.sum));
                gl.use_program(Some(self.add));
                self.full(gl, self.add, &[("from", t.color)]);
                gl.disable(glow::BLEND);
            }
            let t = self.targets.get_mut(&v.id).unwrap();
            t.samples += v.samples;
            t.began += v.samples;
            let weight = 1.0 / t.samples as f32;
            let t = &self.targets[&v.id];
            // Bright places shine over their edges.
            gl.use_program(Some(self.blur));
            let half = [(w / 4).max(1), (h / 4).max(1)];
            gl.viewport(0, 0, half[0], half[1]);
            for (k, wide) in [(0, 1.0f32), (1, 1.0), (0, 2.6), (1, 2.6)].into_iter().enumerate().map(|(n, (axis, wide))| ((n, axis), wide)) {
                let (n, axis) = k;
                gl.bind_framebuffer(glow::FRAMEBUFFER, Some(t.soft[n % 2].0));
                let way = if axis == 0 { [wide / half[0] as f32, 0.0] } else { [0.0, wide / half[1] as f32] };
                gl.uniform_2_f32_slice(gl.get_uniform_location(self.blur, "way").as_ref(), &way);
                gl.uniform_1_f32(gl.get_uniform_location(self.blur, "first").as_ref(), if n == 0 { 1.0 } else { 0.0 });
                gl.uniform_1_f32(gl.get_uniform_location(self.blur, "weight").as_ref(), if n == 0 { weight } else { 1.0 });
                self.full(gl, self.blur, &[("from", if n == 0 { t.sum_color } else { t.soft[(n + 1) % 2].1 })]);
            }
            // To the window.
            gl.bind_framebuffer(glow::FRAMEBUFFER, out);
            gl.viewport(left, low, w, h);
            gl.enable(glow::SCISSOR_TEST);
            gl.scissor(scissor[0], scissor[1], scissor[2], scissor[3]);
            gl.use_program(Some(self.tone));
            gl.uniform_1_f32(gl.get_uniform_location(self.tone, "weight").as_ref(), weight);
            gl.uniform_1_f32(gl.get_uniform_location(self.tone, "exposure").as_ref(), v.exposure);
            gl.uniform_1_f32(gl.get_uniform_location(self.tone, "grain").as_ref(), 1.0);
            self.full(gl, self.tone, &[("sum", t.sum_color), ("bloom", t.soft[1].1)]);
            gl.bind_vertex_array(None);
            gl.use_program(None);
            for k in 0..3 {
                gl.active_texture(glow::TEXTURE0 + k);
                gl.bind_texture(glow::TEXTURE_2D, None);
            }
            gl.active_texture(glow::TEXTURE0);
        }
        Ok(())
    }

    unsafe fn full(&self, gl: &glow::Context, p: glow::Program, textures: &[(&str, glow::Texture)]) {
        unsafe {
            for (k, (n, t)) in textures.iter().enumerate() {
                gl.active_texture(glow::TEXTURE0 + k as u32);
                gl.bind_texture(glow::TEXTURE_2D, Some(*t));
                gl.uniform_1_i32(gl.get_uniform_location(p, n).as_ref(), k as i32);
            }
            gl.bind_vertex_array(Some(self.empty));
            gl.draw_arrays(glow::TRIANGLES, 0, 3);
        }
    }
}
