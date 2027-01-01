//! A graphics context without a visible window, to make pictures and films of the real program.

use eframe::egui::{self, Context, Event, FullOutput, RawInput, Rect, Vec2};
use eframe::egui_glow::Painter;
use eframe::glow::{self, HasContext as _};
use std::sync::Arc;

#[cfg(windows)]
fn context() -> Result<Arc<glow::Context>, String> {
    use windows::Win32::Graphics::Gdi::{GetDC, HBRUSH};
    use windows::Win32::Graphics::OpenGL::*;
    use windows::Win32::System::LibraryLoader::{GetModuleHandleW, GetProcAddress, LoadLibraryW};
    use windows::Win32::UI::WindowsAndMessaging::*;
    use windows::core::{PCSTR, w};
    unsafe extern "system" fn quiet(h: windows::Win32::Foundation::HWND, m: u32, w: windows::Win32::Foundation::WPARAM, l: windows::Win32::Foundation::LPARAM) -> windows::Win32::Foundation::LRESULT {
        unsafe { DefWindowProcW(h, m, w, l) }
    }
    let told = |e: windows::core::Error| e.message();
    // SAFETY: plain calls in the order that Windows asks for. The window and its context live until the
    // program ends, and everything is used on this thread only.
    unsafe {
        let module = GetModuleHandleW(None).map_err(told)?;
        let class = WNDCLASSW { style: CS_OWNDC, lpfnWndProc: Some(quiet), hInstance: module.into(), lpszClassName: w!("MimicwrightHidden"), hbrBackground: HBRUSH::default(), ..Default::default() };
        RegisterClassW(&class);
        let window = CreateWindowExW(WINDOW_EX_STYLE::default(), w!("MimicwrightHidden"), w!("Mimicwright"), WS_OVERLAPPEDWINDOW, 0, 0, 64, 64, None, None, Some(module.into()), None).map_err(told)?;
        let dc = GetDC(Some(window));
        let want = PIXELFORMATDESCRIPTOR { nSize: size_of::<PIXELFORMATDESCRIPTOR>() as u16, nVersion: 1, dwFlags: PFD_DRAW_TO_WINDOW | PFD_SUPPORT_OPENGL | PFD_DOUBLEBUFFER, iPixelType: PFD_TYPE_RGBA, cColorBits: 32, cDepthBits: 24, ..Default::default() };
        SetPixelFormat(dc, ChoosePixelFormat(dc, &want), &want).map_err(told)?;
        let gl = wglCreateContext(dc).map_err(told)?;
        wglMakeCurrent(dc, gl).map_err(told)?;
        let library = LoadLibraryW(w!("opengl32.dll")).map_err(told)?;
        Ok(Arc::new(glow::Context::from_loader_function_cstr(|name| {
            let name = PCSTR(name.as_ptr().cast());
            match wglGetProcAddress(name) {
                Some(f) if !(-1..=3).contains(&(f as usize as isize)) => f as *const _,
                _ => GetProcAddress(library, name).map_or(std::ptr::null(), |f| f as *const _),
            }
        })))
    }
}

#[cfg(not(windows))]
fn context() -> Result<Arc<glow::Context>, String> {
    Err("pictures without a window work on Windows only".into())
}

pub struct Hidden {
    pub ctx: Context,
    pub gl: Arc<glow::Context>,
    painter: Painter,
    canvas: glow::Framebuffer,
    size: [u32; 2],
    scale: f32,
    time: f64,
}

impl Hidden {
    /// Size in points, and pixels per point.
    pub fn new(width: f32, height: f32, scale: f32) -> Result<Self, String> {
        let gl = context()?;
        let painter = Painter::new(gl.clone(), "", None, false).map_err(|e| e.to_string())?;
        let size = [(width * scale).round() as u32, (height * scale).round() as u32];
        // SAFETY: the context was made current above, on this thread.
        let canvas = unsafe {
            let t = gl.create_texture()?;
            gl.bind_texture(glow::TEXTURE_2D, Some(t));
            gl.tex_image_2d(glow::TEXTURE_2D, 0, glow::RGBA8 as i32, size[0] as i32, size[1] as i32, 0, glow::RGBA, glow::UNSIGNED_BYTE, glow::PixelUnpackData::Slice(None));
            let f = gl.create_framebuffer()?;
            gl.bind_framebuffer(glow::FRAMEBUFFER, Some(f));
            gl.framebuffer_texture_2d(glow::FRAMEBUFFER, glow::COLOR_ATTACHMENT0, glow::TEXTURE_2D, Some(t), 0);
            f
        };
        Ok(Self { ctx: Context::default(), gl, painter, canvas, size, scale, time: 0.0 })
    }

    /// Runs the program for one picture. With `draw`, gives its pixels, three bytes each.
    pub fn frame(&mut self, seconds: f64, events: Vec<Event>, draw: bool, show: impl FnMut(&mut egui::Ui)) -> Option<Vec<u8>> {
        self.time += seconds;
        let size = Vec2::new(self.size[0] as f32, self.size[1] as f32) / self.scale;
        let mut input = RawInput { screen_rect: Some(Rect::from_min_size(egui::Pos2::ZERO, size)), time: Some(self.time), predicted_dt: seconds as f32, focused: true, max_texture_side: Some(8192), events, ..RawInput::default() };
        let id = input.viewport_id;
        input.viewports.entry(id).or_default().native_pixels_per_point = Some(self.scale);
        let FullOutput { mut textures_delta, shapes, pixels_per_point, .. } = self.ctx.run_ui(input, show);
        let shapes = if draw { self.ctx.tessellate(shapes, pixels_per_point) } else { Vec::new() };
        // SAFETY: as above.
        unsafe {
            self.gl.bind_framebuffer(glow::FRAMEBUFFER, Some(self.canvas));
            self.gl.disable(glow::SCISSOR_TEST);
            self.gl.viewport(0, 0, self.size[0] as i32, self.size[1] as i32);
            self.gl.clear_color(0.0, 0.0, 0.0, 1.0);
            self.gl.clear(glow::COLOR_BUFFER_BIT);
        }
        self.painter.paint_and_update_textures(self.size, pixels_per_point, &shapes, &mut textures_delta);
        draw.then(|| self.read())
    }

    pub fn size(&self) -> [u32; 2] {
        self.size
    }

    pub fn canvas(&self) -> glow::Framebuffer {
        self.canvas
    }

    /// The pixels from top to bottom.
    pub fn read(&self) -> Vec<u8> {
        let [w, h] = self.size.map(|v| v as usize);
        let mut raw = vec![0u8; w * h * 3];
        // SAFETY: as above, and the buffer has room for every pixel.
        unsafe {
            self.gl.bind_framebuffer(glow::FRAMEBUFFER, Some(self.canvas));
            self.gl.pixel_store_i32(glow::PACK_ALIGNMENT, 1);
            self.gl.read_pixels(0, 0, w as i32, h as i32, glow::RGB, glow::UNSIGNED_BYTE, glow::PixelPackData::Slice(Some(&mut raw)));
        }
        raw.chunks(w * 3).rev().flatten().copied().collect()
    }
}

pub fn save(path: &std::path::Path, [w, h]: [u32; 2], rgb: &[u8]) -> Result<(), String> {
    let file = std::fs::File::create(path).map_err(|e| format!("{}: {e}", path.display()))?;
    let mut encoder = png::Encoder::new(std::io::BufWriter::new(file), w, h);
    encoder.set_color(png::ColorType::Rgb);
    encoder.set_depth(png::BitDepth::Eight);
    encoder.write_header().and_then(|mut w| w.write_image_data(rgb)).map_err(|e| e.to_string())
}

/// The glove in the colour of skin. The hand models know bare hands only.
pub fn bare(rgb: &mut [u8]) {
    for p in rgb.as_chunks_mut::<3>().0 {
        let [r, g, b] = [p[0], p[1], p[2]].map(f32::from);
        if b > 1.5 * r && b > 1.12 * g && b > 40.0 {
            let l = (r + g + b) / 3.0;
            p.copy_from_slice(&[1.45, 1.05, 0.85].map(|k| (l * k).min(255.0) as u8));
        }
    }
}
